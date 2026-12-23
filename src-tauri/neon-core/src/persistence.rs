//! SQLite persistence: the one shared connection, the versioned schema, the
//! sessions and samples, and the key/value `settings` and `automation_state`
//! tables (including the calibration and speed limits in `AppConfig`).
//!
//! Every function here takes the connection lock for the length of one call.
//! Errors leave this module as `String`, which is what the IPC commands return.

use crate::neural::{self, NeuralSensitivity};
use crate::protocol::CalibrationPoint;
use rusqlite::{params, Connection, Transaction};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// The one connection every persistence function uses. Opened (and migrated)
/// by `init_db`, or lazily by the first caller if something runs before it.
static DB: Mutex<Option<Connection>> = Mutex::new(None);

/// Where the database lives and how to copy it, for the app that owns it. The
/// desktop's is its app data folder (`persistence::AppDb` there). Every
/// function here that takes `app` opens the shared connection through it the
/// first time.
pub trait DbHost {
    /// The database file. Asked only when the connection isn't open yet.
    fn db_path(&self) -> Result<PathBuf, String>;
    /// Copy the database file `src` to `dest`: the backup kept before a
    /// migration upgrades an existing database.
    fn backup_file(&self, src: &Path, dest: &Path) -> Result<(), String>;
}

/// How long SQLite waits on a locked database before giving up.
/// Every write is milliseconds long, so 5 s only runs out on a stuck connection.
const BUSY_TIMEOUT: Duration = Duration::from_millis(5000);

/// Explicit column list, so row mapping never depends on physical column order.
pub const SESSION_COLS: &str = "id, start_time, end_time, duration_seconds, distance_meters, \
     raw_distance_meters, calories, steps, raw_steps, avg_speed, raw_avg_speed, avg_incline, \
     strava_id, neural_heat, neural_ticks, last_hardware_time, hardware_time_offset, \
     avg_heart_rate, max_heart_rate, program_name, estimated_steps, avg_cadence, climb_m, \
     cloud_synced_ms IS NOT NULL, \
     CASE WHEN source_device_id IS NULL THEN NULL ELSE COALESCE((SELECT name FROM cloud_devices \
     WHERE cloud_devices.device_id = sessions.source_device_id), '') END, program_runs";

/// How many columns `SESSION_COLS` reads: a query that selects more after
/// them reads the first extra one at this index.
pub const SESSION_COL_COUNT: usize = 26;

/// Settings key: JSON array of the widgets pinned to the HUD.
pub const KEY_PINNED_ELEMENTS: &str = "pinned_elements";
/// Settings key: the dashboard stays open when it loses focus.
pub const KEY_IS_PINNED: &str = "is_pinned";

/// Per-connection settings. `journal_mode=WAL` is stored in the file; the rest
/// apply to this connection only.
fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    // journal_mode answers with a row, so it has to be read.
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    conn.execute_batch("PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;
    Ok(())
}

fn has_column(tx: &Transaction, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = tx.prepare(&format!("PRAGMA table_info({})", table))?;
    let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
    for name in names {
        if name? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Migration 1: the schema as the app has always created it. Safe on a fresh
/// file and on databases from any earlier build (which may lack the columns
/// added over time, or `automation_state`).
fn migration_1_baseline(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS automation_state (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            start_time INTEGER NOT NULL,
            end_time INTEGER NOT NULL,
            duration_seconds INTEGER DEFAULT 0,
            distance_meters INTEGER DEFAULT 0,
            raw_distance_meters INTEGER DEFAULT 0,
            calories REAL DEFAULT 0,
            steps INTEGER DEFAULT 0,
            raw_steps INTEGER DEFAULT 0,
            avg_speed REAL DEFAULT 0,
            raw_avg_speed REAL DEFAULT 0,
            avg_incline REAL DEFAULT 0,
            strava_id TEXT DEFAULT NULL,
            neural_heat REAL DEFAULT 0,
            neural_ticks INTEGER DEFAULT 0,
            last_hardware_time INTEGER DEFAULT 0,
            hardware_time_offset INTEGER DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS samples (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id INTEGER NOT NULL,
            timestamp INTEGER NOT NULL,
            speed REAL,
            incline REAL,
            distance REAL DEFAULT 0,
            raw_distance REAL DEFAULT 0,
            steps REAL DEFAULT 0,
            raw_steps REAL DEFAULT 0,
            raw_speed REAL DEFAULT 0,
            FOREIGN KEY(session_id) REFERENCES sessions(id)
        );",
    )?;
    // Columns older builds added with ALTER TABLE, in the order they appeared.
    for (column, decl) in [
        ("neural_heat", "REAL DEFAULT 0"),
        ("neural_ticks", "INTEGER DEFAULT 0"),
        ("last_hardware_time", "INTEGER DEFAULT 0"),
        ("hardware_time_offset", "INTEGER DEFAULT 0"),
    ] {
        if !has_column(tx, "sessions", column)? {
            tx.execute_batch(&format!(
                "ALTER TABLE sessions ADD COLUMN {} {}",
                column, decl
            ))?;
        }
    }
    Ok(())
}

/// Migration 2: indexes for the lookups the app does (a session's samples, the
/// session list and the since-midnight sums).
fn migration_2_indexes(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_samples_session ON samples(session_id);
         CREATE INDEX IF NOT EXISTS idx_sessions_start_time ON sessions(start_time);",
    )
}

/// Migration 3: the research-based defaults (docs/research.md, roadmap #26).
///
/// - The sit-too-long nudge moves from 60 to 30 minutes if it is still at 60
///   (the old default; the settings page saves it with every change, so a
///   stored 60 is treated as never chosen). Any other value is kept.
/// - Seeded programs still exactly as shipped get the new values and their
///   one-sentence note; one the user edited is left alone.
/// - Micro-break and Brisk are added after the user's programs, unless the
///   list is empty (they deleted every program) or one has that name already.
///
/// Frozen: the values are written out here, not read from `seed_programs`,
/// so later seed changes don't change what this migration did.
fn migration_3_research_programs(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE settings SET value = '30'
         WHERE key = 'seated_minutes' AND trim(value, ' \"') = '60'",
        [],
    )?;
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds the new values.
    };
    let next_id = get_setting_str(tx, "program_next_id");
    if let Some((programs, next_id)) = research_programs_v3(&raw, next_id.as_deref()) {
        for (key, value) in [
            ("programs", programs),
            ("program_next_id", next_id.to_string()),
        ] {
            tx.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
        }
    }
    Ok(())
}

/// Migration 5: desk days (roadmap #28). One row per local calendar day the PC
/// had keyboard or mouse input while the app ran, for DESK_SYNC ("walked on 9
/// of your last 10 desk days"). `day` is the local date as `YYYY-MM-DD`.
fn migration_5_desk_days(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS desk_days (
            day TEXT PRIMARY KEY NOT NULL,
            first_input_ms INTEGER NOT NULL
        );",
    )
}

/// Migration 6: heart rate (roadmap #78, issue #114). Each sample keeps the
/// HEART_LINK reading from that second, in beats per minute, and each session
/// its average and maximum. All three stay NULL for a walk without a sensor or
/// a fresh reading, so older walks and walks without a watch read as before.
fn migration_6_heart_rate(tx: &Transaction) -> rusqlite::Result<()> {
    for (table, column) in [
        ("samples", "heart_rate"),
        ("sessions", "avg_heart_rate"),
        ("sessions", "max_heart_rate"),
    ] {
        if !has_column(tx, table, column)? {
            tx.execute_batch(&format!(
                "ALTER TABLE {} ADD COLUMN {} INTEGER DEFAULT NULL",
                table, column
            ))?;
        }
    }
    Ok(())
}

/// Migration 3's change to the stored programs JSON. `None` when there is
/// nothing to change or the value can't be read (it is then left as is).
fn research_programs_v3(raw: &str, next_id: Option<&str>) -> Option<(String, u32)> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    let num = |v: &Value, x: f64| v.as_f64().is_some_and(|f| (f - x).abs() < 1e-3);
    let opt = |v: &Value, x: Option<f64>| match x {
        None => v.is_null(),
        Some(x) => num(v, x),
    };
    // (name, old step, old repeat) -> (new step, note)
    type Step = (Option<f64>, f64, f64);
    let shipped: [(&str, Step, Option<f64>, Step, &str); 3] = [
        (
            "Post-meal",
            (Some(10.0), 4.0, 10.0),
            None,
            (Some(10.0), 4.0, 5.0),
            "A walk soon after eating blunts the rise in blood sugar.",
        ),
        (
            "Workday",
            (Some(5.0), 3.0, 5.0),
            Some(30.0),
            (Some(5.0), 3.0, 5.0),
            "Five minutes every half hour offsets long sitting.",
        ),
        (
            "Focus",
            (None, 2.5, 5.0),
            None,
            (None, 2.0, 0.0),
            "Slow and flat, so typing and thinking stay steady.",
        ),
    ];
    let mut changed = false;
    for p in list.iter_mut() {
        for (name, (old_min, old_kmh, old_pct), old_repeat, (min, kmh, pct), note) in shipped {
            let steps = p["steps"].as_array();
            let unedited = p["name"] == name
                && p.get("note").is_none_or(Value::is_null)
                && opt(&p["repeat_every_minutes"], old_repeat)
                && steps.is_some_and(|s| {
                    s.len() == 1
                        && opt(&s[0]["duration_minutes"], old_min)
                        && num(&s[0]["speed_kmh"], old_kmh)
                        && num(&s[0]["incline_pct"], old_pct)
                });
            if unedited {
                p["steps"] =
                    json!([{ "duration_minutes": min, "speed_kmh": kmh, "incline_pct": pct }]);
                p["note"] = json!(note);
                changed = true;
            }
        }
    }
    let max_id = list
        .iter()
        .filter_map(|p| p["id"].as_u64())
        .max()
        .unwrap_or(0) as u32;
    let mut next = next_id
        .and_then(|s| s.trim().trim_matches('"').parse::<u32>().ok())
        .unwrap_or(0)
        .max(max_id + 1);
    if !list.is_empty() {
        let added = [
            json!({
                "name": "Micro-break",
                "steps": [{ "duration_minutes": 2.0, "speed_kmh": 3.2, "incline_pct": 0.0 }],
                "repeat_every_minutes": 20.0,
                "note": "Two easy minutes every 20 lower blood sugar after meals.",
            }),
            json!({
                "name": "Brisk",
                "steps": [{ "duration_minutes": 30.0, "speed_kmh": 5.0, "incline_pct": 0.0 }],
                "repeat_every_minutes": null,
                "note": "Moderate walking toward the weekly 150 minutes.",
            }),
        ];
        for mut p in added {
            if list.iter().any(|q| q["name"] == p["name"]) {
                continue;
            }
            p["id"] = json!(next);
            next += 1;
            list.push(p);
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    Some((serde_json::to_string(&list).ok()?, next))
}

/// Migration 4: the VO2 max program (docs/research.md, roadmap #53), added
/// after the user's programs unless the list is empty (they deleted every
/// program), unreadable, or one has that name already.
///
/// Frozen: the program is written out here, not read from `seed_programs`.
fn migration_4_vo2_max_program(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds it.
    };
    let next_id = get_setting_str(tx, "program_next_id");
    if let Some((programs, next_id)) = vo2_max_program_v4(&raw, next_id.as_deref()) {
        for (key, value) in [
            ("programs", programs),
            ("program_next_id", next_id.to_string()),
        ] {
            tx.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
        }
    }
    Ok(())
}

/// Migration 4's change to the stored programs JSON; `None` when there is
/// nothing to add or the value can't be read.
fn vo2_max_program_v4(raw: &str, next_id: Option<&str>) -> Option<(String, u32)> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    if list.is_empty() || list.iter().any(|p| p["name"] == "VO2 max") {
        return None;
    }
    let max_id = list
        .iter()
        .filter_map(|p| p["id"].as_u64())
        .max()
        .unwrap_or(0) as u32;
    let id = next_id
        .and_then(|s| s.trim().trim_matches('"').parse::<u32>().ok())
        .unwrap_or(0)
        .max(max_id + 1);
    let step = |minutes: f64, speed: f64, incline: f64| json!({ "duration_minutes": minutes, "speed_kmh": speed, "incline_pct": incline });
    let mut steps = vec![step(5.0, 4.5, 0.0)];
    for _ in 0..4 {
        steps.push(step(4.0, 6.0, 10.0));
        steps.push(step(3.0, 4.0, 0.0));
    }
    steps.push(step(3.0, 3.0, 0.0));
    list.push(json!({
        "id": id,
        "name": "VO2 max",
        "steps": steps,
        "repeat_every_minutes": null,
        "note": "Four hard 4-minute climbs with easy walks between train VO2 max.",
    }));
    Some((serde_json::to_string(&list).ok()?, id + 1))
}

/// Migration 7: heart rate zones on the VO2 max program (roadmap #124): each
/// 4-minute climb holds 85 to 95 % of maximum heart rate. Only a VO2 max the
/// user hasn't touched (migration 4's name, steps, repeat and note) gains them;
/// an edited one, or any other program, is left as it is. Nothing is removed.
///
/// Frozen: the program is written out here, not read from `seed_programs`.
fn migration_7_vo2_max_zones(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds it with zones.
    };
    if let Some(programs) = vo2_max_zones_v7(&raw) {
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('programs', ?1)",
            params![programs],
        )?;
    }
    Ok(())
}

/// Migration 7's change to the stored programs JSON; `None` when there is
/// nothing to change or the value can't be read.
fn vo2_max_zones_v7(raw: &str) -> Option<String> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    // Migration 4's VO2 max, step by step: (minutes, km/h, incline %).
    let mut seeded = vec![(5.0, 4.5, 0.0)];
    for _ in 0..4 {
        seeded.push((4.0, 6.0, 10.0));
        seeded.push((3.0, 4.0, 0.0));
    }
    seeded.push((3.0, 3.0, 0.0));
    let untouched = |p: &Value| {
        let Some(steps) = p["steps"].as_array() else {
            return false;
        };
        p["name"] == "VO2 max"
            && p["repeat_every_minutes"].is_null()
            && p["note"] == "Four hard 4-minute climbs with easy walks between train VO2 max."
            && steps.len() == seeded.len()
            && steps.iter().zip(&seeded).all(|(s, &(min, kmh, pct))| {
                s["duration_minutes"].as_f64() == Some(min)
                    && s["speed_kmh"].as_f64() == Some(kmh)
                    && s["incline_pct"].as_f64() == Some(pct)
                    && s.get("zone").is_none_or(Value::is_null)
            })
    };
    let mut changed = false;
    for p in list.iter_mut().filter(|p| untouched(p)) {
        for s in p["steps"].as_array_mut()? {
            if s["incline_pct"].as_f64() == Some(10.0) {
                s["zone"] = json!({ "low_pct": 85.0, "high_pct": 95.0 });
            }
        }
        changed = true;
    }
    if !changed {
        return None;
    }
    serde_json::to_string(&list).ok()
}

/// Migration 8: the seeded programs, second round (docs/research.md).
///
/// - Workday and Micro-break (#160): an untouched Workday keeps its name,
///   id and plan and gets a new note. An untouched Micro-break is removed
///   when nothing refers to it and Workday is still there. Otherwise it stays
///   as Micro-break at its 2 minutes every 20 with a new note, so a card, a
///   last run or a saved run that points at its id still finds it. Copies
///   the user edited stay as they are.
/// - Interval walk (#161) is added after the user's programs, unless the
///   list is empty (they deleted every program), unreadable, or one has that
///   name already.
/// - Notes (#180): an untouched Post-meal, Focus, Brisk or VO2 max gets its
///   note rewritten to the writing rules; an edited one keeps its text.
///
/// "Untouched" is the name, the plan and the note exactly as migration 3 or
/// `seed_programs` wrote them: a save that changes the plan drops the note,
/// and a rename changes the name.
///
/// Frozen: the values are written out here, not read from `seed_programs`.
fn migration_8_seeded_programs(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds the new list.
    };
    let next_id = get_setting_str(tx, "program_next_id");
    let referenced = referenced_program_ids(tx);
    if let Some((programs, next_id)) = seeded_programs_v8(&raw, next_id.as_deref(), &referenced) {
        for (key, value) in [
            ("programs", programs),
            ("program_next_id", next_id.to_string()),
        ] {
            tx.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
        }
    }
    Ok(())
}

/// The program ids something else keeps: the sit-too-long card's chosen
/// programs, the last program run (the HUD's one-press start) and the saved
/// running, resting, paused or waiting program. Sessions don't record a
/// program, so History never refers to one. A program queued from the card
/// lives in memory only and is gone before a migration can run.
fn referenced_program_ids(conn: &Connection) -> Vec<u32> {
    let mut ids: Vec<u32> = get_setting_str(conn, "seated_program_ids")
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    ids.extend(
        get_setting_str(conn, "program_last_run_id")
            .and_then(|s| s.trim().trim_matches('"').parse::<u32>().ok()),
    );
    ids.extend(
        get_setting_str(conn, "program_active_run")
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|run| run["program_id"].as_u64())
            .and_then(|id| u32::try_from(id).ok()),
    );
    ids
}

/// A seeded single-step program as migration 3 wrote it: (minutes, km/h,
/// incline %) for its one step, its repeat and its note.
struct SeedV3 {
    name: &'static str,
    step: (Option<f64>, f64, f64),
    repeat: Option<f64>,
    note: &'static str,
}

impl SeedV3 {
    /// `p` is this seed exactly as shipped: no edit, no rename, no zone.
    fn matches(&self, p: &serde_json::Value) -> bool {
        use serde_json::Value;
        let num = |v: &Value, x: Option<f64>| match x {
            None => v.is_null(),
            Some(x) => v.as_f64().is_some_and(|f| (f - x).abs() < 1e-3),
        };
        let (min, kmh, pct) = self.step;
        p["name"] == self.name
            && p["note"] == self.note
            && num(&p["repeat_every_minutes"], self.repeat)
            && p["steps"].as_array().is_some_and(|s| {
                s.len() == 1
                    && num(&s[0]["duration_minutes"], min)
                    && num(&s[0]["speed_kmh"], Some(kmh))
                    && num(&s[0]["incline_pct"], Some(pct))
                    && s[0].get("zone").is_none_or(Value::is_null)
            })
    }
}

const WORKDAY_V3: SeedV3 = SeedV3 {
    name: "Workday",
    step: (Some(5.0), 3.0, 5.0),
    repeat: Some(30.0),
    note: "Five minutes every half hour offsets long sitting.",
};
const MICRO_BREAK_V3: SeedV3 = SeedV3 {
    name: "Micro-break",
    step: (Some(2.0), 3.2, 0.0),
    repeat: Some(20.0),
    note: "Two easy minutes every 20 lower blood sugar after meals.",
};
const POST_MEAL_V3: SeedV3 = SeedV3 {
    name: "Post-meal",
    step: (Some(10.0), 4.0, 5.0),
    repeat: None,
    note: "A walk soon after eating blunts the rise in blood sugar.",
};
const FOCUS_V3: SeedV3 = SeedV3 {
    name: "Focus",
    step: (None, 2.0, 0.0),
    repeat: None,
    note: "Slow and flat, so typing and thinking stay steady.",
};
const BRISK_V3: SeedV3 = SeedV3 {
    name: "Brisk",
    step: (Some(30.0), 5.0, 0.0),
    repeat: None,
    note: "Moderate walking toward the weekly 150 minutes.",
};

/// Migration 4's VO2 max as shipped: its name, steps and note, with the
/// climbs' 85 to 95 % zones from migration 7 or `seed_programs`, or no zones
/// at all.
fn vo2_max_untouched_v8(p: &serde_json::Value) -> bool {
    use serde_json::Value;
    let mut seeded = vec![(5.0, 4.5, 0.0)];
    for _ in 0..4 {
        seeded.push((4.0, 6.0, 10.0));
        seeded.push((3.0, 4.0, 0.0));
    }
    seeded.push((3.0, 3.0, 0.0));
    let Some(steps) = p["steps"].as_array() else {
        return false;
    };
    let zone_ok = |s: &Value, climb: bool| {
        let z = &s["zone"];
        z.is_null()
            || (climb
                && z["low_pct"].as_f64() == Some(85.0)
                && z["high_pct"].as_f64() == Some(95.0))
    };
    p["name"] == "VO2 max"
        && p["repeat_every_minutes"].is_null()
        && p["note"] == "Four hard 4-minute climbs with easy walks between train VO2 max."
        && steps.len() == seeded.len()
        && steps.iter().zip(&seeded).all(|(s, &(min, kmh, pct))| {
            s["duration_minutes"].as_f64() == Some(min)
                && s["speed_kmh"].as_f64() == Some(kmh)
                && s["incline_pct"].as_f64() == Some(pct)
                && zone_ok(s, pct > 0.0)
        })
}

const WORKDAY_NOTE_V8: &str = "Five easy minutes every half hour keep the body online.";
const MICRO_BREAK_NOTE_V8: &str = "Two easy minutes every 20 keep the body moving.";

/// Migration 8's change to the stored programs JSON; `None` when there is
/// nothing to change or the value can't be read. `referenced` lists the ids
/// something else keeps (`referenced_program_ids`).
fn seeded_programs_v8(
    raw: &str,
    next_id: Option<&str>,
    referenced: &[u32],
) -> Option<(String, u32)> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    let was_empty = list.is_empty();
    // Taken before anything is removed, so a removed id is never handed out
    // again.
    let max_id = list
        .iter()
        .filter_map(|p| p["id"].as_u64())
        .max()
        .unwrap_or(0) as u32;
    let mut next = next_id
        .and_then(|s| s.trim().trim_matches('"').parse::<u32>().ok())
        .unwrap_or(0)
        .max(max_id + 1);
    let mut changed = false;

    // Workday and Micro-break (#160).
    let workday = list.iter().position(|p| WORKDAY_V3.matches(p));
    if let Some(i) = workday {
        list[i]["note"] = json!(WORKDAY_NOTE_V8);
        changed = true;
    }
    if let Some(i) = list.iter().position(|p| MICRO_BREAK_V3.matches(p)) {
        let in_use = list[i]["id"]
            .as_u64()
            .is_some_and(|id| referenced.iter().any(|&r| u64::from(r) == id));
        // Removed only when nothing points at it and Workday is still there;
        // with Workday edited or deleted, the user's only break program
        // stays, under its own name.
        if in_use || workday.is_none() {
            list[i]["note"] = json!(MICRO_BREAK_NOTE_V8);
        } else {
            list.remove(i);
        }
        changed = true;
    }

    // Notes (#180): each untouched seed's note in the writing rules' words.
    // An edited program has no note or another name, so it is skipped.
    for (seed, note) in [
        (
            POST_MEAL_V3,
            "Walking soon after a meal blunts the rise in blood sugar.",
        ),
        (
            FOCUS_V3,
            "A slow, flat walk keeps typing and thinking steady.",
        ),
        (
            BRISK_V3,
            "Thirty brisk minutes count toward a weekly 150 of moderate activity.",
        ),
    ] {
        for p in list.iter_mut().filter(|p| seed.matches(p)) {
            p["note"] = json!(note);
            changed = true;
        }
    }
    for p in list.iter_mut().filter(|p| vo2_max_untouched_v8(p)) {
        p["note"] = json!("Four hard climbs of four minutes, split by easy walks, train VO2 max.");
        changed = true;
    }

    // Interval walk (#161): added after the user's programs, unless the list
    // was empty (they deleted every program) or one has that name already.
    if !was_empty && !list.iter().any(|p| p["name"] == "Interval walk") {
        let step = |minutes: f64, speed: f64, incline: f64| json!({ "duration_minutes": minutes, "speed_kmh": speed, "incline_pct": incline });
        let mut steps = vec![step(5.0, 4.0, 0.0)];
        for _ in 0..5 {
            steps.push(step(3.0, 6.0, 5.0));
            steps.push(step(3.0, 3.5, 0.0));
        }
        list.push(json!({
            "id": next,
            "name": "Interval walk",
            "steps": steps,
            "repeat_every_minutes": null,
            "note": "Five rounds alternate three brisk minutes with three easy ones.",
        }));
        next += 1;
        changed = true;
    }

    if !changed {
        return None;
    }
    Some((serde_json::to_string(&list).ok()?, next))
}

/// Migration 9: calibration points per treadmill (#165). The points were one
/// app-wide `calibrationPoints` value; they now live under
/// `calibrationPoints:<id>`, like DECK_PROFILE and the belt loop, so a second
/// treadmill reads as never calibrated and gets the first-connect offer.
///
/// Why a migration and not lazy adoption (DECK_PROFILE's way, where the first
/// treadmill to connect takes the old value): the points were measured on the
/// treadmill saved now, and another treadmill may be the first to connect
/// after the update. Moving them here ties them to the saved one, once, after
/// the pre-migration backup. With no saved treadmill there is no one to give
/// them to: they stay under the old key, and the first treadmill to connect
/// adopts them (`calibration::switch_belt`), as DECK_PROFILE does, since
/// points typed in before any connection were meant for that treadmill.
///
/// Frozen: the id is normalized here the way `bluetooth::profile_device_id`
/// did when this shipped, not by calling it. A key already there for the
/// treadmill is kept, and the old value is then left alone.
fn migration_9_points_per_treadmill(tx: &Transaction) -> rusqlite::Result<()> {
    let (Some(device), Some(points)) = (
        get_setting_str(tx, "lastDeviceId"),
        get_setting_str(tx, "calibrationPoints"),
    ) else {
        return Ok(());
    };
    let Some(id) = treadmill_id_v9(&device) else {
        return Ok(());
    };
    let key = format!("calibrationPoints:{id}");
    if get_setting_str(tx, &key).is_some() {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)",
        params![key, points],
    )?;
    tx.execute("DELETE FROM settings WHERE key = 'calibrationPoints'", [])?;
    Ok(())
}

/// Migration 9's copy of `bluetooth::profile_device_id`: the saved id (maybe
/// JSON-quoted) without separators, upper case, its last 12 characters (a
/// Bluetooth address is 6 bytes, 12 hex digits). None for a blank id.
fn treadmill_id_v9(saved: &str) -> Option<String> {
    let id = saved
        .trim()
        .trim_matches('"')
        .replace([':', '-'], "")
        .to_uppercase();
    if id.is_empty() {
        return None;
    }
    let skip = id.chars().count().saturating_sub(12);
    Some(id.chars().skip(skip).collect())
}

/// Migration 10: step kinds on the seeded programs (#235). Each seeded program
/// still exactly as migration 8 or `seed_programs` left it (name, note,
/// repeat, every step's minutes, speed, incline and zone, and no step with a
/// kind) gets its kinds: the one-step programs WALK, VO2 max and Interval walk
/// WARM_UP, then INTERVAL and REST in turn (VO2 max ends on COOL_DOWN). An
/// edited program, or one with a kind already, is left as it is.
///
/// Frozen: the values are written out here, not read from `seed_programs`.
fn migration_10_step_kinds(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds them with kinds.
    };
    if let Some(programs) = step_kinds_v10(&raw) {
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('programs', ?1)",
            params![programs],
        )?;
    }
    Ok(())
}

/// One step of a seeded program as migration 8 left it: minutes (None runs
/// until ended), km/h, incline %, whether it holds VO2 max's 85 to 95 % zone,
/// and the kind migration 10 gives it.
type SeedStepV10 = (Option<f64>, f64, f64, bool, &'static str);

/// Every seeded program as migration 8 or `seed_programs` left it: name,
/// repeat, note and steps.
fn seeds_v10() -> Vec<(&'static str, Option<f64>, &'static str, Vec<SeedStepV10>)> {
    let walk = |min: Option<f64>, kmh: f64, pct: f64| vec![(min, kmh, pct, false, "walk")];
    let mut vo2 = vec![(Some(5.0), 4.5, 0.0, false, "warm_up")];
    for _ in 0..4 {
        vo2.push((Some(4.0), 6.0, 10.0, true, "interval"));
        vo2.push((Some(3.0), 4.0, 0.0, false, "rest"));
    }
    vo2.push((Some(3.0), 3.0, 0.0, false, "cool_down"));
    let mut interval = vec![(Some(5.0), 4.0, 0.0, false, "warm_up")];
    for _ in 0..5 {
        interval.push((Some(3.0), 6.0, 5.0, false, "interval"));
        interval.push((Some(3.0), 3.5, 0.0, false, "rest"));
    }
    vec![
        (
            "Post-meal",
            None,
            "Walking soon after a meal blunts the rise in blood sugar.",
            walk(Some(10.0), 4.0, 5.0),
        ),
        (
            "Workday",
            Some(30.0),
            "Five easy minutes every half hour keep the body online.",
            walk(Some(5.0), 3.0, 5.0),
        ),
        (
            "Micro-break",
            Some(20.0),
            "Two easy minutes every 20 keep the body moving.",
            walk(Some(2.0), 3.2, 0.0),
        ),
        (
            "Focus",
            None,
            "A slow, flat walk keeps typing and thinking steady.",
            walk(None, 2.0, 0.0),
        ),
        (
            "Brisk",
            None,
            "Thirty brisk minutes count toward a weekly 150 of moderate activity.",
            walk(Some(30.0), 5.0, 0.0),
        ),
        (
            "VO2 max",
            None,
            "Four hard climbs of four minutes, split by easy walks, train VO2 max.",
            vo2,
        ),
        (
            "Interval walk",
            None,
            "Five rounds alternate three brisk minutes with three easy ones.",
            interval,
        ),
    ]
}

/// Migration 10's change to the stored programs JSON; `None` when there is
/// nothing to change or the value can't be read.
fn step_kinds_v10(raw: &str) -> Option<String> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    let num = |v: &Value, x: Option<f64>| match x {
        None => v.is_null(),
        Some(x) => v.as_f64().is_some_and(|f| (f - x).abs() < 1e-3),
    };
    let zone_ok = |s: &Value, climb: bool| {
        let z = &s["zone"];
        if !climb {
            return z.is_null();
        }
        z["low_pct"].as_f64() == Some(85.0)
            && z["high_pct"].as_f64() == Some(95.0)
            && z.get("trim").is_none_or(Value::is_null)
    };
    let seeds = seeds_v10();
    let mut changed = false;
    for p in list.iter_mut() {
        let Some((_, _, _, seed)) = seeds.iter().find(|(name, repeat, note, steps)| {
            p["name"] == *name
                && p["note"] == *note
                && num(&p["repeat_every_minutes"], *repeat)
                && p["steps"].as_array().is_some_and(|s| {
                    s.len() == steps.len()
                        && s.iter().zip(steps).all(|(s, &(min, kmh, pct, climb, _))| {
                            num(&s["duration_minutes"], min)
                                && num(&s["speed_kmh"], Some(kmh))
                                && num(&s["incline_pct"], Some(pct))
                                && zone_ok(s, climb)
                                && s.get("kind").is_none_or(Value::is_null)
                        })
                })
        }) else {
            continue;
        };
        for (s, &(_, _, _, _, kind)) in p["steps"].as_array_mut()?.iter_mut().zip(seed) {
            s["kind"] = json!(kind);
        }
        changed = true;
    }
    if !changed {
        return None;
    }
    serde_json::to_string(&list).ok()
}

/// #233: the seeded VO2 max's COOL_DOWN ends on heart rate, at or under 60 %
/// of max for 30 s once its minutes are done (docs/research.md, one target for
/// every cool-down). Only a VO2 max exactly as migration 10 or `seed_programs`
/// left it (name, note, repeat, every step's minutes, speed, incline, zone and
/// kind, and no step with a pulse target yet) gets the target, and its note
/// moves to the one that says so. An edited copy is left as it is.
///
/// Frozen: the values are written out here, not read from `seed_programs`.
fn migration_11_cool_down_pulse(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds the target.
    };
    if let Some(programs) = cool_down_pulse_v11(&raw) {
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('programs', ?1)",
            params![programs],
        )?;
    }
    Ok(())
}

const VO2_MAX_NOTE_V10: &str =
    "Four hard climbs of four minutes, split by easy walks, train VO2 max.";
const VO2_MAX_NOTE_V11: &str =
    "Four hard climbs train VO2 max, and the last walk ends on heart rate.";

/// Migration 11's change to the stored programs JSON; `None` when there is
/// nothing to change or the value can't be read.
fn cool_down_pulse_v11(raw: &str) -> Option<String> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    // VO2 max's steps as migration 10 left them: minutes, km/h, incline %,
    // whether the step holds the 85 to 95 % zone, and its kind.
    let mut seed = vec![(5.0, 4.5, 0.0, false, "warm_up")];
    for _ in 0..4 {
        seed.push((4.0, 6.0, 10.0, true, "interval"));
        seed.push((3.0, 4.0, 0.0, false, "rest"));
    }
    seed.push((3.0, 3.0, 0.0, false, "cool_down"));
    let num = |v: &Value, x: f64| v.as_f64().is_some_and(|f| (f - x).abs() < 1e-3);
    let zone_ok = |s: &Value, climb: bool| {
        let z = &s["zone"];
        if !climb {
            return z.is_null();
        }
        z["low_pct"].as_f64() == Some(85.0)
            && z["high_pct"].as_f64() == Some(95.0)
            && z.get("trim").is_none_or(Value::is_null)
    };
    let mut changed = false;
    for p in list.iter_mut() {
        let untouched = p["name"] == "VO2 max"
            && p["note"] == VO2_MAX_NOTE_V10
            && p["repeat_every_minutes"].is_null()
            && p["steps"].as_array().is_some_and(|s| {
                s.len() == seed.len()
                    && s.iter()
                        .zip(&seed)
                        .all(|(s, &(min, kmh, pct, climb, kind))| {
                            num(&s["duration_minutes"], min)
                                && num(&s["speed_kmh"], kmh)
                                && num(&s["incline_pct"], pct)
                                && zone_ok(s, climb)
                                && s["kind"] == kind
                                && s.get("pulse_end").is_none_or(Value::is_null)
                        })
            });
        if !untouched {
            continue;
        }
        let last = p["steps"].as_array_mut()?.last_mut()?;
        last["pulse_end"] = json!({ "below_pct": 60.0 });
        p["note"] = json!(VO2_MAX_NOTE_V11);
        changed = true;
    }
    if !changed {
        return None;
    }
    serde_json::to_string(&list).ok()
}

/// Migration 12: PC time walked. Each desk day keeps its active PC seconds (input
/// within the last minute) and how many of them the belt was running, so a
/// restart (auto-update reinstalls the app several times a day) carries on
/// with today's counts. Days recorded before have 0 for both.
fn migration_12_pc_walk_share(tx: &Transaction) -> rusqlite::Result<()> {
    for column in ["active_s", "walked_s"] {
        if !has_column(tx, "desk_days", column)? {
            tx.execute_batch(&format!(
                "ALTER TABLE desk_days ADD COLUMN {} INTEGER NOT NULL DEFAULT 0",
                column
            ))?;
        }
    }
    Ok(())
}

/// Migration 13: Labs, typing by speed (#250). A sample that closes a full
/// minute of walking with the Labs switch on keeps how many keys were pressed
/// in that minute (a count only, never which keys); every other sample, and
/// every older one, stays NULL. The partial index keeps the "recent walks with
/// counts" lookup off a scan of every sample ever saved.
fn migration_13_key_presses(tx: &Transaction) -> rusqlite::Result<()> {
    if !has_column(tx, "samples", "key_presses")? {
        tx.execute_batch("ALTER TABLE samples ADD COLUMN key_presses INTEGER DEFAULT NULL")?;
    }
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_samples_key_presses
         ON samples(session_id) WHERE key_presses IS NOT NULL",
    )
}

/// Migration 14: today's timeline. Each desk day keeps its 5-minute slots of
/// active and walked PC seconds as text (`pc_walk_share::encode_slots`), so a
/// restart keeps the morning's shape. Days recorded before have none.
fn migration_14_today_slots(tx: &Transaction) -> rusqlite::Result<()> {
    if !has_column(tx, "desk_days", "slots")? {
        tx.execute_batch("ALTER TABLE desk_days ADD COLUMN slots TEXT NOT NULL DEFAULT ''")?;
    }
    Ok(())
}

/// Migration 15: the program a walk ran (issue #260), for the Strava template's
/// `{program}` field. NULL for a walk without a program and for every walk
/// saved before, so older walks read as before.
fn migration_15_session_program(tx: &Transaction) -> rusqlite::Result<()> {
    if !has_column(tx, "sessions", "program_name")? {
        tx.execute_batch("ALTER TABLE sessions ADD COLUMN program_name TEXT DEFAULT NULL")?;
    }
    Ok(())
}

/// Migration 16: a `(session_id, timestamp)` index on samples (issue #277).
/// Reading a walk back orders its samples by time, so the index hands them over
/// in order instead of sorting them. It also serves every lookup by session
/// alone, so the single-column index it replaces is dropped.
fn migration_16_samples_session_time(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_samples_session_time ON samples(session_id, timestamp);
         DROP INDEX IF EXISTS idx_samples_session;",
    )
}

/// Migration 17: settings no code reads (#426). Older builds left them, and
/// some sit next to the key that runs now under another name
/// (`stravaDailyRollupEnabled` next to `strava_daily_rollup_enabled`,
/// `shiftEndTime` next to `shift_end_time`, `sedentaryThresholdMinutes` next
/// to `seated_minutes`, `sessionMergeThresholdMinutes` next to
/// `session_merge_threshold_minutes`). The values that run now stay: only the
/// unread keys go, and with them the old automation's rows in
/// `automation_state`. The database is copied to `backups/` first, as before
/// every migration.
///
/// Frozen: the keys are written out here, so the migration deletes the same
/// keys whatever later builds read.
fn migration_17_dead_settings(tx: &Transaction) -> rusqlite::Result<()> {
    for key in DEAD_SETTINGS_V17 {
        tx.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
    }
    for key in OLD_AUTOMATION_STATE_V17 {
        tx.execute("DELETE FROM automation_state WHERE key = ?1", params![key])?;
    }
    Ok(())
}

/// The settings keys migration 17 deletes: none is read by any code (Rust or
/// the windows) at the time of the migration. `RETIRED_KEYS` are left to
/// `save_config`, which deletes them already.
const DEAD_SETTINGS_V17: [&str; 14] = [
    // The old automation, which no code runs any more.
    "automationEnabled",
    "automationInterval",
    "automationTargetIncline",
    "automationTargetSpeed",
    "automationWalkDuration",
    // Read only inside the calibration points' JSON (a serde alias), never
    // as a setting of its own.
    "distanceScale",
    // GROUND_TRUTH's Labs switch; the guided walk is always on now.
    "labs_calibration_wizard",
    "lastLinkType",
    "sedentaryThresholdMinutes",
    "sessionMergeThresholdMinutes",
    "shiftEndTime",
    "stepSource",
    "stravaDailyRollupEnabled",
    "stravaEnabled",
];

/// The old automation's runtime rows in `automation_state`.
const OLD_AUTOMATION_STATE_V17: [&str; 7] = [
    "active",
    "interval",
    "mode",
    "nextEvent",
    "targetIncline",
    "targetSpeed",
    "walkDuration",
];

/// Migration 18: the belt's own share of a walk (#426). A walk-away's stop
/// cuts the walk where the walk-away began (`cut_session`), but the
/// belt really ran those minutes: `belt_extra_meters` and
/// `belt_extra_seconds` keep what was cut, so LIFETIME_ODOMETER and the
/// belt-service count (`lifetime_totals`, `usage_since`) still add it. Zero
/// for every walk not cut.
fn migration_18_belt_extra(tx: &Transaction) -> rusqlite::Result<()> {
    for (column, decl) in [
        ("belt_extra_meters", "REAL DEFAULT 0"),
        ("belt_extra_seconds", "INTEGER DEFAULT 0"),
    ] {
        if !has_column(tx, "sessions", column)? {
            tx.execute_batch(&format!(
                "ALTER TABLE sessions ADD COLUMN {} {}",
                column, decl
            ))?;
        }
    }
    Ok(())
}

/// Migration 21: a walk's steps come from the deck's footfall sensor (#467).
/// `raw_steps` becomes the deck's own count, like `raw_speed` and
/// `raw_distance`, and the distance/stride estimate gets a column of its own,
/// `estimated_steps`, in `sessions` and `samples`. Every row saved before
/// this held the estimate in `raw_steps` and no deck count: the estimate
/// moves to `estimated_steps` and `raw_steps` becomes 0. `steps` stays as it
/// was.
fn migration_21_deck_steps(tx: &Transaction) -> rusqlite::Result<()> {
    for table in ["sessions", "samples"] {
        if has_column(tx, table, "estimated_steps")? {
            continue;
        }
        tx.execute_batch(&format!(
            "ALTER TABLE {table} ADD COLUMN estimated_steps REAL DEFAULT 0"
        ))?;
        // A table from a very old build may have no `raw_steps` to move.
        if has_column(tx, table, "raw_steps")? {
            tx.execute_batch(&format!(
                "UPDATE {table} SET estimated_steps = COALESCE(raw_steps, 0), raw_steps = 0"
            ))?;
        }
    }
    Ok(())
}

/// Migration 22: cadence from the deck's footfall sensor (#472). Each sample
/// keeps the steps a minute in that second (`footfall::FootfallTracker::cadence_spm`)
/// and each session its average over the samples that have one. Both stay
/// NULL on a deck that counts nothing and for every walk saved before, so
/// those read as before.
fn migration_22_cadence(tx: &Transaction) -> rusqlite::Result<()> {
    for (table, column) in [("samples", "cadence"), ("sessions", "avg_cadence")] {
        if !has_column(tx, table, column)? {
            tx.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {column} INTEGER DEFAULT NULL"
            ))?;
        }
    }
    Ok(())
}

/// Migration 20: the sit-too-long nudge moves from 30 to 20 minutes if it is
/// still at 30 (the old default; the settings page saves it with every change,
/// so a stored 30 is treated as never chosen). Any other value is kept
/// (docs/research.md, Idle nudge).
fn migration_20_seated_twenty(tx: &Transaction) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE settings SET value = '20'
         WHERE key = 'seated_minutes' AND trim(value, ' \"') = '30'",
        [],
    )?;
    Ok(())
}

/// Migration 23: ALTITUDE_GAIN, metres climbed per walk (`sessions.climb_m`),
/// so History shows it without reading every sample. The engine writes it
/// from now on; every walk saved before gets it from its samples, read the
/// way a Strava upload reads them (`strava_plan::session_climb_m`), so the
/// two agree. A walk that never went uphill keeps 0.
///
/// Frozen: only the columns that exist at migration 23 are read.
fn migration_23_session_climb(tx: &Transaction) -> rusqlite::Result<()> {
    if !has_column(tx, "sessions", "climb_m")? {
        tx.execute_batch("ALTER TABLE sessions ADD COLUMN climb_m REAL DEFAULT 0")?;
    }
    let uphill: Vec<(i64, f64)> = {
        let mut stmt = tx.prepare(
            "SELECT id, COALESCE(distance_meters, 0) FROM sessions
             WHERE id IN (SELECT DISTINCT session_id FROM samples WHERE incline > 0)",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut read = tx.prepare(
        "SELECT timestamp, speed, incline, distance FROM samples
         WHERE session_id = ?1 ORDER BY timestamp ASC",
    )?;
    let mut write = tx.prepare("UPDATE sessions SET climb_m = ?1 WHERE id = ?2")?;
    for (id, distance_m) in uphill {
        let samples = read
            .query_map(params![id], |r| {
                Ok(Sample {
                    timestamp: r.get(0)?,
                    speed: r.get::<_, Option<f32>>(1)?.unwrap_or(0.0),
                    incline: r.get::<_, Option<f32>>(2)?.unwrap_or(0.0),
                    distance: r.get::<_, Option<f32>>(3)?.unwrap_or(0.0),
                    // Frozen at v21: only the columns read above, so a later
                    // field on `Sample` never changes the migration.
                    ..Default::default()
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let climb = crate::strava_plan::session_climb_m(distance_m, &samples);
        write.execute(params![climb, id])?;
    }
    Ok(())
}

/// Migration 24: the copy pass on two seeded notes. Workday's said "the
/// body" and VO2 max's had a comma before "and"; each moves to the seed's new
/// words. A save that changes a program's steps or repeat drops its note, so
/// a stored note still equal to the old seed note (with the seed's name) is an
/// untouched seed; any other note is the user's and stays.
///
/// Frozen: the old and new notes are written out here, not read from
/// `seed_programs`.
fn migration_24_seed_note_copy(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds the new notes.
    };
    if let Some(programs) = seed_note_copy_v24(&raw) {
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('programs', ?1)",
            params![programs],
        )?;
    }
    Ok(())
}

const WORKDAY_NOTE_V24: &str = "Five easy minutes every 20 keep your body online.";
const VO2_MAX_NOTE_V24: &str = "Four hard climbs train VO2 max and heart rate ends the walk.";

/// Migration 24's change to the stored programs JSON; `None` when there is
/// nothing to change or the value can't be read.
fn seed_note_copy_v24(raw: &str) -> Option<String> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    let mut changed = false;
    for p in list.iter_mut() {
        let new = match (p["name"].as_str(), p["note"].as_str()) {
            (Some("Workday"), Some(WORKDAY_NOTE_V19)) => WORKDAY_NOTE_V24,
            (Some("VO2 max"), Some(VO2_MAX_NOTE_V11)) => VO2_MAX_NOTE_V24,
            _ => continue,
        };
        p["note"] = json!(new);
        changed = true;
    }
    if !changed {
        return None;
    }
    serde_json::to_string(&list).ok()
}

/// A random version 4 UUID in SQL (`xxxxxxxx-xxxx-4xxx-Yxxx-xxxxxxxxxxxx`,
/// Y one of 8, 9, a, b), so migration 25's backfill and its insert trigger
/// need no Rust. Frozen with migration 25.
const SQL_UUID_V4_V25: &str = "lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) \
    || '-4' || substr(lower(hex(randomblob(2))), 2) || '-' \
    || substr('89ab', 1 + (abs(random()) % 4), 1) || substr(lower(hex(randomblob(2))), 2) \
    || '-' || lower(hex(randomblob(6)))";

/// Migration 25: DATA_HAVEN's walk backup (#552).
///
/// - `sessions.cloud_id`: the walk's id in the cloud (`users/{uid}/sessions/{cloud_id}`),
///   a UUID. Every walk saved before gets one now; the `sessions_cloud_id` trigger gives
///   each new row one as it is written, whatever path writes it. Unique, so two walks
///   can never share a cloud document.
/// - `sessions.cloud_synced_ms`: when the walk last reached the cloud; NULL until it
///   has (History's backed-up marker, and what BACK UP HISTORY picks).
/// - `sessions.cloud_chunks`: how many sample chunks the cloud holds for the walk, so a
///   shorter upload (a walk cut after a walk-away) or a delete removes the rest.
/// - `cloud_outbox`: walks waiting to upload, one row per cloud id (the desktop's
///   `data_haven/outbox.rs` has the rules). It outlives a deleted walk, whose tombstone waits here.
fn migration_25_cloud_backup(tx: &Transaction) -> rusqlite::Result<()> {
    for (column, decl) in [
        ("cloud_id", "TEXT DEFAULT NULL"),
        ("cloud_synced_ms", "INTEGER DEFAULT NULL"),
        ("cloud_chunks", "INTEGER DEFAULT 0"),
    ] {
        if !has_column(tx, "sessions", column)? {
            tx.execute_batch(&format!("ALTER TABLE sessions ADD COLUMN {column} {decl}"))?;
        }
    }
    tx.execute_batch(&format!(
        "UPDATE sessions SET cloud_id = {SQL_UUID_V4_V25} WHERE cloud_id IS NULL;
         CREATE UNIQUE INDEX IF NOT EXISTS idx_sessions_cloud_id ON sessions(cloud_id);
         CREATE TRIGGER IF NOT EXISTS sessions_cloud_id AFTER INSERT ON sessions
           WHEN NEW.cloud_id IS NULL
           BEGIN
             UPDATE sessions SET cloud_id = {SQL_UUID_V4_V25} WHERE id = NEW.id;
           END;
         CREATE TABLE IF NOT EXISTS cloud_outbox (
           cloud_id TEXT PRIMARY KEY,
           session_id INTEGER,
           kind TEXT NOT NULL,
           history INTEGER NOT NULL DEFAULT 0,
           rev INTEGER NOT NULL DEFAULT 1,
           queued_ms INTEGER NOT NULL,
           attempts INTEGER NOT NULL DEFAULT 0,
           next_try_ms INTEGER NOT NULL DEFAULT 0,
           last_error TEXT DEFAULT NULL,
           tombstone TEXT DEFAULT NULL
         );"
    ))?;
    Ok(())
}

/// Migration 26: DATA_HAVEN sync (#554, #553).
///
/// - `sessions.source_device_id`: the cloud's `sourceDeviceId` of a walk another device
///   recorded and this one pulled from the cloud; NULL for every walk recorded here. The
///   odometer, the belt reminder, a resumed walk and Strava's auto-sync read only the
///   NULL rows.
/// - `sessions.cloud_updated_ms`: the `updatedAtMs` of the cloud copy this row last
///   matched, so a pull applies only newer copies.
/// - `cloud_devices`: the names of the user's devices (`users/{uid}/devices`), for
///   History's line under a walk from another device.
/// - `cloud_items`: what the last sync of a program, a treadmill or the personal settings
///   held (`hash` of its synced content, `synced_ms` its `updatedAtMs`), and when a local
///   change was first seen (`dirty_ms`), for last-writer-wins.
fn migration_26_cloud_sync(tx: &Transaction) -> rusqlite::Result<()> {
    for (column, decl) in [
        ("source_device_id", "TEXT DEFAULT NULL"),
        ("cloud_updated_ms", "INTEGER DEFAULT NULL"),
    ] {
        if !has_column(tx, "sessions", column)? {
            tx.execute_batch(&format!("ALTER TABLE sessions ADD COLUMN {column} {decl}"))?;
        }
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS cloud_devices (
           device_id TEXT PRIMARY KEY,
           name TEXT NOT NULL,
           updated_ms INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS cloud_items (
           kind TEXT NOT NULL,
           cloud_id TEXT NOT NULL,
           local_key TEXT,
           hash TEXT NOT NULL DEFAULT '',
           synced_ms INTEGER NOT NULL DEFAULT 0,
           dirty_ms INTEGER DEFAULT NULL,
           PRIMARY KEY (kind, cloud_id)
         );",
    )?;
    Ok(())
}

type Migration = fn(&Transaction) -> rusqlite::Result<()>;

/// Append new migrations at the end; never reorder or edit a shipped one.
/// `PRAGMA user_version` is the count of migrations already applied.
const MIGRATIONS: &[Migration] = &[
    migration_1_baseline,
    migration_2_indexes,
    migration_3_research_programs,
    migration_4_vo2_max_program,
    migration_5_desk_days,
    migration_6_heart_rate,
    migration_7_vo2_max_zones,
    migration_8_seeded_programs,
    migration_9_points_per_treadmill,
    migration_10_step_kinds,
    migration_11_cool_down_pulse,
    migration_12_pc_walk_share,
    migration_13_key_presses,
    migration_14_today_slots,
    migration_15_session_program,
    migration_16_samples_session_time,
    migration_17_dead_settings,
    migration_18_belt_extra,
    migration_19_workday_every_20,
    migration_20_seated_twenty,
    migration_21_deck_steps,
    migration_22_cadence,
    migration_23_session_climb,
    migration_24_seed_note_copy,
    migration_25_cloud_backup,
    migration_26_cloud_sync,
    migration_27_limits_per_treadmill,
    migration_28_session_program_ids,
    migration_29_vo2_max_zone_tilt,
    migration_30_zone_2_program,
];

/// Migration 30: the Zone 2 program (docs/research.md): 40 minutes that hold
/// 70 to 75 % of maximum heart rate with the treadmill's full reach. Added
/// after the user's programs unless the list is empty (they deleted every
/// program), unreadable, or one has that name already, as migration 4 added
/// VO2 max.
///
/// One namesake is ours: DATA_HAVEN may have brought the seeded program here
/// from an updated device while this one still ran a build that doesn't know
/// `reach` and so dropped it. A Zone 2 with the seed's own note (a save that
/// changes the plan drops the note) and its zone gets the reach back.
///
/// Frozen: the program is written out here, not read from `seed_programs`.
fn migration_30_zone_2_program(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds it.
    };
    let next_id = get_setting_str(tx, "program_next_id");
    if let Some((programs, next_id)) = zone_2_program_v30(&raw, next_id.as_deref()) {
        for (key, value) in [
            ("programs", programs),
            ("program_next_id", next_id.to_string()),
        ] {
            tx.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
        }
    }
    Ok(())
}

const ZONE_2_NOTE_V30: &str = "Speed and incline follow your pulse to hold zone 2 for 40 minutes.";

/// Migration 30's change to the stored programs JSON and the next free id;
/// `None` when there is nothing to change or the value can't be read.
fn zone_2_program_v30(raw: &str, next_id: Option<&str>) -> Option<(String, u32)> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    if list.is_empty() {
        return None;
    }
    let max_id = list
        .iter()
        .filter_map(|p| p["id"].as_u64())
        .max()
        .unwrap_or(0) as u32;
    let id = next_id
        .and_then(|s| s.trim().trim_matches('"').parse::<u32>().ok())
        .unwrap_or(0)
        .max(max_id + 1);
    let named = |p: &Value| {
        p["name"]
            .as_str()
            .is_some_and(|n| n.trim().eq_ignore_ascii_case("zone 2"))
    };
    if list.iter().any(named) {
        let mut changed = false;
        for p in list
            .iter_mut()
            .filter(|p| named(p) && p["note"] == ZONE_2_NOTE_V30)
        {
            let zone = &mut p["steps"][1]["zone"];
            if zone["low_pct"].as_f64() == Some(70.0)
                && zone["high_pct"].as_f64() == Some(75.0)
                && zone["trim"] == "both"
                && zone.get("reach").is_none_or(Value::is_null)
            {
                zone["reach"] = json!("full");
                changed = true;
            }
        }
        return changed
            .then(|| serde_json::to_string(&list).ok())
            .flatten()
            .map(|programs| (programs, id));
    }
    list.push(json!({
        "id": id,
        "name": "Zone 2",
        "steps": [
            { "duration_minutes": 5.0, "speed_kmh": 4.5, "incline_pct": 0.0, "kind": "warm_up" },
            {
                "duration_minutes": 40.0,
                "speed_kmh": 4.5,
                "incline_pct": 4.0,
                "zone": { "low_pct": 70.0, "high_pct": 75.0, "trim": "both", "reach": "full" },
                "kind": "walk",
            },
            {
                "duration_minutes": 5.0,
                "speed_kmh": 3.0,
                "incline_pct": 0.0,
                "kind": "cool_down",
                "pulse_end": { "below_pct": 60.0 },
            },
        ],
        "repeat_every_minutes": null,
        "note": ZONE_2_NOTE_V30,
    }));
    Some((serde_json::to_string(&list).ok()?, id + 1))
}

/// Migration 29: ZONE_TILT left Labs, and the seeded VO2 max's four climbs
/// hold their 85 to 95 % zone with incline and speed (`ZoneTrim::Both`):
/// the climbs are incline work already, so the zone moves the incline first,
/// within 2 % of the climb's 10 %, then the speed. Only a VO2 max exactly as
/// `seed_programs` and migrations 11 and 24 left it (name, note, repeat,
/// every step's minutes, speed, incline, zone, kind and pulse target, no
/// trim on any zone) gets it. An edited copy is left as it is.
///
/// Frozen: the values are written out here, not read from `seed_programs`.
fn migration_29_vo2_max_zone_tilt(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds the climbs on both.
    };
    if let Some(programs) = vo2_max_zone_tilt_v29(&raw) {
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('programs', ?1)",
            params![programs],
        )?;
    }
    Ok(())
}

/// Migration 29's change to the stored programs JSON; `None` when there is
/// nothing to change or the value can't be read.
fn vo2_max_zone_tilt_v29(raw: &str) -> Option<String> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    // VO2 max's steps as migration 24 left them: minutes, km/h, incline %,
    // whether the step holds the 85 to 95 % zone, its kind, and its pulse
    // target (% of max).
    let mut seed = vec![(5.0, 4.5, 0.0, false, "warm_up", None)];
    for _ in 0..4 {
        seed.push((4.0, 6.0, 10.0, true, "interval", None));
        seed.push((3.0, 4.0, 0.0, false, "rest", None));
    }
    seed.push((3.0, 3.0, 0.0, false, "cool_down", Some(60.0)));
    let num = |v: &Value, x: f64| v.as_f64().is_some_and(|f| (f - x).abs() < 1e-3);
    let zone_ok = |s: &Value, climb: bool| {
        let z = &s["zone"];
        if !climb {
            return z.is_null();
        }
        z["low_pct"].as_f64() == Some(85.0)
            && z["high_pct"].as_f64() == Some(95.0)
            && z.get("trim").is_none_or(Value::is_null)
    };
    let pulse_ok = |s: &Value, want: Option<f64>| match want {
        None => s.get("pulse_end").is_none_or(Value::is_null),
        Some(pct) => num(&s["pulse_end"]["below_pct"], pct),
    };
    let mut changed = false;
    for p in list.iter_mut() {
        let untouched = p["name"] == "VO2 max"
            && p["note"] == VO2_MAX_NOTE_V24
            && p["repeat_every_minutes"].is_null()
            && p["steps"].as_array().is_some_and(|s| {
                s.len() == seed.len()
                    && s.iter()
                        .zip(&seed)
                        .all(|(s, &(min, kmh, pct, climb, kind, pulse))| {
                            num(&s["duration_minutes"], min)
                                && num(&s["speed_kmh"], kmh)
                                && num(&s["incline_pct"], pct)
                                && zone_ok(s, climb)
                                && s["kind"] == kind
                                && pulse_ok(s, pulse)
                        })
            });
        if !untouched {
            continue;
        }
        for s in p["steps"].as_array_mut()? {
            if !s["zone"].is_null() {
                s["zone"]["trim"] = json!("both");
            }
        }
        changed = true;
    }
    if !changed {
        return None;
    }
    serde_json::to_string(&list).ok()
}

/// Migration 28: the programs a walk ran by id (#603). Walks saved the
/// program's name only, so a rename started its PROGRAM_TALLY over and took
/// its walks out of History's filter, and two programs of one name shared a
/// tally. `program_runs` holds each program's id with its name; every walk
/// with a name gets the id of the program of that name now (the older of
/// two), or no id for a program deleted since. Walks from another device
/// match the same way: programs sync by name, and their ids are that
/// device's own.
///
/// Frozen: the stored list is read field by field here and the names split
/// on the join written out, not through `programs`.
fn migration_28_session_program_ids(tx: &Transaction) -> rusqlite::Result<()> {
    if !has_column(tx, "sessions", "program_runs")? {
        tx.execute_batch("ALTER TABLE sessions ADD COLUMN program_runs TEXT DEFAULT NULL")?;
    }
    let programs: Vec<(u64, String)> = get_setting_str(tx, "programs")
        .and_then(|raw| serde_json::from_str::<Vec<serde_json::Value>>(&raw).ok())
        .unwrap_or_default()
        .iter()
        .filter_map(|p| Some((p["id"].as_u64()?, p["name"].as_str()?.trim().to_string())))
        .collect();
    let walks: Vec<(i64, String)> = {
        let mut stmt = tx.prepare(
            "SELECT id, program_name FROM sessions
             WHERE program_name IS NOT NULL AND program_runs IS NULL",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut update = tx.prepare("UPDATE sessions SET program_runs = ?2 WHERE id = ?1")?;
    for (id, names) in walks {
        let mut runs: Vec<serde_json::Value> = Vec::new();
        for name in names.split(" + ").map(str::trim).filter(|n| !n.is_empty()) {
            let program = programs
                .iter()
                .filter(|(_, n)| n == name)
                .map(|(id, _)| *id)
                .min();
            let run = serde_json::json!({ "id": program, "name": name });
            if !runs.contains(&run) {
                runs.push(run);
            }
        }
        if !runs.is_empty() {
            update.execute(params![id, serde_json::Value::Array(runs).to_string()])?;
        }
    }
    Ok(())
}

/// Migration 27: the treadmill limits per treadmill (#578). `maxSpeed`,
/// `minSpeed`, `maxIncline`, `tiltMultiplier` and `inclineOffset` were
/// app-wide; they now live under `<name>:<id>`, like the belt loop, so
/// DATA_HAVEN can sync them with the treadmill's document and a second
/// treadmill starts from the defaults.
///
/// Why a migration, as with migration 9's points: the limits were set for the
/// treadmill saved now, and another one may be the first to connect after the
/// update. With no saved treadmill they stay app-wide, and the first one to
/// connect adopts them (`adopt_app_wide_limits`). A key the treadmill already
/// has is kept; the app-wide copy goes either way, as `save_config` would
/// delete it.
///
/// Frozen: the names are written out here, and the id is normalized by
/// migration 9's copy of `bluetooth::profile_device_id` (the same rule).
fn migration_27_limits_per_treadmill(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(device) = get_setting_str(tx, "lastDeviceId") else {
        return Ok(());
    };
    let Some(id) = treadmill_id_v9(&device) else {
        return Ok(());
    };
    for name in [
        "maxSpeed",
        "minSpeed",
        "maxIncline",
        "tiltMultiplier",
        "inclineOffset",
    ] {
        let Some(value) = get_setting_str(tx, name) else {
            continue;
        };
        tx.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
            params![format!("{name}:{id}"), value],
        )?;
        tx.execute("DELETE FROM settings WHERE key = ?1", params![name])?;
    }
    Ok(())
}

/// Migration 19: Workday's spacing moves from every 30 minutes to every 20
/// (Gale et al. 2026, docs/research.md). Only a Workday exactly as migration 8
/// or `seed_programs` left it (5 min at 3.0 km/h and 5 %, every 30, the old
/// note) moves, with its note; an edited copy keeps what was set.
///
/// Frozen: the values are written out here, not read from `seed_programs`.
fn migration_19_workday_every_20(tx: &Transaction) -> rusqlite::Result<()> {
    let Some(raw) = get_setting_str(tx, "programs") else {
        return Ok(()); // Never seeded: the first start seeds every 20.
    };
    if let Some(programs) = workday_every_20_v19(&raw) {
        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('programs', ?1)",
            params![programs],
        )?;
    }
    Ok(())
}

const WORKDAY_NOTE_V19: &str = "Five easy minutes every 20 keep the body online.";

/// Migration 19's change to the stored programs JSON; `None` when there is
/// nothing to change or the value can't be read.
fn workday_every_20_v19(raw: &str) -> Option<String> {
    use serde_json::{json, Value};
    let mut list: Vec<Value> = serde_json::from_str(raw).ok()?;
    let num = |v: &Value, x: f64| v.as_f64().is_some_and(|f| (f - x).abs() < 1e-3);
    let mut changed = false;
    for p in list.iter_mut() {
        let untouched = p["name"] == "Workday"
            && p["note"] == WORKDAY_NOTE_V8
            && num(&p["repeat_every_minutes"], 30.0)
            && p["steps"].as_array().is_some_and(|s| {
                s.len() == 1
                    && num(&s[0]["duration_minutes"], 5.0)
                    && num(&s[0]["speed_kmh"], 3.0)
                    && num(&s[0]["incline_pct"], 5.0)
                    && s[0]["zone"].is_null()
            });
        if untouched {
            p["repeat_every_minutes"] = json!(20.0);
            p["note"] = json!(WORKDAY_NOTE_V19);
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    serde_json::to_string(&list).ok()
}

fn schema_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// Apply every migration the file has not seen, each in its own transaction
/// together with its version bump. Returns the resulting version. A file from
/// a newer build (higher version) is left alone.
fn migrate(conn: &mut Connection) -> rusqlite::Result<u32> {
    let current = schema_version(conn)?;
    if current as usize > MIGRATIONS.len() {
        log::warn!(
            "database schema version {} is newer than this build knows ({}); leaving it as is",
            current,
            MIGRATIONS.len()
        );
        return Ok(current);
    }
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        migration(&tx)?;
        tx.execute_batch(&format!("PRAGMA user_version = {}", index + 1))?;
        tx.commit()?;
        log::info!("database migrated to schema version {}", index + 1);
    }
    Ok(MIGRATIONS.len() as u32)
}

/// Open the file, apply the pragmas and bring the schema up to date.
fn open_database(path: &Path, host: &impl DbHost) -> Result<Connection, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {:?}: {}", dir, e))?;
    }
    let existed = path.exists();
    let mut conn = Connection::open(path).map_err(|e| format!("could not open database: {}", e))?;
    configure(&conn).map_err(|e| format!("could not configure database: {}", e))?;
    if existed {
        backup_before_migrating(&conn, path, host);
    }
    migrate(&mut conn).map_err(|e| format!("database migration failed: {}", e))?;
    Ok(conn)
}

/// Before an existing database is upgraded, keep a copy of it as it was:
/// `backups/treadmill-pre-v<N>-<timestamp>.db`. The daily-backup pruning only
/// matches dated names, so these are kept. A failed copy is logged and the
/// (transactional, additive) migration still runs.
fn backup_before_migrating(conn: &Connection, path: &Path, host: &impl DbHost) {
    let version = schema_version(conn).unwrap_or(0);
    if version as usize >= MIGRATIONS.len() {
        return;
    }
    let Some(dir) = path.parent().map(|d| d.join("backups")) else {
        return;
    };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let dest = dir.join(format!("treadmill-pre-v{}-{}.db", version, stamp));
    let result = std::fs::create_dir_all(&dir)
        .map_err(|e| e.to_string())
        .and_then(|_| host.backup_file(path, &dest));
    match result {
        Ok(()) => log::info!("pre-migration backup written to {:?}", dest),
        Err(e) => log::error!("pre-migration backup failed (migrating anyway): {}", e),
    }
}

/// Run `f` on the shared connection, opening it first if needed. The lock is
/// held for the call, so never call back into persistence (or anything that
/// does) from inside `f`.
pub fn with_conn<T>(
    app: &impl DbHost,
    f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    // A panic elsewhere while holding the lock must not take the database down.
    let mut guard = DB.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let conn = match guard.take() {
        Some(conn) => conn,
        None => open_database(&app.db_path()?, app)?,
    };
    f(guard.insert(conn)).map_err(|e| e.to_string())
}

/// Open and migrate the database at startup. A failure is logged; later calls
/// retry the open and report their own errors.
pub fn init_db(app: &impl DbHost) {
    let mut guard = DB.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let opened = app
        .db_path()
        .and_then(|path| Ok((open_database(&path, app)?, path)));
    match opened {
        Ok((conn, path)) => {
            *guard = Some(conn);
            log::info!("database ready at {:?}", path);
        }
        Err(e) => log::error!("database initialisation failed: {}", e),
    }
}

fn get_setting_str(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .ok()
}

/// About the average adult weight; the range covers adults and catches typos.
pub const DEFAULT_BODY_MASS_KG: f32 = 75.0;
pub const MIN_BODY_MASS_KG: f32 = 30.0;
pub const MAX_BODY_MASS_KG: f32 = 250.0;

/// The ranges of the treadmill settings (System, Treadmill), held at load like
/// the body weight, so a value the dashboard can't type never reaches the engine.
/// 0.1 km/h is the deck's smallest step. 25 km/h is past the fastest home
/// running deck (about 20 km/h); DECK_PROFILE narrows both to the deck's own.
pub const MIN_SPEED_SETTING_KMH: f32 = 0.1;
/// Top speed starts at 1 km/h, so a slip can't make the belt unusable.
pub const MIN_TOP_SPEED_KMH: f32 = 1.0;
pub const MAX_SPEED_SETTING_KMH: f32 = 25.0;
/// Percent of grade per incline level: decks step about 0.5 to 2 % a level, and
/// 0.1 to 5 covers any of them without a zero that would hide the incline.
pub const MIN_TILT_MULTIPLIER: f32 = 0.1;
pub const MAX_TILT_MULTIPLIER: f32 = 5.0;
/// Adjustable feet or a sloping floor shift the grade by a few percent at most;
/// the range leans uphill because front feet are raised more often than lowered.
pub const MIN_INCLINE_OFFSET_PCT: f32 = -5.0;
pub const MAX_INCLINE_OFFSET_PCT: f32 = 10.0;

/// The settings Rust keeps for the dashboard. `AppConfig::default()` is also
/// the dashboard's starting values: `cargo test` writes it to
/// `src/ipc/bindings/DEFAULT_APP_CONFIG.ts` (see defaults.rs).
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct AppConfig {
    pub last_device_id: Option<String>,
    /// The points of the treadmill named by `calibration_treadmill`.
    pub calibration_points: Vec<CalibrationPoint>,
    /// Whose points `calibration_points` are: the treadmill in use when the
    /// config was loaded (its id as DECK_PROFILE normalizes it), or none
    /// before any treadmill is known. Saved points go to this treadmill's key,
    /// and a settings sync carrying another treadmill's points is refused
    /// (`bluetooth::sync_orchestrator_config`), so a window that loaded before
    /// a switch can't write one treadmill's points over another's.
    #[serde(default)]
    pub calibration_treadmill: Option<String>,
    pub min_speed: f32,
    pub max_speed: f32,
    pub max_incline: u8,
    pub tilt_multiplier: f32,
    pub incline_offset: f32,
    pub focus_stability_enabled: bool,
    /// Body weight for the calorie estimate; kept within MIN/MAX_BODY_MASS_KG.
    pub body_mass_kg: f32,
    /// Neural flow's "Slowest speed", % of the base speed (50 to 95).
    #[serde(default = "default_neural_floor_pct")]
    pub neural_floor_pct: f32,
    #[serde(default)]
    pub neural_sensitivity: NeuralSensitivity,
}

fn default_neural_floor_pct() -> f32 {
    neural::DEFAULT_FLOOR_PCT
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            last_device_id: None,
            calibration_points: Vec::new(),
            calibration_treadmill: None,
            // The slowest speed of the FitShow decks the app was built on, and a
            // mid-range deck's top speed and incline; the first walk's DECK_PROFILE
            // offers the deck's real ones. The engine starts from the same numbers.
            min_speed: 0.6,
            max_speed: 12.0,
            max_incline: 15,
            tilt_multiplier: 1.0,
            incline_offset: 0.0,
            focus_stability_enabled: false,
            body_mass_kg: DEFAULT_BODY_MASS_KG,
            neural_floor_pct: neural::DEFAULT_FLOOR_PCT,
            neural_sensitivity: NeuralSensitivity::Medium,
        }
    }
}

/// A plain value in the settings table. Stored text may be JSON-quoted (the
/// dashboard writes `JSON.stringify` output), so quotes are ignored on load.
trait ScalarSetting {
    /// Replace the value with the stored text. Text that does not parse keeps
    /// the current value (the default).
    fn load(&mut self, stored: &str);
    fn store(&self) -> String;
}

impl ScalarSetting for f32 {
    fn load(&mut self, stored: &str) {
        if let Ok(v) = stored.trim_matches('"').parse() {
            *self = v;
        }
    }
    fn store(&self) -> String {
        self.to_string()
    }
}

impl ScalarSetting for u8 {
    // Read as u32 and narrowed with `as`, which wraps above 255. That is how
    // the value has always been read; the dashboard never writes more than 255.
    fn load(&mut self, stored: &str) {
        if let Ok(v) = stored.trim_matches('"').parse::<u32>() {
            *self = v as u8;
        }
    }
    fn store(&self) -> String {
        self.to_string()
    }
}

impl ScalarSetting for bool {
    /// Anything other than `true` is false.
    fn load(&mut self, stored: &str) {
        *self = stored.trim_matches('"') == "true";
    }
    fn store(&self) -> String {
        self.to_string()
    }
}

type ScalarField = fn(&mut AppConfig) -> &mut dyn ScalarSetting;

/// The app-wide scalar `AppConfig` fields and their settings keys.
/// `last_device_id`, `calibration_points`, the treadmill limits
/// (`LIMIT_FIELDS`) and the Neural flow settings have their own keys or
/// formats and are handled separately.
const SCALAR_FIELDS: [(&str, ScalarField); 2] = [
    ("focusStabilityEnabled", |c| &mut c.focus_stability_enabled),
    ("bodyMassKg", |c| &mut c.body_mass_kg),
];

/// The treadmill limits set in System -> Treadmill, by the names they were
/// kept under while they were app-wide. Each is kept per treadmill now
/// (#578), under `<name>:<id>` (`limit_key`), the way the belt loop is
/// `beltLoop:<id>`: they describe the treadmill, so DATA_HAVEN syncs them in
/// its document. With no treadmill known they use the old app-wide name, and
/// the first treadmill to connect adopts them (`adopt_app_wide_limits`), as it
/// adopts calibration points typed in before any connection.
pub const LIMIT_KEYS: [&str; 5] = [
    "maxSpeed",
    "minSpeed",
    "maxIncline",
    "tiltMultiplier",
    "inclineOffset",
];

/// The `AppConfig` field of each name in `LIMIT_KEYS`, in the same order.
const LIMIT_FIELDS: [ScalarField; 5] = [
    |c| &mut c.max_speed,
    |c| &mut c.min_speed,
    |c| &mut c.max_incline,
    |c| &mut c.tilt_multiplier,
    |c| &mut c.incline_offset,
];

/// The settings key of one treadmill limit (a name in `LIMIT_KEYS`) for the
/// treadmill with this id (as DECK_PROFILE normalizes it), or the old
/// app-wide name with none.
pub fn limit_key(name: &str, treadmill: Option<&str>) -> String {
    match treadmill {
        Some(id) => format!("{name}:{id}"),
        None => name.to_string(),
    }
}

/// The first treadmill with no limits of its own takes the app-wide ones
/// saved before any treadmill was known (a fresh install set up before its
/// first connection), which then move to its keys. A treadmill that has its
/// own keeps them, and a later one gets the defaults. Returns whether any
/// moved.
pub fn adopt_app_wide_limits(store: &impl SettingsStore, treadmill: &str) -> bool {
    let has_own = LIMIT_KEYS
        .iter()
        .any(|name| store.get(&limit_key(name, Some(treadmill))).is_some());
    if has_own {
        return false;
    }
    let mut moved = false;
    for name in LIMIT_KEYS {
        let Some(value) = store.get(name) else {
            continue;
        };
        match store
            .put(&limit_key(name, Some(treadmill)), &value)
            .and_then(|_| store.remove(name))
        {
            Ok(()) => moved = true,
            Err(e) => {
                log::warn!("could not move the treadmill limit {name} to this treadmill: {e}")
            }
        }
    }
    if moved {
        log::info!("Treadmill limits from before any treadmill moved to this one");
    }
    moved
}

/// Settings key: the treadmill to reconnect to (the phone keeps its own too).
pub const KEY_LAST_DEVICE_ID: &str = "lastDeviceId";
/// Settings no longer read: the old app-wide belt length (`beltLength`, a
/// default of 120 cm rather than a measurement; the belt loop is kept per
/// treadmill as `beltLoop:<id>`), and WRIST_LINK's switch (the watch data
/// field's service was removed, #325). `save_config` deletes them.
const RETIRED_KEYS: [&str; 2] = ["beltLength", "wrist_link_enabled"];
/// The settings key the calibration points were kept under while they were
/// app-wide. It still holds points saved before any treadmill was known,
/// which the first treadmill to connect adopts.
pub const KEY_CALIBRATION_POINTS: &str = "calibrationPoints";

/// The settings key of the calibration points of the treadmill with this id
/// (as DECK_PROFILE normalizes it), or the old app-wide key with none.
///
/// A settings key per treadmill, not a new table (#165): like DECK_PROFILE
/// and the belt loop, a treadmill's points are one small JSON array, read
/// when the connection switches to it and written whole.
pub fn points_key(treadmill: Option<&str>) -> String {
    match treadmill {
        Some(id) => format!("{KEY_CALIBRATION_POINTS}:{id}"),
        None => KEY_CALIBRATION_POINTS.to_string(),
    }
}

/// `AppConfig` from stored settings; `read` returns the raw value of a key.
/// The calibration points are `treadmill`'s (none: the old app-wide key).
pub fn config_from_settings(
    read: impl Fn(&str) -> Option<String>,
    treadmill: Option<&str>,
) -> AppConfig {
    let mut config = AppConfig {
        last_device_id: read(KEY_LAST_DEVICE_ID).map(|s| s.trim_matches('"').to_string()),
        calibration_treadmill: treadmill.map(str::to_string),
        ..AppConfig::default()
    };
    if let Some(raw) = read(&points_key(treadmill)) {
        match serde_json::from_str(&raw) {
            Ok(points) => config.calibration_points = points,
            Err(e) => log::warn!("could not parse saved calibrationPoints: {}", e),
        }
    }
    for (key, field) in SCALAR_FIELDS {
        if let Some(raw) = read(key) {
            field(&mut config).load(&raw);
        }
    }
    for (name, field) in LIMIT_KEYS.iter().zip(LIMIT_FIELDS) {
        if let Some(raw) = read(&limit_key(name, treadmill)) {
            field(&mut config).load(&raw);
        }
    }
    config.body_mass_kg = config
        .body_mass_kg
        .clamp(MIN_BODY_MASS_KG, MAX_BODY_MASS_KG);
    clamp_treadmill_ranges(&mut config);
    (config.neural_floor_pct, config.neural_sensitivity) = neural_from_settings(&read);
    config
}

/// Hold the treadmill settings to the ranges the dashboard offers. A value that
/// doesn't parse already kept its default; one outside goes to the nearest end,
/// and the slowest speed never passes the top speed.
fn clamp_treadmill_ranges(config: &mut AppConfig) {
    let fix = |v: f32, lo: f32, hi: f32, default: f32| {
        if v.is_finite() {
            v.clamp(lo, hi)
        } else {
            default
        }
    };
    let d = AppConfig::default();
    config.max_speed = fix(
        config.max_speed,
        MIN_TOP_SPEED_KMH,
        MAX_SPEED_SETTING_KMH,
        d.max_speed,
    );
    config.min_speed = fix(
        config.min_speed,
        MIN_SPEED_SETTING_KMH,
        config.max_speed,
        d.min_speed.min(config.max_speed),
    );
    config.max_incline = config.max_incline.min(crate::engine::INCLINE_LEVEL_LIMIT);
    config.tilt_multiplier = fix(
        config.tilt_multiplier,
        MIN_TILT_MULTIPLIER,
        MAX_TILT_MULTIPLIER,
        d.tilt_multiplier,
    );
    config.incline_offset = fix(
        config.incline_offset,
        MIN_INCLINE_OFFSET_PCT,
        MAX_INCLINE_OFFSET_PCT,
        d.incline_offset,
    );
}

/// Neural flow's floor and sensitivity. A database that lacks either key is
/// migrated from the legacy glide settings, which `save_config` then deletes.
fn neural_from_settings(read: &impl Fn(&str) -> Option<String>) -> (f32, NeuralSensitivity) {
    let parse_f32 = |key: &str| read(key).and_then(|s| s.trim_matches('"').parse::<f32>().ok());
    let floor = parse_f32(neural::KEY_FLOOR_PCT);
    let sensitivity = read(neural::KEY_SENSITIVITY).and_then(|s| NeuralSensitivity::parse(&s));
    let (legacy_floor, legacy_sensitivity) = if floor.is_none() || sensitivity.is_none() {
        neural::migrate_legacy(
            parse_f32("glideBiasPercentage"),
            parse_f32("glideThreshold"),
        )
    } else {
        (neural::DEFAULT_FLOOR_PCT, NeuralSensitivity::Medium)
    };
    (
        neural::clamp_floor_pct(floor.unwrap_or(legacy_floor)),
        sensitivity.unwrap_or(legacy_sensitivity),
    )
}

/// The `(key, value)` rows `save_config` writes for `config`. The points go
/// to the key of the treadmill they were loaded for.
fn config_to_settings(config: &AppConfig) -> Result<Vec<(String, String)>, String> {
    let mut rows = Vec::with_capacity(SCALAR_FIELDS.len() + LIMIT_KEYS.len() + 4);
    if let Some(id) = &config.last_device_id {
        rows.push((KEY_LAST_DEVICE_ID.to_string(), id.clone()));
    }
    let calibration =
        serde_json::to_string(&config.calibration_points).map_err(|e| e.to_string())?;
    rows.push((
        points_key(config.calibration_treadmill.as_deref()),
        calibration,
    ));
    // The accessors hand out `&mut`, so read the values from a copy.
    let mut copy = config.clone();
    let treadmill = config.calibration_treadmill.as_deref();
    for (name, field) in LIMIT_KEYS.iter().zip(LIMIT_FIELDS) {
        rows.push((limit_key(name, treadmill), field(&mut copy).store()));
    }
    for (key, field) in SCALAR_FIELDS {
        rows.push((key.to_string(), field(&mut copy).store()));
    }
    rows.push((
        neural::KEY_FLOOR_PCT.to_string(),
        neural::clamp_floor_pct(config.neural_floor_pct).to_string(),
    ));
    rows.push((
        neural::KEY_SENSITIVITY.to_string(),
        config.neural_sensitivity.as_str().to_string(),
    ));
    Ok(rows)
}

/// The saved config, with defaults for anything missing or unreadable. The
/// calibration points are those of the treadmill in use
/// (`calibration::treadmill_id`).
pub fn load_config(app: &impl DbHost) -> AppConfig {
    let treadmill = crate::calibration::treadmill_id();
    let result = with_conn(app, |conn| {
        Ok(config_from_settings(
            |key| get_setting_str(conn, key),
            treadmill.as_deref(),
        ))
    });
    match result {
        Ok(config) => {
            // Called every 15 s by the auto-connect watchdog, so not info.
            log::debug!(
                "config loaded: device={:?}, max_speed={:.1}, calibration_points={}",
                config.last_device_id,
                config.max_speed,
                config.calibration_points.len()
            );
            config
        }
        Err(e) => {
            log::error!("could not load config, using defaults: {}", e);
            AppConfig::default()
        }
    }
}

/// Write the whole config in one transaction.
pub fn save_config(app: &impl DbHost, config: &AppConfig) -> Result<(), String> {
    let rows = config_to_settings(config)?;
    with_conn(app, |conn| write_config(conn, config, &rows))
}

/// `save_config`'s transaction: the rows, then the keys they replace.
fn write_config(
    conn: &mut Connection,
    config: &AppConfig,
    rows: &[(String, String)],
) -> rusqlite::Result<()> {
    {
        let tx = conn.transaction()?;
        {
            let mut stmt =
                tx.prepare("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)")?;
            for (key, value) in rows {
                stmt.execute(params![key, value])?;
            }
        }
        // The Neural flow keys replace the legacy glide settings.
        for key in neural::LEGACY_KEYS.iter().chain(&RETIRED_KEYS) {
            tx.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        }
        // The limits were just written for the treadmill: the app-wide
        // copies from before they were kept per treadmill go (#578).
        if config.calibration_treadmill.is_some() {
            for key in LIMIT_KEYS {
                tx.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
            }
        }
        tx.commit()
    }
}

/// One walk on the treadmill, as stored in `sessions`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub id: Option<i64>,
    pub start_time: i64,
    pub end_time: i64,
    pub duration_seconds: i64,
    pub distance_meters: f64,
    pub raw_distance_meters: f64,
    pub calories: f32,
    /// The recorded step count: the deck's count with double steps dropped
    /// on a deck with a live counter, else the estimate.
    pub steps: f64,
    /// The deck's own count: the sum of its counter's increases, doubles
    /// kept. 0 for a deck that counts nothing and for every walk saved
    /// before migration 21.
    pub raw_steps: f64,
    /// Distance over stride from the calibration.
    #[serde(default)]
    pub estimated_steps: f64,
    pub avg_speed: f32,
    pub raw_avg_speed: f32,
    pub avg_incline: f32,
    pub strava_id: Option<String>,
    pub neural_heat: f32,
    pub neural_ticks: i64,
    pub last_hardware_time: i64,
    pub hardware_time_offset: i64,
    /// Average heart rate over the samples that have one, in beats per
    /// minute; `None` for a walk without a sensor. The engine keeps it as a
    /// running [`HeartRateTotals`] over the walk's samples and writes it on
    /// each save.
    #[serde(default)]
    pub avg_heart_rate: Option<u16>,
    /// Highest heart rate in the samples; `None` without any.
    #[serde(default)]
    pub max_heart_rate: Option<u16>,
    /// The programs run during the walk, in run order and joined with " + ";
    /// `None` for a walk without one. An update with `None` keeps the saved
    /// name, so a reconnect without the program never forgets it.
    #[serde(default)]
    pub program_name: Option<String>,
    /// The programs run during the walk by id (#603), in run order, each
    /// once (`programs::with_program_ran`); empty for a walk without one.
    /// History's filter and PROGRAM_TALLY count by these, so a rename keeps a
    /// program's walks. An update with none keeps the saved ones, as
    /// `program_name` does. Stored as JSON (migration 28).
    #[serde(default)]
    pub program_runs: Vec<crate::programs::ProgramRan>,
    /// Average cadence in steps a minute over the samples that have one;
    /// `None` on a deck that counts nothing. Kept running like the heart
    /// rate ([`CadenceTotals`]) and written on each save.
    #[serde(default)]
    pub avg_cadence: Option<u16>,
    /// ALTITUDE_GAIN: metres climbed (`climb.rs`). The engine keeps it as
    /// the walk goes and writes it on each save; migration 23 worked it out
    /// from the samples of every walk saved before.
    #[serde(default)]
    pub climb_m: f64,
    /// DATA_HAVEN holds a copy of the walk (`cloud_synced_ms` is set,
    /// migration 25): History's backed-up marker. Read only; a save never
    /// writes it.
    #[serde(default)]
    pub backed_up: bool,
    /// The name of the device that recorded a walk pulled from DATA_HAVEN
    /// (#554); empty while that device's name is unknown; `None` for a walk
    /// recorded here. Read only; a save never writes it.
    #[serde(default)]
    pub from_device: Option<String>,
}

/// One telemetry reading during a session, as stored in `samples`.
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct Sample {
    pub timestamp: Option<i64>,
    pub speed: f32,
    pub incline: f32,
    pub distance: f32,
    pub raw_distance: f32,
    /// The walk's steps so far, as `Session` has them: recorded, the deck's
    /// own count, and the estimate.
    pub steps: f32,
    pub raw_steps: f32,
    #[serde(default)]
    pub estimated_steps: f32,
    pub raw_speed: f32,
    /// Beats per minute from HEART_LINK in that second; `None` without a
    /// fresh reading.
    #[serde(default)]
    pub heart_rate: Option<u16>,
    /// Labs, typing by speed: the key presses counted over the minute of
    /// walking this sample closes (a count only); `None` on every other
    /// sample and whenever the Labs switch is off.
    #[serde(default)]
    pub key_presses: Option<u16>,
    /// Steps a minute from the deck's footfall sensor in that second
    /// (`footfall::FootfallTracker::cadence_spm`); `None` while the counter
    /// isn't live or the belt isn't running.
    #[serde(default)]
    pub cadence: Option<u16>,
}

/// Insert an empty session starting now and return its id.
pub fn db_create_session(app: &impl DbHost) -> Result<i64, String> {
    let now = crate::util::now_ms();
    with_conn(app, |conn| create_session(conn, now))
}

/// `db_create_session` on a connection, starting at `now`.
pub fn create_session(conn: &Connection, now: i64) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO sessions (start_time, end_time) VALUES (?1, ?1)",
        params![now],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Delete a session row created for a walk that never used it (the belt
/// stopped, or the link changed, while the row was written). A row with
/// samples is kept: it is a walk.
pub fn db_discard_empty_session(app: &impl DbHost, id: i64) -> Result<(), String> {
    with_conn(app, |conn| discard_empty_session(conn, id).map(|_| ()))
}

/// `db_discard_empty_session` on a connection; true when the row went.
fn discard_empty_session(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    let n = conn.execute(
        "DELETE FROM sessions WHERE id = ?1
         AND NOT EXISTS (SELECT 1 FROM samples WHERE session_id = ?1)",
        params![id],
    )?;
    Ok(n > 0)
}

/// Write a session's running totals; `end_time` becomes now.
pub fn db_update_session(app: &impl DbHost, id: i64, data: Session) -> Result<(), String> {
    let now = crate::util::now_ms();
    with_conn(app, |conn| update_session(conn, id, &data, now))
}

/// `db_update_session` on a connection. The heart rate average and maximum are
/// written as sent: the engine keeps them running over the walk's samples
/// ([`HeartRateTotals`], seeded from the saved samples when a walk is resumed),
/// so a flush never rescans every sample.
pub fn update_session(
    conn: &Connection,
    id: i64,
    data: &Session,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE sessions SET
                end_time = ?1,
                duration_seconds = ?2,
                distance_meters = ?3,
                raw_distance_meters = ?4,
                calories = ?5,
                steps = ?6,
                raw_steps = ?7,
                avg_speed = ?8,
                raw_avg_speed = ?9,
                avg_incline = ?10,
                neural_heat = ?11,
                neural_ticks = ?12,
                last_hardware_time = ?13,
                hardware_time_offset = ?14,
                avg_heart_rate = ?17,
                max_heart_rate = ?18,
                program_name = COALESCE(?16, program_name),
                estimated_steps = ?19,
                avg_cadence = ?20,
                climb_m = ?21,
                program_runs = COALESCE(?22, program_runs)
             WHERE id = ?15",
        params![
            now,
            data.duration_seconds,
            data.distance_meters,
            data.raw_distance_meters,
            data.calories,
            data.steps,
            data.raw_steps,
            data.avg_speed,
            data.raw_avg_speed,
            data.avg_incline,
            data.neural_heat,
            data.neural_ticks,
            data.last_hardware_time,
            data.hardware_time_offset,
            id,
            data.program_name,
            data.avg_heart_rate,
            data.max_heart_rate,
            data.estimated_steps,
            data.avg_cadence,
            data.climb_m,
            program_runs_json(&data.program_runs)
        ],
    )
    .map(|_| ())
}

/// Running heart rate over a walk's samples: the sum and count of the readings
/// and the highest one. Gives exactly what `ROUND(AVG(heart_rate))` and
/// `MAX(heart_rate)` over the samples would, without reading them all again.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HeartRateTotals {
    pub sum: u64,
    pub count: u64,
    pub max: Option<u16>,
}

impl HeartRateTotals {
    /// Fold in one sample's reading; a sample without one changes nothing,
    /// as a NULL is skipped by AVG and MAX.
    pub fn add(&mut self, bpm: Option<u16>) {
        let Some(bpm) = bpm else { return };
        self.sum += bpm as u64;
        self.count += 1;
        self.max = Some(self.max.map_or(bpm, |m| m.max(bpm)));
    }

    /// The average, rounded half away from zero like SQLite's ROUND; `None`
    /// without any reading.
    pub fn avg(&self) -> Option<u16> {
        (self.count > 0).then(|| (self.sum as f64 / self.count as f64).round() as u16)
    }
}

/// The heart rate totals of a session's saved samples, read once when a walk
/// is resumed so the running values carry on from them.
pub fn db_heart_rate_totals(app: &impl DbHost, session_id: i64) -> Result<HeartRateTotals, String> {
    with_conn(app, |conn| heart_rate_totals(conn, session_id))
}

/// `db_heart_rate_totals` on a connection.
fn heart_rate_totals(conn: &Connection, session_id: i64) -> rusqlite::Result<HeartRateTotals> {
    sample_totals(conn, session_id, "heart_rate")
}

/// Running cadence over a walk's samples, kept the same way as the heart
/// rate: the sum and count of the readings (steps a minute) for the average.
/// `max` is kept too but not saved.
pub type CadenceTotals = HeartRateTotals;

/// The cadence totals of a session's saved samples, read once when a walk is
/// resumed so the average carries on from them.
pub fn db_cadence_totals(app: &impl DbHost, session_id: i64) -> Result<CadenceTotals, String> {
    with_conn(app, |conn| sample_totals(conn, session_id, "cadence"))
}

/// Sum, count and maximum of one of a session's sample columns, skipping
/// NULLs. `column` is one of ours, never from outside.
fn sample_totals(
    conn: &Connection,
    session_id: i64,
    column: &str,
) -> rusqlite::Result<HeartRateTotals> {
    conn.query_row(
        &format!(
            "SELECT COALESCE(SUM({column}), 0), COUNT({column}), MAX({column})
             FROM samples WHERE session_id = ?1"
        ),
        params![session_id],
        |r| {
            Ok(HeartRateTotals {
                sum: r.get::<_, i64>(0)?.max(0) as u64,
                count: r.get::<_, i64>(1)?.max(0) as u64,
                max: r.get(2)?,
            })
        },
    )
}

/// Append a sample to a session, stamped now.
pub fn db_add_sample(app: &impl DbHost, session_id: i64, sample: Sample) -> Result<(), String> {
    let now = crate::util::now_ms();
    with_conn(app, |conn| insert_sample(conn, session_id, &sample, now))
}

/// `db_add_sample` on a connection, stamped `now`.
pub fn insert_sample(
    conn: &Connection,
    session_id: i64,
    sample: &Sample,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO samples (session_id, timestamp, speed, raw_speed, incline, distance, raw_distance, steps, raw_steps, heart_rate, key_presses, estimated_steps, cadence)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            session_id,
            now,
            sample.speed,
            sample.raw_speed,
            sample.incline,
            sample.distance,
            sample.raw_distance,
            sample.steps,
            sample.raw_steps,
            sample.heart_rate,
            sample.key_presses,
            sample.estimated_steps,
            sample.cadence
        ],
    )
    .map(|_| ())
}

pub fn session_from_row(row: &rusqlite::Row) -> rusqlite::Result<Session> {
    Ok(Session {
        id: Some(row.get(0)?),
        start_time: row.get(1)?,
        end_time: row.get(2)?,
        duration_seconds: row.get(3)?,
        distance_meters: row.get(4)?,
        raw_distance_meters: row.get(5)?,
        calories: row.get(6)?,
        steps: row.get(7)?,
        raw_steps: row.get(8)?,
        avg_speed: row.get(9)?,
        raw_avg_speed: row.get(10)?,
        avg_incline: row.get(11)?,
        strava_id: row.get(12)?,
        neural_heat: row.get(13)?,
        neural_ticks: row.get(14)?,
        last_hardware_time: row.get::<_, Option<i64>>(15)?.unwrap_or(0),
        hardware_time_offset: row.get::<_, Option<i64>>(16)?.unwrap_or(0),
        avg_heart_rate: row.get(17)?,
        max_heart_rate: row.get(18)?,
        program_name: row.get(19)?,
        estimated_steps: row.get::<_, Option<f64>>(20)?.unwrap_or(0.0),
        avg_cadence: row.get(21)?,
        climb_m: row.get::<_, Option<f64>>(22)?.unwrap_or(0.0),
        backed_up: row.get::<_, Option<bool>>(23)?.unwrap_or(false),
        from_device: row.get(24)?,
        program_runs: row
            .get::<_, Option<String>>(25)?
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default(),
    })
}

/// `sessions.program_runs` as saved: JSON, or NULL for a walk without one.
pub fn program_runs_json(runs: &[crate::programs::ProgramRan]) -> Option<String> {
    if runs.is_empty() {
        return None;
    }
    serde_json::to_string(runs).ok()
}

/// Sessions matching `filter` (an SQL tail such as `WHERE ... ORDER BY ...`).
fn query_sessions(
    app: &impl DbHost,
    filter: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<Session>, String> {
    with_conn(app, |conn| {
        let mut stmt =
            conn.prepare(&format!("SELECT {} FROM sessions {}", SESSION_COLS, filter))?;
        let rows = stmt.query_map(params, session_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

/// Every saved session, oldest first (for the CSV export).
pub fn db_all_sessions(app: &impl DbHost) -> Result<Vec<Session>, String> {
    query_sessions(app, "ORDER BY start_time ASC, id ASC", [])
}

/// Sessions whose end_time is after `since_ms` (epoch ms), oldest first.
pub fn db_sessions_ended_after(app: &impl DbHost, since_ms: i64) -> Result<Vec<Session>, String> {
    query_sessions(
        app,
        "WHERE end_time > ?1 ORDER BY start_time ASC",
        params![since_ms],
    )
}

/// Most recent session recorded here (never one another device recorded,
/// which DATA_HAVEN pulled); the caller decides whether it is recent enough.
pub fn get_latest_session(app: &impl DbHost) -> Option<Session> {
    query_sessions(
        app,
        "WHERE source_device_id IS NULL ORDER BY start_time DESC LIMIT 1",
        [],
    )
    .ok()
    .and_then(|rows| rows.into_iter().next())
}

/// The sessions with these ids, oldest first. Unknown ids are simply absent.
pub fn db_sessions_by_ids(app: &impl DbHost, ids: &[i64]) -> Result<Vec<Session>, String> {
    with_conn(app, |conn| {
        let mut stmt = conn.prepare(&format!(
            "SELECT {} FROM sessions WHERE id = ?1",
            SESSION_COLS
        ))?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Ok(s) = stmt.query_row(params![id], session_from_row) {
                out.push(s);
            }
        }
        out.sort_by_key(|s| s.start_time);
        Ok(out)
    })
}

/// A session's samples, oldest first.
pub fn db_get_samples(app: &impl DbHost, session_id: i64) -> Result<Vec<Sample>, String> {
    with_conn(app, |conn| samples_of(conn, session_id))
}

/// `db_get_samples` on a connection.
pub fn samples_of(conn: &Connection, session_id: i64) -> rusqlite::Result<Vec<Sample>> {
    let mut stmt = conn.prepare(
        "SELECT timestamp, speed, incline, distance, raw_distance, steps, raw_steps, raw_speed, heart_rate, key_presses, estimated_steps, cadence
         FROM samples WHERE session_id = ?1 ORDER BY timestamp ASC",
    )?;
    let rows = stmt.query_map(params![session_id], |row| {
        Ok(Sample {
            timestamp: Some(row.get(0)?),
            speed: row.get(1)?,
            incline: row.get(2)?,
            distance: row.get(3)?,
            raw_distance: row.get(4)?,
            steps: row.get(5)?,
            raw_steps: row.get(6)?,
            raw_speed: row.get(7)?,
            heart_rate: row.get(8)?,
            key_presses: row.get(9)?,
            estimated_steps: row.get::<_, Option<f32>>(10)?.unwrap_or(0.0),
            cadence: row.get(11)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
}

/// Labs, typing by speed: the newest `walks` sessions that have key press
/// counts, newest first, each with its samples' (timestamp ms, speed km/h,
/// key presses) oldest first.
pub fn typing_walks(
    app: &impl DbHost,
    walks: u32,
) -> Result<Vec<Vec<crate::typing_speed::WalkSample>>, String> {
    with_conn(app, |conn| typing_walks_of(conn, walks))
}

/// `typing_walks` on a connection.
fn typing_walks_of(
    conn: &Connection,
    walks: u32,
) -> rusqlite::Result<Vec<Vec<crate::typing_speed::WalkSample>>> {
    let mut ids = conn.prepare(
        "SELECT id FROM sessions
         WHERE id IN (SELECT DISTINCT session_id FROM samples WHERE key_presses IS NOT NULL)
         ORDER BY start_time DESC, id DESC LIMIT ?1",
    )?;
    let ids = ids
        .query_map(params![walks], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut stmt = conn.prepare(
        "SELECT timestamp, speed, key_presses FROM samples
         WHERE session_id = ?1 ORDER BY timestamp ASC",
    )?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let rows = stmt.query_map(params![id], |row| {
            Ok(crate::typing_speed::WalkSample {
                at_ms: row.get(0)?,
                kmh: row.get(1)?,
                key_presses: row.get(2)?,
            })
        })?;
        out.push(rows.collect::<rusqlite::Result<Vec<_>>>()?);
    }
    Ok(out)
}

/// What a walk adds up to after `db_cut_session`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutTotals {
    pub duration_s: i64,
    pub distance_m: f64,
}

/// End walk `id` at `at_ms`: after a walk-away's stop, where the belt ran with
/// nobody on it for its last `empty_s` seconds of running. The samples after
/// `at_ms` go, distance and steps become the last kept sample's, the deck's
/// time loses `empty_s`, calories and the raw distance shrink with the
/// distance, the heart rate is worked out again from the samples left, and
/// the walk ends at `at_ms`. So History, the totals and a Strava upload (TCX
/// included) all see the same, shorter walk. The belt still ran: what was cut
/// goes to `belt_extra_meters` and `belt_extra_seconds` (migration 18), which
/// the odometer and the belt-service count add. `None` when `at_ms` is not
/// inside the walk (nothing to cut).
pub fn db_cut_session(
    app: &impl DbHost,
    id: i64,
    at_ms: i64,
    empty_s: i64,
) -> Result<Option<CutTotals>, String> {
    with_conn(app, |conn| {
        let tx = conn.transaction()?;
        let out = cut_session(&tx, id, at_ms, empty_s)?;
        tx.commit()?;
        Ok(out)
    })
}

/// `db_cut_session` inside a transaction.
fn cut_session(
    tx: &Connection,
    id: i64,
    at_ms: i64,
    empty_s: i64,
) -> rusqlite::Result<Option<CutTotals>> {
    let row = tx
        .query_row(
            "SELECT start_time, end_time, duration_seconds, distance_meters,
                    raw_distance_meters, calories
             FROM sessions WHERE id = ?1",
            params![id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                    r.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                    r.get::<_, Option<f64>>(5)?.unwrap_or(0.0),
                ))
            },
        )
        .ok();
    let Some((start, end, duration, distance, raw_distance, calories)) = row else {
        return Ok(None);
    };
    if at_ms <= start || at_ms >= end {
        return Ok(None);
    }
    let (kept_m, kept_steps, kept_raw_steps, kept_estimated_steps) = tx
        .query_row(
            "SELECT distance, steps, raw_steps, estimated_steps FROM samples
             WHERE session_id = ?1 AND timestamp <= ?2
             ORDER BY timestamp DESC LIMIT 1",
            params![id, at_ms],
            |r| {
                Ok((
                    r.get::<_, Option<f64>>(0)?.unwrap_or(0.0),
                    r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
                    r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                    r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                ))
            },
        )
        .unwrap_or((0.0, 0.0, 0.0, 0.0));
    let kept_m = kept_m.clamp(0.0, distance.max(0.0));
    let ratio = if distance > 0.0 {
        kept_m / distance
    } else {
        1.0
    };
    let duration_s = (duration - empty_s.max(0)).max(0);
    tx.execute(
        "DELETE FROM samples WHERE session_id = ?1 AND timestamp > ?2",
        params![id, at_ms],
    )?;
    let (avg_hr, max_hr, avg_cadence) = tx.query_row(
        "SELECT CAST(ROUND(AVG(heart_rate)) AS INTEGER), MAX(heart_rate),
                CAST(ROUND(AVG(cadence)) AS INTEGER)
         FROM samples WHERE session_id = ?1",
        params![id],
        |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        },
    )?;
    let per_hour = |m: f64| {
        if duration_s > 0 {
            m / duration_s as f64 * 3.6
        } else {
            0.0
        }
    };
    let raw_m = raw_distance * ratio;
    // ALTITUDE_GAIN of what is kept, from the samples left.
    let climb_m = crate::strava_plan::session_climb_m(kept_m, &samples_of(tx, id)?);
    tx.execute(
        "UPDATE sessions SET
            climb_m = ?17,
            end_time = ?2,
            duration_seconds = ?3,
            distance_meters = ?4,
            raw_distance_meters = ?5,
            calories = ?6,
            steps = ?7,
            raw_steps = ?14,
            estimated_steps = ?15,
            avg_speed = ?8,
            raw_avg_speed = ?9,
            avg_heart_rate = ?10,
            max_heart_rate = ?11,
            avg_cadence = ?16,
            belt_extra_meters = COALESCE(belt_extra_meters, 0) + ?12,
            belt_extra_seconds = COALESCE(belt_extra_seconds, 0) + ?13
         WHERE id = ?1",
        params![
            id,
            at_ms,
            duration_s,
            kept_m,
            raw_m,
            calories * ratio,
            kept_steps,
            per_hour(kept_m),
            per_hour(raw_m),
            avg_hr,
            max_hr,
            distance.max(0.0) - kept_m,
            duration - duration_s,
            kept_raw_steps,
            kept_estimated_steps,
            avg_cadence,
            climb_m
        ],
    )?;
    Ok(Some(CutTotals {
        duration_s,
        distance_m: kept_m,
    }))
}

/// Record the Strava activity id on a session (the "uploaded" marker).
pub fn db_mark_uploaded(app: &impl DbHost, id: i64, strava_id: &str) -> Result<(), String> {
    with_conn(app, |conn| mark_uploaded(conn, id, strava_id))
}

/// `db_mark_uploaded` on a connection, so the desktop can queue DATA_HAVEN's
/// copy of the walk under the same lock (`persistence_host::db_mark_uploaded`).
pub fn mark_uploaded(conn: &Connection, id: i64, strava_id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE sessions SET strava_id = ?1 WHERE id = ?2",
        params![strava_id, id],
    )
    .map(|_| ())
}

/// Some widget is pinned to the HUD.
pub fn has_pinned_elements(app: &impl DbHost) -> bool {
    match read_setting(app, KEY_PINNED_ELEMENTS) {
        Some(val) => {
            log::debug!("pinned elements raw value: {}", val);
            // Any JSON array longer than `[]` has an entry.
            val.len() > 2 && val != "[]"
        }
        None => {
            log::debug!("no pinned elements entry");
            false
        }
    }
}

/// The dashboard is pinned open. The frontend stores the bare string `true`.
pub fn is_window_pinned(app: &impl DbHost) -> bool {
    read_setting(app, KEY_IS_PINNED).is_some_and(|val| val == "true")
}

/// Read one raw value from the `settings` table. None when the DB or key is missing.
pub fn read_setting(app: &impl DbHost, key: &str) -> Option<String> {
    with_conn(app, |conn| Ok(get_setting_str(conn, key)))
        .ok()
        .flatten()
}

/// Remove one key from the `settings` table.
pub fn delete_setting(app: &impl DbHost, key: &str) -> Result<(), String> {
    with_conn(app, |conn| {
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])
            .map(|_| ())
    })
}

/// Read one raw value from the `automation_state` table (runtime state kept
/// across a restart, not a setting). None when the DB or key is missing.
pub fn read_state(app: &impl DbHost, key: &str) -> Option<String> {
    with_conn(app, |conn| {
        Ok(conn
            .query_row(
                "SELECT value FROM automation_state WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .ok())
    })
    .ok()
    .flatten()
}

/// Upsert one raw value in the `automation_state` table.
pub fn write_state(app: &impl DbHost, key: &str, value: &str) -> Result<(), String> {
    with_conn(app, |conn| {
        conn.execute(
            "INSERT OR REPLACE INTO automation_state (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map(|_| ())
    })
}

/// Upsert one raw value in the `settings` table (same shape set_db_setting writes).
pub fn write_setting(app: &impl DbHost, key: &str, value: &str) -> Result<(), String> {
    with_conn(app, |conn| {
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map(|_| ())
    })
}

/// Where raw settings are kept. The app reads and writes its database; tests
/// use an in-memory one, so logic that moves settings around can be checked.
pub trait SettingsStore {
    fn get(&self, key: &str) -> Option<String>;
    fn put(&self, key: &str, value: &str) -> Result<(), String>;
    fn remove(&self, key: &str) -> Result<(), String>;
}

/// An app's database is a settings store.
impl<H: DbHost> SettingsStore for H {
    fn get(&self, key: &str) -> Option<String> {
        read_setting(self, key)
    }
    fn put(&self, key: &str, value: &str) -> Result<(), String> {
        write_setting(self, key, value)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        delete_setting(self, key)
    }
}

/// Tests: apply migrations until the schema is at `version`.
#[cfg(any(test, feature = "test-support"))]
pub fn tests_migrate_to(conn: &mut Connection, version: usize) {
    let from = schema_version(conn).unwrap() as usize;
    for (index, migration) in MIGRATIONS.iter().enumerate().take(version).skip(from) {
        let tx = conn.transaction().unwrap();
        migration(&tx).unwrap();
        tx.execute_batch(&format!("PRAGMA user_version = {}", index + 1))
            .unwrap();
        tx.commit().unwrap();
    }
}

/// Tests: an in-memory database with every migration applied.
#[cfg(any(test, feature = "test-support"))]
pub fn memory_db() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    migrate(&mut conn).unwrap();
    conn
}

#[cfg(any(test, feature = "test-support"))]
impl SettingsStore for Connection {
    fn get(&self, key: &str) -> Option<String> {
        get_setting_str(self, key)
    }
    fn put(&self, key: &str, value: &str) -> Result<(), String> {
        self.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.execute("DELETE FROM settings WHERE key = ?1", params![key])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// A raw setting parsed as `T`, ignoring surrounding whitespace and JSON quotes.
pub fn parse_setting<T: std::str::FromStr>(raw: Option<&str>) -> Option<T> {
    raw?.trim().trim_matches('"').parse().ok()
}

/// A raw setting parsed as `T` if it lies in `range`, otherwise `default`.
pub fn setting_in<T: std::str::FromStr + PartialOrd>(
    raw: Option<&str>,
    range: std::ops::RangeInclusive<T>,
    default: T,
) -> T {
    parse_setting(raw)
        .filter(|v| range.contains(v))
        .unwrap_or(default)
}

/// Local midnight of the day containing `now`, as epoch MILLISECONDS
/// (sessions.start_time is written with timestamp_millis in db_create_session).
pub fn local_midnight_ms(now: chrono::DateTime<chrono::Local>) -> i64 {
    use chrono::TimeZone;
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|naive| chrono::Local.from_local_datetime(&naive).earliest())
        .map(|dt| dt.timestamp_millis())
        // DST gap at midnight or an invalid date: fall back to a rolling 24h window.
        .unwrap_or_else(|| now.timestamp_millis() - 24 * 60 * 60 * 1000)
}

/// Today's (metres, seconds): sessions started at or after `since_ms` (local
/// midnight, from `local_midnight_ms`), optionally skipping one session (the
/// live one, which the snapshot adds itself). Only what each walk counts: the
/// belt's share a cut walk dropped (`belt_extra_*`) stays out, as it always
/// has for DAILY_TOTAL.
pub fn daily_totals(app: &impl DbHost, since_ms: i64, exclude_id: Option<i64>) -> (f64, i64) {
    with_conn(app, |conn| daily_totals_on(conn, since_ms, exclude_id)).unwrap_or_else(|e| {
        log::warn!("daily totals query failed: {}", e);
        (0.0, 0)
    })
}

/// (metres, seconds) summed over sessions started at or after `since_ms` (epoch
/// ms), optionally skipping one session (the live one). The seconds are the
/// deck's own timer, which runs while the belt does. For the maintenance
/// reminder: every device's walks count (see `usage_since_on`).
pub fn usage_since(app: &impl DbHost, since_ms: i64, exclude_id: Option<i64>) -> (f64, i64) {
    with_conn(app, |conn| usage_since_on(conn, since_ms, exclude_id)).unwrap_or_else(|e| {
        log::warn!("usage-since query failed: {}", e);
        (0.0, 0)
    })
}

/// `daily_totals` on a given connection. A session counts by its start, so a
/// walk that ran past `since_ms` from before it adds nothing.
fn daily_totals_on(
    conn: &Connection,
    since_ms: i64,
    exclude_id: Option<i64>,
) -> rusqlite::Result<(f64, i64)> {
    conn.query_row(
        "SELECT COALESCE(SUM(distance_meters), 0.0),
                CAST(COALESCE(SUM(duration_seconds), 0) AS INTEGER)
         FROM sessions
         WHERE start_time >= ?1 AND (?2 IS NULL OR id != ?2)",
        params![since_ms, exclude_id],
        |row| Ok((row.get::<_, f64>(0)?, row.get::<_, i64>(1)?)),
    )
}

/// Everything ever saved: (metres, seconds, start of the earliest session in
/// epoch ms), optionally skipping one session (the live one). For the odometer.
pub fn lifetime_totals(
    app: &impl DbHost,
    exclude_id: Option<i64>,
) -> Result<(f64, i64, Option<i64>), String> {
    with_conn(app, |conn| lifetime_totals_on(conn, exclude_id))
}

/// `usage_since` on a connection. The belt's share a cut walk no longer
/// counts (`belt_extra_*`) is added: the belt ran it. Every walk here counts,
/// whichever device recorded it (#561): the PC and the phone share one belt
/// and one service date. The phone's belt reminder calls it directly.
pub fn usage_since_on(
    conn: &Connection,
    since_ms: i64,
    exclude_id: Option<i64>,
) -> rusqlite::Result<(f64, i64)> {
    conn.query_row(
        "SELECT COALESCE(SUM(distance_meters + COALESCE(belt_extra_meters, 0)), 0.0),
                CAST(COALESCE(SUM(duration_seconds + COALESCE(belt_extra_seconds, 0)), 0) AS INTEGER)
         FROM sessions
         WHERE start_time >= ?1 AND (?2 IS NULL OR id != ?2)",
        params![since_ms, exclude_id],
        |row| Ok((row.get::<_, f64>(0)?, row.get::<_, i64>(1)?)),
    )
}

/// `lifetime_totals` on a connection, with the belt's share a cut walk no
/// longer counts (`belt_extra_*`).
fn lifetime_totals_on(
    conn: &Connection,
    exclude_id: Option<i64>,
) -> rusqlite::Result<(f64, i64, Option<i64>)> {
    conn.query_row(
        "SELECT COALESCE(SUM(distance_meters + COALESCE(belt_extra_meters, 0)), 0.0),
                CAST(COALESCE(SUM(duration_seconds + COALESCE(belt_extra_seconds, 0)), 0) AS INTEGER),
                MIN(start_time)
         FROM sessions
         WHERE (?1 IS NULL OR id != ?1) AND source_device_id IS NULL",
        params![exclude_id],
        |row| {
            Ok((
                row.get::<_, f64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, Option<i64>>(2)?,
            ))
        },
    )
}

/// Record `day` (local `YYYY-MM-DD`) as a desk day. A day already recorded
/// keeps its first input time.
pub fn record_desk_day(app: &impl DbHost, day: &str, input_ms: i64) -> Result<(), String> {
    with_conn(app, |conn| {
        conn.execute(
            "INSERT OR IGNORE INTO desk_days (day, first_input_ms) VALUES (?1, ?2)",
            params![day, input_ms],
        )
        .map(|_| ())
    })
}

/// Desk days (local `YYYY-MM-DD`) on or after `since_day`.
pub fn desk_days_since(app: &impl DbHost, since_day: &str) -> Result<Vec<String>, String> {
    with_conn(app, |conn| {
        let mut stmt = conn.prepare("SELECT day FROM desk_days WHERE day >= ?1 ORDER BY day")?;
        let rows = stmt.query_map(params![since_day], |row| row.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

/// Save the PC walk share counts and today's timeline slots (`slots`, the text
/// `pc_walk_share::encode_slots` writes) for `day` (local `YYYY-MM-DD`).
/// Creates the desk day if DESK_SYNC hasn't yet, keeping its first input time
/// when it has. A count never goes down, and the slots are replaced only by a
/// write with at least as many active seconds, so a late or repeated write
/// can't undo a newer one.
pub fn save_pc_walk_share(
    app: &impl DbHost,
    day: &str,
    input_ms: i64,
    active_s: u32,
    walked_s: u32,
    slots: &str,
) -> Result<(), String> {
    with_conn(app, |conn| {
        upsert_pc_walk_share(conn, day, input_ms, active_s, walked_s, slots)
    })
}

fn upsert_pc_walk_share(
    conn: &Connection,
    day: &str,
    input_ms: i64,
    active_s: u32,
    walked_s: u32,
    slots: &str,
) -> rusqlite::Result<()> {
    // In the UPDATE, a bare column is the stored row's value from before it.
    conn.execute(
        "INSERT INTO desk_days (day, first_input_ms, active_s, walked_s, slots)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(day) DO UPDATE SET
            slots = CASE WHEN excluded.active_s >= active_s THEN excluded.slots ELSE slots END,
            active_s = MAX(active_s, excluded.active_s),
            walked_s = MAX(walked_s, excluded.walked_s)",
        params![day, input_ms, active_s, walked_s, slots],
    )
    .map(|_| ())
}

/// The PC walk share's saved counts for `day` as (active, walked) seconds and
/// the slots text; None when the day has no row.
pub fn pc_walk_share_on(
    app: &impl DbHost,
    day: &str,
) -> Result<Option<(u32, u32, String)>, String> {
    with_conn(app, |conn| pc_walk_share_row(conn, day))
}

fn pc_walk_share_row(conn: &Connection, day: &str) -> rusqlite::Result<Option<(u32, u32, String)>> {
    let mut stmt =
        conn.prepare("SELECT active_s, walked_s, slots FROM desk_days WHERE day = ?1")?;
    let mut rows = stmt.query_map(params![day], |row| {
        Ok((
            row.get::<_, u32>(0)?,
            row.get::<_, u32>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    rows.next().transpose()
}

/// `start_time` (epoch ms) of one session, if it exists.
pub fn session_start_ms(app: &impl DbHost, id: i64) -> Option<i64> {
    with_conn(app, |conn| {
        conn.query_row(
            "SELECT start_time FROM sessions WHERE id = ?1",
            params![id],
            |row| row.get::<_, i64>(0),
        )
    })
    .ok()
}

/// Marks that the one-time averages repair below has run.
const AVERAGES_BACKFILL_KEY: &str = "session_averages_backfill_v1";

/// Samples recorded before this instant stored incline as a hardware level, not
/// a percent (the engine switched on 2026-11-13, around 16:05 Pacific).
const INCLINE_PCT_SINCE_MS: i64 = 1_794_614_700_000;

/// A stored sample's incline as a calibrated percent: samples recorded before
/// `INCLINE_PCT_SINCE_MS` hold a hardware level, converted with the current
/// calibration.
pub fn sample_incline_pct(
    value: f32,
    timestamp_ms: i64,
    tilt_multiplier: f32,
    incline_offset: f32,
) -> f32 {
    if timestamp_ms < INCLINE_PCT_SINCE_MS {
        value * tilt_multiplier + incline_offset
    } else {
        value
    }
}

/// Averages for one stored session: (avg speed, raw avg speed, avg incline %).
/// Speeds are distance over session time (the engine's rule); incline is the
/// mean of the samples, converting pre-switch levels with the current
/// calibration. Without samples, a pre-switch stored incline is converted too.
fn backfill_averages(
    session: &Session,
    samples: &[Sample],
    tilt_multiplier: f32,
    incline_offset: f32,
) -> (f32, f32, f32) {
    let to_pct =
        |value: f32, ts: i64| sample_incline_pct(value, ts, tilt_multiplier, incline_offset);
    let secs = session.duration_seconds.max(0) as f64;
    let per_hour = |m: f64| {
        if secs > 0.0 {
            (m / secs * 3.6) as f32
        } else {
            0.0
        }
    };
    let incline = if samples.is_empty() {
        to_pct(session.avg_incline, session.start_time)
    } else {
        let sum: f32 = samples
            .iter()
            .map(|s| to_pct(s.incline, s.timestamp.unwrap_or(0)))
            .sum();
        sum / samples.len() as f32
    };
    (
        per_hour(session.distance_meters),
        per_hour(session.raw_distance_meters),
        incline,
    )
}

/// Rewrite avg_speed / raw_avg_speed / avg_incline for every saved session,
/// once: earlier builds saved 0 or a single instantaneous reading there.
pub fn backfill_session_averages(app: &impl DbHost, tilt_multiplier: f32, incline_offset: f32) {
    if read_setting(app, AVERAGES_BACKFILL_KEY).is_some() {
        return;
    }
    let result = with_conn(app, |conn| {
        let tx = conn.transaction()?;
        let sessions: Vec<Session> = {
            let mut stmt = tx.prepare(&format!("SELECT {} FROM sessions", SESSION_COLS))?;
            let rows = stmt.query_map([], session_from_row)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        {
            let mut sample_stmt =
                tx.prepare("SELECT timestamp, incline FROM samples WHERE session_id = ?1")?;
            let mut update = tx.prepare(
                "UPDATE sessions SET avg_speed = ?1, raw_avg_speed = ?2, avg_incline = ?3 WHERE id = ?4",
            )?;
            for s in &sessions {
                let Some(id) = s.id else { continue };
                // Only the timestamp and incline matter to the averages.
                let samples: Vec<Sample> = sample_stmt
                    .query_map(params![id], |row| {
                        Ok(Sample {
                            timestamp: Some(row.get(0)?),
                            incline: row.get(1)?,
                            speed: 0.0,
                            distance: 0.0,
                            raw_distance: 0.0,
                            steps: 0.0,
                            raw_steps: 0.0,
                            estimated_steps: 0.0,
                            raw_speed: 0.0,
                            heart_rate: None,
                            key_presses: None,
                            cadence: None,
                        })
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                let (a, r, i) = backfill_averages(s, &samples, tilt_multiplier, incline_offset);
                update.execute(params![a, r, i, id])?;
            }
        }
        tx.commit()?;
        Ok(sessions.len())
    });
    match result {
        Ok(n) => {
            log::info!("repaired saved averages for {} sessions", n);
            if let Err(e) = write_setting(app, AVERAGES_BACKFILL_KEY, "done") {
                log::warn!("could not record averages repair: {}", e);
            }
        }
        // Left unmarked so the next start tries again.
        Err(e) => log::error!("averages repair failed: {}", e),
    }
}

/// Tests open their database by path; the pre-migration backup is a plain
/// file copy (the desktop's strips its secrets too).
#[cfg(test)]
struct CopyHost;

#[cfg(test)]
impl DbHost for CopyHost {
    fn db_path(&self) -> Result<PathBuf, String> {
        Err("tests open their database by path".to_string())
    }
    fn backup_file(&self, src: &Path, dest: &Path) -> Result<(), String> {
        std::fs::copy(src, dest)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod db_tests {
    use super::*;

    /// Today's totals count a walk by the day it started: one that began
    /// before midnight and ran past it stays yesterday's, and the live
    /// session is left out for the snapshot to add itself. The belt's share
    /// a DUMP cut from a walk stays out of today's totals (the service count
    /// still has it).
    #[test]
    fn daily_totals_count_walks_from_their_start() {
        let conn = memory_db();
        let midnight: i64 = 1_700_000_000_000;
        conn.execute_batch(&format!(
            "INSERT INTO sessions (id, start_time, end_time, duration_seconds, distance_meters)
             VALUES (1, {y}, {e1}, 3600, 3000.0),
                    (2, {t1}, {e2}, 1800, 1500.0),
                    (3, {t2}, {e3}, 600, 400.0);",
            y = midnight - 30 * 60 * 1000,
            e1 = midnight + 30 * 60 * 1000,
            t1 = midnight + 60 * 60 * 1000,
            e2 = midnight + 90 * 60 * 1000,
            t2 = midnight + 120 * 60 * 1000,
            e3 = midnight + 130 * 60 * 1000,
        ))
        .unwrap();
        assert_eq!(
            daily_totals_on(&conn, midnight, None).unwrap(),
            (1900.0, 2400),
            "the walk past midnight stays yesterday's"
        );
        assert_eq!(
            daily_totals_on(&conn, midnight, Some(3)).unwrap(),
            (1500.0, 1800),
            "the live session is left out"
        );
        assert_eq!(
            daily_totals_on(&conn, midnight + 200 * 60 * 1000, None).unwrap(),
            (0.0, 0)
        );

        conn.execute(
            "UPDATE sessions SET belt_extra_meters = 250.0, belt_extra_seconds = 300 WHERE id = 2",
            [],
        )
        .unwrap();
        assert_eq!(
            daily_totals_on(&conn, midnight, None).unwrap(),
            (1900.0, 2400),
            "the cut minutes stay out of today"
        );
        assert_eq!(
            usage_since_on(&conn, midnight, None).unwrap(),
            (2150.0, 2700),
            "the belt service count keeps them"
        );
    }

    /// The schema exactly as the previous `init_db` created it (no automation_state,
    /// no indexes), which is what a database from the last build looks like.
    const PREVIOUS_INIT_DB_SCHEMA: &str = "
        CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            start_time INTEGER NOT NULL,
            end_time INTEGER NOT NULL,
            duration_seconds INTEGER DEFAULT 0,
            distance_meters INTEGER DEFAULT 0,
            raw_distance_meters INTEGER DEFAULT 0,
            calories REAL DEFAULT 0,
            steps INTEGER DEFAULT 0,
            raw_steps INTEGER DEFAULT 0,
            avg_speed REAL DEFAULT 0,
            raw_avg_speed REAL DEFAULT 0,
            avg_incline REAL DEFAULT 0,
            strava_id TEXT DEFAULT NULL,
            neural_heat REAL DEFAULT 0,
            neural_ticks INTEGER DEFAULT 0,
            last_hardware_time INTEGER DEFAULT 0,
            hardware_time_offset INTEGER DEFAULT 0
        );
        CREATE TABLE samples (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id INTEGER NOT NULL,
            timestamp INTEGER NOT NULL,
            speed REAL,
            incline REAL,
            distance REAL DEFAULT 0,
            raw_distance REAL DEFAULT 0,
            steps REAL DEFAULT 0,
            raw_steps REAL DEFAULT 0,
            raw_speed REAL DEFAULT 0,
            FOREIGN KEY(session_id) REFERENCES sessions(id)
        );";

    /// A database as an installed older build left it: no hardware_time_offset
    /// column, but automation_state and an index on samples.
    const OLDER_BUILD_SCHEMA: &str = "
        CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE automation_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            start_time INTEGER NOT NULL,
            end_time INTEGER NOT NULL,
            duration_seconds INTEGER DEFAULT 0,
            distance_meters INTEGER DEFAULT 0,
            raw_distance_meters INTEGER DEFAULT 0,
            calories REAL DEFAULT 0,
            steps INTEGER DEFAULT 0,
            raw_steps INTEGER DEFAULT 0,
            avg_speed REAL DEFAULT 0,
            raw_avg_speed REAL DEFAULT 0,
            avg_incline REAL DEFAULT 0,
            strava_id TEXT DEFAULT NULL
        , neural_heat REAL DEFAULT 0, neural_ticks INTEGER DEFAULT 0, last_hardware_time INTEGER DEFAULT 0);
        CREATE TABLE samples (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            session_id INTEGER NOT NULL,
            timestamp INTEGER NOT NULL,
            speed REAL,
            incline REAL,
            distance REAL DEFAULT 0,
            raw_distance REAL DEFAULT 0,
            steps REAL DEFAULT 0,
            raw_steps REAL DEFAULT 0,
            raw_speed REAL DEFAULT 0,
            FOREIGN KEY(session_id) REFERENCES sessions(id)
        );
        CREATE INDEX idx_samples_session ON samples(session_id);";

    fn latest() -> u32 {
        MIGRATIONS.len() as u32
    }

    fn version(conn: &Connection) -> u32 {
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    fn names(conn: &Connection, kind: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = ?1 ORDER BY name")
            .unwrap();
        let rows = stmt.query_map([kind], |r| r.get::<_, String>(0)).unwrap();
        rows.map(|r| r.unwrap()).collect()
    }

    fn temp_db(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("neon-strider-test-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("treadmill.db")
    }

    #[test]
    fn an_unused_session_row_is_dropped_but_a_walk_is_kept() {
        let conn = memory_db();
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 1000, 1000), (2, 1000, 1000);
             INSERT INTO samples (session_id, timestamp, speed, incline) VALUES (2, 1500, 3.5, 0);",
        )
        .unwrap();
        assert!(discard_empty_session(&conn, 1).unwrap());
        assert!(!discard_empty_session(&conn, 2).unwrap(), "it has samples");
        let left: Vec<i64> = conn
            .prepare("SELECT id FROM sessions")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(left, vec![2]);
    }
    #[test]
    fn existing_database_is_backed_up_before_migrating_and_not_after() {
        let path = temp_db("premigrate");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (id INTEGER PRIMARY KEY, start_time INTEGER, end_time INTEGER,
                 duration_seconds INTEGER, distance_meters REAL, calories REAL, strava_id TEXT);
                 INSERT INTO sessions (start_time, end_time, duration_seconds, distance_meters, calories)
                 VALUES (1, 2, 3, 4.0, 5.0);",
            )
            .unwrap();
        }
        let backups = path.parent().unwrap().join("backups");
        let count = || {
            std::fs::read_dir(&backups)
                .map(|d| {
                    d.filter_map(|e| e.ok())
                        .filter(|e| {
                            e.file_name()
                                .to_string_lossy()
                                .starts_with("treadmill-pre-v0-")
                        })
                        .count()
                })
                .unwrap_or(0)
        };

        drop(open_database(&path, &CopyHost).unwrap());
        assert_eq!(count(), 1, "old database copied before migrating");

        // Already migrated: opening again makes no further copy.
        drop(open_database(&path, &CopyHost).unwrap());
        assert_eq!(count(), 1);
    }

    #[test]
    fn fresh_database_needs_no_pre_migration_backup() {
        let path = temp_db("fresh-nobackup");
        drop(open_database(&path, &CopyHost).unwrap());
        assert!(!path.parent().unwrap().join("backups").exists());
    }

    fn seed_old_rows(conn: &Connection) {
        conn.execute(
            "INSERT INTO sessions (start_time, end_time, duration_seconds, distance_meters, calories, strava_id)
             VALUES (1000, 2000, 600, 1500, 80.5, '987')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO samples (session_id, timestamp, speed, incline) VALUES (1, 1500, 3.5, 2.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('beltLength', '120')",
            [],
        )
        .unwrap();
    }

    fn assert_rows_intact(conn: &Connection) {
        let mut stmt = conn
            .prepare(&format!("SELECT {} FROM sessions", SESSION_COLS))
            .unwrap();
        let sessions: Vec<Session> = stmt
            .query_map([], session_from_row)
            .unwrap()
            .map(|s| s.unwrap())
            .collect();
        assert_eq!(sessions.len(), 1);
        let s = &sessions[0];
        assert_eq!(
            (s.start_time, s.end_time, s.duration_seconds),
            (1000, 2000, 600)
        );
        assert_eq!(s.distance_meters, 1500.0);
        assert!((s.calories - 80.5).abs() < 1e-4);
        assert_eq!(s.strava_id.as_deref(), Some("987"));
        assert_eq!(s.hardware_time_offset, 0);
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM samples WHERE session_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(get_setting_str(conn, "beltLength").as_deref(), Some("120"));
    }

    fn assert_latest_schema(conn: &Connection) {
        assert_eq!(version(conn), latest());
        let tables = names(conn, "table");
        for t in [
            "settings",
            "automation_state",
            "sessions",
            "samples",
            "desk_days",
        ] {
            assert!(tables.iter().any(|n| n == t), "missing table {}", t);
        }
        let indexes = names(conn, "index");
        for i in ["idx_samples_session_time", "idx_sessions_start_time"] {
            assert!(indexes.iter().any(|n| n == i), "missing index {}", i);
        }
        // Covered by the (session_id, timestamp) index.
        assert!(!indexes.iter().any(|n| n == "idx_samples_session"));
    }

    #[test]
    fn migration_6_adds_heart_rate_columns_that_old_rows_leave_empty() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (i, m) in MIGRATIONS[..5].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            m(&tx).unwrap();
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
            tx.commit().unwrap();
        }
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);
             INSERT INTO samples (session_id, timestamp, speed, incline) VALUES (1, 1000, 3.0, 0);",
        )
        .unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), latest());
        // Running it again (a half-applied file) changes nothing.
        let tx = conn.transaction().unwrap();
        migration_6_heart_rate(&tx).unwrap();
        tx.commit().unwrap();

        let old = samples_of(&conn, 1).unwrap();
        assert_eq!(old[0].heart_rate, None);
        let row = conn
            .query_row(
                &format!("SELECT {} FROM sessions WHERE id = 1", SESSION_COLS),
                [],
                session_from_row,
            )
            .unwrap();
        assert_eq!((row.avg_heart_rate, row.max_heart_rate), (None, None));
    }

    #[test]
    fn migration_12_gives_old_desk_days_zero_pc_walk_share_and_counts_never_go_down() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (i, m) in MIGRATIONS[..11].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            m(&tx).unwrap();
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
            tx.commit().unwrap();
        }
        conn.execute(
            "INSERT INTO desk_days (day, first_input_ms) VALUES ('2026-11-20', 5)",
            [],
        )
        .unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), latest());
        // Running it again (a half-applied file) changes nothing.
        let tx = conn.transaction().unwrap();
        migration_12_pc_walk_share(&tx).unwrap();
        tx.commit().unwrap();
        assert_eq!(
            pc_walk_share_row(&conn, "2026-11-20").unwrap(),
            Some((0, 0, String::new()))
        );
        assert_eq!(pc_walk_share_row(&conn, "2026-11-21").unwrap(), None);

        // A new day gets its row; an existing one keeps its first input time.
        upsert_pc_walk_share(&conn, "2026-11-21", 9, 600, 240, "").unwrap();
        upsert_pc_walk_share(&conn, "2026-11-20", 99, 3_000, 1_200, "").unwrap();
        assert_eq!(
            pc_walk_share_row(&conn, "2026-11-21").unwrap(),
            Some((600, 240, String::new()))
        );
        assert_eq!(
            pc_walk_share_row(&conn, "2026-11-20").unwrap(),
            Some((3_000, 1_200, String::new()))
        );
        let first: i64 = conn
            .query_row(
                "SELECT first_input_ms FROM desk_days WHERE day = '2026-11-20'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(first, 5);
        // An older write landing late leaves the newer counts.
        upsert_pc_walk_share(&conn, "2026-11-21", 9, 540, 200, "").unwrap();
        assert_eq!(
            pc_walk_share_row(&conn, "2026-11-21").unwrap(),
            Some((600, 240, String::new()))
        );
    }

    #[test]
    fn migration_13_gives_old_desk_days_no_slots_and_a_late_write_keeps_newer_ones() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (i, m) in MIGRATIONS[..12].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            m(&tx).unwrap();
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
            tx.commit().unwrap();
        }
        conn.execute(
            "INSERT INTO desk_days (day, first_input_ms, active_s, walked_s)
             VALUES ('2026-11-22', 5, 900, 300)",
            [],
        )
        .unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), latest());
        // Running it again (a half-applied file) changes nothing.
        let tx = conn.transaction().unwrap();
        migration_14_today_slots(&tx).unwrap();
        tx.commit().unwrap();
        assert_eq!(
            pc_walk_share_row(&conn, "2026-11-22").unwrap(),
            Some((900, 300, String::new()))
        );

        upsert_pc_walk_share(&conn, "2026-11-23", 9, 600, 300, "96:300:0,97:300:300").unwrap();
        // An older write landing late keeps the newer slots and counts.
        upsert_pc_walk_share(&conn, "2026-11-23", 9, 300, 0, "96:300:0").unwrap();
        assert_eq!(
            pc_walk_share_row(&conn, "2026-11-23").unwrap(),
            Some((600, 300, "96:300:0,97:300:300".to_string()))
        );
        // A newer one replaces them.
        upsert_pc_walk_share(&conn, "2026-11-23", 9, 660, 360, "96:300:0,97:360:360").unwrap();
        assert_eq!(
            pc_walk_share_row(&conn, "2026-11-23").unwrap(),
            Some((660, 360, "96:300:0,97:360:360".to_string()))
        );
    }

    #[test]
    fn migration_13_adds_key_presses_that_old_samples_leave_empty() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (i, m) in MIGRATIONS[..12].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            m(&tx).unwrap();
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
            tx.commit().unwrap();
        }
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);
             INSERT INTO samples (session_id, timestamp, speed, incline) VALUES (1, 1000, 3.0, 0);",
        )
        .unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), latest());
        // Running it again (a half-applied file) changes nothing.
        let tx = conn.transaction().unwrap();
        migration_13_key_presses(&tx).unwrap();
        tx.commit().unwrap();
        assert_eq!(samples_of(&conn, 1).unwrap()[0].key_presses, None);
        // A walk without counts is not one of the typing walks.
        assert!(typing_walks_of(&conn, 20).unwrap().is_empty());
    }

    #[test]
    fn typing_walks_are_the_newest_walks_with_counts() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 100, 100), (2, 200, 200), (3, 300, 300);",
        )
        .unwrap();
        let keyed = |k: Option<u16>| Sample {
            key_presses: k,
            ..hr_sample(None)
        };
        insert_sample(&conn, 1, &keyed(None), 1000).unwrap();
        insert_sample(&conn, 1, &keyed(Some(40)), 2000).unwrap();
        insert_sample(&conn, 2, &keyed(None), 3000).unwrap();
        insert_sample(&conn, 3, &keyed(Some(70)), 4000).unwrap();
        let walks = typing_walks_of(&conn, 20).unwrap();
        // Walk 2 has no counts; the newest comes first.
        assert_eq!(walks.len(), 2);
        assert_eq!(walks[0][0].key_presses, Some(70));
        assert_eq!(walks[1].len(), 2);
        assert_eq!(walks[1][1].key_presses, Some(40));
        assert_eq!(typing_walks_of(&conn, 1).unwrap().len(), 1);
    }

    fn hr_sample(heart_rate: Option<u16>) -> Sample {
        Sample {
            timestamp: None,
            speed: 3.0,
            incline: 0.0,
            distance: 0.0,
            raw_distance: 0.0,
            steps: 0.0,
            raw_steps: 0.0,
            estimated_steps: 0.0,
            raw_speed: 3.0,
            heart_rate,
            key_presses: None,
            cadence: None,
        }
    }

    fn walk_row() -> Session {
        Session {
            id: None,
            start_time: 0,
            end_time: 0,
            duration_seconds: 4,
            distance_meters: 4.0,
            raw_distance_meters: 4.0,
            calories: 0.0,
            steps: 0.0,
            raw_steps: 0.0,
            estimated_steps: 0.0,
            avg_speed: 3.0,
            raw_avg_speed: 3.0,
            avg_incline: 0.0,
            strava_id: None,
            neural_heat: 0.0,
            neural_ticks: 0,
            last_hardware_time: 0,
            hardware_time_offset: 0,
            avg_heart_rate: None,
            max_heart_rate: None,
            program_name: None,
            program_runs: Vec::new(),
            avg_cadence: None,
            climb_m: 0.0,
            backed_up: false,
            from_device: None,
        }
    }

    /// A flush as the engine sends it: `walk_row` with the heart rate of the
    /// running totals.
    fn flushed_row(totals: &HeartRateTotals) -> Session {
        let mut row = walk_row();
        row.avg_heart_rate = totals.avg();
        row.max_heart_rate = totals.max;
        row
    }

    /// The flush query before #277, which rescanned the walk's samples.
    fn old_flush_heart_rate(conn: &Connection, id: i64) -> (Option<u16>, Option<u16>) {
        conn.query_row(
            "SELECT (SELECT CAST(ROUND(AVG(heart_rate)) AS INTEGER) FROM samples WHERE session_id = ?1),
                    (SELECT MAX(heart_rate) FROM samples WHERE session_id = ?1)",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    }

    fn saved_session(conn: &Connection, id: i64) -> Session {
        conn.query_row(
            &format!("SELECT {} FROM sessions WHERE id = ?1", SESSION_COLS),
            params![id],
            session_from_row,
        )
        .unwrap()
    }

    #[test]
    fn heart_rate_saves_per_second_and_the_session_keeps_its_average_and_maximum() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch("INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);")
            .unwrap();
        // A dropped reading in the middle stays empty and doesn't pull the average down.
        let mut totals = HeartRateTotals::default();
        for (t, bpm) in [
            (1000, Some(100)),
            (2000, None),
            (3000, Some(111)),
            (4000, Some(124)),
        ] {
            insert_sample(&conn, 1, &hr_sample(bpm), t).unwrap();
            totals.add(bpm);
        }
        let back: Vec<Option<u16>> = samples_of(&conn, 1)
            .unwrap()
            .iter()
            .map(|s| s.heart_rate)
            .collect();
        assert_eq!(back, vec![Some(100), None, Some(111), Some(124)]);

        update_session(&conn, 1, &flushed_row(&totals), 5000).unwrap();
        let row = saved_session(&conn, 1);
        // (100 + 111 + 124) / 3 = 111.67, rounded.
        assert_eq!(row.avg_heart_rate, Some(112));
        assert_eq!(row.max_heart_rate, Some(124));

        // A later flush folds in the newer seconds too.
        insert_sample(&conn, 1, &hr_sample(Some(130)), 6000).unwrap();
        totals.add(Some(130));
        update_session(&conn, 1, &flushed_row(&totals), 7000).unwrap();
        let row = saved_session(&conn, 1);
        assert_eq!(row.avg_heart_rate, Some(116));
        assert_eq!(row.max_heart_rate, Some(130));
    }

    #[test]
    fn migration_15_leaves_old_walks_without_a_program_and_an_update_keeps_the_saved_one() {
        let mut conn = Connection::open_in_memory().unwrap();
        for (i, m) in MIGRATIONS[..12].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            m(&tx).unwrap();
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
            tx.commit().unwrap();
        }
        conn.execute_batch("INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);")
            .unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), latest());
        // Running it again (a half-applied file) changes nothing.
        let tx = conn.transaction().unwrap();
        migration_15_session_program(&tx).unwrap();
        tx.commit().unwrap();
        assert_eq!(saved_session(&conn, 1).program_name, None);

        let mut row = walk_row();
        row.program_name = Some("Brisk".to_string());
        update_session(&conn, 1, &row, 5000).unwrap();
        assert_eq!(
            saved_session(&conn, 1).program_name.as_deref(),
            Some("Brisk")
        );
        // A flush after a reconnect that has no program keeps the saved name.
        update_session(&conn, 1, &walk_row(), 6000).unwrap();
        assert_eq!(
            saved_session(&conn, 1).program_name.as_deref(),
            Some("Brisk")
        );
        row.program_name = Some("Brisk + VO2 max".to_string());
        update_session(&conn, 1, &row, 7000).unwrap();
        let back = saved_session(&conn, 1);
        assert_eq!(back.program_name.as_deref(), Some("Brisk + VO2 max"));
        let json = serde_json::to_value(&back).unwrap();
        assert_eq!(json["program_name"], "Brisk + VO2 max");
    }

    #[test]
    fn a_walk_without_a_sensor_saves_no_heart_rate() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch("INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);")
            .unwrap();
        insert_sample(&conn, 1, &hr_sample(None), 1000).unwrap();
        insert_sample(&conn, 1, &hr_sample(None), 2000).unwrap();
        let totals = heart_rate_totals(&conn, 1).unwrap();
        assert_eq!(totals, HeartRateTotals::default());
        update_session(&conn, 1, &flushed_row(&totals), 3000).unwrap();
        let row = saved_session(&conn, 1);
        assert_eq!((row.avg_heart_rate, row.max_heart_rate), (None, None));
        assert_eq!(row.duration_seconds, 4);
        // The row goes to the windows with the fields as null.
        let json = serde_json::to_value(&row).unwrap();
        assert!(json["avg_heart_rate"].is_null());
        assert!(json["max_heart_rate"].is_null());
    }

    #[test]
    fn running_heart_rate_matches_the_old_flush_query_every_second() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch("INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);")
            .unwrap();
        // Drops, repeats, a new maximum late on and averages that land on .5
        // (100, 101 -> 100.5), so rounding is checked as well.
        let mut seed: u32 = 7;
        let mut rates: Vec<Option<u16>> = vec![None, Some(100), Some(101), None, Some(60)];
        for _ in 0..400 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let r = (seed >> 16) % 160;
            rates.push(if r < 15 { None } else { Some(40 + r as u16) });
        }
        rates.push(Some(220));
        let mut totals = HeartRateTotals::default();
        for (i, bpm) in rates.iter().enumerate() {
            insert_sample(&conn, 1, &hr_sample(*bpm), 1000 * (i as i64 + 1)).unwrap();
            totals.add(*bpm);
            assert_eq!(
                (totals.avg(), totals.max),
                old_flush_heart_rate(&conn, 1),
                "after sample {}",
                i
            );
            // The resume seed reads back the same totals.
            assert_eq!(heart_rate_totals(&conn, 1).unwrap(), totals);
        }
        update_session(&conn, 1, &flushed_row(&totals), 999_000).unwrap();
        let row = saved_session(&conn, 1);
        assert_eq!(
            (row.avg_heart_rate, row.max_heart_rate),
            old_flush_heart_rate(&conn, 1)
        );
    }

    #[test]
    fn a_resumed_walk_carries_its_heart_rate_on_from_the_saved_samples() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);
             INSERT INTO sessions (id, start_time, end_time) VALUES (2, 0, 0);",
        )
        .unwrap();
        // Another walk's samples stay out of this one's totals.
        insert_sample(&conn, 2, &hr_sample(Some(190)), 500).unwrap();
        for (t, bpm) in [(1000, Some(98)), (2000, Some(131)), (3000, None)] {
            insert_sample(&conn, 1, &hr_sample(bpm), t).unwrap();
        }
        // The app restarts: the running totals are gone and seeded once.
        let mut totals = heart_rate_totals(&conn, 1).unwrap();
        assert_eq!(
            totals,
            HeartRateTotals {
                sum: 229,
                count: 2,
                max: Some(131)
            }
        );
        for (t, bpm) in [(4000, Some(105)), (5000, Some(120))] {
            insert_sample(&conn, 1, &hr_sample(bpm), t).unwrap();
            totals.add(bpm);
        }
        update_session(&conn, 1, &flushed_row(&totals), 6000).unwrap();
        let row = saved_session(&conn, 1);
        assert_eq!(
            (row.avg_heart_rate, row.max_heart_rate),
            old_flush_heart_rate(&conn, 1)
        );
        assert_eq!(
            (row.avg_heart_rate, row.max_heart_rate),
            (Some(114), Some(131))
        );
    }

    /// The owner's database as of 2026-11-26: the unread keys go, the keys
    /// that run keep their values, and the old automation's rows go.
    #[test]
    fn migration_17_deletes_the_unread_settings_and_keeps_the_ones_that_run() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 16);
        let kept = [
            ("strava_daily_rollup_enabled", "false"),
            ("shift_end_time", "\"18:00\""),
            ("seated_minutes", "45"),
            ("maxSpeed", "4"),
            ("minSpeed", "0.6"),
            ("maxIncline", "6"),
            ("tiltMultiplier", "1.5"),
            ("inclineOffset", "5"),
            ("focusStabilityEnabled", "true"),
            ("neuralFloorPct", "90"),
            ("neuralSensitivity", "medium"),
            ("lastDeviceId", "F1:7C:19:92:55:E5"),
            ("calibrationPoints", "[]"),
            ("calibrationPoints:F17C199255E5", "[]"),
        ];
        for (k, v) in kept {
            conn.put(k, v).unwrap();
        }
        for k in DEAD_SETTINGS_V17 {
            conn.put(k, "1").unwrap();
        }
        for k in OLD_AUTOMATION_STATE_V17 {
            conn.execute(
                "INSERT INTO automation_state (key, value) VALUES (?1, '1')",
                params![k],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO automation_state (key, value) VALUES ('desk_timers', '{}')",
            [],
        )
        .unwrap();
        // Through 17 only: migration 27 moves the limits on (#578).
        migrate_through(&mut conn, 17);
        for k in DEAD_SETTINGS_V17 {
            assert_eq!(conn.get(k), None, "{k}");
        }
        for (k, v) in kept {
            assert_eq!(conn.get(k).as_deref(), Some(v), "{k}");
        }
        let state: Vec<String> = conn
            .prepare("SELECT key FROM automation_state")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(state, vec!["desk_timers".to_string()]);
    }

    /// Every key migration 17 deletes is unread: no source file of the app
    /// (Rust or the windows) names it, outside the migration's own list.
    #[test]
    fn no_code_reads_a_key_migration_17_deletes() {
        fn files(dir: &Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if !path.ends_with("bindings") {
                        files(&path, out);
                    }
                } else if path
                    .extension()
                    .is_some_and(|e| e == "rs" || e == "ts" || e == "tsx")
                {
                    out.push(path);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut all = Vec::new();
        files(&root.join("src"), &mut all);
        files(&root.join("../src"), &mut all);
        let this = root.join("src").join("persistence.rs");
        // A calibration point's JSON field of the same name, not a setting.
        let point_field = |key: &str, path: &Path| {
            key == "distanceScale"
                && (path.ends_with("protocol.rs") || path.ends_with("calibration.rs"))
        };
        for key in DEAD_SETTINGS_V17 {
            let quoted = format!("\"{key}\"");
            for path in &all {
                if *path == this || point_field(key, path) {
                    continue;
                }
                let text = std::fs::read_to_string(path).unwrap();
                assert!(
                    !text.contains(&quoted),
                    "{key} is named in {}",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn migration_16_swaps_the_samples_index_and_keeps_the_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 15);
        assert_eq!(version(&conn), 15);
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);
             INSERT INTO samples (session_id, timestamp, speed, incline, heart_rate) VALUES (1, 3000, 3.0, 0, 110);
             INSERT INTO samples (session_id, timestamp, speed, incline, heart_rate) VALUES (1, 1000, 3.0, 0, 100);",
        )
        .unwrap();
        assert!(names(&conn, "index")
            .iter()
            .any(|n| n == "idx_samples_session"));
        assert_eq!(migrate(&mut conn).unwrap(), latest());
        // Running it again (a half-applied file) changes nothing.
        let tx = conn.transaction().unwrap();
        migration_16_samples_session_time(&tx).unwrap();
        tx.commit().unwrap();

        let indexes = names(&conn, "index");
        assert!(indexes.iter().any(|n| n == "idx_samples_session_time"));
        assert!(!indexes.iter().any(|n| n == "idx_samples_session"));
        let times: Vec<Option<i64>> = samples_of(&conn, 1)
            .unwrap()
            .iter()
            .map(|s| s.timestamp)
            .collect();
        assert_eq!(times, vec![Some(1000), Some(3000)]);
        assert_eq!(
            heart_rate_totals(&conn, 1).unwrap(),
            HeartRateTotals {
                sum: 210,
                count: 2,
                max: Some(110)
            }
        );
        // Reading a walk back walks the index in order: no sort step.
        let plan: Vec<String> = conn
            .prepare(
                "EXPLAIN QUERY PLAN SELECT timestamp, speed FROM samples
                 WHERE session_id = 1 ORDER BY timestamp ASC",
            )
            .unwrap()
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert!(
            plan.iter().any(|d| d.contains("idx_samples_session_time")),
            "{:?}",
            plan
        );
        assert!(
            !plan.iter().any(|d| d.contains("TEMP B-TREE")),
            "{:?}",
            plan
        );
    }

    /// The upload path (auto-sync and "Save for Strava" both read the walk
    /// back this way, then build the TCX with `plan_activity`).
    fn uploaded_tcx(conn: &Connection, id: i64) -> String {
        let session = saved_session(conn, id);
        let samples = samples_of(conn, id).unwrap();
        let plan = crate::strava_plan::plan_activity(
            &[(session, samples)],
            crate::strava_plan::Naming::Walk,
            &crate::strava_template::Templates::default(),
            None,
        );
        let crate::strava_plan::Payload::Tcx(tcx) = plan.payload else {
            panic!("expected a TCX")
        };
        tcx
    }

    fn saved_walk(conn: &mut Connection, rates: &[Option<u16>]) {
        migrate(conn).unwrap();
        conn.execute_batch("INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 10000);")
            .unwrap();
        for (i, bpm) in rates.iter().enumerate() {
            let mut sample = hr_sample(*bpm);
            sample.distance = i as f32;
            insert_sample(conn, 1, &sample, 1000 * (i as i64 + 1)).unwrap();
        }
        let totals = heart_rate_totals(conn, 1).unwrap();
        update_session(conn, 1, &flushed_row(&totals), 10000).unwrap();
    }

    #[test]
    fn a_saved_walk_uploads_its_heart_rate() {
        let mut conn = Connection::open_in_memory().unwrap();
        saved_walk(&mut conn, &[Some(98), Some(104), None, Some(117)]);
        let tcx = uploaded_tcx(&conn, 1);
        // One per trackpoint with a reading; the dropped second has none.
        assert_eq!(tcx.matches("<Trackpoint>").count(), 4);
        assert_eq!(tcx.matches("<HeartRateBpm>").count(), 3);
        assert!(tcx.contains("<HeartRateBpm><Value>98</Value></HeartRateBpm>"));
        assert!(tcx.contains("<HeartRateBpm><Value>117</Value></HeartRateBpm>"));
        assert!(tcx.contains("<AverageHeartRateBpm><Value>106</Value></AverageHeartRateBpm>"));
        assert!(tcx.contains("<MaximumHeartRateBpm><Value>117</Value></MaximumHeartRateBpm>"));
    }

    /// Cadence round-trips through the samples, its average through the
    /// session row and the totals a resume reads, and the upload carries it.
    #[test]
    fn a_saved_walk_keeps_and_uploads_its_cadence() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch("INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 10000);")
            .unwrap();
        for (i, spm) in [Some(98), None, Some(103)].into_iter().enumerate() {
            let mut sample = hr_sample(None);
            sample.distance = i as f32;
            sample.cadence = spm;
            insert_sample(&conn, 1, &sample, 1000 * (i as i64 + 1)).unwrap();
        }
        let totals = sample_totals(&conn, 1, "cadence").unwrap();
        assert_eq!(
            (totals.sum, totals.count, totals.avg()),
            (201, 2, Some(101))
        );
        let mut row = walk_row();
        row.avg_cadence = totals.avg();
        update_session(&conn, 1, &row, 10000).unwrap();
        assert_eq!(saved_session(&conn, 1).avg_cadence, Some(101));
        let cadences: Vec<Option<u16>> = samples_of(&conn, 1)
            .unwrap()
            .iter()
            .map(|s| s.cadence)
            .collect();
        assert_eq!(cadences, [Some(98), None, Some(103)]);
        let tcx = uploaded_tcx(&conn, 1);
        assert_eq!(tcx.matches("<RunCadence>").count(), 2);
        assert!(tcx.contains("<RunCadence>49</RunCadence>"));
        // Cut after the first sample: the average is the kept samples'.
        let cut = cut_session(&conn, 1, 1500, 0).unwrap();
        assert!(cut.is_some());
        assert_eq!(saved_session(&conn, 1).avg_cadence, Some(98));
    }

    /// Migration 22 adds the columns empty: older walks have no cadence.
    #[test]
    fn migration_22_leaves_older_walks_without_cadence() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 21);
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 1000, 2000);
             INSERT INTO samples (session_id, timestamp, speed, incline) VALUES (1, 1500, 3.0, 0);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), latest());
        assert_eq!(saved_session(&conn, 1).avg_cadence, None);
        assert_eq!(samples_of(&conn, 1).unwrap()[0].cadence, None);
    }

    #[test]
    fn a_saved_walk_without_heart_rate_uploads_as_before() {
        let mut conn = Connection::open_in_memory().unwrap();
        saved_walk(&mut conn, &[None, None, None]);
        let tcx = uploaded_tcx(&conn, 1);
        assert_eq!(tcx.matches("<Trackpoint>").count(), 3);
        assert!(!tcx.contains("HeartRate"));
    }

    /// The programs JSON v1.6 seeded, as `persist` wrote it.
    const V1_SEEDS: &str = r#"[{"id":1,"name":"Post-meal","steps":[{"duration_minutes":10.0,"speed_kmh":4.0,"incline_pct":10.0}],"repeat_every_minutes":null},{"id":2,"name":"Workday","steps":[{"duration_minutes":5.0,"speed_kmh":3.0,"incline_pct":5.0}],"repeat_every_minutes":30.0},{"id":3,"name":"Focus","steps":[{"duration_minutes":null,"speed_kmh":2.5,"incline_pct":5.0}],"repeat_every_minutes":null}]"#;

    fn migrated_to_v2() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        for (i, m) in MIGRATIONS[..2].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            m(&tx).unwrap();
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
            tx.commit().unwrap();
        }
        conn
    }

    /// Apply the migrations the file hasn't seen, up to and including number
    /// `last`, so a test of an older migration sees what it left.
    fn migrate_through(conn: &mut Connection, last: usize) {
        let from = version(conn) as usize;
        for (i, m) in MIGRATIONS.iter().enumerate().take(last).skip(from) {
            let tx = conn.transaction().unwrap();
            m(&tx).unwrap();
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))
                .unwrap();
            tx.commit().unwrap();
        }
    }

    fn set(conn: &Connection, key: &str, value: &str) {
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, value],
        )
        .unwrap();
    }

    fn stored_programs(conn: &Connection) -> Vec<crate::programs::Program> {
        serde_json::from_str(&get_setting_str(conn, "programs").unwrap()).unwrap()
    }

    #[test]
    fn migration_3_on_a_fresh_database_writes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        for key in ["programs", "program_next_id", "seated_minutes"] {
            assert_eq!(get_setting_str(&conn, key), None, "{}", key);
        }
    }

    #[test]
    fn migration_3_moves_unedited_seeds_and_the_default_to_the_research_values() {
        let mut conn = migrated_to_v2();
        set(&conn, "programs", V1_SEEDS);
        set(&conn, "program_next_id", "4");
        set(&conn, "seated_minutes", "60");
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), latest());
        // Exactly what a new install now starts with.
        assert_eq!(stored_programs(&conn), crate::programs::seed_programs());
        assert_eq!(
            get_setting_str(&conn, "program_next_id").as_deref(),
            Some("9")
        );
        // 60 moves to 30 (migration 3), then 30 to 20 (migration 20).
        assert_eq!(
            get_setting_str(&conn, "seated_minutes").as_deref(),
            Some("20")
        );
    }

    #[test]
    fn migration_3_keeps_what_the_user_changed() {
        let mut conn = migrated_to_v2();
        // Post-meal edited to 15 min, Focus deleted, a program of their own
        // with a higher id, and a sitting time they picked.
        let edited = V1_SEEDS
            .replacen("\"duration_minutes\":10.0", "\"duration_minutes\":15.0", 1)
            .replace(
                r#",{"id":3,"name":"Focus","steps":[{"duration_minutes":null,"speed_kmh":2.5,"incline_pct":5.0}],"repeat_every_minutes":null}"#,
                r#",{"id":7,"name":"Brisk","steps":[{"duration_minutes":20.0,"speed_kmh":4.5,"incline_pct":0.0}],"repeat_every_minutes":null}"#,
            );
        set(&conn, "programs", &edited);
        set(&conn, "program_next_id", "9");
        set(&conn, "seated_minutes", "45");
        migrate_through(&mut conn, 7);
        let list = stored_programs(&conn);
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["Post-meal", "Workday", "Brisk", "Micro-break", "VO2 max"]
        );
        // The edited Post-meal is untouched; the unedited Workday gains its note.
        assert_eq!(list[0].steps[0].duration_minutes, Some(15.0));
        assert_eq!(list[0].steps[0].incline_pct, 10.0);
        assert_eq!(list[0].note, None);
        assert!(list[1].note.is_some());
        // Their own "Brisk" is kept and not duplicated; Micro-break takes the next id.
        assert_eq!(list[2].id, 7);
        assert_eq!(list[2].steps[0].speed_kmh, 4.5);
        assert_eq!(list[3].id, 9);
        assert_eq!(list[4].id, 10);
        assert_eq!(
            get_setting_str(&conn, "program_next_id").as_deref(),
            Some("11")
        );
        assert_eq!(
            get_setting_str(&conn, "seated_minutes").as_deref(),
            Some("45")
        );
        // Forced to run again, nothing changes.
        let before = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 2").unwrap();
        migrate_through(&mut conn, 7);
        assert_eq!(get_setting_str(&conn, "programs"), before);
    }

    #[test]
    fn migration_4_adds_vo2_max_once_and_keeps_a_namesake() {
        let list = |conn: &Connection| stored_programs(conn);
        let mut conn = migrated_to_v2();
        set(&conn, "programs", V1_SEEDS);
        migrate_through(&mut conn, 7);
        let first = list(&conn);
        assert_eq!(first.iter().filter(|p| p.name == "VO2 max").count(), 1);
        assert_eq!(first.last().unwrap().steps.len(), 10);
        // Forced to run again, nothing changes.
        let before = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 3").unwrap();
        migrate_through(&mut conn, 7);
        assert_eq!(get_setting_str(&conn, "programs"), before);

        // A program of their own with that name is kept as it is.
        let mut conn = migrated_to_v2();
        let own = r#"[{"id":1,"name":"VO2 max","steps":[{"duration_minutes":20.0,"speed_kmh":5.0,"incline_pct":0.0}],"repeat_every_minutes":null}]"#;
        set(&conn, "programs", own);
        migrate_through(&mut conn, 7);
        let l = list(&conn);
        assert_eq!(l.len(), 3, "Micro-break and Brisk come from migration 3");
        assert_eq!(l.iter().filter(|p| p.name == "VO2 max").count(), 1);
        assert_eq!(l[0].steps.len(), 1);
    }

    #[test]
    fn migration_7_puts_zones_on_an_untouched_vo2_max_only() {
        let zoned =
            |p: &crate::programs::Program| p.steps.iter().filter(|s| s.zone.is_some()).count();
        let mut conn = migrated_to_v2();
        set(&conn, "programs", V1_SEEDS);
        migrate_through(&mut conn, 7);
        let l = stored_programs(&conn);
        assert_eq!(l.len(), 6, "nothing added or removed");
        let vo2 = l.iter().find(|p| p.name == "VO2 max").unwrap();
        assert_eq!(zoned(vo2), 4);
        for s in &vo2.steps {
            let want = (s.incline_pct > 0.0).then_some(crate::programs::HeartZone {
                low_pct: 85.0,
                high_pct: 95.0,
                trim: None,
                reach: None,
            });
            assert_eq!(s.zone, want, "{:?}", s);
        }
        assert!(vo2.note.is_some(), "the note stays");
        assert!(l
            .iter()
            .filter(|p| p.name != "VO2 max")
            .all(|p| zoned(p) == 0));
        // Forced to run again, nothing changes.
        let before = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 6").unwrap();
        migrate_through(&mut conn, 7);
        assert_eq!(get_setting_str(&conn, "programs"), before);

        // A VO2 max the user edited (a faster climb, so no note) is left alone,
        // and so is a renamed copy of the seed.
        let mut list = stored_programs(&conn);
        for p in &mut list {
            for s in &mut p.steps {
                s.zone = None;
            }
        }
        let mut renamed = list.iter().find(|p| p.name == "VO2 max").unwrap().clone();
        renamed.id = 99;
        renamed.name = "My 4x4".to_string();
        let edited = list.iter_mut().find(|p| p.name == "VO2 max").unwrap();
        edited.steps[1].speed_kmh = 6.5;
        edited.note = None;
        list.push(renamed);
        let raw = serde_json::to_string(&list).unwrap();
        set(&conn, "programs", &raw);
        conn.execute_batch("PRAGMA user_version = 6").unwrap();
        migrate_through(&mut conn, 7);
        assert_eq!(
            get_setting_str(&conn, "programs").as_deref(),
            Some(raw.as_str())
        );

        // An empty or unreadable list stays as it is.
        for raw in ["[]", "not json"] {
            let mut conn = migrated_to_v2();
            set(&conn, "programs", raw);
            conn.execute_batch("PRAGMA user_version = 6").unwrap();
            migrate_through(&mut conn, 7);
            assert_eq!(get_setting_str(&conn, "programs").as_deref(), Some(raw));
        }
    }

    /// A v1.6 install brought up to migration 7: Post-meal, Workday, Focus,
    /// Micro-break (id 4), Brisk and VO2 max, all untouched.
    fn seeds_at_v7() -> Connection {
        let mut conn = migrated_to_v2();
        set(&conn, "programs", V1_SEEDS);
        migrate_through(&mut conn, 7);
        conn
    }

    /// `list` without the programs migration 8 adds or gives a new note, so
    /// what is left is what migration 8 may change.
    fn break_programs(mut list: Vec<crate::programs::Program>) -> Vec<crate::programs::Program> {
        let other = ["Interval walk", "Post-meal", "Focus", "Brisk", "VO2 max"];
        list.retain(|p| !other.contains(&p.name.as_str()));
        list
    }

    fn rerun_from_7(conn: &mut Connection) {
        conn.execute_batch("PRAGMA user_version = 7").unwrap();
        migrate(conn).unwrap();
    }

    /// The settings table as migration 8 left it, with these rows.
    fn at_v8(rows: &[(&str, &str)]) -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 8);
        for (k, v) in rows {
            set(&conn, k, v);
        }
        conn
    }

    /// The seeds a v1.6 install holds after migration 9: no step has a kind.
    fn seeds_at_v9() -> Connection {
        let mut conn = seeds_at_v7();
        migrate_through(&mut conn, 9);
        conn
    }

    fn kinds(p: &crate::programs::Program) -> Vec<Option<crate::programs::StepKind>> {
        p.steps.iter().map(|s| s.kind).collect()
    }

    #[test]
    fn migration_10_gives_unedited_seeds_their_kinds() {
        use crate::programs::StepKind::*;
        let mut conn = seeds_at_v9();
        assert!(stored_programs(&conn)
            .iter()
            .all(|p| p.steps.iter().all(|s| s.kind.is_none())));
        migrate(&mut conn).unwrap();
        let list = stored_programs(&conn);
        let named = |n: &str| list.iter().find(|p| p.name == n).unwrap();
        for n in ["Post-meal", "Workday", "Focus", "Brisk"] {
            assert_eq!(kinds(named(n)), vec![Some(Walk)], "{}", n);
        }
        let mut vo2 = vec![Some(WarmUp)];
        for _ in 0..4 {
            vo2.extend([Some(Interval), Some(Rest)]);
        }
        vo2.push(Some(CoolDown));
        assert_eq!(kinds(named("VO2 max")), vo2);
        let mut walk = vec![Some(WarmUp)];
        for _ in 0..5 {
            walk.extend([Some(Interval), Some(Rest)]);
        }
        assert_eq!(kinds(named("Interval walk")), walk);
        // Nothing but the kinds changed: the same list as a new install.
        assert_eq!(list, crate::programs::seed_programs());
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 9").unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    #[test]
    fn migration_10_leaves_edited_programs_alone() {
        use crate::programs::StepKind;
        let mut conn = seeds_at_v9();
        let mut list = stored_programs(&conn);
        let mut edit = |name: &str, f: &dyn Fn(&mut crate::programs::Program)| {
            f(list.iter_mut().find(|p| p.name == name).unwrap());
        };
        // A new pace (the save drops the note), a rename, a kind of the
        // user's own, a zone taken off a climb, and a micro-break kept as
        // Micro-break by migration 8 at its new note.
        edit("Workday", &|p| {
            p.steps[0].speed_kmh = 3.5;
            p.note = None;
        });
        edit("Focus", &|p| p.name = "Deep work".to_string());
        edit("Brisk", &|p| p.steps[0].kind = Some(StepKind::Interval));
        edit("VO2 max", &|p| p.steps[1].zone = None);
        edit("Interval walk", &|p| p.steps.truncate(5));
        let mut micro = list.iter().find(|p| p.name == "Post-meal").unwrap().clone();
        micro.id = 30;
        micro.name = "Micro-break".to_string();
        micro.steps[0].duration_minutes = Some(2.0);
        micro.steps[0].speed_kmh = 3.2;
        micro.steps[0].incline_pct = 0.0;
        micro.repeat_every_minutes = Some(20.0);
        micro.note = Some(MICRO_BREAK_NOTE_V8.to_string());
        list.push(micro);
        set(&conn, "programs", &serde_json::to_string(&list).unwrap());
        migrate_through(&mut conn, 29);
        let after = stored_programs(&conn);
        for (before, now) in list.iter().zip(&after) {
            match before.name.as_str() {
                "Post-meal" | "Micro-break" => {
                    assert_eq!(kinds(now), vec![Some(StepKind::Walk)], "{}", now.name);
                    assert_eq!(now.steps[0].speed_kmh, before.steps[0].speed_kmh);
                }
                _ => assert_eq!(now, before, "{}", before.name),
            }
        }
        assert_eq!(after.len(), list.len());
    }

    #[test]
    fn migration_10_leaves_an_empty_or_unreadable_list_alone() {
        assert_eq!(step_kinds_v10("[]"), None);
        assert_eq!(step_kinds_v10("not json"), None);
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(get_setting_str(&conn, "programs"), None);
    }

    /// The seeded programs as migration 10 left them, with no pulse target.
    fn seeds_at_v10() -> Connection {
        let mut conn = seeds_at_v9();
        migrate_through(&mut conn, 10);
        conn
    }

    fn pulse_ends(p: &crate::programs::Program) -> Vec<Option<f32>> {
        p.steps
            .iter()
            .map(|s| s.pulse_end.map(|e| e.below_pct))
            .collect()
    }

    #[test]
    fn migration_11_gives_an_unedited_vo2_max_its_cool_down_target() {
        let mut conn = seeds_at_v10();
        let before = stored_programs(&conn);
        assert!(before
            .iter()
            .all(|p| p.steps.iter().all(|s| s.pulse_end.is_none())));
        migrate_through(&mut conn, 11);
        let list = stored_programs(&conn);
        let vo2 = list.iter().find(|p| p.name == "VO2 max").unwrap();
        let mut want = vec![None; 9];
        want.push(Some(60.0));
        assert_eq!(pulse_ends(vo2), want);
        assert_eq!(vo2.note.as_deref(), Some(VO2_MAX_NOTE_V11));
        // Every other seed is as it was, and the list is a new install's.
        for (b, a) in before.iter().zip(&list) {
            if b.name != "VO2 max" {
                assert_eq!(a, b, "{}", b.name);
            }
        }
        // A new install's list, but with the note migration 24 moves on later.
        let mut seeded = crate::programs::seed_programs();
        // Migration 30 adds Zone 2 later.
        seeded.retain(|p| p.name != "Workday" && p.name != "Zone 2");
        for p in seeded.iter_mut().filter(|p| p.name == "VO2 max") {
            p.note = Some(VO2_MAX_NOTE_V11.to_string());
            // Migration 29 gives the climbs their incline trim later.
            for z in p.steps.iter_mut().filter_map(|s| s.zone.as_mut()) {
                z.trim = None;
            }
        }
        let rest: Vec<_> = list
            .iter()
            .filter(|p| p.name != "Workday")
            .cloned()
            .collect();
        assert_eq!(rest, seeded);
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 10").unwrap();
        migrate_through(&mut conn, 11);
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    #[test]
    fn migration_19_moves_an_unedited_workday_to_every_20() {
        let mut conn = seeds_at_v10();
        migrate(&mut conn).unwrap();
        let list = stored_programs(&conn);
        let workday = list.iter().find(|p| p.name == "Workday").unwrap();
        assert_eq!(workday.repeat_every_minutes, Some(20.0));
        // Migration 24 then moves the note to the copy pass's words.
        assert_eq!(workday.note.as_deref(), Some(WORKDAY_NOTE_V24));
        assert_eq!(list, crate::programs::seed_programs());
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 18").unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    /// Migration 21: rows from before it held the estimate in `raw_steps`.
    /// It moves to `estimated_steps`, `raw_steps` becomes 0 (no deck count
    /// was saved), and `steps` stays.
    #[test]
    fn migration_21_moves_the_estimate_out_of_raw_steps() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 20);
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time, steps, raw_steps)
             VALUES (1, 1000, 2000, 812.4, 812.4), (2, 3000, 4000, 0, NULL);
             INSERT INTO samples (session_id, timestamp, speed, incline, steps, raw_steps)
             VALUES (1, 1500, 3.0, 0, 400.5, 400.5), (1, 2000, 3.0, 0, 812.4, 812.4);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), latest());
        let row = |sql: &str| -> (f64, f64, f64) {
            conn.query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
        };
        assert_eq!(
            row("SELECT steps, raw_steps, estimated_steps FROM sessions WHERE id = 1"),
            (812.4, 0.0, 812.4)
        );
        assert_eq!(
            row("SELECT steps, raw_steps, estimated_steps FROM sessions WHERE id = 2"),
            (0.0, 0.0, 0.0)
        );
        let (steps, raw, estimated) =
            row("SELECT steps, raw_steps, estimated_steps FROM samples WHERE timestamp = 1500");
        assert!((steps - 400.5).abs() < 0.01 && raw == 0.0 && (estimated - 400.5).abs() < 0.01);
        // The row maps back with the new column.
        let s = conn
            .query_row(
                &format!("SELECT {SESSION_COLS} FROM sessions WHERE id = 1"),
                [],
                session_from_row,
            )
            .unwrap();
        assert_eq!(
            (s.steps, s.raw_steps, s.estimated_steps),
            (812.4, 0.0, 812.4)
        );
        assert_eq!(samples_of(&conn, 1).unwrap()[1].estimated_steps, 812.4);
    }

    /// Run twice (a database that already has the column): the saved deck
    /// counts are left alone.
    #[test]
    fn migration_21_leaves_a_database_that_has_the_column_alone() {
        let mut conn = memory_db();
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time, steps, raw_steps, estimated_steps)
             VALUES (1, 1000, 2000, 800, 860, 790);",
        )
        .unwrap();
        let tx = conn.transaction().unwrap();
        migration_21_deck_steps(&tx).unwrap();
        tx.commit().unwrap();
        let got: (f64, f64, f64) = conn
            .query_row(
                "SELECT steps, raw_steps, estimated_steps FROM sessions WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(got, (800.0, 860.0, 790.0));
    }

    /// A save writes the three step counts, each to its own column, and a
    /// sample keeps them too.
    #[test]
    fn a_saved_walk_keeps_recorded_deck_and_estimated_steps_apart() {
        let conn = memory_db();
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 1000, 1000);",
        )
        .unwrap();
        let mut row = walk_row();
        row.steps = 800.0;
        row.raw_steps = 860.0;
        row.estimated_steps = 790.0;
        update_session(&conn, 1, &row, 5000).unwrap();
        let s = conn
            .query_row(
                &format!("SELECT {SESSION_COLS} FROM sessions WHERE id = 1"),
                [],
                session_from_row,
            )
            .unwrap();
        assert_eq!(
            (s.steps, s.raw_steps, s.estimated_steps),
            (800.0, 860.0, 790.0)
        );
        let mut sample = hr_sample(None);
        sample.steps = 80.0;
        sample.raw_steps = 86.0;
        sample.estimated_steps = 79.0;
        insert_sample(&conn, 1, &sample, 2000).unwrap();
        let got = &samples_of(&conn, 1).unwrap()[0];
        assert_eq!(
            (got.steps, got.raw_steps, got.estimated_steps),
            (80.0, 86.0, 79.0)
        );
    }

    #[test]
    fn migration_19_leaves_an_edited_workday_alone() {
        let mut conn = seeds_at_v10();
        migrate_through(&mut conn, 18);
        let mut list = stored_programs(&conn);
        list.iter_mut().find(|p| p.name == "Workday").unwrap().steps[0].speed_kmh = 3.4;
        set(&conn, "programs", &serde_json::to_string(&list).unwrap());
        let raw = get_setting_str(&conn, "programs");
        migrate_through(&mut conn, 11);
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    #[test]
    fn migration_24_moves_untouched_seed_notes_to_the_new_copy() {
        let mut conn = seeds_at_v10();
        migrate_through(&mut conn, 23);
        let note = |conn: &Connection, name: &str| {
            stored_programs(conn)
                .into_iter()
                .find(|p| p.name == name)
                .and_then(|p| p.note)
        };
        assert_eq!(note(&conn, "Workday").as_deref(), Some(WORKDAY_NOTE_V19));
        assert_eq!(note(&conn, "VO2 max").as_deref(), Some(VO2_MAX_NOTE_V11));
        migrate(&mut conn).unwrap();
        assert_eq!(note(&conn, "Workday").as_deref(), Some(WORKDAY_NOTE_V24));
        assert_eq!(note(&conn, "VO2 max").as_deref(), Some(VO2_MAX_NOTE_V24));
        assert_eq!(stored_programs(&conn), crate::programs::seed_programs());
    }

    #[test]
    fn migration_24_leaves_a_note_of_your_own_alone() {
        let mut conn = seeds_at_v10();
        migrate_through(&mut conn, 23);
        let mut list = stored_programs(&conn);
        list.iter_mut().find(|p| p.name == "Workday").unwrap().note = Some("Mine.".to_string());
        // The old VO2 max note on a renamed copy is the user's now.
        list.iter_mut().find(|p| p.name == "VO2 max").unwrap().name = "My 4x4".to_string();
        set(&conn, "programs", &serde_json::to_string(&list).unwrap());
        let raw = get_setting_str(&conn, "programs");
        migrate_through(&mut conn, 29);
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    /// A version 4 UUID as migration 25 writes it: lowercase hex in 8-4-4-4-12
    /// groups, the version digit 4 and the variant digit one of 8, 9, a, b.
    fn is_uuid_v4(id: &str) -> bool {
        let groups: Vec<&str> = id.split('-').collect();
        groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12])
            && groups
                .iter()
                .all(|g| g.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
            && groups[2].starts_with('4')
            && groups[3].starts_with(['8', '9', 'a', 'b'])
    }

    #[test]
    fn every_walk_gets_a_uuid_and_old_walks_got_one_in_the_migration() {
        let conn = memory_db();
        conn.execute_batch(
            "INSERT INTO sessions (start_time, end_time) VALUES (1000, 1000), (2000, 2000);",
        )
        .unwrap();
        let ids: Vec<String> = conn
            .prepare("SELECT cloud_id FROM sessions ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        for id in &ids {
            assert!(is_uuid_v4(id), "{id} is a version 4 UUID");
        }
    }

    #[test]
    fn migration_25_backfills_cloud_ids_for_walks_saved_before() {
        let mut conn = Connection::open_in_memory().unwrap();
        // Up to migration 24, a walk, then the rest.
        tests_migrate_to(&mut conn, 24);
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0), (2, 5, 5);",
        )
        .unwrap();
        tests_migrate_to(&mut conn, 25);
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(DISTINCT cloud_id) FROM sessions WHERE length(cloud_id) = 36",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
        let synced: Option<i64> = conn
            .query_row("SELECT MAX(cloud_synced_ms) FROM sessions", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(synced, None, "nothing is backed up yet");
    }

    #[test]
    fn migration_26_marks_walks_from_other_devices_and_keeps_them_off_the_odometer() {
        let mut conn = Connection::open_in_memory().unwrap();
        tests_migrate_to(&mut conn, 25);
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time, distance_meters, duration_seconds)
             VALUES (1, 1000, 2000, 500, 60);",
        )
        .unwrap();
        tests_migrate_to(&mut conn, 26);
        // A walk the phone recorded, pulled later, newer than the PC's own.
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time, distance_meters, duration_seconds,
                 source_device_id)
             VALUES (2, 5000, 9000, 800, 120, 'phone-1');
             INSERT INTO cloud_devices (device_id, name) VALUES ('phone-1', 'Pixel');",
        )
        .unwrap();
        // `SESSION_COLS` reads columns later migrations add; none of them
        // touches what migration 26 marked.
        migrate(&mut conn).unwrap();
        let rows: Vec<Session> = {
            let mut stmt = conn
                .prepare(&format!("SELECT {SESSION_COLS} FROM sessions ORDER BY id"))
                .unwrap();
            let rows = stmt.query_map([], session_from_row).unwrap();
            rows.map(|r| r.unwrap()).collect()
        };
        assert_eq!(rows[0].from_device, None, "recorded here");
        assert_eq!(rows[1].from_device.as_deref(), Some("Pixel"));
        // The odometer counts only this PC's walks; the belt reminder every
        // walk on the one belt (#561).
        assert_eq!(lifetime_totals_on(&conn, None).unwrap().0, 500.0);
        assert_eq!(usage_since_on(&conn, 0, None).unwrap(), (1300.0, 180));
        // DAILY_TOTAL and History count both.
        assert_eq!(daily_totals_on(&conn, 0, None).unwrap(), (1300.0, 180));
        // A device not known yet reads as an empty name.
        conn.execute_batch("DELETE FROM cloud_devices").unwrap();
        let name: Option<String> = conn
            .query_row(
                &format!("SELECT {SESSION_COLS} FROM sessions WHERE id = 2"),
                [],
                session_from_row,
            )
            .unwrap()
            .from_device;
        assert_eq!(name.as_deref(), Some(""));
    }

    #[test]
    fn migration_11_leaves_an_edited_vo2_max_alone() {
        use crate::programs::{PulseEnd, StepKind};
        type Edit<'a> = (&'a str, &'a dyn Fn(&mut crate::programs::Program));
        let edits: [Edit; 7] = [
            ("renamed", &|p| p.name = "My 4x4".to_string()),
            ("note dropped", &|p| p.note = None),
            ("slower cool-down", &|p| p.steps[9].speed_kmh = 2.5),
            ("longer cool-down", &|p| {
                p.steps[9].duration_minutes = Some(5.0)
            }),
            ("kind changed", &|p| p.steps[9].kind = Some(StepKind::Walk)),
            ("zone taken off", &|p| p.steps[1].zone = None),
            ("own target", &|p| {
                p.steps[9].pulse_end = Some(PulseEnd { below_pct: 55.0 })
            }),
        ];
        for (what, edit) in edits {
            let mut conn = seeds_at_v10();
            let mut list = stored_programs(&conn);
            edit(list.iter_mut().find(|p| p.steps.len() == 10).unwrap());
            set(&conn, "programs", &serde_json::to_string(&list).unwrap());
            migrate_through(&mut conn, 11);
            assert_eq!(stored_programs(&conn), list, "{}", what);
        }
    }

    #[test]
    fn migration_29_gives_an_unedited_vo2_max_its_incline_trim() {
        use crate::programs::ZoneTrim;
        let mut conn = seeds_at_v10();
        migrate_through(&mut conn, 28);
        let before = stored_programs(&conn);
        let vo2 = before.iter().find(|p| p.name == "VO2 max").unwrap();
        assert!(vo2
            .steps
            .iter()
            .filter_map(|s| s.zone)
            .all(|z| z.trim.is_none()));
        migrate_through(&mut conn, 29);
        let list = stored_programs(&conn);
        let vo2 = list.iter().find(|p| p.name == "VO2 max").unwrap();
        let trims: Vec<_> = vo2
            .steps
            .iter()
            .filter_map(|s| s.zone)
            .map(|z| z.trim)
            .collect();
        assert_eq!(trims, vec![Some(ZoneTrim::Both); 4]);
        // Every other program is as it was, and VO2 max is a new install's.
        for (b, a) in before.iter().zip(&list) {
            if b.name != "VO2 max" {
                assert_eq!(a, b, "{}", b.name);
            }
        }
        let seeded = crate::programs::seed_programs();
        let want = seeded.iter().find(|p| p.name == "VO2 max").unwrap();
        assert_eq!(vo2.steps, want.steps);
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 28").unwrap();
        migrate_through(&mut conn, 29);
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    #[test]
    fn migration_29_leaves_an_edited_vo2_max_alone() {
        use crate::programs::ZoneTrim;
        type Edit<'a> = (&'a str, &'a dyn Fn(&mut crate::programs::Program));
        let edits: [Edit; 5] = [
            ("renamed", &|p| p.name = "My 4x4".to_string()),
            ("note dropped", &|p| p.note = None),
            ("faster climb", &|p| p.steps[1].speed_kmh = 6.5),
            ("own trim", &|p| {
                p.steps[1].zone.as_mut().unwrap().trim = Some(ZoneTrim::Speed)
            }),
            ("no pulse target", &|p| p.steps[9].pulse_end = None),
        ];
        for (what, edit) in edits {
            let mut conn = seeds_at_v10();
            migrate_through(&mut conn, 28);
            let mut list = stored_programs(&conn);
            edit(list.iter_mut().find(|p| p.steps.len() == 10).unwrap());
            set(&conn, "programs", &serde_json::to_string(&list).unwrap());
            migrate_through(&mut conn, 29);
            assert_eq!(stored_programs(&conn), list, "{}", what);
        }
        assert_eq!(vo2_max_zone_tilt_v29("[]"), None);
        assert_eq!(vo2_max_zone_tilt_v29("not json"), None);
    }

    #[test]
    fn migration_11_leaves_an_empty_or_unreadable_list_alone() {
        assert_eq!(cool_down_pulse_v11("[]"), None);
        assert_eq!(cool_down_pulse_v11("not json"), None);
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(get_setting_str(&conn, "programs"), None);
    }

    /// Migration 30: Zone 2 joins the list as a new install seeds it, with the
    /// next free id, once.
    #[test]
    fn migration_30_adds_zone_2_once() {
        let mut conn = seeds_at_v10();
        migrate_through(&mut conn, 29);
        set(&conn, "program_next_id", "12");
        let before = stored_programs(&conn);
        migrate_through(&mut conn, 30);
        let list = stored_programs(&conn);
        assert_eq!(list[..before.len()], before[..], "nothing else changed");
        let added = list.last().unwrap();
        assert_eq!((added.name.as_str(), added.id), ("Zone 2", 12));
        let seeded = crate::programs::seed_programs();
        let want = seeded.iter().find(|p| p.name == "Zone 2").unwrap();
        assert_eq!((&added.steps, &added.note), (&want.steps, &want.note));
        assert_eq!(
            get_setting_str(&conn, "program_next_id").as_deref(),
            Some("13")
        );
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 29").unwrap();
        migrate_through(&mut conn, 30);
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    /// A Zone 2 of their own stays as it is, and so does a list they emptied.
    /// The seeded one that an older build pulled from another device without
    /// its reach gets the reach back.
    #[test]
    fn migration_30_keeps_a_zone_2_that_is_already_there() {
        assert_eq!(zone_2_program_v30("[]", None), None);
        assert_eq!(zone_2_program_v30("not json", None), None);
        let own = r#"[{"id":3,"name":" zone 2","steps":[{"duration_minutes":20.0,"speed_kmh":5.0,"incline_pct":0.0}],"repeat_every_minutes":null}]"#;
        assert_eq!(zone_2_program_v30(own, Some("4")), None);

        let mut pulled = crate::programs::seed_programs().pop().unwrap();
        assert_eq!(pulled.name, "Zone 2");
        pulled.steps[1].zone.as_mut().unwrap().reach = None;
        let raw = serde_json::to_string(&[&pulled]).unwrap();
        let (fixed, next_id) = zone_2_program_v30(&raw, Some("20")).unwrap();
        assert_eq!(next_id, 20, "no id used");
        let list: Vec<crate::programs::Program> = serde_json::from_str(&fixed).unwrap();
        assert_eq!(list, vec![crate::programs::seed_programs().pop().unwrap()]);
        // Edited since (the note went): theirs, left alone.
        pulled.note = None;
        let raw = serde_json::to_string(&[&pulled]).unwrap();
        assert_eq!(zone_2_program_v30(&raw, Some("20")), None);
    }

    const ONE_POINT: &str = r#"[{"speed":3.0,"stride_length_cm":70.0,"distance_scale":0.9}]"#;

    #[test]
    fn migration_9_on_a_fresh_database_writes_no_points() {
        let conn = memory_db();
        assert_eq!(version(&conn), latest());
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM settings WHERE key LIKE 'calibrationPoints%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    /// A database at version 26 with these settings.
    fn at_v26(rows: &[(&str, &str)]) -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 26);
        for (k, v) in rows {
            set(&conn, k, v);
        }
        conn
    }

    const OLD_LIMITS: [(&str, &str); 5] = [
        ("maxSpeed", "4"),
        ("minSpeed", "0.6"),
        ("maxIncline", "6"),
        ("tiltMultiplier", "1.5"),
        ("inclineOffset", "5"),
    ];

    #[test]
    fn migration_27_gives_the_limits_to_the_saved_treadmill() {
        let mut rows = OLD_LIMITS.to_vec();
        rows.push((
            "lastDeviceId",
            "BluetoothLE#BluetoothLE11:22:33:44:55:66-aa:bb:cc:dd:ee:ff",
        ));
        rows.push(("bodyMassKg", "82.5"));
        let mut conn = at_v26(&rows);
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), latest());
        for (name, value) in OLD_LIMITS {
            assert_eq!(get_setting_str(&conn, name), None, "{name} gone");
            assert_eq!(
                get_setting_str(&conn, &format!("{name}:AABBCCDDEEFF")).as_deref(),
                Some(value),
                "{name} carried"
            );
        }
        // The body mass is the user's, not the treadmill's: it stays app-wide.
        assert_eq!(
            get_setting_str(&conn, "bodyMassKg").as_deref(),
            Some("82.5")
        );
        let c = config_from_settings(|k| get_setting_str(&conn, k), Some("AABBCCDDEEFF"));
        assert_eq!(
            (
                c.max_speed,
                c.min_speed,
                c.max_incline,
                c.tilt_multiplier,
                c.incline_offset
            ),
            (4.0, 0.6, 6, 1.5, 5.0)
        );
        // A second treadmill starts from the defaults.
        let d = AppConfig::default();
        let second = config_from_settings(|k| get_setting_str(&conn, k), Some("112233445566"));
        assert_eq!(second.max_speed, d.max_speed);
        assert_eq!(second.incline_offset, d.incline_offset);

        // Run again (as on a file a newer build already moved): nothing changes.
        let before: Vec<(String, String)> = conn
            .prepare("SELECT key, value FROM settings ORDER BY key")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        let tx = conn.transaction().unwrap();
        migration_27_limits_per_treadmill(&tx).unwrap();
        tx.commit().unwrap();
        let after: Vec<(String, String)> = conn
            .prepare("SELECT key, value FROM settings ORDER BY key")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn session_col_count_is_what_session_cols_reads() {
        let conn = memory_db();
        let stmt = conn
            .prepare(&format!("SELECT {SESSION_COLS} FROM sessions"))
            .unwrap();
        assert_eq!(stmt.column_count(), SESSION_COL_COUNT);
    }

    /// #603: walks saved by name get the id of the program of that name
    /// (the older of two), and a program deleted since keeps its name alone.
    #[test]
    fn migration_28_gives_walks_their_program_ids() {
        use crate::programs::ProgramRan;
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 27);
        set(
            &conn,
            "programs",
            r#"[{"id":2,"name":"Workday","steps":[]},{"id":8,"name":"Brisk","steps":[]},{"id":5,"name":"Brisk","steps":[]}]"#,
        );
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time, program_name) VALUES
                 (1, 0, 0, 'Workday'), (2, 0, 0, 'Brisk + Gone + Workday'), (3, 0, 0, NULL);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), latest());
        let ran = |id: Option<u32>, name: &str| ProgramRan {
            id,
            name: name.into(),
        };
        assert_eq!(
            saved_session(&conn, 1).program_runs,
            vec![ran(Some(2), "Workday")]
        );
        assert_eq!(
            saved_session(&conn, 2).program_runs,
            vec![
                ran(Some(5), "Brisk"),
                ran(None, "Gone"),
                ran(Some(2), "Workday")
            ]
        );
        assert!(saved_session(&conn, 3).program_runs.is_empty());
        // A walk saved after keeps what the engine wrote.
        let mut row = walk_row();
        row.program_runs = vec![ran(Some(8), "Brisk")];
        update_session(&conn, 3, &row, 1).unwrap();
        row.program_runs = Vec::new();
        update_session(&conn, 3, &row, 2).unwrap();
        assert_eq!(
            saved_session(&conn, 3).program_runs,
            vec![ran(Some(8), "Brisk")],
            "an update with none keeps the saved ones"
        );
    }

    #[test]
    fn migration_27_keeps_limits_a_treadmill_already_has() {
        let mut rows = OLD_LIMITS.to_vec();
        rows.push(("lastDeviceId", "AA:BB:CC:DD:EE:FF"));
        rows.push(("maxSpeed:AABBCCDDEEFF", "6"));
        let mut conn = at_v26(&rows);
        migrate(&mut conn).unwrap();
        assert_eq!(
            get_setting_str(&conn, "maxSpeed:AABBCCDDEEFF").as_deref(),
            Some("6")
        );
        assert_eq!(get_setting_str(&conn, "maxSpeed"), None);
        assert_eq!(
            get_setting_str(&conn, "minSpeed:AABBCCDDEEFF").as_deref(),
            Some("0.6")
        );
    }

    #[test]
    fn migration_27_with_no_saved_treadmill_leaves_the_limits_for_the_first_one() {
        let mut conn = at_v26(&OLD_LIMITS);
        migrate(&mut conn).unwrap();
        for (name, value) in OLD_LIMITS {
            assert_eq!(get_setting_str(&conn, name).as_deref(), Some(value));
        }
        // The first treadmill to connect adopts them; a later one doesn't.
        assert!(adopt_app_wide_limits(&conn, "AABBCCDDEEFF"));
        for (name, value) in OLD_LIMITS {
            assert_eq!(get_setting_str(&conn, name), None);
            assert_eq!(
                get_setting_str(&conn, &format!("{name}:AABBCCDDEEFF")).as_deref(),
                Some(value)
            );
        }
        assert!(!adopt_app_wide_limits(&conn, "AABBCCDDEEFF"), "idempotent");
        assert!(!adopt_app_wide_limits(&conn, "112233445566"));
        // App-wide ones written later never land on a treadmill that has its own.
        set(&conn, "maxSpeed", "9");
        assert!(!adopt_app_wide_limits(&conn, "AABBCCDDEEFF"));
        assert_eq!(
            get_setting_str(&conn, "maxSpeed:AABBCCDDEEFF").as_deref(),
            Some("4")
        );
    }

    #[test]
    fn save_config_deletes_the_app_wide_limits_once_a_treadmill_is_known() {
        let mut conn = at_v26(&OLD_LIMITS);
        let mut config = config_from_settings(|k| get_setting_str(&conn, k), None);
        assert_eq!(config.max_speed, 4.0);
        let save = |conn: &mut Connection, config: &AppConfig| {
            write_config(conn, config, &config_to_settings(config).unwrap()).unwrap()
        };
        // With none known they stay app-wide.
        save(&mut conn, &config);
        assert_eq!(get_setting_str(&conn, "maxSpeed").as_deref(), Some("4"));
        config.calibration_treadmill = Some("AABB".to_string());
        save(&mut conn, &config);
        for (name, value) in OLD_LIMITS {
            assert_eq!(get_setting_str(&conn, name), None, "{name} deleted");
            assert_eq!(
                get_setting_str(&conn, &format!("{name}:AABB")).as_deref(),
                Some(value),
                "{name} written for the treadmill"
            );
        }
    }

    #[test]
    fn migration_9_gives_the_points_to_the_saved_treadmill() {
        let mut conn = at_v8(&[
            (
                "lastDeviceId",
                "BluetoothLE#BluetoothLE11:22:33:44:55:66-aa:bb:cc:dd:ee:ff",
            ),
            ("calibrationPoints", ONE_POINT),
        ]);
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), latest());
        assert_eq!(get_setting_str(&conn, "calibrationPoints"), None);
        assert_eq!(
            get_setting_str(&conn, "calibrationPoints:AABBCCDDEEFF").as_deref(),
            Some(ONE_POINT)
        );
        // The same key the running app uses for that treadmill.
        assert_eq!(
            treadmill_id_v9("\"aa:bb:cc:dd:ee:ff\"").as_deref(),
            Some("AABBCCDDEEFF")
        );
        let c = config_from_settings(|k| get_setting_str(&conn, k), Some("AABBCCDDEEFF"));
        assert_eq!(c.calibration_points.len(), 1);
    }

    #[test]
    fn migration_9_with_no_saved_treadmill_leaves_the_points_for_the_first_one() {
        let mut conn = at_v8(&[("calibrationPoints", ONE_POINT)]);
        migrate(&mut conn).unwrap();
        assert_eq!(
            get_setting_str(&conn, "calibrationPoints").as_deref(),
            Some(ONE_POINT)
        );
        // A blank saved id is no treadmill either.
        let mut conn = at_v8(&[("lastDeviceId", "\"\""), ("calibrationPoints", ONE_POINT)]);
        migrate(&mut conn).unwrap();
        assert_eq!(
            get_setting_str(&conn, "calibrationPoints").as_deref(),
            Some(ONE_POINT)
        );
    }

    #[test]
    fn migration_9_leaves_a_second_treadmill_never_calibrated() {
        let mut conn = at_v8(&[
            ("lastDeviceId", "AA:BB:CC:DD:EE:FF"),
            ("calibrationPoints", ONE_POINT),
        ]);
        migrate(&mut conn).unwrap();
        let second = config_from_settings(|k| get_setting_str(&conn, k), Some("112233445566"));
        assert!(second.calibration_points.is_empty());
    }

    #[test]
    fn migration_9_keeps_points_a_treadmill_already_has() {
        let theirs = r#"[{"speed":4.0,"stride_length_cm":70.0,"distance_scale":1.1}]"#;
        let mut conn = at_v8(&[
            ("lastDeviceId", "AA:BB:CC:DD:EE:FF"),
            ("calibrationPoints", ONE_POINT),
            ("calibrationPoints:AABBCCDDEEFF", theirs),
        ]);
        migrate(&mut conn).unwrap();
        assert_eq!(
            get_setting_str(&conn, "calibrationPoints:AABBCCDDEEFF").as_deref(),
            Some(theirs)
        );
        assert_eq!(
            get_setting_str(&conn, "calibrationPoints").as_deref(),
            Some(ONE_POINT)
        );
    }

    #[test]
    fn migration_8_on_a_fresh_database_writes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        assert_eq!(version(&conn), latest());
        assert_eq!(get_setting_str(&conn, "programs"), None);
    }

    #[test]
    fn migration_8_keeps_an_untouched_workday_and_drops_an_unused_micro_break() {
        let mut conn = seeds_at_v7();
        let before = stored_programs(&conn);
        // Through 8 only: migration 10 adds the step kinds.
        migrate_through(&mut conn, 8);
        let list = stored_programs(&conn);
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        assert!(!names.contains(&"Micro-break"));
        let desk = list.iter().find(|p| p.name == "Workday").unwrap();
        let workday = before.iter().find(|p| p.name == "Workday").unwrap();
        // Same id and plan as the Workday it was.
        assert_eq!(
            (desk.id, &desk.steps, desk.repeat_every_minutes),
            (workday.id, &workday.steps, workday.repeat_every_minutes)
        );
        assert_eq!(desk.note.as_deref(), Some(WORKDAY_NOTE_V8));
        assert_eq!(list.iter().filter(|p| p.name == "Workday").count(), 1);
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 7").unwrap();
        migrate_through(&mut conn, 8);
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }

    #[test]
    fn migration_8_keeps_edited_copies_as_they_are() {
        let mut conn = seeds_at_v7();
        let mut list = stored_programs(&conn);
        // Workday at a new pace (so its note went), Micro-break renamed, and
        // a copy of Workday under a name of their own.
        let workday = list.iter_mut().find(|p| p.name == "Workday").unwrap();
        workday.steps[0].speed_kmh = 3.5;
        workday.note = None;
        let mut copy = list.iter().find(|p| p.name == "Workday").unwrap().clone();
        copy.id = 40;
        copy.name = "My breaks".to_string();
        list.push(copy);
        list.iter_mut()
            .find(|p| p.name == "Micro-break")
            .unwrap()
            .name = "Tiny walks".to_string();
        set(&conn, "programs", &serde_json::to_string(&list).unwrap());
        conn.execute_batch("PRAGMA user_version = 7").unwrap();
        migrate_through(&mut conn, 29);
        assert_eq!(break_programs(stored_programs(&conn)), break_programs(list));
    }

    #[test]
    fn migration_8_keeps_a_referenced_micro_break_as_micro_break_at_2_every_20() {
        let refs = [
            ("seated_program_ids", "[4,1]"),
            ("program_last_run_id", "4"),
            (
                "program_active_run",
                r#"{"program_id":4,"phase":"resting","step_index":0,"cycle":2,"paused":false,"elapsed_s":60.0,"target":{"speed":3.2,"incline":0},"previous":{"status":"Running","moving":null},"rest_warned":false,"saved_at_ms":5}"#,
            ),
        ];
        for (key, value) in refs {
            let mut conn = seeds_at_v7();
            set(&conn, key, value);
            rerun_from_7(&mut conn);
            let list = stored_programs(&conn);
            let kept = list.iter().find(|p| p.id == 4).expect(key);
            assert_eq!(kept.name, "Micro-break", "{}", key);
            assert_eq!(kept.steps[0].duration_minutes, Some(2.0), "{}", key);
            assert_eq!(kept.steps[0].speed_kmh, 3.2, "{}", key);
            assert_eq!(kept.repeat_every_minutes, Some(20.0), "{}", key);
            assert_eq!(kept.note.as_deref(), Some(MICRO_BREAK_NOTE_V8), "{}", key);
            // Workday keeps its name and plan (migration 19 then makes it every 20).
            let workday = list.iter().find(|p| p.id == 2).unwrap();
            assert_eq!(workday.name, "Workday", "{}", key);
            assert_eq!(workday.repeat_every_minutes, Some(20.0), "{}", key);
        }

        // Unreferenced, with Workday deleted: the only break program stays.
        let mut conn = seeds_at_v7();
        let mut list = stored_programs(&conn);
        list.retain(|p| p.name != "Workday");
        set(&conn, "programs", &serde_json::to_string(&list).unwrap());
        rerun_from_7(&mut conn);
        let list = stored_programs(&conn);
        let kept = list.iter().find(|p| p.id == 4).unwrap();
        assert_eq!(
            (kept.name.as_str(), kept.repeat_every_minutes),
            ("Micro-break", Some(20.0))
        );
    }

    #[test]
    fn migration_8_leaves_a_v1_6_install_with_the_ids_a_new_install_seeds() {
        let mut conn = seeds_at_v7();
        rerun_from_7(&mut conn);
        let migrated = stored_programs(&conn);
        let seeded = crate::programs::seed_programs();
        let ids = |l: &[crate::programs::Program]| l.iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(&migrated), ids(&seeded));
        assert_eq!(migrated, seeded);
        assert!(seeded.iter().any(|p| p.name == "Workday"));
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        rerun_from_7(&mut conn);
        assert_eq!(get_setting_str(&conn, "programs"), raw);
    }
    #[test]
    fn migration_8_adds_interval_walk_once_and_keeps_a_namesake() {
        let mut conn = seeds_at_v7();
        set(&conn, "program_next_id", "12");
        conn.execute_batch("PRAGMA user_version = 7").unwrap();
        migrate_through(&mut conn, 29);
        let list = stored_programs(&conn);
        let walk = list.last().unwrap();
        assert_eq!((walk.name.as_str(), walk.id), ("Interval walk", 12));
        assert_eq!(walk.steps.len(), 11);
        let minutes: f32 = walk.steps.iter().filter_map(|s| s.duration_minutes).sum();
        assert_eq!(minutes, 35.0);
        assert!(walk
            .steps
            .iter()
            .all(|s| s.speed_kmh > 0.0 && s.zone.is_none()));
        assert_eq!(walk.repeat_every_minutes, None);
        assert_eq!(
            get_setting_str(&conn, "program_next_id").as_deref(),
            Some("13")
        );
        // Forced to run again, nothing changes.
        let raw = get_setting_str(&conn, "programs");
        conn.execute_batch("PRAGMA user_version = 7").unwrap();
        migrate_through(&mut conn, 29);
        assert_eq!(get_setting_str(&conn, "programs"), raw);

        // A program of their own with that name is kept as it is.
        let mut conn = migrated_to_v2();
        let own = r#"[{"id":1,"name":"Interval walk","steps":[{"duration_minutes":20.0,"speed_kmh":5.0,"incline_pct":0.0}],"repeat_every_minutes":null}]"#;
        set(&conn, "programs", own);
        migrate(&mut conn).unwrap();
        let l = stored_programs(&conn);
        assert_eq!(l.iter().filter(|p| p.name == "Interval walk").count(), 1);
        assert_eq!(l[0].steps.len(), 1);

        // An empty or unreadable list stays as it is.
        for raw in ["[]", "not json"] {
            let mut conn = migrated_to_v2();
            set(&conn, "programs", raw);
            migrate(&mut conn).unwrap();
            assert_eq!(get_setting_str(&conn, "programs").as_deref(), Some(raw));
        }
    }

    #[test]
    fn migration_8_rewrites_the_notes_of_untouched_seeds_only() {
        use crate::programs::{NOTE_BRISK, NOTE_FOCUS, NOTE_POST_MEAL, NOTE_VO2_MAX};
        let note = |list: &[crate::programs::Program], name: &str| {
            list.iter()
                .find(|p| p.name == name)
                .and_then(|p| p.note.clone())
        };
        let mut conn = seeds_at_v7();
        rerun_from_7(&mut conn);
        let list = stored_programs(&conn);
        for (name, want) in [
            ("Post-meal", NOTE_POST_MEAL),
            ("Focus", NOTE_FOCUS),
            ("Brisk", NOTE_BRISK),
            ("VO2 max", NOTE_VO2_MAX),
        ] {
            assert_eq!(note(&list, name).as_deref(), Some(want), "{}", name);
        }

        // Post-meal renamed keeps its old note, Focus at a new pace has none,
        // and a VO2 max that never got its zones still counts as untouched.
        let mut conn = seeds_at_v7();
        let mut list = stored_programs(&conn);
        let old_post_meal = note(&list, "Post-meal");
        list.iter_mut()
            .find(|p| p.name == "Post-meal")
            .unwrap()
            .name = "Lunch walk".to_string();
        let focus = list.iter_mut().find(|p| p.name == "Focus").unwrap();
        focus.steps[0].speed_kmh = 2.4;
        focus.note = None;
        for s in &mut list.iter_mut().find(|p| p.name == "VO2 max").unwrap().steps {
            s.zone = None;
        }
        set(&conn, "programs", &serde_json::to_string(&list).unwrap());
        rerun_from_7(&mut conn);
        let after = stored_programs(&conn);
        assert_eq!(note(&after, "Lunch walk"), old_post_meal);
        assert_eq!(note(&after, "Focus"), None);
        // Without its zones migration 10 skips it, so migration 11 does too
        // and the note stays as migration 8 wrote it.
        assert_eq!(note(&after, "VO2 max").as_deref(), Some(VO2_MAX_NOTE_V10));
        assert_eq!(note(&after, "Brisk").as_deref(), Some(NOTE_BRISK));
    }

    #[test]
    fn migration_8_leaves_a_running_waiting_or_queued_program_working() {
        let now_ms = 10_000_000;
        // Workday waiting for GO after its rest, and Micro-break walking.
        let saved = [
            format!(
                r#"{{"program_id":2,"phase":"walking","step_index":0,"cycle":3,"paused":true,"wait":"rest_complete","elapsed_s":0.0,"target":{{"speed":3.0,"incline":5}},"previous":{{"status":"Paused","moving":null}},"rest_warned":true,"saved_at_ms":{}}}"#,
                now_ms - 60_000
            ),
            format!(
                r#"{{"program_id":4,"phase":"walking","step_index":0,"cycle":1,"paused":false,"elapsed_s":30.0,"target":{{"speed":3.2,"incline":0}},"previous":{{"status":"Running","moving":null}},"rest_warned":false,"saved_at_ms":{}}}"#,
                now_ms - 5_000
            ),
        ];
        for raw in saved {
            let mut conn = seeds_at_v7();
            set(&conn, "program_active_run", &raw);
            // Queued from the sit-too-long card's chosen programs.
            set(&conn, "seated_program_ids", "[2,4]");
            rerun_from_7(&mut conn);
            let run: crate::programs::SavedRun = serde_json::from_str(&raw).unwrap();
            let mut state = crate::engine::OrchestratorState::default();
            state.programs.extend(stored_programs(&conn));
            let t0 = std::time::Instant::now();
            state.restore_run(&run, now_ms, t0).unwrap();
            let active = state.active_program().unwrap();
            assert_eq!(active.program_id, run.program_id);
            assert_eq!(
                active.name,
                if run.program_id == 2 {
                    "Workday"
                } else {
                    "Micro-break"
                }
            );
            assert_eq!(active.wait, run.wait);
            for id in [2, 4] {
                assert!(state.programs.iter().any(|p| p.id == id), "{}", id);
            }
        }
    }

    #[test]
    fn migration_3_leaves_an_empty_or_unreadable_list_alone() {
        for raw in ["[]", "not json"] {
            let mut conn = migrated_to_v2();
            set(&conn, "programs", raw);
            migrate(&mut conn).unwrap();
            assert_eq!(get_setting_str(&conn, "programs").as_deref(), Some(raw));
            assert_eq!(get_setting_str(&conn, "program_next_id"), None);
        }
    }

    #[test]
    fn migration_3_moves_a_quoted_sixty_too() {
        let mut conn = migrated_to_v2();
        set(&conn, "seated_minutes", "\"60\"");
        migrate(&mut conn).unwrap();
        assert_eq!(
            get_setting_str(&conn, "seated_minutes").as_deref(),
            Some("20")
        );
    }

    #[test]
    fn migration_20_moves_thirty_to_twenty_and_keeps_other_values() {
        for (stored, want) in [("30", "20"), ("\"30\"", "20"), ("45", "45"), ("20", "20")] {
            let mut conn = Connection::open_in_memory().unwrap();
            migrate_through(&mut conn, 19);
            set(&conn, "seated_minutes", stored);
            migrate(&mut conn).unwrap();
            assert_eq!(
                get_setting_str(&conn, "seated_minutes").as_deref(),
                Some(want)
            );
        }
    }

    /// Migration 23 gives every walk saved before its metres climbed, from
    /// its samples as a Strava upload reads them; a flat walk keeps 0.
    #[test]
    fn migration_23_backfills_metres_climbed_from_the_samples() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_through(&mut conn, 22);
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time, distance_meters) VALUES
                (1, 0, 4000, 300.0), (2, 0, 4000, 200.0), (3, 0, 0, 0.0);
             INSERT INTO samples (session_id, timestamp, speed, incline, distance) VALUES
                (1, 1000, 4.0, 0.0, 0.0),
                (1, 2000, 4.0, 5.0, 100.0),
                (1, 3000, 4.0, 10.0, 200.0),
                (1, 4000, 4.0, -2.0, 300.0),
                (2, 1000, 4.0, 0.0, 0.0),
                (2, 2000, 4.0, 0.0, 200.0);",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        // 100 m at 5 % and 100 m at 10 %; downhill adds nothing.
        let climbed = saved_session(&conn, 1).climb_m;
        assert!((climbed - 15.0).abs() < 1e-4, "{climbed}");
        let shared = crate::strava_plan::session_climb_m(300.0, &samples_of(&conn, 1).unwrap());
        assert!((climbed - shared).abs() < 1e-9);
        assert_eq!(saved_session(&conn, 2).climb_m, 0.0);
        assert_eq!(saved_session(&conn, 3).climb_m, 0.0);
        // Running it again (a half-applied file) changes nothing.
        let tx = conn.transaction().unwrap();
        migration_23_session_climb(&tx).unwrap();
        tx.commit().unwrap();
        assert!((saved_session(&conn, 1).climb_m - 15.0).abs() < 1e-4);
    }

    #[test]
    fn a_save_writes_the_metres_climbed() {
        let conn = memory_db();
        conn.execute_batch("INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0);")
            .unwrap();
        assert_eq!(saved_session(&conn, 1).climb_m, 0.0);
        let mut row = walk_row();
        row.climb_m = 33.25;
        update_session(&conn, 1, &row, 5000).unwrap();
        assert_eq!(saved_session(&conn, 1).climb_m, 33.25);
        let json = serde_json::to_value(saved_session(&conn, 1)).unwrap();
        assert_eq!(json["climb_m"], 33.25);
    }

    #[test]
    fn fresh_database_migrates_to_latest() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert_eq!(version(&conn), 0);
        assert_eq!(migrate(&mut conn).unwrap(), latest());
        assert_latest_schema(&conn);
        // The full column list reads back from a fresh table.
        conn.execute(
            "INSERT INTO sessions (start_time, end_time) VALUES (1, 1)",
            [],
        )
        .unwrap();
        let s = conn
            .query_row(
                &format!("SELECT {} FROM sessions", SESSION_COLS),
                [],
                session_from_row,
            )
            .unwrap();
        assert_eq!(s.id, Some(1));
    }

    #[test]
    fn database_from_previous_init_db_keeps_its_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(PREVIOUS_INIT_DB_SCHEMA).unwrap();
        seed_old_rows(&conn);
        assert_eq!(version(&conn), 0);
        migrate(&mut conn).unwrap();
        assert_latest_schema(&conn);
        assert_rows_intact(&conn);
    }

    #[test]
    fn database_from_an_older_build_gains_missing_columns_and_tables() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(OLDER_BUILD_SCHEMA).unwrap();
        seed_old_rows(&conn);
        migrate(&mut conn).unwrap();
        assert_latest_schema(&conn);
        assert_rows_intact(&conn);
        // The pre-existing single-column index gave way to the
        // (session_id, timestamp) one.
        let indexes = names(&conn, "index");
        assert!(!indexes.iter().any(|n| n == "idx_samples_session"));
        let n = indexes
            .iter()
            .filter(|n| n.as_str() == "idx_samples_session_time")
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn migrations_are_idempotent() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(PREVIOUS_INIT_DB_SCHEMA).unwrap();
        seed_old_rows(&conn);
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        assert_latest_schema(&conn);
        assert_rows_intact(&conn);
        // Even forced to run again from scratch, nothing is lost or duplicated.
        conn.execute_batch("PRAGMA user_version = 0").unwrap();
        migrate(&mut conn).unwrap();
        assert_latest_schema(&conn);
        assert_rows_intact(&conn);
    }

    #[test]
    fn a_newer_schema_version_is_left_alone() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        conn.execute_batch("PRAGMA user_version = 99").unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), 99);
        assert_eq!(version(&conn), 99);
    }

    #[test]
    fn opening_a_file_applies_pragmas_and_migrations() {
        let path = temp_db("open");
        {
            let conn = open_database(&path, &CopyHost).unwrap();
            let mode: String = conn
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .unwrap();
            assert_eq!(mode, "wal");
            let fk: i64 = conn
                .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
                .unwrap();
            assert_eq!(fk, 1);
            let sync: i64 = conn
                .query_row("PRAGMA synchronous", [], |r| r.get(0))
                .unwrap();
            assert_eq!(sync, 1); // NORMAL
            let busy: i64 = conn
                .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
                .unwrap();
            assert_eq!(busy, 5000);
            assert_eq!(version(&conn), latest());
            conn.execute(
                "INSERT INTO sessions (start_time, end_time) VALUES (5, 5)",
                [],
            )
            .unwrap();
        }
        // Reopening keeps the data and does not migrate again.
        let conn = open_database(&path, &CopyHost).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(version(&conn), latest());
        drop(conn);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A file on disk from the old `init_db` (no WAL, no user_version), as an
    /// install that predates the migrations has it, opens through the real path:
    /// pragmas, pre-migration copy, migrations, and the rows survive a reopen.
    #[test]
    fn old_init_db_file_on_disk_opens_migrates_and_keeps_its_rows() {
        let path = temp_db("old-file");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(PREVIOUS_INIT_DB_SCHEMA).unwrap();
            seed_old_rows(&conn);
            let mode: String = conn
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .unwrap();
            assert_eq!(mode, "delete");
            assert_eq!(version(&conn), 0);
        }

        let conn = open_database(&path, &CopyHost).unwrap();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        assert_latest_schema(&conn);
        assert_rows_intact(&conn);
        drop(conn);

        // The copy taken before migrating is the old file, unchanged.
        let backups = path.parent().unwrap().join("backups");
        let copy = std::fs::read_dir(&backups)
            .unwrap()
            .filter_map(|e| e.ok())
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("treadmill-pre-v0-")
            })
            .expect("pre-migration copy")
            .path();
        let old = Connection::open(&copy).unwrap();
        assert_eq!(version(&old), 0);
        let n: i64 = old
            .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        drop(old);

        let conn = open_database(&path, &CopyHost).unwrap();
        assert_latest_schema(&conn);
        assert_rows_intact(&conn);
        drop(conn);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn foreign_keys_reject_samples_for_missing_sessions() {
        let path = temp_db("fk");
        let conn = open_database(&path, &CopyHost).unwrap();
        let err = conn.execute(
            "INSERT INTO samples (session_id, timestamp) VALUES (42, 1)",
            [],
        );
        assert!(err.is_err());
        drop(conn);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}

#[cfg(test)]
mod averages_tests {
    use super::*;

    fn session(duration: i64, distance: f64, raw: f64, avg_incline: f32, start: i64) -> Session {
        Session {
            id: Some(1),
            start_time: start,
            end_time: start,
            duration_seconds: duration,
            distance_meters: distance,
            raw_distance_meters: raw,
            calories: 0.0,
            steps: 0.0,
            raw_steps: 0.0,
            estimated_steps: 0.0,
            avg_speed: 0.0,
            raw_avg_speed: 0.0,
            avg_incline,
            strava_id: None,
            neural_heat: 0.0,
            neural_ticks: 0,
            last_hardware_time: 0,
            hardware_time_offset: 0,
            avg_heart_rate: None,
            max_heart_rate: None,
            program_name: None,
            program_runs: Vec::new(),
            avg_cadence: None,
            climb_m: 0.0,
            backed_up: false,
            from_device: None,
        }
    }

    fn sample(ts: i64, incline: f32) -> Sample {
        Sample {
            timestamp: Some(ts),
            speed: 0.0,
            incline,
            distance: 0.0,
            raw_distance: 0.0,
            steps: 0.0,
            raw_steps: 0.0,
            estimated_steps: 0.0,
            raw_speed: 0.0,
            heart_rate: None,
            key_presses: None,
            cadence: None,
        }
    }

    #[test]
    fn speeds_are_distance_over_session_time() {
        let s = session(1800, 1500.0, 1650.0, 0.0, 0);
        let (a, r, _) = backfill_averages(&s, &[], 1.0, 0.0);
        assert!((a - 3.0).abs() < 1e-4);
        assert!((r - 3.3).abs() < 1e-4);
        let (a, r, _) = backfill_averages(&session(0, 100.0, 100.0, 0.0, 0), &[], 1.0, 0.0);
        assert_eq!((a, r), (0.0, 0.0));
    }

    #[test]
    fn old_sample_levels_convert_and_new_percents_do_not() {
        let s = session(60, 0.0, 0.0, 0.0, 0);
        let old = INCLINE_PCT_SINCE_MS - 1;
        let new = INCLINE_PCT_SINCE_MS + 1;
        // Levels 2 and 4 at 1.5%/level + 0.5 offset -> 3.5% and 6.5%.
        let (_, _, i) = backfill_averages(&s, &[sample(old, 2.0), sample(old, 4.0)], 1.5, 0.5);
        assert!((i - 5.0).abs() < 1e-4);
        let (_, _, i) = backfill_averages(&s, &[sample(new, 5.0), sample(new, 7.0)], 1.5, 0.5);
        assert!((i - 6.0).abs() < 1e-4);
    }

    #[test]
    fn without_samples_an_old_stored_incline_is_converted() {
        let old = session(60, 0.0, 0.0, 4.0, INCLINE_PCT_SINCE_MS - 1);
        assert!((backfill_averages(&old, &[], 2.0, 1.0).2 - 9.0).abs() < 1e-4);
        let new = session(60, 0.0, 0.0, 4.0, INCLINE_PCT_SINCE_MS + 1);
        assert!((backfill_averages(&new, &[], 2.0, 1.0).2 - 4.0).abs() < 1e-4);
    }
}

#[cfg(test)]
mod settings_tests {
    use super::*;
    use std::collections::HashMap;

    fn stored(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn load(map: &HashMap<String, String>) -> AppConfig {
        config_from_settings(|key| map.get(key).cloned(), None)
    }

    #[test]
    fn nothing_stored_gives_the_defaults() {
        let c = load(&HashMap::new());
        let d = AppConfig::default();
        assert_eq!(c.last_device_id, None);
        assert!(c.calibration_points.is_empty());
        assert_eq!(
            (c.min_speed, c.max_speed, c.max_incline),
            (d.min_speed, d.max_speed, d.max_incline)
        );
        assert!(!c.focus_stability_enabled);
        assert_eq!(c.body_mass_kg, DEFAULT_BODY_MASS_KG);
        assert_eq!(c.neural_floor_pct, d.neural_floor_pct);
        assert_eq!(c.neural_sensitivity, d.neural_sensitivity);
    }

    #[test]
    fn treadmill_settings_outside_their_ranges_load_at_the_nearest_end() {
        let c = load(&stored(&[
            ("maxSpeed", "40"),
            ("minSpeed", "30"),
            ("maxIncline", "60"),
            ("tiltMultiplier", "0"),
            ("inclineOffset", "-20"),
        ]));
        assert_eq!(c.max_speed, MAX_SPEED_SETTING_KMH);
        assert_eq!(
            c.min_speed, MAX_SPEED_SETTING_KMH,
            "never above the top speed"
        );
        assert_eq!(c.max_incline, crate::engine::INCLINE_LEVEL_LIMIT);
        assert_eq!(c.tilt_multiplier, MIN_TILT_MULTIPLIER);
        assert_eq!(c.incline_offset, MIN_INCLINE_OFFSET_PCT);
        let low = load(&stored(&[("maxSpeed", "0.2"), ("minSpeed", "0")]));
        assert_eq!(low.max_speed, MIN_TOP_SPEED_KMH);
        assert_eq!(low.min_speed, MIN_SPEED_SETTING_KMH);
        let nan = load(&stored(&[("maxSpeed", "NaN"), ("tiltMultiplier", "inf")]));
        assert_eq!(nan.max_speed, AppConfig::default().max_speed);
        assert_eq!(nan.tilt_multiplier, AppConfig::default().tilt_multiplier);
    }

    #[test]
    fn stored_values_load_quoted_or_bare() {
        let c = load(&stored(&[
            ("lastDeviceId", "\"AA:BB\""),
            ("maxSpeed", "8"),
            ("maxIncline", "\"12\""),
            ("focusStabilityEnabled", "\"true\""),
            ("neuralFloorPct", "\"70\""),
            ("neuralSensitivity", "\"low\""),
            (
                "calibrationPoints",
                r#"[{"speed":2.0,"stride_length_cm":65.0,"distance_scale":1.1}]"#,
            ),
        ]));
        assert_eq!(c.last_device_id.as_deref(), Some("AA:BB"));
        assert_eq!(c.max_speed, 8.0);
        assert_eq!(c.max_incline, 12);
        assert!(c.focus_stability_enabled);
        assert_eq!(c.neural_floor_pct, 70.0);
        assert_eq!(c.neural_sensitivity, NeuralSensitivity::Low);
        assert_eq!(c.calibration_points.len(), 1);
    }

    #[test]
    fn unreadable_values_keep_the_defaults() {
        let c = load(&stored(&[
            ("maxSpeed", "fast"),
            ("maxIncline", "-3"),
            ("focusStabilityEnabled", "yes"),
            ("calibrationPoints", "not json"),
        ]));
        let d = AppConfig::default();
        assert_eq!(c.max_speed, d.max_speed);
        assert_eq!(c.max_incline, d.max_incline);
        assert!(!c.focus_stability_enabled);
        assert!(c.calibration_points.is_empty());
    }

    #[test]
    fn the_retired_belt_length_is_ignored_and_never_written() {
        // A database from before the belt loop was kept per treadmill.
        let c = load(&stored(&[("beltLength", "130.5"), ("maxSpeed", "8")]));
        assert_eq!(c.max_speed, 8.0);
        let rows = config_to_settings(&c).unwrap();
        assert!(rows.iter().all(|(k, _)| k != "beltLength"));
        assert!(RETIRED_KEYS.contains(&"beltLength"));
    }

    #[test]
    fn wrist_links_switch_is_retired_and_never_written() {
        let c = load(&stored(&[("wrist_link_enabled", "true")]));
        let rows = config_to_settings(&c).unwrap();
        assert!(rows.iter().all(|(k, _)| !k.starts_with("wrist_link")));
        assert!(RETIRED_KEYS.contains(&"wrist_link_enabled"));
        // GHOST_POD's switches are read again, so they stay.
        assert!(!RETIRED_KEYS.contains(&"ghost_pod_enabled"));
        assert!(!RETIRED_KEYS.contains(&"ghost_pod_power"));
    }

    #[test]
    fn a_config_sent_with_the_old_belt_length_still_reads() {
        // A window built before the field went still sends `belt_length`.
        let mut json = serde_json::to_value(AppConfig::default()).unwrap();
        assert!(json.get("belt_length").is_none());
        json["belt_length"] = serde_json::json!(120.0);
        let c: AppConfig = serde_json::from_value(json).unwrap();
        assert_eq!(c, AppConfig::default());
    }

    #[test]
    fn body_mass_is_clamped() {
        assert_eq!(
            load(&stored(&[("bodyMassKg", "5")])).body_mass_kg,
            MIN_BODY_MASS_KG
        );
        assert_eq!(
            load(&stored(&[("bodyMassKg", "900")])).body_mass_kg,
            MAX_BODY_MASS_KG
        );
        assert_eq!(load(&stored(&[("bodyMassKg", "82.5")])).body_mass_kg, 82.5);
    }

    #[test]
    fn incline_above_255_wraps_as_it_always_has() {
        assert_eq!(load(&stored(&[("maxIncline", "260")])).max_incline, 4);
    }

    #[test]
    fn saved_rows_load_back_to_the_same_config() {
        let config = AppConfig {
            last_device_id: Some("dev-1".to_string()),
            calibration_points: vec![CalibrationPoint {
                speed: 3.0,
                stride_length_cm: 70.0,
                distance_scale: 0.9,
                runs: 1,
                stride_runs: 0,
                stride_only: false,
                learned_walks: 0,
            }],
            min_speed: 1.0,
            max_speed: 10.0,
            max_incline: 9,
            tilt_multiplier: 1.5,
            incline_offset: -0.5,
            focus_stability_enabled: true,
            body_mass_kg: 90.0,
            neural_floor_pct: 80.0,
            neural_sensitivity: NeuralSensitivity::Low,
            calibration_treadmill: Some("DEV1".to_string()),
        };
        let rows = config_to_settings(&config).unwrap();
        let keys: Vec<&str> = rows.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "lastDeviceId",
                "calibrationPoints:DEV1",
                "maxSpeed:DEV1",
                "minSpeed:DEV1",
                "maxIncline:DEV1",
                "tiltMultiplier:DEV1",
                "inclineOffset:DEV1",
                "focusStabilityEnabled",
                "bodyMassKg",
                "neuralFloorPct",
                "neuralSensitivity",
            ]
        );
        let map: HashMap<String, String> =
            rows.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert_eq!(map["maxIncline:DEV1"], "9");
        assert_eq!(map["focusStabilityEnabled"], "true");
        let back = config_from_settings(|key| map.get(key).cloned(), Some("DEV1"));
        assert_eq!(
            serde_json::to_value(&back).unwrap(),
            serde_json::to_value(&config).unwrap()
        );
        // Another treadmill reads no points and no limits from the same rows:
        // it starts from the defaults (#578). The body mass is the user's.
        let other = config_from_settings(|key| map.get(key).cloned(), Some("DEV2"));
        assert!(other.calibration_points.is_empty());
        assert_eq!(other.calibration_treadmill.as_deref(), Some("DEV2"));
        let d = AppConfig::default();
        assert_eq!(other.max_speed, d.max_speed);
        assert_eq!(other.min_speed, d.min_speed);
        assert_eq!(other.max_incline, d.max_incline);
        assert_eq!(other.tilt_multiplier, d.tilt_multiplier);
        assert_eq!(other.incline_offset, d.incline_offset);
        assert_eq!(other.body_mass_kg, 90.0);
    }

    #[test]
    fn limits_with_no_treadmill_use_the_old_app_wide_keys() {
        let rows = config_to_settings(&AppConfig::default()).unwrap();
        for name in LIMIT_KEYS {
            assert!(rows.iter().any(|(k, _)| k == name), "{name}");
        }
        assert_eq!(limit_key("maxSpeed", Some("AABB")), "maxSpeed:AABB");
        assert_eq!(limit_key("maxSpeed", None), "maxSpeed");
        // A treadmill's own key is read for it, never the app-wide one.
        let map = stored(&[("maxSpeed", "8"), ("maxSpeed:AABB", "4")]);
        assert_eq!(load(&map).max_speed, 8.0);
        let c = config_from_settings(|key| map.get(key).cloned(), Some("AABB"));
        assert_eq!(c.max_speed, 4.0);
        // The same ranges hold for a treadmill's own values.
        let map = stored(&[("maxSpeed:AABB", "40"), ("maxIncline:AABB", "-3")]);
        let c = config_from_settings(|key| map.get(key).cloned(), Some("AABB"));
        assert_eq!(c.max_speed, MAX_SPEED_SETTING_KMH);
        assert_eq!(c.max_incline, AppConfig::default().max_incline);
    }

    #[test]
    fn points_with_no_treadmill_use_the_old_app_wide_key() {
        let rows = config_to_settings(&AppConfig::default()).unwrap();
        assert!(rows.iter().any(|(k, _)| k == "calibrationPoints"));
        assert_eq!(points_key(Some("AABB")), "calibrationPoints:AABB");
        let c = load(&stored(&[(
            "calibrationPoints",
            r#"[{"speed":3.0,"stride_length_cm":70.0,"distance_scale":0.9}]"#,
        )]));
        assert_eq!(c.calibration_points.len(), 1);
        assert_eq!(c.calibration_treadmill, None);
    }

    #[test]
    fn no_device_id_writes_no_device_row() {
        let rows = config_to_settings(&AppConfig::default()).unwrap();
        assert!(rows.iter().all(|(k, _)| k != "lastDeviceId"));
        assert_eq!(rows.len(), SCALAR_FIELDS.len() + LIMIT_KEYS.len() + 3);
    }

    #[test]
    fn neural_settings_migrate_from_the_legacy_keys_only_when_missing() {
        let legacy = stored(&[("glideBiasPercentage", "20"), ("glideThreshold", "0.25")]);
        let c = load(&legacy);
        let expected = neural::migrate_legacy(Some(20.0), Some(0.25));
        assert_eq!(
            (c.neural_floor_pct, c.neural_sensitivity),
            (neural::clamp_floor_pct(expected.0), expected.1)
        );

        // Both new keys present: the legacy ones are ignored.
        let c = load(&stored(&[
            ("glideBiasPercentage", "20"),
            ("glideThreshold", "0.25"),
            ("neuralFloorPct", "60"),
            ("neuralSensitivity", "high"),
        ]));
        assert_eq!(c.neural_floor_pct, 60.0);
        assert_eq!(Some(c.neural_sensitivity), NeuralSensitivity::parse("high"));

        // The floor is clamped on load and on save.
        assert_eq!(
            load(&stored(&[
                ("neuralFloorPct", "10"),
                ("neuralSensitivity", "low")
            ]))
            .neural_floor_pct,
            neural::MIN_FLOOR_PCT
        );
        let rows = config_to_settings(&AppConfig {
            neural_floor_pct: 500.0,
            ..AppConfig::default()
        })
        .unwrap();
        assert!(rows.contains(&(
            "neuralFloorPct".to_string(),
            neural::MAX_FLOOR_PCT.to_string()
        )));
    }

    #[test]
    fn local_midnight_is_within_the_last_day() {
        let now = chrono::Local::now();
        let midnight = local_midnight_ms(now);
        let now_ms = now.timestamp_millis();
        assert!(midnight <= now_ms);
        // 25h tolerates a DST day.
        assert!(now_ms - midnight < 25 * 60 * 60 * 1000);
    }

    /// DUMP after a walk-away: 10 minutes walked, then 10 minutes the belt
    /// ran empty before the pause, then 5 minutes paused. The cut keeps the
    /// first 10 minutes only, samples and totals alike.
    #[test]
    fn a_cut_walk_ends_where_the_walk_away_began() {
        let conn = memory_db();
        let min = 60_000;
        conn.execute(
            "INSERT INTO sessions (id, start_time, end_time, duration_seconds, distance_meters,
                raw_distance_meters, calories, steps, raw_steps)
             VALUES (1, 0, ?1, 1200, 1333.0, 1300.0, 80.0, 2000.0, 2000.0)",
            params![25 * min],
        )
        .unwrap();
        // One sample a minute: 66.65 m and 100 steps each while running, with
        // a heart rate only while he walked; still while paused.
        for m in 1..=25i64 {
            let running = m <= 20;
            let walked = m <= 10;
            let sample = Sample {
                distance: (66.65 * m.min(20) as f64) as f32,
                steps: (100 * m.min(20)) as f32,
                speed: if running { 4.0 } else { 0.0 },
                heart_rate: walked.then_some(100 + m as u16),
                timestamp: None,
                // Uphill at 3 % the whole time, so the cut lowers the climb too.
                incline: 3.0,
                raw_distance: 0.0,
                raw_steps: (110 * m.min(20)) as f32,
                estimated_steps: (95 * m.min(20)) as f32,
                raw_speed: 4.0,
                key_presses: None,
                cadence: None,
            };
            insert_sample(&conn, 1, &sample, m * min).unwrap();
        }
        let out = cut_session(&conn, 1, 10 * min, 600).unwrap().unwrap();
        // 666.5 m kept at 3 %: about 20 m.
        let climbed: f64 = conn
            .query_row("SELECT climb_m FROM sessions WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!((climbed - 666.5 * 0.03).abs() < 0.01, "{climbed}");
        assert_eq!(out.duration_s, 600);
        assert!((out.distance_m - 666.5).abs() < 0.01, "{}", out.distance_m);

        let samples = samples_of(&conn, 1).unwrap();
        assert_eq!(samples.len(), 10, "only the walked minutes are left");
        assert_eq!(samples.last().unwrap().timestamp, Some(10 * min));
        let (end, dur, dist, raw, kcal, steps, avg, max, speed): (
            i64,
            i64,
            f64,
            f64,
            f64,
            f64,
            Option<i64>,
            Option<i64>,
            f64,
        ) = conn
            .query_row(
                "SELECT end_time, duration_seconds, distance_meters, raw_distance_meters,
                        calories, steps, avg_heart_rate, max_heart_rate, avg_speed
                 FROM sessions WHERE id = 1",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!((end, dur), (10 * min, 600));
        assert!((dist - 666.5).abs() < 0.01);
        assert!((raw - 650.0).abs() < 0.5, "{raw}");
        assert!((kcal - 40.0).abs() < 0.1, "{kcal}");
        assert_eq!(steps, 1000.0);
        // The deck's own count and the estimate are cut at the same sample.
        let (raw_steps, estimated): (f64, f64) = conn
            .query_row(
                "SELECT raw_steps, estimated_steps FROM sessions WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((raw_steps, estimated), (1100.0, 950.0));
        assert_eq!((avg, max), (Some(106), Some(110)));
        assert!((speed - 666.5 / 600.0 * 3.6).abs() < 0.01);
    }

    /// The cut shortens the walk, not the belt: LIFETIME_ODOMETER and the
    /// belt-service count still add the minutes the belt ran empty.
    #[test]
    fn a_cut_walk_lowers_the_walk_but_not_the_odometer_or_the_service_count() {
        let conn = memory_db();
        let min = 60_000;
        conn.execute(
            "INSERT INTO sessions (id, start_time, end_time, duration_seconds, distance_meters,
                raw_distance_meters, calories, steps, raw_steps)
             VALUES (1, 1000, ?1, 1200, 1333.0, 1300.0, 80.0, 2000.0, 2000.0)",
            params![1000 + 25 * min],
        )
        .unwrap();
        for m in 1..=20i64 {
            let sample = Sample {
                timestamp: None,
                speed: 4.0,
                incline: 0.0,
                distance: (66.65 * m as f64) as f32,
                raw_distance: 0.0,
                steps: (100 * m) as f32,
                raw_steps: 0.0,
                estimated_steps: 0.0,
                raw_speed: 4.0,
                heart_rate: None,
                key_presses: None,
                cadence: None,
            };
            insert_sample(&conn, 1, &sample, 1000 + m * min).unwrap();
        }
        let odometer = lifetime_totals_on(&conn, None).unwrap();
        let service = usage_since_on(&conn, 0, None).unwrap();
        assert_eq!((odometer.0, odometer.1), (1333.0, 1200));

        let walk = cut_session(&conn, 1, 1000 + 10 * min, 600)
            .unwrap()
            .unwrap();
        assert_eq!(walk.duration_s, 600);
        assert!((walk.distance_m - 666.5).abs() < 0.01);
        // The walk itself is shorter wherever the walk is read...
        let row = conn
            .query_row(
                "SELECT distance_meters, duration_seconds FROM sessions WHERE id = 1",
                [],
                |r| Ok((r.get::<_, f64>(0)?, r.get::<_, i64>(1)?)),
            )
            .unwrap();
        assert!((row.0 - 666.5).abs() < 0.01);
        assert_eq!(row.1, 600);
        // ...but the belt's figures are those of the uncut run.
        let after = lifetime_totals_on(&conn, None).unwrap();
        assert!((after.0 - odometer.0).abs() < 0.01, "{after:?}");
        assert_eq!(after.1, odometer.1);
        let after = usage_since_on(&conn, 0, None).unwrap();
        assert!((after.0 - service.0).abs() < 0.01, "{after:?}");
        assert_eq!(after.1, service.1);
    }

    #[test]
    fn a_cut_outside_the_walk_changes_nothing() {
        let conn = memory_db();
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time, duration_seconds, distance_meters)
             VALUES (1, 1000, 5000, 4, 10.0);",
        )
        .unwrap();
        assert_eq!(cut_session(&conn, 1, 5000, 1).unwrap(), None);
        assert_eq!(cut_session(&conn, 1, 1000, 1).unwrap(), None);
        assert_eq!(
            cut_session(&conn, 2, 3000, 1).unwrap(),
            None,
            "no such walk"
        );
    }
}

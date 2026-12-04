//! DATA_HAVEN's two-way sync of programs, treadmill profiles and personal
//! settings (#553), run by each pass of `sync.rs`. `cloud::items` decides
//! what to push, pull or delete (last writer wins per item); this reads the
//! items here, builds their documents to `cloud/firestore.rules`, and puts
//! the cloud's copies in place.
//!
//! - **Personal settings** (`keys::SYNCED`) are the profile `users/{uid}`.
//!   Taking another device's copy writes the settings table and reloads each
//!   feature's own state, as its setter would.
//! - **Treadmills** are `users/{uid}/treadmills/{id}`, keyed by the treadmill's
//!   id: its belt loop, GROUND_TRUTH's points and the set put aside,
//!   DECK_PROFILE, STRIDE_FIT and the limits set in System -> Treadmill
//!   (#578). A copy for the treadmill in use waits while the belt runs, a
//!   walk is open or GROUND_TRUTH measures, so a sync never moves a running
//!   belt or changes its limits under it; once it is taken the engine keeps
//!   the deck's byte (`CurveHold`) until the next speed change.
//! - **Programs** are `users/{uid}/programs/{cloud id}`, a random id per
//!   program (the desktop's ids differ per device). A deletion is a
//!   tombstone; one for the program running here waits until it ends.

use super::keys;
use super::sync::{db, note_conflict, Reader};
use crate::cloud::firestore::{self, Doc};
use crate::cloud::items::{self, Local, Remote, Step, Synced};
use crate::programs::{Program, ProgramStep};
use crate::util::now_ms;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use tauri::AppHandle;

const KIND_PROFILE: &str = "profile";
const KIND_TREADMILL: &str = "treadmill";
const KIND_PROGRAM: &str = "program";
/// The profile's one item: its cloud id and its key here.
const PROFILE: &str = "profile";
const KEY_PROGRAMS_CURSOR: &str = "data_haven_pull_programs";
const KEY_TREADMILLS_CURSOR: &str = "data_haven_pull_treadmills";
/// The same clock slack as the walks (`sync.rs`), for the same reason.
const CLOCK_SLACK_MS: i64 = 10 * 60 * 1000;
/// GROUND_TRUTH keeps about a dozen points; the rules allow 32 a list.
const MAX_POINTS: usize = 32;

// ---- The record of the last sync (`cloud_items`, migration 26) ----

fn synced_rows(conn: &Connection, kind: &str) -> rusqlite::Result<Vec<Synced>> {
    let mut stmt = conn.prepare(
        "SELECT cloud_id, local_key, hash, synced_ms, dirty_ms FROM cloud_items WHERE kind = ?1",
    )?;
    let rows = stmt.query_map(params![kind], |r| {
        Ok(Synced {
            cloud_id: r.get(0)?,
            key: r.get(1)?,
            hash: r.get(2)?,
            synced_ms: r.get(3)?,
            dirty_ms: r.get(4)?,
        })
    })?;
    rows.collect()
}

fn save_synced(conn: &Connection, kind: &str, s: &Synced) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO cloud_items (kind, cloud_id, local_key, hash, synced_ms, dirty_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![kind, s.cloud_id, s.key, s.hash, s.synced_ms, s.dirty_ms],
    )?;
    Ok(())
}

fn mark_dirty(conn: &Connection, kind: &str, marks: &[(String, i64)]) -> rusqlite::Result<()> {
    for (cloud_id, ms) in marks {
        conn.execute(
            "UPDATE cloud_items SET dirty_ms = ?3 WHERE kind = ?1 AND cloud_id = ?2",
            params![kind, cloud_id, ms],
        )?;
    }
    Ok(())
}

/// Another account's records mean nothing here: a new account starts over.
pub fn switch_account(conn: &Connection, uid: &str) -> rusqlite::Result<()> {
    const KEY_ACCOUNT: &str = "data_haven_items_uid";
    let before: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![KEY_ACCOUNT],
            |r| r.get(0),
        )
        .optional()?;
    if before.as_deref() != Some(uid) {
        conn.execute("DELETE FROM cloud_items", [])?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![KEY_ACCOUNT, uid],
        )?;
    }
    Ok(())
}

fn raw(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn put(conn: &Connection, key: &str, value: Option<String>) -> rusqlite::Result<()> {
    match value {
        Some(v) => conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![key, v],
        )?,
        None => conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?,
    };
    Ok(())
}

fn owned(fields: Map<String, Value>) -> BTreeMap<String, Value> {
    firestore::fields_of(&fields)
}

// ---- Personal settings: users/{uid} ----

/// The synced settings stored here, as the profile's fields.
pub fn profile_content(read: impl Fn(&str) -> Option<String>) -> Map<String, Value> {
    keys::SYNCED
        .iter()
        .filter_map(|s| {
            Some((
                s.field.to_string(),
                keys::to_field(s.conv, read(s.key).as_deref())?,
            ))
        })
        .collect()
}

/// `users/{uid}`: the settings and the fields the rules require.
pub fn profile_fields(
    uid: &str,
    content: &Map<String, Value>,
    now: i64,
) -> BTreeMap<String, Value> {
    let mut f = content.clone();
    f.insert("uid".into(), json!(uid));
    f.insert("updatedAtMs".into(), json!(now));
    owned(f)
}

/// Write the profile's settings here; the keys that changed.
pub fn apply_profile(conn: &Connection, doc: &Doc) -> rusqlite::Result<Vec<&'static str>> {
    let mut changed = Vec::new();
    for s in keys::SYNCED {
        let want = keys::from_field(s.conv, doc.fields.get(s.field));
        let have = raw(conn, s.key);
        // Compare as the cloud sees them, so "true" and "\"true\"" are the same.
        if keys::to_field(s.conv, want.as_deref()) != keys::to_field(s.conv, have.as_deref()) {
            put(conn, s.key, want)?;
            changed.push(s.key);
        }
    }
    Ok(changed)
}

/// Each feature takes its new settings, as its own setter would.
async fn reload_settings(app: &AppHandle, changed: &[&'static str]) {
    if changed.is_empty() {
        return;
    }
    let on = |k: &str| changed.contains(&k);
    let app_b = app.clone();
    let auto_sync = on("stravaAutoSync");
    let strava = changed
        .iter()
        .any(|k| k.starts_with("strava") || *k == "shift_end_time");
    let max_hr = on("max_heart_rate");
    let _ = crate::util::blocking(move || {
        crate::daily_quota::init(&app_b);
        crate::snapshot::maintenance::reload(&app_b);
        if max_hr {
            if let Some(bpm) = crate::persistence::parse_setting::<u16>(
                crate::persistence::read_setting(&app_b, "max_heart_rate").as_deref(),
            ) {
                let _ = crate::heart_rate::set_max_heart_rate(&app_b, bpm);
            }
        }
        if auto_sync {
            // Switched on here, it only uploads walks that end from now on.
            let enabled = crate::persistence::parse_setting::<bool>(
                crate::persistence::read_setting(&app_b, "stravaAutoSync").as_deref(),
            )
            .unwrap_or(false);
            let _ = crate::strava::set_auto_sync(&app_b, enabled);
        } else if strava {
            crate::strava::reload_settings(&app_b);
        }
        Ok(())
    })
    .await;
    if on("bodyMassKg") {
        crate::bluetooth::reload_body_mass(app).await;
        // The dashboard reloads its settings on this rev, the body mass with them.
        crate::calibration::points_changed();
    }
    if on("easy_start") {
        crate::easy_start::init(app).await;
    }
    if on("easy_stop") {
        crate::easy_stop::init(app).await;
    }
}

async fn sync_profile(r: &Reader<'_>) -> Result<(), String> {
    let synced = db(r.app, |c| synced_rows(c, KIND_PROFILE)).await?;
    let content = db(r.app, |c| Ok(profile_content(|k| raw(c, k)))).await?;
    let local = vec![Local {
        key: PROFILE.into(),
        hash: items::hash(&Value::Object(content.clone())),
        match_name: None,
    }];
    let doc = r.get(&r.target.user_name()).await?;
    let remote: Vec<Remote> = doc
        .iter()
        .map(|d| Remote {
            cloud_id: PROFILE.into(),
            updated_ms: d.updated_ms(),
            deleted: false,
            match_name: None,
        })
        .collect();
    let now = now_ms();
    let dirty = items::newly_dirty(&local, &synced, now);
    db(r.app, move |c| mark_dirty(c, KIND_PROFILE, &dirty)).await?;
    for step in items::plan(&local, &synced, &remote, now) {
        match step {
            Step::Push { .. } => {
                let now = now_ms();
                r.commit(vec![firestore::set_owned(
                    r.target.user_name(),
                    profile_fields(&r.target.uid, &content, now),
                )])
                .await?;
                let s = Synced {
                    cloud_id: PROFILE.into(),
                    key: Some(PROFILE.into()),
                    hash: local[0].hash.clone(),
                    synced_ms: now,
                    dirty_ms: None,
                };
                db(r.app, move |c| save_synced(c, KIND_PROFILE, &s)).await?;
            }
            Step::Pull { lost, .. } => {
                let Some(d) = doc.clone() else { continue };
                let updated = d.updated_ms();
                let changed = db(r.app, move |c| {
                    let changed = apply_profile(c, &d)?;
                    let hash = items::hash(&Value::Object(profile_content(|k| raw(c, k))));
                    save_synced(
                        c,
                        KIND_PROFILE,
                        &Synced {
                            cloud_id: PROFILE.into(),
                            key: Some(PROFILE.into()),
                            hash,
                            synced_ms: updated,
                            dirty_ms: None,
                        },
                    )?;
                    Ok(changed)
                })
                .await?;
                if lost {
                    note_conflict(
                        "Your settings changed on two devices, so the newer copy stays.".into(),
                    );
                }
                if !changed.is_empty() {
                    log::info!(
                        "DATA_HAVEN: {} settings taken from another device",
                        changed.len()
                    );
                }
                reload_settings(r.app, &changed).await;
            }
            // The profile is never deleted by a sync.
            Step::PushTombstone { .. } | Step::DeleteLocal { .. } | Step::Forget { .. } => {}
        }
    }
    Ok(())
}

// ---- Treadmills: users/{uid}/treadmills/{id} ----

/// A treadmill id the rules take as a document id.
fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The treadmills with anything synced stored here.
fn treadmill_ids(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT key FROM settings")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut ids: Vec<String> = Vec::new();
    for key in rows {
        let key = key?;
        for (prefix, _) in keys::TREADMILL_SYNCED {
            if let Some(id) = key.strip_prefix(prefix) {
                if valid_id(id) && !ids.iter().any(|i| i == id) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids.sort();
    Ok(ids)
}

/// A treadmill's synced settings as its document's fields.
pub fn treadmill_content(read: impl Fn(&str) -> Option<String>, id: &str) -> Map<String, Value> {
    let mut f = Map::new();
    for (prefix, field) in keys::TREADMILL_SYNCED {
        let Some(stored) = read(&format!("{prefix}{id}")) else {
            continue;
        };
        if let Some(conv) = keys::treadmill_limit(field) {
            if let Some(v) = keys::to_field(conv, Some(&stored)) {
                f.insert(field.to_string(), v);
            }
            continue;
        }
        let value = match *field {
            "beltLoopCm" | "strideFitKmh" => stored
                .trim()
                .trim_matches('"')
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(|v| json!(v)),
            _ => serde_json::from_str::<Value>(&stored).ok(),
        };
        let value = match (value, *field) {
            (Some(Value::Array(mut points)), "calibrationPoints" | "calibrationPointsAside") => {
                points.truncate(MAX_POINTS);
                Some(Value::Array(points))
            }
            (Some(Value::Object(p)), "deckProfile") => Some(Value::Object(p)),
            (Some(v @ Value::Number(_)), _) => Some(v),
            _ => None,
        };
        if let Some(v) = value {
            f.insert(field.to_string(), v);
        }
    }
    f
}

/// `users/{uid}/treadmills/{id}`.
pub fn treadmill_fields(
    uid: &str,
    id: &str,
    content: &Map<String, Value>,
    now: i64,
) -> BTreeMap<String, Value> {
    let mut f = content.clone();
    f.insert("ownerUid".into(), json!(uid));
    f.insert("treadmillKey".into(), json!(id));
    // A name for the treadmill; the app knows it by its id.
    f.insert("label".into(), json!(id));
    f.entry("calibrationPoints").or_insert_with(|| json!([]));
    f.insert("updatedAtMs".into(), json!(now));
    owned(f)
}

/// Write a treadmill's synced settings from its document.
pub fn apply_treadmill(conn: &Connection, id: &str, doc: &Doc) -> rusqlite::Result<()> {
    for (prefix, field) in keys::TREADMILL_SYNCED {
        let key = format!("{prefix}{id}");
        if let Some(conv) = keys::treadmill_limit(field) {
            // A limit the document lacks keeps the one here: every save writes
            // all five, so only a build from before #578 leaves them out, and
            // the defaults (a 12 km/h top speed) must not replace a set limit.
            if let Some(value) = keys::from_field(conv, doc.fields.get(*field)) {
                put(conn, &key, Some(value))?;
            }
            continue;
        }
        let value = doc.fields.get(*field).and_then(|v| match v {
            Value::Number(n) => Some(n.to_string()),
            Value::Array(_) | Value::Object(_) => Some(v.to_string()),
            _ => None,
        });
        // A treadmill keeps its points as a list, empty when it has none.
        let value = match (*field, value) {
            ("calibrationPoints", None) => Some("[]".to_string()),
            (_, v) => v,
        };
        put(conn, &key, value)?;
    }
    Ok(())
}

/// Another device's copy of treadmill `cloud_id` waits when it is the one in
/// use (`in_use`) and that one is busy (`bluetooth::treadmill_busy`: the belt
/// runs, a walk is open or GROUND_TRUTH measures), so a sync never changes
/// the points, DECK_PROFILE or the limits (#578) under a moving belt.
fn pull_waits(in_use: Option<&str>, cloud_id: &str, busy: bool) -> bool {
    in_use == Some(cloud_id) && busy
}

async fn sync_treadmills(r: &Reader<'_>) -> Result<(), String> {
    // DECK_PROFILE saves what it learned on a switch; save it now so the
    // treadmill in use goes up as it is.
    crate::bluetooth::save_deck_profile(r.app).await;
    let synced = db(r.app, |c| synced_rows(c, KIND_TREADMILL)).await?;
    let contents = db(r.app, |c| {
        let ids = treadmill_ids(c)?;
        Ok(ids
            .into_iter()
            .map(|id| {
                let content = treadmill_content(|k| raw(c, k), &id);
                (id, content)
            })
            .collect::<Vec<_>>())
    })
    .await?;
    let local: Vec<Local> = contents
        .iter()
        .map(|(id, content)| Local {
            key: id.clone(),
            hash: items::hash(&Value::Object(content.clone())),
            match_name: None,
        })
        .collect();
    let uid = r.target.uid.clone();
    let cursor = db(r.app, move |c| {
        super::pull::cursor(c, KEY_TREADMILLS_CURSOR, &uid)
    })
    .await?;
    let docs: Vec<Doc> = r
        .changed("treadmills", (cursor - CLOCK_SLACK_MS).max(0))
        .await?
        .into_iter()
        .filter(|d| valid_id(&d.id))
        .collect();
    let remote: Vec<Remote> = docs
        .iter()
        .map(|d| Remote {
            cloud_id: d.id.clone(),
            updated_ms: d.updated_ms(),
            deleted: false,
            match_name: None,
        })
        .collect();
    let now = now_ms();
    let dirty = items::newly_dirty(&local, &synced, now);
    db(r.app, move |c| mark_dirty(c, KIND_TREADMILL, &dirty)).await?;
    let in_use = crate::calibration::treadmill_id();
    let mut writes = Vec::new();
    let mut pushed: Vec<Synced> = Vec::new();
    let mut waiting: Option<i64> = None;
    for step in items::plan(&local, &synced, &remote, now) {
        match step {
            Step::Push { key, .. } => {
                let Some((_, content)) = contents.iter().find(|(id, _)| *id == key) else {
                    continue;
                };
                let now = now_ms();
                writes.push(firestore::set_owned(
                    r.target.doc_name("treadmills", &key),
                    treadmill_fields(&r.target.uid, &key, content, now),
                ));
                pushed.push(Synced {
                    cloud_id: key.clone(),
                    key: Some(key.clone()),
                    hash: items::hash(&Value::Object(content.clone())),
                    synced_ms: now,
                    dirty_ms: None,
                });
            }
            Step::Pull { cloud_id, lost, .. } => {
                let Some(doc) = docs.iter().find(|d| d.id == cloud_id).cloned() else {
                    continue;
                };
                let current = in_use.as_deref() == Some(cloud_id.as_str());
                let busy = current && crate::bluetooth::treadmill_busy().await;
                if pull_waits(in_use.as_deref(), &cloud_id, busy) {
                    // Taken once the belt is still: the next pass reads it again.
                    let at = doc.updated_ms() - 1;
                    waiting = Some(waiting.map_or(at, |w| w.min(at)));
                    continue;
                }
                let id = cloud_id.clone();
                db(r.app, move |c| {
                    apply_treadmill(c, &id, &doc)?;
                    let content = treadmill_content(|k| raw(c, k), &id);
                    save_synced(
                        c,
                        KIND_TREADMILL,
                        &Synced {
                            cloud_id: id.clone(),
                            key: Some(id.clone()),
                            hash: items::hash(&Value::Object(content)),
                            synced_ms: doc.updated_ms(),
                            dirty_ms: None,
                        },
                    )
                })
                .await?;
                if current {
                    crate::bluetooth::reload_treadmill(r.app, &cloud_id).await;
                }
                if lost {
                    note_conflict(format!(
                        "Treadmill {cloud_id} changed on two devices, so the newer copy stays."
                    ));
                }
                log::info!("DATA_HAVEN: a treadmill profile taken from another device");
            }
            // Treadmills have no tombstones: nothing deletes one.
            Step::PushTombstone { .. } | Step::DeleteLocal { .. } | Step::Forget { .. } => {}
        }
    }
    r.commit(writes).await?;
    let uid = r.target.uid.clone();
    let newest = docs
        .iter()
        .map(Doc::updated_ms)
        .max()
        .unwrap_or(cursor)
        .max(cursor);
    let at = waiting.map_or(newest, |w| w.min(newest));
    db(r.app, move |c| {
        for s in &pushed {
            save_synced(c, KIND_TREADMILL, s)?;
        }
        super::pull::set_cursor(c, KEY_TREADMILLS_CURSOR, &uid, at)
    })
    .await
}

// ---- Programs: users/{uid}/programs/{cloud id} ----

/// What syncs of a program: everything but its id here.
pub fn program_content(p: &Program) -> Value {
    json!({
        "name": p.name,
        "steps": p.steps,
        "repeatEveryMinutes": p.repeat_every_minutes,
        "note": p.note,
    })
}

/// `users/{uid}/programs/{cloud id}`.
pub fn program_fields(uid: &str, p: &Program, now: i64) -> BTreeMap<String, Value> {
    let mut f = Map::new();
    f.insert("ownerUid".into(), json!(uid));
    f.insert("localId".into(), json!(p.id));
    f.insert("name".into(), json!(p.name));
    f.insert(
        "steps".into(),
        serde_json::to_value(&p.steps).unwrap_or_else(|_| json!([])),
    );
    if let Some(note) = &p.note {
        f.insert("note".into(), json!(note));
    }
    if let Some(r) = p.repeat_every_minutes {
        f.insert("repeatEveryMinutes".into(), json!(f64::from(r)));
    }
    f.insert("updatedAtMs".into(), json!(now));
    f.insert("deleted".into(), json!(false));
    owned(f)
}

/// A deleted program's document: the rules still want a name and a step.
pub fn program_tombstone(uid: &str, now: i64) -> BTreeMap<String, Value> {
    owned(
        json!({
            "ownerUid": uid,
            "name": "DELETED",
            "steps": [{}],
            "updatedAtMs": now,
            "deleted": true,
        })
        .as_object()
        .cloned()
        .unwrap_or_default(),
    )
}

/// A program from its document (id 0: new here until placed).
pub fn program_from_doc(doc: &Doc) -> Option<Program> {
    let steps: Vec<ProgramStep> = serde_json::from_value(doc.fields.get("steps")?.clone()).ok()?;
    Some(Program {
        id: 0,
        name: doc.text("name")?.trim().to_string(),
        steps,
        repeat_every_minutes: doc.number("repeatEveryMinutes").map(|v| v as f32),
        note: doc.text("note").map(str::to_string),
    })
}

fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Put a program from another device in the list: in place of `key`'s
/// program, or added with a new id. Returns its id here.
fn place_program(
    state: &mut crate::engine::OrchestratorState,
    key: Option<u32>,
    mut p: Program,
) -> u32 {
    if let Some(slot) = key.and_then(|id| state.programs.iter_mut().find(|q| q.id == id)) {
        p.id = slot.id;
        *slot = p;
        return slot.id;
    }
    let floor = state.programs.iter().map(|q| q.id).max().unwrap_or(0) + 1;
    p.id = state.program_next_id.max(floor);
    state.program_next_id = p.id + 1;
    let id = p.id;
    state.programs.push(p);
    id
}

async fn save_programs(app: &AppHandle) -> Result<(), String> {
    let (list, next) = {
        let state = crate::bluetooth::ORCHESTRATOR.lock().await;
        (state.programs.clone(), state.program_next_id)
    };
    let app_c = app.clone();
    crate::util::blocking(move || crate::programs::persist(&app_c, &list, next)).await
}

async fn sync_programs(r: &Reader<'_>) -> Result<(), String> {
    let synced = db(r.app, |c| synced_rows(c, KIND_PROGRAM)).await?;
    let (programs, running) = {
        let state = crate::bluetooth::ORCHESTRATOR.lock().await;
        (
            state.programs.clone(),
            state.active_program().map(|a| a.program_id),
        )
    };
    let local: Vec<Local> = programs
        .iter()
        .map(|p| Local {
            key: p.id.to_string(),
            hash: items::hash(&program_content(p)),
            match_name: Some(name_key(&p.name)),
        })
        .collect();
    let uid = r.target.uid.clone();
    let cursor = db(r.app, move |c| {
        super::pull::cursor(c, KEY_PROGRAMS_CURSOR, &uid)
    })
    .await?;
    let docs: Vec<Doc> = r
        .changed("programs", (cursor - CLOCK_SLACK_MS).max(0))
        .await?
        .into_iter()
        .filter(|d| valid_id(&d.id))
        .collect();
    let remote: Vec<Remote> = docs
        .iter()
        .map(|d| Remote {
            cloud_id: d.id.clone(),
            updated_ms: d.updated_ms(),
            deleted: d.flag("deleted").unwrap_or(false),
            match_name: d.text("name").map(name_key),
        })
        .collect();
    let now = now_ms();
    let dirty = items::newly_dirty(&local, &synced, now);
    db(r.app, move |c| mark_dirty(c, KIND_PROGRAM, &dirty)).await?;
    let mut writes = Vec::new();
    let mut records: Vec<Synced> = Vec::new();
    let mut list_changed = false;
    let mut waiting: Option<i64> = None;
    for step in items::plan(&local, &synced, &remote, now) {
        match step {
            Step::Push { key, cloud_id } => {
                let Some(p) = programs.iter().find(|p| p.id.to_string() == key) else {
                    continue;
                };
                let cloud_id = cloud_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                let now = now_ms();
                writes.push(firestore::set_owned(
                    r.target.doc_name("programs", &cloud_id),
                    program_fields(&r.target.uid, p, now),
                ));
                records.push(Synced {
                    cloud_id,
                    key: Some(key),
                    hash: items::hash(&program_content(p)),
                    synced_ms: now,
                    dirty_ms: None,
                });
            }
            Step::PushTombstone { cloud_id } => {
                let now = now_ms();
                writes.push(firestore::set_owned(
                    r.target.doc_name("programs", &cloud_id),
                    program_tombstone(&r.target.uid, now),
                ));
                records.push(Synced {
                    cloud_id,
                    key: None,
                    hash: String::new(),
                    synced_ms: now,
                    dirty_ms: None,
                });
            }
            Step::Pull {
                cloud_id,
                key,
                lost,
            } => {
                let Some(doc) = docs.iter().find(|d| d.id == cloud_id) else {
                    continue;
                };
                let Some(p) = program_from_doc(doc) else {
                    log::warn!("DATA_HAVEN: a program from another device could not be read");
                    continue;
                };
                let name = p.name.clone();
                let id = {
                    let mut state = crate::bluetooth::ORCHESTRATOR.lock().await;
                    let id = place_program(&mut state, key.and_then(|k| k.parse().ok()), p);
                    state
                        .programs
                        .iter()
                        .find(|q| q.id == id)
                        .map(|q| (id, program_content(q)))
                };
                let Some((id, content)) = id else { continue };
                list_changed = true;
                records.push(Synced {
                    cloud_id,
                    key: Some(id.to_string()),
                    hash: items::hash(&content),
                    synced_ms: doc.updated_ms(),
                    dirty_ms: None,
                });
                if lost {
                    note_conflict(format!(
                        "Program {name} changed on two devices, so the newer copy stays."
                    ));
                }
            }
            Step::DeleteLocal {
                cloud_id,
                key,
                lost,
            } => {
                let Some(doc) = docs.iter().find(|d| d.id == cloud_id) else {
                    continue;
                };
                let Ok(id) = key.parse::<u32>() else { continue };
                if running == Some(id) {
                    // Deleted once it ends: the next pass reads it again.
                    let at = doc.updated_ms() - 1;
                    waiting = Some(waiting.map_or(at, |w| w.min(at)));
                    continue;
                }
                let name = {
                    let mut state = crate::bluetooth::ORCHESTRATOR.lock().await;
                    let name = state
                        .programs
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.name.clone());
                    let at = state.now();
                    let _ = state.delete_program(id, at);
                    name
                };
                list_changed = true;
                records.push(Synced {
                    cloud_id,
                    key: None,
                    hash: String::new(),
                    synced_ms: doc.updated_ms(),
                    dirty_ms: None,
                });
                if lost {
                    if let Some(name) = name {
                        note_conflict(format!(
                            "Program {name} changed on two devices, so the newer copy stays."
                        ));
                    }
                }
            }
            Step::Forget { cloud_id } => {
                let updated = docs
                    .iter()
                    .find(|d| d.id == cloud_id)
                    .map_or(now, Doc::updated_ms);
                records.push(Synced {
                    cloud_id,
                    key: None,
                    hash: String::new(),
                    synced_ms: updated,
                    dirty_ms: None,
                });
            }
        }
    }
    r.commit(writes).await?;
    if list_changed {
        save_programs(r.app).await?;
        log::info!("DATA_HAVEN: programs taken from another device");
    }
    let uid = r.target.uid.clone();
    let newest = docs
        .iter()
        .map(Doc::updated_ms)
        .max()
        .unwrap_or(cursor)
        .max(cursor);
    let at = waiting.map_or(newest, |w| w.min(newest));
    db(r.app, move |c| {
        for s in &records {
            save_synced(c, KIND_PROGRAM, s)?;
        }
        super::pull::set_cursor(c, KEY_PROGRAMS_CURSOR, &uid, at)
    })
    .await
}

/// One pass over the items: personal settings, treadmills, programs.
pub(crate) async fn sync(r: &Reader<'_>) -> Result<(), String> {
    let uid = r.target.uid.clone();
    db(r.app, move |c| switch_account(c, &uid)).await?;
    sync_profile(r).await?;
    sync_treadmills(r).await?;
    sync_programs(r).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::firestore::test_support::{check_against_rules, rest_doc};
    use crate::persistence::memory_db;
    use keys::Conv;

    fn doc_of(fields: &BTreeMap<String, Value>) -> Doc {
        firestore::parse_doc(&rest_doc("p/databases/d/documents/users/u/x/id1", fields)).unwrap()
    }

    #[test]
    fn the_profile_carries_the_personal_settings_and_passes_its_rule() {
        let conn = memory_db();
        for (k, v) in [
            ("easy_start", "false"),
            ("daily_quota_km", "7.5"),
            ("max_heart_rate", "185"),
            ("session_merge_threshold_minutes", "15"),
            ("shift_end_time", "\"17:30\""),
            ("strava_mute_mode", "short"),
            ("maintenance_basis", "hours"),
            ("maintenance_interval_hours", "40"),
            // Never synced.
            ("lights_out_enabled", "true"),
            ("stravaClientId", "123"),
            ("footfall_stop", "false"),
        ] {
            put(&conn, k, Some(v.to_string())).unwrap();
        }
        let content = profile_content(|k| raw(&conn, k));
        assert_eq!(content["easyStart"], json!(false));
        assert_eq!(content["sessionMergeGapS"], json!(900));
        assert_eq!(content["stravaShiftEnd"], json!("17:30"));
        assert_eq!(content.len(), 8, "only the synced settings");
        let fields = profile_fields("uid1", &content, 5);
        check_against_rules(&fields, "isValidUserProfile");

        // Another device's copy lands as the same stored values.
        let other = memory_db();
        put(&other, "easy_stop", Some("true".into())).unwrap();
        let changed = apply_profile(&other, &doc_of(&fields)).unwrap();
        assert!(changed.contains(&"easy_start"));
        assert!(
            changed.contains(&"easy_stop"),
            "absent there: back to the default"
        );
        assert_eq!(raw(&other, "easy_stop"), None);
        assert_eq!(raw(&other, "shift_end_time").as_deref(), Some("\"17:30\""));
        assert_eq!(
            raw(&other, "session_merge_threshold_minutes").as_deref(),
            Some("15")
        );
        assert_eq!(raw(&other, "lights_out_enabled"), None, "never synced");
        assert_eq!(
            items::hash(&Value::Object(profile_content(|k| raw(&other, k)))),
            items::hash(&Value::Object(content)),
            "both devices level"
        );
    }

    #[test]
    fn a_treadmill_goes_up_with_its_profile_and_comes_down_the_same() {
        let conn = memory_db();
        let id = "a1b2c3d4e5f6";
        put(&conn, &format!("beltLoop:{id}"), Some("280".into())).unwrap();
        put(
            &conn,
            &format!("calibrationPoints:{id}"),
            Some(
                r#"[{"speed":3.0,"stride_length_cm":70.0,"distance_scale":0.95,"runs":2}]"#.into(),
            ),
        )
        .unwrap();
        put(
            &conn,
            &format!("calibrationPointsAside:{id}"),
            Some("[]".into()),
        )
        .unwrap();
        put(
            &conn,
            &format!("deckProfile:{id}"),
            Some(r#"{"bytes":{"6":{"took":6},"15":"refused"},"levels":{"0":{"took":0}}}"#.into()),
        )
        .unwrap();
        put(&conn, &format!("strideFit:{id}"), Some("4.5".into())).unwrap();
        put(&conn, &format!("strideTally:{id}"), Some("[]".into())).unwrap();
        put(&conn, "beltLoop:bad id", Some("1".into())).unwrap();
        assert_eq!(treadmill_ids(&conn).unwrap(), vec![id.to_string()]);
        let content = treadmill_content(|k| raw(&conn, k), id);
        assert_eq!(content.len(), 5, "DECK_GAIT's walks stay here");
        let fields = treadmill_fields("uid1", id, &content, 9);
        check_against_rules(&fields, "isValidTreadmill");

        let other = memory_db();
        apply_treadmill(&other, id, &doc_of(&fields)).unwrap();
        assert_eq!(
            items::hash(&Value::Object(treadmill_content(|k| raw(&other, k), id))),
            items::hash(&Value::Object(content))
        );
        let points: Vec<crate::protocol::CalibrationPoint> =
            serde_json::from_str(&raw(&other, &format!("calibrationPoints:{id}")).unwrap())
                .unwrap();
        assert_eq!(points.len(), 1);
        let profile = crate::deck_profile::DeckProfile::from_stored(
            raw(&other, &format!("deckProfile:{id}")).as_deref(),
        );
        assert_eq!(profile.len(), 2);
    }

    #[test]
    fn a_treadmills_limits_go_up_with_it_and_come_down_the_same() {
        let conn = memory_db();
        let id = "a1b2c3d4e5f6";
        for (prefix, v) in [
            ("minSpeed", "0.6"),
            ("maxSpeed", "4"),
            ("maxIncline", "6"),
            ("tiltMultiplier", "1.5"),
            ("inclineOffset", "5"),
        ] {
            put(&conn, &format!("{prefix}:{id}"), Some(v.into())).unwrap();
        }
        put(&conn, &format!("calibrationPoints:{id}"), Some("[]".into())).unwrap();
        // Another treadmill's limits stay in its own document.
        put(&conn, "maxSpeed:112233445566", Some("8".into())).unwrap();
        assert_eq!(
            treadmill_ids(&conn).unwrap(),
            vec!["112233445566".to_string(), id.to_string()]
        );
        let content = treadmill_content(|k| raw(&conn, k), id);
        assert_eq!(content["minSpeedKmh"], json!(0.6));
        assert_eq!(content["maxSpeedKmh"], json!(4.0));
        assert_eq!(content["maxInclineLevel"], json!(6));
        assert_eq!(content["inclinePctPerLevel"], json!(1.5));
        assert_eq!(content["inclineOffsetPct"], json!(5.0));
        let fields = treadmill_fields("uid1", id, &content, 9);
        check_against_rules(&fields, "isValidTreadmill");

        let other = memory_db();
        apply_treadmill(&other, id, &doc_of(&fields)).unwrap();
        assert_eq!(
            raw(&other, &format!("maxIncline:{id}")).as_deref(),
            Some("6")
        );
        let config = crate::persistence::config_from_settings(|k| raw(&other, k), Some(id));
        assert_eq!(config.max_speed, 4.0);
        assert_eq!(config.min_speed, 0.6);
        assert_eq!(config.max_incline, 6);
        assert_eq!(config.tilt_multiplier, 1.5);
        assert_eq!(config.incline_offset, 5.0);
        assert_eq!(
            items::hash(&Value::Object(treadmill_content(|k| raw(&other, k), id))),
            items::hash(&Value::Object(content)),
            "both devices level"
        );
    }

    #[test]
    fn a_limit_outside_the_rules_stays_home_and_one_left_out_keeps_the_local_one() {
        let conn = memory_db();
        let id = "a1b2c3d4e5f6";
        // A top speed past the rules' 25 km/h (the app loads it as 25).
        put(&conn, &format!("maxSpeed:{id}"), Some("40".into())).unwrap();
        put(&conn, &format!("beltLoop:{id}"), Some("280".into())).unwrap();
        let content = treadmill_content(|k| raw(&conn, k), id);
        assert!(!content.contains_key("maxSpeedKmh"));
        check_against_rules(
            &treadmill_fields("uid1", id, &content, 9),
            "isValidTreadmill",
        );

        // A copy from a build before #578 carries no limits: the set ones stay.
        let here = memory_db();
        put(&here, &format!("maxSpeed:{id}"), Some("4".into())).unwrap();
        let old_copy = treadmill_fields("uid1", id, &content, 9);
        apply_treadmill(&here, id, &doc_of(&old_copy)).unwrap();
        assert_eq!(raw(&here, &format!("maxSpeed:{id}")).as_deref(), Some("4"));
        assert_eq!(
            raw(&here, &format!("beltLoop:{id}")).as_deref(),
            Some("280.0")
        );
    }

    #[test]
    fn another_devices_limits_for_the_treadmill_in_use_wait_while_it_walks() {
        use crate::engine::OrchestratorState;
        use crate::protocol::MachineStatus;
        let id = "a1b2c3d4e5f6";
        let here = memory_db();
        put(&here, &format!("maxSpeed:{id}"), Some("4".into())).unwrap();
        put(&here, &format!("calibrationPoints:{id}"), Some("[]".into())).unwrap();
        let mut state = OrchestratorState::default();
        state.sync_config(&crate::persistence::config_from_settings(
            |k| raw(&here, k),
            Some(id),
        ));
        assert_eq!(state.max_speed, 4.0);

        // Another device raised the top speed to 6 km/h.
        let theirs = memory_db();
        put(&theirs, &format!("maxSpeed:{id}"), Some("6".into())).unwrap();
        let content = treadmill_content(|k| raw(&theirs, k), id);
        let doc = doc_of(&treadmill_fields("uid1", id, &content, 9));

        // A walk is open, the belt running: the copy waits and nothing changes.
        state.session.active_session_id = Some(1);
        state.last_status = MachineStatus::Running;
        let busy = crate::bluetooth::busy_with(&state, false);
        assert!(busy);
        assert!(pull_waits(Some(id), id, busy));
        // Paused with the walk still open: it still waits.
        state.last_status = MachineStatus::Paused;
        assert!(crate::bluetooth::busy_with(&state, false));
        // GROUND_TRUTH measuring with no walk: it waits.
        state.session.active_session_id = None;
        state.last_status = MachineStatus::Stopped;
        assert!(crate::bluetooth::busy_with(&state, true));
        // Another treadmill's copy never waits.
        assert!(!pull_waits(Some("112233445566"), id, true));
        assert!(!pull_waits(None, id, true));
        assert_eq!(raw(&here, &format!("maxSpeed:{id}")).as_deref(), Some("4"));
        assert_eq!(state.max_speed, 4.0);

        // The walk ended and the belt is still: the copy is taken.
        let busy = crate::bluetooth::busy_with(&state, false);
        assert!(!pull_waits(Some(id), id, busy));
        apply_treadmill(&here, id, &doc).unwrap();
        let config = crate::persistence::config_from_settings(|k| raw(&here, k), Some(id));
        state.set_treadmill_limits(&config);
        assert_eq!(state.max_speed, 6.0);
    }

    #[test]
    fn the_body_mass_syncs_in_the_profile() {
        let conn = memory_db();
        put(&conn, "bodyMassKg", Some("82.5".into())).unwrap();
        let content = profile_content(|k| raw(&conn, k));
        assert_eq!(content["bodyMassKg"], json!(82.5));
        let fields = profile_fields("uid1", &content, 5);
        check_against_rules(&fields, "isValidUserProfile");
        let other = memory_db();
        let changed = apply_profile(&other, &doc_of(&fields)).unwrap();
        assert_eq!(changed, vec!["bodyMassKg"]);
        let config = crate::persistence::config_from_settings(|k| raw(&other, k), None);
        assert_eq!(config.body_mass_kg, 82.5);

        // Out of the range the dashboard offers: it stays on this device.
        put(&conn, "bodyMassKg", Some("900".into())).unwrap();
        assert!(!profile_content(|k| raw(&conn, k)).contains_key("bodyMassKg"));
    }

    #[test]
    fn a_program_goes_up_whole_and_its_tombstone_passes_the_rules() {
        let p = crate::programs::seed_programs().remove(0);
        let fields = program_fields("uid1", &p, 3);
        check_against_rules(&fields, "isValidProgram");
        let back = program_from_doc(&doc_of(&fields)).unwrap();
        assert_eq!(program_content(&back), program_content(&p));
        check_against_rules(&program_tombstone("uid1", 4), "isValidProgram");
    }

    #[test]
    fn programs_from_another_device_take_a_new_id_or_their_match() {
        let mut state = crate::engine::OrchestratorState {
            programs: crate::programs::seed_programs(),
            program_next_id: 50,
            ..Default::default()
        };
        let first = state.programs[0].clone();
        let mut edited = first.clone();
        edited.name = "Renamed".into();
        assert_eq!(place_program(&mut state, Some(first.id), edited), first.id);
        assert_eq!(state.programs[0].name, "Renamed");
        let new_id = place_program(&mut state, None, first);
        assert_eq!(new_id, 50);
        assert_eq!(state.program_next_id, 51);
    }

    #[test]
    fn a_new_account_starts_the_records_over() {
        let conn = memory_db();
        switch_account(&conn, "u1").unwrap();
        save_synced(
            &conn,
            KIND_PROGRAM,
            &Synced {
                cloud_id: "c".into(),
                key: Some("1".into()),
                hash: "h".into(),
                synced_ms: 1,
                dirty_ms: None,
            },
        )
        .unwrap();
        switch_account(&conn, "u1").unwrap();
        assert_eq!(synced_rows(&conn, KIND_PROGRAM).unwrap().len(), 1);
        switch_account(&conn, "u2").unwrap();
        assert!(synced_rows(&conn, KIND_PROGRAM).unwrap().is_empty());
    }

    #[test]
    fn conversions_cover_every_kind() {
        // Every Conv kind is in the table, so a new kind needs a converter.
        let kinds: Vec<&str> = keys::SYNCED
            .iter()
            .map(|s| match s.conv {
                Conv::Bool => "bool",
                Conv::Int { .. } => "int",
                Conv::Number { .. } => "number",
                Conv::MinutesAsSeconds { .. } => "minutes",
                Conv::Text { .. } => "text",
                Conv::QuotedText { .. } => "quoted",
                Conv::Word(_) => "word",
            })
            .collect();
        for k in ["bool", "int", "number", "minutes", "text", "quoted", "word"] {
            assert!(kinds.contains(&k), "{k}");
        }
    }
}

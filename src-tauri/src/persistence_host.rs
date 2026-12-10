//! The database's desktop half. The shared connection, the schema and its
//! migrations, sessions, samples and settings are neon-core's `persistence`,
//! re-exported here. This finds the database in the app data folder, keeps
//! the pre-migration backup free of secrets (`backup.rs`), gives the old
//! `AppHandle` signatures, and holds the IPC commands that read and write it.

pub use neon_core::persistence::*;

use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// The app's database: `treadmill.db` in its data folder. Hand it to
/// neon-core where a `DbHost` or `SettingsStore` is asked for.
#[derive(Clone, Copy)]
pub struct AppDb<'a>(pub &'a AppHandle);

impl DbHost for AppDb<'_> {
    fn db_path(&self) -> Result<PathBuf, String> {
        get_db_path(self.0)
    }
    fn backup_file(&self, src: &Path, dest: &Path) -> Result<(), String> {
        crate::backup::backup_database_file(src, dest)
    }
}

/// `treadmill.db` in the app data folder.
pub fn get_db_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join("treadmill.db"))
        .map_err(|e| format!("could not find the app data folder: {}", e))
}

/// Run `f` on the shared connection, opening it first if needed. The lock is
/// held for the call, so never call back into persistence (or anything that
/// does) from inside `f`.
pub fn with_conn<T>(
    app: &AppHandle,
    f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
) -> Result<T, String> {
    neon_core::persistence::with_conn(&AppDb(app), f)
}

/// Open and migrate the database at startup. A failure is logged; later calls
/// retry the open and report their own errors.
pub fn init_db(app: &AppHandle) {
    neon_core::persistence::init_db(&AppDb(app))
}

/// The saved config, with defaults for anything missing or unreadable. The
/// calibration points are those of the treadmill in use
/// (`calibration::treadmill_id`).
pub fn load_config(app: &AppHandle) -> AppConfig {
    neon_core::persistence::load_config(&AppDb(app))
}

/// Write the whole config in one transaction.
pub fn save_config(app: &AppHandle, config: &AppConfig) -> Result<(), String> {
    neon_core::persistence::save_config(&AppDb(app), config)
}

/// Insert an empty session starting now and return its id.
pub fn db_create_session(app: &AppHandle) -> Result<i64, String> {
    neon_core::persistence::db_create_session(&AppDb(app))
}

/// Delete a session row created for a walk that never used it (the belt
/// stopped, or the link changed, while the row was written). A row with
/// samples is kept: it is a walk.
pub fn db_discard_empty_session(app: &AppHandle, id: i64) -> Result<(), String> {
    neon_core::persistence::db_discard_empty_session(&AppDb(app), id)
}

/// Write a session's running totals; `end_time` becomes now.
pub fn db_update_session(app: &AppHandle, id: i64, data: Session) -> Result<(), String> {
    neon_core::persistence::db_update_session(&AppDb(app), id, data)
}

/// The heart rate totals of a session's saved samples, read once when a walk
/// is resumed so the running values carry on from them.
pub fn db_heart_rate_totals(app: &AppHandle, session_id: i64) -> Result<HeartRateTotals, String> {
    neon_core::persistence::db_heart_rate_totals(&AppDb(app), session_id)
}

/// The cadence totals of a session's saved samples, read once when a walk is
/// resumed so the average carries on from them.
pub fn db_cadence_totals(app: &AppHandle, session_id: i64) -> Result<CadenceTotals, String> {
    neon_core::persistence::db_cadence_totals(&AppDb(app), session_id)
}

/// Append a sample to a session, stamped now.
pub fn db_add_sample(app: &AppHandle, session_id: i64, sample: Sample) -> Result<(), String> {
    neon_core::persistence::db_add_sample(&AppDb(app), session_id, sample)
}

/// Every saved session, oldest first (for the CSV export).
pub fn db_all_sessions(app: &AppHandle) -> Result<Vec<Session>, String> {
    neon_core::persistence::db_all_sessions(&AppDb(app))
}

/// Sessions whose end_time is after `since_ms` (epoch ms), oldest first.
pub fn db_sessions_ended_after(app: &AppHandle, since_ms: i64) -> Result<Vec<Session>, String> {
    neon_core::persistence::db_sessions_ended_after(&AppDb(app), since_ms)
}

/// Most recent session; the caller decides whether it is recent enough.
pub fn get_latest_session(app: &AppHandle) -> Option<Session> {
    neon_core::persistence::get_latest_session(&AppDb(app))
}

/// The sessions with these ids, oldest first. Unknown ids are simply absent.
pub fn db_sessions_by_ids(app: &AppHandle, ids: &[i64]) -> Result<Vec<Session>, String> {
    neon_core::persistence::db_sessions_by_ids(&AppDb(app), ids)
}

/// A session's samples, oldest first.
pub fn db_get_samples(app: &AppHandle, session_id: i64) -> Result<Vec<Sample>, String> {
    neon_core::persistence::db_get_samples(&AppDb(app), session_id)
}

/// Labs, typing by speed: the newest `walks` sessions that have key press
/// counts, newest first, each with its samples' (timestamp ms, speed km/h,
/// key presses) oldest first.
pub fn typing_walks(
    app: &AppHandle,
    walks: u32,
) -> Result<Vec<Vec<crate::typing_speed::WalkSample>>, String> {
    neon_core::persistence::typing_walks(&AppDb(app), walks)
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
    app: &AppHandle,
    id: i64,
    at_ms: i64,
    empty_s: i64,
) -> Result<Option<CutTotals>, String> {
    neon_core::persistence::db_cut_session(&AppDb(app), id, at_ms, empty_s)
}

/// Record the Strava activity id on a session (the "uploaded" marker). A
/// walk DATA_HAVEN has sends its new Strava state up.
pub fn db_mark_uploaded(app: &AppHandle, id: i64, strava_id: &str) -> Result<(), String> {
    use crate::data_haven::outbox;
    let now = crate::util::now_ms();
    let queued = with_conn(app, |conn| {
        mark_uploaded(conn, id, strava_id)?;
        outbox::walk_edited(conn, id, outbox::Kind::Totals, now)
    })?;
    if queued {
        crate::data_haven::backup::wake();
    }
    Ok(())
}

/// Some widget is pinned to the HUD.
pub fn has_pinned_elements(app: &AppHandle) -> bool {
    neon_core::persistence::has_pinned_elements(&AppDb(app))
}

/// The dashboard is pinned open. The frontend stores the bare string `true`.
pub fn is_window_pinned(app: &AppHandle) -> bool {
    neon_core::persistence::is_window_pinned(&AppDb(app))
}

/// Read one raw value from the `settings` table. None when the DB or key is missing.
pub fn read_setting(app: &AppHandle, key: &str) -> Option<String> {
    neon_core::persistence::read_setting(&AppDb(app), key)
}

/// Remove one key from the `settings` table.
pub fn delete_setting(app: &AppHandle, key: &str) -> Result<(), String> {
    neon_core::persistence::delete_setting(&AppDb(app), key)?;
    synced_setting_changed(key);
    Ok(())
}

/// A setting DATA_HAVEN syncs changed here (#553): its sync runs soon.
fn synced_setting_changed(key: &str) {
    if crate::data_haven::keys::synced(key).is_some()
        || crate::data_haven::keys::treadmill_synced(key)
        || key == crate::programs::KEY_PROGRAMS
    {
        crate::data_haven::sync::local_change();
    }
}

/// Read one raw value from the `automation_state` table (runtime state kept
/// across a restart, not a setting). None when the DB or key is missing.
pub fn read_state(app: &AppHandle, key: &str) -> Option<String> {
    neon_core::persistence::read_state(&AppDb(app), key)
}

/// Upsert one raw value in the `automation_state` table.
pub fn write_state(app: &AppHandle, key: &str, value: &str) -> Result<(), String> {
    neon_core::persistence::write_state(&AppDb(app), key, value)
}

/// Upsert one raw value in the `settings` table (same shape set_db_setting writes).
pub fn write_setting(app: &AppHandle, key: &str, value: &str) -> Result<(), String> {
    neon_core::persistence::write_setting(&AppDb(app), key, value)?;
    synced_setting_changed(key);
    Ok(())
}

/// Today's (metres, seconds): sessions started at or after `since_ms` (local
/// midnight, from `local_midnight_ms`), optionally skipping one session (the
/// live one, which the snapshot adds itself). Only what each walk counts: the
/// belt's share a cut walk dropped (`belt_extra_*`) stays out, as it always
/// has for DAILY_TOTAL.
pub fn daily_totals(app: &AppHandle, since_ms: i64, exclude_id: Option<i64>) -> (f64, i64) {
    neon_core::persistence::daily_totals(&AppDb(app), since_ms, exclude_id)
}

/// (metres, seconds) summed over sessions started at or after `since_ms` (epoch
/// ms), optionally skipping one session (the live one). The seconds are the
/// deck's own timer, which runs while the belt does. For the maintenance reminder.
pub fn usage_since(app: &AppHandle, since_ms: i64, exclude_id: Option<i64>) -> (f64, i64) {
    neon_core::persistence::usage_since(&AppDb(app), since_ms, exclude_id)
}

/// Everything ever saved: (metres, seconds, start of the earliest session in
/// epoch ms), optionally skipping one session (the live one). For the odometer.
pub fn lifetime_totals(
    app: &AppHandle,
    exclude_id: Option<i64>,
) -> Result<(f64, i64, Option<i64>), String> {
    neon_core::persistence::lifetime_totals(&AppDb(app), exclude_id)
}

/// Record `day` (local `YYYY-MM-DD`) as a desk day. A day already recorded
/// keeps its first input time.
pub fn record_desk_day(app: &AppHandle, day: &str, input_ms: i64) -> Result<(), String> {
    neon_core::persistence::record_desk_day(&AppDb(app), day, input_ms)
}

/// Desk days (local `YYYY-MM-DD`) on or after `since_day`.
pub fn desk_days_since(app: &AppHandle, since_day: &str) -> Result<Vec<String>, String> {
    neon_core::persistence::desk_days_since(&AppDb(app), since_day)
}

/// Save the PC walk share counts and today's timeline slots (`slots`, the text
/// `pc_walk_share::encode_slots` writes) for `day` (local `YYYY-MM-DD`).
/// Creates the desk day if DESK_SYNC hasn't yet, keeping its first input time
/// when it has. A count never goes down, and the slots are replaced only by a
/// write with at least as many active seconds, so a late or repeated write
/// can't undo a newer one.
pub fn save_pc_walk_share(
    app: &AppHandle,
    day: &str,
    input_ms: i64,
    active_s: u32,
    walked_s: u32,
    slots: &str,
) -> Result<(), String> {
    neon_core::persistence::save_pc_walk_share(
        &AppDb(app),
        day,
        input_ms,
        active_s,
        walked_s,
        slots,
    )
}

/// The PC walk share's saved counts for `day` as (active, walked) seconds and
/// the slots text; None when the day has no row.
pub fn pc_walk_share_on(app: &AppHandle, day: &str) -> Result<Option<(u32, u32, String)>, String> {
    neon_core::persistence::pc_walk_share_on(&AppDb(app), day)
}

/// `start_time` (epoch ms) of one session, if it exists.
pub fn session_start_ms(app: &AppHandle, id: i64) -> Option<i64> {
    neon_core::persistence::session_start_ms(&AppDb(app), id)
}

/// Rewrite avg_speed / raw_avg_speed / avg_incline for every saved session,
/// once: earlier builds saved 0 or a single instantaneous reading there.
pub fn backfill_session_averages(app: &AppHandle, tilt_multiplier: f32, incline_offset: f32) {
    neon_core::persistence::backfill_session_averages(&AppDb(app), tilt_multiplier, incline_offset)
}

#[tauri::command]
pub async fn get_rust_config(app: tauri::AppHandle) -> Result<AppConfig, String> {
    Ok(load_config(&app))
}

#[tauri::command]
pub async fn get_samples(app: tauri::AppHandle, session_id: i64) -> Result<Vec<Sample>, String> {
    crate::util::blocking(move || db_get_samples(&app, session_id)).await
}

#[tauri::command]
pub async fn delete_session(app: tauri::AppHandle, id: i64) -> Result<(), String> {
    let now = crate::util::now_ms();
    let tombstone = with_conn(&app, |conn| {
        // One transaction: never leave samples without their session (or the
        // reverse), and a walk DATA_HAVEN has leaves its tombstone in the outbox.
        let tx = conn.transaction()?;
        let tombstone = crate::data_haven::outbox::tombstone_before_delete(&tx, id, now)?;
        tx.execute("DELETE FROM samples WHERE session_id = ?1", params![id])?;
        tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(tombstone)
    })?;
    if tombstone {
        crate::data_haven::backup::wake();
    }
    // The weekly totals and the odometer are cached; a deleted session changes them.
    crate::snapshot::weekly::refresh(&app, None);
    crate::snapshot::desk_sync::refresh(&app, None);
    crate::typing_speed::refresh(&app);
    crate::snapshot::odometer::refresh_current(&app);
    Ok(())
}

/// TRIM_TAIL's refusal for the walk still being recorded.
const TRIM_STILL_RECORDING: &str = "TRIM_TAIL waits for your walk to end.";
/// TRIM_TAIL's refusal for a walk DATA_HAVEN pulled from another device: that
/// device owns the walk, and its next save would bring the long one back.
const TRIM_ELSEWHERE: &str = "Trim a walk from another device on that device.";

/// TRIM_TAIL's checks before reading the walk: not the walk being recorded,
/// not one another device recorded. Gives the walk being recorded, if any.
async fn trim_allowed(app: &tauri::AppHandle, id: i64) -> Result<Option<i64>, String> {
    let active = crate::bluetooth::ORCHESTRATOR
        .lock()
        .await
        .session
        .active_session_id;
    if active == Some(id) {
        return Err(TRIM_STILL_RECORDING.to_string());
    }
    let app_c = app.clone();
    let pulled = crate::util::blocking(move || {
        with_conn(&app_c, |conn| {
            conn.query_row(
                "SELECT source_device_id IS NOT NULL FROM sessions WHERE id = ?1",
                params![id],
                |r| r.get::<_, bool>(0),
            )
            .or(Ok(false))
        })
    })
    .await?;
    if pulled {
        return Err(TRIM_ELSEWHERE.to_string());
    }
    Ok(active)
}

/// TRIM_TAIL's plan for walk `id` cut at `at_ms` (snapped to a sample), for
/// the confirm text. Changes nothing.
#[tauri::command]
pub async fn trim_session_plan(
    app: tauri::AppHandle,
    id: i64,
    at_ms: i64,
) -> Result<neon_core::trim_tail::TrimPlan, String> {
    trim_allowed(&app, id).await?;
    crate::util::blocking(move || {
        with_conn(&app, |conn| neon_core::trim_tail::plan_for(conn, id, at_ms))?
            .map_err(|r| r.sentence().to_string())
    })
    .await
}

/// TRIM_TAIL: cut walk `id` at `at_ms` (snapped to a sample), then refresh
/// every cached total that sums saved walks, as a delete does.
#[tauri::command]
pub async fn trim_session(
    app: tauri::AppHandle,
    id: i64,
    at_ms: i64,
) -> Result<neon_core::trim_tail::TrimPlan, String> {
    let active = trim_allowed(&app, id).await?;
    let now = crate::util::now_ms();
    let app_c = app.clone();
    let done = crate::util::blocking(move || {
        with_conn(&app_c, |conn| {
            neon_core::trim_tail::trim_session(conn, id, at_ms, now)
        })?
        .map_err(|r| r.sentence().to_string())
    })
    .await?;
    if done.queued {
        crate::data_haven::backup::wake();
    }
    log::info!(
        "TRIM_TAIL: session {} cut to {} · {:.2} km",
        id,
        crate::util::format_duration(done.plan.keep_s),
        done.plan.keep_m / 1000.0
    );
    crate::util::blocking(move || {
        // DAILY_TOTAL's saved base leaves out the walk being recorded, which
        // the snapshot adds itself.
        crate::snapshot::refresh_daily_base(&app, active);
        crate::snapshot::refresh_after_session_edit(&app);
        Ok::<(), String>(())
    })
    .await?;
    Ok(done.plan)
}

/// The key/value tables the generic settings commands may touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KvTable {
    Settings,
    AutomationState,
}

impl KvTable {
    fn parse(table: &str) -> Result<Self, String> {
        match table {
            "settings" => Ok(Self::Settings),
            "automation_state" => Ok(Self::AutomationState),
            _ => Err("Invalid table".to_string()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Settings => "settings",
            Self::AutomationState => "automation_state",
        }
    }
}

/// The table a window asked for, refusing the secrets kept in `settings`
/// (they live in Credential Manager and never reach JS).
fn kv_table_for(table: &str, key: &str) -> Result<KvTable, String> {
    if table == KvTable::Settings.name() && crate::secrets::is_protected_key(key) {
        return Err("Protected setting".to_string());
    }
    KvTable::parse(table)
}

#[tauri::command]
pub async fn get_db_setting(
    app: tauri::AppHandle,
    table: String,
    key: String,
) -> Result<Option<String>, String> {
    let table = kv_table_for(&table, &key)?;
    let query = format!("SELECT value FROM {} WHERE key = ?1", table.name());
    with_conn(&app, |conn| {
        Ok(conn
            .query_row(&query, params![key], |row| row.get::<_, String>(0))
            .ok())
    })
}

#[tauri::command]
pub async fn set_db_setting(
    app: tauri::AppHandle,
    table: String,
    key: String,
    value: String,
) -> Result<(), String> {
    let table = kv_table_for(&table, &key)?;
    let query = format!(
        "INSERT OR REPLACE INTO {} (key, value) VALUES (?1, ?2)",
        table.name()
    );
    with_conn(&app, |conn| {
        conn.execute(&query, params![key, value]).map(|_| ())
    })?;
    // The connection lock is released: the hook below reads settings back.
    if table == KvTable::Settings {
        crate::snapshot::on_setting_written(&app, &key);
        synced_setting_changed(&key);
    }
    Ok(())
}

/// (start_time ms, distance_meters, duration_seconds, calories) of every session
/// started at or after `since_ms`, optionally skipping one (the live session,
/// whose row is still partial). For the weekly summary.
pub fn session_rows_since(
    app: &tauri::AppHandle,
    since_ms: i64,
    exclude_id: Option<i64>,
) -> Result<Vec<crate::snapshot::weekly::SessionRow>, String> {
    with_conn(app, |conn| {
        let mut stmt = conn.prepare(
            "SELECT start_time, COALESCE(distance_meters, 0), COALESCE(duration_seconds, 0),
                    COALESCE(calories, 0), end_time, source_device_id IS NOT NULL
             FROM sessions
             WHERE start_time >= ?1 AND (?2 IS NULL OR id != ?2)",
        )?;
        let rows = stmt.query_map(params![since_ms, exclude_id], |row| {
            Ok(crate::snapshot::weekly::SessionRow {
                start_ms: row.get(0)?,
                distance_m: row.get(1)?,
                duration_s: row.get(2)?,
                calories: row.get(3)?,
                end_ms: row.get(4)?,
                pulled: row.get(5)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kv_tables_are_whitelisted_and_secrets_refused() {
        assert_eq!(kv_table_for("settings", "maxSpeed"), Ok(KvTable::Settings));
        assert_eq!(
            kv_table_for("automation_state", "x"),
            Ok(KvTable::AutomationState)
        );
        assert_eq!(
            kv_table_for("sessions", "x"),
            Err("Invalid table".to_string())
        );
        assert_eq!(
            kv_table_for("settings", "stravaAuth"),
            Err("Protected setting".to_string())
        );
        // Only the settings table holds secrets.
        assert_eq!(
            kv_table_for("automation_state", "stravaAuth"),
            Ok(KvTable::AutomationState)
        );
        for t in [KvTable::Settings, KvTable::AutomationState] {
            assert_eq!(KvTable::parse(t.name()), Ok(t));
        }
    }
}

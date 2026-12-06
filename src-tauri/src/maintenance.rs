//! Belt maintenance reminder: the cache and the setters. The pure maths and
//! the settings' rules are neon-core's `maintenance` (shared with the phone,
//! #561).
//!
//! Like the daily distance, the saved-sessions part of the total is cached and
//! refreshed off-thread (startup, session change, settings change, once a
//! minute); the snapshot only adds the live session on top. The total counts
//! every walk here, the ones pulled from other devices too: one belt, one
//! service date (`beltServiceAtMs` in the synced profile).
//!
//! This file is declared from `snapshot.rs` (`#[path]`), not `lib.rs`.

pub use neon_core::maintenance::*;

use crate::persistence;
use crate::util::now_ms;
use std::sync::Mutex;
use tauri::AppHandle;

// Cached state.

struct State {
    cfg: Config,
    /// Saved distance since the last service, excluding the live session.
    base_m: f64,
    /// Saved belt seconds since then, excluding the live session.
    base_s: i64,
    /// The live session started after the last service, so its distance counts.
    live_counts: bool,
    /// Live session id at the last refresh.
    active_id: Option<i64>,
}

static STATE: Mutex<State> = Mutex::new(State {
    cfg: Config {
        last_service_ms: 0,
        interval_km: DEFAULT_INTERVAL_KM,
        interval_days: DEFAULT_INTERVAL_DAYS,
        basis: MaintenanceBasis::Distance,
        interval_hours: DEFAULT_INTERVAL_HOURS,
    },
    base_m: 0.0,
    base_s: 0,
    live_counts: false,
    active_id: None,
});

fn lock() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn load_config(app: &AppHandle) -> Config {
    let now = now_ms();
    let read = |k: &str| persistence::read_setting(app, k);
    let (cfg, first_run) = config_from_raw(
        read(KEY_LAST_SERVICE_MS).as_deref(),
        read(KEY_INTERVAL_KM).as_deref(),
        read(KEY_INTERVAL_DAYS).as_deref(),
        read(KEY_BASIS).as_deref(),
        read(KEY_INTERVAL_HOURS).as_deref(),
        now,
    );
    if first_run {
        write(app, KEY_LAST_SERVICE_MS, &cfg.last_service_ms.to_string());
    }
    cfg
}

fn write(app: &AppHandle, key: &str, value: &str) {
    if let Err(e) = persistence::write_setting(app, key, value) {
        log::warn!("Failed to persist {}: {}", key, e);
    }
}

/// Load the settings and the saved distance. Blocking; call once after the DB
/// is initialised.
pub fn init(app: &AppHandle) {
    let cfg = load_config(app);
    lock().cfg = cfg;
    refresh(app, None);
}

/// Re-read the saved distance and belt time since the last service from SQLite,
/// skipping the live session `active_id` (the snapshot adds it). Blocking;
/// never called per snapshot tick.
pub fn refresh(app: &AppHandle, active_id: Option<i64>) {
    let since = lock().cfg.last_service_ms;
    let (base, base_s) = persistence::usage_since(app, since, active_id);
    let live_counts = match active_id {
        Some(id) => persistence::session_start_ms(app, id).is_none_or(|s| s >= since),
        None => false,
    };
    let mut st = lock();
    st.base_m = base;
    st.base_s = base_s;
    st.live_counts = live_counts;
    st.active_id = active_id;
}

/// The settings table changed behind our back: reload and refresh.
pub fn reload(app: &AppHandle) {
    let cfg = load_config(app);
    let active = {
        let mut st = lock();
        st.cfg = cfg;
        st.active_id
    };
    refresh(app, active);
}

/// Snapshot from the cache plus the live session's distance and belt seconds
/// (0 when no session is open). No I/O.
pub fn snapshot(live_m: f64, live_s: i64) -> MaintenanceSnapshot {
    let st = lock();
    let (live_m, live_s) = if st.live_counts {
        (live_m, live_s)
    } else {
        (0.0, 0)
    };
    compute(&st.cfg, st.base_m, st.base_s, live_m, live_s, now_ms())
}

fn set_last_service_unchecked(app: &AppHandle, at_ms: i64) {
    write(app, KEY_LAST_SERVICE_MS, &at_ms.to_string());
    lock().cfg.last_service_ms = at_ms;
    let active = lock().active_id;
    refresh(app, active);
}

/// Blocking (SQLite).
pub fn mark_serviced(app: &AppHandle) -> Result<(), String> {
    set_last_service_unchecked(app, now_ms());
    Ok(())
}

/// Blocking (SQLite).
pub fn set_last_service(app: &AppHandle, at_ms: i64) -> Result<(), String> {
    let at = validate_last_service(at_ms, now_ms())?;
    set_last_service_unchecked(app, at);
    Ok(())
}

/// Blocking (SQLite).
pub fn set_intervals(app: &AppHandle, km: f32, days: u32) -> Result<(), String> {
    let (km, days) = validate_intervals(km, days)?;
    write(app, KEY_INTERVAL_KM, &km.to_string());
    write(app, KEY_INTERVAL_DAYS, &days.to_string());
    let mut st = lock();
    st.cfg.interval_km = km;
    st.cfg.interval_days = days;
    Ok(())
}

/// Choose what the usage interval counts, and the hours interval. Blocking (SQLite).
pub fn set_basis(app: &AppHandle, basis: MaintenanceBasis, hours: f32) -> Result<(), String> {
    let hours = validate_interval_hours(hours)?;
    write(app, KEY_BASIS, basis.as_str());
    write(app, KEY_INTERVAL_HOURS, &hours.to_string());
    let mut st = lock();
    st.cfg.basis = basis;
    st.cfg.interval_hours = hours;
    Ok(())
}

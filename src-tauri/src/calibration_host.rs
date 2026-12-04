//! GROUND_TRUTH's desktop half: calibration (runs, taps, DECK_GAIT, the
//! guided walk, START FRESH) is neon-core's `calibration`, re-exported here.
//! This saves through the app's database (`persistence::AppDb`) and runs
//! DECK_GAIT's save off the async runtime.

pub use neon_core::calibration::*;

use crate::engine::OrchestratorState;
use crate::persistence::AppDb;
use neon_core::protocol::CalibrationPoint;
use tauri::AppHandle;

/// ADD_SPEED, checked against the treadmill's `min_kmh..=max_kmh`.
pub fn add_target(app: &AppHandle, kmh: f32, min_kmh: f32, max_kmh: f32) -> Result<(), String> {
    neon_core::calibration::add_target(&AppDb(app), kmh, min_kmh, max_kmh)
}

/// Remove one speed; `point_speeds` are the saved points' speeds.
pub fn remove_target(app: &AppHandle, kmh: f32, point_speeds: &[f32]) -> Result<(), String> {
    neon_core::calibration::remove_target(&AppDb(app), kmh, point_speeds)
}

/// SKIP on "Calibrate this treadmill" for the treadmill in use.
pub fn skip_offer(app: &AppHandle) -> Result<(), String> {
    neon_core::calibration::skip_offer(&AppDb(app))
}

/// BELT_LOOP: the length of this treadmill's belt loop, kept for it.
pub fn set_belt(app: &AppHandle, cm: f32) -> Result<(), String> {
    neon_core::calibration::set_belt(&AppDb(app), cm)
}

/// Read the stored target list. Call once after the database is initialised.
pub fn init(app: &AppHandle) {
    neon_core::calibration::init(&AppDb(app))
}

/// A walk ended: learn from it, then save the walks and any new points off
/// the async runtime.
pub fn learn_after_walk(app: &AppHandle, state: &mut OrchestratorState, walk: &[WalkCadence]) {
    let Some(learned) = neon_core::calibration::learn_after_walk(state, walk) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || save_learned(&AppDb(&app), learned));
}

/// Keep `points` as the saved calibration points, after Rust changed them.
/// Run off the async runtime: it writes the database.
pub fn persist_points(app: &AppHandle, points: &[CalibrationPoint]) {
    neon_core::calibration::persist_points(&AppDb(app), points)
}

/// Write a START FRESH save to the database. Run off the async runtime.
pub fn persist_fresh(app: &AppHandle, save: &FreshSave) -> Result<(), String> {
    neon_core::calibration::persist_fresh(&AppDb(app), save)
}

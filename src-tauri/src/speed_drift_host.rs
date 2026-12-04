//! Speed drift's desktop half: its settings saved through the app's database.
//! The machine and its tests are neon-core's `speed_drift`, re-exported here.

pub use neon_core::speed_drift::*;

use crate::persistence::AppDb;
use tauri::AppHandle;

/// Load the settings. Blocking; call once after the DB is initialised.
pub fn init(app: &AppHandle) {
    neon_core::speed_drift::init(&AppDb(app))
}

/// Save the settings. The engine picks them up on its next second.
pub fn set_config(
    app: &AppHandle,
    enabled: bool,
    low_kmh: f32,
    high_kmh: f32,
    every_minutes: u32,
) -> Result<(), String> {
    neon_core::speed_drift::set_config(&AppDb(app), enabled, low_kmh, high_kmh, every_minutes)
}

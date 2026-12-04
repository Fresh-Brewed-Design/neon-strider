//! Typing by speed's desktop half: the switch and table read through the
//! app's database. The table and its tests are neon-core's `typing_speed`,
//! re-exported here.

pub use neon_core::typing_speed::*;

use crate::persistence::AppDb;
use tauri::AppHandle;

/// Load the switch and, when on, the table. Blocking; call once after the DB
/// is initialised.
pub fn init(app: &AppHandle) {
    neon_core::typing_speed::init(&AppDb(app))
}

/// The Labs switch, saved. On reads the table at once.
pub fn set_enabled(app: &AppHandle, on: bool) -> Result<(), String> {
    neon_core::typing_speed::set_enabled(&AppDb(app), on)
}

/// Re-read the table from the database. Blocking. Nothing while the switch is off.
pub fn refresh(app: &AppHandle) {
    neon_core::typing_speed::refresh(&AppDb(app))
}

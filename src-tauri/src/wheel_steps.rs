//! WHEEL_JOG (System -> Desk, on by default, #669): whether a mouse wheel
//! notch over the VELOCITY or TILT reading on the HUD and the Live page steps
//! the belt's target. The HUD sits on top of every window, so a scroll meant
//! for the window under it can land on a reading; switched off, the wheel does
//! nothing there and scrolls as it would anywhere else.
//!
//! Rust only keeps the switch; the windows read `snapshot.wheel_steps` and
//! leave the wheel alone while it is off. The + and - buttons and the
//! shortcuts work either way. It never touches the belt.
//!
//! This file is declared from `snapshot.rs` (`#[path]`), not `lib.rs`.

use crate::persistence::{self, SettingsStore};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::AppHandle;

/// Kept on this device only (`data_haven::keys::LOCAL`): the HUD is the
/// desk's, and so is what a stray scroll over it may do.
pub(crate) const KEY_ENABLED: &str = "wheel_steps_enabled";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct WheelStepsSnapshot {
    /// The mouse wheel over a speed or incline reading steps its target.
    pub enabled: bool,
}

/// On, as the app worked before the switch existed.
impl Default for WheelStepsSnapshot {
    fn default() -> Self {
        WheelStepsSnapshot { enabled: true }
    }
}

static ENABLED: Mutex<bool> = Mutex::new(true);

fn with<R>(f: impl FnOnce(&mut bool) -> R) -> R {
    f(&mut ENABLED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The saved switch: on when never set, so nothing changes for anyone who
/// had the wheel before.
fn load(store: &impl SettingsStore) -> bool {
    persistence::parse_setting(store.get(KEY_ENABLED).as_deref()).unwrap_or(true)
}

fn save(store: &impl SettingsStore, on: bool) -> Result<(), String> {
    store.put(KEY_ENABLED, &on.to_string())
}

/// Load the saved switch. Blocking; call once after the DB is initialised.
pub fn init(app: &AppHandle) {
    let on = load(&persistence::AppDb(app));
    with(|e| *e = on);
}

/// The switch, saved. Blocking (SQLite).
pub fn set_enabled(app: &AppHandle, on: bool) -> Result<(), String> {
    save(&persistence::AppDb(app), on)?;
    with(|e| *e = on);
    log::info!("Wheel steps {}", if on { "on" } else { "off" });
    Ok(())
}

/// For the snapshot. No I/O.
pub fn snapshot() -> WheelStepsSnapshot {
    WheelStepsSnapshot {
        enabled: with(|e| *e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neon_core::pocket::MemoryStore;

    #[test]
    fn the_wheel_works_when_never_set() {
        assert!(load(&MemoryStore::default()));
        assert!(WheelStepsSnapshot::default().enabled);
    }

    #[test]
    fn the_switch_saves_and_reads_back_after_a_restart() {
        let db = MemoryStore::default();
        save(&db, false).unwrap();
        assert_eq!(db.get(KEY_ENABLED).as_deref(), Some("false"));
        // A copy stands for the database the next start reads.
        assert!(!load(&db.copy()));
        save(&db, true).unwrap();
        assert!(load(&db.copy()));
    }

    #[test]
    fn a_value_that_is_not_a_switch_reads_as_on() {
        let db = MemoryStore::default();
        db.put(KEY_ENABLED, "maybe").unwrap();
        assert!(load(&db));
    }

    #[test]
    fn the_snapshot_follows_the_switch() {
        with(|e| *e = false);
        assert!(!snapshot().enabled);
        with(|e| *e = true);
        assert!(snapshot().enabled);
    }
}

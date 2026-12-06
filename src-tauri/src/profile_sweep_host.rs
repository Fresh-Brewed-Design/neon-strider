//! DECK_SWEEP's desktop half: dropping its old Labs switch. The behaviour and
//! its tests are neon-core's `profile_sweep`, re-exported here.

pub use neon_core::profile_sweep::*;

/// Delete the old Labs switch (`KEY_OLD_LABS`). Call once after the database
/// is initialised.
pub async fn init(app: &tauri::AppHandle) {
    let app_c = app.clone();
    if let Err(e) =
        crate::util::blocking(move || crate::persistence::delete_setting(&app_c, KEY_OLD_LABS))
            .await
    {
        log::warn!("Deck sweep: could not drop the old Labs switch: {}", e);
    }
}

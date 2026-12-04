//! Easy stop's desktop half: the switch loaded and saved through the app's
//! database. The behaviour and its tests are neon-core's `easy_stop`, re-exported here.

pub use neon_core::easy_stop::*;

/// Load the saved switch at startup (off when never set).
pub async fn init(app: &tauri::AppHandle) {
    let app_c = app.clone();
    let on = crate::util::blocking(move || {
        Ok::<_, String>(crate::persistence::parse_setting::<bool>(
            crate::persistence::read_setting(&app_c, KEY_ENABLED).as_deref(),
        ))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or(false);
    crate::bluetooth::ORCHESTRATOR
        .lock()
        .await
        .easy_stop_enabled = on;
}

/// The switch (System -> Treadmill), saved. Off during a ramp stops the belt
/// at once (the next tick, `track_easy_stop`): STOP was already pressed.
pub async fn set_enabled(app: &tauri::AppHandle, on: bool) -> Result<(), String> {
    let app_c = app.clone();
    crate::util::blocking(move || {
        crate::persistence::write_setting(&app_c, KEY_ENABLED, if on { "true" } else { "false" })
    })
    .await?;
    crate::bluetooth::ORCHESTRATOR
        .lock()
        .await
        .easy_stop_enabled = on;
    log::info!("Easy stop {}", if on { "on" } else { "off" });
    Ok(())
}

//! DECK_SWEEP's desktop half: the switch loaded and saved through the app's
//! database. The behaviour and its tests are neon-core's `profile_sweep`, re-exported here.

pub use neon_core::profile_sweep::*;

/// Read the Labs switch into the engine. Call once after the database is
/// initialised.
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
        .profile_sweep_enabled = on;
}

/// The Labs switch (System -> Diagnostics), saved. Off also ends a sweep.
pub async fn set_enabled(app: &tauri::AppHandle, on: bool) -> Result<(), String> {
    let app_c = app.clone();
    crate::util::blocking(move || {
        crate::persistence::write_setting(&app_c, KEY_ENABLED, if on { "true" } else { "false" })
    })
    .await?;
    let mut state = crate::bluetooth::ORCHESTRATOR.lock().await;
    state.profile_sweep_enabled = on;
    if !on {
        state.profile_sweep_stop();
    }
    log::info!("Deck sweep {}", if on { "on" } else { "off" });
    Ok(())
}

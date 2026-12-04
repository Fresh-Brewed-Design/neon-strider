//! The treadmill link's desktop half. The link state, its errors and the
//! start results are neon-core's `link`, re-exported here; this adds what
//! reads the PC (its idle time, the OS's words) or opens a window.

pub use neon_core::link::*;

use crate::util::now_ms;
use std::time::Duration;

/// Whether the PC has had input lately. Unknown counts as in use (stay fast).
fn pc_active() -> bool {
    let idle = crate::platform::input_idle_for()
        .or_else(|| crate::hooks::input_idle_ms(now_ms().max(0) as u64).map(Duration::from_millis));
    pc_active_from(idle)
}

/// The short human message for a raw error, in the OS's own words
/// (`platform::WORDS`: "Windows settings", "this Mac"). Pure.
pub fn describe(raw: &str) -> LinkError {
    let words = crate::platform::WORDS;
    describe_in(
        raw,
        &LinkWords {
            computer: words.computer,
            settings: words.settings,
            bluetooth_blocked: words.bluetooth_blocked,
        },
    )
}

/// The watchdog's try ended: how long to wait before the next one, from
/// whether the PC is in use now.
pub fn retry_finished(linked: bool) -> Duration {
    neon_core::link::retry_finished(linked, pc_active())
}

/// The watchdog waits here after a try (`neon_core::link::wait_for_retry`),
/// re-checking the PC's input each slice.
pub async fn wait_for_retry(delay: Duration) {
    neon_core::link::wait_for_retry(delay, pc_active).await
}

/// "Retry now": wake the watchdog so it tries immediately.
pub fn connect_now(app: &tauri::AppHandle) -> Result<(), String> {
    if crate::persistence::load_config(app)
        .last_device_id
        .is_none()
    {
        return Err("No treadmill is saved yet. Use Connect to pick one.".to_string());
    }
    reset_backoff();
    retry_soon();
    Ok(())
}

/// The HUD's link label with no treadmill saved: show the dashboard and have
/// it open the connect dialog (it follows `connection.connect_dialog_at_ms`).
pub fn open_connect_dialog(app: &tauri::AppHandle) {
    request_connect_dialog();
    crate::dashboard::show_dashboard(app, crate::dashboard::OpenFrom::HudConnect);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_closed_object_write_means_the_link_is_lost() {
        assert!(write_lost_link(crate::sim::CLOSED_WRITE));
        assert!(write_lost_link("The object has been closed."));
        assert!(!write_lost_link(
            r#"Error { code: HRESULT(0x800704C7), message: "The operation was canceled by the user." }"#
        ));
        assert!(!write_lost_link(&timed_out(
            "Write",
            std::time::Duration::from_secs(2)
        )));
        assert!(!write_lost_link("Simulated deck not linked"));
    }
}

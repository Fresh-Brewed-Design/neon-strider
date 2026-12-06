//! The desktop's traffic recorder: neon-core's [`Recorder`] (`neon_core::traffic`,
//! the line format and limits, shared with the phone) behind the hooks in
//! `bluetooth.rs`, writing into `<log dir>/traffic/`, plus POLL_TEST. While
//! off, the hooks cost one atomic load.

pub use neon_core::traffic::*;

use crate::engine::OrchestratorState;
use crate::programs::{Program, ProgramStep};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

// ---------------------------------------------------------------------------
// POLL_TEST: a program for a recording at a fast POLL_RATE
// ---------------------------------------------------------------------------

/// The name POLL_TEST saves under, once.
pub const POLL_TEST_NAME: &str = "POLL_TEST";
/// Its steps, km/h, a minute each: a start (easy start's ramp sends a target
/// every 2 s), two speed changes, a 0 km/h step the program pauses the belt
/// on, and a walking step that waits for GO, so GO is the resume. The end
/// gives the belt back as it was before the program (paused when it started
/// still) and DUMP stops it, as the sim scenario
/// `at_the_fastest_poll_rate_every_press_still_reaches_the_deck` does.
pub const POLL_TEST_KMH: [f32; 5] = [2.0, 3.0, 4.0, 0.0, 3.0];

/// POLL_TEST for a deck that runs `min_kmh` to `max_kmh`: a walking step's
/// speed held to that range and at or below STRIDE_FIT when it is set.
pub fn poll_test_program(min_kmh: f32, max_kmh: f32, stride_fit_kmh: Option<f32>) -> Program {
    let top = stride_fit_kmh
        .map_or(max_kmh, |fit| fit.min(max_kmh))
        .max(min_kmh);
    let steps = POLL_TEST_KMH
        .iter()
        .map(|&kmh| ProgramStep {
            duration_minutes: Some(1.0),
            speed_kmh: if kmh == 0.0 {
                0.0
            } else {
                kmh.clamp(min_kmh, top)
            },
            incline_pct: 0.0,
            zone: None,
            kind: None,
            pulse_end: None,
        })
        .collect();
    Program {
        id: 0,
        name: POLL_TEST_NAME.to_string(),
        steps,
        repeat_every_minutes: None,
        note: None,
    }
}

/// Save POLL_TEST into the program list (not yet to disk), unless a program
/// of that name is there already. Never starts it.
pub fn add_poll_test(state: &mut OrchestratorState) -> Result<(), String> {
    if state
        .programs
        .iter()
        .any(|p| p.name.trim().eq_ignore_ascii_case(POLL_TEST_NAME))
    {
        return Err(format!("{POLL_TEST_NAME} is already in Programs."));
    }
    let program = poll_test_program(
        state.min_physical_speed(),
        state.to_physical_speed(state.top_hw_speed()),
        state.stride_fit_kmh,
    );
    state.save_program(program)
}

// ---------------------------------------------------------------------------
// The app's one recorder
// ---------------------------------------------------------------------------

/// Mirrors `RECORDER.is_recording()`, so the BLE hooks skip the lock while off.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static RECORDER: Mutex<Option<Recorder>> = Mutex::new(None);

fn with_recorder<T>(f: impl FnOnce(&mut Recorder) -> T) -> T {
    let mut guard = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
    let recorder = guard.get_or_insert_with(Recorder::default);
    let out = f(recorder);
    ACTIVE.store(recorder.is_recording(), Ordering::Relaxed);
    out
}

/// Hook: a packet was written to the treadmill.
pub fn record_tx(kind: &str, bytes: &[u8]) {
    if ACTIVE.load(Ordering::Relaxed) {
        with_recorder(|r| r.record_tx(kind, bytes, Instant::now(), crate::util::now_ms()));
    }
}

/// Hook: a notification arrived from the treadmill.
pub fn record_rx(uuid: &uuid::Uuid, bytes: &[u8]) {
    if ACTIVE.load(Ordering::Relaxed) {
        let uuid = uuid.to_string();
        with_recorder(|r| r.record_rx(&uuid, bytes, Instant::now(), crate::util::now_ms()));
    }
}

/// Hook: POLL_RATE changed to `every_ms`; a running recording notes it.
pub fn record_poll_rate(every_ms: u32) {
    if ACTIVE.load(Ordering::Relaxed) {
        with_recorder(|r| r.record_poll_rate(every_ms, Instant::now(), crate::util::now_ms()));
    }
}

/// The traffic folder inside the app log dir.
pub fn folder(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    use tauri::Manager;
    app.path()
        .app_log_dir()
        .map(|d| d.join(FOLDER))
        .map_err(|e| format!("Could not find the log folder: {}", e))
}

/// Switch recording on (a new file) or off. `poll_ms` is the engine's poll
/// interval now, for the header. Blocking (creates the file).
pub fn set_recording(app: &tauri::AppHandle, on: bool, poll_ms: u32) -> Result<(), String> {
    let now = Instant::now();
    if !on {
        with_recorder(|r| r.stop(now, crate::util::now_ms(), StopReason::Stopped));
        return Ok(());
    }
    let dir = folder(app)?;
    let version = app.package_info().version.to_string();
    let path = with_recorder(|r| r.start(&dir, &version, poll_ms, now, chrono::Local::now()))?;
    log::info!("Traffic recording to {}", path.display());
    Ok(())
}

/// Show the traffic folder in the file manager.
pub fn open_folder(app: &tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = folder(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("Could not open {}: {}", dir.display(), e))
}

/// For the snapshot; also stops a recording that reached its time limit.
pub fn snapshot() -> TrafficSnapshot {
    if !ACTIVE.load(Ordering::Relaxed) {
        let guard = RECORDER.lock().unwrap_or_else(PoisonError::into_inner);
        return guard
            .as_ref()
            .map(|r| r.snapshot(Instant::now()))
            .unwrap_or_default();
    }
    with_recorder(|r| {
        let now = Instant::now();
        r.check_limits(now, crate::util::now_ms());
        r.snapshot(now)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_test_is_five_one_minute_steps_with_a_still_step_before_the_last() {
        let p = poll_test_program(0.6, 6.0, None);
        assert_eq!(p.name, "POLL_TEST");
        let kmh: Vec<f32> = p.steps.iter().map(|s| s.speed_kmh).collect();
        assert_eq!(kmh, vec![2.0, 3.0, 4.0, 0.0, 3.0]);
        assert!(p
            .steps
            .iter()
            .all(|s| s.duration_minutes == Some(1.0) && s.incline_pct == 0.0 && s.zone.is_none()));
        assert_eq!(p.repeat_every_minutes, None);
    }

    #[test]
    fn poll_test_keeps_to_the_deck_and_stride_fit() {
        let kmh = |p: Program| p.steps.iter().map(|s| s.speed_kmh).collect::<Vec<f32>>();
        assert_eq!(
            kmh(poll_test_program(1.0, 3.5, None)),
            vec![2.0, 3.0, 3.5, 0.0, 3.0]
        );
        assert_eq!(
            kmh(poll_test_program(2.5, 6.0, None)),
            vec![2.5, 3.0, 4.0, 0.0, 3.0]
        );
        assert_eq!(
            kmh(poll_test_program(0.6, 6.0, Some(2.8))),
            vec![2.0, 2.8, 2.8, 0.0, 2.8]
        );
        // A fit under the floor (never stored) still walks at the floor.
        assert_eq!(
            kmh(poll_test_program(1.0, 6.0, Some(0.5))),
            vec![1.0, 1.0, 1.0, 0.0, 1.0]
        );
    }

    #[test]
    fn poll_test_is_added_once_and_never_started() {
        let mut state = OrchestratorState::default();
        add_poll_test(&mut state).unwrap();
        let saved = state.programs.last().unwrap();
        assert_eq!(saved.name, POLL_TEST_NAME);
        assert_ne!(saved.id, 0);
        assert!(state.active_program().is_none());
        assert_eq!(
            add_poll_test(&mut state).unwrap_err(),
            "POLL_TEST is already in Programs."
        );
        let count = state.programs.len();
        state.programs.last_mut().unwrap().name = " poll_test ".into();
        assert!(add_poll_test(&mut state).is_err());
        assert_eq!(state.programs.len(), count);
    }
}

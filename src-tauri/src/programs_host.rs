//! Programs' desktop half: the program model, its runtime and its tests are
//! neon-core's `programs`, re-exported here; this loads and saves them through
//! the app's database and puts them in the orchestrator at startup.

pub use neon_core::programs::*;

use crate::bluetooth::ORCHESTRATOR;
use crate::persistence;
use std::time::Instant;

pub fn persist(app: &tauri::AppHandle, programs: &[Program], next_id: u32) -> Result<(), String> {
    let json = serde_json::to_string(programs).map_err(|e| e.to_string())?;
    persistence::write_setting(app, KEY_PROGRAMS, &json)?;
    persistence::write_setting(app, KEY_NEXT_ID, &next_id.to_string())
}

pub fn persist_last_run(app: &tauri::AppHandle, id: Option<u32>) -> Result<(), String> {
    let v = id.map(|i| i.to_string()).unwrap_or_default();
    persistence::write_setting(app, KEY_LAST_RUN, &v)
}

/// Load programs into the orchestrator at startup (after init_db).
pub async fn init(app: &tauri::AppHandle) {
    let stored = persistence::read_setting(app, KEY_PROGRAMS);
    let stored_next = persistence::read_setting(app, KEY_NEXT_ID);
    let loaded = initial_programs(stored.as_deref(), stored_next.as_deref());
    if loaded.seeded {
        if let Err(e) = persist(app, &loaded.programs, loaded.next_id) {
            log::error!("Failed to persist seeded programs: {}", e);
        }
    }
    let last_run = persistence::read_setting(app, KEY_LAST_RUN)
        .and_then(|s| s.trim().trim_matches('"').parse::<u32>().ok());

    let saved: Option<SavedRun> = persistence::read_setting(app, KEY_ACTIVE_RUN)
        .and_then(|s| serde_json::from_str::<Option<SavedRun>>(&s).ok())
        .flatten();

    let mut state = ORCHESTRATOR.lock().await;
    state.programs = loaded.programs;
    state.program_next_id = loaded.next_id;
    state.program_last_run_id = last_run;

    if let Some(saved) = saved {
        let now_ms = crate::util::now_ms();
        let now = state.now();
        match state.restore_run(&saved, now_ms, now) {
            Ok(()) => log::info!("Resumed program {} after restart", saved.program_id),
            Err(why) => log::info!("Not resuming program {}: {}", saved.program_id, why),
        }
    }
}

/// Save the running program when it changes shape, or every few seconds
/// while it runs; clear it once nothing is running. `last` remembers the
/// previous save.
pub fn persist_active_run(
    app: &tauri::AppHandle,
    current: Option<SavedRun>,
    last: &mut Option<(Option<SavedRun>, Instant)>,
) {
    if !active_run_save_due(last.as_ref(), current.as_ref()) {
        return;
    }
    let value = match &current {
        Some(run) => serde_json::to_string(run).unwrap_or_default(),
        None => "null".to_string(),
    };
    if let Err(e) = persistence::write_setting(app, KEY_ACTIVE_RUN, &value) {
        log::warn!("Could not save the running program: {}", e);
    }
    *last = Some((current, Instant::now()));
}

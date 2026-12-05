//! The engine's desktop half: the engine, its state and its tests are
//! neon-core's `engine`, re-exported here. This adds the session lifecycle's
//! writes (samples and session rows through the app's database, off the async
//! runtime) and the HUD's "session saved" toast.

pub use neon_core::engine::*;

use crate::persistence;
use neon_core::protocol::MachineStatus;
use std::time::Instant;

/// The database half of the connect decision, run without the belt lock
/// (blocking): the latest session if the deck's running workout can be it,
/// else a new row.
pub fn connect_session_row(app: &tauri::AppHandle, deck_time: u16) -> Result<ConnectRow, String> {
    let now_ms = crate::util::now_ms();
    let midnight_ms = persistence::local_midnight_ms(chrono::Local::now());
    let latest = persistence::get_latest_session(app)
        .filter(|s| resumable(s, deck_time, now_ms, midnight_ms));
    if let Some(id) = latest.as_ref().and_then(|s| s.id) {
        log::info!(
            "Connect: resuming session {} onto active deck (t={}s).",
            id,
            deck_time
        );
        // The heart rate so far, read once here; every later flush adds on.
        let heart_rate = persistence::db_heart_rate_totals(app, id).unwrap_or_else(|e| {
            log::warn!("Session {}: saved heart rate not read: {}", id, e);
            Default::default()
        });
        let cadence = persistence::db_cadence_totals(app, id).unwrap_or_else(|e| {
            log::warn!("Session {}: saved cadence not read: {}", id, e);
            Default::default()
        });
        return Ok(ConnectRow {
            id,
            latest,
            created: false,
            heart_rate,
            cadence,
        });
    }
    let id = persistence::db_create_session(app)?;
    log::info!(
        "Connect: active deck (t={}s), no prior session — new session {}.",
        deck_time,
        id
    );
    Ok(ConnectRow {
        id,
        latest,
        created: true,
        heart_rate: Default::default(),
        cadence: Default::default(),
    })
}

/// The session lifecycle's writes, on the orchestrator state. Called after
/// each telemetry frame (`bluetooth::listen_for_status`).
pub trait SessionLifecycle {
    /// After each telemetry frame: sample, checkpoint and close the session as
    /// the deck's state requires. Opening one writes a row, so the caller does
    /// that after letting go of the belt lock (`bluetooth::open_session_if_due`).
    fn manage_session_lifecycle(&mut self, app: &tauri::AppHandle);
    /// Write one sample, and the session row when a flush is due, off the
    /// async runtime.
    fn record_sample(&mut self, app: &tauri::AppHandle, now: Instant);
    /// Persist the active session and show "session saved" on the HUD.
    fn save_and_notify(&mut self, app: &tauri::AppHandle, reason: &str, end: bool);
}

impl SessionLifecycle for OrchestratorState {
    /// After each telemetry frame: sample, checkpoint and close the session as
    /// the deck's state requires. Opening one writes a row, so the caller does
    /// that after letting go of the belt lock (`bluetooth::open_session_if_due`).
    fn manage_session_lifecycle(&mut self, app: &tauri::AppHandle) {
        let now = self.now();

        if self.should_record_sample() {
            self.record_sample(app, now);
        }

        // A long pause saves the session but keeps it open: the deck holds its
        // clock across a pause, so a new session on resume would re-adopt the
        // deck's whole time and count it twice. Only a stop (which resets the
        // deck's clock) ends it.
        if self.last_status == MachineStatus::Paused {
            if self.session.active_session_id.is_some() {
                let started = *self.paused_since.get_or_insert(now);
                if !self.pause_saved && now.duration_since(started) >= PAUSE_SAVE_AFTER {
                    self.save_and_notify(app, "extended pause", false);
                    self.pause_saved = true;
                }
            }
        } else {
            self.paused_since = None;
            self.pause_saved = false;
        }

        if self.should_stop_session() {
            self.save_and_notify(app, "stopped", true);
        }
    }

    /// Write one sample, and the session row when a flush is due, off the
    /// async runtime.
    fn record_sample(&mut self, app: &tauri::AppHandle, now: Instant) {
        let Some(session_id) = self.session.active_session_id else {
            return;
        };
        if let Some(run) = &self.program {
            self.session.program_name = crate::programs::with_program_name(
                self.session.program_name.as_deref(),
                &run.program.name,
            );
            crate::programs::with_program_ran(
                &mut self.session.program_runs,
                run.program.id,
                &run.program.name,
            );
        }
        let sample = persistence::Sample {
            timestamp: None,
            speed: self.to_physical_speed(self.hardware_speed),
            // A calibrated grade: uploads, TCX altitude and the History plot
            // all read it as one.
            incline: self.incline_pct(self.hardware_incline),
            distance: self.session.distance_meters as f32,
            raw_distance: self.session.distance_meters as f32,
            steps: self.session.steps as f32,
            raw_steps: self.session.raw_steps as f32,
            estimated_steps: self.session.estimated_steps as f32,
            raw_speed: self.hardware_speed,
            // Read only: heart rate never feeds back into the belt.
            heart_rate: crate::heart_rate::current_bpm(),
            // Labs, typing by speed: a minute's count lands on the next sample.
            key_presses: self.typing_minute_done.take(),
            cadence: self.deck_cadence_spm(),
        };
        // Before the record below, as the sample is written before the flush.
        self.session.heart_rate.add(sample.heart_rate);
        self.session.cadence.add(sample.cadence);
        let flush = self
            .session
            .last_db_flush
            .is_none_or(|last| now.duration_since(last) >= SESSION_FLUSH_EVERY);
        let record = flush.then(|| self.session_record(session_id));
        if flush {
            self.session.last_db_flush = Some(now);
        }

        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = persistence::db_add_sample(&app, session_id, sample) {
                log::debug!("Sample not saved: {}", e);
            }
            if let Some(record) = record {
                if let Err(e) = persistence::db_update_session(&app, session_id, record) {
                    log::debug!("Session {} not updated: {}", session_id, e);
                }
            }
        });
    }

    /// Persist the active session and show "session saved" on the HUD. With
    /// `end` (a stop) the session is also closed, so the next walk starts a new
    /// one; without (a long pause) it stays open for the resume.
    fn save_and_notify(&mut self, app: &tauri::AppHandle, reason: &str, end: bool) {
        let Some(session_id) = self.session.active_session_id else {
            return;
        };
        let duration = crate::util::format_duration(self.session.duration_seconds);
        let km = self.session.distance_meters / 1000.0;
        log::info!(
            "Finalizing Session {} ({}) — {} · {:.2} km",
            session_id,
            reason,
            duration,
            km
        );

        let record = self.session_record(session_id);
        let app_c = app.clone();
        // A checkpoint keeps the session live, and the snapshot adds the live
        // distance itself, so it must stay out of the cached daily base.
        let exclude = if end { None } else { Some(session_id) };
        let cut = if end {
            self.session_cut
                .take()
                .filter(|c| c.session_id == session_id)
        } else {
            None
        };
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(e) = persistence::db_update_session(&app_c, session_id, record) {
                log::warn!("Session {} not saved: {}", session_id, e);
            }
            // After the save, in the same order, so the cut has the last word.
            let cut_totals = cut.and_then(|c| {
                match persistence::db_cut_session(&app_c, c.session_id, c.at_ms, c.empty_s) {
                    Ok(t) => t,
                    Err(e) => {
                        log::warn!("Session {} not cut: {}", session_id, e);
                        None
                    }
                }
            });
            // After the write, so the day's total includes what was just saved.
            crate::snapshot::refresh_daily_base(&app_c, exclude);
            if let Some(t) = cut_totals {
                log::info!(
                    "Session {} cut where the walk-away began: {} · {:.2} km",
                    session_id,
                    crate::util::format_duration(t.duration_s),
                    t.distance_m / 1000.0
                );
                crate::snapshot::refresh_after_session_edit(&app_c);
                crate::hud::toast(
                    &app_c,
                    serde_json::json!({
                        "type": "STATUS",
                        "message": session_saved_message(
                            t.duration_s,
                            t.distance_m,
                            crate::snapshot::daily_total_with_live(0.0),
                        ),
                        "isActionable": true,
                    }),
                );
            }
            // DATA_HAVEN: the walk as saved (and cut) joins the backup's
            // outbox; the upload runs on its own worker, never here.
            if end {
                crate::data_haven::backup::walk_saved(&app_c, session_id);
            }
        });

        if cut.is_none() {
            crate::hud::toast(
                app,
                serde_json::json!({
                    "type": "STATUS",
                    "message": session_saved_message(
                        self.session.duration_seconds,
                        self.session.distance_meters,
                        crate::snapshot::daily_total_with_live(self.session.distance_meters),
                    ),
                    "isActionable": true,
                }),
            );
        }

        if end {
            self.stop_session();
            // Let the Strava worker look soon (no-op unless auto-sync is on).
            crate::strava::notify_session_ended();
        }
    }
}

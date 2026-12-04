//! DATA_HAVEN's backup worker (#552): sends the outbox (`outbox.rs`) to
//! Firestore while the Labs switch is on and the account signed in.
//!
//! It runs on its own task, apart from the belt, the session save and
//! Strava: a save only adds a row (one small SQLite write in the save's own
//! background closure) and wakes the worker; every database read and write
//! here goes through `util::blocking`, and the HTTP calls are async. Nothing
//! waits on the cloud.
//!
//! A pass sends due rows one at a time. After a failure that every row would
//! hit (no network, no sign-in, no quota, Firestore down) the worker holds
//! until the failed row's retry time; a refusal of one walk only holds that
//! walk. BACK UP HISTORY's rows go at `outbox::HISTORY_MS_PER_WRITE`.

use super::outbox::{self, Counts};
use crate::cloud::{self, firestore};
use crate::persistence;
use crate::util::now_ms;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::AppHandle;

/// How often the worker looks without being woken. Retries and the
/// backfill's pace fall due by themselves; 30 s keeps either within half a
/// minute of its time, and a look with nothing due is one small query.
const TICK: Duration = Duration::from_secs(30);
/// The first look after startup, once the treadmill link (at once) and
/// Strava's first pass (20 s) are under way.
const FIRST_PASS_DELAY: Duration = Duration::from_secs(25);
/// Rows one pass sends before it lets the next pass take over, so a sign-out
/// or the switch going off is seen between batches.
const MAX_PER_PASS: usize = 20;

static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();
static STATE: Mutex<State> = Mutex::new(State::new());

struct State {
    uploading: bool,
    last_error: Option<String>,
    /// No sending before this (epoch ms): a failure every row would hit.
    hold_until_ms: i64,
    /// The next history row may go at this time (the backfill's pace).
    history_ready_ms: i64,
    /// Token refreshes failed in a row, for their own backoff.
    token_failures: u32,
    /// The last time anything reached the cloud, tombstones included.
    last_ok_ms: Option<i64>,
    counts: Counts,
}

impl State {
    const fn new() -> Self {
        Self {
            uploading: false,
            last_error: None,
            hold_until_ms: 0,
            history_ready_ms: 0,
            token_failures: 0,
            last_ok_ms: None,
            counts: Counts {
                waiting: 0,
                history_waiting: 0,
                history_total: 0,
                not_backed_up: 0,
                last_synced_ms: None,
            },
        }
    }
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The backup as the dashboard sees it (`snapshot.data_haven.backup`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DataHavenBackup {
    /// The last time a walk reached the cloud (epoch ms); none yet.
    #[ts(type = "number | null")]
    pub last_sync_ms: Option<i64>,
    /// New walks, edits and deletes waiting to upload.
    pub waiting: u32,
    /// An upload is under way.
    pub uploading: bool,
    /// The last failure, in Rust's words, until something uploads again.
    pub last_error: Option<String>,
    /// Saved walks only on this computer, which BACK UP HISTORY would send.
    pub not_backed_up: u32,
    /// BACK UP HISTORY's progress while its walks go up.
    pub history: Option<HistoryProgress>,
}

/// Older walks backed up so far of those BACK UP HISTORY queued.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct HistoryProgress {
    pub done: u32,
    pub total: u32,
}

fn status_of(s: &State) -> DataHavenBackup {
    let c = &s.counts;
    DataHavenBackup {
        last_sync_ms: match (c.last_synced_ms, s.last_ok_ms) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        },
        waiting: c.waiting,
        uploading: s.uploading,
        last_error: s.last_error.clone(),
        not_backed_up: c.not_backed_up,
        history: (c.history_waiting > 0).then(|| HistoryProgress {
            done: c.history_total.saturating_sub(c.history_waiting),
            total: c.history_total.max(c.history_waiting),
        }),
    }
}

pub fn snapshot() -> DataHavenBackup {
    status_of(&state())
}

/// Have the worker look now (a walk saved or deleted, a sign-in).
pub fn wake() {
    WAKE.notify_one();
}

async fn db<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
) -> Result<T, String> {
    let app = app.clone();
    crate::util::blocking(move || persistence::with_conn(&app, f)).await
}

async fn active_session() -> Option<i64> {
    crate::bluetooth::ORCHESTRATOR
        .lock()
        .await
        .session
        .active_session_id
}

async fn refresh_counts(app: &AppHandle, active: Option<i64>) {
    match db(app, move |c| outbox::counts(c, active)).await {
        Ok(counts) => state().counts = counts,
        Err(e) => log::warn!("DATA_HAVEN: could not count the backup: {}", e),
    }
}

/// A walk was saved at its end (the engine's save closure, already off the
/// async runtime). Blocking: one small write, then the worker is woken.
pub fn walk_saved(app: &AppHandle, session_id: i64) {
    if session_id <= 0 {
        return; // SIM_DECK: its walks stay in memory and never upload.
    }
    let active = super::backup_target().is_some();
    match persistence::with_conn(app, |c| outbox::walk_saved(c, session_id, active, now_ms())) {
        Ok(true) => wake(),
        Ok(false) => {}
        Err(e) => log::warn!("DATA_HAVEN: walk {} not queued: {}", session_id, e),
    }
}

/// BACK UP HISTORY: queue every saved walk the cloud doesn't have yet.
pub async fn back_up_history(app: &AppHandle) -> Result<(), String> {
    if super::backup_target().is_none() {
        return Err("Sign in to DATA_HAVEN first.".to_string());
    }
    let active = active_session().await;
    let added = db(app, move |c| outbox::queue_history(c, active, now_ms())).await?;
    log::info!("DATA_HAVEN: {} older walks queued for backup", added);
    refresh_counts(app, active).await;
    wake();
    Ok(())
}

/// One pass: send what is due, then refresh the counts.
async fn pass(app: &AppHandle) {
    state().uploading = false;
    let Some(target) = super::backup_target() else {
        return;
    };
    let active = active_session().await;
    refresh_counts(app, active).await;
    let now = now_ms();
    let (hold, history_ready) = {
        let s = state();
        (s.hold_until_ms, s.history_ready_ms)
    };
    if now < hold {
        return;
    }
    let history_open = now >= history_ready;
    match db(app, move |c| outbox::next_due(c, now, history_open)).await {
        Ok(Some(_)) => {}
        Ok(None) => return,
        Err(e) => {
            log::warn!("DATA_HAVEN: could not read the outbox: {}", e);
            return;
        }
    }

    let token = match super::id_token(app).await {
        Ok(t) => {
            state().token_failures = 0;
            t
        }
        Err(e) => {
            let mut s = state();
            s.token_failures = s.token_failures.saturating_add(1);
            s.hold_until_ms = now + outbox::backoff_ms(s.token_failures);
            s.last_error = Some(e);
            return;
        }
    };
    let uid = target.uid.clone();
    let device = match db(app, move |c| {
        if outbox::switch_account(c, &uid)? {
            log::info!("DATA_HAVEN: another account, so every walk counts as not backed up");
        }
        outbox::device_id(c)
    })
    .await
    {
        Ok(d) => d,
        Err(e) => {
            log::warn!("DATA_HAVEN: could not prepare the backup: {}", e);
            return;
        }
    };

    let client = cloud::http_client();
    let mut sent = 0;
    while sent < MAX_PER_PASS {
        // A sign-out, another account or the switch off since the pass began.
        if super::backup_target().as_ref() != Some(&target) {
            break;
        }
        let now = now_ms();
        let history_open = now >= state().history_ready_ms;
        let (t, d) = (target.clone(), device.clone());
        let next = db(app, move |c| {
            let Some(row) = outbox::next_due(c, now, history_open)? else {
                return Ok(None);
            };
            let prepared = outbox::prepare(c, &row, &t, &d, now)?;
            Ok(Some((row, prepared)))
        })
        .await;
        let (row, prepared) = match next {
            Ok(Some((row, Some(p)))) => (row, p),
            Ok(Some((_, None))) => continue, // the walk is gone; its row went
            Ok(None) => break,
            Err(e) => {
                log::warn!("DATA_HAVEN: could not read a walk for backup: {}", e);
                break;
            }
        };
        sent += 1;
        state().uploading = true;
        let result = firestore::send(&client, &target, &token, &prepared.commits).await;
        state().uploading = false;
        let now = now_ms();
        match result {
            Ok(writes) => {
                let (r, chunks) = (row.clone(), prepared.chunks_after);
                if let Err(e) = db(app, move |c| outbox::uploaded(c, &r, chunks, now)).await {
                    log::warn!("DATA_HAVEN: backed up, but not marked: {}", e);
                }
                let mut s = state();
                s.last_error = None;
                s.last_ok_ms = Some(now);
                if row.history {
                    s.history_ready_ms = now + outbox::history_pause_ms(writes);
                }
                log::info!("DATA_HAVEN: walk backed up ({} writes)", writes);
            }
            Err(e) => {
                let sentence = e.sentence();
                log::info!("DATA_HAVEN: backup failed: {}", sentence);
                if e == firestore::WriteError::Unauthenticated {
                    super::forget_id_token();
                }
                let (r, words) = (row.clone(), sentence.clone());
                let retry_at = db(app, move |c| outbox::failed(c, &r, &words, now))
                    .await
                    .unwrap_or(now + outbox::backoff_ms(1));
                let mut s = state();
                s.last_error = Some(sentence);
                if e.holds_queue() {
                    s.hold_until_ms = retry_at;
                    break;
                }
            }
        }
        refresh_counts(app, active).await;
    }
    refresh_counts(app, active).await;
    if sent == MAX_PER_PASS {
        wake(); // more may be due; the next pass carries on
    }
}

/// Start the worker: a pass every `TICK`, and at once when woken.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_PASS_DELAY).await;
        loop {
            // Its own task, so a panic in one pass cannot end the worker.
            let app_c = app.clone();
            let _ = tauri::async_runtime::spawn(async move { pass(&app_c).await }).await;
            tokio::select! {
                _ = tokio::time::sleep(TICK) => {}
                _ = WAKE.notified() => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_reads_from_the_counts() {
        let mut s = State::new();
        assert_eq!(status_of(&s), DataHavenBackup::default());
        s.counts = Counts {
            waiting: 2,
            history_waiting: 3,
            history_total: 10,
            not_backed_up: 0,
            last_synced_ms: Some(5),
        };
        s.last_ok_ms = Some(9);
        let st = status_of(&s);
        assert_eq!(st.history, Some(HistoryProgress { done: 7, total: 10 }));
        assert_eq!(st.last_sync_ms, Some(9), "a tombstone counts as a sync");
        assert_eq!(st.waiting, 2);
        s.counts.history_waiting = 0;
        assert_eq!(status_of(&s).history, None);
    }
}

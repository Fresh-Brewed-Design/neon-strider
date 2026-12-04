//! DATA_HAVEN's sync worker (#554, #553): reads what other devices changed
//! and brings this one level, while the Labs switch is on and the account
//! signed in. The backup worker (`backup.rs`) sends this device's walks; this
//! one pulls everyone's walks, device names, programs, treadmill profiles
//! and personal settings, and pushes the last three.
//!
//! It runs on its own task like the backup: database work goes through
//! `util::blocking`, HTTP is async, and the belt, the save and Strava never
//! wait on it. A pass runs at sign-in, `FIRST_PASS_DELAY` after startup,
//! every `INTERVAL`, and soon after a synced setting changes here.
//!
//! **Reads on the free plan.** Firebase's Spark plan allows 50,000 document
//! reads a day for the whole project. A query that finds nothing still costs
//! one read, so an idle pass costs 5 (devices, walks, programs, treadmills,
//! the profile): at one pass every 5 minutes that is 288 × 5 = 1,440 reads a
//! day, under 3 % of the plan. A walk from another device costs one read for
//! its totals and one per 10 minutes of samples (a chunk), so an hour's walk
//! is 7. `READS_PER_DAY` caps this device at half the plan, leaving the other
//! half for the phone and the other PCs; a first pull of a long history
//! that reaches it carries on the next day.

use super::{items, pull};
use crate::cloud::firestore::{self, Doc, ReadError, Target, Write};
use crate::cloud::{self};
use crate::persistence;
use crate::util::now_ms;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::AppHandle;

/// How often a pass runs without being woken. Another device's walk shows
/// here within 5 minutes, and idle passes stay under 3 % of the free plan's
/// reads (the module comment has the sum).
const INTERVAL: Duration = Duration::from_secs(5 * 60);
/// The first pass after startup: after the backup worker's first look (25 s),
/// so a walk saved on the last run goes up before the pull reads it back.
const FIRST_PASS_DELAY: Duration = Duration::from_secs(40);
/// A pass that filled a page runs again this soon, so a first pull of a
/// long history doesn't take a day of 5-minute passes.
const NEXT_PAGE_DELAY: Duration = Duration::from_secs(60);
/// A local change of a synced setting waits this long before its pass, so a
/// slider dragged across its range goes up once.
const LOCAL_CHANGE_DELAY: Duration = Duration::from_secs(5);
/// Walks read per query. 100 keeps a page's reply small (a session document
/// is under 1 KB) and a pass short.
const PAGE: u32 = 100;
/// Pages one pass reads before it yields to the next pass.
const MAX_PAGES: u32 = 5;
/// Device clocks are NTP-synced to within seconds; a query re-reads the last
/// 10 minutes before its cursor, so a document written by a device whose
/// clock runs up to 10 minutes behind is still found. It costs a re-read of
/// what changed in those 10 minutes, usually nothing.
const CLOCK_SLACK_MS: i64 = 10 * 60 * 1000;
/// The most document reads this device spends in a local day: half of the
/// free plan's 50,000, so the other devices keep the rest.
const READS_PER_DAY: u32 = 25_000;

static WAKE: tokio::sync::Notify = tokio::sync::Notify::const_new();
static STATE: Mutex<State> = Mutex::new(State::new());

struct State {
    syncing: bool,
    last_ok_ms: Option<i64>,
    last_error: Option<String>,
    /// Bumped when a pull changed the walks here (History reloads).
    walks_rev: u32,
    pulled_walks: u32,
    conflict: Option<String>,
    /// Reads spent today: the local day (days since 1970) and the count.
    reads: (i64, u32),
    /// The last walks page was full: the next query skips the clock slack,
    /// or it could read the same page for ever.
    page_full: bool,
}

impl State {
    const fn new() -> Self {
        Self {
            syncing: false,
            last_ok_ms: None,
            last_error: None,
            walks_rev: 0,
            pulled_walks: 0,
            conflict: None,
            reads: (0, 0),
            page_full: false,
        }
    }
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sync as the dashboard sees it (`snapshot.data_haven.sync`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DataHavenSync {
    /// The last pass that finished (epoch ms); none yet.
    #[ts(type = "number | null")]
    pub last_sync_ms: Option<i64>,
    /// A pass is under way.
    pub syncing: bool,
    /// The last failure, in Rust's words, until a pass finishes.
    pub last_error: Option<String>,
    /// Changes whenever a pull added, changed or deleted walks here.
    pub walks_rev: u32,
    /// Walks recorded on other devices, kept here.
    pub pulled_walks: u32,
    /// The last time last-writer-wins kept another device's copy over a
    /// change made here, in Rust's words.
    pub conflict: Option<String>,
}

pub fn snapshot() -> DataHavenSync {
    let s = state();
    DataHavenSync {
        last_sync_ms: s.last_ok_ms,
        syncing: s.syncing,
        last_error: s.last_error.clone(),
        walks_rev: s.walks_rev,
        pulled_walks: s.pulled_walks,
        conflict: s.conflict.clone(),
    }
}

/// Have the worker run a pass now (a sign-in, the switch on).
pub fn wake() {
    WAKE.notify_one();
}

/// A synced setting, program or treadmill changed here: a pass soon.
pub fn local_change() {
    if super::backup_target().is_none() {
        return;
    }
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(LOCAL_CHANGE_DELAY).await;
        wake();
    });
}

/// Note a conflict the newer cloud copy won (shown until the next one).
pub(crate) fn note_conflict(sentence: String) {
    log::info!("DATA_HAVEN: {}", sentence);
    state().conflict = Some(sentence);
}

/// Reads left today; spends `n` from them.
fn spend(n: u32) -> bool {
    let day = now_ms().div_euclid(86_400_000);
    let mut s = state();
    if s.reads.0 != day {
        s.reads = (day, 0);
    }
    if s.reads.1 >= READS_PER_DAY {
        return false;
    }
    s.reads.1 = s.reads.1.saturating_add(n.max(1));
    true
}

const OVER_BUDGET: &str =
    "DATA_HAVEN used its share of today's free reads, so sync goes on tomorrow.";

pub(crate) async fn db<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
) -> Result<T, String> {
    let app = app.clone();
    crate::util::blocking(move || persistence::with_conn(&app, f)).await
}

/// A read for one pass: the target, the token and the HTTP client.
pub(crate) struct Reader<'a> {
    pub app: &'a AppHandle,
    pub client: &'a reqwest::Client,
    pub target: &'a Target,
    pub token: &'a str,
}

impl Reader<'_> {
    /// The documents of `collection` changed after `after_ms`.
    pub async fn changed(&self, collection: &str, after_ms: i64) -> Result<Vec<Doc>, String> {
        if !spend(1) {
            return Err(OVER_BUDGET.to_string());
        }
        let docs = firestore::query(
            self.client,
            self.target,
            self.token,
            &firestore::changed_since(collection, after_ms, PAGE),
        )
        .await
        .map_err(|e| self.failed(e))?;
        spend(docs.len().saturating_sub(1) as u32);
        Ok(docs)
    }

    /// One document; `None` when it doesn't exist.
    pub async fn get(&self, name: &str) -> Result<Option<Doc>, String> {
        if !spend(1) {
            return Err(OVER_BUDGET.to_string());
        }
        let (status, body) = firestore::get_doc(self.client, &Target::doc_url(name), self.token)
            .await
            .map_err(|e| self.failed(e))?;
        firestore::parse_get(status, &body).map_err(|e| self.failed(e))
    }

    /// Send writes in one commit.
    pub async fn commit(&self, writes: Vec<Write>) -> Result<(), String> {
        if writes.is_empty() {
            return Ok(());
        }
        firestore::send(self.client, self.target, self.token, &[writes])
            .await
            .map(|_| ())
            .map_err(|e| {
                if e == firestore::WriteError::Unauthenticated {
                    super::forget_id_token();
                }
                e.sentence()
            })
    }

    fn failed(&self, e: ReadError) -> String {
        if e == ReadError::Unauthenticated {
            super::forget_id_token();
        }
        e.sentence()
    }
}

/// Push this device's name when it changed (or the account did).
async fn push_device(r: &Reader<'_>, device_id: &str) -> Result<(), String> {
    const KEY_PUSHED: &str = "data_haven_device_pushed";
    let name = super::device_name();
    let mark = format!("{}\n{}", r.target.uid, name);
    let pushed = persistence::read_setting(r.app, KEY_PUSHED);
    if pushed.as_deref() == Some(mark.as_str()) {
        return Ok(());
    }
    let fields = firestore::device_fields(&r.target.uid, &name, now_ms());
    r.commit(vec![firestore::set_owned(
        r.target.doc_name("devices", device_id),
        fields,
    )])
    .await?;
    persistence::write_setting(r.app, KEY_PUSHED, &mark)
}

/// Pull the device names changed since the last pass.
async fn pull_devices(r: &Reader<'_>) -> Result<(), String> {
    let uid = r.target.uid.clone();
    let after = db(r.app, move |c| {
        pull::cursor(c, pull::KEY_DEVICES_CURSOR, &uid)
    })
    .await?;
    let docs = r
        .changed("devices", (after - CLOCK_SLACK_MS).max(0))
        .await?;
    let uid = r.target.uid.clone();
    db(r.app, move |c| {
        let mut newest = after;
        for d in &docs {
            if let Some(name) = d.text("name") {
                pull::store_device(c, &d.id, name, d.updated_ms())?;
            }
            newest = newest.max(d.updated_ms());
        }
        pull::set_cursor(c, pull::KEY_DEVICES_CURSOR, &uid, newest)
    })
    .await
}

/// Pull the walks changed since the last pass. True when walks here changed.
async fn pull_walks(r: &Reader<'_>, device_id: &str) -> Result<bool, String> {
    let mut changed = false;
    for _ in 0..MAX_PAGES {
        let uid = r.target.uid.clone();
        let cursor = db(r.app, move |c| {
            pull::cursor(c, pull::KEY_WALKS_CURSOR, &uid)
        })
        .await?;
        let slack = if state().page_full { 0 } else { CLOCK_SLACK_MS };
        let docs = r.changed("sessions", (cursor - slack).max(0)).await?;
        let full = docs.len() as u32 >= PAGE;
        state().page_full = full;
        let active = active_session().await;
        let mut newest = cursor;
        for doc in &docs {
            if let Some(w) = firestore::walk_from_doc(doc) {
                changed |= apply_walk(r, &w, device_id, active).await?;
            }
            newest = newest.max(doc.updated_ms());
            let (uid, at) = (r.target.uid.clone(), newest);
            db(r.app, move |c| {
                pull::set_cursor(c, pull::KEY_WALKS_CURSOR, &uid, at)
            })
            .await?;
        }
        if !full {
            break;
        }
    }
    Ok(changed)
}

/// One walk from the cloud. True when it changed the walks here.
async fn apply_walk(
    r: &Reader<'_>,
    w: &firestore::CloudWalk,
    device_id: &str,
    active: Option<i64>,
) -> Result<bool, String> {
    let (wc, dc) = (w.clone(), device_id.to_string());
    let plan = db(r.app, move |c| pull::plan_walk(c, &wc, &dc, active)).await?;
    match plan {
        pull::Plan::Skip => Ok(false),
        pull::Plan::Update(id) => {
            let wc = w.clone();
            db(r.app, move |c| pull::update_walk(c, id, &wc)).await?;
            Ok(true)
        }
        pull::Plan::Delete(id) => {
            db(r.app, move |c| pull::delete_walk(c, id)).await?;
            log::info!("DATA_HAVEN: a walk deleted on another device went here too");
            Ok(true)
        }
        pull::Plan::Fetch { replace } => {
            let url = r.target.chunks_url(&w.cloud_id);
            let (status, body) = firestore::get_doc(r.client, &url, r.token)
                .await
                .map_err(|e| r.failed(e))?;
            let chunks = firestore::parse_list(status, &body).map_err(|e| r.failed(e))?;
            spend(chunks.len() as u32);
            let samples = firestore::samples_from_chunks(&chunks);
            let (wc, count) = (w.clone(), chunks.len() as u32);
            db(r.app, move |c| {
                pull::store_walk(c, &wc, &samples, count, replace, now_ms())
            })
            .await?;
            log::info!("DATA_HAVEN: a walk from another device arrived");
            Ok(true)
        }
    }
}

async fn active_session() -> Option<i64> {
    crate::bluetooth::ORCHESTRATOR
        .lock()
        .await
        .session
        .active_session_id
}

/// The totals that sum saved walks, read again after a pull changed them.
fn refresh_totals(app: &AppHandle, active: Option<i64>) {
    crate::snapshot::refresh_daily_base(app, active);
    crate::snapshot::weekly::refresh(app, active);
    crate::snapshot::desk_sync::refresh(app, active);
}

/// One pass. `Err` carries the sentence to show.
async fn run(app: &AppHandle) -> Result<bool, String> {
    let Some(target) = super::backup_target() else {
        return Ok(false);
    };
    let token = super::id_token(app).await?;
    let device_id = db(app, |c| super::outbox::device_id(c)).await?;
    let client = cloud::http_client();
    let r = Reader {
        app,
        client: &client,
        target: &target,
        token: &token,
    };
    push_device(&r, &device_id).await?;
    pull_devices(&r).await?;
    let changed = pull_walks(&r, &device_id).await?;
    if changed {
        let active = active_session().await;
        let app_c = app.clone();
        crate::util::blocking(move || {
            refresh_totals(&app_c, active);
            Ok(())
        })
        .await?;
    }
    items::sync(&r).await?;
    Ok(changed)
}

async fn pass(app: &AppHandle) {
    if super::backup_target().is_none() {
        return;
    }
    state().syncing = true;
    let result = run(app).await;
    let pulled = db(app, |c| pull::pulled_count(c)).await.unwrap_or(0);
    let mut s = state();
    s.syncing = false;
    s.pulled_walks = pulled;
    match result {
        Ok(changed) => {
            s.last_ok_ms = Some(now_ms());
            s.last_error = None;
            if changed {
                s.walks_rev = s.walks_rev.wrapping_add(1);
            }
        }
        Err(e) => {
            log::info!("DATA_HAVEN: sync failed: {}", e);
            s.last_error = Some(e);
        }
    }
}

/// Start the worker.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_PASS_DELAY).await;
        loop {
            let app_c = app.clone();
            let _ = tauri::async_runtime::spawn(async move { pass(&app_c).await }).await;
            let wait = if state().page_full {
                NEXT_PAGE_DELAY
            } else {
                INTERVAL
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = WAKE.notified() => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_read_budget_stops_at_half_the_free_plan() {
        // Idle passes: 5 queries every 5 minutes for a day.
        const { assert!(288 * 5 < READS_PER_DAY / 10) };
        const { assert!(READS_PER_DAY == 50_000 / 2) };
        let mut s = state();
        s.reads = (now_ms().div_euclid(86_400_000), READS_PER_DAY - 1);
        drop(s);
        assert!(spend(1));
        assert!(!spend(1), "over the day's share");
        state().reads = (0, 0);
        assert!(spend(1), "a new day starts over");
    }
}

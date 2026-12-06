//! Strava from the phone (POCKET_DECK, #582): the phone's own Strava sign-in
//! and the auto-sync of the walks recorded on the phone.
//!
//! **One upload per walk.** The device that recorded a walk uploads it. The
//! phone only ever considers walks recorded on itself (`from_device` is
//! empty): a walk DATA_HAVEN pulled from the PC is the PC's to upload, and
//! its Strava id comes with it in the pull. The PC leaves the phone's walks
//! out the same way (`strava_plan::candidates`). A phone walk uploaded here
//! gets its Strava id, and the outbox sends the new totals with it, so the
//! PC's History shows it uploaded and never sends it again. The one
//! exception is the daily roll-up (#593): a day with walks on both devices
//! is rolled up once, by the device that recorded its first walk, with the
//! other device's walks in it (`strava_plan::select_rollup_days`).
//!
//! **The desktop's rules.** Which walks go (`strava_plan::select_walks`, or
//! `select_rollup_days` with the daily roll-up on), how an activity is built
//! (`plan_activity`, the TCX), the duplicate check, the shoe and the mute
//! are the desktop's, with the Strava settings DATA_HAVEN brings from the
//! PC's profile ([`PROFILE_FIELDS`]). Strava's errors become sentences
//! through `strava_status`.
//!
//! **Sign-in.** Strava's token endpoint needs the API app's client secret
//! (it has no PKCE), so as on the desktop the user enters their own Strava
//! API app's client ID and secret. The phone opens Strava's mobile
//! authorize page with [`REDIRECT_URI`], a link only the app opens, and
//! [`PocketStrava::take_callback`] checks the redirect's `state`. The client
//! secret and the token set go to the Android Keystore through [`Secrets`]:
//! never in the database, never synced, never logged.
//!
//! Nothing uploads until the phone is connected to Strava, and by itself
//! only while the phone's auto-sync switch ([`KEY_AUTO_SYNC`], its own, not
//! the PC's) is on.

use crate::cloud::firestore::Doc;
use crate::cloud::outbox;
use crate::persistence::{self, Sample, Session, SESSION_COLS};
use crate::pocket::KEY_OPEN_WALK;
use crate::pocket_haven::{Secrets, Store};
use crate::strava_oauth::{self as oauth, Auth, Callback, CallbackOutcome, TokenReply};
use crate::strava_plan::{self as plan, ActivityPlan, MuteMode, Naming, Payload, UploadStatus};
use crate::strava_status::{self as status, StravaHint};
use crate::strava_template::Templates;
use chrono::{DateTime, Local, NaiveTime};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::future::Future;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Settings key: STRAVA's old Labs switch on the phone, read once when the
/// phone's Strava starts ([`graduate`]) and then deleted. "false" with a
/// Strava sign-in kept is a user who connected and switched STRAVA off (the
/// switch kept the sign-in): the sign-in is dropped, so nothing uploads
/// without a new CONNECT. Unset or "true" changes nothing.
pub const KEY_OLD_LABS: &str = "labs_phone_strava";
/// Settings key: the phone's auto-sync, "true" when on. Its own: the PC's
/// `stravaAutoSync` stays the PC's.
pub const KEY_AUTO_SYNC: &str = "phone_strava_auto_sync";
/// Settings key: epoch ms when the phone's auto-sync was last switched on;
/// older walks are never auto-uploaded (the desktop's rule).
pub const KEY_SINCE: &str = "phone_strava_since";
/// Settings key: the Strava API app's client ID (the desktop's key; not a secret).
pub const KEY_CLIENT_ID: &str = "stravaClientId";
/// [`Secrets`] key: the API app's client secret (the desktop's entry name).
pub const SECRET_CLIENT_SECRET: &str = "stravaClientSecret";
/// [`Secrets`] key: the token set, as JSON (the desktop's entry name).
pub const SECRET_AUTH: &str = "stravaAuth";
/// Where Strava sends the phone back: a custom scheme only the app opens.
/// Strava checks the host against the API app's callback domain;
/// `localhost` is always allowed (docs/android.md).
pub const REDIRECT_URI: &str = "neonstrider://localhost/strava";

/// A failed pass tries again in Strava's next 15-minute rate window, as the
/// desktop's worker does.
const FAILURE_BACKOFF_MS: i64 = 15 * 60 * 1000;
/// Strava processes a TCX in a few seconds; 30 polls 2 s apart wait a
/// minute, as on the desktop.
const POLL_EVERY: Duration = Duration::from_secs(2);
const POLL_TRIES: u32 = 30;
/// A long walk's TCX is a few MB; the upload itself gets longer than the
/// client's 20 s.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// One page of the athlete's activities covers any day's, so the duplicate
/// check is one request (the desktop's page size).
const LIST_PAGE_SIZE: u32 = 50;
/// Strava client ids are a few digits and secrets 40 hex characters; the
/// desktop's limits.
const MAX_CLIENT_ID_CHARS: usize = 100;
const MAX_CLIENT_SECRET_CHARS: usize = 200;

const API: &str = "https://www.strava.com/api/v3";

const NO_APP: &str = "Save your Strava API app's client ID and secret first.";
/// `strava_status::describe` reads "is not connected" as a reconnect.
const NOT_CONNECTED: &str = "Strava is not connected.";
const AUTO_OFF: &str = "Switch Strava auto-sync on first.";
const NOT_WAITING: &str = "Press CONNECT again to sign in to Strava.";
const NOT_SAVED: &str = "The phone's secure storage did not keep the Strava sign-in.";

/// The PC's Strava settings the phone takes from the synced profile: its
/// field there, the phone's settings key (the desktop's), and how it reads.
/// The readers below check each value as the desktop does, so a stored
/// value they can't read falls back to its default.
pub const PROFILE_FIELDS: &[(&str, &str, FieldKind)] = &[
    (
        "stravaTitleTemplate",
        "strava_title_template",
        FieldKind::Text,
    ),
    (
        "stravaRollupTitleTemplate",
        "strava_rollup_title_template",
        FieldKind::Text,
    ),
    (
        "stravaDescriptionTemplate",
        "strava_description_template",
        FieldKind::Text,
    ),
    ("stravaGearId", "strava_gear_id", FieldKind::Text),
    ("stravaMuteMode", "strava_mute_mode", FieldKind::Text),
    (
        "stravaMuteUnderMinutes",
        "strava_mute_under_minutes",
        FieldKind::Int,
    ),
    (
        "stravaDailyRollup",
        "strava_daily_rollup_enabled",
        FieldKind::Bool,
    ),
    ("stravaShiftEnd", "shift_end_time", FieldKind::Text),
    (
        "sessionMergeGapS",
        "session_merge_threshold_minutes",
        FieldKind::MinutesAsSeconds,
    ),
];

/// How a profile field becomes its stored value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldKind {
    Text,
    Int,
    /// A number, stored as Rust prints it.
    Number,
    Bool,
    /// Seconds in the cloud, whole minutes stored.
    MinutesAsSeconds,
}

/// A profile field as the phone stores it, or `None` when it is absent.
pub fn profile_value(doc: &Doc, field: &str, kind: FieldKind) -> Option<String> {
    match kind {
        FieldKind::Text => doc.text(field).map(str::to_string),
        FieldKind::Int => doc.int(field).map(|n| n.to_string()),
        FieldKind::Number => doc.number(field).map(|n| n.to_string()),
        FieldKind::Bool => doc
            .fields
            .get(field)
            .and_then(Value::as_bool)
            .map(|b| b.to_string()),
        FieldKind::MinutesAsSeconds => doc.int(field).map(|s| (s / 60).to_string()),
    }
}

/// A walk's Strava state, for the phone's History.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum WalkStrava {
    /// Not on Strava, and the phone won't send it (a PC walk, auto-sync off,
    /// older than auto-sync or too short).
    None,
    /// A phone walk the phone's auto-sync will send.
    Waiting,
    /// On Strava, sent by whichever device recorded it.
    Uploaded,
}

/// Which walks the phone's auto-sync will send.
pub struct WaitRule {
    since_ms: Option<i64>,
}

impl WaitRule {
    pub fn read(c: &Connection) -> rusqlite::Result<WaitRule> {
        let on = flag(c, KEY_AUTO_SYNC)?;
        let since = get(c, KEY_SINCE)?.and_then(|v| v.trim().parse::<i64>().ok());
        Ok(WaitRule {
            since_ms: since.filter(|_| on),
        })
    }

    pub fn state(&self, s: &Session) -> WalkStrava {
        if plan::is_uploaded(&s.strava_id) {
            return WalkStrava::Uploaded;
        }
        match self.since_ms {
            Some(since)
                if s.from_device.is_none()
                    && s.end_time > since
                    && s.distance_meters >= plan::MIN_WALK_DISTANCE_M =>
            {
                WalkStrava::Waiting
            }
            _ => WalkStrava::None,
        }
    }
}

/// What the phone's STRAVA panel shows.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct StravaView {
    pub auto_sync: bool,
    /// The API app's client ID, while one is saved.
    pub client_id: Option<String>,
    /// A client ID and secret are saved.
    pub has_app: bool,
    pub connected: bool,
    pub athlete: Option<String>,
    /// Strava's sign-in page is open and the phone waits for its answer.
    pub authorizing: bool,
    /// What the running upload does, in one sentence.
    pub busy: Option<String>,
    /// The last result, in one sentence.
    pub result: Option<String>,
    /// The last failure, in one sentence.
    pub error: Option<String>,
    /// When auto-sync tries again after a failure, in one sentence.
    pub retry: Option<String>,
    /// Phone walks waiting for Strava.
    pub waiting: u32,
    /// Minutes a walk waits after it ends, so a break and resume joins it first.
    pub merge_minutes: u32,
}

/// The phone's Strava state in memory. The I/O around it is `ffi.rs`'s
/// and [`pass`]'s: they lock it only between requests.
#[derive(Default)]
pub struct PocketStrava {
    /// The `state` of the Connect waiting for Strava's redirect.
    pending: Option<String>,
    busy: Option<String>,
    result: Option<String>,
    error: Option<String>,
    backoff_until_ms: Option<i64>,
    /// A failure retrying can't fix: auto-sync waits for UPLOAD NOW.
    paused: bool,
}

fn get(c: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
}

fn put(c: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )
    .map(|_| ())
}

/// A stored string with whitespace and JSON quotes removed (the desktop's `read_str`).
fn text(c: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    Ok(get(c, key)?.map(|s| s.trim().trim_matches('"').to_string()))
}

fn flag(c: &Connection, key: &str) -> rusqlite::Result<bool> {
    Ok(text(c, key)?.as_deref() == Some("true"))
}

/// The settings that shape an upload, read as the desktop reads them.
struct Prefs {
    templates: Templates,
    gear_id: Option<String>,
    mute: MuteMode,
    mute_minutes: u32,
    rollup: bool,
    shift_end: NaiveTime,
    merge_minutes: u32,
}

fn prefs(c: &Connection) -> rusqlite::Result<Prefs> {
    let t = |k: &str| get(c, k);
    let title = t("strava_title_template")?;
    let rollup_title = t("strava_rollup_title_template")?;
    let description = t("strava_description_template")?;
    let shift_end = text(c, "shift_end_time")?
        .and_then(|s| plan::parse_shift_end(&s))
        .or_else(|| plan::parse_shift_end(plan::DEFAULT_SHIFT_END))
        .unwrap_or_default();
    Ok(Prefs {
        templates: Templates::from_stored(
            title.as_deref(),
            rollup_title.as_deref(),
            description.as_deref(),
        ),
        gear_id: plan::clean_gear_id(text(c, "strava_gear_id")?.as_deref())
            .ok()
            .flatten(),
        mute: plan::parse_mute_mode(text(c, "strava_mute_mode")?.as_deref()),
        mute_minutes: plan::parse_mute_minutes(text(c, "strava_mute_under_minutes")?.as_deref()),
        rollup: flag(c, "strava_daily_rollup_enabled")?,
        shift_end,
        merge_minutes: plan::parse_merge_minutes(
            get(c, "session_merge_threshold_minutes")?.as_deref(),
        ),
    })
}

fn load_auth(secrets: &impl Secrets) -> Option<Auth> {
    Auth::from_stored(&secrets.get(SECRET_AUTH)?)
}

/// The API app's client ID and secret, when both are saved.
pub fn credentials(store: &impl Store, secrets: &impl Secrets) -> Option<(String, String)> {
    let id = store
        .db(|c| text(c, KEY_CLIENT_ID))
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())?;
    let secret = secrets
        .get(SECRET_CLIENT_SECRET)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;
    Some((id, secret))
}

/// "1.23" km.
fn km(m: f64) -> String {
    format!("{:.2}", m / 1000.0)
}

/// Strava's error as the phone says it: the desktop's sentence, with the
/// phone's own way to act on it.
pub fn phone_sentence(raw: &str) -> (String, bool) {
    let issue = status::describe(raw);
    let message = match issue.hint {
        StravaHint::Reconnect => "Strava needs the phone to connect again.".to_string(),
        StravaHint::OpenApiSettings => {
            "Strava turned off your API app. Reactivate it at strava.com/settings/api.".to_string()
        }
        _ => issue.message,
    };
    (message, issue.permanent)
}

/// STRAVA left Labs: read its old switch once ([`KEY_OLD_LABS`]), drop a
/// sign-in it kept while switched off, and delete it. Call when the phone's
/// Strava starts.
pub fn graduate(store: &impl Store, secrets: &impl Secrets) {
    let old = match store.db(|c| get(c, KEY_OLD_LABS)) {
        Ok(Some(old)) => old,
        Ok(None) => return,
        Err(e) => {
            log::warn!("STRAVA: could not read the old Labs switch: {e}");
            return;
        }
    };
    if old == "false" {
        secrets.delete(SECRET_AUTH);
        log::info!("STRAVA left Labs: it was switched off, so its sign-in is dropped");
    }
    if let Err(e) = store.db(|c| {
        c.execute("DELETE FROM settings WHERE key = ?1", params![KEY_OLD_LABS])
            .map(|_| ())
    }) {
        log::warn!("STRAVA: could not drop the old Labs switch: {e}");
    }
}

impl PocketStrava {
    pub fn view(&self, store: &impl Store, secrets: &impl Secrets, now_ms: i64) -> StravaView {
        let (auto_sync, client_id, waiting, merge) = store
            .db(|c| {
                let rule = WaitRule::read(c)?;
                let walks = recorded_here_not_uploaded(c)?;
                Ok((
                    flag(c, KEY_AUTO_SYNC)?,
                    text(c, KEY_CLIENT_ID)?.filter(|s| !s.is_empty()),
                    walks
                        .iter()
                        .filter(|s| rule.state(s) == WalkStrava::Waiting)
                        .count() as u32,
                    prefs(c)?.merge_minutes,
                ))
            })
            .unwrap_or((false, None, 0, plan::parse_merge_minutes(None)));
        let auth = load_auth(secrets);
        let retry = if self.paused {
            Some("Strava auto-sync waits for UPLOAD NOW.".to_string())
        } else {
            self.backoff_until_ms.filter(|t| *t > now_ms).map(|t| {
                let min = ((t - now_ms) + 59_999) / 60_000;
                format!("Strava auto-sync tries again in {min} min.")
            })
        };
        StravaView {
            auto_sync,
            has_app: credentials(store, secrets).is_some(),
            client_id,
            connected: auth.is_some(),
            athlete: auth.and_then(|a| a.athlete_name),
            authorizing: self.pending.is_some(),
            busy: self.busy.clone(),
            result: self.result.clone(),
            error: self.error.clone(),
            retry,
            waiting,
            // The whole wait, the watch grace included (the name predates it;
            // renaming it would change the Kotlin bindings).
            merge_minutes: plan::upload_wait_minutes(merge),
        }
    }

    fn clear_backoff(&mut self) {
        self.backoff_until_ms = None;
        self.paused = false;
    }

    /// The phone's auto-sync. Switched on, only walks that end from now on go.
    pub fn set_auto_sync(
        &mut self,
        on: bool,
        store: &impl Store,
        now_ms: i64,
    ) -> Result<(), String> {
        store.db(|c| {
            let was_on = flag(c, KEY_AUTO_SYNC)?;
            put(c, KEY_AUTO_SYNC, if on { "true" } else { "false" })?;
            if on && !was_on {
                put(c, KEY_SINCE, &now_ms.to_string())?;
            }
            Ok(())
        })?;
        self.clear_backoff();
        self.error = None;
        Ok(())
    }

    /// SAVE APP: the user's own Strava API app. The secret goes to the
    /// Keystore. A login made with another app ends, since only the app
    /// that issued a token can refresh it.
    pub fn save_app(
        &mut self,
        client_id: &str,
        client_secret: &str,
        store: &impl Store,
        secrets: &impl Secrets,
    ) -> Result<(), String> {
        let id = client_id.trim();
        let secret = client_secret.trim();
        if id.is_empty() || secret.is_empty() {
            return Err("Enter both the client ID and the client secret.".to_string());
        }
        if id.len() > MAX_CLIENT_ID_CHARS || secret.len() > MAX_CLIENT_SECRET_CHARS {
            return Err("The client ID or secret looks too long.".to_string());
        }
        let changed = credentials(store, secrets).is_none_or(|(i, s)| i != id || s != secret);
        if !secrets.put(SECRET_CLIENT_SECRET, secret) {
            return Err(NOT_SAVED.to_string());
        }
        store.db(|c| put(c, KEY_CLIENT_ID, id))?;
        if changed {
            self.clear_backoff();
            self.error = None;
            if load_auth(secrets).is_some() {
                secrets.delete(SECRET_AUTH);
                self.result = Some("Strava app changed, so CONNECT again.".to_string());
            }
        }
        Ok(())
    }

    /// CONNECT: the address of Strava's sign-in page for a fresh `state`.
    pub fn start_connect(
        &mut self,
        store: &impl Store,
        secrets: &impl Secrets,
    ) -> Result<String, String> {
        let (client_id, _) = credentials(store, secrets).ok_or(NO_APP)?;
        let state = oauth::new_state();
        let url = oauth::authorize_url(
            oauth::MOBILE_AUTHORIZE_URL,
            &client_id,
            REDIRECT_URI,
            &state,
        )?;
        self.pending = Some(state);
        self.error = None;
        self.result = None;
        Ok(url.to_string())
    }

    /// Stop waiting for Strava's sign-in page.
    pub fn cancel_connect(&mut self) {
        self.pending = None;
    }

    /// Strava's redirect: the code when it answers the waiting Connect.
    pub fn take_callback(&mut self, redirect: &str) -> Result<Callback, String> {
        let Some(state) = self.pending.clone() else {
            return Err(NOT_WAITING.to_string());
        };
        let url = url::Url::parse(redirect).map_err(|_| NOT_WAITING.to_string())?;
        match oauth::classify_callback(&url, &state) {
            CallbackOutcome::Accepted(cb) => {
                self.pending = None;
                Ok(cb)
            }
            CallbackOutcome::Denied => {
                self.pending = None;
                let e = "Strava access was denied.".to_string();
                self.error = Some(e.clone());
                Err(e)
            }
            CallbackOutcome::Ignored => Err(NOT_WAITING.to_string()),
        }
    }

    /// A sign-in's answer: the token set goes to the Keystore.
    pub fn finish_connect(
        &mut self,
        result: Result<Auth, String>,
        secrets: &impl Secrets,
    ) -> Result<(), String> {
        let auth = match result {
            Ok(a) => a,
            Err(raw) => {
                let (sentence, _) = phone_sentence(&raw);
                self.error = Some(sentence.clone());
                return Err(sentence);
            }
        };
        let json = serde_json::to_string(&auth).map_err(|e| e.to_string())?;
        if !secrets.put(SECRET_AUTH, &json) {
            self.error = Some(NOT_SAVED.to_string());
            return Err(NOT_SAVED.to_string());
        }
        self.clear_backoff();
        self.error = None;
        self.result = Some(match auth.athlete_name {
            Some(n) => format!("Connected to Strava as {n}."),
            None => "Connected to Strava.".to_string(),
        });
        log::info!("Strava: connected on the phone");
        Ok(())
    }

    /// DISCONNECT: the login goes from the Keystore. The access token, for
    /// revoking it at Strava (best effort).
    pub fn disconnect(&mut self, secrets: &impl Secrets) -> Option<String> {
        let token = load_auth(secrets).map(|a| a.access_token);
        secrets.delete(SECRET_AUTH);
        self.pending = None;
        self.clear_backoff();
        self.error = None;
        self.busy = None;
        self.result = Some("Disconnected from Strava.".to_string());
        log::info!("Strava: disconnected on the phone");
        token
    }

    fn fail(&mut self, raw: &str, now_ms: i64) {
        let (sentence, permanent) = phone_sentence(raw);
        if permanent {
            self.paused = true;
            self.backoff_until_ms = None;
        } else {
            self.backoff_until_ms = Some(now_ms + FAILURE_BACKOFF_MS);
        }
        self.error = Some(sentence);
        self.busy = None;
    }
}

/// The phone's walks not on Strava, oldest first.
/// Every walk on the phone that ended after `since_ms`, pulled ones and ones
/// already on Strava too, oldest first: the daily roll-up's input.
fn walks_ended_after(c: &Connection, since_ms: i64) -> rusqlite::Result<Vec<Session>> {
    let mut stmt = c.prepare(&format!(
        "SELECT {SESSION_COLS} FROM sessions WHERE end_time > ?1 ORDER BY start_time ASC"
    ))?;
    let rows = stmt.query_map(params![since_ms], persistence::session_from_row)?;
    rows.collect()
}

fn recorded_here_not_uploaded(c: &Connection) -> rusqlite::Result<Vec<Session>> {
    let mut stmt = c.prepare(&format!(
        "SELECT {SESSION_COLS} FROM sessions
         WHERE source_device_id IS NULL AND (strava_id IS NULL OR strava_id = '')
         ORDER BY start_time ASC"
    ))?;
    let rows = stmt.query_map([], persistence::session_from_row)?;
    rows.collect()
}

// ---- HTTP ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
}

/// A request's body. Not `Debug`: a form may hold the client secret.
#[derive(Clone)]
pub enum Body {
    None,
    Form(Vec<(String, String)>),
    Json(Value),
    /// `POST /uploads`: the fields and the TCX file.
    Tcx {
        fields: Vec<(String, String)>,
        file: Vec<u8>,
    },
}

/// One request to Strava. Not `Debug`, as [`Body`].
#[derive(Clone)]
pub struct Request {
    pub method: Method,
    /// With its query.
    pub url: String,
    pub body: Body,
    /// A file upload, which gets [`UPLOAD_TIMEOUT`].
    pub long: bool,
}

impl Request {
    fn get(url: String) -> Self {
        Self {
            method: Method::Get,
            url,
            body: Body::None,
            long: false,
        }
    }
}

/// Strava's answer.
pub struct Reply {
    pub status: u16,
    pub retry_after_s: Option<u32>,
    pub body: String,
}

/// How a request reaches Strava: `reqwest` on the phone, a fake in the tests.
pub trait StravaHttp: Sync {
    /// Send with the bearer token (none for the token endpoint). `Err` when
    /// no answer came, in words that never hold a token.
    fn send(
        &self,
        req: &Request,
        bearer: Option<&str>,
    ) -> impl Future<Output = Result<Reply, String>> + Send;
}

impl StravaHttp for reqwest::Client {
    async fn send(&self, req: &Request, bearer: Option<&str>) -> Result<Reply, String> {
        let mut b = match req.method {
            Method::Get => self.get(&req.url),
            Method::Post => self.post(&req.url),
            Method::Put => self.put(&req.url),
        };
        if let Some(token) = bearer {
            b = b.bearer_auth(token);
        }
        b = match &req.body {
            Body::None => b,
            Body::Form(form) => b.form(form),
            Body::Json(v) => b.json(v),
            Body::Tcx { fields, file } => {
                let part = reqwest::multipart::Part::bytes(file.clone())
                    .file_name("activity.tcx")
                    .mime_str("application/vnd.garmin.tcx+xml")
                    .map_err(|e| e.to_string())?;
                let mut form = reqwest::multipart::Form::new().part("file", part);
                for (k, v) in fields {
                    form = form.text(k.clone(), v.clone());
                }
                b.multipart(form)
            }
        };
        if req.long {
            b = b.timeout(UPLOAD_TIMEOUT);
        }
        // reqwest's error text without the URL never holds a token.
        let res = b.send().await.map_err(|e| e.without_url().to_string())?;
        let status = res.status().as_u16();
        let retry_after_s = res
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u32>().ok());
        let body = res.text().await.map_err(|e| e.without_url().to_string())?;
        Ok(Reply {
            status,
            retry_after_s,
            body,
        })
    }
}

enum ApiError {
    /// 401: the token needs a refresh.
    Unauthorized,
    Failed(String),
}

fn read_reply(r: Reply) -> Result<Value, ApiError> {
    if r.status == 401 {
        return Err(ApiError::Unauthorized);
    }
    if !(200..300).contains(&r.status) {
        // A repeated upload may be refused naming the activity it
        // duplicates; that is still a success.
        if let Some(id) = plan::duplicate_activity_id(&r.body) {
            return Ok(serde_json::json!({ "activity_id": id }));
        }
        return Err(ApiError::Failed(status::answered(
            r.status,
            r.retry_after_s,
            &status::excerpt(&r.body),
        )));
    }
    serde_json::from_str(&r.body).map_err(|e| ApiError::Failed(e.to_string()))
}

async fn post_token(
    http: &impl StravaHttp,
    form: &[(&str, &str)],
) -> Result<TokenReply, (u16, String)> {
    let req = Request {
        method: Method::Post,
        url: oauth::TOKEN_URL.to_string(),
        body: Body::Form(
            form.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        ),
        long: false,
    };
    let reply = http.send(&req, None).await.map_err(|e| (0, e))?;
    if !(200..300).contains(&reply.status) {
        return Err((
            reply.status,
            status::answered(reply.status, None, &status::excerpt(&reply.body)),
        ));
    }
    serde_json::from_str(&reply.body).map_err(|e| (0, e.to_string()))
}

/// Trade the redirect's code for a token set, keeping the scopes granted.
pub async fn exchange(
    http: &impl StravaHttp,
    client_id: &str,
    client_secret: &str,
    cb: &Callback,
) -> Result<Auth, String> {
    let granted = oauth::granted_scope(cb)?;
    let reply = post_token(http, &oauth::code_form(client_id, client_secret, &cb.code))
        .await
        .map_err(|(_, e)| e)?;
    Ok(Auth {
        scope: Some(granted),
        ..reply.into_login()
    })
}

/// Refresh and keep the new token set. A refused refresh forgets the login.
async fn refresh(
    http: &impl StravaHttp,
    store: &impl Store,
    secrets: &impl Secrets,
    old: &Auth,
) -> Result<Auth, String> {
    let (id, secret) = credentials(store, secrets).ok_or(NO_APP)?;
    match post_token(http, &oauth::refresh_form(&id, &secret, &old.refresh_token)).await {
        Ok(reply) => {
            let auth = reply.into_refreshed(old);
            let json = serde_json::to_string(&auth).map_err(|e| e.to_string())?;
            if !secrets.put(SECRET_AUTH, &json) {
                log::warn!("Strava: the phone's store refused the refreshed login");
            }
            Ok(auth)
        }
        Err((code, _)) if plan::refresh_means_disconnected(code) => {
            secrets.delete(SECRET_AUTH);
            Err("Strava access was revoked. Connect your account again.".to_string())
        }
        Err((_, e)) => Err(format!("Could not refresh the Strava token: {e}")),
    }
}

/// Run `req` with a valid token: refreshed first when it is about to
/// expire, and once more if Strava answers 401.
async fn call(
    http: &impl StravaHttp,
    store: &impl Store,
    secrets: &impl Secrets,
    req: &Request,
    now_s: i64,
) -> Result<Value, String> {
    let mut auth = load_auth(secrets).ok_or(NOT_CONNECTED)?;
    if plan::needs_refresh(auth.expires_at, now_s) {
        auth = refresh(http, store, secrets, &auth).await?;
    }
    let first = http.send(req, Some(&auth.access_token)).await?;
    match read_reply(first) {
        Ok(v) => return Ok(v),
        Err(ApiError::Failed(e)) => return Err(e),
        Err(ApiError::Unauthorized) => {}
    }
    let auth = refresh(http, store, secrets, &auth).await?;
    let again = http.send(req, Some(&auth.access_token)).await?;
    read_reply(again).map_err(|e| match e {
        ApiError::Failed(e) => e,
        ApiError::Unauthorized => {
            "Strava rejected the login. Connect your account again.".to_string()
        }
    })
}

/// Revoke a token at Strava, best effort: a stale one is forgotten anyway.
pub async fn deauthorize(http: &impl StravaHttp, access_token: String) {
    let req = Request {
        method: Method::Post,
        url: oauth::DEAUTHORIZE_URL.to_string(),
        body: Body::Form(vec![("access_token".to_string(), access_token)]),
        long: false,
    };
    let _ = http.send(&req, None).await;
}

// ---- The pass ----

fn lock(live: &Mutex<PocketStrava>) -> MutexGuard<'_, PocketStrava> {
    live.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One activity to upload.
struct Work {
    ids: Vec<i64>,
    naming: Naming,
}

/// The walks to upload now, by the desktop's rules.
fn find_work(
    c: &Connection,
    since_ms: i64,
    prefs: &Prefs,
    now: DateTime<Local>,
) -> rusqlite::Result<Vec<Work>> {
    let active = get(c, KEY_OPEN_WALK)?.and_then(|v| v.trim().parse::<i64>().ok());
    Ok(if prefs.rollup {
        // Every walk, the PC's too: the day's first walk says which device
        // rolls it up, and the owner takes the other's walks (#593).
        plan::select_rollup_days(
            &walks_ended_after(c, since_ms)?,
            active,
            since_ms,
            prefs.shift_end,
            prefs.merge_minutes,
            now,
        )
        .into_iter()
        .map(|d| Work {
            ids: d.ids,
            naming: Naming::Rollup { walks: d.walks },
        })
        .collect()
    } else {
        plan::select_walks(
            &recorded_here_not_uploaded(c)?,
            active,
            since_ms,
            prefs.merge_minutes,
            now.timestamp_millis(),
        )
        .into_iter()
        .map(|w| Work {
            ids: w.ids,
            naming: Naming::Walk,
        })
        .collect()
    })
}

type WalkData = Vec<(Session, Vec<Sample>, String)>;

/// The walks with their samples and cloud ids, read again under the pass.
fn load_walks(c: &Connection, ids: &[i64]) -> rusqlite::Result<WalkData> {
    let mut out = Vec::new();
    for id in ids {
        let row = c
            .query_row(
                &format!("SELECT {SESSION_COLS}, cloud_id FROM sessions WHERE id = ?1"),
                params![id],
                |r| {
                    Ok((
                        persistence::session_from_row(r)?,
                        r.get::<_, Option<String>>(persistence::SESSION_COL_COUNT)?,
                    ))
                },
            )
            .optional()?;
        if let Some((s, cloud)) = row {
            let samples = persistence::samples_of(c, *id)?;
            out.push((s, samples, cloud.unwrap_or_else(|| id.to_string())));
        }
    }
    Ok(out)
}

/// Mark the walks uploaded; the outbox sends their new totals with the
/// Strava id, so the PC sees it.
fn mark_uploaded(
    c: &Connection,
    ids: &[i64],
    activity_id: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    for id in ids {
        persistence::mark_uploaded(c, *id, activity_id)?;
        outbox::walk_edited(c, *id, outbox::Kind::Totals, now_ms)?;
    }
    Ok(())
}

/// What one upload did.
struct Done {
    distance_m: f64,
    already_there: bool,
    update_error: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn upload_one(
    http: &impl StravaHttp,
    live: &Mutex<PocketStrava>,
    store: &impl Store,
    secrets: &impl Secrets,
    work: &Work,
    prefs: &Prefs,
    now_ms: impl Fn() -> i64,
) -> Result<Done, String> {
    let data = store.db(|c| load_walks(c, &work.ids))?;
    if data.len() != work.ids.len() {
        return Err("A walk to upload is gone from the phone.".to_string());
    }
    // One upload per walk: never one already on Strava, and one recorded
    // elsewhere only in a roll-up of a day this phone owns (#593).
    let rollup = matches!(work.naming, Naming::Rollup { .. });
    let recorded_here = data.iter().any(|(s, _, _)| s.from_device.is_none());
    if data.iter().any(|(s, _, _)| {
        plan::is_uploaded(&s.strava_id) || (s.from_device.is_some() && !(rollup && recorded_here))
    }) {
        return Err("Session already uploaded".to_string());
    }
    let cloud_ids: Vec<String> = data.iter().map(|(_, _, c)| c.clone()).collect();
    let pairs: Vec<(Session, Vec<Sample>)> = data.into_iter().map(|(s, x, _)| (s, x)).collect();
    let activity = plan::plan_activity(&pairs, work.naming, &prefs.templates, None);
    let now_s = || now_ms().div_euclid(1000);

    // Another app may have put the walk on Strava first.
    let auth_scope = load_auth(secrets).and_then(|a| a.scope);
    if plan::scopes(auth_scope.as_deref()).list_activities {
        lock(live).busy = Some("Checking Strava for the same walk.".to_string());
        let (after, before) = plan::duplicate_window(activity.start_ms, activity.end_ms);
        let url = format!(
            "{API}/athlete/activities?after={after}&before={before}&per_page={LIST_PAGE_SIZE}"
        );
        let rows = call(http, store, secrets, &Request::get(url), now_s()).await?;
        if let Some(existing) = plan::find_duplicate(
            &plan::parse_activities(&rows),
            activity.start_ms,
            activity.end_ms,
        ) {
            let id = existing.id.clone();
            store.db(|c| mark_uploaded(c, &work.ids, &id, now_ms()))?;
            return Ok(Done {
                distance_m: activity.distance_m,
                already_there: true,
                update_error: None,
            });
        }
    }

    lock(live).busy = Some(format!("Sending {} km to Strava.", km(activity.distance_m)));
    let activity_id = push(http, live, store, secrets, &activity, &cloud_ids, &now_s).await?;
    store.db(|c| mark_uploaded(c, &work.ids, &activity_id, now_ms()))?;

    // The shoe and the mute, best effort: the walk is on Strava either way.
    let hide = plan::should_hide(prefs.mute, prefs.mute_minutes, activity.elapsed_s);
    let update_error = match plan::activity_update(prefs.gear_id.as_deref(), hide) {
        None => None,
        Some(body) => {
            let req = Request {
                method: Method::Put,
                url: format!("{API}/activities/{activity_id}"),
                body: Body::Json(body),
                long: false,
            };
            call(http, store, secrets, &req, now_s()).await.err()
        }
    };
    Ok(Done {
        distance_m: activity.distance_m,
        already_there: false,
        update_error,
    })
}

/// Send the plan and wait for Strava's activity id.
async fn push(
    http: &impl StravaHttp,
    live: &Mutex<PocketStrava>,
    store: &impl Store,
    secrets: &impl Secrets,
    activity: &ActivityPlan,
    cloud_ids: &[String],
    now_s: &impl Fn() -> i64,
) -> Result<String, String> {
    let tcx = match &activity.payload {
        Payload::Manual => {
            let req = Request {
                method: Method::Post,
                url: format!("{API}/activities"),
                body: Body::Form(vec![
                    ("name".into(), activity.name.clone()),
                    ("sport_type".into(), "Walk".into()),
                    ("trainer".into(), "1".into()),
                    (
                        "start_date_local".into(),
                        plan::start_date_local(activity.start_ms),
                    ),
                    ("elapsed_time".into(), activity.elapsed_s.max(1).to_string()),
                    ("distance".into(), format!("{:.1}", activity.distance_m)),
                    ("description".into(), activity.description.clone()),
                ]),
                long: false,
            };
            let v = call(http, store, secrets, &req, now_s()).await?;
            return plan::json_id(&v["id"])
                .ok_or_else(|| "Strava did not return an activity id".to_string());
        }
        Payload::Tcx(tcx) => tcx,
    };
    let req = Request {
        method: Method::Post,
        url: format!("{API}/uploads"),
        body: Body::Tcx {
            // A treadmill walk, as the desktop sends it: `sport_type` and the
            // older `activity_type` say Walk, `trainer=1` marks it indoor.
            fields: vec![
                ("data_type".into(), "tcx".into()),
                ("name".into(), activity.name.clone()),
                ("description".into(), activity.description.clone()),
                ("sport_type".into(), "Walk".into()),
                ("activity_type".into(), "walk".into()),
                ("trainer".into(), "1".into()),
                ("external_id".into(), oauth::phone_external_id(cloud_ids)),
            ],
            file: tcx.clone().into_bytes(),
        },
        long: true,
    };
    let mut reply = call(http, store, secrets, &req, now_s()).await?;
    let upload_id = plan::json_id(&reply["id"]);
    for attempt in 0..=POLL_TRIES {
        match plan::parse_upload_status(&reply) {
            UploadStatus::Done(id) => return Ok(id),
            UploadStatus::Failed(e) => return Err(format!("Strava rejected the file: {e}")),
            UploadStatus::Pending => {}
        }
        let Some(upload_id) = upload_id.clone() else {
            return Err("Strava did not return an upload id".to_string());
        };
        if attempt == POLL_TRIES {
            break;
        }
        lock(live).busy = Some("Strava is processing the walk.".to_string());
        tokio::time::sleep(POLL_EVERY).await;
        reply = call(
            http,
            store,
            secrets,
            &Request::get(format!("{API}/uploads/{upload_id}")),
            now_s(),
        )
        .await?;
    }
    Err("Strava is still processing your upload. Neon Strider will retry.".to_string())
}

/// One auto-sync pass: the phone's walks that are due go up one by one,
/// oldest first, and a failure backs off as on the desktop. `manual` is
/// UPLOAD NOW: it clears a back-off and says when nothing waits. Returns
/// how many activities went up.
pub async fn pass(
    http: &impl StravaHttp,
    live: &Mutex<PocketStrava>,
    store: &impl Store,
    secrets: &impl Secrets,
    manual: bool,
    now: impl Fn() -> DateTime<Local>,
) -> Result<u32, String> {
    let now_ms = || now().timestamp_millis();
    let (auto, since, prefs) = store.db(|c| {
        Ok((
            flag(c, KEY_AUTO_SYNC)?,
            get(c, KEY_SINCE)?.and_then(|v| v.trim().parse::<i64>().ok()),
            prefs(c)?,
        ))
    })?;
    let refuse = |why: &str| if manual { Err(why.to_string()) } else { Ok(0) };
    if !auto {
        return refuse(AUTO_OFF);
    }
    if load_auth(secrets).is_none() {
        return refuse(NOT_CONNECTED);
    }
    let Some(since) = since else { return Ok(0) };
    {
        let mut l = lock(live);
        if manual {
            l.clear_backoff();
        } else if l.paused || l.backoff_until_ms.is_some_and(|t| t > now_ms()) {
            return Ok(0);
        }
    }

    let work = store.db(|c| find_work(c, since, &prefs, now()))?;
    if work.is_empty() {
        if manual {
            lock(live).result = Some("No phone walk waits for Strava.".to_string());
        }
        return Ok(0);
    }

    let mut sent = 0;
    for item in &work {
        match upload_one(http, live, store, secrets, item, &prefs, now_ms).await {
            Ok(done) => {
                sent += 1;
                let mut l = lock(live);
                l.busy = None;
                l.error = done
                    .update_error
                    .as_ref()
                    .map(|_| "Strava did not take the shoe or the mute.".to_string());
                l.result = Some(if done.already_there {
                    "The walk was already on Strava.".to_string()
                } else {
                    format!("Uploaded {} km to Strava.", km(done.distance_m))
                });
                log::info!("Strava: a phone walk is on Strava");
            }
            Err(e) => {
                log::info!(
                    "Strava: the phone's upload failed: {}",
                    status::one_line(&e, 200)
                );
                let mut l = lock(live);
                l.fail(&e, now_ms());
                return Err(l.error.clone().unwrap_or(e));
            }
        }
    }
    Ok(sent)
}

/// Fakes for the tests here and the desktop's phone scenarios (`sim/phone.rs`).
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The Keystore, in memory.
    #[derive(Default)]
    pub struct Keys(pub Mutex<HashMap<String, String>>);

    impl Secrets for Keys {
        fn get(&self, key: &str) -> Option<String> {
            self.0.lock().unwrap().get(key).cloned()
        }
        fn put(&self, key: &str, value: &str) -> bool {
            self.0.lock().unwrap().insert(key.into(), value.into());
            true
        }
        fn delete(&self, key: &str) {
            self.0.lock().unwrap().remove(key);
        }
    }

    /// Strava, faked: every request is logged by method and path; uploads
    /// finish at once with activity 4242.
    #[derive(Default)]
    pub struct FakeStrava {
        pub log: Mutex<Vec<String>>,
        pub uploads: AtomicUsize,
        /// Activities already on Strava, for the duplicate check.
        pub existing: Mutex<Vec<Value>>,
        pub fail_upload: Mutex<Option<u16>>,
        /// `external_id`s sent.
        pub external: Mutex<Vec<String>>,
    }

    impl StravaHttp for FakeStrava {
        async fn send(&self, req: &Request, bearer: Option<&str>) -> Result<Reply, String> {
            let path = req.url.split('?').next().unwrap_or("").to_string();
            self.log
                .lock()
                .unwrap()
                .push(format!("{:?} {}", req.method, path));
            let ok = |body: Value| {
                Ok(Reply {
                    status: 200,
                    retry_after_s: None,
                    body: body.to_string(),
                })
            };
            if path == oauth::TOKEN_URL {
                return ok(serde_json::json!({
                    "access_token": "fresh", "refresh_token": "r2", "expires_at": 9_999_999_999i64,
                    "athlete": { "firstname": "Ada", "lastname": "Walker" }
                }));
            }
            assert!(bearer.is_some(), "every API call carries the token");
            if path.ends_with("/athlete/activities") {
                return ok(Value::Array(self.existing.lock().unwrap().clone()));
            }
            if path.ends_with("/uploads") && req.method == Method::Post {
                if let Some(code) = *self.fail_upload.lock().unwrap() {
                    return Ok(Reply {
                        status: code,
                        retry_after_s: None,
                        body: "{\"message\":\"Server Error\"}".into(),
                    });
                }
                if let Body::Tcx { fields, file } = &req.body {
                    assert!(!file.is_empty());
                    let ext = fields.iter().find(|(k, _)| k == "external_id").unwrap();
                    self.external.lock().unwrap().push(ext.1.clone());
                }
                self.uploads.fetch_add(1, Ordering::Relaxed);
                return ok(
                    serde_json::json!({ "id": 77, "activity_id": 4242, "status": "Your activity is ready." }),
                );
            }
            ok(serde_json::json!({ "id": 4242 }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{FakeStrava, Keys};
    use super::*;
    use std::sync::atomic::Ordering;

    struct Mem(Mutex<Connection>);

    impl Store for Mem {
        fn db<T>(
            &self,
            f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
        ) -> Result<T, String> {
            f(&mut self.0.lock().unwrap()).map_err(|e| e.to_string())
        }
    }

    fn run<T>(f: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    }

    fn set(store: &Mem, key: &str, value: &str) {
        store.db(|c| put(c, key, value)).unwrap();
    }

    const NOW_MS: i64 = 1_800_000_000_000;
    fn now() -> DateTime<Local> {
        chrono::TimeZone::timestamp_millis_opt(&Local, NOW_MS).unwrap()
    }

    /// A phone with auto-sync on since an hour ago, an API app saved and a
    /// login.
    fn phone() -> (Mem, Keys) {
        let store = Mem(Mutex::new(persistence::memory_db()));
        let keys = Keys::default();
        set(&store, KEY_AUTO_SYNC, "true");
        set(&store, KEY_SINCE, &(NOW_MS - 3_600_000).to_string());
        set(&store, KEY_CLIENT_ID, "12345");
        keys.put(SECRET_CLIENT_SECRET, "s3cret");
        keys.put(
            SECRET_AUTH,
            r#"{"accessToken":"a","refreshToken":"r","expiresAt":9999999999,"scope":"read,activity:write,activity:read,profile:read_all"}"#,
        );
        (store, keys)
    }

    /// STRAVA left Labs: a switch saved off drops the sign-in it kept, one
    /// saved on keeps it, and the old key goes either way.
    #[test]
    fn the_old_labs_switch_saved_off_drops_its_kept_sign_in() {
        for (old, kept) in [("false", false), ("true", true)] {
            let (store, keys) = phone();
            set(&store, KEY_OLD_LABS, old);
            graduate(&store, &keys);
            assert_eq!(keys.get(SECRET_AUTH).is_some(), kept, "{old}");
            assert_eq!(store.db(|c| get(c, KEY_OLD_LABS)).unwrap(), None);
            let view = PocketStrava::default().view(&store, &keys, NOW_MS);
            assert_eq!(view.connected, kept, "{old}");
        }
    }

    /// A walk recorded here, ended 30 minutes ago, with a sample a second.
    fn walk(store: &Mem, km_: f64, from: Option<&str>) -> i64 {
        store
            .db(|c| {
                let start = NOW_MS - 50 * 60_000;
                let id = persistence::create_session(c, start)?;
                for i in 0..60 {
                    persistence::insert_sample(
                        c,
                        id,
                        &Sample {
                            speed: 4.0,
                            distance: (km_ * 1000.0 * i as f64 / 59.0) as f32,
                            ..Sample::default()
                        },
                        start + i * 1000,
                    )?;
                }
                c.execute(
                    "UPDATE sessions SET end_time = ?2, duration_seconds = 1200,
                     distance_meters = ?3, raw_distance_meters = ?3, cloud_id = ?4,
                     source_device_id = ?5 WHERE id = ?1",
                    params![
                        id,
                        NOW_MS - 30 * 60_000,
                        km_ * 1000.0,
                        format!("cloud-{id}"),
                        from
                    ],
                )?;
                Ok(id)
            })
            .unwrap()
    }

    fn strava_id(store: &Mem, id: i64) -> Option<String> {
        store
            .db(|c| {
                c.query_row(
                    "SELECT strava_id FROM sessions WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
            })
            .unwrap()
    }

    #[test]
    fn a_phone_walk_uploads_once() {
        let (store, keys) = phone();
        let id = walk(&store, 1.2, None);
        let live = Mutex::new(PocketStrava::default());
        let fake = FakeStrava::default();
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            1
        );
        assert_eq!(strava_id(&store, id).as_deref(), Some("4242"));
        assert_eq!(
            fake.external.lock().unwrap().as_slice(),
            [format!("neon-strider-phone-cloud-{id}")]
        );
        // The next pass finds nothing to send.
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            0
        );
        assert_eq!(fake.uploads.load(Ordering::Relaxed), 1);
        let v = lock(&live).view(&store, &keys, NOW_MS);
        assert_eq!(v.result.as_deref(), Some("Uploaded 1.20 km to Strava."));
        assert_eq!(v.waiting, 0);
    }

    #[test]
    fn a_pc_walk_pulled_to_the_phone_is_never_uploaded() {
        let (store, keys) = phone();
        let pc = walk(&store, 2.0, Some("pc-device"));
        let live = Mutex::new(PocketStrava::default());
        let fake = FakeStrava::default();
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            0
        );
        assert!(fake.log.lock().unwrap().is_empty(), "no request at all");
        assert_eq!(strava_id(&store, pc), None);
        let rule = store.db(|c| WaitRule::read(c)).unwrap();
        let walks = store.db(|c| load_walks(c, &[pc])).unwrap();
        assert_eq!(rule.state(&walks[0].0), WalkStrava::None);
    }

    /// Move a walk to start `start_ms`, 20 minutes long.
    fn move_walk(store: &Mem, id: i64, start_ms: i64) {
        store
            .db(|c| {
                c.execute(
                    "UPDATE sessions SET start_time = ?2, end_time = ?3 WHERE id = ?1",
                    params![id, start_ms, start_ms + 20 * 60_000],
                )
            })
            .unwrap();
    }

    /// Daily roll-up on, its day over at midnight, auto-sync on for 3 days.
    fn rolling_phone() -> (Mem, Keys) {
        let (store, keys) = phone();
        set(&store, KEY_SINCE, &(NOW_MS - 3 * 86_400_000).to_string());
        set(&store, "strava_daily_rollup_enabled", "true");
        set(&store, "shift_end_time", "00:00");
        (store, keys)
    }

    #[test]
    fn the_phone_rolls_up_a_day_it_walked_first_with_the_pcs_walks() {
        let (store, keys) = rolling_phone();
        let mine = walk(&store, 1.0, None);
        let pc = walk(&store, 2.0, Some("pc-device"));
        move_walk(&store, mine, NOW_MS - 26 * 3_600_000);
        move_walk(&store, pc, NOW_MS - 26 * 3_600_000 + 30 * 60_000);
        let live = Mutex::new(PocketStrava::default());
        let fake = FakeStrava::default();
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            1
        );
        assert_eq!(
            fake.uploads.load(Ordering::Relaxed),
            1,
            "one activity for the day"
        );
        assert_eq!(strava_id(&store, mine).as_deref(), Some("4242"));
        assert_eq!(strava_id(&store, pc).as_deref(), Some("4242"));
    }

    #[test]
    fn a_day_the_pc_walked_first_is_left_to_the_pc() {
        let (store, keys) = rolling_phone();
        let pc = walk(&store, 2.0, Some("pc-device"));
        let mine = walk(&store, 1.0, None);
        move_walk(&store, pc, NOW_MS - 26 * 3_600_000);
        move_walk(&store, mine, NOW_MS - 26 * 3_600_000 + 30 * 60_000);
        let live = Mutex::new(PocketStrava::default());
        let fake = FakeStrava::default();
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            0
        );
        assert_eq!(fake.uploads.load(Ordering::Relaxed), 0);
        assert_eq!(strava_id(&store, mine), None);
    }

    #[test]
    fn nothing_goes_with_auto_sync_off_or_signed_out() {
        {
            let (store, keys) = phone();
            walk(&store, 1.0, None);
            set(&store, KEY_AUTO_SYNC, "false");
            let live = Mutex::new(PocketStrava::default());
            let fake = FakeStrava::default();
            assert_eq!(
                run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
                0
            );
            assert!(run(pass(&fake, &live, &store, &keys, true, now)).is_err());
            assert!(fake.log.lock().unwrap().is_empty());
        }
        let (store, keys) = phone();
        walk(&store, 1.0, None);
        keys.delete(SECRET_AUTH);
        let fake = FakeStrava::default();
        let live = Mutex::new(PocketStrava::default());
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            0
        );
        assert!(fake.log.lock().unwrap().is_empty());
    }

    #[test]
    fn a_walk_from_before_auto_sync_or_still_open_waits() {
        let (store, keys) = phone();
        let id = walk(&store, 1.0, None);
        // Auto-sync switched on after the walk ended.
        set(&store, KEY_SINCE, &(NOW_MS - 60_000).to_string());
        let live = Mutex::new(PocketStrava::default());
        let fake = FakeStrava::default();
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            0
        );
        set(&store, KEY_SINCE, &(NOW_MS - 3_600_000).to_string());
        // The walk is still open (a long pause): never sent.
        set(&store, KEY_OPEN_WALK, &id.to_string());
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            0
        );
        assert_eq!(fake.uploads.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_walk_already_on_strava_is_linked_not_sent() {
        let (store, keys) = phone();
        let id = walk(&store, 1.0, None);
        let start = NOW_MS - 50 * 60_000;
        let fake = FakeStrava::default();
        fake.existing.lock().unwrap().push(serde_json::json!({
            "id": 999, "start_date": chrono::DateTime::from_timestamp_millis(start).unwrap().to_rfc3339(),
            "sport_type": "Walk"
        }));
        let live = Mutex::new(PocketStrava::default());
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            1
        );
        assert_eq!(strava_id(&store, id).as_deref(), Some("999"));
        assert_eq!(fake.uploads.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_failure_backs_off_and_upload_now_tries_again() {
        let (store, keys) = phone();
        let id = walk(&store, 1.0, None);
        let fake = FakeStrava::default();
        *fake.fail_upload.lock().unwrap() = Some(503);
        let live = Mutex::new(PocketStrava::default());
        let err = run(pass(&fake, &live, &store, &keys, false, now)).unwrap_err();
        assert!(err.contains("Strava is having problems"), "{err}");
        let v = lock(&live).view(&store, &keys, NOW_MS);
        assert_eq!(
            v.retry.as_deref(),
            Some("Strava auto-sync tries again in 15 min.")
        );
        // A timed pass waits; UPLOAD NOW goes at once.
        *fake.fail_upload.lock().unwrap() = None;
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, false, now)).unwrap(),
            0
        );
        assert_eq!(
            run(pass(&fake, &live, &store, &keys, true, now)).unwrap(),
            1
        );
        assert!(strava_id(&store, id).is_some());
    }

    #[test]
    fn an_upload_queues_the_totals_for_the_pc() {
        let (store, keys) = phone();
        let id = walk(&store, 1.0, None);
        // The walk reached the cloud before its upload.
        store
            .db(|c| {
                outbox::walk_saved(c, id, true, NOW_MS)?;
                c.execute("DELETE FROM cloud_outbox", [])?;
                c.execute(
                    "UPDATE sessions SET cloud_synced_ms = ?2 WHERE id = ?1",
                    params![id, NOW_MS],
                )
            })
            .unwrap();
        let live = Mutex::new(PocketStrava::default());
        run(pass(
            &FakeStrava::default(),
            &live,
            &store,
            &keys,
            false,
            now,
        ))
        .unwrap();
        let queued: i64 = store
            .db(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM cloud_outbox WHERE kind = 'totals'",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(queued, 1, "the PC learns the Strava id");
    }

    #[test]
    fn connect_checks_the_state_and_keeps_tokens_in_the_keystore() {
        let (store, keys) = phone();
        keys.delete(SECRET_AUTH);
        let mut s = PocketStrava::default();
        let url = s.start_connect(&store, &keys).unwrap();
        assert!(url.starts_with(oauth::MOBILE_AUTHORIZE_URL));
        assert!(url.contains("redirect_uri=neonstrider%3A%2F%2Flocalhost%2Fstrava"));
        let state = url::Url::parse(&url)
            .unwrap()
            .query_pairs()
            .find(|(k, _)| k == "state")
            .unwrap()
            .1
            .into_owned();
        assert!(s
            .take_callback("neonstrider://localhost/strava?state=wrong&code=x")
            .is_err());
        let cb = s
            .take_callback(&format!(
                "neonstrider://localhost/strava?state={state}&code=x&scope=read,activity:write"
            ))
            .unwrap();
        let auth = run(exchange(&FakeStrava::default(), "12345", "s3cret", &cb)).unwrap();
        s.finish_connect(Ok(auth), &keys).unwrap();
        let v = s.view(&store, &keys, NOW_MS);
        assert!(v.connected && !v.authorizing);
        assert_eq!(v.athlete.as_deref(), Some("Ada Walker"));
        // Nothing of the login is in the database.
        let leaked: i64 = store
            .db(|c| {
                c.query_row(
                "SELECT COUNT(*) FROM settings WHERE value LIKE '%fresh%' OR value LIKE '%s3cret%'",
                [],
                |r| r.get(0),
            )
            })
            .unwrap();
        assert_eq!(leaked, 0);
        // A second redirect finds no Connect waiting.
        assert!(s
            .take_callback("neonstrider://localhost/strava?state=x&code=y")
            .is_err());
    }

    #[test]
    fn a_new_api_app_ends_the_old_login() {
        let (store, keys) = phone();
        let mut s = PocketStrava::default();
        s.save_app("12345", "s3cret", &store, &keys).unwrap();
        assert!(load_auth(&keys).is_some(), "the same app keeps the login");
        s.save_app("999", "other", &store, &keys).unwrap();
        assert!(load_auth(&keys).is_none());
        assert!(s.save_app(" ", "x", &store, &keys).is_err());
    }

    #[test]
    fn the_pcs_profile_settings_shape_the_upload() {
        let doc = Doc {
            id: "u".into(),
            fields: serde_json::json!({
                "stravaTitleTemplate": "{distance_km} KM // POCKET",
                "sessionMergeGapS": 300,
                "stravaDailyRollup": true,
                "stravaMuteUnderMinutes": 30
            })
            .as_object()
            .unwrap()
            .clone(),
        };
        let got: Vec<Option<String>> = PROFILE_FIELDS
            .iter()
            .map(|(f, _, k)| profile_value(&doc, f, *k))
            .collect();
        assert_eq!(got[0].as_deref(), Some("{distance_km} KM // POCKET"));
        assert_eq!(got[5].as_deref(), Some("30"));
        assert_eq!(got[6].as_deref(), Some("true"));
        assert_eq!(got[8].as_deref(), Some("5"));
        assert_eq!(got[3], None);
    }

    #[test]
    fn errors_say_what_the_phone_can_do() {
        assert_eq!(
            phone_sentence("Strava answered 401: {}").0,
            "Strava needs the phone to connect again."
        );
        let (inactive, permanent) = phone_sentence(
            r#"Strava answered 403: {"errors":[{"resource":"Application","field":"Status","code":"inactive"}]}"#,
        );
        assert!(permanent);
        assert!(inactive.contains("strava.com/settings/api"));
    }
}

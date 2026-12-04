//! DATA_HAVEN on the desktop (#551): the Labs switch, sign-in with Google to
//! the built-in Firebase project, the device name, and the snapshot the
//! dashboard reads (`snapshot.data_haven`). A project of the user's own
//! (#568) replaces the built-in one while it is set: its web config is a
//! setting here, signed in to with email and password, with TEST and the
//! config as a QR code for the phone.
//!
//! The portable work (project config, PKCE, Google's and Firebase's REST
//! calls, when to refresh) is in `cloud/`. This module adds what needs the
//! desktop: opening the browser, the one-time loopback listener on
//! `127.0.0.1` that catches Google's redirect, the credential store
//! (`secrets.rs`) for the Firebase refresh token, and settings.
//!
//! Only the Firebase refresh token is kept, in Windows Credential Manager (the
//! Keychain on macOS), with the account's uid and email beside it. The Google
//! ID token lives only until Firebase takes it, and the Firebase ID token only
//! in memory. Nothing token-like reaches a window, and no token, code, state
//! or email is logged. Signing out deletes the stored sign-in.
//!
//! While signed in, every saved walk backs up to Firestore (#552): `outbox`
//! keeps what waits in SQLite and `backup` sends it, off the belt's and the
//! save's paths.

pub mod backup;
pub mod items;
pub mod keys;
pub mod outbox;
pub mod pull;
pub mod sync;

use crate::cloud::firebase::{self, IdToken};
use crate::cloud::firestore::Target;
use crate::cloud::{self, check, config, google, pkce, AuthError};
use crate::persistence;
use crate::secrets::{self, Secret};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use tiny_http::{Response, Server};
use url::Url;

/// The settings key of the Labs switch.
const KEY_ENABLED: &str = "labs_data_haven";
/// The settings key of the device name.
const KEY_DEVICE_NAME: &str = "data_haven_device_name";
/// The settings key of the user's own project's web config (#568), JSON.
const KEY_PROJECT: &str = "data_haven_project";
/// docs/cloud-setup.md on GitHub, for the setup guide link.
const SETUP_GUIDE_URL: &str =
    "https://github.com/Fresh-Brewed-Design/neon-strider/blob/main/docs/cloud-setup.md";
/// Five minutes to pick an account on Google's page, type a password and
/// pass a second step, the same as Strava's sign-in.
const AUTH_TIMEOUT: Duration = Duration::from_secs(300);
/// The listener wakes this often to check the deadline and whether a newer
/// sign-in or a cancel replaced it, so a cancelled one lets go within a second.
const LISTEN_TICK: Duration = Duration::from_secs(1);

/// The Labs switch, off by default.
static ENABLED: AtomicBool = AtomicBool::new(false);
/// Bumped by every sign-in, cancel and sign-out, so an older listener or
/// exchange gives up instead of reporting.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static LIVE: Mutex<Live> = Mutex::new(Live::new());
/// The user's own project while it is the one in use (#568). Its own lock,
/// so `project()` never waits on `LIVE`.
static OWN: Mutex<Option<OwnState>> = Mutex::new(None);

/// The user's own project, TEST's last result and SHOW QR's code.
struct OwnState {
    project: config::OwnProject,
    testing: bool,
    test: Option<Vec<check::ProjectCheck>>,
    qr: Vec<String>,
}

fn own() -> MutexGuard<'static, Option<OwnState>> {
    OWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The stored sign-in. Not `Debug`, so it cannot reach a log line.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Login {
    refresh_token: String,
    uid: String,
    email: String,
    /// The project it belongs to: a sign-in for another project (after a
    /// change of build, or #568's own project) is not used.
    project_id: String,
}

struct Live {
    signing_in: bool,
    login: Option<Login>,
    id_token: Option<IdToken>,
    /// The last failure's sentence, shown until the next sign-in or sign-out.
    error: Option<(String, bool)>,
    device_name: String,
    last_result: Option<DataHavenResult>,
}

impl Live {
    const fn new() -> Self {
        Self {
            signing_in: false,
            login: None,
            id_token: None,
            error: None,
            device_name: String::new(),
            last_result: None,
        }
    }

    /// Record an outcome for the button that started it.
    fn record(&mut self, ok: bool, message: String) {
        let now = crate::util::now_ms();
        let at_ms = match &self.last_result {
            Some(r) if r.at_ms >= now => r.at_ms + 1,
            _ => now,
        };
        self.last_result = Some(DataHavenResult { ok, message, at_ms });
    }

    fn fail(&mut self, message: String, not_allowed: bool) {
        self.error = Some((message.clone(), not_allowed));
        self.record(false, message);
    }
}

fn live() -> MutexGuard<'static, Live> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// One refresh at a time, so two callers never spend the refresh token twice.
fn refresh_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

// ---- Snapshot ----

/// DATA_HAVEN as the windows see it. No token ever appears here.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DataHavenSnapshot {
    /// The Labs switch (off by default): DATA_HAVEN shows in System only while on.
    pub enabled: bool,
    pub account: DataHavenAccount,
    /// The last sign-in, sign-out or refresh outcome, for the button that started it.
    pub last_result: Option<DataHavenResult>,
    /// The walk backup, while the switch is on and the account signed in.
    pub backup: Option<backup::DataHavenBackup>,
    /// Sync with the other devices (#554, #553), while signed in.
    pub sync: Option<sync::DataHavenSync>,
    /// Which Firebase project DATA_HAVEN uses (#568).
    pub project: DataHavenProject,
}

/// The project in use: the built-in one, or the user's own with TEST's last
/// result and SHOW QR's code. The values are the web config's public
/// identifiers; no password or token is ever here.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DataHavenProject {
    /// This build carries the built-in project.
    pub built_in: bool,
    /// The user's own project, while it is the one in use.
    pub own: Option<config::OwnProject>,
    /// TEST is running.
    pub testing: bool,
    /// TEST's last result, one line per check.
    pub test: Option<Vec<check::ProjectCheck>>,
    /// SHOW QR's code of the config: rows of the matrix, `1` for a dark module.
    pub qr: Vec<String>,
}

/// A password typed for email sign-in (#568). It goes to Firebase once and
/// is dropped: never stored, logged, debug-printed or sent back to a window.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct Password(String);

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password(hidden)")
    }
}

impl Serialize for Password {
    /// Never written back out: a serialized command carries no password.
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str("")
    }
}

impl Password {
    #[cfg(test)]
    pub fn new(p: &str) -> Self {
        Password(p.to_string())
    }
}

/// Where the cloud sign-in stands.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "state", rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum DataHavenAccount {
    /// This build carries no built-in project.
    #[default]
    NotConfigured,
    SignedOut,
    /// Waiting for Google in the browser, then for Firebase.
    SigningIn,
    SignedIn {
        email: String,
        /// This device's name in DATA_HAVEN.
        device_name: String,
    },
    /// Signed out after a failure, in Rust's words (never with the email).
    Error {
        message: String,
        /// The account is not allowed on the built-in project.
        not_allowed: bool,
    },
}

/// One outcome, for `useBackendAction`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DataHavenResult {
    pub ok: bool,
    pub message: String,
    /// Epoch ms; always increases, so a change means a new result.
    #[ts(type = "number")]
    pub at_ms: i64,
}

/// The account state from its parts.
fn account(configured: bool, l: &Live) -> DataHavenAccount {
    if !configured {
        return DataHavenAccount::NotConfigured;
    }
    if l.signing_in {
        return DataHavenAccount::SigningIn;
    }
    if let Some(login) = &l.login {
        return DataHavenAccount::SignedIn {
            email: login.email.clone(),
            device_name: l.device_name.clone(),
        };
    }
    match &l.error {
        Some((message, not_allowed)) => DataHavenAccount::Error {
            message: message.clone(),
            not_allowed: *not_allowed,
        },
        None => DataHavenAccount::SignedOut,
    }
}

/// The project in use: the user's own while one is set (#568), else the
/// built-in one when it has Google sign-in.
fn project() -> Option<config::ProjectConfig> {
    if let Some(o) = own().as_ref() {
        return Some(o.project.config());
    }
    built_in()
}

fn built_in() -> Option<config::ProjectConfig> {
    config::built_in().filter(|c| c.google.is_some())
}

fn project_snapshot() -> DataHavenProject {
    let o = own();
    DataHavenProject {
        built_in: built_in().is_some(),
        own: o.as_ref().map(|o| o.project.clone()),
        testing: o.as_ref().is_some_and(|o| o.testing),
        test: o.as_ref().and_then(|o| o.test.clone()),
        qr: o.as_ref().map(|o| o.qr.clone()).unwrap_or_default(),
    }
}

pub fn snapshot() -> DataHavenSnapshot {
    let configured = project().is_some();
    // Before `live()`: the backup's lock is never taken inside it.
    let backup = backup_target().map(|_| backup::snapshot());
    let sync = backup.as_ref().map(|_| sync::snapshot());
    let project = project_snapshot();
    let l = live();
    DataHavenSnapshot {
        enabled: ENABLED.load(Ordering::Relaxed),
        account: account(configured, &l),
        last_result: l.last_result.clone(),
        backup,
        sync,
        project,
    }
}

/// Where walks back up to: set while the switch is on and the account is
/// signed in to the built-in project; `None` otherwise (nothing uploads).
pub(crate) fn backup_target() -> Option<Target> {
    if !ENABLED.load(Ordering::Relaxed) {
        return None;
    }
    let cfg = project()?;
    let l = live();
    let login = l
        .login
        .as_ref()
        .filter(|l| l.project_id == cfg.project_id)?;
    Some(Target {
        project_id: cfg.project_id,
        database_id: cfg.database_id,
        uid: login.uid.clone(),
    })
}

/// This device's name in DATA_HAVEN.
pub(crate) fn device_name() -> String {
    live().device_name.clone()
}

/// Drop the ID token in memory, after Firestore turned it down, so the next
/// call refreshes it.
pub(crate) fn forget_id_token() {
    live().id_token = None;
}

// ---- Settings ----

/// This computer's name as the OS gives it, else "PC" or "Mac".
fn default_device_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find_map(|n| {
            let n: String = n.chars().take(cloud::MAX_DEVICE_NAME_CHARS).collect();
            cloud::device_name(&n).ok()
        })
        .unwrap_or_else(|| crate::platform::WORDS.computer.to_string())
}

/// Load the switch and the device name; with the switch on, the stored
/// sign-in too, checked in the background. Blocking; call once after the DB
/// is initialised.
pub fn init(app: &AppHandle) {
    let on = persistence::parse_setting(persistence::read_setting(app, KEY_ENABLED).as_deref())
        .unwrap_or(false);
    ENABLED.store(on, Ordering::Relaxed);
    live().device_name = persistence::read_setting(app, KEY_DEVICE_NAME)
        .and_then(|n| cloud::device_name(&n).ok())
        .unwrap_or_else(default_device_name);
    *own() = persistence::read_setting(app, KEY_PROJECT)
        .and_then(|raw| serde_json::from_str::<config::OwnProject>(&raw).ok())
        .map(own_state);
    if on {
        load_login(app);
        spawn_check(app);
    }
}

/// The Labs switch, saved. On loads the stored sign-in; off stops a sign-in
/// under way and keeps the stored one. Blocking.
pub fn set_enabled(app: &AppHandle, on: bool) -> Result<(), String> {
    persistence::write_setting(app, KEY_ENABLED, if on { "true" } else { "false" })?;
    ENABLED.store(on, Ordering::Relaxed);
    log::info!("DATA_HAVEN {}", if on { "on" } else { "off" });
    if on {
        load_login(app);
        spawn_check(app);
        backup::wake();
        sync::wake();
    } else {
        cancel_sign_in();
    }
    Ok(())
}

/// Rename this device. Blocking.
pub fn set_device_name(app: &AppHandle, name: &str) -> Result<(), String> {
    let name = cloud::device_name(name)?;
    persistence::write_setting(app, KEY_DEVICE_NAME, &name)?;
    live().device_name = name;
    sync::wake();
    Ok(())
}

// ---- The stored sign-in ----

/// Read the stored sign-in into memory, if it belongs to the built-in project.
fn load_login(app: &AppHandle) {
    let current = project().map(|c| c.project_id);
    let login = secrets::get(app, Secret::CloudLogin)
        .and_then(|raw| serde_json::from_str::<Login>(&raw).ok())
        .filter(|l| !l.refresh_token.is_empty() && Some(&l.project_id) == current.as_ref());
    let mut l = live();
    l.login = login;
    l.id_token = None;
}

fn save_login(app: &AppHandle, login: &Login) -> Result<(), String> {
    let json = serde_json::to_string(login).map_err(|e| e.to_string())?;
    secrets::set(app, Secret::CloudLogin, &json).map_err(|e| {
        log::warn!(
            "DATA_HAVEN: the credential store refused the sign-in: {}",
            e
        );
        crate::platform::WORDS.cloud_login_not_saved.to_string()
    })
}

/// A Firebase ID token for a cloud call: the one in memory while it has
/// `firebase::REFRESH_MARGIN_MS` left, else a fresh one from the stored
/// refresh token. A refresh token Firebase no longer takes signs DATA_HAVEN
/// out; a failed request keeps the sign-in (offline first).
pub async fn id_token(app: &AppHandle) -> Result<String, String> {
    let _one_at_a_time = refresh_lock().lock().await;
    let (cfg, old) = {
        let l = live();
        if let Some(t) = l
            .id_token
            .as_ref()
            .filter(|t| t.usable(crate::util::now_ms()))
        {
            return Ok(t.token.clone());
        }
        let cfg = project().ok_or(NOT_CONFIGURED)?;
        let old = l.login.clone().ok_or("DATA_HAVEN is signed out.")?;
        (cfg, old)
    };
    let generation = GENERATION.load(Ordering::SeqCst);
    let refreshed = firebase::refresh(
        &cloud::http_client(),
        &cfg,
        &old.refresh_token,
        crate::util::now_ms,
    )
    .await;
    // A sign-out or a new sign-in while the request was out wins.
    if GENERATION.load(Ordering::SeqCst) != generation {
        return Err("DATA_HAVEN's sign-in changed meanwhile.".to_string());
    }
    match refreshed {
        Ok(r) => {
            if r.refresh_token != old.refresh_token {
                let login = Login {
                    refresh_token: r.refresh_token,
                    ..old
                };
                let (app_c, saved) = (app.clone(), login.clone());
                crate::util::blocking(move || save_login(&app_c, &saved)).await?;
                live().login = Some(login);
            }
            let token = r.id_token.token.clone();
            live().id_token = Some(r.id_token);
            Ok(token)
        }
        Err(AuthError::SessionEnded) => {
            let sentence = AuthError::SessionEnded.sentence();
            log::info!("DATA_HAVEN: Firebase no longer takes the stored sign-in");
            let app_c = app.clone();
            let _ = crate::util::blocking(move || {
                secrets::delete(&app_c, Secret::CloudLogin);
                Ok(())
            })
            .await;
            let mut l = live();
            l.login = None;
            l.id_token = None;
            l.fail(sentence.clone(), false);
            Err(sentence)
        }
        Err(e) => {
            log::info!("DATA_HAVEN: token refresh failed: {}", e.sentence());
            Err(e.sentence())
        }
    }
}

/// With a stored sign-in, check in the background that Firebase still takes
/// it, so the section shows the truth after a restart.
fn spawn_check(app: &AppHandle) {
    if live().login.is_none() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = id_token(&app).await;
    });
}

// ---- Sign-in ----

const NOT_CONFIGURED: &str = "Neon Strider was built without the built-in cloud project.";

/// What ended a wait for Google's redirect.
enum WaitEnd {
    Code(String),
    Failed(AuthError),
    Superseded,
    ListenerFailed,
}

/// Wait for Google's redirect carrying this sign-in's `state`, answering
/// anything else with a short page and waiting on.
fn wait_for_callback(server: Server, generation: u64, state: &str) -> WaitEnd {
    let deadline = Instant::now() + AUTH_TIMEOUT;
    loop {
        if GENERATION.load(Ordering::SeqCst) != generation {
            return WaitEnd::Superseded;
        }
        if Instant::now() >= deadline {
            return WaitEnd::Failed(AuthError::TimedOut);
        }
        let request = match server.recv_timeout(LISTEN_TICK) {
            Ok(Some(r)) => r,
            Ok(None) => continue,
            Err(e) => {
                log::warn!("DATA_HAVEN: the sign-in listener failed: {}", e);
                return WaitEnd::ListenerFailed;
            }
        };
        let Ok(url) = Url::parse(&format!("http://127.0.0.1{}", request.url())) else {
            let _ = request.respond(Response::from_string("Bad request").with_status_code(400));
            continue;
        };
        match google::classify_callback(&url, state) {
            google::Callback::Code(code) => {
                let _ = request.respond(Response::from_string(
                    "Google sign-in is done. Close the browser tab and go back to Neon Strider.",
                ));
                return WaitEnd::Code(code);
            }
            google::Callback::Refused(e) => {
                let _ = request.respond(Response::from_string(
                    "Google sign-in did not finish. Close the browser tab and go back to Neon Strider.",
                ));
                return WaitEnd::Failed(e);
            }
            google::Callback::Ignored => {
                let _ = request.respond(
                    Response::from_string(
                        "Neon Strider is not waiting for a sign-in. Use SIGN IN WITH GOOGLE in Neon Strider to try again.",
                    )
                    .with_status_code(400),
                );
            }
        }
    }
}

/// Open Google's sign-in in the browser. Returns once the browser is open;
/// the exchange and its outcome follow in the background (`last_result`).
pub async fn sign_in(app: &AppHandle) -> Result<(), String> {
    if !ENABLED.load(Ordering::Relaxed) {
        return Err("Switch DATA_HAVEN on in Labs first.".to_string());
    }
    if own().is_some() {
        return Err("Sign in with your email and password on your own project.".to_string());
    }
    let cfg = project().ok_or(NOT_CONFIGURED)?;
    let client = cfg.google.clone().ok_or(NOT_CONFIGURED)?;
    if live().login.is_some() {
        return Err("DATA_HAVEN is already signed in.".to_string());
    }

    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    // Port 0: the OS picks a free port, and Google takes any loopback port
    // for a desktop client, so no fixed port can be taken by another app.
    let server = Server::http("127.0.0.1:0").map_err(|e| {
        log::warn!("DATA_HAVEN: could not open the sign-in listener: {}", e);
        "Could not open a local port for the Google sign-in.".to_string()
    })?;
    let port = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .ok_or("Could not open a local port for the Google sign-in.")?;
    let redirect = google::redirect_uri(port);
    let state = pkce::new_state();
    let verifier = pkce::new_verifier();
    let url = google::authorize_url(
        &client.client_id,
        &redirect,
        &state,
        &pkce::challenge_s256(&verifier),
    );
    {
        use tauri_plugin_opener::OpenerExt;
        app.opener()
            .open_url(url.as_str(), None::<&str>)
            .map_err(|e| {
                log::warn!("DATA_HAVEN: could not open the browser: {}", e);
                "Could not open the browser.".to_string()
            })?;
    }
    {
        let mut l = live();
        l.signing_in = true;
        l.error = None;
    }
    log::info!("DATA_HAVEN: Google sign-in opened in the browser");

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let waited =
            crate::util::blocking(move || Ok(wait_for_callback(server, generation, &state)))
                .await
                .unwrap_or(WaitEnd::ListenerFailed);
        let outcome = match waited {
            WaitEnd::Superseded => {
                log::info!("DATA_HAVEN: sign-in replaced or cancelled");
                return;
            }
            WaitEnd::ListenerFailed => Err((
                "The local listener for the Google sign-in stopped.".to_string(),
                false,
            )),
            WaitEnd::Failed(e) => Err((e.sentence(), e.not_allowed())),
            WaitEnd::Code(code) => finish(&app, &cfg, &client, &code, &verifier, &redirect).await,
        };
        if GENERATION.load(Ordering::SeqCst) != generation {
            log::info!("DATA_HAVEN: sign-in replaced or cancelled");
            return;
        }
        let mut l = live();
        l.signing_in = false;
        match outcome {
            Ok((login, token)) => {
                log::info!("DATA_HAVEN: signed in");
                l.login = Some(login);
                l.id_token = Some(token);
                l.error = None;
                l.record(true, "Signed in to DATA_HAVEN.".to_string());
                backup::wake();
                sync::wake();
            }
            Err((message, not_allowed)) => {
                log::info!("DATA_HAVEN: sign-in failed: {}", message);
                l.fail(message, not_allowed);
            }
        }
    });
    Ok(())
}

/// Google code to Google ID token to Firebase sign-in, then the refresh
/// token into the credential store.
async fn finish(
    app: &AppHandle,
    cfg: &config::ProjectConfig,
    client: &config::GoogleClient,
    code: &str,
    verifier: &str,
    redirect: &str,
) -> Result<(Login, IdToken), (String, bool)> {
    let fail = |e: AuthError| (e.sentence(), e.not_allowed());
    let http = cloud::http_client();
    let google_id = google::exchange_code(&http, client, code, verifier, redirect)
        .await
        .map_err(fail)?;
    let signed = firebase::sign_in_with_google(&http, cfg, &google_id, crate::util::now_ms)
        .await
        .map_err(fail)?;
    let login = Login {
        refresh_token: signed.refresh_token,
        uid: signed.uid,
        email: signed.email,
        project_id: cfg.project_id.clone(),
    };
    let (app_c, saved) = (app.clone(), login.clone());
    crate::util::blocking(move || save_login(&app_c, &saved))
        .await
        .map_err(|e| (e, false))?;
    Ok((login, signed.id_token))
}

/// Stop waiting for the browser.
pub fn cancel_sign_in() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    live().signing_in = false;
}

/// Forget the sign-in: the stored refresh token and the ID token in memory.
/// Blocking.
pub fn sign_out(app: &AppHandle) -> Result<(), String> {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    secrets::delete(app, Secret::CloudLogin);
    let mut l = live();
    l.signing_in = false;
    l.login = None;
    l.id_token = None;
    l.error = None;
    l.record(true, "Signed out of DATA_HAVEN.".to_string());
    log::info!("DATA_HAVEN: signed out");
    Ok(())
}

// ---- The user's own project (#568) ----

/// The QR code of a project's config, as rows of `0` and `1`. Medium error
/// correction: a phone camera reads it off a screen at an angle.
fn qr_rows(p: &config::OwnProject) -> Vec<String> {
    let Ok(code) =
        qrcode::QrCode::with_error_correction_level(p.qr_payload().as_bytes(), qrcode::EcLevel::M)
    else {
        return Vec::new();
    };
    let width = code.width();
    code.to_colors()
        .chunks(width)
        .map(|row| {
            row.iter()
                .map(|c| if *c == qrcode::Color::Dark { '1' } else { '0' })
                .collect()
        })
        .collect()
}

fn own_state(project: config::OwnProject) -> OwnState {
    OwnState {
        qr: qr_rows(&project),
        project,
        testing: false,
        test: None,
    }
}

/// Forget the sign-in: a sign-in belongs to one project. Blocking.
fn forget_login(app: &AppHandle) {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    secrets::delete(app, Secret::CloudLogin);
    let mut l = live();
    l.signing_in = false;
    l.login = None;
    l.id_token = None;
    l.error = None;
}

/// USE YOUR OWN PROJECT: check the pasted web config and use it. Signs out
/// of the project used before. Blocking.
pub fn set_project(app: &AppHandle, text: &str) -> Result<String, String> {
    let project = config::OwnProject::parse(text)?;
    let json = serde_json::to_string(&project).map_err(|e| e.to_string())?;
    persistence::write_setting(app, KEY_PROJECT, &json)?;
    let id = project.project_id.clone();
    *own() = Some(own_state(project));
    forget_login(app);
    log::info!("DATA_HAVEN: using the user's own Firebase project");
    Ok(format!("DATA_HAVEN uses your project {id}."))
}

/// USE BUILT-IN: back to the built-in project. Signs out. Blocking.
pub fn use_built_in(app: &AppHandle) -> Result<(), String> {
    persistence::delete_setting(app, KEY_PROJECT)?;
    *own() = None;
    forget_login(app);
    log::info!("DATA_HAVEN: using the built-in project");
    Ok(())
}

/// TEST: check the own project, signed in to it when it is (for the
/// own-data check). The result shows in `project.test`.
pub async fn test_project(app: &AppHandle) -> Result<(), String> {
    let project = {
        let mut o = own();
        let state = o.as_mut().ok_or("Paste your project's web config first.")?;
        state.testing = true;
        state.project.clone()
    };
    let signed_in = match backup_target_any() {
        Some(uid) => id_token(app).await.ok().map(|t| (uid, t)),
        None => None,
    };
    let checks = check::run(
        &cloud::http_client(),
        &project,
        signed_in.as_ref().map(|(u, t)| (u.as_str(), t.as_str())),
    )
    .await;
    log::info!(
        "DATA_HAVEN: TEST found {} of {} checks passing",
        checks
            .iter()
            .filter(|c| c.state == check::ProjectCheckState::Ok)
            .count(),
        checks.len()
    );
    if let Some(state) = own().as_mut().filter(|s| s.project == project) {
        state.testing = false;
        state.test = Some(checks);
    }
    Ok(())
}

/// The signed-in uid for the project in use, whatever the Labs switch.
fn backup_target_any() -> Option<String> {
    let cfg = project()?;
    let l = live();
    l.login
        .as_ref()
        .filter(|l| l.project_id == cfg.project_id)
        .map(|l| l.uid.clone())
}

/// Email and password sign-in to the user's own project. Only the Firebase
/// refresh token is kept (`secrets.rs`); the password is dropped here.
pub async fn sign_in_email(app: &AppHandle, email: &str, password: Password) -> Result<(), String> {
    if !ENABLED.load(Ordering::Relaxed) {
        return Err("Switch DATA_HAVEN on in Labs first.".to_string());
    }
    let cfg = own()
        .as_ref()
        .map(|o| o.project.config())
        .ok_or("Use your own project first.")?;
    if live().login.is_some() {
        return Err("DATA_HAVEN is already signed in.".to_string());
    }
    let email = email.trim();
    // 254 characters is the longest address email allows (RFC 5321).
    if email.is_empty() || email.len() > 254 || !email.contains('@') {
        return Err("Type the email address of your Firebase account.".to_string());
    }
    if password.0.is_empty() {
        return Err("Type the account's password.".to_string());
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let signed = cloud::firebase::sign_in_with_password(
        &cloud::http_client(),
        &cfg,
        email,
        &password.0,
        crate::util::now_ms,
    )
    .await;
    drop(password);
    let signed = signed.map_err(|e| {
        log::info!("DATA_HAVEN: email sign-in failed: {}", e.sentence());
        e.sentence()
    })?;
    if GENERATION.load(Ordering::SeqCst) != generation {
        return Err("DATA_HAVEN's sign-in changed meanwhile.".to_string());
    }
    let login = Login {
        refresh_token: signed.refresh_token,
        uid: signed.uid,
        email: signed.email,
        project_id: cfg.project_id.clone(),
    };
    let (app_c, saved) = (app.clone(), login.clone());
    crate::util::blocking(move || save_login(&app_c, &saved)).await?;
    {
        let mut l = live();
        l.login = Some(login);
        l.id_token = Some(signed.id_token);
        l.error = None;
        l.record(true, "Signed in to DATA_HAVEN.".to_string());
    }
    log::info!("DATA_HAVEN: signed in with email");
    backup::wake();
    sync::wake();
    Ok(())
}

/// Open docs/cloud-setup.md, the guide to a project of one's own.
pub fn open_setup_guide(app: &AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(SETUP_GUIDE_URL, None::<&str>)
        .map_err(|e| {
            log::warn!("DATA_HAVEN: could not open the setup guide: {}", e);
            "Could not open the browser.".to_string()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login() -> Login {
        Login {
            refresh_token: "r".into(),
            uid: "u".into(),
            email: "a@b.c".into(),
            project_id: "p".into(),
        }
    }

    #[test]
    fn the_account_state_follows_its_parts() {
        let mut l = Live::new();
        l.device_name = "Desk PC".into();
        assert_eq!(account(false, &l), DataHavenAccount::NotConfigured);
        assert_eq!(account(true, &l), DataHavenAccount::SignedOut);
        l.fail("No.".into(), true);
        assert_eq!(
            account(true, &l),
            DataHavenAccount::Error {
                message: "No.".into(),
                not_allowed: true
            }
        );
        l.signing_in = true;
        assert_eq!(account(true, &l), DataHavenAccount::SigningIn);
        l.signing_in = false;
        l.login = Some(login());
        assert_eq!(
            account(true, &l),
            DataHavenAccount::SignedIn {
                email: "a@b.c".into(),
                device_name: "Desk PC".into()
            }
        );
    }

    #[test]
    fn results_always_move_forward() {
        let mut l = Live::new();
        l.record(true, "a".into());
        let first = l.last_result.clone().unwrap().at_ms;
        l.record(false, "b".into());
        assert!(l.last_result.unwrap().at_ms > first);
    }

    #[test]
    fn the_snapshot_reads_as_tagged_json() {
        let json = serde_json::to_value(DataHavenAccount::SignedIn {
            email: "a@b.c".into(),
            device_name: "PC".into(),
        })
        .unwrap();
        assert_eq!(json["state"], "signed_in");
        assert_eq!(
            serde_json::to_value(DataHavenAccount::NotConfigured).unwrap()["state"],
            "not_configured"
        );
    }

    #[test]
    fn a_password_never_shows_in_debug_or_serialized_output() {
        let p = Password::new("hunter2");
        assert_eq!(format!("{p:?}"), "Password(hidden)");
        assert_eq!(serde_json::to_string(&p).unwrap(), "\"\"");
        let read: Password = serde_json::from_str("\"hunter2\"").unwrap();
        assert!(read == p);
    }

    #[test]
    fn the_qr_code_is_a_square_of_the_config() {
        let p = config::OwnProject {
            project_id: "my-walks-1234".into(),
            api_key: "AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q".into(),
            app_id: "1:123456789012:web:0a1b2c3d4e5f6a7b".into(),
            database_id: "(default)".into(),
        };
        let rows = qr_rows(&p);
        assert!(rows.len() >= 21);
        assert!(rows.iter().all(|r| r.len() == rows.len()));
        // The finder pattern's top row.
        assert!(rows[0].starts_with("1111111"));
    }

    #[test]
    fn the_stored_login_keeps_its_names() {
        let json = serde_json::to_value(login()).unwrap();
        assert_eq!(json["refreshToken"], "r");
        assert_eq!(json["projectId"], "p");
    }
}

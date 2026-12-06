//! The phone's DATA_HAVEN (#556) and BIO_FEED (#557): the account, the pull
//! of every device's walks into the phone's database, History's totals, and
//! the walks BIO_FEED hands to Health Connect.
//!
//! The phone uses the desktop's cloud code (`cloud/`): the same project
//! config sources (the built-in project from the app's build config, or the
//! user's own scanned from the desktop's SHOW QR), the same Firebase Auth
//! REST calls (a Google ID token from Android's Credential Manager through
//! `signInWithIdp`, or email and password), the same token refresh, and the
//! same merge of a pulled walk into neon-core's database (`cloud::pull`).
//! Kotlin moves bytes only: it asks Google for the ID token, keeps the stored
//! sign-in in Android Keystore-backed storage through [`Secrets`], and
//! writes the records Health Connect takes.
//!
//! Nothing syncs until the account is signed in. BIO_FEED is a setting of
//! its own ([`KEY_BIO_FEED`]), off by default.
//!
//! The phone's own walks (#559, `pocket_walks.rs`) wait in the desktop's
//! outbox (`cloud::outbox`) and each pass sends them first
//! ([`push_pass`]), with the desktop's documents, rows and backoff, so a
//! phone walk reaches the PC's History as a PC walk reaches the phone's.
//!
//! The programs sync both ways (#560, [`programs_pass`]): the desktop's
//! documents and its last-writer-wins plan (`cloud::items`), so a program
//! edited on the PC shows on the phone and one edited on the phone on the
//! PC. The treadmill profiles sync the same way (#561), so GROUND_TRUTH's
//! points saved on the phone reach the PC. The phone writes its walks, its
//! programs and its treadmill profiles to Firestore, nothing else.
//!
//! **Reads on the free plan.** An idle pass costs 5 reads (device names,
//! walks, treadmill profiles, the profile, programs); at one pass every 5
//! minutes while the app is on screen, even a whole day on screen is 1,440
//! reads. [`READS_PER_DAY`] caps
//! the phone at a quarter of the plan's 50,000: the desktop caps itself at
//! half, which leaves the last quarter for other PCs.
//!
//! Tokens, the password and the email are never logged. The types that hold
//! a token do not implement `Debug`.

use crate::cloud::config::{OwnProject, ProjectConfig};
use crate::cloud::firebase::{IdToken, Refreshed, SignIn};
use crate::cloud::firestore::{self, Doc, ReadError, Target, Transport, WriteError};
use crate::cloud::items::{self, Remote, Step, Synced};
use crate::cloud::programs::{
    name_key, place_program, program_content, program_fields, program_from_doc, program_tombstone,
    KEY_PROGRAMS_CURSOR, KIND_PROGRAM,
};
use crate::cloud::treadmills::{self, KEY_TREADMILLS_CURSOR};
use crate::cloud::{outbox, pull, AuthError, Login};
use crate::maintenance::{self, MaintenanceBasis};
use crate::persistence::{self, Sample, Session, SESSION_COLS};
use crate::pocket_strava::{self, FieldKind, WaitRule, WalkStrava};
use crate::programs::{self, Program};
use crate::strava_plan::{self, Naming};
use crate::strava_template::Templates;
use chrono::{DateTime, Datelike, Days, Local, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

/// Settings key: the maximum heart rate was set on the phone and waits to go
/// up with the profile (`maxHeartRate`, #561).
pub const KEY_MAX_BPM_DIRTY: &str = "phone_max_heart_rate_dirty";
/// Settings key: MARK SERVICED was pressed on the phone and the service date
/// waits to go up with the profile (`beltServiceAtMs`, #561).
pub const KEY_BELT_SERVICE_DIRTY: &str = "phone_belt_service_dirty";
/// Settings key: DAILY_QUOTA's km target, the PC's key, taken from the
/// profile (`dailyQuotaKm`) for the phone's DAILY_TOTAL widget (#564).
pub const KEY_QUOTA_KM: &str = "daily_quota_km";
/// DAILY_QUOTA's range, as the PC's `daily_quota.rs` and the rules hold it.
const QUOTA_MIN_KM: f64 = 0.5;
const QUOTA_MAX_KM: f64 = 60.0;
/// Settings the PC syncs in the profile that the phone shows, stored under
/// the PC's keys: the belt reminder's (the service date goes both ways
/// apart) and DAILY_QUOTA's target.
const SHARED_FIELDS: &[(&str, &str, FieldKind)] = &[
    (
        "beltReminderKm",
        maintenance::KEY_INTERVAL_KM,
        FieldKind::Number,
    ),
    (
        "beltReminderDays",
        maintenance::KEY_INTERVAL_DAYS,
        FieldKind::Int,
    ),
    ("beltReminderBasis", maintenance::KEY_BASIS, FieldKind::Text),
    (
        "beltReminderHours",
        maintenance::KEY_INTERVAL_HOURS,
        FieldKind::Number,
    ),
    // DAILY_QUOTA, for the DAILY_TOTAL widget (#564).
    ("dailyQuotaKm", KEY_QUOTA_KM, FieldKind::Number),
];
/// Settings key: DATA_HAVEN's old Labs switch (the desktop's key, each device
/// its own), read once at start-up and then deleted. "false" with a sign-in
/// kept is a user who signed in and switched DATA_HAVEN off (the switch kept
/// the sign-in): that sign-in is dropped, so sync never resumes without a
/// new sign-in. Unset or "true" changes nothing.
pub const KEY_OLD_LABS: &str = "labs_data_haven";
/// Settings key: the user's own project (#568), as JSON, while it is in use.
pub const KEY_PROJECT: &str = "data_haven_project";
/// Settings key: this install's random id (`sourceDeviceId`).
pub const KEY_DEVICE_ID: &str = "data_haven_device_id";
/// Settings key: BIO_FEED, "true" when on. Off by default.
pub const KEY_BIO_FEED: &str = "bio_feed_enabled";
/// Settings key: the walks waiting for Health Connect, as JSON.
const KEY_BIO_FEED_QUEUE: &str = "bio_feed_queue";
/// Settings key: the last walk Health Connect took, as JSON.
const KEY_BIO_FEED_LAST: &str = "bio_feed_last";
/// Settings key: the Strava title template, as the desktop names it. The
/// phone takes it from the profile the desktop syncs (`stravaTitleTemplate`),
/// so a walk in Health Connect has the title it has on Strava.
pub const KEY_TITLE_TEMPLATE: &str = "strava_title_template";
/// The stored sign-in's key in [`Secrets`], the desktop's entry name.
pub const SECRET_LOGIN: &str = "dataHavenLogin";

/// Walks read per query. 100 keeps a page's reply small (a session document
/// is under 1 KB) and a pass short, as on the desktop.
const PAGE: u32 = 100;
/// Pages one pass reads. A first pull of a long history carries on at the
/// next pass, so one pass never holds the phone's network for long.
const MAX_PAGES: u32 = 5;
/// A query re-reads the last 10 minutes before its cursor, so a document
/// written by a device whose clock runs up to 10 minutes behind is still
/// found (the desktop's `CLOCK_SLACK_MS`).
const CLOCK_SLACK_MS: i64 = 10 * 60 * 1000;
/// The most document reads the phone spends in a day: a quarter of the free
/// plan's 50,000 (the module comment has the sum).
pub const READS_PER_DAY: u32 = 12_500;
/// Outbox rows one pass sends at most, as the desktop's backup worker: a
/// sign-out between passes is seen soon, and the next pass carries on.
const MAX_PUSH: usize = 20;
/// Walks History lists at most. Two years of three walks a day; an older
/// walk stays in the database and in the totals.
pub const HISTORY_LIMIT: u32 = 2_000;

const OVER_BUDGET: &str =
    "DATA_HAVEN used the phone's share of today's free reads, so sync goes on tomorrow.";
const NOT_CONFIGURED: &str = "Scan your own project's code from the PC first.";
const SIGNED_OUT: &str = "DATA_HAVEN is signed out.";
const NOT_SAVED: &str = "The phone's secure storage did not keep the sign-in.";

/// Bumped whenever a pass wrote another device's copy of a treadmill
/// profile into the phone's database. The phone's deck (`pocket.rs`, the
/// same process) loads it again once its belt is still.
static TREADMILLS_REV: AtomicU32 = AtomicU32::new(0);

/// How many times treadmill profiles changed here since the app started.
pub fn treadmills_rev() -> u32 {
    TREADMILLS_REV.load(Ordering::Relaxed)
}

/// Bumped whenever a pass changed the profile's settings the phone's deck
/// reads (the maximum heart rate, #581), so it reads them again.
static PROFILE_REV: AtomicU32 = AtomicU32::new(0);

/// How many times the profile's deck settings changed here since the app
/// started.
pub fn profile_rev() -> u32 {
    PROFILE_REV.load(Ordering::Relaxed)
}

/// Bumped whenever a pass changed the phone's programs, so the phone's deck
/// (`pocket.rs`, the same process) reads them again.
static PROGRAMS_REV: AtomicU32 = AtomicU32::new(0);

/// How many times a pass changed the programs since the app started.
pub fn programs_rev() -> u32 {
    PROGRAMS_REV.load(Ordering::Relaxed)
}

/// The program running on the phone's deck (its id), 0 for none: a deletion
/// from another device waits until it ends, as on the desktop.
static RUNNING_PROGRAM: AtomicU32 = AtomicU32::new(0);

/// The phone's deck says which program runs (`pocket.rs`, each beat).
pub fn set_running_program(id: Option<u32>) {
    RUNNING_PROGRAM.store(id.unwrap_or(0), Ordering::Relaxed);
}

fn running_program() -> Option<u32> {
    Some(RUNNING_PROGRAM.load(Ordering::Relaxed)).filter(|id| *id > 0)
}

/// The treadmill the phone's deck is busy with (its key): the belt runs, a
/// walk is open or GROUND_TRUTH measures. Another device's copy of it waits
/// for a still belt, as on the desktop (`pull_waits` there).
static BUSY_TREADMILL: Mutex<Option<String>> = Mutex::new(None);

/// The phone's deck says which treadmill it is busy with (`pocket.rs`, each beat).
pub fn set_busy_treadmill(key: Option<String>) {
    *BUSY_TREADMILL.lock().unwrap_or_else(|e| e.into_inner()) = key;
}

fn busy_treadmill() -> Option<String> {
    BUSY_TREADMILL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Tests: a pass wrote a treadmill profile.
#[cfg(any(test, feature = "test-support"))]
pub fn note_treadmills_changed() {
    TREADMILLS_REV.fetch_add(1, Ordering::Relaxed);
}

/// Where the phone's database is. The app's is neon-core's shared connection
/// on its file; tests use an in-memory one.
pub trait Store {
    fn db<T>(&self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T, String>;
}

/// Android Keystore-backed storage for the stored sign-in.
pub trait Secrets {
    fn get(&self, key: &str) -> Option<String>;
    /// False when the store refused the value.
    fn put(&self, key: &str, value: &str) -> bool;
    fn delete(&self, key: &str);
}

/// Where the account stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum HavenAccount {
    /// No project to sign in to: a build without the built-in project and
    /// no project of the user's own.
    NotConfigured,
    SignedOut,
    SignedIn,
}

/// Which project is in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum HavenProject {
    None,
    BuiltIn,
    Own,
}

/// What the phone shows of DATA_HAVEN and BIO_FEED.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HavenView {
    pub account: HavenAccount,
    pub project: HavenProject,
    /// The build carries the built-in project (Google sign-in).
    pub built_in: bool,
    /// The user's own project's ID while it is in use.
    pub own_project_id: Option<String>,
    /// The signed-in account's email, for the account section only.
    pub email: Option<String>,
    pub syncing: bool,
    /// When the last pass finished, in one sentence.
    pub sync_line: Option<String>,
    /// The last failure, in one sentence, until the next pass or sign-in.
    pub error: Option<String>,
    /// Walks from other devices kept here.
    pub pulled_walks: u32,
    /// The phone's walks, edits and deletes waiting to upload.
    pub upload_waiting: u32,
    /// Changes whenever a pull changed the walks here (History reloads).
    pub walks_rev: u32,
    pub bio_feed_on: bool,
    /// Walks waiting for Health Connect.
    pub bio_feed_waiting: u32,
    /// The last walk Health Connect took, in one sentence.
    pub bio_feed_last: Option<String>,
}

/// One walk in History.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct WalkRow {
    pub cloud_id: String,
    pub start_ms: i64,
    pub duration_s: i64,
    pub distance_m: f64,
    pub steps: f64,
    pub calories: f64,
    /// Average speed, km/h; 0 when unknown.
    pub avg_speed_kmh: f64,
    /// ALTITUDE_GAIN: metres climbed.
    pub climb_m: f64,
    /// The device that recorded it; empty while its name is unknown.
    pub from_device: String,
    /// Recorded on the phone itself (#559).
    pub recorded_here: bool,
    /// On Strava, waiting for the phone's auto-sync, or neither (#582).
    pub strava: WalkStrava,
}

/// DAILY_TOTAL and this week's totals over every walk here.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HavenTotals {
    pub today_m: f64,
    pub today_s: i64,
    /// From Monday 00:00, local time.
    pub week_m: f64,
    pub week_s: i64,
    pub week_walks: u32,
    /// LIFETIME_ODOMETER: every walk here, metres.
    pub lifetime_m: f64,
    /// The last 7 local days, oldest first and today last, metres each:
    /// the week widget's bars (#564).
    pub days_m: Vec<f64>,
    /// DAILY_QUOTA's km target the PC syncs (`dailyQuotaKm`), none while off.
    pub quota_km: Option<f64>,
}

/// One program for the home screen's quick start widget (#564).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ProgramPick {
    pub id: u32,
    pub name: String,
    /// The program run last (LAST_RUN).
    pub last_run: bool,
    /// The Programs row's line: "10 min · 4.0 km/h · 5.0% · ≈0.7 km".
    pub detail: String,
    /// PROGRAM_TALLY (#583), counted as the PC counts it: joined walks that ran it.
    pub walks: u32,
    /// Metres of those walks.
    pub meters: f64,
    /// End of the newest of them; none for a program never run.
    pub last_end_ms: Option<i64>,
}

/// One heart rate reading of a walk.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HeartReading {
    pub at_ms: i64,
    pub bpm: u32,
}

/// A stretch of a walk at moderate (3+ METs) or vigorous (6+ METs) effort,
/// whole minutes from the walk's start. Health Connect's activity intensity,
/// which apps such as Cadence read to tell a hard walk from a stroll.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct IntensitySpan {
    pub start_ms: i64,
    pub end_ms: i64,
    pub vigorous: bool,
}

/// METs from which a minute is moderate, and vigorous (the WHO and ACSM bands).
pub const MODERATE_METS: f64 = 3.0;
pub const VIGOROUS_METS: f64 = 6.0;

/// The walk's moderate and vigorous stretches: each whole minute from the
/// start takes the mean METs of its samples (a still belt counts as 0), and
/// neighbouring minutes of one band join into one span. A minute with no
/// samples, or a last minute under 30 s, is left out.
pub fn intensity_spans(samples: &[Sample], start_ms: i64, end_ms: i64) -> Vec<IntensitySpan> {
    const MINUTE_MS: i64 = 60_000;
    if end_ms <= start_ms {
        return Vec::new();
    }
    let minutes = ((end_ms - start_ms) + MINUTE_MS - 1) / MINUTE_MS;
    let mut sums = vec![(0.0f64, 0u32); minutes as usize];
    for s in samples {
        let Some(at) = s.timestamp else { continue };
        if at < start_ms || at >= end_ms {
            continue;
        }
        let i = ((at - start_ms) / MINUTE_MS) as usize;
        let mets = crate::engine::walking_mets(s.speed as f64, s.incline as f64);
        sums[i].0 += if mets.is_finite() { mets } else { 0.0 };
        sums[i].1 += 1;
    }
    let mut spans: Vec<IntensitySpan> = Vec::new();
    for (i, (sum, n)) in sums.iter().enumerate() {
        let from = start_ms + i as i64 * MINUTE_MS;
        let to = (from + MINUTE_MS).min(end_ms);
        if *n == 0 || to - from < MINUTE_MS / 2 {
            continue;
        }
        let mean = sum / *n as f64;
        if mean < MODERATE_METS {
            continue;
        }
        let vigorous = mean >= VIGOROUS_METS;
        match spans.last_mut() {
            Some(last) if last.end_ms == from && last.vigorous == vigorous => last.end_ms = to,
            _ => spans.push(IntensitySpan {
                start_ms: from,
                end_ms: to,
                vigorous,
            }),
        }
    }
    spans
}

/// One belt speed reading of a walk, calibrated km/h (0 while the belt is
/// still). Health Connect's speed series.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct SpeedReading {
    pub at_ms: i64,
    pub kmh: f64,
}

/// A stretch of a walk that climbed, whole minutes from the walk's start,
/// with the metres it rose by ALTITUDE_GAIN's rule (`climb.rs`): Health
/// Connect's elevation gained, so an app can tell a climb from a stroll.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct ClimbSpan {
    pub start_ms: i64,
    pub end_ms: i64,
    pub metres: f64,
}

/// A part of a walk, walking or with the belt still: Health Connect's
/// exercise segments (walking and pause).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct WalkSegment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub paused: bool,
}

/// The walk's climbing stretches: each sample's rise (the metres walked
/// since the sample before at its incline, as `climb::climb_over` counts
/// them) goes to its minute from the start, and neighbouring minutes that
/// rose join into one span. The spans' metres add up to the walk's climb
/// over its samples.
pub fn climb_spans(samples: &[Sample], start_ms: i64, end_ms: i64) -> Vec<ClimbSpan> {
    const MINUTE_MS: i64 = 60_000;
    if end_ms <= start_ms {
        return Vec::new();
    }
    let minutes = ((end_ms - start_ms) + MINUTE_MS - 1) / MINUTE_MS;
    let mut rise = vec![0.0f64; minutes as usize];
    let mut last = 0.0f64;
    for s in samples {
        let distance = s.distance as f64;
        let gained = if distance > last {
            crate::climb::rise_m(distance - last, s.incline as f64)
        } else {
            0.0
        };
        last = distance;
        let Some(at) = s.timestamp else { continue };
        if at < start_ms || at >= end_ms || !gained.is_finite() {
            continue;
        }
        rise[((at - start_ms) / MINUTE_MS) as usize] += gained;
    }
    let mut spans: Vec<ClimbSpan> = Vec::new();
    for (i, metres) in rise.iter().enumerate() {
        if *metres <= 0.0 {
            continue;
        }
        let from = start_ms + i as i64 * MINUTE_MS;
        let to = (from + MINUTE_MS).min(end_ms);
        match spans.last_mut() {
            Some(last) if last.end_ms == from => {
                last.end_ms = to;
                last.metres += metres;
            }
            _ => spans.push(ClimbSpan {
                start_ms: from,
                end_ms: to,
                metres: *metres,
            }),
        }
    }
    spans
}

/// How long the belt stays still before the stretch counts as a pause.
pub const PAUSE_MIN_MS: i64 = 10_000;

/// The walk cut into walking and still stretches, end to end over its whole
/// time: a still stretch is samples at 0 km/h for [`PAUSE_MIN_MS`] or more,
/// from its first still sample to the next moving one (or the walk's end).
/// One walking segment for a walk that never stopped.
pub fn walk_segments(samples: &[Sample], start_ms: i64, end_ms: i64) -> Vec<WalkSegment> {
    if end_ms <= start_ms {
        return Vec::new();
    }
    let mut pauses: Vec<(i64, i64)> = Vec::new();
    let mut still_from: Option<i64> = None;
    let close = |from: i64, to: i64, pauses: &mut Vec<(i64, i64)>| {
        if to - from >= PAUSE_MIN_MS {
            pauses.push((from, to));
        }
    };
    for s in samples {
        let Some(at) = s.timestamp else { continue };
        if at < start_ms || at >= end_ms {
            continue;
        }
        let still = s.speed.is_nan() || s.speed <= 0.0;
        match (still, still_from) {
            (true, None) => still_from = Some(at),
            (false, Some(from)) => {
                close(from, at, &mut pauses);
                still_from = None;
            }
            _ => {}
        }
    }
    if let Some(from) = still_from {
        close(from, end_ms, &mut pauses);
    }
    let mut segments = Vec::new();
    let mut at = start_ms;
    for (from, to) in pauses {
        if from > at {
            segments.push(WalkSegment {
                start_ms: at,
                end_ms: from,
                paused: false,
            });
        }
        segments.push(WalkSegment {
            start_ms: from,
            end_ms: to,
            paused: true,
        });
        at = to;
    }
    if at < end_ms {
        segments.push(WalkSegment {
            start_ms: at,
            end_ms,
            paused: false,
        });
    }
    segments
}

/// The session's notes in Health Connect: where the walk came from, the
/// programs it ran and its climb, in plain words.
pub fn walk_notes(session: &Session) -> String {
    let mut lines = vec!["Treadmill walk recorded by Neon Strider.".to_string()];
    let programs: Vec<&str> = if session.program_runs.is_empty() {
        session
            .program_name
            .as_deref()
            .map(|n| n.split(" + ").filter(|n| !n.trim().is_empty()).collect())
            .unwrap_or_default()
    } else {
        session
            .program_runs
            .iter()
            .map(|r| r.name.as_str())
            .collect()
    };
    match programs.len() {
        0 => {}
        1 => lines.push(format!("Program: {}.", programs[0])),
        _ => lines.push(format!("Programs: {}.", programs.join(", "))),
    }
    if session.climb_m >= 0.5 {
        lines.push(format!(
            "Climbed {:.0} m at an average incline of {:.1} %.",
            session.climb_m, session.avg_incline
        ));
    }
    lines.join(" ")
}

/// A walk as BIO_FEED sends it to Health Connect.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct WalkExport {
    /// The walk's id in the cloud, the stem of every record's
    /// `clientRecordId`.
    pub cloud_id: String,
    /// Grows with every change of the walk in the cloud (its `updatedAtMs`),
    /// the records' `clientRecordVersion`, so a resend updates them.
    pub version: i64,
    pub start_ms: i64,
    /// After `start_ms`.
    pub end_ms: i64,
    /// From the Strava title template, as Strava would name the walk.
    pub title: String,
    pub distance_m: f64,
    pub steps: i64,
    /// METABOLIC_BURN, kcal.
    pub calories: f64,
    pub heart: Vec<HeartReading>,
    /// Its moderate and vigorous stretches ([`intensity_spans`]).
    pub active: Vec<IntensitySpan>,
    /// The belt's speed, each reading inside the walk.
    pub speed: Vec<SpeedReading>,
    /// Its climbing stretches ([`climb_spans`]).
    pub climbs: Vec<ClimbSpan>,
    /// Walking and still stretches, end to end ([`walk_segments`]).
    pub segments: Vec<WalkSegment>,
    /// [`walk_notes`].
    pub notes: String,
}

/// What BIO_FEED has to do.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BioFeedWork {
    pub send: Vec<WalkExport>,
    /// Cloud ids of walks deleted since they were sent.
    pub delete: Vec<String>,
}

/// The phone's reads today and whether the last walks page was full.
#[derive(Default)]
pub struct ReadBudget(Mutex<BudgetState>);

#[derive(Default)]
struct BudgetState {
    /// The local day (days since 1970) and the reads spent in it.
    day: i64,
    reads: u32,
    /// The last walks page was full: the next query skips the clock slack,
    /// or it could read the same page for ever.
    page_full: bool,
}

impl ReadBudget {
    fn state(&self) -> std::sync::MutexGuard<'_, BudgetState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Spend `n` reads; false when today's share is gone.
    pub fn spend(&self, n: u32, now_ms: i64) -> bool {
        let day = now_ms.div_euclid(86_400_000);
        let mut s = self.state();
        if s.day != day {
            s.day = day;
            s.reads = 0;
        }
        if s.reads >= READS_PER_DAY {
            return false;
        }
        s.reads = s.reads.saturating_add(n.max(1));
        true
    }
}

/// Why a pass stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum PassError {
    Read(ReadError),
    Write(WriteError),
    OverBudget,
    Db(String),
}

impl PassError {
    pub fn sentence(&self) -> String {
        match self {
            PassError::Read(e) => e.sentence(),
            PassError::Write(e) => e.sentence(),
            PassError::OverBudget => OVER_BUDGET.to_string(),
            PassError::Db(e) => format!("The phone's database refused the sync ({e})."),
        }
    }
}

/// What a pass changed here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PassReport {
    /// Walks added or changed (cloud ids).
    pub upserted: Vec<String>,
    /// Walks another device deleted (cloud ids).
    pub deleted: Vec<String>,
    /// Treadmill profiles that changed here (their ids).
    pub treadmills: Vec<String>,
}

impl PassReport {
    pub fn changed(&self) -> bool {
        !self.upserted.is_empty() || !self.deleted.is_empty()
    }
}

/// What the next request needs for its ID token.
pub enum TokenPlan {
    Ready(String),
    /// Refresh first. `generation` tells a sign-out meanwhile apart.
    Refresh {
        cfg: ProjectConfig,
        refresh_token: String,
        generation: u64,
    },
}

/// The phone's DATA_HAVEN state. The I/O around it is `ffi.rs`'s: it reads
/// what a request needs here, sends it without the lock, and hands the
/// answer back.
pub struct PocketHaven {
    built_in: Option<ProjectConfig>,
    own: Option<OwnProject>,
    login: Option<Login>,
    id_token: Option<IdToken>,
    bio_feed_on: bool,
    syncing: bool,
    last_sync_ms: Option<i64>,
    error: Option<String>,
    walks_rev: u32,
    /// Bumped by every sign-in and sign-out, so an answer to an older
    /// request is dropped.
    generation: u64,
}

fn flag(store: &impl Store, key: &str) -> bool {
    store.db(|c| get_setting(c, key)).ok().flatten().as_deref() == Some("true")
}

fn get_setting(c: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
}

fn put_setting(c: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )
    .map(|_| ())
}

fn delete_setting(c: &Connection, key: &str) -> rusqlite::Result<()> {
    c.execute("DELETE FROM settings WHERE key = ?1", params![key])
        .map(|_| ())
}

impl PocketHaven {
    /// The state as the app starts: the switches and the project from the
    /// database, the sign-in from [`Secrets`] (used only with its project).
    pub fn load(
        built_in: Option<ProjectConfig>,
        store: &impl Store,
        secrets: &impl Secrets,
    ) -> Self {
        let own = store
            .db(|c| get_setting(c, KEY_PROJECT))
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<OwnProject>(&raw).ok());
        let mut h = Self {
            built_in,
            own,
            login: None,
            id_token: None,
            bio_feed_on: flag(store, KEY_BIO_FEED),
            syncing: false,
            last_sync_ms: None,
            error: None,
            walks_rev: 0,
            generation: 0,
        };
        // See `KEY_OLD_LABS`.
        if let Ok(Some(old)) = store.db(|c| get_setting(c, KEY_OLD_LABS)) {
            if old == "false" {
                secrets.delete(SECRET_LOGIN);
                log::info!("DATA_HAVEN left Labs: it was switched off, so its sign-in is dropped");
            }
            if let Err(e) = store.db(|c| delete_setting(c, KEY_OLD_LABS)) {
                log::warn!("DATA_HAVEN: could not drop the old Labs switch: {e}");
            }
        }
        let current = h.project().map(|c| c.project_id);
        h.login = secrets
            .get(SECRET_LOGIN)
            .and_then(|raw| serde_json::from_str::<Login>(&raw).ok())
            .filter(|l| !l.refresh_token.is_empty() && Some(&l.project_id) == current.as_ref());
        h
    }

    /// The project in use: the user's own while set, else the built-in one.
    pub fn project(&self) -> Option<ProjectConfig> {
        self.own
            .as_ref()
            .map(OwnProject::config)
            .or_else(|| self.built_in.clone())
    }

    /// Where the walks are, while the account is signed in.
    pub fn target(&self) -> Option<Target> {
        let cfg = self.project()?;
        let login = self
            .login
            .as_ref()
            .filter(|l| l.project_id == cfg.project_id)?;
        Some(Target {
            project_id: cfg.project_id,
            database_id: cfg.database_id,
            uid: login.uid.clone(),
        })
    }

    pub fn bio_feed_on(&self) -> bool {
        self.bio_feed_on
    }

    pub fn view(&self, store: &impl Store, now: DateTime<Local>) -> HavenView {
        let account = if self.project().is_none() {
            HavenAccount::NotConfigured
        } else if self.target().is_some() {
            HavenAccount::SignedIn
        } else {
            HavenAccount::SignedOut
        };
        let project = match (&self.own, &self.built_in) {
            (Some(_), _) => HavenProject::Own,
            (None, Some(_)) => HavenProject::BuiltIn,
            (None, None) => HavenProject::None,
        };
        let (pulled, waiting, last, uploads) = store
            .db(|c| {
                Ok((
                    pull::pulled_count(c)?,
                    queue(c)?.send.len() as u32,
                    last_sent_line(c)?,
                    outbox::counts(c, None)?.waiting,
                ))
            })
            .unwrap_or((0, 0, None, 0));
        HavenView {
            account,
            project,
            built_in: self.built_in.is_some(),
            own_project_id: self.own.as_ref().map(|o| o.project_id.clone()),
            email: (account == HavenAccount::SignedIn)
                .then(|| self.login.as_ref().map(|l| l.email.clone()))
                .flatten()
                .filter(|e| !e.is_empty()),
            syncing: self.syncing,
            sync_line: self.last_sync_ms.map(|ms| sync_line(ms, now)),
            error: self.error.clone(),
            pulled_walks: pulled,
            upload_waiting: uploads,
            walks_rev: self.walks_rev,
            bio_feed_on: self.bio_feed_on,
            bio_feed_waiting: waiting,
            bio_feed_last: last,
        }
    }

    /// BIO_FEED's switch. From on, each walk that reaches the phone waits for
    /// Health Connect; older walks go with SEND HISTORY.
    pub fn set_bio_feed(&mut self, on: bool, store: &impl Store) -> Result<(), String> {
        store.db(|c| put_setting(c, KEY_BIO_FEED, if on { "true" } else { "false" }))?;
        self.bio_feed_on = on;
        Ok(())
    }

    /// Use the project scanned from the desktop's SHOW QR (#568). A sign-in
    /// to another project ends, since it belongs to that one.
    pub fn use_own(
        &mut self,
        project: OwnProject,
        store: &impl Store,
        secrets: &impl Secrets,
    ) -> Result<(), String> {
        let json = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        store.db(|c| put_setting(c, KEY_PROJECT, &json))?;
        self.own = Some(project);
        self.drop_login_of_another_project(secrets);
        Ok(())
    }

    /// Back to the built-in project.
    pub fn use_built_in(
        &mut self,
        store: &impl Store,
        secrets: &impl Secrets,
    ) -> Result<(), String> {
        store.db(|c| delete_setting(c, KEY_PROJECT))?;
        self.own = None;
        self.drop_login_of_another_project(secrets);
        Ok(())
    }

    fn drop_login_of_another_project(&mut self, secrets: &impl Secrets) {
        let current = self.project().map(|c| c.project_id);
        if self
            .login
            .as_ref()
            .is_some_and(|l| Some(&l.project_id) != current.as_ref())
        {
            self.sign_out(secrets);
        }
        self.error = None;
    }

    /// The project a sign-in goes to, and the generation its answer must
    /// match.
    pub fn sign_in_ready(&self) -> Result<(ProjectConfig, u64), String> {
        let cfg = self.project().ok_or(NOT_CONFIGURED)?;
        Ok((cfg, self.generation))
    }

    /// A sign-in's answer. Only the refresh token is kept, through
    /// [`Secrets`]; the ID token stays in memory.
    pub fn finish_sign_in(
        &mut self,
        cfg: &ProjectConfig,
        generation: u64,
        result: Result<SignIn, AuthError>,
        secrets: &impl Secrets,
    ) -> Result<(), String> {
        if generation != self.generation
            || self.project().map(|c| c.project_id) != Some(cfg.project_id.clone())
        {
            return Err("DATA_HAVEN's sign-in changed meanwhile.".to_string());
        }
        let signed = match result {
            Ok(s) => s,
            Err(e) => {
                let sentence = e.sentence();
                self.error = Some(sentence.clone());
                return Err(sentence);
            }
        };
        let login = Login {
            refresh_token: signed.refresh_token,
            uid: signed.uid,
            email: signed.email,
            project_id: cfg.project_id.clone(),
        };
        let json = serde_json::to_string(&login).map_err(|e| e.to_string())?;
        if !secrets.put(SECRET_LOGIN, &json) {
            self.error = Some(NOT_SAVED.to_string());
            return Err(NOT_SAVED.to_string());
        }
        self.generation += 1;
        self.login = Some(login);
        self.id_token = Some(signed.id_token);
        self.error = None;
        log::info!("DATA_HAVEN: signed in on the phone");
        Ok(())
    }

    /// SIGN OUT: the stored sign-in goes. The walks stay on the phone.
    pub fn sign_out(&mut self, secrets: &impl Secrets) {
        self.generation += 1;
        secrets.delete(SECRET_LOGIN);
        self.login = None;
        self.id_token = None;
        self.error = None;
        self.last_sync_ms = None;
        log::info!("DATA_HAVEN: signed out on the phone");
    }

    /// The ID token for a request, or what refreshing it needs.
    pub fn token_plan(&self, now_ms: i64) -> Result<TokenPlan, String> {
        if let Some(t) = self.id_token.as_ref().filter(|t| t.usable(now_ms)) {
            return Ok(TokenPlan::Ready(t.token.clone()));
        }
        let cfg = self.project().ok_or(NOT_CONFIGURED)?;
        let login = self.login.as_ref().ok_or(SIGNED_OUT)?;
        Ok(TokenPlan::Refresh {
            cfg,
            refresh_token: login.refresh_token.clone(),
            generation: self.generation,
        })
    }

    /// A refresh's answer. A refresh token Firebase no longer takes signs
    /// DATA_HAVEN out; any other failure keeps the sign-in.
    pub fn finish_refresh(
        &mut self,
        generation: u64,
        result: Result<Refreshed, AuthError>,
        secrets: &impl Secrets,
    ) -> Result<String, String> {
        if generation != self.generation {
            return Err("DATA_HAVEN's sign-in changed meanwhile.".to_string());
        }
        match result {
            Ok(r) => {
                if let Some(old) = self.login.clone() {
                    if r.refresh_token != old.refresh_token {
                        let login = Login {
                            refresh_token: r.refresh_token,
                            ..old
                        };
                        if let Ok(json) = serde_json::to_string(&login) {
                            if !secrets.put(SECRET_LOGIN, &json) {
                                log::warn!("DATA_HAVEN: the phone's store refused the new sign-in");
                            }
                        }
                        self.login = Some(login);
                    }
                }
                let token = r.id_token.token.clone();
                self.id_token = Some(r.id_token);
                Ok(token)
            }
            Err(AuthError::SessionEnded) => {
                log::info!("DATA_HAVEN: Firebase no longer takes the phone's sign-in");
                self.sign_out(secrets);
                let sentence = AuthError::SessionEnded.sentence();
                self.error = Some(sentence.clone());
                Err(sentence)
            }
            Err(e) => Err(e.sentence()),
        }
    }

    /// Firestore asked for a fresh sign-in: the next request refreshes.
    pub fn forget_id_token(&mut self) {
        self.id_token = None;
    }

    pub fn start_pass(&mut self) {
        self.syncing = true;
    }

    /// A pass ended: its time or its error, and whether History reloads.
    pub fn finish_pass(&mut self, result: &Result<PassReport, String>, now_ms: i64) {
        self.syncing = false;
        match result {
            Ok(report) => {
                self.last_sync_ms = Some(now_ms);
                self.error = None;
                if report.changed() {
                    self.walks_rev = self.walks_rev.wrapping_add(1);
                }
            }
            Err(e) => {
                log::info!("DATA_HAVEN: the phone's sync failed: {}", e);
                self.error = Some(e.clone());
            }
        }
    }
}

/// "Synced at 14:05." or, on another day, "Synced on 3 Dec at 14:05."
fn sync_line(ms: i64, now: DateTime<Local>) -> String {
    let Some(at) = Local.timestamp_millis_opt(ms).earliest() else {
        return "Synced.".to_string();
    };
    if at.date_naive() == now.date_naive() {
        format!("Synced at {}.", at.format("%H:%M"))
    } else {
        format!(
            "Synced on {} at {}.",
            at.format("%-d %b"),
            at.format("%H:%M")
        )
    }
}

/// This install's id, made once.
pub fn device_id(c: &Connection) -> rusqlite::Result<String> {
    if let Some(id) = get_setting(c, KEY_DEVICE_ID)?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        return Ok(id);
    }
    let id: String = c.query_row(
        "SELECT lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' \
         || substr(lower(hex(randomblob(2))), 2) || '-' \
         || substr('89ab', 1 + (abs(random()) % 4), 1) || substr(lower(hex(randomblob(2))), 2) \
         || '-' || lower(hex(randomblob(6)))",
        [],
        |r| r.get(0),
    )?;
    put_setting(c, KEY_DEVICE_ID, &id)?;
    Ok(id)
}

// ---- The push ----

/// Send the phone's outbox, oldest first, as the desktop's backup worker
/// does (`cloud::outbox`): a walk that reached the cloud is marked backed up,
/// a refused one waits its backoff while the rest go on, and a failure every
/// row would hit (no network, a token Firestore refused, no quota) stops the
/// pass. Returns how many rows went.
pub async fn push_pass<T: Transport, S: Store>(
    t: &T,
    store: &S,
    target: &Target,
    token: &str,
    now_ms: i64,
) -> Result<u32, PassError> {
    let uid = target.uid.clone();
    let device = store
        .db(|c| {
            if outbox::switch_account(c, &uid)? {
                log::info!("DATA_HAVEN: another account, so the phone's walks go up again");
            }
            outbox::device_id(c)
        })
        .map_err(PassError::Db)?;
    let mut sent = 0;
    for _ in 0..MAX_PUSH {
        let next = store
            .db(|c| {
                let Some(row) = outbox::next_due(c, now_ms, true)? else {
                    return Ok(None);
                };
                let prepared = outbox::prepare(c, &row, target, &device, now_ms)?;
                Ok(Some((row, prepared)))
            })
            .map_err(PassError::Db)?;
        let (row, prepared) = match next {
            Some((row, Some(p))) => (row, p),
            // The walk is gone; its row went.
            Some((_, None)) => continue,
            None => break,
        };
        match firestore::send(t, target, token, &prepared.commits).await {
            Ok(writes) => {
                store
                    .db(|c| outbox::uploaded(c, &row, prepared.chunks_after, now_ms))
                    .map_err(PassError::Db)?;
                sent += 1;
                log::info!("DATA_HAVEN: a phone walk backed up ({} writes)", writes);
            }
            Err(e) => {
                let sentence = e.sentence();
                log::info!("DATA_HAVEN: the phone's upload failed: {}", sentence);
                store
                    .db(|c| outbox::failed(c, &row, &sentence, now_ms))
                    .map_err(PassError::Db)?;
                if e.holds_queue() {
                    return Err(PassError::Write(e));
                }
            }
        }
    }
    Ok(sent)
}

// ---- The pull ----

async fn changed<T: Transport>(
    t: &T,
    target: &Target,
    token: &str,
    budget: &ReadBudget,
    collection: &str,
    after_ms: i64,
    now_ms: i64,
) -> Result<Vec<Doc>, PassError> {
    if !budget.spend(1, now_ms) {
        return Err(PassError::OverBudget);
    }
    let docs = firestore::query(
        t,
        target,
        token,
        &firestore::changed_since(collection, after_ms, PAGE),
    )
    .await
    .map_err(PassError::Read)?;
    budget.spend(docs.len().saturating_sub(1) as u32, now_ms);
    Ok(docs)
}

/// One pass: the device names, then the walks changed since the last pass
/// (merged by `cloud::pull`, as on the desktop), then the treadmill profiles
/// (calibration and DECK_PROFILE, #559, both ways since #561), then the
/// profile's Strava settings and maximum heart rate. The phone's walks go up
/// in [`push_pass`].
pub async fn pull_pass<T: Transport, S: Store>(
    t: &T,
    store: &S,
    target: &Target,
    token: &str,
    budget: &ReadBudget,
    now_ms: i64,
) -> Result<PassReport, PassError> {
    let db = |f: &dyn Fn(&mut Connection) -> rusqlite::Result<()>| {
        store.db(|c| f(c)).map_err(PassError::Db)
    };
    let uid = target.uid.clone();

    // Device names, for "recorded on" in History.
    let after = store
        .db(|c| pull::cursor(c, pull::KEY_DEVICES_CURSOR, &uid))
        .map_err(PassError::Db)?;
    let docs = changed(
        t,
        target,
        token,
        budget,
        "devices",
        (after - CLOCK_SLACK_MS).max(0),
        now_ms,
    )
    .await?;
    db(&|c| {
        let mut newest = after;
        for d in &docs {
            if let Some(name) = d.text("name") {
                pull::store_device(c, &d.id, name, d.updated_ms())?;
            }
            newest = newest.max(d.updated_ms());
        }
        pull::set_cursor(c, pull::KEY_DEVICES_CURSOR, &uid, newest)
    })?;

    // Walks.
    let me = store.db(|c| device_id(c)).map_err(PassError::Db)?;
    let mut report = PassReport::default();
    for _ in 0..MAX_PAGES {
        let cursor = store
            .db(|c| pull::cursor(c, pull::KEY_WALKS_CURSOR, &uid))
            .map_err(PassError::Db)?;
        let slack = if budget.state().page_full {
            0
        } else {
            CLOCK_SLACK_MS
        };
        let docs = changed(
            t,
            target,
            token,
            budget,
            "sessions",
            (cursor - slack).max(0),
            now_ms,
        )
        .await?;
        let full = docs.len() as u32 >= PAGE;
        budget.state().page_full = full;
        let mut newest = cursor;
        for doc in &docs {
            if let Some(w) = firestore::walk_from_doc(doc) {
                let plan = store
                    .db(|c| pull::plan_walk(c, &w, &me, None))
                    .map_err(PassError::Db)?;
                match plan {
                    pull::Plan::Skip => {}
                    pull::Plan::Update(id) => {
                        db(&|c| pull::update_walk(c, id, &w))?;
                        report.upserted.push(w.cloud_id.clone());
                    }
                    pull::Plan::Delete(id) => {
                        store
                            .db(|c| pull::delete_walk(c, id))
                            .map_err(PassError::Db)?;
                        report.deleted.push(w.cloud_id.clone());
                    }
                    pull::Plan::Fetch { replace } => {
                        if !budget.spend(1, now_ms) {
                            return Err(PassError::OverBudget);
                        }
                        let (status, body) =
                            firestore::get_doc(t, &target.chunks_url(&w.cloud_id), token)
                                .await
                                .map_err(PassError::Read)?;
                        let chunks =
                            firestore::parse_list(status, &body).map_err(PassError::Read)?;
                        budget.spend(chunks.len().saturating_sub(1) as u32, now_ms);
                        let samples = firestore::samples_from_chunks(&chunks);
                        let count = chunks.len() as u32;
                        store
                            .db(|c| pull::store_walk(c, &w, &samples, count, replace, now_ms))
                            .map_err(PassError::Db)?;
                        report.upserted.push(w.cloud_id.clone());
                    }
                }
            }
            newest = newest.max(doc.updated_ms());
            db(&|c| pull::set_cursor(c, pull::KEY_WALKS_CURSOR, &uid, newest))?;
        }
        if !full {
            break;
        }
    }

    // Treadmill profiles both ways (#561): the calibration, DECK_PROFILE and
    // limits each device keeps for each treadmill.
    report.treadmills = treadmills_pass(t, store, target, token, budget, now_ms).await?;

    // The Strava title template the desktop syncs, for BIO_FEED's titles.
    if !budget.spend(1, now_ms) {
        return Err(PassError::OverBudget);
    }
    let (status, body) = firestore::get_doc(t, &Target::doc_url(&target.user_name()), token)
        .await
        .map_err(PassError::Read)?;
    let profile = firestore::parse_get(status, &body).map_err(PassError::Read)?;
    // With the rest of the PC's Strava settings, for the phone's own
    // uploads (#582): templates, shoe, mute, roll-up and the merge gap.
    db(&|c| {
        for (field, key, kind) in pocket_strava::PROFILE_FIELDS {
            match profile
                .as_ref()
                .and_then(|d| pocket_strava::profile_value(d, field, *kind))
            {
                Some(v) => put_setting(c, key, &v)?,
                None => delete_setting(c, key)?,
            }
        }
        Ok(())
    })?;
    // A maximum heart rate or a service date set on the phone goes up, only
    // those fields, and stays here instead of the profile's older one.
    let stands = send_phone_settings(t, store, target, token, profile.is_some(), now_ms).await?;
    // The belt reminder (#561): its intervals, and the service date unless
    // the phone's own stands; absent, the phone shows no reminder. And
    // DAILY_QUOTA's target for the DAILY_TOTAL widget (#564).
    let service = profile
        .as_ref()
        .and_then(|d| d.int("beltServiceAtMs"))
        .filter(|ms| *ms >= maintenance::MIN_LAST_SERVICE_MS)
        .map(|ms| ms.to_string());
    db(&|c| {
        for (field, key, kind) in SHARED_FIELDS {
            match profile
                .as_ref()
                .and_then(|d| pocket_strava::profile_value(d, field, *kind))
            {
                Some(v) => put_setting(c, key, &v)?,
                None => delete_setting(c, key)?,
            }
        }
        if !stands.service {
            match &service {
                Some(v) => put_setting(c, maintenance::KEY_LAST_SERVICE_MS, v)?,
                None => delete_setting(c, maintenance::KEY_LAST_SERVICE_MS)?,
            }
        }
        Ok(())
    })?;
    if stands.max_bpm {
        return finish_pull(store, report);
    }
    // The maximum heart rate the PC syncs (`maxHeartRate`), for HEART_LINK
    // on the phone; one out of range is left out, as the PC leaves it.
    let max_bpm = profile
        .as_ref()
        .and_then(|d| d.int("maxHeartRate"))
        .and_then(|b| u16::try_from(b).ok())
        .filter(|b| crate::heart_rate::valid_max(*b))
        .map(|b| b.to_string());
    let max_changed = store
        .db(|c| {
            let before = get_setting(c, crate::heart_rate::KEY_MAX_BPM)?;
            if before == max_bpm {
                return Ok(false);
            }
            match &max_bpm {
                Some(b) => put_setting(c, crate::heart_rate::KEY_MAX_BPM, b)?,
                None => delete_setting(c, crate::heart_rate::KEY_MAX_BPM)?,
            }
            Ok(true)
        })
        .map_err(PassError::Db)?;
    if max_changed {
        PROFILE_REV.fetch_add(1, Ordering::Relaxed);
    }
    finish_pull(store, report)
}

/// The end of a pull: BIO_FEED queues what changed.
fn finish_pull<S: Store>(store: &S, report: PassReport) -> Result<PassReport, PassError> {
    // BIO_FEED waits for these.
    let on = store
        .db(|c| get_setting(c, KEY_BIO_FEED))
        .map_err(PassError::Db)?
        .as_deref()
        == Some("true");
    if on && report.changed() {
        store
            .db(|c| queue_changes(c, &report.upserted, &report.deleted))
            .map_err(PassError::Db)?;
    }
    Ok(report)
}

/// Which of the phone's own settings stand this pass instead of the profile's.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Stands {
    max_bpm: bool,
    service: bool,
}

/// MAX and MARK SERVICED on the phone: `maxHeartRate` and `beltServiceAtMs`
/// written into the profile with an update mask (the rules' fields, the rest
/// of the profile kept), then the marks cleared. The PC takes them as a
/// profile change from another device. With no profile in the cloud yet they
/// wait for the PC's first one, since a profile of these fields alone would
/// read on the PC as every other setting cleared.
async fn send_phone_settings<T: Transport, S: Store>(
    t: &T,
    store: &S,
    target: &Target,
    token: &str,
    profile_exists: bool,
    now_ms: i64,
) -> Result<Stands, PassError> {
    let (bpm_dirty, max, service_dirty, service) = store
        .db(|c| {
            Ok((
                get_setting(c, KEY_MAX_BPM_DIRTY)?.is_some(),
                get_setting(c, crate::heart_rate::KEY_MAX_BPM)?,
                get_setting(c, KEY_BELT_SERVICE_DIRTY)?.is_some(),
                get_setting(c, maintenance::KEY_LAST_SERVICE_MS)?,
            ))
        })
        .map_err(PassError::Db)?;
    if !bpm_dirty && !service_dirty {
        return Ok(Stands::default());
    }
    if !profile_exists {
        return Ok(Stands {
            max_bpm: bpm_dirty,
            service: service_dirty,
        });
    }
    let max = max
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|b| bpm_dirty && crate::heart_rate::valid_max(*b));
    let service = service
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|ms| service_dirty && *ms >= maintenance::MIN_LAST_SERVICE_MS);
    if max.is_some() || service.is_some() {
        let mut f = serde_json::Map::new();
        f.insert("uid".into(), serde_json::json!(target.uid));
        if let Some(bpm) = max {
            f.insert("maxHeartRate".into(), serde_json::json!(bpm));
        }
        if let Some(ms) = service {
            f.insert("beltServiceAtMs".into(), serde_json::json!(ms));
        }
        f.insert("updatedAtMs".into(), serde_json::json!(now_ms.max(0)));
        let write = firestore::Write::Patch {
            name: target.user_name(),
            fields: firestore::fields_of(&f),
        };
        firestore::send(t, target, token, &[vec![write]])
            .await
            .map_err(PassError::Write)?;
        log::info!("DATA_HAVEN: settings set on the phone sent");
    }
    store
        .db(|c| {
            delete_setting(c, KEY_MAX_BPM_DIRTY)?;
            delete_setting(c, KEY_BELT_SERVICE_DIRTY)
        })
        .map_err(PassError::Db)?;
    Ok(Stands {
        max_bpm: max.is_some(),
        service: service.is_some(),
    })
}

// ---- The belt reminder (#561) ----

/// The belt reminder on the phone: the PC's, over every walk here.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct BeltReminder {
    pub due: bool,
    /// The larger of the usage and time shares; 1 or more is due.
    pub progress: f32,
    /// Belt hours count instead of distance.
    pub by_hours: bool,
    pub distance_since_km: f32,
    pub interval_km: f32,
    pub hours_since: f32,
    pub interval_hours: f32,
    pub days_since: u32,
    /// 0 is no time limit.
    pub interval_days: u32,
    /// What counts against what, in one line: "142 of 200 km · 41 of 90 days".
    pub line: String,
    /// MARK SERVICED pressed here, waiting for the next sync.
    pub waiting: bool,
}

/// The belt reminder, or none until the PC's service date reached the phone.
pub fn belt_reminder(c: &Connection, now_ms: i64) -> rusqlite::Result<Option<BeltReminder>> {
    let Some(service) = get_setting(c, maintenance::KEY_LAST_SERVICE_MS)? else {
        return Ok(None);
    };
    let (cfg, first_run) = maintenance::config_from_raw(
        Some(&service),
        get_setting(c, maintenance::KEY_INTERVAL_KM)?.as_deref(),
        get_setting(c, maintenance::KEY_INTERVAL_DAYS)?.as_deref(),
        get_setting(c, maintenance::KEY_BASIS)?.as_deref(),
        get_setting(c, maintenance::KEY_INTERVAL_HOURS)?.as_deref(),
        now_ms,
    );
    if first_run {
        return Ok(None);
    }
    // The open walk is in the database too (`pocket_walks`), so it counts.
    let (m, s) = persistence::usage_since_on(c, cfg.last_service_ms, None)?;
    let snap = maintenance::compute(&cfg, m, s, 0.0, 0, now_ms);
    let by_hours = snap.basis == MaintenanceBasis::Hours;
    let usage = if by_hours {
        format!("{:.1} of {} h", snap.hours_since, snap.interval_hours)
    } else {
        format!(
            "{} of {} km",
            snap.distance_since_km.round(),
            snap.interval_km
        )
    };
    let days = match snap.interval_days {
        0 => format!("{} days", snap.days_since),
        n => format!("{} of {n} days", snap.days_since),
    };
    Ok(Some(BeltReminder {
        due: snap.due,
        progress: snap.progress,
        by_hours,
        distance_since_km: snap.distance_since_km,
        interval_km: snap.interval_km,
        hours_since: snap.hours_since,
        interval_hours: snap.interval_hours,
        days_since: snap.days_since,
        interval_days: snap.interval_days,
        line: format!("{usage} · {days}"),
        waiting: get_setting(c, KEY_BELT_SERVICE_DIRTY)?.is_some(),
    }))
}

/// MARK SERVICED on the phone: the service date is now, here at once and on
/// every device after the next sync.
pub fn belt_mark_serviced(c: &Connection, now_ms: i64) -> rusqlite::Result<()> {
    put_setting(
        c,
        maintenance::KEY_LAST_SERVICE_MS,
        &now_ms.max(maintenance::MIN_LAST_SERVICE_MS).to_string(),
    )?;
    put_setting(c, KEY_BELT_SERVICE_DIRTY, "true")
}

/// A treadmill's synced settings as stored here, to tell a change.
fn treadmill_values(c: &Connection, id: &str) -> rusqlite::Result<Vec<Option<String>>> {
    treadmills::TREADMILL_SYNCED
        .iter()
        .map(|(prefix, _)| get_setting(c, &format!("{prefix}{id}")))
        .collect()
}

// ---- Programs, both ways (#560) ----

/// The phone's programs as stored (the deck's list and next id). A database
/// never seeded gets the seeded list, as the deck would write it.
fn stored_programs(c: &Connection) -> rusqlite::Result<(Vec<Program>, u32)> {
    let loaded = programs::initial_programs(
        get_setting(c, programs::KEY_PROGRAMS)?.as_deref(),
        get_setting(c, programs::KEY_NEXT_ID)?.as_deref(),
    );
    Ok((loaded.programs, loaded.next_id))
}

fn store_programs(c: &Connection, list: &[Program], next_id: u32) -> rusqlite::Result<()> {
    let json = serde_json::to_string(list)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    put_setting(c, programs::KEY_PROGRAMS, &json)?;
    put_setting(c, programs::KEY_NEXT_ID, &next_id.to_string())
}

/// One pass over the treadmill profiles (#561): the desktop's plan
/// (`cloud::items`), each device's newer change kept, so a point GROUND_TRUTH
/// saved on the phone reaches the PC and the PC's reach the phone. A copy of
/// the treadmill the deck is busy with waits for a still belt
/// ([`set_busy_treadmill`]). Returns the treadmills whose profile changed here.
async fn treadmills_pass<T: Transport, S: Store>(
    t: &T,
    store: &S,
    target: &Target,
    token: &str,
    budget: &ReadBudget,
    now_ms: i64,
) -> Result<Vec<String>, PassError> {
    let uid = target.uid.clone();
    store
        .db(|c| items::switch_account(c, &uid))
        .map_err(PassError::Db)?;
    let synced = store
        .db(|c| items::synced_rows(c, treadmills::KIND_TREADMILL))
        .map_err(PassError::Db)?;
    let contents = store
        .db(|c| {
            let ids = treadmills::treadmill_ids(c)?;
            let mut out = Vec::new();
            for id in ids {
                let content =
                    treadmills::treadmill_content(|k| get_setting(c, k).ok().flatten(), &id);
                out.push((id, content));
            }
            Ok(out)
        })
        .map_err(PassError::Db)?;
    let local: Vec<items::Local> = contents
        .iter()
        .map(|(id, content)| items::Local {
            key: id.clone(),
            hash: items::hash(&serde_json::Value::Object(content.clone())),
            match_name: None,
        })
        .collect();
    // Before #561 the phone only took the profiles and kept no record of
    // them: with none kept, read every one again, so each is matched to its
    // copy here (and taken) before anything goes up over the PC's.
    let cursor = if synced.is_empty() {
        0
    } else {
        store
            .db(|c| pull::cursor(c, KEY_TREADMILLS_CURSOR, &uid))
            .map_err(PassError::Db)?
    };
    let docs: Vec<Doc> = changed(
        t,
        target,
        token,
        budget,
        "treadmills",
        (cursor - CLOCK_SLACK_MS).max(0),
        now_ms,
    )
    .await?
    .into_iter()
    .filter(|d| treadmills::valid_id(&d.id))
    .collect();
    let remote: Vec<Remote> = docs
        .iter()
        .map(|d| Remote {
            cloud_id: d.id.clone(),
            updated_ms: d.updated_ms(),
            deleted: false,
            match_name: None,
        })
        .collect();
    let dirty = items::newly_dirty(&local, &synced, now_ms);
    store
        .db(|c| items::mark_dirty(c, treadmills::KIND_TREADMILL, &dirty))
        .map_err(PassError::Db)?;
    let busy = busy_treadmill();
    let mut writes = Vec::new();
    let mut records: Vec<Synced> = Vec::new();
    let mut pulled: Vec<&Doc> = Vec::new();
    let mut waiting: Option<i64> = None;
    for step in items::plan(&local, &synced, &remote, now_ms) {
        match step {
            Step::Push { key, .. } => {
                let Some((_, content)) = contents.iter().find(|(id, _)| *id == key) else {
                    continue;
                };
                writes.push(firestore::set_owned(
                    target.doc_name("treadmills", &key),
                    treadmills::treadmill_fields(&uid, &key, content, now_ms),
                ));
                records.push(Synced {
                    cloud_id: key.clone(),
                    key: Some(key),
                    hash: items::hash(&serde_json::Value::Object(content.clone())),
                    synced_ms: now_ms,
                    dirty_ms: None,
                });
            }
            Step::Pull { cloud_id, .. } => {
                let Some(doc) = docs.iter().find(|d| d.id == cloud_id) else {
                    continue;
                };
                if busy.as_deref() == Some(cloud_id.as_str()) {
                    // Taken once the belt is still: the next pass reads it again.
                    let at = doc.updated_ms() - 1;
                    waiting = Some(waiting.map_or(at, |w| w.min(at)));
                    continue;
                }
                pulled.push(doc);
            }
            // Treadmills have no tombstones: nothing deletes one.
            Step::PushTombstone { .. } | Step::DeleteLocal { .. } | Step::Forget { .. } => {}
        }
    }
    if !writes.is_empty() {
        let sent = firestore::send(t, target, token, &[writes])
            .await
            .map_err(PassError::Write)?;
        log::info!("DATA_HAVEN: {sent} treadmill profiles sent from the phone");
    }
    let newest = docs
        .iter()
        .map(Doc::updated_ms)
        .max()
        .unwrap_or(cursor)
        .max(cursor);
    let at = waiting.map_or(newest, |w| w.min(newest));
    let changed_here = store
        .db(|c| {
            let tx = c.transaction()?;
            let mut changed_here = Vec::new();
            for doc in &pulled {
                let before = treadmill_values(&tx, &doc.id)?;
                treadmills::apply_treadmill(&tx, &doc.id, doc)?;
                if treadmill_values(&tx, &doc.id)? != before {
                    changed_here.push(doc.id.clone());
                }
                let content =
                    treadmills::treadmill_content(|k| get_setting(&tx, k).ok().flatten(), &doc.id);
                records.push(Synced {
                    cloud_id: doc.id.clone(),
                    key: Some(doc.id.clone()),
                    hash: items::hash(&serde_json::Value::Object(content)),
                    synced_ms: doc.updated_ms(),
                    dirty_ms: None,
                });
            }
            for r in &records {
                items::save_synced(&tx, treadmills::KIND_TREADMILL, r)?;
            }
            pull::set_cursor(&tx, KEY_TREADMILLS_CURSOR, &uid, at)?;
            tx.commit()?;
            Ok(changed_here)
        })
        .map_err(PassError::Db)?;
    if !changed_here.is_empty() {
        TREADMILLS_REV.fetch_add(1, Ordering::Relaxed);
        log::info!("DATA_HAVEN: treadmill profiles taken from another device");
    }
    Ok(changed_here)
}

/// One pass over the programs: the desktop's plan (`cloud::items`), each
/// device's newer change kept. A program another device changed is put in
/// the phone's list (the deck reads it again, [`programs_rev`]); one changed
/// here goes up. A seeded program the user never edited and the cloud never
/// had stays on the phone, so a seed deleted on the PC is not sent back to
/// it. A deletion of the program running here waits until it ends. Returns
/// whether the phone's list changed.
pub async fn programs_pass<T: Transport, S: Store>(
    t: &T,
    store: &S,
    target: &Target,
    token: &str,
    budget: &ReadBudget,
    now_ms: i64,
) -> Result<bool, PassError> {
    let uid = target.uid.clone();
    store
        .db(|c| items::switch_account(c, &uid))
        .map_err(PassError::Db)?;
    let synced = store
        .db(|c| items::synced_rows(c, KIND_PROGRAM))
        .map_err(PassError::Db)?;
    let (list, _) = store.db(|c| stored_programs(c)).map_err(PassError::Db)?;
    let local: Vec<items::Local> = list
        .iter()
        .map(|p| items::Local {
            key: p.id.to_string(),
            hash: items::hash(&program_content(p)),
            match_name: Some(name_key(&p.name)),
        })
        .collect();
    let cursor = store
        .db(|c| pull::cursor(c, KEY_PROGRAMS_CURSOR, &uid))
        .map_err(PassError::Db)?;
    let docs: Vec<Doc> = changed(
        t,
        target,
        token,
        budget,
        "programs",
        (cursor - CLOCK_SLACK_MS).max(0),
        now_ms,
    )
    .await?
    .into_iter()
    .filter(|d| treadmills::valid_id(&d.id))
    .collect();
    let remote: Vec<Remote> = docs
        .iter()
        .map(|d| Remote {
            cloud_id: d.id.clone(),
            updated_ms: d.updated_ms(),
            deleted: d.flag("deleted").unwrap_or(false),
            match_name: d.text("name").map(name_key),
        })
        .collect();
    let dirty = items::newly_dirty(&local, &synced, now_ms);
    store
        .db(|c| items::mark_dirty(c, KIND_PROGRAM, &dirty))
        .map_err(PassError::Db)?;
    let running = running_program();
    let mut writes = Vec::new();
    let mut records: Vec<Synced> = Vec::new();
    let mut pulled: Vec<(String, Option<u32>, Program, i64)> = Vec::new();
    let mut deleted: Vec<(String, u32, i64)> = Vec::new();
    let mut waiting: Option<i64> = None;
    for step in items::plan(&local, &synced, &remote, now_ms) {
        match step {
            Step::Push { key, cloud_id } => {
                let Some(p) = list.iter().find(|p| p.id.to_string() == key) else {
                    continue;
                };
                if cloud_id.is_none() && programs::fit_to_deck::is_unedited_seed(p) {
                    continue; // The phone's own seed: the PC has its own copy, or deleted it.
                }
                let cloud_id = cloud_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                writes.push(firestore::set_owned(
                    target.doc_name("programs", &cloud_id),
                    program_fields(&uid, p, now_ms),
                ));
                records.push(Synced {
                    cloud_id,
                    key: Some(key),
                    hash: items::hash(&program_content(p)),
                    synced_ms: now_ms,
                    dirty_ms: None,
                });
            }
            Step::PushTombstone { cloud_id } => {
                writes.push(firestore::set_owned(
                    target.doc_name("programs", &cloud_id),
                    program_tombstone(&uid, now_ms),
                ));
                records.push(Synced {
                    cloud_id,
                    key: None,
                    hash: String::new(),
                    synced_ms: now_ms,
                    dirty_ms: None,
                });
            }
            Step::Pull { cloud_id, key, .. } => {
                let Some(doc) = docs.iter().find(|d| d.id == cloud_id) else {
                    continue;
                };
                let Some(p) = program_from_doc(doc) else {
                    log::warn!("DATA_HAVEN: a program from another device could not be read");
                    continue;
                };
                pulled.push((
                    cloud_id,
                    key.and_then(|k| k.parse().ok()),
                    p,
                    doc.updated_ms(),
                ));
            }
            Step::DeleteLocal { cloud_id, key, .. } => {
                let Some(doc) = docs.iter().find(|d| d.id == cloud_id) else {
                    continue;
                };
                let Ok(id) = key.parse::<u32>() else { continue };
                if running == Some(id) {
                    // Deleted once it ends: the next pass reads it again.
                    let at = doc.updated_ms() - 1;
                    waiting = Some(waiting.map_or(at, |w| w.min(at)));
                    continue;
                }
                deleted.push((cloud_id, id, doc.updated_ms()));
            }
            Step::Forget { cloud_id } => {
                let updated = docs
                    .iter()
                    .find(|d| d.id == cloud_id)
                    .map_or(now_ms, Doc::updated_ms);
                records.push(Synced {
                    cloud_id,
                    key: None,
                    hash: String::new(),
                    synced_ms: updated,
                    dirty_ms: None,
                });
            }
        }
    }
    if !writes.is_empty() {
        let sent = firestore::send(t, target, token, &[writes])
            .await
            .map_err(PassError::Write)?;
        log::info!("DATA_HAVEN: {sent} program changes sent from the phone");
    }
    let list_changed = !pulled.is_empty() || !deleted.is_empty();
    // Read again and written in one go, so an edit the deck saved meanwhile stays.
    let newest = docs
        .iter()
        .map(Doc::updated_ms)
        .max()
        .unwrap_or(cursor)
        .max(cursor);
    let at = waiting.map_or(newest, |w| w.min(newest));
    store
        .db(|c| {
            let tx = c.transaction()?;
            if list_changed {
                let (mut list, mut next) = stored_programs(&tx)?;
                for (cloud_id, key, p, updated) in pulled {
                    let id = place_program(&mut list, &mut next, key, p);
                    let hash = list
                        .iter()
                        .find(|q| q.id == id)
                        .map(|q| items::hash(&program_content(q)))
                        .unwrap_or_default();
                    records.push(Synced {
                        cloud_id,
                        key: Some(id.to_string()),
                        hash,
                        synced_ms: updated,
                        dirty_ms: None,
                    });
                }
                for (cloud_id, id, updated) in deleted {
                    list.retain(|p| p.id != id);
                    if get_setting(&tx, programs::KEY_LAST_RUN)?.as_deref()
                        == Some(&*id.to_string())
                    {
                        delete_setting(&tx, programs::KEY_LAST_RUN)?;
                    }
                    records.push(Synced {
                        cloud_id,
                        key: None,
                        hash: String::new(),
                        synced_ms: updated,
                        dirty_ms: None,
                    });
                }
                store_programs(&tx, &list, next)?;
            }
            for r in &records {
                items::save_synced(&tx, KIND_PROGRAM, r)?;
            }
            pull::set_cursor(&tx, KEY_PROGRAMS_CURSOR, &uid, at)?;
            tx.commit()
        })
        .map_err(PassError::Db)?;
    if list_changed {
        PROGRAMS_REV.fetch_add(1, Ordering::Relaxed);
        log::info!("DATA_HAVEN: programs taken from another device");
    }
    Ok(list_changed)
}

// ---- History ----

/// The walks here, newest first, at most `limit`.
pub fn walks(c: &Connection, limit: u32) -> rusqlite::Result<Vec<WalkRow>> {
    let rule = WaitRule::read(c)?;
    let mut stmt = c.prepare(&format!(
        "SELECT {SESSION_COLS}, cloud_id FROM sessions WHERE cloud_id IS NOT NULL
         ORDER BY start_time DESC LIMIT ?1"
    ))?;
    let rows = stmt.query_map(params![limit], |r| {
        let s = persistence::session_from_row(r)?;
        Ok(WalkRow {
            cloud_id: r.get(persistence::SESSION_COL_COUNT)?,
            start_ms: s.start_time,
            duration_s: s.duration_seconds,
            distance_m: s.distance_meters,
            steps: s.steps,
            calories: s.calories as f64,
            avg_speed_kmh: f64::from(s.avg_speed),
            climb_m: s.climb_m,
            strava: rule.state(&s),
            recorded_here: s.from_device.is_none(),
            from_device: s.from_device.unwrap_or_default(),
        })
    })?;
    rows.collect()
}

/// Local midnight of the Monday of `now`'s week, epoch ms.
fn week_start_ms(now: DateTime<Local>) -> i64 {
    let monday = now
        .date_naive()
        .checked_sub_days(Days::new(now.weekday().num_days_from_monday().into()))
        .unwrap_or_else(|| now.date_naive());
    monday
        .and_hms_opt(0, 0, 0)
        .and_then(|naive| Local.from_local_datetime(&naive).earliest())
        .map(|dt| dt.timestamp_millis())
        // DST gap at midnight: a rolling 7 days instead.
        .unwrap_or_else(|| now.timestamp_millis() - 7 * 86_400_000)
}

/// DAILY_TOTAL and this week: every walk here, by the local day it started
/// on, as the desktop counts them.
pub fn totals(c: &Connection, now: DateTime<Local>) -> rusqlite::Result<HavenTotals> {
    let sum = |since: i64| -> rusqlite::Result<(f64, i64, u32)> {
        c.query_row(
            "SELECT COALESCE(SUM(distance_meters), 0), COALESCE(SUM(duration_seconds), 0), COUNT(*)
             FROM sessions WHERE start_time >= ?1",
            params![since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    };
    let (today_m, today_s, _) = sum(persistence::local_midnight_ms(now))?;
    let (week_m, week_s, week_walks) = sum(week_start_ms(now))?;
    let (lifetime_m, _, _) = sum(i64::MIN)?;
    let days_m = (0..7u64)
        .rev()
        .map(|back| {
            let day = now.date_naive().checked_sub_days(Days::new(back));
            let start = day.and_then(day_start_ms);
            let end = day.and_then(|d| d.succ_opt()).and_then(day_start_ms);
            match (start, end) {
                (Some(a), Some(b)) => c.query_row(
                    "SELECT COALESCE(SUM(distance_meters), 0) FROM sessions
                     WHERE start_time >= ?1 AND start_time < ?2",
                    params![a, b],
                    |r| r.get(0),
                ),
                _ => Ok(0.0),
            }
        })
        .collect::<rusqlite::Result<Vec<f64>>>()?;
    let quota_km = get_setting(c, KEY_QUOTA_KM)?
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|km| (QUOTA_MIN_KM..=QUOTA_MAX_KM).contains(km));
    Ok(HavenTotals {
        today_m,
        today_s,
        week_m,
        week_s,
        week_walks,
        lifetime_m,
        days_m,
        quota_km,
    })
}

/// A local day's first millisecond (the earliest, across a DST change).
fn day_start_ms(d: chrono::NaiveDate) -> Option<i64> {
    d.and_hms_opt(0, 0, 0)
        .and_then(|naive| Local.from_local_datetime(&naive).earliest())
        .map(|dt| dt.timestamp_millis())
}

/// The quick start widget's programs: the one run last first, then the
/// rest as listed, at most `limit`.
pub fn program_picks(c: &Connection, limit: u32) -> rusqlite::Result<Vec<ProgramPick>> {
    let (list, _) = stored_programs(c)?;
    let last = get_setting(c, programs::KEY_LAST_RUN)?.and_then(|v| v.trim().parse::<u32>().ok());
    // The PC's merge threshold, synced with its Strava settings, so walks join as History joins them.
    let merge = strava_plan::parse_merge_minutes(
        get_setting(c, "session_merge_threshold_minutes")?.as_deref(),
    );
    let tallies = crate::program_tally::program_tallies(c, merge)?;
    let mut picks: Vec<ProgramPick> = list
        .iter()
        .map(|p| {
            let tally = tallies.iter().find(|t| t.program_id == p.id);
            ProgramPick {
                id: p.id,
                name: p.name.clone(),
                last_run: last == Some(p.id),
                detail: programs::describe::describe(p),
                walks: tally.map_or(0, |t| t.walks),
                meters: tally.map_or(0.0, |t| t.meters),
                last_end_ms: tally.map(|t| t.last_end_ms),
            }
        })
        .collect();
    picks.sort_by_key(|p| !p.last_run);
    picks.truncate(limit as usize);
    Ok(picks)
}

// ---- BIO_FEED ----

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Queue {
    #[serde(default)]
    send: Vec<String>,
    #[serde(default)]
    delete: Vec<String>,
}

fn queue(c: &Connection) -> rusqlite::Result<Queue> {
    Ok(get_setting(c, KEY_BIO_FEED_QUEUE)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

fn save_queue(c: &Connection, q: &Queue) -> rusqlite::Result<()> {
    if q.send.is_empty() && q.delete.is_empty() {
        return delete_setting(c, KEY_BIO_FEED_QUEUE);
    }
    put_setting(
        c,
        KEY_BIO_FEED_QUEUE,
        &serde_json::to_string(q).unwrap_or_default(),
    )
}

/// Walks a pull changed wait for Health Connect: a send replaces a delete of
/// the same walk and the other way round, and none waits twice.
pub fn queue_changes(
    c: &Connection,
    upserted: &[String],
    deleted: &[String],
) -> rusqlite::Result<()> {
    let mut q = queue(c)?;
    for id in upserted {
        q.delete.retain(|d| d != id);
        if !q.send.contains(id) {
            q.send.push(id.clone());
        }
    }
    for id in deleted {
        q.send.retain(|s| s != id);
        if !q.delete.contains(id) {
            q.delete.push(id.clone());
        }
    }
    save_queue(c, &q)
}

/// Up to `limit` waiting walks, oldest queued first, and every delete. A
/// waiting walk no longer here leaves the queue.
pub fn bio_feed_work(c: &Connection, limit: u32) -> rusqlite::Result<BioFeedWork> {
    let mut q = queue(c)?;
    let mut send = Vec::new();
    let mut gone = Vec::new();
    for id in &q.send {
        if send.len() as u32 >= limit {
            break;
        }
        match walk_export(c, id)? {
            Some(w) => send.push(w),
            None => gone.push(id.clone()),
        }
    }
    if !gone.is_empty() {
        q.send.retain(|id| !gone.contains(id));
        save_queue(c, &q)?;
    }
    Ok(BioFeedWork {
        send,
        delete: q.delete,
    })
}

/// Health Connect took these: they leave the queue, and the newest walk sent
/// becomes the status line's.
pub fn bio_feed_done(c: &Connection, sent: &[String], deleted: &[String]) -> rusqlite::Result<()> {
    let mut q = queue(c)?;
    q.send.retain(|id| !sent.contains(id));
    q.delete.retain(|id| !deleted.contains(id));
    save_queue(c, &q)?;
    let mut newest: Option<(i64, String)> = None;
    for id in sent {
        if let Some(w) = walk_export(c, id)? {
            if newest.as_ref().is_none_or(|(at, _)| w.start_ms > *at) {
                newest = Some((w.start_ms, w.title));
            }
        }
    }
    if let Some((start_ms, title)) = newest {
        let last = serde_json::json!({ "title": title, "startMs": start_ms }).to_string();
        put_setting(c, KEY_BIO_FEED_LAST, &last)?;
    }
    Ok(())
}

/// "Last walk sent: NEON STRIDER // 2.41 KM UPLINK, 3 Dec."
fn last_sent_line(c: &Connection) -> rusqlite::Result<Option<String>> {
    let Some(v) = get_setting(c, KEY_BIO_FEED_LAST)?
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
    else {
        return Ok(None);
    };
    let title = v["title"].as_str().unwrap_or_default();
    let day = v["startMs"]
        .as_i64()
        .and_then(|ms| Local.timestamp_millis_opt(ms).earliest())
        .map(|d| d.format("%-d %b").to_string());
    Ok(day.map(|day| format!("Last walk sent: {title}, {day}.")))
}

/// The walks that started from `from_ms` up to `to_ms`, oldest first, for
/// SEND HISTORY.
pub fn walks_in_range(c: &Connection, from_ms: i64, to_ms: i64) -> rusqlite::Result<Vec<String>> {
    let mut stmt = c.prepare(
        "SELECT cloud_id FROM sessions WHERE cloud_id IS NOT NULL
         AND start_time >= ?1 AND start_time < ?2 ORDER BY start_time ASC",
    )?;
    let rows = stmt.query_map(params![from_ms, to_ms], |r| r.get(0))?;
    rows.collect()
}

/// One walk as Health Connect gets it; none when it is not here or too
/// short to be a record (no time between its start and end).
pub fn walk_export(c: &Connection, cloud_id: &str) -> rusqlite::Result<Option<WalkExport>> {
    let found = c
        .query_row(
            &format!(
                "SELECT {SESSION_COLS}, COALESCE(cloud_updated_ms, cloud_synced_ms, end_time)
                 FROM sessions WHERE cloud_id = ?1"
            ),
            params![cloud_id],
            |r| {
                Ok((
                    persistence::session_from_row(r)?,
                    r.get::<_, i64>(persistence::SESSION_COL_COUNT)?,
                ))
            },
        )
        .optional()?;
    let Some((session, version)) = found else {
        return Ok(None);
    };
    let samples = persistence::samples_of(c, session.id.unwrap_or_default())?;
    let template = get_setting(c, KEY_TITLE_TEMPLATE)?;
    Ok(export_of(
        cloud_id,
        version,
        session,
        samples,
        template.as_deref(),
    ))
}

/// The pure part of [`walk_export`].
pub fn export_of(
    cloud_id: &str,
    version: i64,
    session: Session,
    samples: Vec<Sample>,
    title_template: Option<&str>,
) -> Option<WalkExport> {
    let start_ms = session.start_time;
    let end_ms = if session.end_time > start_ms {
        session.end_time
    } else {
        start_ms + session.duration_seconds.max(0) * 1000
    };
    if end_ms <= start_ms {
        return None;
    }
    // Readings inside the walk only: Health Connect refuses a sample outside
    // its record's start and end.
    let heart: Vec<HeartReading> = samples
        .iter()
        .filter_map(|s| {
            let at_ms = s.timestamp?;
            let bpm = s.heart_rate.filter(|b| *b > 0)?;
            (at_ms >= start_ms && at_ms < end_ms).then_some(HeartReading {
                at_ms,
                bpm: bpm.into(),
            })
        })
        .collect();
    let active = intensity_spans(&samples, start_ms, end_ms);
    let speed: Vec<SpeedReading> = samples
        .iter()
        .filter_map(|s| {
            let at_ms = s.timestamp?;
            let kmh = s.speed as f64;
            (at_ms >= start_ms && at_ms < end_ms && kmh.is_finite()).then_some(SpeedReading {
                at_ms,
                kmh: kmh.max(0.0),
            })
        })
        .collect();
    let climbs = climb_spans(&samples, start_ms, end_ms);
    let segments = walk_segments(&samples, start_ms, end_ms);
    let notes = walk_notes(&session);
    let templates = Templates::from_stored(title_template, None, None);
    let (distance_m, steps, calories) = (
        session.distance_meters.max(0.0),
        session.steps.max(0.0).round() as i64,
        (session.calories as f64).max(0.0),
    );
    let title =
        strava_plan::plan_activity(&[(session, samples)], Naming::Walk, &templates, None).name;
    Some(WalkExport {
        cloud_id: cloud_id.to_string(),
        version,
        start_ms,
        end_ms,
        title,
        distance_m,
        steps,
        calories,
        heart,
        active,
        speed,
        climbs,
        segments,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::config::{from_values, ConfigSource};
    use crate::cloud::firestore::test_support::{rest_doc, samples, walk, FakeFirestore};
    use crate::cloud::firestore::{sample_chunks, session_fields, tombstone_fields, Tombstone};
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct Mem(Mutex<Connection>);

    impl Mem {
        fn new() -> Self {
            Mem(Mutex::new(persistence::memory_db()))
        }
    }

    impl Store for Mem {
        fn db<T>(
            &self,
            f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
        ) -> Result<T, String> {
            f(&mut self.0.lock().unwrap()).map_err(|e| e.to_string())
        }
    }

    #[derive(Default)]
    struct Vault {
        map: RefCell<HashMap<String, String>>,
        refuse: bool,
    }

    impl Secrets for Vault {
        fn get(&self, key: &str) -> Option<String> {
            self.map.borrow().get(key).cloned()
        }
        fn put(&self, key: &str, value: &str) -> bool {
            if self.refuse {
                return false;
            }
            self.map.borrow_mut().insert(key.into(), value.into());
            true
        }
        fn delete(&self, key: &str) {
            self.map.borrow_mut().remove(key);
        }
    }

    fn built_in() -> ProjectConfig {
        from_values(
            ConfigSource::BuiltIn,
            Some("neon-built-in"),
            Some("KEY"),
            None,
            None,
            None,
        )
        .unwrap()
    }

    fn signed(uid: &str) -> SignIn {
        SignIn {
            uid: uid.into(),
            email: "walker@example.com".into(),
            id_token: IdToken {
                token: "id1".into(),
                expires_at_ms: i64::MAX,
            },
            refresh_token: "r1".into(),
        }
    }

    const OWN: &str = r#"{"neonStrider":"firebase","projectId":"my-walks-1234","apiKey":"AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q","appId":"1:123456789012:web:0a1b2c3d4e5f6a7b","databaseId":"(default)"}"#;

    fn now() -> DateTime<Local> {
        Local::now()
    }

    /// DATA_HAVEN left Labs: a switch saved off drops the sign-in it kept,
    /// one saved on keeps it, and the old key goes either way.
    #[test]
    fn the_old_labs_switch_saved_off_drops_its_kept_sign_in() {
        for (old, kept) in [("false", false), ("true", true)] {
            let (store, vault) = (Mem::new(), Vault::default());
            let mut h = PocketHaven::load(Some(built_in()), &store, &vault);
            let (cfg, generation) = h.sign_in_ready().unwrap();
            h.finish_sign_in(&cfg, generation, Ok(signed("u1")), &vault)
                .unwrap();
            store.db(|c| put_setting(c, KEY_OLD_LABS, old)).unwrap();
            let again = PocketHaven::load(Some(built_in()), &store, &vault);
            assert_eq!(again.target().is_some(), kept, "{old}");
            assert_eq!(vault.get(SECRET_LOGIN).is_some(), kept, "{old}");
            assert_eq!(store.db(|c| get_setting(c, KEY_OLD_LABS)).unwrap(), None);
        }
    }

    #[test]
    fn nothing_syncs_until_a_sign_in() {
        let (store, vault) = (Mem::new(), Vault::default());
        let mut h = PocketHaven::load(Some(built_in()), &store, &vault);
        assert!(
            !h.view(&store, now()).bio_feed_on,
            "BIO_FEED is off by default"
        );
        assert_eq!(h.view(&store, now()).account, HavenAccount::SignedOut);
        assert!(h.target().is_none());
        let (cfg, generation) = h.sign_in_ready().unwrap();
        h.finish_sign_in(&cfg, generation, Ok(signed("u1")), &vault)
            .unwrap();
        let v = h.view(&store, now());
        assert_eq!(v.account, HavenAccount::SignedIn);
        assert_eq!(v.email.as_deref(), Some("walker@example.com"));
        assert_eq!(h.target().unwrap().uid, "u1");
        // Only the refresh token is stored, with its project.
        let stored = vault.get(SECRET_LOGIN).unwrap();
        assert!(stored.contains("\"refreshToken\":\"r1\""));
        assert!(!stored.contains("id1"));
        // A restart reads the sign-in back.
        let again = PocketHaven::load(Some(built_in()), &store, &vault);
        assert_eq!(again.target().unwrap().uid, "u1");
        let mut h = again;
        h.sign_out(&vault);
        assert!(vault.get(SECRET_LOGIN).is_none());
        assert_eq!(h.view(&store, now()).account, HavenAccount::SignedOut);
    }

    #[test]
    fn a_build_without_the_built_in_project_needs_a_scanned_one() {
        let (store, vault) = (Mem::new(), Vault::default());
        let mut h = PocketHaven::load(None, &store, &vault);
        assert_eq!(h.view(&store, now()).account, HavenAccount::NotConfigured);
        assert_eq!(h.sign_in_ready().err().unwrap(), NOT_CONFIGURED);
        h.use_own(OwnProject::from_qr(OWN).unwrap(), &store, &vault)
            .unwrap();
        let v = h.view(&store, now());
        assert_eq!(
            (v.account, v.project),
            (HavenAccount::SignedOut, HavenProject::Own)
        );
        assert_eq!(v.own_project_id.as_deref(), Some("my-walks-1234"));
        // Kept as a setting, as the desktop keeps it.
        let again = PocketHaven::load(None, &store, &vault);
        assert_eq!(again.project().unwrap().project_id, "my-walks-1234");
    }

    #[test]
    fn switching_projects_ends_the_sign_in_and_a_refused_store_keeps_none() {
        let (store, vault) = (Mem::new(), Vault::default());
        let mut h = PocketHaven::load(Some(built_in()), &store, &vault);
        let (cfg, g) = h.sign_in_ready().unwrap();
        h.finish_sign_in(&cfg, g, Ok(signed("u1")), &vault).unwrap();
        h.use_own(OwnProject::from_qr(OWN).unwrap(), &store, &vault)
            .unwrap();
        assert!(h.target().is_none());
        assert!(vault.get(SECRET_LOGIN).is_none());
        // An answer to a sign-in begun before the switch is dropped.
        assert!(h.finish_sign_in(&cfg, g, Ok(signed("u1")), &vault).is_err());
        let refusing = Vault {
            refuse: true,
            ..Vault::default()
        };
        let (cfg, g) = h.sign_in_ready().unwrap();
        assert_eq!(
            h.finish_sign_in(&cfg, g, Ok(signed("u2")), &refusing)
                .unwrap_err(),
            NOT_SAVED
        );
        assert!(h.target().is_none());
        h.use_built_in(&store, &vault).unwrap();
        assert_eq!(h.project().unwrap().project_id, "neon-built-in");
    }

    #[test]
    fn a_dead_refresh_token_signs_out_and_other_failures_keep_the_sign_in() {
        let (store, vault) = (Mem::new(), Vault::default());
        let mut h = PocketHaven::load(Some(built_in()), &store, &vault);
        let (cfg, g) = h.sign_in_ready().unwrap();
        h.finish_sign_in(&cfg, g, Ok(signed("u1")), &vault).unwrap();
        assert!(matches!(h.token_plan(0), Ok(TokenPlan::Ready(t)) if t == "id1"));
        h.forget_id_token();
        let Ok(TokenPlan::Refresh { generation, .. }) = h.token_plan(0) else {
            panic!("a refresh");
        };
        assert!(h
            .finish_refresh(generation, Err(AuthError::Network), &vault)
            .is_err());
        assert!(h.target().is_some());
        let renewed = Refreshed {
            id_token: IdToken {
                token: "id2".into(),
                expires_at_ms: i64::MAX,
            },
            refresh_token: "r2".into(),
        };
        assert_eq!(
            h.finish_refresh(generation, Ok(renewed), &vault).unwrap(),
            "id2"
        );
        assert!(vault.get(SECRET_LOGIN).unwrap().contains("r2"));
        h.forget_id_token();
        let Ok(TokenPlan::Refresh { generation, .. }) = h.token_plan(0) else {
            panic!("a refresh");
        };
        h.finish_refresh(generation, Err(AuthError::SessionEnded), &vault)
            .unwrap_err();
        assert!(h.target().is_none());
        assert!(vault.get(SECRET_LOGIN).is_none());
    }

    fn target() -> Target {
        Target {
            project_id: "neon-built-in".into(),
            database_id: "(default)".into(),
            uid: "u1".into(),
        }
    }

    fn query_reply(docs: &[serde_json::Value]) -> Result<(u16, String), ()> {
        let entries: Vec<serde_json::Value> = docs
            .iter()
            .map(|d| serde_json::json!({ "document": d }))
            .collect();
        Ok((200, serde_json::Value::Array(entries).to_string()))
    }

    fn walk_doc(id: &str, updated: i64) -> serde_json::Value {
        rest_doc(
            &format!("projects/p/databases/(default)/documents/users/u1/sessions/{id}"),
            &session_fields("u1", "pc-1", &walk(), updated),
        )
    }

    fn chunks_reply() -> Result<(u16, String), ()> {
        let chunks: Vec<serde_json::Value> =
            sample_chunks("u1", walk().start_ms, &samples(700, walk().start_ms))
                .iter()
                .enumerate()
                .map(|(i, f)| rest_doc(&format!("x/sampleChunks/{i}"), f))
                .collect();
        Ok((200, serde_json::json!({ "documents": chunks }).to_string()))
    }

    fn profile_reply(template: &str) -> Result<(u16, String), ()> {
        let mut f = std::collections::BTreeMap::new();
        f.insert(
            "stravaTitleTemplate",
            serde_json::json!({ "stringValue": template }),
        );
        Ok((200, rest_doc("x/users/u1", &f).to_string()))
    }

    fn run<T>(f: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    #[test]
    fn a_pass_pulls_a_pc_walk_and_queues_it_for_bio_feed() {
        let store = Mem::new();
        store.db(|c| put_setting(c, KEY_BIO_FEED, "true")).unwrap();
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[walk_doc("c1", 10)]),
            chunks_reply(),
            query_reply(&[]),
            profile_reply("{distance_km} KM // DESK"),
        ]);
        let budget = ReadBudget::default();
        let report = run(pull_pass(&fake, &store, &target(), "tok", &budget, 1)).unwrap();
        assert_eq!(report.upserted, vec!["c1".to_string()]);
        let rows = store.db(|c| walks(c, HISTORY_LIMIT)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cloud_id, "c1");
        // Nothing was written to Firestore: every request was a read.
        let requests = fake.requests.lock().unwrap();
        assert!(requests.iter().all(|r| !r.0.contains(":commit")));
        assert!(requests.iter().all(|r| r.1 == "tok"));
        drop(requests);
        let work = store.db(|c| bio_feed_work(c, 10)).unwrap();
        assert_eq!(work.send.len(), 1);
        let w = &work.send[0];
        assert_eq!((w.cloud_id.as_str(), w.version), ("c1", 10));
        assert_eq!(w.title, "1.75 KM // DESK", "the synced template");
        assert_eq!(w.heart.len(), 699, "the first sample has no reading");
        assert_eq!(w.steps, 2400);
        // Health Connect took it: the queue empties and the line names it.
        store
            .db(|c| bio_feed_done(c, &["c1".to_string()], &[]))
            .unwrap();
        assert!(store.db(|c| bio_feed_work(c, 10)).unwrap().send.is_empty());
        let line = store.db(|c| last_sent_line(c)).unwrap().unwrap();
        assert!(
            line.starts_with("Last walk sent: 1.75 KM // DESK, "),
            "{line}"
        );
    }

    #[test]
    fn a_pass_takes_the_maximum_heart_rate_from_the_profile() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let profile = |max: i64| {
            let mut f = std::collections::BTreeMap::new();
            f.insert(
                "maxHeartRate",
                serde_json::json!({ "integerValue": max.to_string() }),
            );
            Ok((200, rest_doc("x/users/u1", &f).to_string()))
        };
        let pass = |reply| {
            let fake = FakeFirestore::answering(vec![
                query_reply(&[]),
                query_reply(&[]),
                query_reply(&[]),
                reply,
            ]);
            run(pull_pass(&fake, &store, &target(), "tok", &budget, 1)).unwrap();
            store
                .db(|c| get_setting(c, crate::heart_rate::KEY_MAX_BPM))
                .unwrap()
        };
        let rev = profile_rev();
        assert_eq!(pass(profile(185)).as_deref(), Some("185"));
        assert!(profile_rev() > rev, "the deck reads it again");
        assert_eq!(pass(profile(300)), None, "out of range is left out");
        assert_eq!(pass(profile(178)).as_deref(), Some("178"));
        assert_eq!(pass(profile_reply("x")), None, "not set on the PC");
    }

    #[test]
    fn a_maximum_heart_rate_set_on_the_phone_goes_up_alone_before_the_profile_is_read() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        store
            .db(|c| {
                put_setting(c, crate::heart_rate::KEY_MAX_BPM, "181")?;
                put_setting(c, KEY_MAX_BPM_DIRTY, "true")
            })
            .unwrap();
        // No profile in the cloud yet: the value waits for the PC's first one.
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[]),
            query_reply(&[]),
            Ok((404, r#"{"error":{"status":"NOT_FOUND"}}"#.into())),
        ]);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 6_000)).unwrap();
        assert!(fake.bodies().iter().all(|b| b.get("writes").is_none()));
        assert_eq!(
            store
                .db(|c| get_setting(c, crate::heart_rate::KEY_MAX_BPM))
                .unwrap()
                .as_deref(),
            Some("181"),
            "kept while it waits"
        );

        // The PC's profile, with its older maximum: the phone's goes up.
        let mut f = std::collections::BTreeMap::new();
        f.insert("maxHeartRate", serde_json::json!({ "integerValue": "190" }));
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[]),
            query_reply(&[]),
            Ok((200, rest_doc("x/users/u1", &f).to_string())),
            Ok((200, "{}".into())),
        ]);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 7_000)).unwrap();
        let patch = fake
            .bodies()
            .into_iter()
            .find_map(|b| b.get("writes").and_then(|w| w.as_array()).cloned())
            .expect("the patch went up");
        let w = &patch[0];
        assert_eq!(w["update"]["fields"]["maxHeartRate"]["integerValue"], "181");
        let mut mask: Vec<String> = w["updateMask"]["fieldPaths"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        mask.sort();
        assert_eq!(
            mask,
            vec!["maxHeartRate", "uid", "updatedAtMs"],
            "the rest of the profile stays"
        );
        let (dirty, max) = store
            .db(|c| {
                Ok((
                    get_setting(c, KEY_MAX_BPM_DIRTY)?,
                    get_setting(c, crate::heart_rate::KEY_MAX_BPM)?,
                ))
            })
            .unwrap();
        assert_eq!(dirty, None);
        assert_eq!(max.as_deref(), Some("181"));

        // Sent: the next pass sends nothing more.
        f.insert("maxHeartRate", serde_json::json!({ "integerValue": "181" }));
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[]),
            query_reply(&[]),
            Ok((200, rest_doc("x/users/u1", &f).to_string())),
        ]);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 8_000)).unwrap();
        assert!(fake.bodies().iter().all(|b| b.get("writes").is_none()));
    }

    #[test]
    fn an_edit_queues_the_walk_again_and_a_tombstone_queues_its_delete() {
        let store = Mem::new();
        store.db(|c| put_setting(c, KEY_BIO_FEED, "true")).unwrap();
        let budget = ReadBudget::default();
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[walk_doc("c1", 10)]),
            chunks_reply(),
            query_reply(&[]),
            profile_reply("x"),
        ]);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 1)).unwrap();
        store
            .db(|c| bio_feed_done(c, &["c1".to_string()], &[]))
            .unwrap();
        // Edited on the PC (a Strava upload): the newer copy goes again with
        // a higher version.
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[walk_doc("c1", 20)]),
            query_reply(&[]),
            profile_reply("x"),
        ]);
        let report = run(pull_pass(&fake, &store, &target(), "tok", &budget, 2)).unwrap();
        assert_eq!(report.upserted, vec!["c1".to_string()]);
        let work = store.db(|c| bio_feed_work(c, 10)).unwrap();
        assert_eq!(work.send[0].version, 20);
        // Deleted on the PC.
        let gone = rest_doc(
            "x/users/u1/sessions/c1",
            &tombstone_fields("u1", "pc-1", &Tombstone::default(), 30),
        );
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[gone]),
            query_reply(&[]),
            profile_reply("x"),
        ]);
        let report = run(pull_pass(&fake, &store, &target(), "tok", &budget, 3)).unwrap();
        assert_eq!(report.deleted, vec!["c1".to_string()]);
        let work = store.db(|c| bio_feed_work(c, 10)).unwrap();
        assert!(work.send.is_empty(), "a delete replaces a waiting send");
        assert_eq!(work.delete, vec!["c1".to_string()]);
        store
            .db(|c| bio_feed_done(c, &[], &["c1".to_string()]))
            .unwrap();
        assert_eq!(
            store.db(|c| bio_feed_work(c, 10)).unwrap(),
            BioFeedWork::default()
        );
    }

    #[test]
    fn with_bio_feed_off_nothing_waits() {
        let store = Mem::new();
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[walk_doc("c1", 10)]),
            chunks_reply(),
            query_reply(&[]),
            profile_reply("x"),
        ]);
        let budget = ReadBudget::default();
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 1)).unwrap();
        assert!(store.db(|c| bio_feed_work(c, 10)).unwrap().send.is_empty());
        // SEND HISTORY finds it by its start.
        let start = walk().start_ms;
        assert_eq!(
            store.db(|c| walks_in_range(c, start, start + 1)).unwrap(),
            vec!["c1".to_string()]
        );
        assert!(store
            .db(|c| walks_in_range(c, 0, start))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn the_phone_stops_at_its_share_of_the_free_reads() {
        const { assert!(READS_PER_DAY == 50_000 / 4) };
        // A day on screen: 4 reads a pass, one pass every 5 minutes.
        const { assert!(288 * 4 < READS_PER_DAY / 10) };
        let budget = ReadBudget::default();
        budget.state().reads = READS_PER_DAY;
        let store = Mem::new();
        let fake = FakeFirestore::answering(vec![]);
        let err = run(pull_pass(&fake, &store, &target(), "tok", &budget, 5)).unwrap_err();
        assert_eq!(err, PassError::OverBudget);
        assert!(fake.requests.lock().unwrap().is_empty());
        assert!(budget.spend(1, 86_400_000), "a new day starts over");
    }

    const SERVICED: i64 = 1_800_000_000_000;
    const DAY_MS: i64 = 86_400_000;

    #[test]
    fn the_belt_reminder_counts_every_walk_here_since_the_service() {
        let store = Mem::new();
        assert_eq!(
            store.db(|c| belt_reminder(c, SERVICED)).unwrap(),
            None,
            "no service date from the PC yet"
        );
        store
            .db(|c| {
                put_setting(c, maintenance::KEY_LAST_SERVICE_MS, &SERVICED.to_string())?;
                put_setting(c, maintenance::KEY_INTERVAL_KM, "200")?;
                // Before the service, one of the phone's, one from the PC.
                c.execute(
                    "INSERT INTO sessions (start_time, end_time, distance_meters, duration_seconds, source_device_id)
                     VALUES (?1, ?1, 5000, 3600, NULL), (?2, ?2, 141500, 72000, 'pc'), (?3, ?3, 9000, 3600, 'pc')",
                    params![SERVICED + 1, SERVICED + 2, SERVICED - 1],
                )
                .map(|_| ())
            })
            .unwrap();
        let now = SERVICED + 41 * DAY_MS;
        let b = store.db(|c| belt_reminder(c, now)).unwrap().unwrap();
        assert_eq!(b.distance_since_km, 146.5);
        assert!(!b.due && !b.by_hours && !b.waiting);
        assert_eq!(b.line, "147 of 200 km · 41 of 90 days");

        // The PC counts belt hours.
        store
            .db(|c| {
                put_setting(c, maintenance::KEY_BASIS, "hours")?;
                put_setting(c, maintenance::KEY_INTERVAL_HOURS, "20")
            })
            .unwrap();
        let b = store.db(|c| belt_reminder(c, now)).unwrap().unwrap();
        assert!(b.by_hours && b.due, "21 of 20 hours");
        assert_eq!(b.line, "21.0 of 20 h · 41 of 90 days");

        // MARK SERVICED: from now, nothing counts, and it waits to go up.
        store.db(|c| belt_mark_serviced(c, now)).unwrap();
        let b = store.db(|c| belt_reminder(c, now)).unwrap().unwrap();
        assert!(!b.due && b.waiting);
        assert_eq!(b.line, "0.0 of 20 h · 0 of 90 days");
    }

    #[test]
    fn a_pass_takes_the_belt_reminder_and_sends_mark_serviced_back() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let profile = |service: i64| {
            let mut f = std::collections::BTreeMap::new();
            f.insert(
                "beltServiceAtMs",
                serde_json::json!({ "integerValue": service.to_string() }),
            );
            f.insert(
                "beltReminderKm",
                serde_json::json!({ "doubleValue": 300.0 }),
            );
            f.insert(
                "beltReminderDays",
                serde_json::json!({ "integerValue": "60" }),
            );
            f.insert(
                "beltReminderBasis",
                serde_json::json!({ "stringValue": "distance" }),
            );
            Ok((200, rest_doc("x/users/u1", &f).to_string()))
        };
        let replies = |reply, extra: bool| {
            let mut r = vec![query_reply(&[]), query_reply(&[]), query_reply(&[]), reply];
            if extra {
                r.push(Ok((200, "{}".into())));
            }
            FakeFirestore::answering(r)
        };
        let stored = |k: &str| store.db(|c| get_setting(c, k)).unwrap();

        let fake = replies(profile(SERVICED), false);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 1)).unwrap();
        assert_eq!(
            stored(maintenance::KEY_LAST_SERVICE_MS),
            Some(SERVICED.to_string())
        );
        assert_eq!(stored(maintenance::KEY_INTERVAL_KM).as_deref(), Some("300"));
        assert_eq!(
            stored(maintenance::KEY_INTERVAL_DAYS).as_deref(),
            Some("60")
        );
        assert_eq!(stored(maintenance::KEY_BASIS).as_deref(), Some("distance"));
        assert_eq!(stored(maintenance::KEY_INTERVAL_HOURS), None);

        // MARK SERVICED here: the profile's older date doesn't win, the new one goes up alone.
        let marked = SERVICED + 30 * DAY_MS;
        store.db(|c| belt_mark_serviced(c, marked)).unwrap();
        let fake = replies(profile(SERVICED), true);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 2)).unwrap();
        let patch = fake
            .bodies()
            .into_iter()
            .find_map(|b| b.get("writes").and_then(|w| w.as_array()).cloned())
            .expect("the patch went up");
        let w = &patch[0];
        assert_eq!(
            w["update"]["fields"]["beltServiceAtMs"]["integerValue"],
            marked.to_string()
        );
        let mut mask: Vec<String> = w["updateMask"]["fieldPaths"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        mask.sort();
        assert_eq!(mask, vec!["beltServiceAtMs", "uid", "updatedAtMs"]);
        assert_eq!(
            stored(maintenance::KEY_LAST_SERVICE_MS),
            Some(marked.to_string())
        );
        assert_eq!(stored(KEY_BELT_SERVICE_DIRTY), None);

        // The PC marked it later still: the phone takes it.
        let fake = replies(profile(marked + DAY_MS), false);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 3)).unwrap();
        assert!(fake.bodies().iter().all(|b| b.get("writes").is_none()));
        assert_eq!(
            stored(maintenance::KEY_LAST_SERVICE_MS),
            Some((marked + DAY_MS).to_string())
        );

        // A profile without it (an older PC build): no reminder on the phone.
        let fake = replies(profile_reply("x"), false);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 4)).unwrap();
        assert_eq!(stored(maintenance::KEY_LAST_SERVICE_MS), None);
        assert_eq!(stored(maintenance::KEY_INTERVAL_KM), None);
    }

    #[test]
    fn mark_serviced_waits_for_the_pcs_first_profile() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        store.db(|c| belt_mark_serviced(c, SERVICED)).unwrap();
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[]),
            query_reply(&[]),
            Ok((404, r#"{"error":{"status":"NOT_FOUND"}}"#.into())),
        ]);
        run(pull_pass(&fake, &store, &target(), "tok", &budget, 1)).unwrap();
        assert!(fake.bodies().iter().all(|b| b.get("writes").is_none()));
        let (date, dirty) = store
            .db(|c| {
                Ok((
                    get_setting(c, maintenance::KEY_LAST_SERVICE_MS)?,
                    get_setting(c, KEY_BELT_SERVICE_DIRTY)?,
                ))
            })
            .unwrap();
        assert_eq!(date, Some(SERVICED.to_string()), "kept while it waits");
        assert!(dirty.is_some());
    }

    #[test]
    fn totals_count_today_and_this_week() {
        let store = Mem::new();
        let now = Local::now();
        let midnight = persistence::local_midnight_ms(now);
        let week = week_start_ms(now);
        store
            .db(|c| {
                c.execute(
                    "INSERT INTO sessions (start_time, end_time, distance_meters, duration_seconds)
                     VALUES (?1, ?1, 1500, 900), (?2, ?2, 1000, 600)",
                    params![midnight + 1, week - 1],
                )
                .map(|_| ())
            })
            .unwrap();
        let t = store.db(|c| totals(c, now)).unwrap();
        assert_eq!((t.today_m, t.today_s), (1500.0, 900));
        assert_eq!((t.week_m, t.week_walks), (1500.0, 1));
        // LIFETIME_ODOMETER counts every walk, last week's too.
        assert_eq!(t.lifetime_m, 2500.0);
        assert!(week <= midnight);
    }

    #[test]
    fn the_week_widget_gets_seven_days_and_the_quota() {
        let store = Mem::new();
        let now = Local::now();
        let midnight = persistence::local_midnight_ms(now);
        store
            .db(|c| {
                c.execute(
                    "INSERT INTO sessions (start_time, end_time, distance_meters, duration_seconds)
                     VALUES (?1, ?1, 1500, 900), (?2, ?2, 1000, 600), (?3, ?3, 700, 600)",
                    params![midnight + 1, midnight - 1, midnight - 10 * DAY_MS],
                )
                .map(|_| ())
            })
            .unwrap();
        let t = store.db(|c| totals(c, now)).unwrap();
        assert_eq!(t.days_m.len(), 7);
        assert_eq!(t.days_m[6], 1500.0, "today last");
        assert_eq!(t.days_m[5], 1000.0, "yesterday");
        assert_eq!(t.days_m.iter().sum::<f64>(), 2500.0, "ten days back is out");
        assert_eq!(t.quota_km, None);
        store.db(|c| put_setting(c, KEY_QUOTA_KM, "5")).unwrap();
        assert_eq!(store.db(|c| totals(c, now)).unwrap().quota_km, Some(5.0));
        store.db(|c| put_setting(c, KEY_QUOTA_KM, "90")).unwrap();
        assert_eq!(
            store.db(|c| totals(c, now)).unwrap().quota_km,
            None,
            "out of range"
        );
    }

    #[test]
    fn the_quick_start_widget_lists_the_last_run_first() {
        let store = Mem::new();
        let picks = store.db(|c| program_picks(c, 3)).unwrap();
        assert_eq!(picks.len(), 3, "the seeded programs");
        assert!(picks.iter().all(|p| !p.last_run));
        let last = store
            .db(|c| program_picks(c, 99))
            .unwrap()
            .last()
            .unwrap()
            .id;
        store
            .db(|c| put_setting(c, programs::KEY_LAST_RUN, &last.to_string()))
            .unwrap();
        let picks = store.db(|c| program_picks(c, 3)).unwrap();
        assert_eq!(picks[0].id, last);
        assert!(picks[0].last_run);
        assert_eq!(picks.len(), 3);
        assert!(
            picks.iter().all(|p| !p.detail.is_empty()),
            "each has its Programs line"
        );
    }

    #[test]
    fn the_quick_start_widget_carries_each_programs_tally() {
        let store = Mem::new();
        let id = store.db(|c| program_picks(c, 1)).unwrap()[0].id;
        let runs = format!(r#"[{{"id":{id},"name":"Any"}}]"#);
        store
            .db(|c| {
                // Two parts of one walk (a minute apart) and a walk an hour later.
                c.execute(
                    "INSERT INTO sessions (start_time, end_time, distance_meters, duration_seconds, program_runs)
                     VALUES (0, 600000, 1000, 600, ?1), (660000, 1200000, 500, 540, ?1),
                            (4800000, 5400000, 800, 600, ?1)",
                    params![runs],
                )
                .map(|_| ())
            })
            .unwrap();
        let pick = store
            .db(|c| program_picks(c, 99))
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!(
            (pick.walks, pick.meters, pick.last_end_ms),
            (2, 2300.0, Some(5_400_000))
        );
        let never = store
            .db(|c| program_picks(c, 99))
            .unwrap()
            .into_iter()
            .find(|p| p.id != id)
            .unwrap();
        assert_eq!((never.walks, never.last_end_ms), (0, None));
    }

    #[test]
    fn intensity_spans_follow_speed_and_incline_by_the_minute() {
        let at = |ms: i64, speed: f32, incline: f32| Sample {
            timestamp: Some(ms),
            speed,
            incline,
            ..Sample::default()
        };
        let start = 1_000_000;
        let mut samples = Vec::new();
        // Minute by minute: easy 3 km/h, brisk 5 km/h flat (3.4 METs) twice,
        // 5 km/h at 10 % (7.7 METs), easy again, then 4 km/h at 5 % (4.6).
        for (m, (speed, incline)) in [
            (3.0, 0.0),
            (5.0, 0.0),
            (5.0, 0.0),
            (5.0, 10.0),
            (3.0, 0.0),
            (4.0, 5.0),
        ]
        .into_iter()
        .enumerate()
        {
            for s in 0..60 {
                samples.push(at(start + m as i64 * 60_000 + s * 1000, speed, incline));
            }
        }
        let spans = intensity_spans(&samples, start, start + 6 * 60_000 + 10_000);
        assert_eq!(
            spans,
            vec![
                IntensitySpan {
                    start_ms: start + 60_000,
                    end_ms: start + 180_000,
                    vigorous: false
                },
                IntensitySpan {
                    start_ms: start + 180_000,
                    end_ms: start + 240_000,
                    vigorous: true
                },
                IntensitySpan {
                    start_ms: start + 300_000,
                    end_ms: start + 360_000,
                    vigorous: false
                },
            ]
        );
        assert!(intensity_spans(&samples, start, start).is_empty());
        // A flat 4.0 km/h is about 2.9 METs: under moderate.
        assert!(crate::engine::walking_mets(4.0, 0.0) < MODERATE_METS);
        assert_eq!(crate::engine::walking_mets(0.0, 10.0), 0.0);
    }

    #[test]
    fn an_export_keeps_readings_inside_the_walk_and_needs_some_time() {
        let mut s = Session {
            start_time: 1_000_000,
            end_time: 1_060_000,
            duration_seconds: 60,
            distance_meters: 80.0,
            steps: 99.6,
            raw_distance_meters: 80.0,
            calories: 4.0,
            raw_steps: 0.0,
            estimated_steps: 0.0,
            avg_speed: 4.8,
            raw_avg_speed: 4.8,
            avg_incline: 0.0,
            strava_id: None,
            neural_heat: 0.0,
            neural_ticks: 0,
            last_hardware_time: 0,
            hardware_time_offset: 0,
            avg_heart_rate: None,
            max_heart_rate: None,
            program_name: None,
            program_runs: Vec::new(),
            avg_cadence: None,
            climb_m: 0.0,
            backed_up: true,
            from_device: Some(String::new()),
            id: Some(1),
        };
        let reading = |at: i64, hr: Option<u16>| Sample {
            timestamp: Some(at),
            heart_rate: hr,
            ..Sample::default()
        };
        let samples = vec![
            reading(999_000, Some(90)),
            reading(1_000_000, Some(100)),
            reading(1_001_000, None),
            reading(1_059_000, Some(110)),
            reading(1_060_000, Some(120)),
        ];
        let w = export_of("c9", 3, s.clone(), samples, None).unwrap();
        assert_eq!(
            w.heart.iter().map(|h| h.bpm).collect::<Vec<_>>(),
            vec![100, 110]
        );
        assert_eq!(w.steps, 100);
        assert_eq!(w.title, "NEON STRIDER // 0.08 KM UPLINK");
        // No end time: the duration gives one.
        s.end_time = 0;
        assert_eq!(
            export_of("c9", 3, s.clone(), vec![], None).unwrap().end_ms,
            1_060_000
        );
        s.duration_seconds = 0;
        assert!(export_of("c9", 3, s, vec![], None).is_none());
    }

    fn bare_session() -> Session {
        Session {
            start_time: 0,
            end_time: 0,
            duration_seconds: 0,
            distance_meters: 0.0,
            steps: 0.0,
            raw_distance_meters: 0.0,
            calories: 0.0,
            raw_steps: 0.0,
            estimated_steps: 0.0,
            avg_speed: 0.0,
            raw_avg_speed: 0.0,
            avg_incline: 0.0,
            strava_id: None,
            neural_heat: 0.0,
            neural_ticks: 0,
            last_hardware_time: 0,
            hardware_time_offset: 0,
            avg_heart_rate: None,
            max_heart_rate: None,
            program_name: None,
            program_runs: Vec::new(),
            avg_cadence: None,
            climb_m: 0.0,
            backed_up: false,
            from_device: None,
            id: Some(1),
        }
    }

    /// One reading a second: `(speed km/h, incline %)` for each second, with
    /// the distance it walks.
    fn belt(start: i64, seconds: &[(f32, f32)]) -> Vec<Sample> {
        let mut distance = 0.0f32;
        seconds
            .iter()
            .enumerate()
            .map(|(i, (speed, incline))| {
                distance += speed / 3.6;
                Sample {
                    timestamp: Some(start + i as i64 * 1000),
                    speed: *speed,
                    incline: *incline,
                    distance,
                    ..Sample::default()
                }
            })
            .collect()
    }

    #[test]
    fn climb_spans_join_climbing_minutes_and_add_up_to_the_climb() {
        let start = 1_000_000;
        // A flat minute, two minutes at 3.6 km/h and 10 % (6 m each), a flat
        // minute, then a minute at 5 %.
        let mut secs = vec![(3.6, 0.0); 60];
        secs.extend(vec![(3.6, 10.0); 120]);
        secs.extend(vec![(3.6, 0.0); 60]);
        secs.extend(vec![(3.6, 5.0); 60]);
        let samples = belt(start, &secs);
        let spans = climb_spans(&samples, start, start + 300_000);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert_eq!(
            (spans[0].start_ms, spans[0].end_ms),
            (start + 60_000, start + 180_000)
        );
        assert!((spans[0].metres - 12.0).abs() < 0.01, "{spans:?}");
        assert_eq!(
            (spans[1].start_ms, spans[1].end_ms),
            (start + 240_000, start + 300_000)
        );
        assert!((spans[1].metres - 3.0).abs() < 0.01, "{spans:?}");
        let total: f64 = spans.iter().map(|s| s.metres).sum();
        let climb = crate::climb::climb_over(
            samples
                .iter()
                .map(|s| (s.distance as f64, s.incline as f64)),
        );
        assert!((total - climb).abs() < 1e-6);
        assert!(climb_spans(&belt(start, &[(3.6, 0.0); 90]), start, start + 90_000).is_empty());
    }

    #[test]
    fn walk_segments_mark_the_belt_standing_still() {
        let start = 1_000_000;
        // 30 s walking, 20 s still, 5 s still is too short to count, then
        // walking, then 15 s still at the end.
        let mut secs = vec![(4.0, 0.0); 30];
        secs.extend(vec![(0.0, 0.0); 20]);
        secs.extend(vec![(4.0, 0.0); 30]);
        secs.extend(vec![(0.0, 0.0); 5]);
        secs.extend(vec![(4.0, 0.0); 30]);
        secs.extend(vec![(0.0, 0.0); 15]);
        let end = start + secs.len() as i64 * 1000;
        let segments = walk_segments(&belt(start, &secs), start, end);
        let shape: Vec<_> = segments
            .iter()
            .map(|s| {
                (
                    (s.start_ms - start) / 1000,
                    (s.end_ms - start) / 1000,
                    s.paused,
                )
            })
            .collect();
        assert_eq!(
            shape,
            vec![
                (0, 30, false),
                (30, 50, true),
                (50, 115, false),
                (115, 130, true)
            ]
        );
        // A walk that never stopped is one walking segment.
        let steady = walk_segments(&belt(start, &[(4.0, 0.0); 60]), start, start + 60_000);
        assert_eq!(
            steady,
            vec![WalkSegment {
                start_ms: start,
                end_ms: start + 60_000,
                paused: false
            }]
        );
    }

    #[test]
    fn walk_notes_name_the_programs_and_the_climb() {
        let mut s = Session {
            climb_m: 61.4,
            avg_incline: 4.25,
            ..bare_session()
        };
        assert_eq!(
            walk_notes(&s),
            "Treadmill walk recorded by Neon Strider. Climbed 61 m at an average incline of 4.2 %."
        );
        s.program_runs = vec![crate::programs::ProgramRan {
            id: Some(3),
            name: "VO2 max".into(),
        }];
        s.climb_m = 0.0;
        assert_eq!(
            walk_notes(&s),
            "Treadmill walk recorded by Neon Strider. Program: VO2 max."
        );
        s.program_runs.clear();
        s.program_name = Some("Workday + Brisk".into());
        assert_eq!(
            walk_notes(&s),
            "Treadmill walk recorded by Neon Strider. Programs: Workday, Brisk."
        );
    }

    #[test]
    fn an_export_carries_speed_climbs_segments_and_notes() {
        let start = 1_000_000;
        let mut secs = vec![(4.5, 0.0); 60];
        secs.extend(vec![(4.0, 10.0); 120]);
        secs.extend(vec![(0.0, 0.0); 30]);
        let samples = belt(start, &secs);
        let session = Session {
            start_time: start,
            end_time: start + 210_000,
            duration_seconds: 210,
            climb_m: 13.3,
            avg_incline: 5.7,
            program_name: Some("VO2 max".into()),
            ..bare_session()
        };
        let w = export_of("c1", 5, session, samples, None).unwrap();
        assert_eq!(w.speed.len(), 210);
        assert_eq!(
            w.speed[0],
            SpeedReading {
                at_ms: start,
                kmh: 4.5
            }
        );
        assert_eq!(w.climbs.len(), 1);
        assert_eq!(w.segments.iter().filter(|s| s.paused).count(), 1);
        assert!(w.notes.contains("Program: VO2 max."), "{}", w.notes);
    }

    /// A phone walk of `samples` seconds, saved and queued as `pocket_walks`
    /// queues it with DATA_HAVEN on.
    fn phone_walk(store: &Mem, samples: usize) -> i64 {
        store
            .db(|c| {
                let id = persistence::create_session(c, 1_000_000)?;
                for i in 0..samples {
                    persistence::insert_sample(
                        c,
                        id,
                        &Sample {
                            speed: 3.5,
                            distance: i as f32,
                            ..Sample::default()
                        },
                        1_000_000 + i as i64 * 1000,
                    )?;
                }
                c.execute(
                    "UPDATE sessions SET end_time = ?2, duration_seconds = ?3, distance_meters = ?3
                     WHERE id = ?1",
                    params![id, 1_000_000 + samples as i64 * 1000, samples as i64],
                )?;
                crate::pocket_walks::walk_ended(c, id, 2_000_000)?;
                Ok(id)
            })
            .unwrap()
    }

    #[test]
    fn a_pass_sends_the_phone_walk_first_and_marks_it_backed_up() {
        let store = Mem::new();
        let id = phone_walk(&store, 30);
        let fake = FakeFirestore::default();
        let sent = run(push_pass(&fake, &store, &target(), "tok", 3_000_000)).unwrap();
        assert_eq!(sent, 1);
        let bodies = fake.bodies();
        let session = &bodies[0]["writes"][0]["update"];
        assert!(
            session["name"]
                .as_str()
                .unwrap()
                .contains("/users/u1/sessions/"),
            "{session}"
        );
        let device = store.db(|c| device_id(c)).unwrap();
        assert_eq!(
            session["fields"]["sourceDeviceId"]["stringValue"].as_str(),
            Some(device.as_str()),
            "the phone's own device id"
        );
        let (waiting, synced): (i64, Option<i64>) = store
            .db(|c| {
                Ok((
                    c.query_row("SELECT COUNT(*) FROM cloud_outbox", [], |r| r.get(0))?,
                    c.query_row(
                        "SELECT cloud_synced_ms FROM sessions WHERE id = ?1",
                        params![id],
                        |r| r.get(0),
                    )?,
                ))
            })
            .unwrap();
        assert_eq!((waiting, synced), (0, Some(3_000_000)));
        assert_eq!(
            PocketHaven::load(None, &store, &Vault::default())
                .view(&store, Local::now())
                .upload_waiting,
            0
        );
    }

    #[test]
    fn offline_the_walk_waits_and_the_pass_says_why() {
        let store = Mem::new();
        phone_walk(&store, 5);
        let fake = FakeFirestore::answering(vec![Err(())]);
        let err = run(push_pass(&fake, &store, &target(), "tok", 3_000_000)).unwrap_err();
        assert_eq!(err, PassError::Write(WriteError::Network));
        let h = PocketHaven::load(None, &store, &Vault::default());
        assert_eq!(h.view(&store, Local::now()).upload_waiting, 1);
        // Within its backoff nothing goes; after it, the walk does.
        let fake = FakeFirestore::default();
        assert_eq!(
            run(push_pass(&fake, &store, &target(), "tok", 3_000_001)).unwrap(),
            0
        );
        assert_eq!(
            run(push_pass(
                &fake,
                &store,
                &target(),
                "tok",
                3_000_000 + 31_000
            ))
            .unwrap(),
            1
        );
    }

    #[test]
    fn a_pulled_copy_of_the_phone_walk_changes_nothing() {
        let store = Mem::new();
        let id = phone_walk(&store, 5);
        run(push_pass(
            &FakeFirestore::default(),
            &store,
            &target(),
            "tok",
            3_000_000,
        ))
        .unwrap();
        let me = store.db(|c| device_id(c)).unwrap();
        let cloud_id: String = store
            .db(|c| {
                c.query_row(
                    "SELECT cloud_id FROM sessions WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
            })
            .unwrap();
        let mut w = firestore::walk_from_doc(
            &firestore::parse_get(
                200,
                &rest_doc(
                    &format!(
                        "projects/p/databases/(default)/documents/users/u1/sessions/{cloud_id}"
                    ),
                    &session_fields("u1", &me, &walk(), 3_000_000),
                )
                .to_string(),
            )
            .unwrap()
            .unwrap(),
        )
        .unwrap();
        w.cloud_id = cloud_id;
        let plan = store.db(|c| pull::plan_walk(c, &w, &me, None)).unwrap();
        assert!(
            matches!(plan, pull::Plan::Skip | pull::Plan::Update(_)),
            "never fetched again"
        );
    }

    #[test]
    fn a_pass_takes_the_pcs_treadmill_profile_once() {
        let store = Mem::new();
        let mut f = std::collections::BTreeMap::new();
        f.insert("beltLoopCm", serde_json::json!({ "doubleValue": 281.5 }));
        f.insert("updatedAtMs", serde_json::json!({ "integerValue": "50" }));
        let doc = rest_doc("x/users/u1/treadmills/AABBCCDDEEFF", &f);
        let budget = ReadBudget::default();
        let rev = treadmills_rev();
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[]),
            query_reply(std::slice::from_ref(&doc)),
            profile_reply("x"),
        ]);
        let report = run(pull_pass(&fake, &store, &target(), "tok", &budget, 1)).unwrap();
        assert_eq!(report.treadmills, vec!["AABBCCDDEEFF".to_string()]);
        assert!(treadmills_rev() > rev);
        assert_eq!(
            store
                .db(|c| get_setting(c, "beltLoop:AABBCCDDEEFF"))
                .unwrap()
                .as_deref(),
            Some("281.5")
        );
        assert_eq!(
            store
                .db(|c| get_setting(c, "calibrationPoints:AABBCCDDEEFF"))
                .unwrap()
                .as_deref(),
            Some("[]")
        );
        // Read again inside the clock slack: nothing changed, nothing reported.
        let fake = FakeFirestore::answering(vec![
            query_reply(&[]),
            query_reply(&[]),
            query_reply(&[doc]),
            profile_reply("x"),
        ]);
        let report = run(pull_pass(&fake, &store, &target(), "tok", &budget, 2)).unwrap();
        assert!(report.treadmills.is_empty());
    }

    fn treadmill_doc(id: &str, belt_cm: f64, updated: i64) -> serde_json::Value {
        let mut f = std::collections::BTreeMap::new();
        f.insert("beltLoopCm", serde_json::json!({ "doubleValue": belt_cm }));
        f.insert(
            "updatedAtMs",
            serde_json::json!({ "integerValue": updated.to_string() }),
        );
        rest_doc(&format!("x/users/u1/treadmills/{id}"), &f)
    }

    /// The belt loops the phone sent, by treadmill.
    fn treadmills_sent(fake: &FakeFirestore) -> Vec<(String, f64)> {
        fake.bodies()
            .iter()
            .filter_map(|b| b.get("writes").and_then(|w| w.as_array()).cloned())
            .flatten()
            .filter_map(|w| {
                let name = w["update"]["name"].as_str()?;
                let id = name.split("/treadmills/").nth(1)?.to_string();
                let belt = w["update"]["fields"]["beltLoopCm"]["doubleValue"].as_f64()?;
                Some((id, belt))
            })
            .collect()
    }

    #[test]
    fn a_treadmill_calibrated_on_the_phone_goes_up_and_each_change_follows() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let id = "A1A1A1A1A1A1";
        store
            .db(|c| {
                put_setting(c, &format!("beltLoop:{id}"), "282")?;
                put_setting(
                    c,
                    &format!("calibrationPoints:{id}"),
                    r#"[{"speed":3.0,"stride_length_cm":70.0,"distance_scale":0.95,"runs":2}]"#,
                )
            })
            .unwrap();
        let fake = FakeFirestore::answering(vec![query_reply(&[]), Ok((200, "{}".into()))]);
        let changed = run(treadmills_pass(
            &fake,
            &store,
            &target(),
            "tok",
            &budget,
            100,
        ))
        .unwrap();
        assert!(changed.is_empty(), "nothing came down");
        assert_eq!(treadmills_sent(&fake), vec![(id.to_string(), 282.0)]);
        let points = fake.bodies().iter().any(|b| {
            b.to_string().contains("calibrationPoints")
                && b.to_string().contains("stride_length_cm")
        });
        assert!(points, "the points go up with it");

        // Unchanged: nothing goes up.
        let fake = FakeFirestore::answering(vec![query_reply(&[])]);
        run(treadmills_pass(
            &fake,
            &store,
            &target(),
            "tok",
            &budget,
            200,
        ))
        .unwrap();
        assert!(treadmills_sent(&fake).is_empty());

        // A new belt loop on the phone: it goes up again.
        store
            .db(|c| put_setting(c, &format!("beltLoop:{id}"), "290"))
            .unwrap();
        let fake = FakeFirestore::answering(vec![query_reply(&[]), Ok((200, "{}".into()))]);
        run(treadmills_pass(
            &fake,
            &store,
            &target(),
            "tok",
            &budget,
            300,
        ))
        .unwrap();
        assert_eq!(treadmills_sent(&fake), vec![(id.to_string(), 290.0)]);
    }

    #[test]
    fn a_phone_that_only_took_profiles_takes_the_pcs_copy_before_sending_anything() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let id = "B2B2B2B2B2B2";
        // What an older build left: the PC's copy taken, the cursor past it,
        // and no record of it.
        store
            .db(|c| {
                put_setting(c, &format!("beltLoop:{id}"), "281.5")?;
                put_setting(c, "calibrationPoints:B2B2B2B2B2B2", "[]")?;
                pull::set_cursor(c, KEY_TREADMILLS_CURSOR, "u1", 5_000_000)
            })
            .unwrap();
        let doc = treadmill_doc(id, 290.0, 4_000_000);
        let fake = FakeFirestore::answering(vec![query_reply(&[doc])]);
        let changed = run(treadmills_pass(
            &fake,
            &store,
            &target(),
            "tok",
            &budget,
            6_000_000,
        ))
        .unwrap();
        assert_eq!(changed, vec![id.to_string()]);
        assert!(
            treadmills_sent(&fake).is_empty(),
            "the PC's copy is not overwritten"
        );
        let query = fake.bodies()[0].to_string();
        assert!(
            !query.contains("5000000") && !query.contains("4400000"),
            "read from the start: {query}"
        );
        assert_eq!(
            store
                .db(|c| get_setting(c, &format!("beltLoop:{id}")))
                .unwrap()
                .as_deref(),
            Some("290.0")
        );
    }

    #[test]
    fn the_pcs_copy_of_the_treadmill_in_use_waits_for_a_still_belt() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let id = "C3C3C3C3C3C3";
        store
            .db(|c| put_setting(c, &format!("beltLoop:{id}"), "282"))
            .unwrap();
        // Sent once, so the treadmill has its record.
        let fake = FakeFirestore::answering(vec![query_reply(&[]), Ok((200, "{}".into()))]);
        run(treadmills_pass(
            &fake,
            &store,
            &target(),
            "tok",
            &budget,
            100,
        ))
        .unwrap();

        set_busy_treadmill(Some(id.to_string()));
        let doc = treadmill_doc(id, 295.0, 1_000);
        let fake = FakeFirestore::answering(vec![query_reply(std::slice::from_ref(&doc))]);
        let changed = run(treadmills_pass(
            &fake,
            &store,
            &target(),
            "tok",
            &budget,
            2_000,
        ))
        .unwrap();
        assert!(changed.is_empty(), "waits while the belt runs");
        assert_eq!(
            store
                .db(|c| get_setting(c, &format!("beltLoop:{id}")))
                .unwrap()
                .as_deref(),
            Some("282")
        );

        set_busy_treadmill(None);
        let fake = FakeFirestore::answering(vec![query_reply(&[doc])]);
        let changed = run(treadmills_pass(
            &fake,
            &store,
            &target(),
            "tok",
            &budget,
            3_000,
        ))
        .unwrap();
        assert_eq!(changed, vec![id.to_string()]);
        assert!(treadmills_sent(&fake).is_empty());
        assert_eq!(
            store
                .db(|c| get_setting(c, &format!("beltLoop:{id}")))
                .unwrap()
                .as_deref(),
            Some("295.0")
        );
    }

    fn program_doc(id: &str, p: &Program, updated: i64) -> serde_json::Value {
        rest_doc(
            &format!("x/users/u1/programs/{id}"),
            &crate::cloud::programs::program_fields("u1", p, updated),
        )
    }

    fn stored(store: &Mem) -> Vec<Program> {
        store.db(|c| stored_programs(c)).unwrap().0
    }

    /// The commits the fake was sent, as program names (DELETED for a tombstone).
    fn pushed(fake: &FakeFirestore) -> Vec<String> {
        fake.bodies()
            .iter()
            .filter_map(|b| b.get("writes").and_then(|w| w.as_array()).cloned())
            .flatten()
            .filter_map(|w| {
                w["update"]["fields"]["name"]["stringValue"]
                    .as_str()
                    .map(str::to_string)
            })
            .collect()
    }

    #[test]
    fn a_program_edited_on_the_pc_replaces_the_phones_seed_of_that_name() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let mut workday = programs::seed_programs()
            .into_iter()
            .find(|p| p.name == "Workday")
            .unwrap();
        workday.steps[0].speed_kmh = 3.4;
        workday.note = None;
        let rev = programs_rev();
        let fake = FakeFirestore::answering(vec![query_reply(&[program_doc("c1", &workday, 50)])]);
        assert!(run(programs_pass(&fake, &store, &target(), "tok", &budget, 100)).unwrap());
        assert!(programs_rev() > rev, "the deck reads them again");
        let list = stored(&store);
        let here: Vec<_> = list.iter().filter(|p| p.name == "Workday").collect();
        assert_eq!(here.len(), 1, "matched by name, not added twice");
        assert_eq!(here[0].steps[0].speed_kmh, 3.4);
        assert!(
            pushed(&fake).is_empty(),
            "the phone's own seeds stay on the phone: {:?}",
            pushed(&fake)
        );
        // The next pass finds nothing new and sends nothing.
        let fake = FakeFirestore::answering(vec![query_reply(&[])]);
        assert!(!run(programs_pass(&fake, &store, &target(), "tok", &budget, 200)).unwrap());
        assert!(pushed(&fake).is_empty());
    }

    #[test]
    fn a_program_made_on_the_phone_goes_up_and_a_deletion_sends_a_tombstone() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let (mut list, mut next) = store.db(|c| stored_programs(c)).unwrap();
        let mut mine = list[0].clone();
        mine.name = "Lunch loop".into();
        mine.note = None;
        let id = place_program(&mut list, &mut next, None, mine);
        store.db(|c| store_programs(c, &list, next)).unwrap();
        let fake = FakeFirestore::answering(vec![query_reply(&[]), Ok((200, "{}".into()))]);
        run(programs_pass(&fake, &store, &target(), "tok", &budget, 100)).unwrap();
        assert_eq!(pushed(&fake), vec!["Lunch loop".to_string()]);
        list.retain(|p| p.id != id);
        store.db(|c| store_programs(c, &list, next)).unwrap();
        let fake = FakeFirestore::answering(vec![query_reply(&[]), Ok((200, "{}".into()))]);
        run(programs_pass(&fake, &store, &target(), "tok", &budget, 200)).unwrap();
        assert_eq!(pushed(&fake), vec!["DELETED".to_string()]);
    }

    #[test]
    fn a_deletion_from_the_pc_waits_while_the_program_runs_here() {
        let store = Mem::new();
        let budget = ReadBudget::default();
        let p = stored(&store)
            .into_iter()
            .find(|p| p.name == "Focus")
            .unwrap();
        let fake = FakeFirestore::answering(vec![query_reply(&[program_doc("c9", &p, 50)])]);
        run(programs_pass(&fake, &store, &target(), "tok", &budget, 100)).unwrap();
        let mut gone = rest_doc(
            "x/users/u1/programs/c9",
            &crate::cloud::programs::program_tombstone("u1", 60),
        );
        gone["name"] = serde_json::json!("x/users/u1/programs/c9");
        set_running_program(Some(p.id));
        let fake = FakeFirestore::answering(vec![query_reply(std::slice::from_ref(&gone))]);
        run(programs_pass(&fake, &store, &target(), "tok", &budget, 200)).unwrap();
        assert!(
            stored(&store).iter().any(|q| q.id == p.id),
            "kept while it runs"
        );
        set_running_program(None);
        let fake = FakeFirestore::answering(vec![query_reply(&[gone])]);
        run(programs_pass(&fake, &store, &target(), "tok", &budget, 300)).unwrap();
        assert!(
            !stored(&store).iter().any(|q| q.id == p.id),
            "deleted once it ended"
        );
    }
}

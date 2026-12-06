//! The Kotlin-facing surface (UniFFI, `uniffi` feature): the Android app's
//! deck link drives the same engine the desktop does.
//!
//! The Android app owns the Bluetooth radio (`BluetoothGatt`). It hands the
//! core a [`DeckWriter`] for the bytes to write to the deck's control
//! characteristic, and feeds back what the radio does: [`Deck::link_up`] and
//! [`Deck::link_down`] for the link, [`Deck::on_notification`] for each status
//! notification, [`Deck::scan_found`] and [`Deck::scan_finished`] for a scan,
//! and [`Deck::set_radio`] for permissions and Bluetooth switched on or off.
//! It calls [`Deck::tick`] on its foreground service's beat; the answer says
//! what to do next (scan, connect, drop the link) and when to call again.
//! The engine and the link plan are `pocket.rs`, so the desktop's tests
//! drive the same code. The user's presses come in through
//! [`Deck::dispatch`] and the link's ([`Deck::scan`], [`Deck::connect`],
//! [`Deck::forget`], the Labs switch); [`Deck::snapshot`] is what to show.
//!
//! The belt-safety rule holds here as on the desktop, because it is the same
//! engine: a new link holds the automatic start (`reset_connection`), and
//! only a [`DeckCommand`] (a press) asks for a start.
//!
//! Kept small on purpose; it grows with the Android steps. The programs
//! (#560) are the desktop's, kept in the phone's database: [`Deck::program`],
//! [`Deck::save_program`] and [`Deck::delete_program`] edit them with the
//! desktop's checks, [`Deck::fit_program_to_deck`] is FIT_TO_DECK, and
//! [`Deck::program_editor`] gives what the editor needs (the speed range,
//! STRIDE_FIT, the maximum heart rate, ZONE_TILT). The phone's settings (the Labs switch, the remembered
//! treadmill) and its walks (#559, `pocket_walks.rs`) go in neon-core's
//! database in the folder the app gives [`Deck::new`], the same schema as
//! the desktop's; with no folder the walks stay in memory.
//!
//! HEART_LINK on the phone (#581) rides the same beat: [`TickPlan::heart`]
//! says what to do with the heart rate sensor's link, and the `heart_*`
//! calls feed back its scan, link and Heart Rate Measurement bytes
//! (`pocket_heart.rs`). Its reading goes to the walk and the snapshot, and
//! to a running program's heart zone (#560), which only trims a moving belt.
//!
//! DATA_HAVEN and BIO_FEED on the phone (#556, #557) are [`Haven`]: the
//! account, the pull of every device's walks into that database, History's
//! totals and the walks for Health Connect (`pocket_haven.rs`). Its calls
//! that go to the network wait for the answer, so Kotlin calls them off the
//! main thread. Its TLS is rustls with Mozilla's roots (`phone_http`).
//!
//! Strava from the phone (#582) is [`Strava`]: the phone's own sign-in, its
//! token set in the Keystore through the same [`SecretStore`], and the
//! auto-sync of the phone's walks (`pocket_strava.rs`). Its network calls
//! wait too.

use crate::cloud::config::{self, ConfigSource, OwnProject, ProjectConfig};
use crate::cloud::firebase::{self, SignIn};
use crate::cloud::firestore::{ReadError, WriteError};
use crate::cloud::{self, AuthError};
use crate::persistence::{self, DbHost, SettingsStore};
pub use crate::pocket::DeckProfileView;
pub use crate::pocket::{
    DeckCommand, FoundDeck, LinkFailure, LinkStep, PhoneLinkPhase, PhoneLinkView, RadioState,
    TickPlan,
};
use crate::pocket::{MemoryStore, PocketDeck};
pub use crate::pocket_calibration::{CalibrationPress, CalibrationView};
use crate::pocket_haven::{self, PassError, PocketHaven, ReadBudget, TokenPlan};
pub use crate::pocket_haven::{
    BeltReminder, BioFeedWork, ClimbSpan, HavenAccount, HavenProject, HavenTotals, HavenView,
    HeartReading, IntensitySpan, ProgramPick, SpeedReading, WalkExport, WalkRow, WalkSegment,
};
pub use crate::pocket_heart::{HeartLinkView, HeartStep};
use crate::pocket_strava::{self, PocketStrava};
pub use crate::pocket_strava::{StravaView, WalkStrava};
use crate::pocket_theme;
pub use crate::pocket_theme::PhoneTheme;
use crate::pocket_update;
use crate::pocket_walks::{MemoryWalks, StoreWalks, WalkBook};
pub use crate::programs::fit_to_deck::FitToDeckOffer;
use crate::programs::ProgramPhase;
pub use crate::programs::{HeartZone, Program, ProgramStep, PulseEnd, StepKind, ZoneTrim};
use crate::protocol::MachineStatus;
pub use crate::traffic::TrafficSnapshot;
use crate::util::now_ms;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// Writes bytes to the deck's control characteristic. The Android app
/// implements it over its `BluetoothGatt`.
#[uniffi::export(callback_interface)]
pub trait DeckWriter: Send + Sync {
    /// Write one packet. False when the write failed (the packet is then not
    /// counted as sent, and the engine sends it again).
    fn write(&self, bytes: Vec<u8>) -> bool;
}

/// A command the engine refused, in plain words. The field is `reason`, not
/// `message`: Kotlin exceptions already have a `message`, and UniFFI's Kotlin
/// for a field of that name doesn't compile.
#[derive(Debug, Clone, PartialEq, uniffi::Error)]
pub enum CoreError {
    Refused { reason: String },
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoreError::Refused { reason } => f.write_str(reason),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<String> for CoreError {
    fn from(reason: String) -> Self {
        CoreError::Refused { reason }
    }
}

/// What the deck reports, in the engine's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DeckStatus {
    Stopped,
    Starting,
    Running,
    Paused,
    Stopping,
}

impl From<MachineStatus> for DeckStatus {
    fn from(s: MachineStatus) -> Self {
        match s {
            MachineStatus::Stopped => DeckStatus::Stopped,
            MachineStatus::Starting => DeckStatus::Starting,
            MachineStatus::Running => DeckStatus::Running,
            MachineStatus::Paused => DeckStatus::Paused,
            MachineStatus::Stopping => DeckStatus::Stopping,
        }
    }
}

/// The link as the core sees it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LinkView {
    pub connected: bool,
    /// Linked, but no status frame yet.
    pub awaiting_first_frame: bool,
    /// The phone link: its Labs switch, state, words, scan list and the
    /// remembered treadmill.
    pub phone: PhoneLinkView,
}

/// The deck: its status, the calibrated speed and the incline.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeckView {
    pub status: DeckStatus,
    /// The belt's speed, calibrated km/h.
    pub speed_kmh: f32,
    pub incline_level: u8,
    /// The incline as a calibrated grade, %.
    pub incline_pct: f32,
    /// A new link holds the automatic start until the belt is seen moving or
    /// the user presses a start.
    pub hold_auto_start: bool,
    /// Why a start can't go out now (the deck is asleep or still winding down).
    pub start_refusal: Option<String>,
    /// The screen-awake setting (on by default).
    pub keep_awake: bool,
    /// Keep the screen on now: the setting is on and the belt runs.
    pub keep_screen_on: bool,
}

/// The walk under way.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SessionView {
    pub active: bool,
    pub duration_s: i64,
    pub distance_m: f64,
    pub steps: f64,
    /// ALTITUDE_GAIN: metres climbed this walk.
    pub climb_m: f64,
    /// METABOLIC_BURN: kcal this walk.
    pub calories: f64,
    /// GAIT_TEMPO: the deck's steps per minute, none while it gives none.
    pub cadence_spm: Option<u32>,
    /// Walks saved at their end since the app started: History reloads and
    /// DATA_HAVEN syncs when it changes.
    pub saved_walks: u32,
}

/// The running program.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgramView {
    pub id: u32,
    pub name: String,
    pub step_index: u32,
    pub step_count: u32,
    pub seconds_remaining: Option<u32>,
    pub paused: bool,
    /// Paused until GO: its next step would start a still belt.
    pub waiting: bool,
    /// Between cycles of a repeating program.
    pub resting: bool,
    pub speed_kmh: f32,
    pub incline_pct: f32,
    /// The walking step's kind and its count within that kind, as Rust
    /// labels it for the desktop (`INTERVAL 3/5`); none for a step with no
    /// kind and while resting.
    pub kind_label: Option<String>,
    /// 1-based.
    pub cycle: u32,
    /// The program repeats every few minutes.
    pub repeats: bool,
    /// Whole seconds until the whole run ends; none when it repeats or a
    /// step still to come has no fixed end.
    pub program_seconds_remaining: Option<u32>,
    /// The step's heart zone or cool-down pulse target in Rust's words
    /// (`ZONE // LOCKED`, `PULSE // HIGH`), with a sentence and the bpm.
    pub heart: Option<ProgramHeart>,
    /// PASS's note (`CYCLE 2 PASSED`) while the rest it began lasts.
    pub pass_label: Option<String>,
}

/// A running step's heart zone or cool-down target, as the desktop's
/// PULSE_RATE shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgramHeart {
    pub label: String,
    pub message: String,
    /// The zone's bounds, or the cool-down's target twice.
    pub low_bpm: u32,
    pub high_bpm: u32,
}

/// What the program editor needs from the engine.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgramEditorView {
    /// A step's speed is 0 or from the floor to the top, calibrated km/h.
    pub min_speed_kmh: f32,
    pub max_speed_kmh: f32,
    /// STRIDE_FIT, none while unset: the editor flags a step above it.
    pub stride_fit_kmh: Option<f32>,
    /// Zones are a share of this, bpm.
    pub max_heart_rate_bpm: u32,
    /// ZONE_TILT: each zone may trim incline too.
    pub zone_tilt: bool,
    pub max_steps: u32,
    pub max_name_chars: u32,
    /// A cool-down's pulse target, % of max: its range and the default.
    pub pulse_min_pct: f32,
    pub pulse_max_pct: f32,
    pub pulse_default_pct: f32,
}

/// A program the user can run.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgramSummary {
    pub id: u32,
    pub name: String,
    /// The desktop's line under the name: "10 min · 4.0 km/h · 5.0% · ≈0.7 km".
    pub detail: String,
    /// Why the program is built this way, for the seeded programs.
    pub note: Option<String>,
    /// The program run last (the desktop's LAST_RUN tag).
    pub last_run: bool,
    /// FIT_TO_DECK's offer, for an unedited seed with a step above STRIDE_FIT.
    pub fit_to_deck: Option<FitToDeckOffer>,
}

/// What to show: a subset of the desktop's `AppSnapshot`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CoreSnapshot {
    pub link: LinkView,
    pub deck: DeckView,
    pub session: SessionView,
    pub program: Option<ProgramView>,
    /// HEART_LINK (#581): the sensor's link, the scan list and the reading.
    pub heart_rate: HeartLinkView,
    /// The program's last message (a rest ending soon, a wait for GO).
    pub program_message: Option<String>,
    /// Bumped on each change to the program list: read [`Deck::programs`] again.
    pub programs_version: u32,
    /// ZONE_TILT (a Labs switch, off by default).
    pub zone_tilt: bool,
    /// GROUND_TRUTH (#561): the calibration card, in Rust's words.
    pub calibration: CalibrationView,
    /// Diagnostics (#561): DECK_PROFILE and the traffic recorder.
    pub deck_profile: DeckProfileView,
    pub traffic: TrafficSnapshot,
}

/// One treadmill and the engine that drives it.
#[derive(uniffi::Object)]
pub struct Deck {
    writer: Box<dyn DeckWriter>,
    inner: Mutex<PocketDeck>,
}

/// neon-core's database in the phone app's own folder, for its settings.
struct PhoneDb {
    dir: PathBuf,
}

impl DbHost for PhoneDb {
    fn db_path(&self) -> Result<PathBuf, String> {
        // The desktop's file name, so a copied database reads on either.
        Ok(self.dir.join("treadmill.db"))
    }
    fn backup_file(&self, src: &Path, dest: &Path) -> Result<(), String> {
        std::fs::copy(src, dest)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[uniffi::export]
impl Deck {
    /// A deck with the default settings and the seeded programs. `data_dir`
    /// is the app's folder for neon-core's database (the Labs switch and the
    /// remembered treadmill); none keeps them in memory only.
    #[uniffi::constructor]
    pub fn new(writer: Box<dyn DeckWriter>, data_dir: Option<String>) -> Arc<Self> {
        let (store, walks): (Box<dyn SettingsStore + Send>, Box<dyn WalkBook>) = match data_dir {
            Some(dir) => (
                Box::new(PhoneDb {
                    dir: dir.clone().into(),
                }),
                Box::new(StoreWalks(PhoneDb { dir: dir.into() })),
            ),
            None => (
                Box::new(MemoryStore::default()),
                Box::new(MemoryWalks::default()),
            ),
        };
        Arc::new(Self {
            writer,
            inner: Mutex::new(PocketDeck::with_walks(store, walks, Instant::now())),
        })
    }

    /// The link came up (subscribed to the status notifications) to the
    /// treadmill `id`. As on the desktop, a new link holds the automatic
    /// start, and the stored settings apply again.
    pub fn link_up(&self, id: String) {
        self.lock().link_up(&id, Instant::now());
    }

    /// The link went down, or a connect try failed (`failure` says why).
    pub fn link_down(&self, failure: Option<LinkFailure>) {
        self.lock().link_down(failure, Instant::now());
    }

    /// One notification from the deck's status characteristic.
    pub fn on_notification(&self, bytes: Vec<u8>) {
        self.lock().on_notification(&bytes, Instant::now());
    }

    /// The foreground service's beat: the once-a-second work, then at most
    /// one packet, written through the [`DeckWriter`] outside the lock, and
    /// the link's next step.
    pub fn tick(&self) -> TickPlan {
        let (plan, packet) = self.lock().tick(Instant::now());
        if let Some(packet) = packet {
            if self.writer.write(packet.bytes.clone()) {
                self.lock().note_written(&packet, Instant::now());
            }
        }
        plan
    }

    /// HEART_LINK's Labs switch, saved in the app's database.
    pub fn set_labs_phone_heart(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().heart_set_labs(on)?)
    }

    /// SCAN for heart rate sensors.
    pub fn heart_scan(&self) -> Result<(), CoreError> {
        Ok(self.lock().heart_scan()?)
    }

    /// A heart rate sensor the scan heard.
    pub fn heart_scan_found(&self, id: String, name: String, rssi: i32) {
        self.lock().heart_scan_found(&id, &name, rssi);
    }

    /// The sensor scan ended, with what went wrong if it failed.
    pub fn heart_scan_finished(&self, failure: Option<LinkFailure>) {
        self.lock().heart_scan_finished(failure);
    }

    /// PICK on a listed heart rate sensor.
    pub fn heart_pick(&self, id: String) -> Result<(), CoreError> {
        Ok(self.lock().heart_pick(&id)?)
    }

    /// MAX: the maximum heart rate (120 to 230 bpm), synced to the PC.
    pub fn heart_set_max(&self, bpm: u32) -> Result<(), CoreError> {
        Ok(self.lock().heart_set_max(bpm)?)
    }

    /// RECORD (or STOP) on Diagnostics' traffic recorder: a JSON Lines file
    /// under `folder`/traffic, the desktop's format, stamped `app_version`.
    pub fn traffic_record(
        &self,
        on: bool,
        folder: String,
        app_version: String,
    ) -> Result<(), CoreError> {
        Ok(self
            .lock()
            .traffic_record(on, &folder, &app_version, Instant::now())?)
    }

    /// FORGET on DECK_PROFILE: the linked treadmill's learned speeds and levels.
    pub fn deck_profile_forget(&self) -> Result<(), CoreError> {
        Ok(self.lock().deck_profile_forget()?)
    }

    /// FORGET the heart rate sensor.
    pub fn heart_forget(&self) -> Result<(), CoreError> {
        Ok(self.lock().heart_forget()?)
    }

    /// The sensor's link came up (subscribed to Heart Rate Measurement).
    pub fn heart_link_up(&self, id: String) {
        self.lock().heart_link_up(&id);
    }

    /// The sensor's link went down, or a try failed (`failure` says why).
    pub fn heart_link_down(&self, failure: Option<LinkFailure>) {
        self.lock().heart_link_down(failure, Instant::now());
    }

    /// One Heart Rate Measurement notification (0x2A37). It only reads:
    /// heart rate never starts or moves the belt.
    pub fn heart_measurement(&self, bytes: Vec<u8>) {
        self.lock().heart_measurement(&bytes, Instant::now());
    }

    /// A press. Runs what the desktop's belt and program commands run.
    pub fn dispatch(&self, command: DeckCommand) -> Result<(), CoreError> {
        Ok(self.lock().dispatch(&command, Instant::now())?)
    }

    /// The HARDWARE_LINK Labs switch, saved in the app's database.
    pub fn set_labs_phone_link(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_labs(on, Instant::now())?)
    }

    /// Keep the screen on while the belt runs, saved in the app's database.
    pub fn set_keep_awake(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_keep_awake(on)?)
    }

    /// Whether the radio can be used (permissions, Bluetooth on).
    pub fn set_radio(&self, radio: RadioState) {
        self.lock().set_radio(radio, Instant::now());
    }

    /// The app is on screen or not (retries stay fast while it is).
    pub fn set_foreground(&self, foreground: bool) {
        self.lock().set_foreground(foreground);
    }

    /// SCAN pressed.
    pub fn scan(&self) -> Result<(), CoreError> {
        Ok(self.lock().scan()?)
    }

    /// A treadmill the scan heard.
    pub fn scan_found(&self, deck: FoundDeck) {
        self.lock().scan_found(deck);
    }

    /// The scan ended, with what went wrong if it failed.
    pub fn scan_finished(&self, failure: Option<LinkFailure>) {
        self.lock().scan_finished(failure);
    }

    /// CONNECT pressed on a listed treadmill.
    pub fn connect(&self, id: String) -> Result<(), CoreError> {
        Ok(self.lock().connect(&id, Instant::now())?)
    }

    /// FORGET pressed: let the remembered treadmill go.
    pub fn forget(&self) -> Result<(), CoreError> {
        Ok(self.lock().forget()?)
    }

    /// The programs the user can run.
    pub fn programs(&self) -> Vec<ProgramSummary> {
        let mut inner = self.lock();
        inner.programs();
        let offers = inner.fit_to_deck_offers();
        let s = inner.state();
        s.programs
            .iter()
            .map(|p| ProgramSummary {
                id: p.id,
                name: p.name.clone(),
                detail: crate::programs::describe::describe(p),
                note: p.note.clone(),
                last_run: s.program_last_run_id == Some(p.id),
                fit_to_deck: offers.iter().find(|o| o.program_id == p.id).cloned(),
            })
            .collect()
    }

    /// One program as saved, for the editor.
    pub fn program(&self, id: u32) -> Option<Program> {
        self.lock().programs().iter().find(|p| p.id == id).cloned()
    }

    /// Save a program from the editor (id 0 makes a new one), with the
    /// desktop's checks; a refusal names the step ("Step 2: ..."). Returns
    /// its id.
    pub fn save_program(&self, program: Program) -> Result<u32, CoreError> {
        Ok(self.lock().save_program(program)?)
    }

    /// Delete a program (a running one ends first).
    pub fn delete_program(&self, id: u32) -> Result<(), CoreError> {
        Ok(self.lock().delete_program(id, Instant::now())?)
    }

    /// FIT_TO_DECK, once the user confirmed its offer.
    pub fn fit_program_to_deck(&self, id: u32) -> Result<(), CoreError> {
        Ok(self.lock().fit_program_to_deck(id)?)
    }

    /// What the program editor needs.
    pub fn program_editor(&self) -> ProgramEditorView {
        let inner = self.lock();
        let (min, max) = inner.speed_range();
        ProgramEditorView {
            min_speed_kmh: min,
            max_speed_kmh: max,
            stride_fit_kmh: inner.stride_fit_kmh(),
            max_heart_rate_bpm: inner.max_heart_rate(),
            zone_tilt: inner.zone_tilt(),
            max_steps: crate::programs::MAX_STEPS as u32,
            max_name_chars: crate::programs::MAX_NAME_CHARS as u32,
            pulse_min_pct: crate::programs::PULSE_END_MIN_PCT,
            pulse_max_pct: crate::programs::PULSE_END_MAX_PCT,
            pulse_default_pct: crate::programs::PULSE_END_DEFAULT_PCT,
        }
    }

    /// ZONE_TILT on the phone (a Labs switch, off by default).
    pub fn set_zone_tilt(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_zone_tilt(on)?)
    }

    /// A press on GROUND_TRUTH's card. A tap is timed here, as it arrives,
    /// before waiting on the engine.
    pub fn calibrate(&self, press: CalibrationPress) -> Result<(), CoreError> {
        let at = Instant::now();
        Ok(self.lock().calibrate(&press, at)?)
    }

    /// What to show now.
    pub fn snapshot(&self) -> CoreSnapshot {
        let now = Instant::now();
        let mut inner = self.lock();
        let traffic = inner.traffic_view(now);
        let s = inner.state();
        let program = s.active_program().map(|p| ProgramView {
            id: p.program_id,
            name: p.name,
            step_index: p.step_index,
            step_count: p.step_count,
            seconds_remaining: p.seconds_remaining,
            paused: p.paused,
            waiting: p.wait.is_some(),
            resting: p.phase == ProgramPhase::Resting,
            speed_kmh: p.speed_kmh,
            incline_pct: p.incline_pct,
            kind_label: p.kind.map(|k| k.label),
            cycle: p.cycle,
            repeats: p.repeat_every_minutes.is_some(),
            program_seconds_remaining: p.program_seconds_remaining,
            heart: program_heart(s),
            pass_label: p.pass_note.map(|n| n.label),
        });
        let connected = inner.connected();
        CoreSnapshot {
            link: LinkView {
                connected,
                awaiting_first_frame: connected && s.awaiting_first_packet,
                phone: inner.link_view(now),
            },
            deck: DeckView {
                status: s.last_status.into(),
                speed_kmh: s.to_physical_speed(s.hardware_speed),
                incline_level: s.hardware_incline,
                incline_pct: s.incline_pct(s.hardware_incline),
                hold_auto_start: s.hold_auto_start,
                start_refusal: s.start_refusal().map(str::to_string),
                keep_awake: inner.keep_awake(),
                keep_screen_on: inner.keep_screen_on(),
            },
            session: SessionView {
                active: s.session.active_session_id.is_some(),
                duration_s: s.session.duration_seconds,
                distance_m: s.session.distance_meters,
                steps: s.session.steps,
                climb_m: s.session.climb_m,
                calories: f64::from(s.session.calories),
                cadence_spm: s.deck_cadence_spm().map(u32::from),
                saved_walks: inner.saved_walks(),
            },
            program,
            heart_rate: inner.heart_view(now),
            program_message: inner.program_message().map(str::to_string),
            programs_version: inner.programs_version(),
            zone_tilt: inner.zone_tilt(),
            calibration: inner.calibration_view(),
            deck_profile: inner.deck_profile_view(),
            traffic,
        }
    }
}

/// The running step's zone or cool-down target from the engine's own bounds.
fn program_heart(s: &crate::engine::OrchestratorState) -> Option<ProgramHeart> {
    if let Some(z) = s.zone_band(s.heart_bpm) {
        return Some(ProgramHeart {
            label: z.label,
            message: z.message,
            low_bpm: z.low_bpm,
            high_bpm: z.high_bpm,
        });
    }
    s.pulse_target(s.heart_bpm).map(|t| ProgramHeart {
        label: t.label,
        message: t.message,
        low_bpm: t.target_bpm,
        high_bpm: t.target_bpm,
    })
}

impl Deck {
    fn lock(&self) -> MutexGuard<'_, PocketDeck> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

// ---- DATA_HAVEN and BIO_FEED (#556, #557) ----

/// The built-in Firebase project from the app's build config (Gradle,
/// docs/android.md). None of the values is a secret.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BuiltInProject {
    pub project_id: String,
    pub api_key: String,
    /// Empty for `(default)`.
    pub database_id: String,
}

/// Android Keystore-backed storage for the stored sign-in (the Firebase
/// refresh token with its account and project). Kotlin implements it.
#[uniffi::export(callback_interface)]
pub trait SecretStore: Send + Sync {
    fn get(&self, key: String) -> Option<String>;
    /// False when the store refused the value.
    fn put(&self, key: String, value: String) -> bool;
    fn delete(&self, key: String);
}

struct SecretsOf<'a>(&'a dyn SecretStore);

impl pocket_haven::Secrets for SecretsOf<'_> {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key.to_string())
    }
    fn put(&self, key: &str, value: &str) -> bool {
        self.0.put(key.to_string(), value.to_string())
    }
    fn delete(&self, key: &str) {
        self.0.delete(key.to_string())
    }
}

impl pocket_haven::Store for PhoneDb {
    fn db<T>(&self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T, String> {
        persistence::with_conn(self, f)
    }
}

/// What a sync pass changed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncReport {
    /// Walks were added, changed or deleted here (History reloads).
    pub changed: bool,
    /// BIO_FEED has walks waiting.
    pub bio_feed_waiting: bool,
    /// The phone's walks, edits and deletes that reached the cloud.
    pub uploaded: u32,
    /// Programs another device changed came in ([`Deck::programs`] again).
    pub programs_changed: bool,
}

/// The phone's HTTP client: rustls with ring and Mozilla's root
/// certificates, so no OpenSSL is built for Android and no Java component
/// is needed to read Android's store.
fn phone_http() -> reqwest::Client {
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    match rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
    {
        Ok(builder) => {
            let tls = builder.with_root_certificates(roots).with_no_client_auth();
            cloud::http_client_with(reqwest::Client::builder().tls_backend_preconfigured(tls))
        }
        Err(e) => {
            log::warn!("DATA_HAVEN: TLS set-up failed: {}", e);
            cloud::http_client()
        }
    }
}

/// DATA_HAVEN and BIO_FEED on the phone.
#[derive(uniffi::Object)]
pub struct Haven {
    state: Mutex<PocketHaven>,
    secrets: Box<dyn SecretStore>,
    db: PhoneDb,
    runtime: tokio::runtime::Runtime,
    http: reqwest::Client,
    budget: ReadBudget,
    /// One pass at a time.
    pass: Mutex<()>,
}

impl Haven {
    fn lock(&self) -> MutexGuard<'_, PocketHaven> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn secrets(&self) -> SecretsOf<'_> {
        SecretsOf(self.secrets.as_ref())
    }

    /// An ID token, refreshed first when it is close to expiring.
    fn id_token(&self) -> Result<String, String> {
        let plan = self.lock().token_plan(now_ms())?;
        match plan {
            TokenPlan::Ready(token) => Ok(token),
            TokenPlan::Refresh {
                cfg,
                refresh_token,
                generation,
            } => {
                let result = self.runtime.block_on(firebase::refresh(
                    &self.http,
                    &cfg,
                    &refresh_token,
                    now_ms,
                ));
                self.lock()
                    .finish_refresh(generation, result, &self.secrets())
            }
        }
    }

    fn sign_in_with(
        &self,
        go: impl FnOnce(&ProjectConfig) -> Result<SignIn, AuthError>,
    ) -> Result<(), CoreError> {
        let (cfg, generation) = self.lock().sign_in_ready()?;
        let result = go(&cfg);
        Ok(self
            .lock()
            .finish_sign_in(&cfg, generation, result, &self.secrets())?)
    }
}

#[uniffi::export]
impl Haven {
    /// DATA_HAVEN in the app's folder (the same database as [`Deck`]), with
    /// the build's built-in project, if it carries one, and the app's
    /// Keystore-backed store for the sign-in.
    #[uniffi::constructor]
    pub fn new(
        data_dir: String,
        built_in: Option<BuiltInProject>,
        secrets: Box<dyn SecretStore>,
    ) -> Result<Arc<Self>, CoreError> {
        let db = PhoneDb {
            dir: data_dir.into(),
        };
        let built_in = built_in.and_then(|b| {
            config::from_values(
                ConfigSource::BuiltIn,
                Some(&b.project_id),
                Some(&b.api_key),
                Some(&b.database_id),
                None,
                None,
            )
        });
        let state = PocketHaven::load(built_in, &db, &SecretsOf(secrets.as_ref()));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| CoreError::from(format!("DATA_HAVEN could not start ({e}).")))?;
        Ok(Arc::new(Self {
            state: Mutex::new(state),
            secrets,
            db,
            runtime,
            http: phone_http(),
            budget: ReadBudget::default(),
            pass: Mutex::new(()),
        }))
    }

    /// What to show.
    pub fn view(&self) -> HavenView {
        self.lock().view(&self.db, chrono::Local::now())
    }

    /// DATA_HAVEN's Labs switch, saved in the phone's database.
    pub fn set_labs(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_labs(on, &self.db)?)
    }

    /// A code scanned from the desktop's SHOW QR: the user's own project.
    pub fn use_scanned_project(&self, payload: String) -> Result<(), CoreError> {
        let project = OwnProject::from_qr(&payload)?;
        let secrets = self.secrets();
        Ok(self.lock().use_own(project, &self.db, &secrets)?)
    }

    /// USE BUILT-IN: back to the built-in project.
    pub fn use_built_in(&self) -> Result<(), CoreError> {
        let secrets = self.secrets();
        Ok(self.lock().use_built_in(&self.db, &secrets)?)
    }

    /// Sign in with the Google ID token Credential Manager gave. Waits for
    /// Firebase.
    pub fn sign_in_google(&self, google_id_token: String) -> Result<(), CoreError> {
        self.sign_in_with(|cfg| {
            self.runtime.block_on(firebase::sign_in_with_google(
                &self.http,
                cfg,
                &google_id_token,
                now_ms,
            ))
        })
    }

    /// Sign in to the user's own project with email and password. The
    /// password goes to Firebase once and is never kept or logged.
    pub fn sign_in_password(&self, email: String, password: String) -> Result<(), CoreError> {
        self.sign_in_with(|cfg| {
            self.runtime.block_on(firebase::sign_in_with_password(
                &self.http, cfg, &email, &password, now_ms,
            ))
        })
    }

    /// SIGN OUT. The walks stay on the phone.
    pub fn sign_out(&self) {
        let secrets = self.secrets();
        self.lock().sign_out(&secrets);
    }

    /// One pass: the phone's walks waiting in the outbox go up, then the
    /// pull. Waits for Firestore; one at a time.
    pub fn sync(&self) -> Result<SyncReport, CoreError> {
        let _one = self.pass.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(target) = self.lock().target() else {
            return Ok(SyncReport {
                changed: false,
                bio_feed_waiting: false,
                uploaded: 0,
                programs_changed: false,
            });
        };
        self.lock().start_pass();
        let failed = |e: PassError| {
            if matches!(
                e,
                PassError::Read(ReadError::Unauthenticated)
                    | PassError::Write(WriteError::Unauthenticated)
            ) {
                self.lock().forget_id_token();
            }
            e.sentence()
        };
        let mut uploaded = 0;
        let mut programs_changed = false;
        let result = self.id_token().and_then(|token| {
            uploaded = self
                .runtime
                .block_on(pocket_haven::push_pass(
                    &self.http,
                    &self.db,
                    &target,
                    &token,
                    now_ms(),
                ))
                .map_err(failed)?;
            let report = self
                .runtime
                .block_on(pocket_haven::pull_pass(
                    &self.http,
                    &self.db,
                    &target,
                    &token,
                    &self.budget,
                    now_ms(),
                ))
                .map_err(failed)?;
            programs_changed = self
                .runtime
                .block_on(pocket_haven::programs_pass(
                    &self.http,
                    &self.db,
                    &target,
                    &token,
                    &self.budget,
                    now_ms(),
                ))
                .map_err(failed)?;
            Ok(report)
        });
        let mut state = self.lock();
        state.finish_pass(&result, now_ms());
        let report = result?;
        let waiting =
            state.bio_feed_on() && state.view(&self.db, chrono::Local::now()).bio_feed_waiting > 0;
        Ok(SyncReport {
            changed: report.changed() || uploaded > 0,
            bio_feed_waiting: waiting,
            uploaded,
            programs_changed,
        })
    }

    /// History: the walks here, newest first.
    pub fn walks(&self) -> Vec<WalkRow> {
        persistence::with_conn(&self.db, |c| {
            pocket_haven::walks(c, pocket_haven::HISTORY_LIMIT)
        })
        .unwrap_or_default()
    }

    /// DAILY_TOTAL and this week.
    pub fn totals(&self) -> HavenTotals {
        persistence::with_conn(&self.db, |c| pocket_haven::totals(c, chrono::Local::now()))
            .unwrap_or_default()
    }

    /// The quick start widget's programs (#564): the one run last first, at most `limit`.
    pub fn program_picks(&self, limit: u32) -> Vec<ProgramPick> {
        persistence::with_conn(&self.db, |c| pocket_haven::program_picks(c, limit))
            .unwrap_or_default()
    }

    /// The belt reminder (#561), or none until the PC's service date reached the phone.
    pub fn belt_reminder(&self) -> Option<BeltReminder> {
        persistence::with_conn(&self.db, |c| {
            pocket_haven::belt_reminder(c, crate::util::now_ms())
        })
        .ok()
        .flatten()
    }

    /// MARK SERVICED: the service date is now, and goes up with the next sync.
    pub fn belt_mark_serviced(&self) -> Result<(), CoreError> {
        persistence::with_conn(&self.db, |c| {
            pocket_haven::belt_mark_serviced(c, crate::util::now_ms())
        })
        .map_err(|e| format!("The phone's database refused it ({e}).").into())
    }

    /// BIO_FEED's switch, saved in the phone's database.
    pub fn set_bio_feed(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_bio_feed(on, &self.db)?)
    }

    /// Walks waiting for Health Connect (at most `limit`) and deletes.
    pub fn bio_feed_work(&self, limit: u32) -> BioFeedWork {
        persistence::with_conn(&self.db, |c| pocket_haven::bio_feed_work(c, limit))
            .unwrap_or_default()
    }

    /// SEND HISTORY: the walks that started in `[from_ms, to_ms)`.
    pub fn bio_feed_range(&self, from_ms: i64, to_ms: i64) -> Vec<String> {
        persistence::with_conn(&self.db, |c| {
            pocket_haven::walks_in_range(c, from_ms, to_ms)
        })
        .unwrap_or_default()
    }

    /// One walk as Health Connect gets it.
    pub fn bio_feed_walk(&self, cloud_id: String) -> Option<WalkExport> {
        persistence::with_conn(&self.db, |c| pocket_haven::walk_export(c, &cloud_id))
            .ok()
            .flatten()
    }

    /// Health Connect took these sends and deletes.
    pub fn bio_feed_done(&self, sent: Vec<String>, deleted: Vec<String>) {
        if let Err(e) = persistence::with_conn(&self.db, |c| {
            pocket_haven::bio_feed_done(c, &sent, &deleted)
        }) {
            log::warn!("BIO_FEED: could not note what was sent: {}", e);
        }
    }
}

// ---- Strava (#582) ----

/// One Strava pass at a time in the process: the app's and a background
/// worker's [`Strava`] share the phone's walks, and each pass reads them
/// again after taking it, so none is sent twice.
static STRAVA_PASS: Mutex<()> = Mutex::new(());

/// Strava on the phone.
#[derive(uniffi::Object)]
pub struct Strava {
    state: Mutex<PocketStrava>,
    secrets: Box<dyn SecretStore>,
    db: PhoneDb,
    runtime: tokio::runtime::Runtime,
    http: reqwest::Client,
}

impl Strava {
    fn lock(&self) -> MutexGuard<'_, PocketStrava> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn secrets(&self) -> SecretsOf<'_> {
        SecretsOf(self.secrets.as_ref())
    }
}

#[uniffi::export]
impl Strava {
    /// Strava in the app's folder (the same database as [`Deck`]), with the
    /// app's Keystore-backed store for the client secret and the tokens.
    #[uniffi::constructor]
    pub fn new(data_dir: String, secrets: Box<dyn SecretStore>) -> Result<Arc<Self>, CoreError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| CoreError::from(format!("Strava could not start ({e}).")))?;
        Ok(Arc::new(Self {
            state: Mutex::new(PocketStrava::default()),
            secrets,
            db: PhoneDb {
                dir: data_dir.into(),
            },
            runtime,
            http: phone_http(),
        }))
    }

    pub fn view(&self) -> StravaView {
        self.lock().view(&self.db, &self.secrets(), now_ms())
    }

    /// STRAVA's Labs switch, saved in the phone's database.
    pub fn set_labs(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_labs(on, &self.db)?)
    }

    /// The phone's auto-sync switch.
    pub fn set_auto_sync(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_auto_sync(on, &self.db, now_ms())?)
    }

    /// SAVE APP: the user's own Strava API app.
    pub fn save_app(&self, client_id: String, client_secret: String) -> Result<(), CoreError> {
        let secrets = self.secrets();
        Ok(self
            .lock()
            .save_app(&client_id, &client_secret, &self.db, &secrets)?)
    }

    /// CONNECT: the address of Strava's sign-in page to open.
    pub fn connect_url(&self) -> Result<String, CoreError> {
        let secrets = self.secrets();
        Ok(self.lock().start_connect(&self.db, &secrets)?)
    }

    pub fn cancel_connect(&self) {
        self.lock().cancel_connect();
    }

    /// Strava's redirect to the app: the code is traded for the token set,
    /// which goes to the Keystore. Waits for Strava.
    pub fn finish_connect(&self, redirect: String) -> Result<(), CoreError> {
        let cb = self.lock().take_callback(&redirect)?;
        let secrets = self.secrets();
        let result = match pocket_strava::credentials(&self.db, &secrets) {
            Some((id, secret)) => self
                .runtime
                .block_on(pocket_strava::exchange(&self.http, &id, &secret, &cb)),
            None => Err("Save your Strava API app's client ID and secret first.".to_string()),
        };
        Ok(self.lock().finish_connect(result, &secrets)?)
    }

    /// DISCONNECT: the login goes, and Strava is asked to revoke it.
    pub fn disconnect(&self) {
        let secrets = self.secrets();
        if let Some(token) = self.lock().disconnect(&secrets) {
            self.runtime
                .block_on(pocket_strava::deauthorize(&self.http, token));
        }
    }

    /// One auto-sync pass; `manual` is UPLOAD NOW. Returns the activities
    /// sent. Waits for Strava; one pass at a time.
    pub fn upload(&self, manual: bool) -> Result<u32, CoreError> {
        let _one = STRAVA_PASS.lock().unwrap_or_else(PoisonError::into_inner);
        let secrets = self.secrets();
        Ok(self.runtime.block_on(pocket_strava::pass(
            &self.http,
            &self.state,
            &self.db,
            &secrets,
            manual,
            chrono::Local::now,
        ))?)
    }
}

/// What System -> Updates found (#562): the newest release against the installed APK.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PhoneUpdate {
    /// The newest release's version, without the `v`.
    pub version: String,
    /// Newer than the installed one.
    pub newer: bool,
    /// Its APK to download; none while the release has none.
    pub apk_url: Option<String>,
    /// The release page, with its notes.
    pub page_url: String,
    /// One line for under CHECK.
    pub line: String,
}

/// CHECK on System -> Updates: asks GitHub for the newest release. Waits
/// for the network; call it off the main thread. A failure is one sentence.
#[uniffi::export]
pub fn check_phone_update(installed: String) -> Result<PhoneUpdate, CoreError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CoreError::from(format!("The update check could not start ({e}).")))?;
    let offer = runtime.block_on(pocket_update::check(&phone_http(), &installed))?;
    Ok(PhoneUpdate {
        version: offer.version,
        newer: offer.newer,
        apk_url: offer.apk_url,
        page_url: offer.page_url,
        line: offer.line,
    })
}

/// The phone's THEME (#563), from neon-core's database in `data_dir`.
/// NEON when none is stored.
#[uniffi::export]
pub fn phone_theme(data_dir: String) -> PhoneTheme {
    pocket_theme::load(&PhoneDb {
        dir: data_dir.into(),
    })
}

/// Keep the phone's THEME in neon-core's database in `data_dir`.
#[uniffi::export]
pub fn set_phone_theme(data_dir: String, theme: PhoneTheme) -> Result<(), CoreError> {
    Ok(pocket_theme::save(
        &PhoneDb {
            dir: data_dir.into(),
        },
        theme,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link loads the treadmill's calibration into calibration's
    /// process-wide state, so these tests take its lock.
    fn globals() -> std::sync::MutexGuard<'static, ()> {
        crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
    use std::sync::Mutex as StdMutex;

    /// The packets the engine wrote.
    type Written = Arc<StdMutex<Vec<Vec<u8>>>>;

    /// Keeps what the engine wrote.
    #[derive(Default)]
    struct Sink(Written);

    impl DeckWriter for Sink {
        fn write(&self, bytes: Vec<u8>) -> bool {
            self.0.lock().unwrap().push(bytes);
            true
        }
    }

    fn deck() -> (Arc<Deck>, Written) {
        let written = Arc::new(StdMutex::new(Vec::new()));
        (Deck::new(Box::new(Sink(written.clone())), None), written)
    }

    #[test]
    fn a_new_link_holds_the_automatic_start() {
        let _globals = globals();
        let (deck, _) = deck();
        deck.link_up("AA:BB".to_string());
        let snap = deck.snapshot();
        assert!(snap.link.connected);
        assert!(snap.link.awaiting_first_frame);
        assert!(snap.deck.hold_auto_start);
        assert_eq!(snap.deck.status, DeckStatus::Stopped);
        assert!(!snap.session.active);
    }

    #[test]
    fn nothing_is_written_without_a_link() {
        let _globals = globals();
        let (deck, written) = deck();
        deck.tick();
        assert!(written.lock().unwrap().is_empty());
    }

    #[test]
    fn the_seeded_programs_can_be_listed() {
        let _globals = globals();
        let (deck, _) = deck();
        assert!(!deck.programs().is_empty());
    }

    #[test]
    fn a_bad_speed_is_refused_in_words() {
        let _globals = globals();
        let (deck, _) = deck();
        let err = deck
            .dispatch(DeckCommand::SetSpeed { kmh: f32::NAN })
            .unwrap_err();
        assert!(matches!(err, CoreError::Refused { .. }));
    }

    #[test]
    fn the_phone_link_is_off_until_its_labs_switch() {
        let _globals = globals();
        let (deck, written) = deck();
        deck.set_radio(RadioState::Ready);
        let plan = deck.tick();
        assert_eq!(plan.step, LinkStep::Wait);
        assert!(!plan.keep_alive);
        let phone = deck.snapshot().link.phone;
        assert_eq!((phone.labs_on, phone.phase), (false, PhoneLinkPhase::Off));
        assert!(deck.scan().is_err());
        deck.set_labs_phone_link(true).unwrap();
        deck.scan().unwrap();
        assert!(matches!(deck.tick().step, LinkStep::Scan { .. }));
        assert!(
            written.lock().unwrap().is_empty(),
            "the link plan writes nothing"
        );
    }

    #[test]
    fn heart_rate_only_reads() {
        let _globals = globals();
        let (deck, _) = deck();
        deck.set_radio(RadioState::Ready);
        deck.set_labs_phone_heart(true).unwrap();
        deck.heart_scan().unwrap();
        assert!(matches!(deck.tick().heart, HeartStep::Scan { .. }));
        deck.heart_scan_found("W1".into(), "Forerunner".into(), -50);
        deck.heart_scan_finished(None);
        deck.heart_pick("W1".into()).unwrap();
        assert!(matches!(deck.tick().heart, HeartStep::Connect { .. }));
        deck.heart_link_up("W1".into());
        deck.heart_measurement(vec![0x00, 72]);
        let snap = deck.snapshot();
        assert_eq!(snap.heart_rate.bpm, Some(72));
        assert_eq!(snap.heart_rate.word, "LINKED");
        assert!(snap.deck.hold_auto_start);
    }
}

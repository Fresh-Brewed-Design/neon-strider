//! The phone's deck (POCKET_DECK): the engine, the treadmill link's plan and
//! its words, for the Android app's Bluetooth transport.
//!
//! The Android app owns the radio (`BluetoothGatt`): it scans, connects,
//! writes and hears notifications. Everything that decides is here, so the
//! phone has no copy of the protocol, the belt rules or the link rules:
//!
//! - [`PocketDeck::tick`] runs the engine on the transport's beat, gives the
//!   packet to write, and says what the transport should do next
//!   ([`LinkStep`]: scan, connect, drop the link) and when to call again.
//! - The link plan follows the desktop's (`bluetooth.rs`, `link.rs`): up to
//!   `link::CONNECT_TRIES` tries per attempt, then the watchdog's backoff
//!   (`link::retry_delay`, the app on screen counting as the PC in use), a
//!   link silent for `link::NO_DATA_AFTER` dropped and tried again at once.
//! - Failures come back as [`LinkFailure`] and read in the desktop's words
//!   (`link::describe_kind`) with the phone's names, one sentence a line.
//!
//! Belt safety is the engine's, unchanged: every new link calls
//! `reset_connection`, which holds the automatic start until the belt is
//! seen moving or the user presses a start. A fresh deck (the app's process
//! killed and started again) is a new link too, so a moving belt is adopted
//! and a still one stays still. Nothing in the link plan sends a packet.
//!
//! The phone link sits behind its Labs switch (HARDWARE_LINK,
//! [`KEY_LABS_PHONE_LINK`], off by default): off, the plan asks for nothing
//! and the deck stays unlinked, as the first Android build was.
//!
//! The walks save to the phone's database through [`WalkBook`]
//! (`pocket_walks.rs`): a row when the belt starts a walk, a sample a second,
//! the totals every few seconds and on a long pause, as the desktop's
//! `engine_host` writes them, and at the end the outbox for DATA_HAVEN.
//!
//! Each link loads the treadmill's calibration and DECK_PROFILE from the
//! phone's database, where DATA_HAVEN puts the PC's copy
//! (`pocket_haven::pull_pass`, which sends the phone's up too, #561); a copy
//! of the linked treadmill waits there while the deck is busy
//! (`set_busy_treadmill`) and is loaded once the belt is still and no walk is
//! open, so a sync never moves a running belt.
//!
//! Programs (#560) are the desktop's (`programs.rs`), saved in the phone's
//! database under the desktop's keys: the list, the last run, and the
//! running program each step and every few seconds, so a killed process
//! carries on at the same step once the belt is found running (and waits
//! for GO when it is found still, as after a desktop restart). A list
//! DATA_HAVEN changed (`pocket_haven::programs_pass`) is read again. The
//! heart rate reading, the maximum heart rate, STRIDE_FIT and the ZONE_TILT
//! switch ([`KEY_ZONE_TILT`]) reach the engine each second as on the
//! desktop, so heart zones trim a moving belt; nothing in them starts,
//! resumes or stops it.
//!
//! Built for the Android library (`uniffi`) and for tests (`test-support`,
//! so the desktop's `sim.rs` drives it against the simulated deck); the
//! desktop app never uses it.

use crate::calibration;
use crate::calibration::CalibrationSnapshot;
use crate::deck_profile::{self, DeckProfile};
use crate::engine::{self, DeckAction, OrchestratorState, Packet, ProtocolEngine};
use crate::link::{self, LinkErrorKind, LinkWords};
use crate::persistence::{self, AppConfig, Sample, SettingsStore, KEY_LAST_DEVICE_ID};
use crate::pocket_calibration::{self, CalibrationPress, CalibrationView, Saved};
use crate::pocket_heart::{Beat, HeartLink, HeartLinkView, HeartStep};
use crate::pocket_walks::{MemoryWalks, WalkBook};
use crate::programs::{self, fit_to_deck::FitToDeckOffer, Program, SavedRun};
use crate::protocol::{self, MachineStatus};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Settings key: the phone's Labs switch for its treadmill link
/// (HARDWARE_LINK), "true" when on. Off by default.
pub const KEY_LABS_PHONE_LINK: &str = "labs_phone_link";
/// Settings key: the remembered treadmill's name, as its scan gave it, beside
/// its id under `KEY_LAST_DEVICE_ID`.
pub const KEY_LAST_DEVICE_NAME: &str = "lastDeviceName";
/// Settings key: the id of the walk being recorded, until it ends. A walk
/// still named here when the app starts (its process was killed mid-walk)
/// is ended as last saved.
pub const KEY_OPEN_WALK: &str = "pocket_open_walk";
/// Settings key: keep the phone's screen on while the belt runs, "false"
/// when switched off. On by default: Live is the phone's treadmill console.
pub const KEY_KEEP_AWAKE: &str = "phone_keep_awake";
/// Settings key: ZONE_TILT on the phone, "true" when on (the desktop's key;
/// each device keeps its own). Off by default: heart zones trim speed only.
pub const KEY_ZONE_TILT: &str = "zone_incline_trim";

/// The engine's once-a-second work (programs, heart rate) runs this often,
/// as the desktop worker's `SECOND_TICK` does.
const SECOND_TICK: Duration = Duration::from_secs(1);
/// The transport's beat while the belt moves, and otherwise: the desktop
/// worker's `WORKER_TICK` and `WORKER_TICK_STOPPED`. A third of the engine's
/// 150 ms command gap, so a queued command goes out within 50 ms of being
/// allowed; with the belt still nothing is time critical, and 200 ms also
/// keeps a RELINK countdown current to the second.
const TICK_MOVING: Duration = Duration::from_millis(50);
const TICK_STILL: Duration = Duration::from_millis(200);
/// How long a scan listens: the desktop's `SCAN_TIME`. BLE devices advertise
/// every 0.1 to 1 s or so, so 5 s hears a slow advertiser several times
/// without making SCAN feel stuck.
const SCAN_TIME: Duration = Duration::from_secs(5);
/// A scan the transport never reported back on is over after this long
/// (three scans' worth), so a lost callback can't leave SCANNING up for good.
const SCAN_LIMIT: Duration = Duration::from_secs(15);
/// Between two connect tries of one attempt: the desktop's
/// `DISCONNECT_SETTLE`. Android's stack, like Windows', needs a moment to
/// release a closed GATT client before the same device connects again
/// (status 133 otherwise); 1.5 s is a few connection intervals of headroom.
const TRY_GAP: Duration = Duration::from_millis(1500);
/// One connect try the transport never reported back on is given up after
/// this long. Longer than a try with every step at the transport's own limit
/// (connect 15 s, MTU 2 s, discovery 5 s, subscribe 3 s, plus settles), so it
/// only ends a try whose callback was lost.
const CONNECT_LIMIT: Duration = Duration::from_secs(40);

/// The phone's words in the desktop's link sentences (`link::describe_kind`).
const PHONE_WORDS: LinkWords = LinkWords {
    computer: "phone",
    settings: "Android settings",
    bluetooth_blocked:
        "Nearby devices is off for Neon Strider. Allow Nearby devices in Android settings.",
};

/// What went wrong on the radio, as the transport saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum LinkFailure {
    /// A scan heard no FitShow treadmill.
    NotFound,
    /// The treadmill never took the link (Android's connect timed out or
    /// failed with GATT status 133 or 147). A FitShow deck takes one link at
    /// a time, so one linked to a PC acts this way.
    Busy,
    /// A step after the connect (service discovery, subscribing, a write)
    /// passed its time limit.
    Timeout,
    /// The device has no FitShow service with its status and control
    /// characteristics.
    NoService,
    BluetoothOff,
    NoAdapter,
    NoPermission,
    /// Anything else the stack reported.
    Other,
}

/// Whether the phone's radio can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum RadioState {
    Ready,
    /// Nearby devices (or location, Android 11 and older) not granted.
    NoPermission,
    BluetoothOff,
    NoAdapter,
}

/// What the transport should do next.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum LinkStep {
    /// Nothing to do on the radio this beat.
    Wait,
    /// Scan for FitShow treadmills (the service filter) this long, report
    /// each with [`PocketDeck::scan_found`], then [`PocketDeck::scan_finished`].
    Scan { millis: u32 },
    /// Connect, discover, subscribe to the status characteristic, then
    /// [`PocketDeck::link_up`]; or [`PocketDeck::link_down`] with the reason.
    Connect { id: String },
    /// Close the link (or the try under way), then [`PocketDeck::link_down`].
    Disconnect,
}

/// The transport's orders for this beat.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct TickPlan {
    pub step: LinkStep,
    /// Call `tick` again after this long.
    pub next_tick_ms: u32,
    /// HEART_LINK's step for the heart rate sensor (#581), done beside the
    /// treadmill's.
    pub heart: HeartStep,
    /// Something is linked, under way or waiting to reconnect: the phone
    /// keeps its foreground service (and the link) going.
    pub keep_alive: bool,
}

/// A treadmill a scan heard, or the remembered one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct FoundDeck {
    pub id: String,
    pub name: String,
    /// Signal strength, dBm (the remembered one: its last scan's, or 0).
    pub rssi: i32,
}

/// Where the phone link stands, for the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum PhoneLinkPhase {
    /// The Labs switch is off.
    Off,
    NoPermission,
    BluetoothOff,
    NoAdapter,
    /// Nothing linked or under way.
    Idle,
    Scanning,
    Linking,
    /// Linked, but no status frame yet (or none for a while).
    NoSignal,
    Linked,
    /// The link is down and the next try waits.
    Relink,
}

/// The phone link as the screens show it: Rust's words throughout.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct PhoneLinkView {
    pub labs_on: bool,
    pub phase: PhoneLinkPhase,
    /// The link's codename: LINKED, SCANNING, LINKING 2/3, RELINK 15S,
    /// NO SIGNAL, BT OFF or NO_CARRIER (the desktop's link words).
    pub word: String,
    /// Its plain line, lower case, or none.
    pub plain: Option<String>,
    /// What went wrong last, one short sentence a line.
    pub problem: Vec<String>,
    pub remembered: Option<FoundDeck>,
    /// The last scan's treadmills, strongest first.
    pub found: Vec<FoundDeck>,
    /// The id being linked or linked, if any.
    pub active_id: Option<String>,
    /// A scan or a connect try is under way: SCAN and CONNECT wait.
    pub busy: bool,
    /// The phone keeps its foreground service going (as [`TickPlan`] says):
    /// the app starts the service when a press or the radio makes it true.
    pub keep_alive: bool,
}

/// A press that drives the belt or a program: the desktop's belt and program
/// `Command`s.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum DeckCommand {
    Start,
    Pause,
    Stop,
    /// The main start control: start, or pause a moving belt.
    ToggleStart,
    NudgeSpeed {
        up: bool,
    },
    NudgeIncline {
        up: bool,
    },
    SetSpeed {
        kmh: f32,
    },
    SetInclineLevel {
        level: u8,
    },
    /// Run a program, fitted to `minutes` when given.
    ProgramRun {
        id: u32,
        minutes: Option<u32>,
    },
    ProgramPause,
    /// GO: resume a paused or waiting program.
    ProgramResume,
    ProgramSkip,
    ProgramEnd,
    /// PASS: sit out one cycle of a repeating program.
    ProgramPass,
}

impl DeckCommand {
    /// A press that drives the belt ends a safety stop the deck is ignoring
    /// (`OrchestratorState::user_took_over`), as the desktop's
    /// `takes_the_belt` lists them. Stop and END bring their own stop.
    fn takes_the_belt(&self) -> bool {
        !matches!(self, DeckCommand::Stop | DeckCommand::ProgramEnd)
    }
}

/// Keep the program list in the phone's database under the desktop's keys.
fn save_programs(store: &(dyn SettingsStore + Send), list: &[Program], next_id: u32) {
    let saved = serde_json::to_string(list)
        .map_err(|e| e.to_string())
        .and_then(|json| store.put(programs::KEY_PROGRAMS, &json))
        .and_then(|_| store.put(programs::KEY_NEXT_ID, &next_id.to_string()));
    if let Err(e) = saved {
        log::warn!("Programs not saved on the phone: {e}");
    }
}

/// Settings kept in memory: a phone build given no database folder, and
/// tests (a clone stands for the database a restarted process reads).
#[derive(Debug, Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl MemoryStore {
    /// A store holding a copy of this one's settings.
    pub fn copy(&self) -> Self {
        Self(Mutex::new(self.map().clone()))
    }

    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl SettingsStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.map().get(key).cloned()
    }
    fn put(&self, key: &str, value: &str) -> Result<(), String> {
        self.map().insert(key.to_string(), value.to_string());
        Ok(())
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.map().remove(key);
        Ok(())
    }
}

/// The settings store as a sized `SettingsStore`, for calibration's loaders.
struct Dyn<'a>(&'a (dyn SettingsStore + Send));

impl SettingsStore for Dyn<'_> {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key)
    }
    fn put(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.put(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.0.remove(key)
    }
}

/// Where a scan stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scan {
    Idle,
    /// SCAN pressed; the next beat starts it.
    Wanted,
    Running {
        since: Instant,
    },
}

/// The link's plan: what is remembered, what is under way, when to try again.
struct Plan {
    labs_on: bool,
    radio: RadioState,
    /// The app is on screen: retries stay fast, as on a PC in use.
    foreground: bool,
    remembered: Option<FoundDeck>,
    found: Vec<FoundDeck>,
    scan: Scan,
    /// The treadmill to link: the remembered one, or the one CONNECT picked.
    target: Option<FoundDeck>,
    /// The try under way (1 to `CONNECT_TRIES`), or the last one.
    attempt: u32,
    connecting_since: Option<Instant>,
    /// The id linked now.
    connected: Option<String>,
    linked_at: Option<Instant>,
    last_frame: Option<Instant>,
    /// When the next connect try is due.
    retry_at: Option<Instant>,
    /// Attempts missed while the app was off screen (`link::retry_delay`).
    misses: u32,
    problem: Option<LinkFailure>,
    /// A Disconnect is owed to the transport (Forget, the switch going off,
    /// another treadmill picked, a silent link, a try past its limit).
    disconnect_wanted: bool,
    /// The try under way was given up by the plan: its link_down counts as a
    /// timeout.
    gave_up: bool,
}

/// One treadmill and the engine that drives it, on the phone.
/// Where a [`PocketDeck`] reads epoch milliseconds: the phone's clock, or in
/// the scenarios the test clock, so the time a killed process was dead counts
/// in the running program's step (#611).
#[derive(Clone, Copy, Debug)]
pub enum WallClock {
    System,
    /// `ms` at `at`, moving with the deck's `Instant`s.
    Pinned {
        at: Instant,
        ms: i64,
    },
}

impl WallClock {
    pub fn ms(self, now: Instant) -> i64 {
        match self {
            WallClock::System => crate::util::now_ms(),
            WallClock::Pinned { at, ms } => {
                let since = now.saturating_duration_since(at).as_millis() as i64;
                let before = at.saturating_duration_since(now).as_millis() as i64;
                ms + since - before
            }
        }
    }
}

/// The deck's status characteristic, as the desktop's recordings name it.
const STATUS_UUID: &str = "0000fff1-0000-1000-8000-00805f9b34fb";

/// DECK_PROFILE for the phone's Diagnostics: what the linked treadmill
/// taught about the speeds and incline levels it runs.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct DeckProfileView {
    /// Speeds the deck has answered a target at.
    pub learned: u32,
    /// The deck's slowest and fastest speed, calibrated km/h, once seen.
    pub floor_kmh: Option<f32>,
    pub ceiling_kmh: Option<f32>,
    /// Speeds asked that the deck changed or refused, calibrated km/h.
    pub skipped_kmh: Vec<f32>,
    /// Incline levels the deck has answered a target at.
    pub learned_levels: u32,
    /// The deck's top incline level, once seen.
    pub ceiling_level: Option<u8>,
    /// Incline levels asked that the deck changed or refused.
    pub skipped_levels: Vec<u8>,
    /// A treadmill is linked, so FORGET has one to forget.
    pub linked: bool,
}

pub struct PocketDeck {
    state: OrchestratorState,
    wall: WallClock,
    engine: ProtocolEngine,
    config: AppConfig,
    last_second: Instant,
    /// Where the walks are saved.
    walks: Box<dyn WalkBook>,
    /// Walks saved at their end since the deck was made: the app reloads
    /// History and syncs when it changes.
    saved_walks: u32,
    /// Keep the screen on while the belt runs ([`KEY_KEEP_AWAKE`]).
    keep_awake: bool,
    /// The treadmill profiles' revision the engine last loaded
    /// (`pocket_haven::treadmills_rev`).
    treadmills_seen: u32,
    program_message: Option<String>,
    plan: Plan,
    /// HEART_LINK: the heart rate sensor's link and reading (`pocket_heart.rs`).
    heart: HeartLink,
    /// The profile's revision the heart rate maximum was last read at
    /// (`pocket_haven::profile_rev`).
    profile_seen: u32,
    /// The programs' revision DATA_HAVEN last left (`pocket_haven::programs_rev`).
    programs_seen: u32,
    /// Bumped on each change to the program list, so the app reads it again.
    programs_version: u32,
    /// The last run saved, so the next save waits for a change or 5 s.
    run_saved: Option<(Option<SavedRun>, Instant)>,
    /// The last run program as saved ([`programs::KEY_LAST_RUN`]).
    last_run_saved: Option<u32>,
    /// ZONE_TILT ([`KEY_ZONE_TILT`]).
    zone_tilt: bool,
    /// The running program DATA_HAVEN was last told of.
    running_published: Option<u32>,
    /// The treadmill last told to DATA_HAVEN as busy (`set_busy_treadmill`).
    busy_published: Option<String>,
    /// GROUND_TRUTH as of the last status frame or press
    /// (`calibration::snapshot`, which also samples the deck's speed into a
    /// tap run, so it is taken once a frame).
    calibration: CalibrationSnapshot,
    /// Diagnostics' traffic recorder (#561): off at every start, into the
    /// folder the app names.
    traffic: crate::traffic::Recorder,
    store: Box<dyn SettingsStore + Send>,
}

impl PocketDeck {
    /// A deck with the default settings and the seeded programs, the Labs
    /// switch and the remembered treadmill read from `store`. With the switch
    /// on and a treadmill remembered, the first beat tries it.
    pub fn new(store: Box<dyn SettingsStore + Send>, now: Instant) -> Self {
        Self::with_walks(store, Box::new(MemoryWalks::default()), now)
    }

    /// [`PocketDeck::new`] with the walks saved to `walks`. A walk the last
    /// process left open is ended as it was last saved.
    pub fn with_walks(
        store: Box<dyn SettingsStore + Send>,
        walks: Box<dyn WalkBook>,
        now: Instant,
    ) -> Self {
        Self::with_walks_on(store, walks, now, WallClock::System)
    }

    /// [`PocketDeck::with_walks`] reading epoch milliseconds from `wall`.
    pub fn with_walks_on(
        store: Box<dyn SettingsStore + Send>,
        walks: Box<dyn WalkBook>,
        now: Instant,
        wall: WallClock,
    ) -> Self {
        if let Some(id) = store
            .get(KEY_OPEN_WALK)
            .and_then(|v| v.trim().parse::<i64>().ok())
        {
            log::info!("Walk {id} was left open by the last run; it ends as last saved.");
            if let Err(e) = walks.ended(id) {
                log::warn!("Walk {id} not queued: {e}");
            }
            if let Err(e) = store.remove(KEY_OPEN_WALK) {
                log::warn!("Could not clear the open walk: {e}");
            }
        }
        let config = AppConfig::default();
        let mut state = OrchestratorState::default();
        state.sync_config(&config);
        let loaded = programs::initial_programs(
            store.get(programs::KEY_PROGRAMS).as_deref(),
            store.get(programs::KEY_NEXT_ID).as_deref(),
        );
        if loaded.seeded {
            save_programs(store.as_ref(), &loaded.programs, loaded.next_id);
        }
        state.programs = loaded.programs;
        state.program_next_id = loaded.next_id;
        let last_run = store
            .get(programs::KEY_LAST_RUN)
            .and_then(|v| v.trim().trim_matches('"').parse::<u32>().ok());
        state.program_last_run_id = last_run;
        // The program a killed process was running: as after a desktop
        // restart, a walking one carries on once the belt is found running,
        // and waits for GO when it is found still.
        if let Some(saved) = store
            .get(programs::KEY_ACTIVE_RUN)
            .and_then(|v| serde_json::from_str::<Option<SavedRun>>(&v).ok())
            .flatten()
        {
            match state.restore_run(&saved, wall.ms(now), now) {
                Ok(()) => log::info!("Program {} carries on after a restart", saved.program_id),
                Err(why) => log::info!("Program {} not carried on: {why}", saved.program_id),
            }
        }
        let labs_on = store.get(KEY_LABS_PHONE_LINK).as_deref() == Some("true");
        let remembered = store.get(KEY_LAST_DEVICE_ID).map(|id| FoundDeck {
            name: store
                .get(KEY_LAST_DEVICE_NAME)
                .unwrap_or_else(|| id.clone()),
            id,
            rssi: 0,
        });
        let mut deck = Self {
            state,
            wall,
            engine: ProtocolEngine::new(),
            config,
            last_second: now,
            walks,
            saved_walks: 0,
            treadmills_seen: crate::pocket_haven::treadmills_rev(),
            keep_awake: store.get(KEY_KEEP_AWAKE).as_deref() != Some("false"),
            program_message: None,
            heart: HeartLink::load(store.as_ref()),
            profile_seen: crate::pocket_haven::profile_rev(),
            programs_seen: crate::pocket_haven::programs_rev(),
            programs_version: 0,
            run_saved: None,
            last_run_saved: last_run,
            zone_tilt: store.get(KEY_ZONE_TILT).as_deref() == Some("true"),
            running_published: None,
            busy_published: None,
            calibration: CalibrationSnapshot::default(),
            traffic: crate::traffic::Recorder::default(),
            plan: Plan {
                labs_on,
                // Until the app says otherwise: nothing is tried before it
                // has checked its permissions.
                radio: RadioState::NoPermission,
                foreground: true,
                remembered: remembered.clone(),
                found: Vec::new(),
                scan: Scan::Idle,
                target: None,
                attempt: 0,
                connecting_since: None,
                connected: None,
                linked_at: None,
                last_frame: None,
                retry_at: None,
                misses: 0,
                problem: None,
                disconnect_wanted: false,
                gave_up: false,
            },
            store,
        };
        if labs_on {
            deck.aim_at_remembered(now);
        }
        deck
    }

    /// The engine's state, for the snapshot.
    pub fn state(&self) -> &OrchestratorState {
        &self.state
    }

    /// The program's last message (a rest ending soon, a wait for GO).
    pub fn program_message(&self) -> Option<&str> {
        self.program_message.as_deref()
    }

    /// The screen-awake setting.
    pub fn keep_awake(&self) -> bool {
        self.keep_awake
    }

    /// Switch the screen-awake setting, saved in the phone's database.
    pub fn set_keep_awake(&mut self, on: bool) -> Result<(), String> {
        self.store
            .put(KEY_KEEP_AWAKE, if on { "true" } else { "false" })?;
        self.keep_awake = on;
        Ok(())
    }

    /// The app keeps the screen on now: the setting is on and a linked belt
    /// is moving.
    pub fn keep_screen_on(&self) -> bool {
        self.keep_awake && self.connected() && self.state.last_status.is_moving()
    }

    /// Walks saved at their end since the deck was made.
    pub fn saved_walks(&self) -> u32 {
        self.saved_walks
    }

    /// Linked to the treadmill now.
    pub fn connected(&self) -> bool {
        self.plan.connected.is_some()
    }

    fn set_now(&mut self, now: Instant) {
        #[cfg(any(test, feature = "test-support"))]
        self.state.set_test_now(now);
        let _ = now;
    }

    // ---- The radio and the link ----

    /// The Labs switch. Off drops the link (the belt carries on by itself,
    /// as when the desktop app closes) and stops every try.
    pub fn set_labs(&mut self, on: bool, now: Instant) -> Result<(), String> {
        self.store
            .put(KEY_LABS_PHONE_LINK, if on { "true" } else { "false" })?;
        self.plan.labs_on = on;
        if on {
            self.aim_at_remembered(now);
        } else {
            self.stand_down();
        }
        Ok(())
    }

    /// Whether the radio can be used. Coming back (Bluetooth switched on,
    /// Nearby devices allowed) tries the remembered treadmill at once.
    pub fn set_radio(&mut self, radio: RadioState, now: Instant) {
        let was = self.plan.radio;
        self.plan.radio = radio;
        if radio == RadioState::Ready {
            if was != RadioState::Ready {
                self.plan.problem = None;
                self.aim_at_remembered(now);
            }
        } else if self.plan.scan != Scan::Idle {
            self.plan.scan = Scan::Idle;
        }
    }

    /// The app is on screen (true) or not: on screen, retries stay at the
    /// fast interval.
    pub fn set_foreground(&mut self, foreground: bool) {
        self.plan.foreground = foreground;
        if foreground {
            self.plan.misses = 0;
        }
    }

    /// SCAN pressed. Refused in words while the switch is off or the radio
    /// can't be used.
    pub fn scan(&mut self) -> Result<(), String> {
        self.usable()?;
        if self.plan.scan == Scan::Idle {
            self.plan.scan = Scan::Wanted;
            self.plan.found.clear();
            self.plan.problem = None;
        }
        Ok(())
    }

    /// A treadmill the scan heard.
    pub fn scan_found(&mut self, deck: FoundDeck) {
        let deck = FoundDeck {
            name: Some(deck.name.trim())
                .filter(|n| !n.is_empty())
                .map_or_else(|| "FitShow treadmill".to_string(), str::to_string),
            ..deck
        };
        match self.plan.found.iter_mut().find(|d| d.id == deck.id) {
            Some(known) => *known = deck,
            None => self.plan.found.push(deck),
        }
        // Strongest signal first, as the desktop lists them.
        self.plan.found.sort_by_key(|d| std::cmp::Reverse(d.rssi));
    }

    /// The scan ended, with what went wrong if it failed.
    pub fn scan_finished(&mut self, failure: Option<LinkFailure>) {
        self.plan.scan = Scan::Idle;
        self.plan.problem = failure.or(self.plan.found.is_empty().then_some(LinkFailure::NotFound));
    }

    /// CONNECT pressed on a treadmill the scan found, or on the remembered
    /// one. Another linked treadmill is let go first.
    pub fn connect(&mut self, id: &str, now: Instant) -> Result<(), String> {
        self.usable()?;
        let deck = self
            .plan
            .found
            .iter()
            .chain(self.plan.remembered.as_ref())
            .find(|d| d.id == id)
            .cloned()
            .ok_or_else(|| "Scan again to find that treadmill.".to_string())?;
        if self.plan.connected.as_deref() == Some(id) {
            return Ok(());
        }
        if self.plan.connected.is_some() || self.plan.connecting_since.is_some() {
            self.plan.disconnect_wanted = true;
        }
        self.plan.target = Some(deck);
        self.plan.attempt = 0;
        self.plan.misses = 0;
        self.plan.retry_at = Some(now);
        self.plan.problem = None;
        Ok(())
    }

    /// FORGET: let the treadmill go and stop trying it. The belt carries on
    /// by itself if it moves.
    pub fn forget(&mut self) -> Result<(), String> {
        self.store.remove(KEY_LAST_DEVICE_ID)?;
        self.store.remove(KEY_LAST_DEVICE_NAME)?;
        self.plan.remembered = None;
        self.stand_down();
        Ok(())
    }

    /// The link came up (subscribed to the status notifications). As on the
    /// desktop, a new link holds the automatic start, and the stored settings
    /// apply again. The treadmill is remembered for next time.
    pub fn link_up(&mut self, id: &str, now: Instant) {
        self.set_now(now);
        let config = self.config.clone();
        self.state.reset_connection();
        self.state.worker_id += 1;
        self.state.sync_config(&config);
        self.engine = ProtocolEngine::new();
        self.load_treadmill(id);
        let p = &mut self.plan;
        p.connected = Some(id.to_string());
        p.connecting_since = None;
        p.gave_up = false;
        p.attempt = 0;
        p.misses = 0;
        p.retry_at = None;
        p.problem = None;
        p.linked_at = Some(now);
        p.last_frame = None;
        let deck = p
            .target
            .clone()
            .filter(|d| d.id == id)
            .unwrap_or_else(|| FoundDeck {
                id: id.to_string(),
                name: id.to_string(),
                rssi: 0,
            });
        if p.remembered.as_ref() != Some(&deck) {
            let saved = self
                .store
                .put(KEY_LAST_DEVICE_ID, &deck.id)
                .and_then(|_| self.store.put(KEY_LAST_DEVICE_NAME, &deck.name));
            if let Err(e) = saved {
                log::warn!("Could not remember the treadmill: {e}");
            }
            self.plan.remembered = Some(deck.clone());
        }
        self.plan.target = Some(deck);
    }

    /// The link went down, or a connect try failed (`failure` says why; none
    /// for a link the transport closed when asked).
    pub fn link_down(&mut self, failure: Option<LinkFailure>, now: Instant) {
        let p = &mut self.plan;
        let was_linked = p.connected.take().is_some();
        let was_trying = p.connecting_since.take().is_some();
        let gave_up = std::mem::take(&mut p.gave_up);
        p.linked_at = None;
        p.last_frame = None;
        let usable = p.labs_on && p.radio == RadioState::Ready;
        if let Some(f) = failure {
            p.problem = Some(f);
        }
        if p.target.is_none() || !usable {
            p.retry_at = None;
            return;
        }
        if p.retry_at.is_some() {
            // Asked for already (another treadmill picked while linked).
            return;
        }
        if was_linked && !gave_up {
            // A link lost: try again at once, as the desktop's worker wakes
            // its watchdog (`retry_soon`).
            p.attempt = 0;
            p.retry_at = Some(now);
            return;
        }
        if !was_trying && !gave_up {
            return;
        }
        if gave_up && failure.is_none() {
            p.problem = Some(LinkFailure::Timeout);
        }
        if p.attempt < link::CONNECT_TRIES {
            p.retry_at = Some(now + TRY_GAP);
            return;
        }
        // The attempt's tries are spent. A treadmill never linked before is
        // let go with its reason; the remembered one waits for the next try.
        p.attempt = 0;
        if p.remembered.as_ref().map(|d| &d.id) != p.target.as_ref().map(|d| &d.id) {
            p.target = None;
            p.retry_at = None;
            return;
        }
        p.misses = if p.foreground { 0 } else { p.misses + 1 };
        p.retry_at = Some(now + link::retry_delay(p.misses, p.foreground));
    }

    /// One notification from the deck's status characteristic.
    pub fn on_notification(&mut self, bytes: &[u8], now: Instant) {
        self.set_now(now);
        let at = self.wall.ms(now);
        self.traffic.record_rx(STATUS_UUID, bytes, now, at);
        let Some(t) = protocol::parse_status(bytes) else {
            if let Some(reply) = protocol::parse_reply(bytes) {
                self.state.on_deck_reply(reply);
            }
            return;
        };
        self.plan.last_frame = Some(now);
        let found = engine::apply_telemetry(&mut self.state, &t);
        // GAIT_SYNC counting the deck's footsteps: the frame that settles
        // the cadence saved the stride.
        if let Some(points) = calibration::on_footfalls(&mut self.state, &found) {
            self.store_points(&points);
        }
        self.state.update_physics();
        if self.state.should_start_session() {
            self.open_session();
        }
        self.walk_lifecycle(now);
        // A walk that just ended: DECK_GAIT learns from its steady stretches
        // now the belt is still, as on the desktop.
        if let Some(walk) = self.state.stride_walk.take() {
            if let Some(learned) = calibration::learn_after_walk(&mut self.state, &walk) {
                calibration::store_learned(&Dyn(self.store.as_ref()), learned);
            }
        }
        self.calibration = calibration::snapshot(&self.state);
    }

    // ---- GROUND_TRUTH (#561) ----

    /// A press on the GROUND_TRUTH card, timed `at` (a tap's moment).
    pub fn calibrate(&mut self, press: &CalibrationPress, at: Instant) -> Result<(), String> {
        self.set_now(at);
        // RUN is a press that drives the belt, as the desktop's
        // `takes_the_belt` lists GROUND_TRUTH's.
        if matches!(
            press,
            CalibrationPress::RunAt { .. } | CalibrationPress::GuideRun
        ) {
            self.state.user_took_over();
        }
        let linked = self.connected();
        let saved =
            pocket_calibration::press(&mut self.state, press, &self.calibration, linked, at);
        let result = match saved {
            Ok(Saved::Nothing) => Ok(()),
            Ok(Saved::Points(points)) => {
                self.store_points(&points);
                Ok(())
            }
            Ok(Saved::Fresh(save)) => {
                calibration::persist_fresh_to(&Dyn(self.store.as_ref()), &save)
            }
            Ok(Saved::Belt(cm)) => calibration::set_belt(&Dyn(self.store.as_ref()), cm),
            Err(e) => Err(e),
        };
        self.calibration = calibration::snapshot(&self.state);
        result
    }

    /// GROUND_TRUTH's card.
    pub fn calibration_view(&self) -> CalibrationView {
        pocket_calibration::view(
            &self.state,
            &self.calibration,
            self.connected(),
            calibration::slowest(&self.state),
            self.state.max_speed,
        )
    }

    /// Keep calibration points a run or DECK_GAIT changed.
    fn store_points(&self, points: &[protocol::CalibrationPoint]) {
        if let Err(e) = calibration::store_points(&Dyn(self.store.as_ref()), points) {
            log::warn!("could not save the calibration points: {e}");
        }
    }

    // ---- HEART_LINK (#581) ----

    /// The HEART_LINK Labs switch, saved in the phone's database.
    pub fn heart_set_labs(&mut self, on: bool) -> Result<(), String> {
        self.heart.set_labs(on, self.store.as_ref())
    }

    /// SCAN for heart rate sensors.
    pub fn heart_scan(&mut self) -> Result<(), String> {
        self.heart.scan(self.plan.radio)
    }

    /// A heart rate sensor the scan heard.
    pub fn heart_scan_found(&mut self, id: &str, name: &str, rssi: i32) {
        self.heart.scan_found(id, name, rssi);
    }

    /// The sensor scan ended, with what went wrong if it failed.
    pub fn heart_scan_finished(&mut self, failure: Option<LinkFailure>) {
        self.heart.scan_finished(failure);
    }

    /// PICK on a sensor the scan found.
    pub fn heart_pick(&mut self, id: &str) -> Result<(), String> {
        self.heart.pick(id, self.store.as_ref())
    }

    /// FORGET the sensor.
    /// MAX on HEART_LINK: the maximum heart rate zones are a share of.
    pub fn heart_set_max(&mut self, bpm: u32) -> Result<(), String> {
        self.heart.set_max(bpm, self.store.as_ref())
    }

    pub fn heart_forget(&mut self) -> Result<(), String> {
        self.heart.forget(self.store.as_ref())
    }

    /// The sensor's link came up (subscribed to Heart Rate Measurement).
    pub fn heart_link_up(&mut self, id: &str) {
        self.heart.link_up(id);
    }

    /// The sensor's link went down, or a try failed.
    pub fn heart_link_down(&mut self, failure: Option<LinkFailure>, now: Instant) {
        self.heart.link_down(failure, now);
    }

    /// One Heart Rate Measurement from the sensor. It only reads: the
    /// reading goes to the walk's samples and the screens, never into the
    /// engine, so heart rate never starts or moves the belt.
    pub fn heart_measurement(&mut self, bytes: &[u8], now: Instant) {
        self.heart.on_measurement(bytes, now);
    }

    /// HEART_LINK for the screens.
    pub fn heart_view(&self, now: Instant) -> HeartLinkView {
        self.heart.view(self.plan.radio, now)
    }

    /// What the sensor's plan needs from the treadmill's this beat.
    fn heart_beat(&self) -> Beat {
        Beat {
            radio: self.plan.radio,
            wanted: self.plan.foreground || self.plan.connected.is_some(),
            radio_busy: matches!(self.plan.scan, Scan::Running { .. }),
        }
    }

    /// The transport's beat: the once-a-second work, at most one packet to
    /// write (then [`PocketDeck::note_written`] once it went), and the link's
    /// next step.
    pub fn tick(&mut self, now: Instant) -> (TickPlan, Option<Packet>) {
        self.set_now(now);
        let mut packet = None;
        if self.plan.connected.is_some() {
            if now.duration_since(self.last_second) >= SECOND_TICK {
                self.last_second = now;
                self.feed_program_inputs(now);
                if let Some(toast) = self.state.tick_program(now) {
                    self.program_message = Some(toast.message().to_string());
                }
            }
            // The footfall stop stays disarmed while the user may stand on
            // the rails to tap the belt mark.
            self.state.set_belt_mark_run(calibration::belt_mark_run());
            packet = self.engine.determine_next_packet(&mut self.state, now);
            if self.state.take_footfall_stop_fired() {
                // As a STOP press: a GROUND_TRUTH run still tapping closes.
                calibration::on_stop();
            }
            if let Some(toast) = self.state.take_program_toast() {
                self.program_message = Some(toast.message().to_string());
            }
            if self.state.should_start_session() {
                self.open_session();
            }
        }
        self.publish_busy_treadmill();
        if self.treadmill_still() {
            self.save_deck_profile();
        }
        if self.treadmills_seen != crate::pocket_haven::treadmills_rev() && self.treadmill_still() {
            if let Some(id) = self.plan.connected.clone() {
                log::info!("A new treadmill profile from DATA_HAVEN is loaded.");
                self.load_treadmill(&id);
            }
        }
        self.reload_programs_if_synced();
        self.save_program_state(now);
        if self.profile_seen != crate::pocket_haven::profile_rev() {
            self.profile_seen = crate::pocket_haven::profile_rev();
            self.heart.reload_max(self.store.as_ref());
        }
        let step = self.next_step(now);
        let heart = self.heart.step(&self.heart_beat(), now);
        let beat = if self.plan.connected.is_some() && self.state.last_status.is_moving() {
            TICK_MOVING
        } else {
            TICK_STILL
        };
        let plan = TickPlan {
            step,
            next_tick_ms: beat.as_millis() as u32,
            heart,
            keep_alive: self.keep_alive(),
        };
        (plan, packet)
    }

    /// The packet from the last beat went out.
    pub fn note_written(&mut self, packet: &Packet, now: Instant) {
        self.set_now(now);
        self.state.note_written(packet.kind, now);
        let at = self.wall.ms(now);
        self.traffic
            .record_tx(packet.kind.label(), &packet.bytes, now, at);
    }

    // ---- Diagnostics (#561) ----

    /// RECORD or STOP on the traffic recorder: a new file in `folder` (the
    /// app's own files), or the running one ended. It only listens.
    pub fn traffic_record(
        &mut self,
        on: bool,
        folder: &str,
        app_version: &str,
        now: Instant,
    ) -> Result<(), String> {
        let at = self.wall.ms(now);
        if !on {
            self.traffic
                .stop(now, at, crate::traffic::StopReason::Stopped);
            return Ok(());
        }
        let poll_ms = u32::try_from(self.state.poll_every.as_millis()).unwrap_or(u32::MAX);
        let dir = std::path::Path::new(folder).join(crate::traffic::FOLDER);
        let path = self
            .traffic
            .start(&dir, app_version, poll_ms, now, chrono::Local::now())?;
        log::info!("Traffic recording to {}", path.display());
        Ok(())
    }

    /// The recorder for Diagnostics; also stops one at its time limit.
    pub fn traffic_view(&mut self, now: Instant) -> crate::traffic::TrafficSnapshot {
        let at = self.wall.ms(now);
        self.traffic.check_limits(now, at);
        self.traffic.snapshot(now)
    }

    /// DECK_PROFILE for Diagnostics, as the desktop's System shows it.
    pub fn deck_profile_view(&self) -> DeckProfileView {
        let p = &self.state.deck_profile;
        let kmh = |b: u8| self.state.to_physical_speed(b as f32 / 10.0);
        DeckProfileView {
            learned: p.len() as u32,
            floor_kmh: p.floor().map(kmh),
            ceiling_kmh: p.ceiling().map(kmh),
            skipped_kmh: p.skipped().into_iter().map(kmh).collect(),
            learned_levels: p.level_count() as u32,
            ceiling_level: p.incline_ceiling(),
            skipped_levels: p.skipped_levels(),
            linked: self.plan.connected.is_some(),
        }
    }

    /// FORGET on DECK_PROFILE: the linked treadmill's profile cleared here
    /// and in its saved copy, which DATA_HAVEN then carries to the PC.
    pub fn deck_profile_forget(&mut self) -> Result<(), String> {
        if self.state.deck_profile_key.is_none() {
            return Err("Link your treadmill first.".to_string());
        }
        self.state.forget_deck_profile();
        self.save_deck_profile();
        Ok(())
    }

    /// What DECK_PROFILE learned since the last save, kept under the
    /// treadmill's key, as the desktop's `save_deck_profile`.
    fn save_deck_profile(&mut self) {
        let Some(key) = self.state.deck_profile_key.clone() else {
            return;
        };
        let Some(json) = self.state.deck_profile.take_unsaved() else {
            return;
        };
        let saved = match json {
            Some(json) => self.store.put(&key, &json),
            None => self.store.remove(&key),
        };
        if let Err(e) = saved {
            log::warn!("could not save the deck profile: {e}");
        }
    }

    /// A press. Runs what the desktop's belt and program commands run.
    pub fn dispatch(&mut self, command: &DeckCommand, now: Instant) -> Result<(), String> {
        self.set_now(now);
        let state = &mut self.state;
        if command.takes_the_belt() {
            state.user_took_over();
        }
        let action = |state: &mut OrchestratorState, a: DeckAction| state.trigger_action(a);
        match *command {
            DeckCommand::Start => action(state, DeckAction::Start),
            DeckCommand::Pause => action(state, DeckAction::Pause),
            DeckCommand::Stop => {
                calibration::on_stop();
                state.profile_sweep_stop();
                action(state, DeckAction::Stop);
            }
            DeckCommand::ToggleStart => action(state, DeckAction::ToggleStart),
            DeckCommand::NudgeSpeed { up } => action(
                state,
                if up {
                    DeckAction::SpeedUp
                } else {
                    DeckAction::SpeedDown
                },
            ),
            DeckCommand::NudgeIncline { up } => action(
                state,
                if up {
                    DeckAction::InclineUp
                } else {
                    DeckAction::InclineDown
                },
            ),
            DeckCommand::SetSpeed { kmh } => engine::set_speed(state, kmh)?,
            DeckCommand::SetInclineLevel { level } => {
                let level = engine::clamp_incline_level(state, level);
                engine::apply_manual_intent(state, None, Some(level));
            }
            DeckCommand::ProgramRun { id, minutes } => {
                state.run_program_fitted(id, minutes, now)?
            }
            DeckCommand::ProgramPause => state.pause_program(now)?,
            DeckCommand::ProgramResume => state.go_program(now)?,
            DeckCommand::ProgramSkip => state.skip_program(now)?,
            DeckCommand::ProgramEnd => {
                state.end_program(true, now);
            }
            DeckCommand::ProgramPass => state.pass_program(now)?,
        }
        // A program run, ended or moved on is kept at once, so a killed
        // process carries on from it.
        self.save_program_state(now);
        Ok(())
    }

    // ---- Programs (#560) ----

    /// The programs, read again first when DATA_HAVEN changed them.
    pub fn programs(&mut self) -> &[Program] {
        self.reload_programs_if_synced();
        &self.state.programs
    }

    /// Bumped on each change to the program list (an edit, a sync, the last
    /// run), so the app knows to read it again.
    pub fn programs_version(&self) -> u32 {
        self.programs_version
    }

    /// Save a program: id 0 makes a new one. The desktop's checks and rules
    /// (`OrchestratorState::save_program`); a running program keeps its own
    /// copy until it ends. Returns its id.
    pub fn save_program(&mut self, program: Program) -> Result<u32, String> {
        self.reload_programs_if_synced();
        let new = program.id == 0;
        self.state.save_program(program.clone())?;
        let id = if new {
            self.state.program_next_id - 1
        } else {
            program.id
        };
        self.programs_changed();
        Ok(id)
    }

    /// Delete a program, ending it first if it runs (as on the desktop).
    pub fn delete_program(&mut self, id: u32, now: Instant) -> Result<(), String> {
        self.set_now(now);
        self.reload_programs_if_synced();
        self.state.delete_program(id, now)?;
        self.programs_changed();
        Ok(())
    }

    /// FIT_TO_DECK, once the user confirmed. Changes only the saved steps.
    pub fn fit_program_to_deck(&mut self, id: u32) -> Result<(), String> {
        self.reload_programs_if_synced();
        let fit = self.stride_fit_kmh();
        self.state.fit_program_to_deck(id, fit)?;
        self.programs_changed();
        Ok(())
    }

    /// FIT_TO_DECK's offers, one per unedited seeded program with a step
    /// above STRIDE_FIT.
    pub fn fit_to_deck_offers(&self) -> Vec<FitToDeckOffer> {
        self.state.fit_to_deck_offers(self.stride_fit_kmh())
    }

    /// STRIDE_FIT of the treadmill linked, or else the remembered one, held
    /// to the deck's speed range. None while unset.
    pub fn stride_fit_kmh(&self) -> Option<f32> {
        let (min, max) = self.speed_range();
        if self.connected() {
            return calibration::stride_fit::kmh(min, max);
        }
        let id = self.plan.remembered.as_ref()?.id.clone();
        let key = calibration::stride_fit::stride_fit_key_for(&deck_profile::device_key(&id));
        self.store
            .get(&key)
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| calibration::stride_fit::in_deck_range(v, min, max))
    }

    /// The speeds a program step may have besides 0: the deck's floor and top.
    pub fn speed_range(&self) -> (f32, f32) {
        let s = &self.state;
        (
            s.min_physical_speed(),
            s.to_physical_speed(s.top_hw_speed()),
        )
    }

    /// The maximum heart rate zones are a share of: the PC's, synced, or the
    /// desktop's starting estimate until one is set there.
    pub fn max_heart_rate(&self) -> u32 {
        u32::from(
            self.heart
                .max_bpm()
                .unwrap_or(crate::heart_rate::DEFAULT_MAX_BPM),
        )
    }

    /// ZONE_TILT: heart zones may trim incline too.
    pub fn zone_tilt(&self) -> bool {
        self.zone_tilt
    }

    /// Switch ZONE_TILT, saved in the phone's database.
    pub fn set_zone_tilt(&mut self, on: bool) -> Result<(), String> {
        self.store
            .put(KEY_ZONE_TILT, if on { "true" } else { "false" })?;
        self.zone_tilt = on;
        Ok(())
    }

    /// What the running program reads each second, as the desktop's worker
    /// sets it: the fresh heart rate (zones and a cool-down's pulse target),
    /// the maximum, ZONE_TILT and STRIDE_FIT. Only a zone trims, and only a
    /// moving belt.
    fn feed_program_inputs(&mut self, now: Instant) {
        self.state.heart_bpm = self.heart.fresh_bpm(now).map(u32::from);
        self.state.max_heart_rate = self.max_heart_rate();
        self.state.zone_incline_trim = self.zone_tilt;
        self.state.stride_fit_kmh = self.stride_fit_kmh();
    }

    fn programs_changed(&mut self) {
        save_programs(
            self.store.as_ref(),
            &self.state.programs,
            self.state.program_next_id,
        );
        self.programs_version = self.programs_version.wrapping_add(1);
    }

    /// DATA_HAVEN wrote the phone's programs: read them again. A running
    /// program keeps its own copy until it ends.
    fn reload_programs_if_synced(&mut self) {
        let rev = crate::pocket_haven::programs_rev();
        if rev == self.programs_seen {
            return;
        }
        self.programs_seen = rev;
        let loaded = programs::initial_programs(
            self.store.get(programs::KEY_PROGRAMS).as_deref(),
            self.store.get(programs::KEY_NEXT_ID).as_deref(),
        );
        self.state.programs = loaded.programs;
        self.state.program_next_id = loaded.next_id;
        if let Some(id) = self.state.program_last_run_id {
            if !self.state.programs.iter().any(|p| p.id == id) {
                self.state.program_last_run_id = None;
            }
        }
        self.programs_version = self.programs_version.wrapping_add(1);
        log::info!("Programs from DATA_HAVEN loaded.");
    }

    /// Keep the running program (each change of step, pause or wait, and
    /// every few seconds) and the last run program in the phone's database.
    fn save_program_state(&mut self, now: Instant) {
        let running = self.state.program.as_ref().map(|r| r.program.id);
        if running != self.running_published {
            crate::pocket_haven::set_running_program(running);
            self.running_published = running;
        }
        let current = self.state.saved_run(self.wall.ms(now));
        if programs::active_run_save_due_at(self.run_saved.as_ref(), current.as_ref(), now) {
            let value = match &current {
                Some(run) => serde_json::to_string(run).unwrap_or_default(),
                None => "null".to_string(),
            };
            if let Err(e) = self.store.put(programs::KEY_ACTIVE_RUN, &value) {
                log::warn!("Could not save the running program: {e}");
            }
            self.run_saved = Some((current, now));
        }
        let last = self.state.program_last_run_id;
        if last != self.last_run_saved {
            let value = last.map(|i| i.to_string()).unwrap_or_default();
            if let Err(e) = self.store.put(programs::KEY_LAST_RUN, &value) {
                log::warn!("Could not save the last program: {e}");
            }
            self.last_run_saved = last;
            self.programs_version = self.programs_version.wrapping_add(1);
        }
    }

    /// The phone link for the screens.
    pub fn link_view(&self, now: Instant) -> PhoneLinkView {
        let p = &self.plan;
        let phase = self.phase(now);
        let (word, plain) = match phase {
            PhoneLinkPhase::Linked => ("LINKED".to_string(), None),
            PhoneLinkPhase::NoSignal => {
                ("NO SIGNAL".to_string(), Some("no data from your treadmill"))
            }
            PhoneLinkPhase::Scanning => ("SCANNING".to_string(), Some("looking for treadmills")),
            PhoneLinkPhase::Linking => (
                format!("LINKING {}/{}", p.attempt.max(1), link::CONNECT_TRIES),
                Some("linking your treadmill"),
            ),
            PhoneLinkPhase::Relink => {
                let wait = p
                    .retry_at
                    .map_or(0, |at| at.saturating_duration_since(now).as_millis());
                // Whole seconds, rounded up, so the count never shows 0 early.
                let secs = wait.div_ceil(1000);
                (format!("RELINK {secs}S"), Some("treadmill offline"))
            }
            PhoneLinkPhase::BluetoothOff => ("BT OFF".to_string(), Some("phone Bluetooth off")),
            PhoneLinkPhase::NoPermission => {
                ("NO_CARRIER".to_string(), Some("Nearby devices not allowed"))
            }
            PhoneLinkPhase::NoAdapter => ("NO_CARRIER".to_string(), Some("no Bluetooth on phone")),
            PhoneLinkPhase::Off | PhoneLinkPhase::Idle => {
                ("NO_CARRIER".to_string(), Some("treadmill offline"))
            }
        };
        let problem = match phase {
            PhoneLinkPhase::Off => None,
            PhoneLinkPhase::NoPermission => Some(LinkFailure::NoPermission),
            PhoneLinkPhase::BluetoothOff => Some(LinkFailure::BluetoothOff),
            PhoneLinkPhase::NoAdapter => Some(LinkFailure::NoAdapter),
            PhoneLinkPhase::Linked | PhoneLinkPhase::NoSignal | PhoneLinkPhase::Scanning => None,
            _ => p.problem,
        };
        PhoneLinkView {
            labs_on: p.labs_on,
            phase,
            word,
            plain: plain.map(str::to_string),
            problem: problem.map(failure_lines).unwrap_or_default(),
            remembered: p.remembered.clone(),
            found: p.found.clone(),
            active_id: p.connected.clone().or_else(|| {
                p.connecting_since
                    .and(p.target.as_ref().map(|d| d.id.clone()))
            }),
            busy: p.scan != Scan::Idle || p.connecting_since.is_some(),
            keep_alive: self.keep_alive(),
        }
    }

    // ---- Inside ----

    fn usable(&self) -> Result<(), String> {
        if !self.plan.labs_on {
            return Err("Turn on HARDWARE_LINK in LABS first.".to_string());
        }
        match self.plan.radio {
            RadioState::Ready => Ok(()),
            r => Err(failure_lines(match r {
                RadioState::NoPermission => LinkFailure::NoPermission,
                RadioState::BluetoothOff => LinkFailure::BluetoothOff,
                _ => LinkFailure::NoAdapter,
            })
            .remove(0)),
        }
    }

    /// Aim at the remembered treadmill, tried at once (the switch turned on,
    /// the radio back, a new process).
    fn aim_at_remembered(&mut self, now: Instant) {
        let p = &mut self.plan;
        if p.connected.is_some() || p.connecting_since.is_some() {
            return;
        }
        if let Some(deck) = p.remembered.clone() {
            p.target = Some(deck);
            p.attempt = 0;
            p.retry_at = Some(now);
        }
    }

    /// Stop everything: no target, no scan, the link let go.
    fn stand_down(&mut self) {
        let p = &mut self.plan;
        p.target = None;
        p.retry_at = None;
        p.scan = Scan::Idle;
        p.found.clear();
        p.problem = None;
        p.attempt = 0;
        if p.connected.is_some() || p.connecting_since.is_some() {
            p.disconnect_wanted = true;
        }
    }

    /// Load the calibration, DECK_PROFILE and limits kept for the treadmill
    /// with this id (DATA_HAVEN's copy from the PC, or what the phone holds).
    fn load_treadmill(&mut self, raw_id: &str) {
        self.treadmills_seen = crate::pocket_haven::treadmills_rev();
        let key = deck_profile::device_key(raw_id);
        let store = Dyn(self.store.as_ref());
        let points = calibration::reload_belt(&store, &key);
        let profile_key = deck_profile::key_for(&key);
        let profile = DeckProfile::from_stored(store.get(&profile_key).as_deref());
        log::info!(
            "Treadmill loaded: {} calibration points, {} speeds in DECK_PROFILE",
            points.len(),
            profile.len()
        );
        self.state.set_calibration_points(points);
        self.state.deck_profile = profile;
        self.state.deck_profile_key = Some(profile_key);
        self.calibration = calibration::snapshot(&self.state);
        // The limits set on the PC for this treadmill (#578); none stored: the defaults.
        let limits = persistence::config_from_settings(|k| store.get(k), Some(&key));
        self.state.set_treadmill_limits(&limits);
    }

    /// Tell DATA_HAVEN which treadmill the deck is busy with, so another
    /// device's copy of it waits for a still belt (#561).
    fn publish_busy_treadmill(&mut self) {
        let busy = self
            .plan
            .connected
            .as_deref()
            .filter(|_| !self.treadmill_still() || calibration::run_open())
            .map(deck_profile::device_key);
        if busy != self.busy_published {
            crate::pocket_haven::set_busy_treadmill(busy.clone());
            self.busy_published = busy;
        }
    }

    /// The belt is still and no walk is open: a new profile may load.
    fn treadmill_still(&self) -> bool {
        !self.state.last_status.is_moving()
            && self.state.last_status != MachineStatus::Paused
            && self.state.session.active_session_id.is_none()
            && self.state.session_opening.is_none()
    }

    /// A walk for the moving belt: its row in the phone's database (or an
    /// in-memory id when the database refuses, so the walk still counts).
    fn open_session(&mut self) {
        let id = match self.walks.open() {
            Ok(id) => id,
            Err(e) => {
                log::warn!("Walk not saved on the phone: {e}");
                MemoryWalks::default().open().unwrap_or(-1)
            }
        };
        if id > 0 {
            if let Err(e) = self.store.put(KEY_OPEN_WALK, &id.to_string()) {
                log::warn!("Could not note the open walk: {e}");
            }
        }
        self.state.start_session(id);
    }

    /// After each status frame, as the desktop's `manage_session_lifecycle`:
    /// a sample a second, the totals on a long pause, and the save at a stop.
    fn walk_lifecycle(&mut self, now: Instant) {
        if self.state.should_record_sample() {
            self.record_sample(now);
        }
        // A long pause saves the walk but keeps it open: the deck holds its
        // clock across a pause, and only a stop ends the walk.
        if self.state.last_status == MachineStatus::Paused {
            if self.state.session.active_session_id.is_some() {
                let started = *self.state.paused_since.get_or_insert(now);
                if !self.state.pause_saved
                    && now.duration_since(started) >= engine::PAUSE_SAVE_AFTER
                {
                    self.save_walk(false);
                    self.state.pause_saved = true;
                }
            }
        } else {
            self.state.paused_since = None;
            self.state.pause_saved = false;
        }
        if self.state.should_stop_session() {
            self.save_walk(true);
        }
    }

    /// One sample, and the walk's totals when a flush is due.
    fn record_sample(&mut self, now: Instant) {
        let Some(id) = self.state.session.active_session_id else {
            return;
        };
        // The sensor's reading as the sample saves it; the engine's
        // `heart_bpm` is set once a second (`feed_program_inputs`).
        let heart_rate = self.heart.fresh_bpm(now);
        let s = &mut self.state;
        if let Some(run) = &s.program {
            s.session.program_name =
                programs::with_program_name(s.session.program_name.as_deref(), &run.program.name);
            programs::with_program_ran(
                &mut s.session.program_runs,
                run.program.id,
                &run.program.name,
            );
        }
        let sample = Sample {
            timestamp: None,
            speed: s.to_physical_speed(s.hardware_speed),
            // A calibrated grade, as the desktop saves it.
            incline: s.incline_pct(s.hardware_incline),
            distance: s.session.distance_meters as f32,
            raw_distance: s.session.distance_meters as f32,
            steps: s.session.steps as f32,
            raw_steps: s.session.raw_steps as f32,
            estimated_steps: s.session.estimated_steps as f32,
            raw_speed: s.hardware_speed,
            heart_rate,
            key_presses: None,
            cadence: s.deck_cadence_spm(),
        };
        s.session.heart_rate.add(sample.heart_rate);
        s.session.cadence.add(sample.cadence);
        let flush = s
            .session
            .last_db_flush
            .is_none_or(|last| now.duration_since(last) >= engine::SESSION_FLUSH_EVERY);
        if let Err(e) = self.walks.sample(id, &sample) {
            log::debug!("Sample not saved: {e}");
        }
        if flush {
            self.state.session.last_db_flush = Some(now);
            let record = self.state.session_record(id);
            if let Err(e) = self.walks.update(id, &record) {
                log::debug!("Walk {id} not updated: {e}");
            }
        }
    }

    /// Save the walk's totals; with `end` (a stop) it also ends, joins the
    /// outbox and BIO_FEED's queue, and the next walk is a new one.
    fn save_walk(&mut self, end: bool) {
        let Some(id) = self.state.session.active_session_id else {
            return;
        };
        log::info!(
            "Walk {id} saved ({}): {:.2} km",
            if end { "stopped" } else { "long pause" },
            self.state.session.distance_meters / 1000.0
        );
        let record = self.state.session_record(id);
        if let Err(e) = self.walks.update(id, &record) {
            log::warn!("Walk {id} not saved: {e}");
        }
        if !end {
            return;
        }
        match self.walks.ended(id) {
            Ok(true) => log::info!("Walk {id} waits for DATA_HAVEN"),
            Ok(false) => {}
            Err(e) => log::warn!("Walk {id} not queued: {e}"),
        }
        if id > 0 {
            if let Err(e) = self.store.remove(KEY_OPEN_WALK) {
                log::warn!("Could not clear the open walk: {e}");
            }
        }
        self.saved_walks = self.saved_walks.wrapping_add(1);
        self.state.stop_session();
    }

    fn keep_alive(&self) -> bool {
        let p = &self.plan;
        p.connected.is_some()
            || p.connecting_since.is_some()
            || p.disconnect_wanted
            || (p.labs_on && (p.scan != Scan::Idle || p.target.is_some()))
            || self.heart.keep_alive(&self.heart_beat())
    }

    fn phase(&self, now: Instant) -> PhoneLinkPhase {
        let p = &self.plan;
        if !p.labs_on {
            return PhoneLinkPhase::Off;
        }
        match p.radio {
            RadioState::NoPermission => return PhoneLinkPhase::NoPermission,
            RadioState::BluetoothOff => return PhoneLinkPhase::BluetoothOff,
            RadioState::NoAdapter => return PhoneLinkPhase::NoAdapter,
            RadioState::Ready => {}
        }
        if p.connected.is_some() {
            let since = p.linked_at.max(p.last_frame);
            return if p.last_frame.is_none() || link::silent_for(since, now).is_some() {
                PhoneLinkPhase::NoSignal
            } else {
                PhoneLinkPhase::Linked
            };
        }
        if p.connecting_since.is_some() || p.retry_at.is_some_and(|at| at <= now) {
            return PhoneLinkPhase::Linking;
        }
        if p.scan != Scan::Idle {
            return PhoneLinkPhase::Scanning;
        }
        if p.retry_at.is_some() && p.target.is_some() {
            return PhoneLinkPhase::Relink;
        }
        PhoneLinkPhase::Idle
    }

    fn next_step(&mut self, now: Instant) -> LinkStep {
        let p = &mut self.plan;
        let linked_or_trying = p.connected.is_some() || p.connecting_since.is_some();
        if p.disconnect_wanted {
            p.disconnect_wanted = false;
            if linked_or_trying {
                return LinkStep::Disconnect;
            }
        }
        if p.connected.is_some() {
            // A link that reads as up but stays silent (a stale subscription):
            // dropped and tried again, as the desktop's worker does.
            let since = p.linked_at.max(p.last_frame);
            if link::silent_for(since, now).is_some() {
                log::warn!("No status frames on the phone link; dropping it to reconnect.");
                return LinkStep::Disconnect;
            }
            return LinkStep::Wait;
        }
        if let Some(since) = p.connecting_since {
            if now.saturating_duration_since(since) > CONNECT_LIMIT && !p.gave_up {
                p.gave_up = true;
                return LinkStep::Disconnect;
            }
            return LinkStep::Wait;
        }
        if !p.labs_on || p.radio != RadioState::Ready {
            return LinkStep::Wait;
        }
        match p.scan {
            // One scan at a time: a heart rate sensor's scan or find goes
            // first (`pocket_heart.rs`).
            Scan::Wanted if self.heart.holds_radio() => return LinkStep::Wait,
            Scan::Wanted => {
                p.scan = Scan::Running { since: now };
                return LinkStep::Scan {
                    millis: SCAN_TIME.as_millis() as u32,
                };
            }
            Scan::Running { since } => {
                if now.saturating_duration_since(since) > SCAN_LIMIT {
                    p.scan = Scan::Idle;
                }
                return LinkStep::Wait;
            }
            Scan::Idle => {}
        }
        match (&p.target, p.retry_at) {
            (Some(deck), Some(at)) if at <= now => {
                let id = deck.id.clone();
                p.retry_at = None;
                p.attempt += 1;
                p.connecting_since = Some(now);
                LinkStep::Connect { id }
            }
            _ => LinkStep::Wait,
        }
    }
}

/// A failure in short sentences, one a line: the desktop's words with the
/// phone's names, and the phone's own for what only the phone meets.
pub fn failure_lines(failure: LinkFailure) -> Vec<String> {
    let kind = match failure {
        LinkFailure::NotFound => {
            let mut lines = sentences(&link::describe_kind(LinkErrorKind::NotFound, &PHONE_WORDS));
            lines.push("A treadmill linked to your PC stays hidden from your phone.".to_string());
            return lines;
        }
        LinkFailure::Busy => {
            return [
                "Your treadmill did not take the link.",
                "Your treadmill takes one link at a time.",
                "Close Neon Strider on your PC and try again.",
            ]
            .map(str::to_string)
            .to_vec()
        }
        LinkFailure::NoService => {
            return [
                "The picked device has no FitShow service.",
                "Pick your treadmill from the list.",
            ]
            .map(str::to_string)
            .to_vec()
        }
        LinkFailure::Timeout => LinkErrorKind::Timeout,
        LinkFailure::BluetoothOff => LinkErrorKind::AdapterOff,
        LinkFailure::NoAdapter => LinkErrorKind::AdapterMissing,
        LinkFailure::NoPermission => LinkErrorKind::Permission,
        LinkFailure::Other => LinkErrorKind::Generic,
    };
    sentences(&link::describe_kind(kind, &PHONE_WORDS))
}

/// A message split into its sentences (after ". " or "? ").
pub(crate) fn sentences(message: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = message.trim();
    while let Some(end) = rest.find(". ").or_else(|| rest.find("? ")) {
        lines.push(rest[..=end].to_string());
        rest = rest[end + 1..].trim_start();
    }
    if !rest.is_empty() {
        lines.push(rest.to_string());
    }
    lines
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

    const ID: &str = "AA:BB:CC:DD:EE:FF";

    fn found(id: &str, rssi: i32) -> FoundDeck {
        FoundDeck {
            id: id.to_string(),
            name: "FS-ARES".to_string(),
            rssi,
        }
    }

    /// A deck with the switch on and the radio ready.
    fn ready(store: MemoryStore, now: Instant) -> PocketDeck {
        let mut d = PocketDeck::new(Box::new(store), now);
        d.set_labs(true, now).unwrap();
        d.set_radio(RadioState::Ready, now);
        d
    }

    fn step(d: &mut PocketDeck, now: Instant) -> LinkStep {
        d.tick(now).0.step
    }

    /// SCAN, one treadmill heard, CONNECT, linked.
    fn linked(now: Instant) -> PocketDeck {
        let mut d = ready(MemoryStore::default(), now);
        d.scan().unwrap();
        assert_eq!(step(&mut d, now), LinkStep::Scan { millis: 5000 });
        d.scan_found(found(ID, -60));
        d.scan_finished(None);
        d.connect(ID, now).unwrap();
        assert_eq!(step(&mut d, now), LinkStep::Connect { id: ID.into() });
        d.link_up(ID, now);
        d
    }

    #[test]
    fn off_by_default_and_asks_for_nothing() {
        let _globals = globals();
        let now = Instant::now();
        let mut d = PocketDeck::new(Box::new(MemoryStore::default()), now);
        d.set_radio(RadioState::Ready, now);
        let (plan, packet) = d.tick(now);
        assert_eq!(plan.step, LinkStep::Wait);
        assert!(!plan.keep_alive);
        assert!(packet.is_none());
        let v = d.link_view(now);
        assert_eq!((v.labs_on, v.phase), (false, PhoneLinkPhase::Off));
        assert_eq!(
            d.scan().unwrap_err(),
            "Turn on HARDWARE_LINK in LABS first."
        );
    }

    #[test]
    fn the_switch_and_the_treadmill_are_kept_in_the_store() {
        let _globals = globals();
        let now = Instant::now();
        let d = linked(now);
        let v = d.link_view(now);
        assert_eq!(v.remembered.as_ref().map(|r| r.id.as_str()), Some(ID));
        assert_eq!(v.phase, PhoneLinkPhase::NoSignal, "no frame yet");
        let store = d.store.get(KEY_LABS_PHONE_LINK);
        assert_eq!(store.as_deref(), Some("true"));
        assert_eq!(d.store.get(KEY_LAST_DEVICE_ID).as_deref(), Some(ID));
        assert_eq!(
            d.store.get(KEY_LAST_DEVICE_NAME).as_deref(),
            Some("FS-ARES")
        );
    }

    #[test]
    fn a_new_process_tries_the_remembered_treadmill_once_the_radio_is_ready() {
        let _globals = globals();
        let now = Instant::now();
        let store = MemoryStore::default();
        store.put(KEY_LABS_PHONE_LINK, "true").unwrap();
        store.put(KEY_LAST_DEVICE_ID, ID).unwrap();
        let mut d = PocketDeck::new(Box::new(store), now);
        assert_eq!(step(&mut d, now), LinkStep::Wait, "permissions unchecked");
        assert!(d.tick(now).0.keep_alive);
        d.set_radio(RadioState::Ready, now);
        assert_eq!(step(&mut d, now), LinkStep::Connect { id: ID.into() });
        assert_eq!(d.link_view(now).word, "LINKING 1/3");
    }

    #[test]
    fn three_tries_then_the_backoff_of_the_desktop_watchdog() {
        let _globals = globals();
        let t0 = Instant::now();
        let store = MemoryStore::default();
        store.put(KEY_LABS_PHONE_LINK, "true").unwrap();
        store.put(KEY_LAST_DEVICE_ID, ID).unwrap();
        let mut d = PocketDeck::new(Box::new(store), t0);
        d.set_radio(RadioState::Ready, t0);
        d.set_foreground(false);
        let mut t = t0;
        let mut waits = vec![];
        for _ in 0..4 {
            // One attempt: three tries 1.5 s apart.
            for n in 1..=3 {
                assert_eq!(
                    step(&mut d, t),
                    LinkStep::Connect { id: ID.into() },
                    "try {n}"
                );
                d.link_down(Some(LinkFailure::Busy), t);
                if n < 3 {
                    assert_eq!(step(&mut d, t), LinkStep::Wait);
                    t += TRY_GAP;
                }
            }
            let v = d.link_view(t);
            assert_eq!(v.phase, PhoneLinkPhase::Relink);
            assert_eq!(v.problem[1], "Your treadmill takes one link at a time.");
            let at = d.plan.retry_at.unwrap();
            waits.push(at.duration_since(t).as_secs());
            assert_eq!(step(&mut d, at - Duration::from_millis(1)), LinkStep::Wait);
            t = at;
        }
        assert_eq!(waits, [30, 60, 120, 120], "the idle PC's backoff");
        // On screen: the fast interval again.
        d.set_foreground(true);
        for _ in 1..=3 {
            assert!(matches!(step(&mut d, t), LinkStep::Connect { .. }));
            d.link_down(Some(LinkFailure::Busy), t);
            t += TRY_GAP;
        }
        let wait = d.plan.retry_at.unwrap().duration_since(t - TRY_GAP);
        assert_eq!(wait.as_secs(), 15);
    }

    #[test]
    fn a_treadmill_never_linked_is_let_go_after_its_tries() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = ready(MemoryStore::default(), t);
        d.scan().unwrap();
        step(&mut d, t);
        d.scan_found(found(ID, -70));
        d.scan_finished(None);
        d.connect(ID, t).unwrap();
        for _ in 1..=3 {
            assert!(matches!(
                step(&mut d, t + TRY_GAP * 3),
                LinkStep::Connect { .. }
            ));
            d.link_down(Some(LinkFailure::NoService), t);
        }
        let v = d.link_view(t + TRY_GAP * 3);
        assert_eq!(v.phase, PhoneLinkPhase::Idle);
        assert_eq!(v.problem[0], "The picked device has no FitShow service.");
        assert!(!d.tick(t + TRY_GAP * 3).0.keep_alive);
    }

    #[test]
    fn a_lost_link_is_tried_again_at_once() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        d.link_down(None, t);
        assert_eq!(step(&mut d, t), LinkStep::Connect { id: ID.into() });
    }

    #[test]
    fn a_silent_link_is_dropped_and_tried_again() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        let later = t + Duration::from_secs(11);
        assert_eq!(step(&mut d, later), LinkStep::Disconnect);
        d.link_down(None, later);
        assert_eq!(step(&mut d, later), LinkStep::Connect { id: ID.into() });
    }

    #[test]
    fn a_try_with_no_answer_is_given_up_as_a_timeout() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        d.link_down(None, t);
        step(&mut d, t);
        let late = t + CONNECT_LIMIT + Duration::from_secs(1);
        assert_eq!(step(&mut d, late), LinkStep::Disconnect);
        d.link_down(None, late);
        assert_eq!(
            d.link_view(late).problem[0],
            "Your treadmill did not answer."
        );
        assert_eq!(
            step(&mut d, late + TRY_GAP),
            LinkStep::Connect { id: ID.into() }
        );
    }

    #[test]
    fn forget_lets_the_treadmill_go() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        d.forget().unwrap();
        assert_eq!(step(&mut d, t), LinkStep::Disconnect);
        d.link_down(None, t);
        assert_eq!(step(&mut d, t), LinkStep::Wait);
        assert!(d.store.get(KEY_LAST_DEVICE_ID).is_none());
        assert!(!d.tick(t).0.keep_alive);
        assert_eq!(d.link_view(t).remembered, None);
    }

    #[test]
    fn the_switch_off_drops_the_link_and_keeps_the_treadmill() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        d.set_labs(false, t).unwrap();
        assert_eq!(step(&mut d, t), LinkStep::Disconnect);
        d.link_down(None, t);
        assert_eq!(step(&mut d, t), LinkStep::Wait);
        assert!(!d.tick(t).0.keep_alive);
        assert_eq!(d.link_view(t).phase, PhoneLinkPhase::Off);
        d.set_labs(true, t).unwrap();
        assert_eq!(step(&mut d, t), LinkStep::Connect { id: ID.into() });
    }

    #[test]
    fn bluetooth_off_waits_and_on_tries_at_once() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        d.set_radio(RadioState::BluetoothOff, t);
        d.link_down(Some(LinkFailure::BluetoothOff), t);
        let v = d.link_view(t);
        assert_eq!(
            (v.phase, v.word.as_str()),
            (PhoneLinkPhase::BluetoothOff, "BT OFF")
        );
        assert_eq!(
            v.problem,
            [
                "Bluetooth is off.",
                "Turn on Bluetooth in Android settings."
            ]
        );
        assert_eq!(step(&mut d, t + Duration::from_secs(60)), LinkStep::Wait);
        assert!(d.tick(t).0.keep_alive, "waits for Bluetooth");
        d.set_radio(RadioState::Ready, t);
        assert_eq!(step(&mut d, t), LinkStep::Connect { id: ID.into() });
    }

    #[test]
    fn a_scan_that_hears_nothing_says_so() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = ready(MemoryStore::default(), t);
        d.scan().unwrap();
        step(&mut d, t);
        assert_eq!(d.link_view(t).phase, PhoneLinkPhase::Scanning);
        assert!(d.link_view(t).busy);
        d.scan_finished(None);
        assert_eq!(
            d.link_view(t).problem,
            [
                "Treadmill not found.",
                "Is your treadmill switched on?",
                "A treadmill linked to your PC stays hidden from your phone."
            ]
        );
    }

    #[test]
    fn found_treadmills_are_listed_strongest_first_with_a_name() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = ready(MemoryStore::default(), t);
        d.scan_found(found("A", -80));
        d.scan_found(FoundDeck {
            id: "B".into(),
            name: " ".into(),
            rssi: -50,
        });
        d.scan_found(found("A", -40));
        let names: Vec<_> = d
            .link_view(t)
            .found
            .into_iter()
            .map(|f| (f.id, f.name))
            .collect();
        assert_eq!(
            names,
            [
                ("A".to_string(), "FS-ARES".to_string()),
                ("B".to_string(), "FitShow treadmill".to_string())
            ]
        );
    }

    #[test]
    fn the_radio_refusals_read_in_words() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = ready(MemoryStore::default(), t);
        d.set_radio(RadioState::NoPermission, t);
        assert_eq!(
            d.scan().unwrap_err(),
            "Nearby devices is off for Neon Strider."
        );
        assert_eq!(
            d.link_view(t).problem,
            [
                "Nearby devices is off for Neon Strider.",
                "Allow Nearby devices in Android settings."
            ]
        );
    }

    #[test]
    fn a_new_link_holds_the_automatic_start() {
        let _globals = globals();
        let t = Instant::now();
        let d = linked(t);
        assert!(d.state().hold_auto_start);
        assert!(d.connected());
    }

    /// HEART_LINK on, a watch picked and linked beside the treadmill.
    fn with_watch(d: &mut PocketDeck, t: Instant) {
        d.heart_set_labs(true).unwrap();
        d.heart_scan().unwrap();
        assert!(matches!(d.tick(t).0.heart, HeartStep::Scan { .. }));
        d.heart_scan_found("W1", "Forerunner", -50);
        d.heart_scan_finished(None);
        d.heart_pick("W1").unwrap();
        assert!(matches!(d.tick(t).0.heart, HeartStep::Connect { .. }));
        d.heart_link_up("W1");
    }

    #[test]
    fn heart_rate_only_reads() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        with_watch(&mut d, t);
        d.heart_measurement(&[0x00, 120], t);
        d.tick(t);
        assert_eq!(d.heart_view(t).bpm, Some(120));
        assert!(d.state().hold_auto_start, "a reading starts nothing");
    }

    #[test]
    fn the_treadmill_and_the_sensor_scan_one_at_a_time() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = ready(MemoryStore::default(), t);
        d.heart_set_labs(true).unwrap();
        d.scan().unwrap();
        d.heart_scan().unwrap();
        let (plan, _) = d.tick(t);
        assert!(matches!(plan.step, LinkStep::Scan { .. }));
        assert_eq!(plan.heart, HeartStep::Wait, "the treadmill's scan first");
        d.scan_finished(None);
        let (plan, _) = d.tick(t);
        assert!(matches!(plan.heart, HeartStep::Scan { .. }));
        d.scan().unwrap();
        assert_eq!(step(&mut d, t), LinkStep::Wait, "now the sensor's");
        d.heart_scan_finished(None);
        assert!(matches!(step(&mut d, t), LinkStep::Scan { .. }));
    }

    #[test]
    fn the_sensor_links_on_screen_or_beside_the_treadmill() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = ready(MemoryStore::default(), t);
        with_watch(&mut d, t);
        assert!(d.tick(t).0.keep_alive);
        // Off screen with no treadmill: the watch is let go and the service may stop.
        d.set_foreground(false);
        let (plan, _) = d.tick(t);
        assert_eq!(plan.heart, HeartStep::Disconnect);
        d.heart_link_down(None, t);
        let (plan, _) = d.tick(t);
        assert_eq!(plan.heart, HeartStep::Wait);
        assert!(!plan.keep_alive);
        // A treadmill linked: the watch links with the screen off.
        d.scan_found(found(ID, -60));
        d.connect(ID, t).unwrap();
        step(&mut d, t);
        d.link_up(ID, t);
        assert!(matches!(d.tick(t).0.heart, HeartStep::Connect { .. }));
    }

    #[test]
    fn a_link_loads_the_treadmills_calibration_deck_profile_and_limits() {
        let _globals = globals();
        let now = Instant::now();
        let store = MemoryStore::default();
        store
            .put(
                "calibrationPoints:AABBCCDDEEFF",
                r#"[{"speed":3.0,"stride_length_cm":62.0,"distance_scale":1.08}]"#,
            )
            .unwrap();
        store.put("maxSpeed:AABBCCDDEEFF", "4").unwrap();
        store.put("maxIncline:AABBCCDDEEFF", "6").unwrap();
        let mut d = ready(store, now);
        d.scan_found(found(ID, -60));
        d.connect(ID, now).unwrap();
        assert_eq!(step(&mut d, now), LinkStep::Connect { id: ID.into() });
        d.link_up(ID, now);
        let s = d.state();
        assert_eq!(s.max_speed, 4.0, "the PC's top speed for the treadmill");
        assert_eq!(s.max_incline, 6);
        assert_eq!(s.min_speed, AppConfig::default().min_speed);
        assert_eq!(
            s.calibration_points.len(),
            1,
            "the PC's points, by the treadmill's key"
        );
        assert!((s.calibration_points[0].distance_scale - 1.08).abs() < 1e-6);
        assert_eq!(
            s.deck_profile_key.as_deref(),
            Some(deck_profile::key_for("AABBCCDDEEFF").as_str())
        );
    }

    #[test]
    fn the_screen_stays_on_while_the_belt_runs_unless_switched_off() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        assert!(d.keep_awake(), "on by default");
        assert!(!d.keep_screen_on(), "a still belt lets the screen sleep");
        d.state.last_status = MachineStatus::Running;
        assert!(d.keep_screen_on());
        d.set_keep_awake(false).unwrap();
        assert!(!d.keep_screen_on());
        assert_eq!(d.store.get(KEY_KEEP_AWAKE).as_deref(), Some("false"));
    }

    #[test]
    fn programs_are_seeded_once_and_edits_are_kept() {
        let _globals = globals();
        let t = Instant::now();
        let store = MemoryStore::default();
        let mut d = PocketDeck::new(Box::new(store.copy()), t);
        assert!(!d.programs().is_empty(), "the desktop's seeds");
        let before = d.programs_version();
        let mut p = d.programs()[0].clone();
        p.id = 0;
        p.name = "Lunch loop".into();
        let id = d.save_program(p).unwrap();
        assert!(d.programs_version() != before, "the app reads them again");
        assert!(id > 0);
        let refused = d.save_program(Program {
            id: 0,
            name: "Too fast".into(),
            steps: vec![programs::ProgramStep {
                duration_minutes: Some(5.0),
                speed_kmh: 99.0,
                incline_pct: 0.0,
                zone: None,
                kind: None,
                pulse_end: None,
            }],
            repeat_every_minutes: None,
            note: None,
        });
        assert!(refused.unwrap_err().starts_with("Step 1"), "names the step");
        // A new process reads the same list from the database.
        let copy = d.store.get(programs::KEY_PROGRAMS).unwrap();
        let again_store = MemoryStore::default();
        again_store.put(programs::KEY_PROGRAMS, &copy).unwrap();
        let mut again = PocketDeck::new(Box::new(again_store), t);
        assert!(again
            .programs()
            .iter()
            .any(|q| q.id == id && q.name == "Lunch loop"));
        again.delete_program(id, t).unwrap();
        assert!(!again.programs().iter().any(|q| q.id == id));
    }

    #[test]
    fn zone_tilt_is_off_until_switched_on_and_kept() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = PocketDeck::new(Box::new(MemoryStore::default()), t);
        assert!(!d.zone_tilt());
        d.set_zone_tilt(true).unwrap();
        assert!(d.zone_tilt());
        assert_eq!(d.store.get(KEY_ZONE_TILT).as_deref(), Some("true"));
    }

    #[test]
    fn heart_rate_reaches_the_running_program_each_second() {
        let _globals = globals();
        let t = Instant::now();
        let mut d = linked(t);
        with_watch(&mut d, t);
        d.heart_measurement(&[0x00, 128], t);
        d.tick(t + Duration::from_secs(2));
        assert_eq!(d.state.heart_bpm, Some(128), "zones read it");
        assert_eq!(
            d.state.max_heart_rate,
            u32::from(crate::heart_rate::DEFAULT_MAX_BPM)
        );
    }

    #[test]
    fn sentences_split_after_each_stop() {
        let _globals = globals();
        assert_eq!(sentences("One. Two? Three."), ["One.", "Two?", "Three."]);
        assert_eq!(sentences("Just one."), ["Just one."]);
    }
}

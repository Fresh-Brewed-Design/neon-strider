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
//! Kept small on purpose; it grows with the Android steps. Walks stay in
//! memory for now (negative ids, as the desktop's simulated deck keeps
//! them) until the Android app keeps walks; the programs are the seeded
//! ones. The phone's few settings (the Labs switch, the remembered
//! treadmill) go in neon-core's database in the folder the app gives
//! [`Deck::new`], the same schema as the desktop's.

use crate::persistence::{DbHost, SettingsStore};
pub use crate::pocket::{
    DeckCommand, FoundDeck, LinkFailure, LinkStep, PhoneLinkPhase, PhoneLinkView, RadioState,
    TickPlan,
};
use crate::pocket::{MemoryStore, PocketDeck};
use crate::programs::ProgramPhase;
use crate::protocol::MachineStatus;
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
}

/// The walk under way.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SessionView {
    pub active: bool,
    pub duration_s: i64,
    pub distance_m: f64,
    pub steps: f64,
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
}

/// The heart rate the Android app last fed in.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeartRateView {
    pub bpm: Option<u32>,
}

/// A program the user can run.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgramSummary {
    pub id: u32,
    pub name: String,
}

/// What to show: a subset of the desktop's `AppSnapshot`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CoreSnapshot {
    pub link: LinkView,
    pub deck: DeckView,
    pub session: SessionView,
    pub program: Option<ProgramView>,
    pub heart_rate: HeartRateView,
    /// The program's last message (a rest ending soon, a wait for GO).
    pub program_message: Option<String>,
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
        let store: Box<dyn SettingsStore + Send> = match data_dir {
            Some(dir) => Box::new(PhoneDb { dir: dir.into() }),
            None => Box::new(MemoryStore::default()),
        };
        Arc::new(Self {
            writer,
            inner: Mutex::new(PocketDeck::new(store, Instant::now())),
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

    /// The heart rate from the Android app's sensor, or none. It only reads:
    /// heart rate never starts or moves the belt.
    pub fn set_heart_rate(&self, bpm: Option<u32>) {
        self.lock().set_heart_rate(bpm);
    }

    /// A press. Runs what the desktop's belt and program commands run.
    pub fn dispatch(&self, command: DeckCommand) -> Result<(), CoreError> {
        Ok(self.lock().dispatch(&command, Instant::now())?)
    }

    /// The HARDWARE_LINK Labs switch, saved in the app's database.
    pub fn set_labs_phone_link(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.lock().set_labs(on, Instant::now())?)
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
        self.lock()
            .state()
            .programs
            .iter()
            .map(|p| ProgramSummary {
                id: p.id,
                name: p.name.clone(),
            })
            .collect()
    }

    /// What to show now.
    pub fn snapshot(&self) -> CoreSnapshot {
        let now = Instant::now();
        let inner = self.lock();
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
            },
            session: SessionView {
                active: s.session.active_session_id.is_some(),
                duration_s: s.session.duration_seconds,
                distance_m: s.session.distance_meters,
                steps: s.session.steps,
            },
            program,
            heart_rate: HeartRateView { bpm: s.heart_bpm },
            program_message: inner.program_message().map(str::to_string),
        }
    }
}

impl Deck {
    fn lock(&self) -> MutexGuard<'_, PocketDeck> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The beats per minute in one Heart Rate Measurement (0x2A37), or none
/// (`heart_rate::parse_measurement`).
#[uniffi::export]
pub fn parse_heart_rate_measurement(bytes: Vec<u8>) -> Option<u16> {
    crate::heart_rate::parse_measurement(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let (deck, written) = deck();
        deck.tick();
        assert!(written.lock().unwrap().is_empty());
    }

    #[test]
    fn the_seeded_programs_can_be_listed() {
        let (deck, _) = deck();
        assert!(!deck.programs().is_empty());
    }

    #[test]
    fn a_bad_speed_is_refused_in_words() {
        let (deck, _) = deck();
        let err = deck
            .dispatch(DeckCommand::SetSpeed { kmh: f32::NAN })
            .unwrap_err();
        assert!(matches!(err, CoreError::Refused { .. }));
    }

    #[test]
    fn the_phone_link_is_off_until_its_labs_switch() {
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
        let (deck, _) = deck();
        deck.set_heart_rate(Some(120));
        let snap = deck.snapshot();
        assert_eq!(snap.heart_rate.bpm, Some(120));
        assert!(snap.deck.hold_auto_start);
        assert_eq!(parse_heart_rate_measurement(vec![0x00, 72]), Some(72));
    }
}

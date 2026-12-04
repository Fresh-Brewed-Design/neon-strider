//! The Kotlin-facing surface (UniFFI, `uniffi` feature): the Android app's
//! deck link drives the same engine the desktop does.
//!
//! The Android app owns the Bluetooth link (`BluetoothGatt`). It hands the
//! core a [`DeckWriter`] for the bytes to write to the deck's control
//! characteristic, and feeds back what the deck sends: [`Deck::link_up`] and
//! [`Deck::link_down`] for the link, [`Deck::on_notification`] for each status
//! notification, and [`Deck::tick`] on its worker's beat. The user's presses
//! come in through [`Deck::dispatch`]; [`Deck::snapshot`] is what to show.
//!
//! The belt-safety rule holds here as on the desktop, because it is the same
//! engine: a new link holds the automatic start (`reset_connection`), and
//! only a [`DeckCommand`] (a press) asks for a start.
//!
//! Kept small on purpose; it grows with the Android steps. Walks stay in
//! memory for now (negative ids, as the desktop's simulated deck keeps
//! them) until the Android app has its database; the programs are the
//! seeded ones.

use crate::calibration;
use crate::engine::{self, DeckAction, OrchestratorState, ProtocolEngine};
use crate::persistence::AppConfig;
use crate::programs::{self, ProgramPhase};
use crate::protocol::{self, MachineStatus};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The engine's once-a-second work (programs, heart rate) runs this often,
/// as the desktop worker's `SECOND_TICK` does.
const SECOND_TICK: Duration = Duration::from_secs(1);

/// Writes bytes to the deck's control characteristic. The Android app
/// implements it over its `BluetoothGatt`.
#[uniffi::export(callback_interface)]
pub trait DeckWriter: Send + Sync {
    /// Write one packet. False when the write failed (the packet is then not
    /// counted as sent, and the engine sends it again).
    fn write(&self, bytes: Vec<u8>) -> bool;
}

/// A press that drives the belt or a program: the desktop's belt and program
/// `Command`s.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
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
}

impl DeckCommand {
    /// A press that drives the belt ends a safety stop the deck is ignoring
    /// (`OrchestratorState::user_took_over`), as the desktop's
    /// `takes_the_belt` lists them. Stop and END bring their own stop.
    fn takes_the_belt(&self) -> bool {
        !matches!(self, DeckCommand::Stop | DeckCommand::ProgramEnd)
    }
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
    inner: Mutex<Inner>,
}

struct Inner {
    state: OrchestratorState,
    engine: ProtocolEngine,
    config: AppConfig,
    connected: bool,
    last_second: Instant,
    /// The next in-memory walk id; counts down from -1.
    next_session: i64,
    program_message: Option<String>,
}

#[uniffi::export]
impl Deck {
    /// A deck with the default settings and the seeded programs.
    #[uniffi::constructor]
    pub fn new(writer: Box<dyn DeckWriter>) -> Arc<Self> {
        let config = AppConfig::default();
        let mut state = OrchestratorState::default();
        state.sync_config(&config);
        let loaded = programs::initial_programs(None, None);
        state.programs = loaded.programs;
        state.program_next_id = loaded.next_id;
        Arc::new(Self {
            writer,
            inner: Mutex::new(Inner {
                state,
                engine: ProtocolEngine::new(),
                config,
                connected: false,
                last_second: Instant::now(),
                next_session: -1,
                program_message: None,
            }),
        })
    }

    /// The link came up (subscribed to the status notifications). As on the
    /// desktop, a new link holds the automatic start, and the stored settings
    /// apply again.
    pub fn link_up(&self) {
        let mut inner = self.lock();
        let config = inner.config.clone();
        inner.state.reset_connection();
        inner.state.worker_id += 1;
        inner.state.sync_config(&config);
        inner.engine = ProtocolEngine::new();
        inner.connected = true;
    }

    /// The link went down.
    pub fn link_down(&self) {
        self.lock().connected = false;
    }

    /// One notification from the deck's status characteristic.
    pub fn on_notification(&self, bytes: Vec<u8>) {
        let mut inner = self.lock();
        let Some(t) = protocol::parse_status(&bytes) else {
            if let Some(reply) = protocol::parse_reply(&bytes) {
                inner.state.on_deck_reply(reply);
            }
            return;
        };
        engine::apply_telemetry(&mut inner.state, &t);
        inner.state.update_physics();
        if inner.state.should_start_session() {
            let id = inner.next_session;
            inner.next_session -= 1;
            inner.state.start_session(id);
        } else if inner.state.should_stop_session() {
            inner.state.stop_session();
        }
    }

    /// The worker's beat (every 50 to 200 ms, as the desktop's): the
    /// once-a-second work, then at most one packet, written through the
    /// [`DeckWriter`] outside the lock.
    pub fn tick(&self) {
        let packet = {
            let mut inner = self.lock();
            if !inner.connected {
                return;
            }
            let now = Instant::now();
            if now.duration_since(inner.last_second) >= SECOND_TICK {
                inner.last_second = now;
                if let Some(toast) = inner.state.tick_program(now) {
                    inner.program_message = Some(toast.message().to_string());
                }
            }
            let mark_run = calibration::belt_mark_run();
            inner.state.set_belt_mark_run(mark_run);
            let Inner { state, engine, .. } = &mut *inner;
            let packet = engine.determine_next_packet(state, now);
            if inner.state.take_footfall_stop_fired() {
                calibration::on_stop();
            }
            if let Some(toast) = inner.state.take_program_toast() {
                inner.program_message = Some(toast.message().to_string());
            }
            packet
        };
        if let Some(packet) = packet {
            if self.writer.write(packet.bytes.clone()) {
                self.lock().state.note_written(packet.kind, Instant::now());
            }
        }
    }

    /// The heart rate from the Android app's sensor, or none. It only reads:
    /// heart rate never starts or moves the belt.
    pub fn set_heart_rate(&self, bpm: Option<u32>) {
        self.lock().state.heart_bpm = bpm;
    }

    /// A press. Runs what the desktop's belt and program commands run.
    pub fn dispatch(&self, command: DeckCommand) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let state = &mut inner.state;
        if command.takes_the_belt() {
            state.user_took_over();
        }
        let now = Instant::now();
        let action = |state: &mut OrchestratorState, name: &str| {
            if let Some(a) = DeckAction::parse(name) {
                state.trigger_action(a);
            }
        };
        match command {
            DeckCommand::Start => action(state, "start"),
            DeckCommand::Pause => action(state, "pause"),
            DeckCommand::Stop => {
                calibration::on_stop();
                state.profile_sweep_stop();
                action(state, "stop");
            }
            DeckCommand::ToggleStart => action(state, "toggle-start"),
            DeckCommand::NudgeSpeed { up } => {
                action(state, if up { "speed-up" } else { "speed-down" })
            }
            DeckCommand::NudgeIncline { up } => {
                action(state, if up { "incline-up" } else { "incline-down" })
            }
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
        }
        Ok(())
    }

    /// The programs the user can run.
    pub fn programs(&self) -> Vec<ProgramSummary> {
        self.lock()
            .state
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
        let inner = self.lock();
        let s = &inner.state;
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
        CoreSnapshot {
            link: LinkView {
                connected: inner.connected,
                awaiting_first_frame: inner.connected && s.awaiting_first_packet,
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
            program_message: inner.program_message.clone(),
        }
    }
}

impl Deck {
    fn lock(&self) -> MutexGuard<'_, Inner> {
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
        (Deck::new(Box::new(Sink(written.clone()))), written)
    }

    #[test]
    fn a_new_link_holds_the_automatic_start() {
        let (deck, _) = deck();
        deck.link_up();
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
    fn heart_rate_only_reads() {
        let (deck, _) = deck();
        deck.set_heart_rate(Some(120));
        let snap = deck.snapshot();
        assert_eq!(snap.heart_rate.bpm, Some(120));
        assert!(snap.deck.hold_auto_start);
        assert_eq!(parse_heart_rate_measurement(vec![0x00, 72]), Some(72));
    }
}

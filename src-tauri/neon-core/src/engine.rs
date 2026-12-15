//! The control engine: what the treadmill should be doing, and the next packet
//! that gets it there.
//!
//! [`OrchestratorState`] is the one shared state, behind
//! `bluetooth::ORCHESTRATOR`: the deck's last telemetry, the manual and program
//! intents, the session being recorded, and the start and stop bookkeeping.
//! [`ProtocolEngine`] turns it into at most one packet per tick of the protocol
//! worker.
//!
//! Speeds: intents are calibrated (physical) km/h; the deck speaks hardware
//! units of 0.1 km/h. [`calculate_hardware_bytes`] and
//! [`OrchestratorState::to_physical_speed`] convert between the two using the
//! calibration points.

use crate::calibration;
use crate::persistence::{self, Session};
use crate::programs::{Program, ProgramPhase, ProgramRun};
use crate::protocol::{
    self, CalibrationPoint, Control, ControlIntent, HandshakeStep, MachineStatus,
};
use std::fmt;
use std::time::{Duration, Instant};

/// How long the deck may sit paused before the session is saved (and the user
/// told so). The session stays open: a resume continues it.
/// Five minutes: past a short break, so an ordinary pause doesn't save half a
/// session, and soon enough that a walk left paused is saved while the PC is on.
pub const PAUSE_SAVE_AFTER: Duration = Duration::from_secs(300);

/// Below this a speed means "belt still" (km/h, physical or hardware).
/// Half the deck's 0.1 km/h step: float noise at zero never reads as moving, and
/// the slowest real step always does.
pub const STILL_KMH: f32 = 0.05;
/// A stopped deck is only auto-started for a target above this.
/// The deck's smallest speed step.
const AUTO_START_MIN_KMH: f32 = 0.1;
/// Manual input wins over a running program for this long.
/// Each press restarts it, so a run of presses ends before a program takes its
/// speed back; 5 s is a few presses' worth without the program feeling ignored.
pub const MANUAL_LOCKOUT: Duration = Duration::from_secs(5);
/// Least time between the last write and the next command packet.
/// Several BLE connection intervals (7.5 to 50 ms) between two writes, and a
/// quarter of the 600 ms still-belt poll, so a press still feels immediate.
const COMMAND_GAP: Duration = Duration::from_millis(150);
/// Least time between the deck's Ready (or first Pause) and the Start (or
/// second Pause) of the handshake.
/// The same 150 ms as any two writes (`COMMAND_GAP`).
const HANDSHAKE_PRIME_GAP: Duration = Duration::from_millis(150);
/// Between the handshake's two packets: under one 600 ms still-belt poll, and long enough
/// for the deck to have handled the first before the second arrives.
const HANDSHAKE_ACT_GAP: Duration = Duration::from_millis(400);
/// After a Start goes out, a still deck is not started again for this long:
/// the frame that says it took the start (the countdown) comes with the next
/// poll, so the frames before it still say stopped or paused.
const START_ANSWER_WAIT: Duration = Duration::from_secs(2);
/// A nack or echo this soon after a target packet is the deck's answer to it.
/// A dozen polls of 150 ms: the deck answers a target packet in the next frame or
/// two, and a later nack belongs to something else.
const TARGET_REPLY_WINDOW: Duration = Duration::from_secs(2);
/// How many times a target the deck didn't move for at all is sent again
/// (`ProtocolEngine::notice_deck_changes`). The deck's control characteristic
/// takes writes without a response, so a target can be lost on the way; a
/// deck that still doesn't move after these gets the DECK_IGNORED note.
const TARGET_RESENDS: u8 = 3;
/// How long the note on an adjusted or refused target stays up.
/// Long enough to read a one-line note after glancing up from the keyboard.
const TARGET_NOTE_SHOWN: Duration = Duration::from_secs(8);
/// How often the deck is asked for a status frame while the belt moves.
/// 150 ms is the fastest rate the Jogwell Ares 11 Elite keeps up with. In
/// traffic recordings it gave a real gap of about 185 ms between polls and
/// answered 95 % of them (4.3 frames a second, median frame gap 180 ms, 90th
/// percentile 420 ms, longest silence 0.67 s over 10 minutes). The old 600 ms
/// gave 1.3 frames a second at 96 %, too few for step counts that the footfall
/// rules (a safety stop 3 s after the steps stop, a too-close double step)
/// read; 50 ms made the deck drop a quarter to half of its replies and the
/// frames that did arrive bunched up (docs/protocol.md, Poll rate).
/// Diagnostics' POLL_RATE picks another of `POLL_CHOICES_MS` for a recording,
/// back to this at every start.
const POLL_EVERY: Duration = Duration::from_millis(150);
/// How often a still belt (stopped, paused at rest, idle) is asked for a
/// status frame.
/// Nothing on the deck changes quickly with the belt at rest, and a slow poll
/// leaves the link free for commands; the deck answered 96 % of polls at
/// this rate in recordings. POLL_RATE never changes it.
const POLL_STILL: Duration = Duration::from_millis(600);
/// The poll intervals Diagnostics offers for a moving belt, ms, the usual one
/// (`POLL_EVERY`) first, then the faster ones, then the slower, to see in
/// a recording how often the deck itself updates a reading (its step count,
/// say) and whether it keeps up. They apply only while the belt moves
/// (`OrchestratorState::poll_interval`). Under `COMMAND_GAP` a poll may follow
/// any write that soon, but commands keep the full gap from each other, and a
/// command that is due goes before a poll that is due, so polls never hold a
/// command back. 50 ms is the worker's tick (`bluetooth::WORKER_TICK`), so a
/// poll every tick; the deck answered a poll about 55 ms after it in the one
/// recording timed (`sim::REPLY_DELAY`), yet at 50 ms it answered only 44 to
/// 77 % of polls, so 50 ms shows how a deck that cannot keep up behaves.
pub const POLL_CHOICES_MS: [u32; 5] = [150, 100, 50, 300, 600];
/// While GAIT_SYNC counts the deck's footsteps the belt is polled at least
/// this often. The double-step rule judges a count by frame timing
/// (`footfall::DOUBLE_STEP_GAP`, 0.3 s), which needs frames about 0.18 s
/// apart; at 600 ms a frame spans two steps and a double can't be told from
/// a step. One of `POLL_CHOICES_MS`, and the rate #466 polls a moving belt
/// at anyway, so the link has room for it; commands keep `COMMAND_GAP`.
pub const FOOTSTEP_POLL: Duration = Duration::from_millis(150);
/// While a stop is in flight it is repeated this often...
/// About a second, so a stop the deck missed goes out again before the walker notices.
const STOP_REISSUE_INTERVAL: Duration = Duration::from_secs(1);
/// ...for at most this long, if the deck never reports the belt at rest.
/// The deck winds down from top speed in a few seconds (status 4, docs/protocol.md);
/// 20 s is well past that, so only a deck that ignores stops runs it out.
///
/// A safety stop (`OrchestratorState::safety_stop`: DEADMAN_SWITCH, Lights
/// out) has no time limit: past this it keeps going out every
/// `STOP_REISSUE_INTERVAL` for as long as the deck reports the belt running,
/// and the stop counts as ignored (`stop_ignored`, the DEADMAN_SWITCH card
/// says to stop the belt at the treadmill). A belt running with nobody on it
/// is what those stops are for, and one Stop a second still leaves the polls
/// their slots (#480). Its only bounds are the deck reporting the belt at
/// rest and the link going (`reset_connection` voids any stop in flight;
/// DEADMAN_SWITCH checks the belt again on the next connection's first frame).
/// A stop the user pressed (END, DUMP) keeps the 20 s: the user is at the
/// belt, and the treadmill's own buttons rule after that.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(20);
/// Incline levels above this are never sent, whatever the settings say.
/// The top of the Highest incline level setting (0 to 20, TreadmillSection), so a
/// corrupted setting can never send a level no FitShow deck has.
pub const INCLINE_LEVEL_LIMIT: u8 = 20;
/// A sample is recorded at most this often...
/// One sample a second, the usual trackpoint rate of a recorded activity.
const SAMPLE_EVERY: Duration = Duration::from_secs(1);
/// ...and the session row rewritten at most this often, so a crash loses little.
/// A crash loses at most 5 s of totals, at one small write every 5 s.
pub const SESSION_FLUSH_EVERY: Duration = Duration::from_secs(5);
/// A deck timer at or under this on connect is an idle deck, not a workout.
/// The deck's 3, 2, 1 countdown (docs/protocol.md) can leave up to 3 s on its timer
/// with no workout behind it.
const RESUME_MARGIN_S: u16 = 3;
/// A link lost within this long of the last telemetry, with the belt moving,
/// is a dropout: the intents and session are kept for the reconnect.
/// Two of the watchdog's 15 s retries (`link::RETRY_EVERY`): a BLE dropout with
/// the walker still on the belt reconnects inside that.
const DROPOUT_GRACE: Duration = Duration::from_secs(30);
/// Physics steps longer than this are a stall (sleep, lost link), not walking.
/// More than thirty missed polls of 150 ms: longer is no longer a late frame. GHOST_POD's
/// `PodMeter::advance` uses the same 5 s.
const MAX_PHYSICS_STEP_S: f64 = 5.0;
/// Stride used when there is no calibration, cm.
/// The common 0.415 times height estimate for a walking stride, at an adult
/// height of about 178 cm; calibration replaces it.
const DEFAULT_STRIDE_CM: f32 = 74.0;
/// Slack on top of the deck's timer when matching a session to the deck's
/// current workout: the deck holds its clock while paused.
/// Two hours covers a long lunch pause; longer and the deck's own pause timeout
/// has ended the workout anyway.
const RESUME_SLACK_MS: i64 = 2 * 60 * 60 * 1000;

/// HUD toast text for a saved walk: duration, distance, average speed (left
/// out for a zero-length walk) and today's total including this walk. A
/// no-break space joins each number to its unit, so a wrap never splits them.
pub fn session_saved_message(duration_s: i64, distance_m: f64, today_m: f64) -> String {
    let mut msg = format!(
        "SESSION SAVED · {} · {:.2}\u{a0}km",
        crate::util::format_duration(duration_s),
        distance_m / 1000.0
    );
    if duration_s > 0 {
        msg.push_str(&format!(
            " · {:.1}\u{a0}km/h",
            distance_m / duration_s as f64 * 3.6
        ));
    }
    msg.push_str(&format!(" · TODAY {:.2}\u{a0}km", today_m / 1000.0));
    msg
}

/// `now` minus `ago`, or `now` itself if the clock doesn't reach back that far.
fn before(now: Instant, ago: Duration) -> Instant {
    now.checked_sub(ago).unwrap_or(now)
}

/// A control verb from a window, the HUD or a keyboard shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckAction {
    SpeedUp,
    SpeedDown,
    InclineUp,
    InclineDown,
    /// Start or resume the belt.
    Start,
    Pause,
    /// Pause a moving belt, otherwise start it.
    ToggleStart,
    /// Stop the belt and end the session.
    Stop,
}

impl DeckAction {
    const ALL: [DeckAction; 8] = [
        DeckAction::SpeedUp,
        DeckAction::SpeedDown,
        DeckAction::InclineUp,
        DeckAction::InclineDown,
        DeckAction::Start,
        DeckAction::Pause,
        DeckAction::ToggleStart,
        DeckAction::Stop,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DeckAction::SpeedUp => "speed-up",
            DeckAction::SpeedDown => "speed-down",
            DeckAction::InclineUp => "incline-up",
            DeckAction::InclineDown => "incline-down",
            DeckAction::Start => "start",
            DeckAction::Pause => "pause",
            DeckAction::ToggleStart => "toggle-start",
            DeckAction::Stop => "stop",
        }
    }

    /// The action named `s` (the names `as_str` gives).
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.as_str() == s)
    }
}

impl fmt::Display for DeckAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The deck speed byte a running belt keeps after the calibration curve
/// changed under it (a settings sync, a point saved or deleted). Intents are
/// calibrated km/h, so the new curve would turn the same target into another
/// byte and move the deck by itself. The byte holds until the target it was
/// worked out for changes: a speed set by hand, a program step, or any other
/// change the engine already makes (`CurveHoldKey`), or the belt leaves
/// Running. The new curve applies from that change on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveHold {
    key: CurveHoldKey,
    byte: u8,
}

/// What the held byte was worked out for: the target before the floor (the
/// floor itself moves with the curve), the hand-speed count (a press to the
/// same km/h is still a press) and the program step.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CurveHoldKey {
    speed_bits: u32,
    hand_epoch: u64,
    step: Option<(usize, u32)>,
}

/// Which intent [`OrchestratorState::resolve_base`] picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSource {
    /// The manual intent, within the lockout after a manual change.
    Manual,
    /// The manual intent, after the lockout, with no program to defer to.
    ManualIdle,
    Program,
    /// No intent at all: the engine leaves the deck alone.
    Unset,
}

impl fmt::Display for TargetSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TargetSource::Manual => "MANUAL",
            TargetSource::ManualIdle => "MANUAL_IDLE",
            TargetSource::Program => "PROGRAM",
            TargetSource::Unset => "NONE",
        })
    }
}

/// Walk-away's stop (#463): the walk ends where the walk-away began. The
/// stop saves the walk, then `persistence::db_cut_session` takes off the time
/// the belt ran with nobody on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionCut {
    pub session_id: i64,
    /// Epoch ms where the walk now ends.
    pub at_ms: i64,
    /// Seconds the belt ran after it, until the walk-away stop.
    pub empty_s: i64,
}

/// The session being recorded, as live totals.
#[derive(Default)]
pub struct SessionState {
    pub active_session_id: Option<i64>,
    /// Mirrors the deck's own workout timer.
    pub duration_seconds: i64,
    pub distance_meters: f64,
    /// The walk's recorded steps: the deck's count with double steps
    /// dropped while `deck_counted`, else the distance/stride estimate.
    pub steps: f64,
    /// The deck's own count: the sum of its counter's increases, doubles
    /// kept (`footfall`). 0 on a deck that never counts.
    pub raw_steps: f64,
    /// Distance over stride from the calibration, whatever the deck counts.
    pub estimated_steps: f64,
    /// `steps` follows the deck's counter. Set once the counter is live
    /// (`FootfallTracker::live`) and kept for the rest of the walk, so a
    /// reconnect mid-walk never falls back to the estimate. Set from the
    /// walk's start on a treadmill whose counter proved live before
    /// (`OrchestratorState::deck_steps_known_live`), on trust.
    pub deck_counted: bool,
    /// `deck_counted` on trust: the counter is not yet live on this
    /// connection. Cleared when it goes live; if it stays still for
    /// `footfall::KNOWN_LIVE_FROZEN` of running belt first, the walk falls
    /// back to the estimate.
    pub deck_on_trust: bool,
    /// While not `deck_counted`, or `deck_on_trust`: the real steps the deck
    /// counted, and the estimate over the same stretch. Swapped when the
    /// counter goes live, or back when a trusted one turns out not to count.
    pub uncounted_deck_steps: f64,
    pub uncounted_estimate: f64,
    pub calories: f32,
    pub last_physics_update: Option<Instant>,
    pub last_db_flush: Option<Instant>,
    pub last_sample_time: Option<Instant>,
    /// The deck's timer when the session began.
    pub hardware_time_offset: Option<u16>,
    // Accumulators for the saved averages (see `session_averages`).
    pub raw_distance_meters: f64,
    pub moving_seconds: f64,
    pub incline_pct_seconds: f64,
    /// ALTITUDE_GAIN: metres climbed so far (`climb::rise_m` over each
    /// integrate step). Seeded from the saved walk when one is resumed.
    pub climb_m: f64,
    /// The programs run during the session (`programs::with_program_name`).
    pub program_name: Option<String>,
    /// The programs run during the session by id
    /// (`programs::with_program_ran`, #603).
    pub program_runs: Vec<crate::programs::ProgramRan>,
    /// Heart rate over the session's samples, kept as they are recorded so a
    /// flush writes the average and maximum without rescanning them. Seeded
    /// from the saved samples when a walk is resumed.
    pub heart_rate: persistence::HeartRateTotals,
    /// Cadence over the session's samples, kept like `heart_rate` for the
    /// saved average. Seeded from the saved samples when a walk is resumed.
    pub cadence: persistence::CadenceTotals,
    /// The walk's steady stretches at one deck speed with a live counter,
    /// for DECK_GAIT (`calibration::WalkTally`).
    pub stride_tally: crate::calibration::WalkTally,
}

pub struct OrchestratorState {
    pub manual_intent: Option<ControlIntent>,
    pub last_manual_interaction: Instant,
    pub program_intent: Option<ControlIntent>,
    /// Heart rate now (none without a fresh reading) and the maximum that
    /// zones are a percentage of; set each second. Only programs read them,
    /// and only to trim the speed of a belt already running.
    pub heart_bpm: Option<u32>,
    pub max_heart_rate: u32,
    /// Labs, typing by speed: the switch, set each second from the saved
    /// one; while on, key presses are counted with the belt running.
    pub typing_speed_enabled: bool,
    /// The minute of walking being counted for typing by speed.
    pub typing_minute: crate::typing_speed::MinuteCount,
    /// A whole minute's key press count waiting for the next sample.
    pub typing_minute_done: Option<u16>,
    /// STRIDE_FIT of the treadmill in use (calibrated km/h), none while
    /// unset. Above it a zone that needs more effort raises the incline
    /// instead of the speed, and one easing off lowers the speed first
    /// (`programs::fit_lever`). Set each second.
    pub stride_fit_kmh: Option<f32>,

    // The deck's latest telemetry, raw.
    pub last_status: MachineStatus,
    pub hardware_speed: f32,
    pub hardware_incline: u8,
    pub hardware_time: u16,
    /// The deck's footfall sensor: every status frame's step count turned
    /// into steps (`footfall.rs`), fed by `take_footfalls`.
    pub footfall: crate::footfall::FootfallTracker,
    /// The treadmill in use has a counter that went live on an earlier
    /// connection, kept per treadmill (`footfall::known_live_key_for`). Only
    /// the walk's step count reads it; `footfall.live()` stays per connection.
    pub deck_steps_known_live: crate::footfall::KnownLive,

    /// The target packet last sent (speed byte, incline byte, when) and not yet
    /// echoed or nacked.
    pub target_pending: Option<(u8, u8, Instant)>,
    /// The speed byte of the target packet last sent on this link. The HUD's
    /// speed toasts tell the app's own quiet changes (easy start and stop,
    /// Neural flow, speed drift), which head for it, from a press at the
    /// treadmill or its remote, which moves away from it.
    pub sent_speed_byte: Option<u8>,
    /// What the deck did with the last target when it was not what we asked:
    /// plain words and when, for the windows to show for a while.
    pub target_note: Option<(String, Instant)>,
    /// The plain reason under `target_note` and what to do, from what the
    /// engine knew when the deck answered (`deck_note_hint`).
    pub target_note_hint: Option<String>,
    /// The deck nacked the last target sent: it heard it, so a deck that
    /// stays where it was isn't sent it again.
    pub target_refused: bool,
    /// The last target packet changed the speed byte (not only the incline):
    /// a nack on it can be filed against that speed.
    pub target_speed_changed: bool,
    /// The same for the incline level: a nack on a packet that changed only
    /// the incline is filed against that level.
    pub target_incline_changed: bool,
    /// DECK_PROFILE: what the deck did with each speed byte asked, learned
    /// from its echoes and nacks (`deck_profile.rs`). Loaded at startup.
    pub deck_profile: crate::deck_profile::DeckProfile,
    /// The settings key `deck_profile` is saved under: that of the treadmill
    /// it belongs to. None until one is known.
    pub deck_profile_key: Option<String>,
    /// Replies are filed in `deck_profile`. Off on the simulated deck, whose
    /// limits are not the treadmill's.
    pub profile_learning: bool,
    /// When a speed was last set by hand with no target sent since, for the
    /// log line saying why it hasn't gone out (`ProtocolEngine::note_unsent`).
    pub press_unsent_since: Option<Instant>,
    /// DECK_SWEEP in progress (`profile_sweep.rs`).
    pub profile_sweep: Option<crate::profile_sweep::ProfileSweep>,

    pub handshake_step: HandshakeStep,
    /// Whether the handshake under way is a pause (true) or a start. Decided
    /// once, at its first packet: the deck can report Paused between the two
    /// packets, and re-deciding then would turn a pause into a start.
    pub handshake_is_pause: bool,
    pub last_handshake_tx: Option<Instant>,

    /// When the last packet was written, poll or command.
    pub last_cmd_time: Instant,
    /// When the last packet that was not a status poll was written: commands
    /// keep `COMMAND_GAP` from each other whatever the poll rate.
    pub last_command_time: Instant,
    pub last_poll_time: Instant,
    /// How often the deck is asked for a status frame while the belt moves
    /// (a still belt: `POLL_STILL`): `POLL_EVERY` unless Diagnostics' POLL_RATE picked another of
    /// `POLL_CHOICES_MS`. Not saved, and kept across reconnects.
    pub poll_every: Duration,
    /// GROUND_TRUTH's footstep phase is open (`calibration::on_footfalls`):
    /// a moving belt is polled at `FOOTSTEP_POLL` or faster meanwhile.
    pub footstep_poll: bool,
    /// Bumped for each protocol worker; an older worker that sees another id stops.
    pub worker_id: u64,

    pub calibration_points: Vec<CalibrationPoint>,
    pub min_speed: f32,
    pub max_speed: f32,
    pub is_connecting: bool,
    /// No telemetry yet on this connection: nothing is sent until there is.
    pub awaiting_first_packet: bool,
    /// When the last status frame arrived. The link can stay up for a while
    /// after the deck loses power, leaving `last_status` stale.
    pub last_frame_at: Option<Instant>,
    /// The resume-vs-new-session decision for this connection is made (it
    /// needs the deck's first telemetry). Reset on disconnect.
    pub session_evaluated_on_connect: bool,
    /// A session row being written (or looked up) outside the belt lock
    /// (#273): the ticket of that opening. While it is set no other path opens
    /// a session, so one walk never gets two rows. Cleared on disconnect.
    pub session_opening: Option<u64>,
    /// The last ticket handed out by `claim_session_open`.
    pub session_open_seq: u64,
    /// When the deck entered its current pause; `None` while not paused.
    pub paused_since: Option<Instant>,
    /// The long-pause save already happened for this pause.
    pub pause_saved: bool,
    /// Walk-away's stop: where the session's final save cuts it.
    pub session_cut: Option<SessionCut>,
    /// A stop is in flight: the stop is repeated, and the automatic start,
    /// pause and adoption logic held off, until the deck reports the belt at rest.
    pub stop_requested: bool,
    /// The stop in flight is a safety stop (`safety_stop`): repeated past
    /// `STOP_TIMEOUT` while the deck reports the belt running. Cleared with
    /// `stop_requested`.
    pub safety_stop_in_flight: bool,
    /// The safety stop in flight passed `STOP_TIMEOUT` with the deck still
    /// reporting the belt running: the deck is ignoring it. Cleared with
    /// `stop_requested`.
    pub stop_ignored: bool,
    pub tilt_multiplier: f32,
    pub incline_offset: f32,
    /// Highest incline level the deck supports (`AppConfig::max_incline`).
    pub max_incline: u8,
    /// Body weight (kg) for the calorie estimate (`AppConfig::body_mass_kg`).
    pub body_mass_kg: f32,

    pub session: SessionState,

    // Neural flow (typing-aware pace, see neural.rs). `focus_stability_enabled`
    // is its on switch; the name follows the stored setting.
    pub focus_stability_enabled: bool,
    pub neural_floor_pct: f32,
    pub neural_sensitivity: crate::neural::NeuralSensitivity,
    pub neural: crate::neural::NeuralFlow,
    /// Bumped on every speed the user sets by hand (not programs, not quiet
    /// mode): Neural flow takes it as the new base.
    pub speed_hand_epoch: u64,
    /// `speed_hand_epoch` as of the last frame that wasn't Paused. While the
    /// deck reports Paused, only a speed set by hand since then may resume a
    /// manual walk (`ProtocolEngine::control_packet`): a rise from Neural flow,
    /// a call's restore or a new floor, before or during the pause, never does.
    pub hand_epoch_before_pause: u64,
    /// When Neural flow last changed the target, so the protocol worker
    /// doesn't toast the deck's speed change that follows.
    pub neural_changed_at: Option<Instant>,
    /// Speed drift (speed_drift.rs): its settings as last read, its machine,
    /// and when it last changed the target.
    pub speed_drift: crate::speed_drift::DriftRun,

    /// An Engage/start is waiting for the deck to report Starting or Running.
    pub start_requested_at: Option<Instant>,
    /// The last start went unanswered: stop re-sending it (auto-start and
    /// auto-resume) until the user asks again.
    pub start_blocked: bool,
    /// The press a start armed now belongs to (`link::StartPress`): Engage,
    /// except while a program's GO (`go_program`) or the sit-too-long card's
    /// ENGAGE (`desk::engage`) runs.
    pub start_press: crate::link::StartPress,
    /// When the engine last sent the deck a Start (the handshake's second
    /// half) that the deck hasn't answered yet: motion then is the app's own
    /// start, not one at the treadmill (`programs::watch_for_deck_start`).
    pub start_sent_at: Option<Instant>,
    /// The raw 0x51 status byte when it is not one we know; None when known.
    pub unknown_status_code: Option<u8>,
    /// Unknown status bytes already logged, so each is logged once.
    pub unknown_status_logged: Vec<u8>,
    /// The deck reports standby (`protocol::STATUS_STANDBY`): off or asleep.
    /// It refuses every start, so none is sent (see `start_refusal`).
    pub deck_standby: bool,
    /// The belt never starts by itself after a restart, reconnect or update:
    /// set for each new connection, this holds off the automatic start and
    /// resume until the deck is seen moving on this connection or the user asks
    /// for a start (Engage, GO, a program, a speed set by hand). A belt that
    /// never stopped carries on; a still one waits for the user. A program
    /// whose next step would start a still belt sets it again while it waits
    /// for GO (`programs::ProgramWait`).
    pub hold_auto_start: bool,
    /// A program ended (END, or its last step) while the belt was not moving:
    /// the speed from before the program, for the next Engage or RE-JACK to
    /// start at. Speed only: the incline lives in the manual intent (which
    /// holds the belt still at speed 0 until then), so the tilt shown, the
    /// tilt nudged and the tilt Engage starts at are one value.
    /// Dropped by a speed set by hand, a stop, a new program or a full reset.
    pub engage_speed: Option<f32>,

    // Saved programs and the one that is running (see programs.rs).
    pub programs: Vec<Program>,
    pub program_next_id: u32,
    pub program_last_run_id: Option<u32>,
    /// A program toast raised between ticks (a start at the treadmill taken
    /// as GO), for the worker to send at once (`take_program_toast`).
    pub program_toast: Option<crate::programs::ProgramToast>,
    pub program: Option<ProgramRun>,

    /// `calibration_points` with a factor (not stride-only), sorted by
    /// hardware speed: the speed curve.
    pub sorted_points: Vec<CalibrationPoint>,
    /// Every point's stride at the physical speed the speed curve gives its
    /// hardware speed, sorted by that speed: the stride curve. Stride-only
    /// points (DECK_GAIT) are on it and not on the speed curve.
    pub stride_points: Vec<(f32, f32)>,
    /// Physical speed for each hardware speed, indexed by `hw_speed * 10`.
    pub hw_to_physical_lookup: Vec<f32>,
    /// A walk's steady stretches at one deck speed, handed over when the
    /// walk ends, for DECK_GAIT to learn from (`calibration::learn_after_walk`).
    pub stride_walk: Option<Vec<crate::calibration::WalkCadence>>,

    /// A Pause or Stop to send as soon as the command gap allows.
    pub pending_control: Option<Control>,

    /// The speed byte the deck set by itself (its remote or its own buttons)
    /// since the app last sent a target, if it did
    /// (`ProtocolEngine::notice_deck_changes`): the next speed or incline
    /// press steps from it.
    pub deck_set_speed: Option<u8>,
    /// The incline level the deck set by itself, as for `deck_set_speed`.
    pub deck_set_incline: Option<u8>,
    /// A press stepped from the deck's own setting: send the next target even
    /// when its bytes match the last ones sent, since the deck runs others.
    pub resend_target: bool,
    /// The deck byte kept on a running belt after a calibration change
    /// (`CurveHold`).
    pub curve_hold: Option<CurveHold>,
    /// Easy start: every belt start eases up from the slowest speed
    /// (`easy_start.rs`). The switch is loaded at startup (on unless switched
    /// off); off here so the engine's own tests run without it.
    pub easy_start_enabled: bool,
    pub easy_start: crate::easy_start::EasyStart,
    /// Easy stop: STOP on a manual walk eases the belt down first
    /// (`easy_stop.rs`). Loaded at startup (off unless switched on).
    pub easy_stop_enabled: bool,
    pub easy_stop: crate::easy_stop::EasyStop,
    /// DEADMAN_SWITCH, the footfall safety stop (`footfall_stop.rs`): the
    /// belt stops 3 s after the deck's steps stop. Loaded at startup (on
    /// unless switched off); off here so the engine's own tests and the sim
    /// scenarios of other features run without it.
    pub footfall_stop_enabled: bool,
    pub footfall_stop: crate::footfall_stop::FootfallStop,

    /// Tests only: the simulated instant `now()` reads instead of the real
    /// clock, so ticked time and the engine's own clock reads agree.
    #[cfg(any(test, feature = "test-support"))]
    pub test_now: Option<Instant>,
}

impl Default for OrchestratorState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            manual_intent: None,
            last_manual_interaction: before(now, Duration::from_secs(3600)),
            program_intent: None,
            heart_bpm: None,
            max_heart_rate: u32::from(crate::heart_rate::DEFAULT_MAX_BPM),
            typing_speed_enabled: false,
            typing_minute: crate::typing_speed::MinuteCount::default(),
            typing_minute_done: None,
            stride_fit_kmh: None,
            last_status: MachineStatus::Stopped,
            hardware_speed: 0.0,
            hardware_incline: 0,
            hardware_time: 0,
            handshake_step: HandshakeStep::Idle,
            handshake_is_pause: false,
            last_handshake_tx: None,
            last_cmd_time: before(now, Duration::from_secs(1)),
            last_command_time: before(now, Duration::from_secs(1)),
            last_poll_time: before(now, Duration::from_secs(2)),
            poll_every: POLL_EVERY,
            footstep_poll: false,
            worker_id: 0,
            calibration_points: Vec::new(),
            min_speed: 0.6,
            max_speed: 12.0,
            is_connecting: false,
            awaiting_first_packet: true,
            last_frame_at: None,
            footfall: Default::default(),
            deck_steps_known_live: Default::default(),
            session_evaluated_on_connect: false,
            session_opening: None,
            session_open_seq: 0,
            paused_since: None,
            pause_saved: false,
            session_cut: None,
            stop_requested: false,
            safety_stop_in_flight: false,
            stop_ignored: false,
            tilt_multiplier: 1.0,
            incline_offset: 0.0,
            max_incline: 15,
            body_mass_kg: persistence::DEFAULT_BODY_MASS_KG,
            session: SessionState::default(),
            focus_stability_enabled: false,
            neural_floor_pct: crate::neural::DEFAULT_FLOOR_PCT,
            neural_sensitivity: crate::neural::NeuralSensitivity::Medium,
            neural: crate::neural::NeuralFlow::default(),
            speed_hand_epoch: 0,
            hand_epoch_before_pause: 0,
            neural_changed_at: None,
            speed_drift: Default::default(),
            start_requested_at: None,
            start_blocked: false,
            start_press: crate::link::StartPress::Engage,
            start_sent_at: None,
            unknown_status_code: None,
            unknown_status_logged: Vec::new(),
            target_pending: None,
            sent_speed_byte: None,
            target_note: None,
            target_note_hint: None,
            target_refused: false,
            target_speed_changed: false,
            target_incline_changed: false,
            deck_profile: Default::default(),
            deck_profile_key: None,
            profile_learning: true,
            press_unsent_since: None,
            profile_sweep: None,
            deck_standby: false,
            hold_auto_start: true,
            engage_speed: None,
            programs: Vec::new(),
            program_next_id: 1,
            program_last_run_id: None,
            program_toast: None,
            program: None,
            sorted_points: Vec::new(),
            stride_points: Vec::new(),
            hw_to_physical_lookup: Vec::new(),
            stride_walk: None,
            pending_control: None,
            deck_set_speed: None,
            deck_set_incline: None,
            resend_target: false,
            curve_hold: None,
            easy_start_enabled: false,
            easy_start: Default::default(),
            easy_stop_enabled: false,
            easy_stop: Default::default(),
            footfall_stop_enabled: false,
            footfall_stop: Default::default(),
            #[cfg(any(test, feature = "test-support"))]
            test_now: None,
        }
    }
}

/// Whether a saved session can be the one the deck's running workout belongs to.
pub fn resumable(s: &Session, deck_time_s: u16, now_ms: i64, local_midnight_ms: i64) -> bool {
    let workout_began = now_ms - deck_time_s as i64 * 1000 - RESUME_SLACK_MS;
    s.strava_id.is_none() && s.start_time >= local_midnight_ms && s.end_time >= workout_began
}

/// The deck's live totals from the frame that asked for the connect decision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectTotals {
    pub time_s: u16,
    /// Uncalibrated, as the deck reports it.
    pub distance_m: f64,
    pub steps: f64,
    pub calories: f32,
}

/// The session a connect onto a running deck continues or opens
/// (`connect_session_row`).
#[derive(Debug, Clone)]
pub struct ConnectRow {
    pub id: i64,
    /// The latest saved session when it can be the deck's walk.
    pub latest: Option<Session>,
    /// The row was created for this connect (not a resumed session).
    pub created: bool,
    /// The resumed session's saved heart rate, read here so the half under
    /// the belt lock needs no database (#273); empty for a new row.
    pub heart_rate: persistence::HeartRateTotals,
    /// The resumed session's saved cadence, read the same way.
    pub cadence: persistence::CadenceTotals,
}

/// Gross energy (kcal) burned walking for `dt_s` seconds at a calibrated
/// `speed_kmh` and calibrated `grade_pct` (negative grade counts as level).
///
/// ACSM walking equation (ACSM's Guidelines for Exercise Testing and
/// Prescription): VO2 (mL/kg/min) = 0.1*S + 1.8*S*G + 3.5, with S in m/min and
/// G as a fraction. Then kcal/min = VO2 * kg / 1000 * 5 (about 5 kcal per litre
/// of O2). This is gross energy, including the resting 3.5 term, which matches
/// what fitness apps and Strava report. The equation is validated for roughly
/// 1.9 to 6 km/h; it is applied outside that range too.
fn walking_kcal(speed_kmh: f64, grade_pct: f64, body_mass_kg: f64, dt_s: f64) -> f64 {
    if dt_s.is_nan() || dt_s <= 0.0 {
        return 0.0;
    }
    walking_kcal_per_min(speed_kmh, grade_pct, body_mass_kg) * dt_s / 60.0
}

/// The rate behind `walking_kcal`, kcal per minute: METABOLIC_BURN's
/// estimate, which GHOST_POD's power also comes from. 0 when the speed or
/// the weight isn't positive.
pub fn walking_kcal_per_min(speed_kmh: f64, grade_pct: f64, body_mass_kg: f64) -> f64 {
    // Written as a negation so NaN counts as "not positive".
    if !(speed_kmh > 0.0 && body_mass_kg > 0.0) {
        return 0.0;
    }
    let s = speed_kmh * 1000.0 / 60.0; // m/min
    let g = (grade_pct / 100.0).max(0.0);
    let vo2 = 0.1 * s + 1.8 * s * g + 3.5;
    vo2 * body_mass_kg / 1000.0 * 5.0
}

/// METs of walking at a calibrated `speed_kmh` and `grade_pct`: the ACSM
/// walking equation's VO2 over the resting 3.5 mL/kg/min. Needs no weight,
/// so Health Connect's activity intensity (moderate 3+, vigorous 6+) comes
/// from it. 0 when the belt isn't moving.
pub fn walking_mets(speed_kmh: f64, grade_pct: f64) -> f64 {
    if speed_kmh.is_nan() || speed_kmh <= 0.0 {
        return 0.0;
    }
    let s = speed_kmh * 1000.0 / 60.0; // m/min
    let g = (grade_pct / 100.0).max(0.0);
    (0.1 * s + 1.8 * s * g + 3.5) / 3.5
}

/// Linear interpolation of `y` over calibration points ordered by `x`.
/// Beyond either end it holds the end point's value. `None` when `at` falls in
/// no segment (no points, or NaN).
fn interpolate<T>(
    points: &[T],
    x: impl Fn(&T) -> f32,
    y: impl Fn(&T) -> f32,
    at: f32,
) -> Option<f32> {
    let (first, last) = (points.first()?, points.last()?);
    if at <= x(first) {
        return Some(y(first));
    }
    if at >= x(last) {
        return Some(y(last));
    }
    points.windows(2).find_map(|pair| {
        let (p1, p2) = (&pair[0], &pair[1]);
        let (x1, x2) = (x(p1), x(p2));
        (at >= x1 && at <= x2).then(|| {
            let t = if x2 > x1 { (at - x1) / (x2 - x1) } else { 0.0 };
            y(p1) + t * (y(p2) - y(p1))
        })
    })
}

/// Tests: a calibration whose scale isn't 1 at the deck's floor. The default
/// `min_speed` of 0.6 (hardware) runs the belt at 1.2 km/h (scale 0.5 there,
/// 0.8 at hw 6.0 = 7.5 km/h).
#[cfg(any(test, feature = "test-support"))]
pub fn slow_floor_config() -> persistence::AppConfig {
    let point = |speed: f32, distance_scale: f32| CalibrationPoint {
        speed,
        stride_length_cm: 60.0,
        distance_scale,
        runs: 1,
        stride_runs: 0,
        stride_only: false,
        learned_walks: 0,
    };
    persistence::AppConfig {
        calibration_points: vec![point(0.6, 0.5), point(6.0, 0.8)],
        ..Default::default()
    }
}

/// The speed curve: the calibration points with a factor in hardware-speed
/// order, the order both speed lookups walk the curve in. A stride-only
/// point (DECK_GAIT) has no factor of its own, so it never moves a speed.
fn sorted_by_hw_speed(points: &[CalibrationPoint]) -> Vec<CalibrationPoint> {
    let mut sorted: Vec<CalibrationPoint> =
        points.iter().filter(|p| p.has_factor()).cloned().collect();
    sorted.sort_by(|a, b| {
        a.speed
            .partial_cmp(&b.speed)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    sorted
}

/// Calibrated km/h for a hardware speed, over points sorted by hardware speed
/// (`sorted_by_hw_speed`): the hardware speed over the scale interpolated at it.
fn hw_to_physical(sorted: &[CalibrationPoint], hw_speed: f32) -> f32 {
    if sorted.is_empty() {
        return hw_speed;
    }
    let scale = interpolate(sorted, |p| p.speed, |p| p.distance_scale, hw_speed)
        .unwrap_or(1.0)
        .clamp(calibration::MIN_SCALE, calibration::MAX_SCALE);
    hw_speed / scale.max(0.1)
}

/// The stride curve: each point's stride at the physical speed the speed
/// curve (`sorted`, from `sorted_by_hw_speed`) gives its hardware speed, in
/// that order. For a point with a factor that is its own hardware speed over
/// its factor; a stride-only point sits where the belt points put its speed.
fn stride_curve(points: &[CalibrationPoint], sorted: &[CalibrationPoint]) -> Vec<(f32, f32)> {
    let mut curve: Vec<(f32, f32)> = points
        .iter()
        .map(|p| (hw_to_physical(sorted, p.speed), p.stride_length_cm))
        .collect();
    curve.sort_by(|a, b| a.0.total_cmp(&b.0));
    curve
}

/// Hardware speed and incline bytes for a physical target, clamped to the
/// deck's `max_hw_speed`. Standalone, so the transmit path, the manual nudges
/// and the tests share it.
///
/// The exact inverse of `to_physical_speed`: the byte whose calibrated km/h is
/// nearest the target (the lowest such byte on a tie). A calibration whose km/h
/// doesn't rise with every byte has no formula inverse, and one worked out on
/// a different curve would send a byte's own km/h as some other byte.
pub fn calculate_hardware_bytes(
    physical_speed: f32,
    incline: u8,
    points: &[CalibrationPoint],
    max_hw_speed: f32,
) -> (u8, u8) {
    let max_byte = max_hw_speed * 10.0;
    if points.is_empty() {
        let hw_speed = (physical_speed * 10.0).round().clamp(0.0, max_byte) as u8;
        return (hw_speed, incline);
    }

    let sorted = sorted_by_hw_speed(points);
    let top = max_byte.round().clamp(0.0, u8::MAX as f32) as u8;
    let gap = |b: u8| (hw_to_physical(&sorted, b as f32 / 10.0) - physical_speed).abs();
    let hw_speed = (0..=top)
        .min_by(|a, b| {
            gap(*a)
                .partial_cmp(&gap(*b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0);
    (hw_speed, incline)
}

impl OrchestratorState {
    /// The engine's clock: every read of "now" that doesn't come from the
    /// tick goes through here. The real clock, except in tests, which can set
    /// a simulated instant (`set_test_now`).
    pub fn now(&self) -> Instant {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(now) = self.test_now {
            return now;
        }
        Instant::now()
    }

    /// Tests only: make `now()` return `now` from here on.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_test_now(&mut self, now: Instant) {
        self.test_now = Some(now);
    }

    /// Apply the stored settings. The one way settings reach the engine: at
    /// startup, on every settings change, and on each new connection.
    ///
    /// Intents hold hardware levels, so a new tilt or offset never changes the
    /// incline byte being sent: the deck stays where it is and only its
    /// percentage is recomputed (`incline_pct`). A program step's level is
    /// worked out from its percentage when the step starts.
    ///
    /// New calibration points never move a running belt by themselves: the
    /// deck keeps its byte until the next speed change or step (`CurveHold`).
    pub fn sync_config(&mut self, config: &persistence::AppConfig) {
        self.hold_deck_speed_for(&config.calibration_points);
        self.calibration_points = config.calibration_points.clone();
        self.set_treadmill_limits(config);
        self.body_mass_kg = config
            .body_mass_kg
            .clamp(persistence::MIN_BODY_MASS_KG, persistence::MAX_BODY_MASS_KG);
        self.focus_stability_enabled = config.focus_stability_enabled;
        self.neural_floor_pct = crate::neural::clamp_floor_pct(config.neural_floor_pct);
        self.neural_sensitivity = config.neural_sensitivity;

        self.sorted_points = sorted_by_hw_speed(&self.calibration_points);
        self.stride_points = stride_curve(&self.calibration_points, &self.sorted_points);
        self.rebuild_lookup_table();
    }

    /// Take the treadmill limits of `config` (System -> Treadmill, kept per
    /// treadmill, #578): its speed range, top incline level and incline scale.
    pub fn set_treadmill_limits(&mut self, config: &persistence::AppConfig) {
        self.min_speed = config.min_speed;
        self.max_speed = config.max_speed;
        self.max_incline = config.max_incline;
        self.tilt_multiplier = config.tilt_multiplier;
        self.incline_offset = config.incline_offset;
    }

    /// Use `points` for every speed and distance from here on, as a settings
    /// sync does for the points it carries. The caller saves them.
    pub fn set_calibration_points(&mut self, points: Vec<CalibrationPoint>) {
        self.hold_deck_speed_for(&points);
        self.calibration_points = points;
        self.sorted_points = sorted_by_hw_speed(&self.calibration_points);
        self.stride_points = stride_curve(&self.calibration_points, &self.sorted_points);
        self.rebuild_lookup_table();
    }

    /// Before `points` replace the current ones: a running belt keeps the byte
    /// the current curve sends for its target. A hold already in place for the
    /// same target stays, so a second change in a row keeps the first byte.
    fn hold_deck_speed_for(&mut self, points: &[CalibrationPoint]) {
        if points == self.calibration_points.as_slice() {
            return;
        }
        if !self.may_drive() || self.last_status != MachineStatus::Running {
            self.curve_hold = None;
            return;
        }
        let key = self.curve_hold_key();
        if self.curve_hold.is_some_and(|h| h.key == key) {
            return;
        }
        let (speed, _, source) = self.resolve_target();
        if source == TargetSource::Unset || speed < STILL_KMH {
            self.curve_hold = None;
            return;
        }
        let byte = self.speed_byte(speed);
        self.curve_hold = Some(CurveHold { key, byte });
        log::info!(
            "Calibration changed on a running belt: deck kept at byte {byte} until the next speed change"
        );
    }

    fn curve_hold_key(&self) -> CurveHoldKey {
        CurveHoldKey {
            speed_bits: self.resolve_eased().0.to_bits(),
            hand_epoch: self.speed_hand_epoch,
            step: self
                .program
                .as_ref()
                .filter(|r| r.phase == ProgramPhase::Walking)
                .map(|r| (r.step_index, r.cycle)),
        }
    }

    /// The byte a running belt keeps after a calibration change, while its
    /// target is the one the byte was kept for (`CurveHold`).
    pub fn held_speed_byte(&self) -> Option<u8> {
        self.curve_hold
            .filter(|h| {
                self.last_status == MachineStatus::Running && h.key == self.curve_hold_key()
            })
            .map(|h| h.byte)
    }

    /// Drop a hold whose target changed or whose belt left Running: the new
    /// curve applies from here on.
    fn release_stale_curve_hold(&mut self) {
        if self.curve_hold.is_some() && self.held_speed_byte().is_none() {
            self.curve_hold = None;
            log::info!("Speed changed: the new calibration applies");
        }
    }

    /// Every field `sync_config` sets, for tests that compare two states.
    #[cfg(any(test, feature = "test-support"))]
    pub fn config_fingerprint(&self) -> String {
        format!(
            "{:?}",
            (
                (&self.calibration_points, &self.sorted_points),
                &self.stride_points,
                &self.hw_to_physical_lookup,
                (self.min_speed, self.max_speed, self.max_incline),
                (self.tilt_multiplier, self.incline_offset),
                self.body_mass_kg,
                (
                    self.focus_stability_enabled,
                    self.neural_floor_pct,
                    self.neural_sensitivity,
                ),
            )
        )
    }

    fn rebuild_lookup_table(&mut self) {
        // A little headroom past the top speed.
        let len = (self.max_speed * 10.0).round() as usize + 20;
        self.hw_to_physical_lookup = (0..len)
            .map(|i| self.calculate_physical_speed_uncached(i as f32 / 10.0))
            .collect();
        log::debug!(
            "Speed lookup table rebuilt (0 to {:.1} km/h)",
            self.max_speed
        );
    }

    fn calculate_physical_speed_uncached(&self, hw_speed: f32) -> f32 {
        hw_to_physical(&self.sorted_points, hw_speed)
    }

    /// The slowest calibrated km/h the belt runs at: `min_speed` is the deck's
    /// own floor in hardware units, so every physical speed is bounded by this.
    pub fn min_physical_speed(&self) -> f32 {
        self.to_physical_speed(self.floor_hw_speed())
    }

    /// Calibrated km/h for a hardware speed.
    pub fn to_physical_speed(&self, hw_speed: f32) -> f32 {
        let idx = (hw_speed * 10.0).round() as usize;
        match self.hw_to_physical_lookup.get(idx) {
            Some(v) => *v,
            None => self.calculate_physical_speed_uncached(hw_speed),
        }
    }

    /// Stride length (cm) at a physical speed, from the calibration points.
    pub fn calculate_stride_length(&self, physical_speed: f32) -> f32 {
        if self.stride_points.is_empty() {
            return DEFAULT_STRIDE_CM;
        }
        interpolate(&self.stride_points, |p| p.0, |p| p.1, physical_speed)
            .map_or(DEFAULT_STRIDE_CM, |cm| {
                cm.clamp(calibration::MIN_STRIDE_CM, calibration::MAX_STRIDE_CM)
            })
    }

    /// Calibrated metres per uncalibrated metre: from the resumed session's own
    /// totals when it has them, else from the calibration curve at the current
    /// (or a typical walking) speed.
    fn distance_calibration_ratio(&self, resumed: Option<&Session>) -> f64 {
        if let Some(s) = resumed {
            if s.distance_meters > 0.0 && s.raw_distance_meters > 0.0 {
                return s.distance_meters / s.raw_distance_meters;
            }
        }
        let hw = if self.hardware_speed > 0.1 {
            self.hardware_speed
        } else {
            3.0
        };
        let ratio = (self.to_physical_speed(hw) / hw) as f64;
        if ratio.is_finite() && ratio > 0.0 {
            ratio
        } else {
            1.0
        }
    }

    /// Calibrated incline percent for a hardware level.
    pub fn incline_pct(&self, level: u8) -> f32 {
        level as f32 * self.tilt_multiplier + self.incline_offset
    }

    // -----------------------------------------------------------------------
    // Session recording
    // -----------------------------------------------------------------------

    pub fn start_session(&mut self, session_id: i64) {
        let now = self.now();
        // A cut was for the walk before.
        self.session_cut = None;
        self.session = SessionState {
            active_session_id: Some(session_id),
            last_physics_update: Some(now),
            last_sample_time: Some(now),
            // Only what the deck counts from here on belongs to this session.
            hardware_time_offset: Some(self.hardware_time),
            last_db_flush: self.session.last_db_flush,
            // A counter already live on this connection, or on an earlier
            // one of this treadmill, counts from the walk's first step.
            deck_counted: self.footfall.live() || self.deck_steps_known_live.get(),
            deck_on_trust: !self.footfall.live() && self.deck_steps_known_live.get(),
            ..SessionState::default()
        };
        log::info!(
            "Physical session started: ID {} (Offset: {})",
            session_id,
            self.hardware_time
        );
    }

    pub fn stop_session(&mut self) {
        log::info!(
            "Physical session stopped: ID {:?}",
            self.session.active_session_id
        );
        self.session.active_session_id = None;
        // The walk's steady stretches, for DECK_GAIT to learn from once the
        // belt is still (`calibration::learn_after_walk`).
        let walk = self.session.stride_tally.take();
        if !walk.is_empty() {
            self.stride_walk = Some(walk);
        }
        // Without intents the engine has nothing to start the belt again with.
        self.manual_intent = None;
        self.program_intent = None;
    }

    pub fn should_start_session(&self) -> bool {
        self.session_opening.is_none() && self.session_wanted()
    }

    /// The belt moves with no session open: a walk wants one.
    fn session_wanted(&self) -> bool {
        self.session.active_session_id.is_none() && self.last_status.is_moving()
    }

    /// Take the session opening for a row written outside the belt lock; no
    /// other path opens a session until `finish_session_open` (or a new
    /// connection) gives it back.
    pub fn claim_session_open(&mut self) -> u64 {
        self.session_open_seq += 1;
        self.session_opening = Some(self.session_open_seq);
        self.session_open_seq
    }

    /// Give the opening back (also when writing the row failed). False when
    /// `ticket` is no longer the current one (a new connection came in while
    /// the row was written).
    pub fn release_session_open(&mut self, ticket: u64) -> bool {
        if self.session_opening != Some(ticket) {
            return false;
        }
        self.session_opening = None;
        true
    }

    /// The row a moving belt asked for is written: start the session on it
    /// if the belt still wants one. False when the row is not used (the belt
    /// stopped meanwhile, or the connection changed), so the caller drops it.
    pub fn finish_session_open(&mut self, ticket: u64, session_id: i64) -> bool {
        if !self.release_session_open(ticket) || !self.session_wanted() {
            return false;
        }
        self.start_session(session_id);
        true
    }

    /// How long the belt has been paused (the STASIS clock); `None` unless
    /// the deck's last known status is Paused.
    pub fn paused_for(&self) -> Option<Duration> {
        if self.last_status != MachineStatus::Paused {
            return None;
        }
        self.paused_since
            .map(|since| self.now().saturating_duration_since(since))
    }

    pub fn should_stop_session(&self) -> bool {
        self.session.active_session_id.is_some() && self.last_status == MachineStatus::Stopped
    }

    /// Take the status of a decoded frame. A byte we don't know (5, error, and
    /// 7, study, are documented but never seen) changes nothing: the last
    /// known status stands, so a session neither ends nor begins on it, and
    /// `control_packet` sends nothing automatic while it lasts. Each new
    /// unknown byte is logged once.
    pub fn take_status(&mut self, t: &protocol::Telemetry) {
        if t.status_known {
            self.last_status = t.status;
            if t.status == MachineStatus::Paused {
                // From the first frame of the pause, session or not, so the
                // STASIS clock and the long-pause save both count from it.
                if self.paused_since.is_none() {
                    self.paused_since = Some(self.now());
                }
            } else {
                self.hand_epoch_before_pause = self.speed_hand_epoch;
                self.paused_since = None;
            }
            self.unknown_status_code = None;
            self.deck_standby = t.status_code == protocol::STATUS_STANDBY;
            return;
        }
        self.unknown_status_code = Some(t.status_code);
        if !self.unknown_status_logged.contains(&t.status_code) {
            self.unknown_status_logged.push(t.status_code);
            log::warn!(
                "Unknown deck status byte {}: keeping {:?} until a known one",
                t.status_code,
                self.last_status
            );
        }
    }

    /// Whether a sample is due (at most one per `SAMPLE_EVERY`); marks it taken.
    pub fn should_record_sample(&mut self) -> bool {
        if self.session.active_session_id.is_none() {
            return false;
        }
        let now = self.now();
        let due = self
            .session
            .last_sample_time
            .is_none_or(|last| now.duration_since(last) >= SAMPLE_EVERY);
        if due {
            self.session.last_sample_time = Some(now);
        }
        due
    }

    /// (avg speed, raw avg speed, avg incline %) for the open session. Speeds
    /// are distance over the deck's session time, which holds while paused, so
    /// they match how merged walks and Strava uploads compute them. Incline is
    /// weighted by time spent moving.
    pub fn session_averages(&self) -> (f32, f32, f32) {
        let s = &self.session;
        let secs = s.duration_seconds.max(0) as f64;
        let per_hour = |m: f64| {
            if secs > 0.0 {
                (m / secs * 3.6) as f32
            } else {
                0.0
            }
        };
        let incline = if s.moving_seconds > 0.0 {
            (s.incline_pct_seconds / s.moving_seconds) as f32
        } else {
            0.0
        };
        (
            per_hour(s.distance_meters),
            per_hour(s.raw_distance_meters),
            incline,
        )
    }

    /// Advance the live session totals to now.
    pub fn update_physics(&mut self) {
        let now = self.now();

        // Duration mirrors the deck's own workout timer: it holds on pause,
        // resets on stop, and is already running when we connect mid-walk. A
        // stopped deck reads 0; the last non-zero value is what gets saved.
        if self.session.active_session_id.is_some() && self.hardware_time > 0 {
            self.session.duration_seconds = self.hardware_time as i64;
        }

        if let Some(last) = self.session.last_physics_update {
            let dt = now.duration_since(last).as_secs_f64();
            if dt > 0.0 && dt < MAX_PHYSICS_STEP_S {
                self.integrate(dt);
            }
        }
        self.session.last_physics_update = Some(now);
    }

    /// Add `dt` seconds at the current belt speed and incline.
    fn integrate(&mut self, dt: f64) {
        let p_speed = self.to_physical_speed(self.hardware_speed);
        let moving = self.last_status.is_moving() && p_speed > STILL_KMH;
        if !moving {
            return;
        }
        let stride_cm = self.calculate_stride_length(p_speed);
        let dist_m = (p_speed as f64 / 3.6) * dt;
        let steps = if stride_cm > 0.0 {
            (dist_m * 100.0) / stride_cm as f64
        } else {
            0.0
        };
        let grade_pct = self.incline_pct(self.hardware_incline);

        let s = &mut self.session;
        s.distance_meters += dist_m;
        s.raw_distance_meters += (self.hardware_speed as f64 / 3.6) * dt;
        s.moving_seconds += dt;
        s.incline_pct_seconds += grade_pct as f64 * dt;
        s.climb_m += crate::climb::rise_m(dist_m, grade_pct as f64);
        s.estimated_steps += steps;
        if !s.deck_counted {
            s.steps += steps;
        }
        if !s.deck_counted || s.deck_on_trust {
            s.uncounted_estimate += steps;
        }
        s.calories += walking_kcal(
            p_speed as f64,
            grade_pct as f64,
            self.body_mass_kg as f64,
            dt,
        ) as f32;
    }

    /// One status frame's step count: feed the footfall tracker and add what
    /// it found to the open walk. The walk's deck count is the sum of the
    /// counter's increases; its recorded steps drop the doubles. Returns the
    /// frame's footfalls, for whatever reacts to a new step.
    ///
    /// Until the counter is live the recorded steps are the estimate. When
    /// it goes live the estimate added so far in this walk is swapped for
    /// what the deck counted over the same stretch.
    ///
    /// On a treadmill whose counter proved live before, the walk counts the
    /// deck's steps from the start, on trust. A trusted counter that stays
    /// still for `KNOWN_LIVE_FROZEN` of running belt before it goes live is
    /// forgotten, and the walk swaps back to the estimate and goes on as on
    /// a deck never seen counting.
    pub fn take_footfalls(&mut self, t: &protocol::Telemetry) -> crate::footfall::Footfalls {
        let running = t.status_known && t.status == MachineStatus::Running;
        let found = self.footfall.on_frame(self.now(), t.steps, running);
        // The footfall safety stop arms on this frame's steps.
        self.footfall_stop_frame(t, &found);
        let live = self.footfall.live();
        let not_counting =
            !live && self.footfall.frozen_running() >= crate::footfall::KNOWN_LIVE_FROZEN;
        if live {
            self.deck_steps_known_live.set(true);
        } else if not_counting && self.deck_steps_known_live.get() {
            log::info!("Step counter still while the belt ran: no longer taken as live");
            self.deck_steps_known_live.set(false);
        }
        // DECK_GAIT counts only steps the too-close rule could judge: at a
        // slower poll a frame is longer than DOUBLE_STEP_GAP and its doubles
        // read as steps (`learned::FAST_POLL`).
        let judged = self.poll_every <= crate::calibration::FAST_POLL;
        let last_step_seen = self.footfall.last_step_seen_at();
        let s = &mut self.session;
        if s.active_session_id.is_none() {
            return found;
        }
        s.stride_tally.on_frame(
            found.at,
            crate::calibration::speed_byte(t.speed_kmh),
            t.incline,
            running && live && judged,
            last_step_seen,
            found.steps,
        );
        s.raw_steps += found.raw as f64;
        if s.deck_counted {
            s.steps += found.steps as f64;
            if s.deck_on_trust {
                s.uncounted_deck_steps += found.steps as f64;
                if live {
                    s.deck_on_trust = false;
                    s.uncounted_estimate = 0.0;
                    s.uncounted_deck_steps = 0.0;
                } else if not_counting {
                    // Back to the estimate; the tallies stay for the swap
                    // should the counter still go live in this walk.
                    s.steps = (s.steps - s.uncounted_deck_steps + s.uncounted_estimate).max(0.0);
                    s.deck_on_trust = false;
                    s.deck_counted = false;
                }
            }
        } else {
            s.uncounted_deck_steps += found.steps as f64;
            if live {
                s.steps = (s.steps - s.uncounted_estimate + s.uncounted_deck_steps).max(0.0);
                s.uncounted_estimate = 0.0;
                s.uncounted_deck_steps = 0.0;
                s.deck_counted = true;
            }
        }
        found
    }

    /// Steps a minute from the deck's footfall sensor, whole: none unless the
    /// counter is live and the belt is running (`FootfallTracker::cadence_spm`
    /// has the window and the rest). Never worked out from speed and stride.
    pub fn deck_cadence_spm(&self) -> Option<u16> {
        if self.last_status != MachineStatus::Running {
            return None;
        }
        self.footfall
            .cadence_spm(self.now())
            .map(|spm| spm.round().clamp(0.0, u16::MAX as f32) as u16)
    }

    /// The open session's totals as a row for `db_update_session`.
    pub fn session_record(&self, session_id: i64) -> Session {
        let (avg_speed, raw_avg_speed, avg_incline) = self.session_averages();
        Session {
            id: Some(session_id),
            // Not written by an update.
            start_time: 0,
            end_time: 0,
            duration_seconds: self.session.duration_seconds,
            distance_meters: self.session.distance_meters,
            raw_distance_meters: self.session.raw_distance_meters,
            calories: self.session.calories,
            steps: self.session.steps,
            raw_steps: self.session.raw_steps,
            estimated_steps: self.session.estimated_steps,
            avg_speed,
            raw_avg_speed,
            avg_incline,
            strava_id: None,
            neural_heat: 0.0,
            neural_ticks: 0,
            last_hardware_time: self.hardware_time as i64,
            hardware_time_offset: self.session.hardware_time_offset.unwrap_or(0) as i64,
            avg_heart_rate: self.session.heart_rate.avg(),
            max_heart_rate: self.session.heart_rate.max,
            program_name: self.session.program_name.clone(),
            program_runs: self.session.program_runs.clone(),
            climb_m: self.session.climb_m,
            avg_cadence: self.session.cadence.avg(),
            backed_up: false,
            from_device: None,
        }
    }

    /// Decide, on the first telemetry after a connect, whether the deck's current
    /// workout continues a saved session (resume) or is fresh. Runs once per
    /// connection. Distance and steps depend on calibration and never match the
    /// deck exactly, so the deck's timer decides: a running timer means a
    /// workout is under way, so the latest session is resumed if it can be the
    /// same walk (see [`resumable`]), or a new one opened, and its totals are
    /// synced to what the deck reports. An idle deck (timer about 0) leaves the
    /// new session to `should_start_session` once walking starts.
    ///
    /// This is the half under the belt lock: a ticket when the database must
    /// be asked (`connect_session_row`, without the lock), then
    /// `finish_session_on_connect` with its answer.
    pub fn begin_session_on_connect(&mut self, deck_time: u16) -> Option<u64> {
        if self.session_evaluated_on_connect {
            return None;
        }
        self.session_evaluated_on_connect = true;

        // A reconnect that kept the session (or one already opening): nothing
        // to decide.
        if self.session.active_session_id.is_some() || self.session_opening.is_some() {
            return None;
        }
        if deck_time <= RESUME_MARGIN_S {
            log::info!(
                "Connect: deck idle (t={}s) — fresh session pending.",
                deck_time
            );
            return None;
        }
        Some(self.claim_session_open())
    }

    /// Take the connect decision's row (`connect_session_row`) and sync the
    /// session to the deck's totals from the frame that asked for it. Returns
    /// the id of a row it created but could not use (a new connection came in
    /// meanwhile), for the caller to drop.
    pub fn finish_session_on_connect(
        &mut self,
        ticket: u64,
        row: Result<ConnectRow, String>,
        deck: ConnectTotals,
    ) -> Option<i64> {
        let current = self.release_session_open(ticket);
        let row = match row {
            Ok(row) => row,
            Err(e) => {
                log::error!("Connect: failed to create session: {}", e);
                return None;
            }
        };
        if !current || self.session.active_session_id.is_some() {
            return row.created.then_some(row.id);
        }
        let sid = row.id;
        let latest = row.latest.clone();

        let now = self.now();
        // The deck reports uncalibrated distance; scale it like live distance.
        let distance_meters = deck.distance_m * self.distance_calibration_ratio(latest.as_ref());
        // Carry the resumed session's incline average forward instead of
        // restarting it from whatever is walked after the reconnect.
        let resumed = latest.filter(|s| s.id == Some(sid));
        // The heart rate so far, read once here; every later flush adds on.
        let (heart_rate, cadence) = if resumed.is_some() {
            (row.heart_rate, row.cadence)
        } else {
            Default::default()
        };
        let prior_secs = resumed
            .as_ref()
            .map_or(0.0, |s| s.duration_seconds.max(0) as f64);
        // Steps: a resumed walk carries on from its saved counts, never from
        // the deck's running total, which resets mid-walk and holds the
        // doubles. A walk first met already running has only the deck's
        // total to go on (or the estimate, on a deck that counts nothing).
        let (steps, raw_steps, estimated_steps) = match resumed.as_ref() {
            Some(r) => (r.steps, r.raw_steps, r.estimated_steps),
            None => {
                let stride_cm =
                    self.calculate_stride_length(self.to_physical_speed(self.hardware_speed));
                let estimate = if stride_cm > 0.0 {
                    distance_meters * 100.0 / stride_cm as f64
                } else {
                    0.0
                };
                let counted = if deck.steps > 0.0 {
                    deck.steps
                } else {
                    estimate
                };
                (counted, deck.steps, estimate)
            }
        };
        // A saved deck count means the walk was counted by the deck. A
        // treadmill whose counter proved live before is trusted until this
        // connection proves it.
        let saved_counted = resumed.as_ref().is_some_and(|r| r.raw_steps > 0.0);
        let known = self.deck_steps_known_live.get();
        let deck_counted = self.footfall.live() || saved_counted || known;
        let deck_on_trust = !self.footfall.live() && !saved_counted && known;
        let s = &mut self.session;
        s.active_session_id = Some(sid);
        s.duration_seconds = deck.time_s as i64;
        s.distance_meters = distance_meters;
        s.steps = steps;
        s.raw_steps = raw_steps;
        s.estimated_steps = estimated_steps;
        s.deck_counted = deck_counted;
        s.deck_on_trust = deck_on_trust;
        s.uncounted_deck_steps = 0.0;
        s.uncounted_estimate = 0.0;
        s.calories = deck.calories;
        s.raw_distance_meters = deck.distance_m;
        s.moving_seconds = prior_secs;
        s.incline_pct_seconds = resumed.as_ref().map_or(0.0, |r| r.avg_incline as f64) * prior_secs;
        // ALTITUDE_GAIN carries on from the saved walk.
        s.climb_m = resumed.as_ref().map_or(0.0, |r| r.climb_m.max(0.0));
        // A program run before the reconnect stays the walk's.
        s.program_runs = resumed
            .as_ref()
            .map(|r| r.program_runs.clone())
            .unwrap_or_default();
        s.program_name = resumed.and_then(|r| r.program_name);
        s.heart_rate = heart_rate;
        s.cadence = cadence;
        s.last_physics_update = Some(now);
        s.last_sample_time = Some(now);
        // Write the synced totals promptly.
        s.last_db_flush = None;
        None
    }

    // -----------------------------------------------------------------------
    // Intents and actions
    // -----------------------------------------------------------------------

    /// Set the manual speed and/or incline. `by_hand`: the user chose this
    /// speed, so Neural flow takes it as the new base (quiet mode on a call
    /// passes false). While a program walks, this edits its live step target.
    pub fn set_intent(&mut self, speed: Option<f32>, incline: Option<u8>, by_hand: bool) {
        if by_hand && speed.is_some() {
            self.note_hand_speed(self.now());
        }
        if self.adjust_program_target(speed, incline) {
            return;
        }
        let mut current = self.manual_intent.unwrap_or(ControlIntent {
            speed: 0.0,
            incline: 0,
        });
        if let Some(s) = speed {
            current.speed = s;
        }
        if let Some(i) = incline {
            current.incline = i;
        }
        self.manual_intent = Some(current);
        self.last_manual_interaction = self.now();
    }

    pub fn trigger_action(&mut self, action: DeckAction) {
        let now = self.now();
        log::info!("TRIGGER ACTION: {}", action);
        match action {
            DeckAction::SpeedUp => self.nudge_manual_speed(1),
            DeckAction::SpeedDown => self.nudge_manual_speed(-1),
            DeckAction::InclineUp => self.nudge_incline(true, now),
            DeckAction::InclineDown => self.nudge_incline(false, now),
            DeckAction::Start => self.start_or_go(now),
            DeckAction::Pause => self.do_pause(),
            DeckAction::ToggleStart => {
                if self.last_status.is_moving() {
                    self.do_pause();
                } else if self.program_resting() {
                    // The main start control during a rest ends it: the next
                    // cycle starts at its first step's speed, as SKIP REST does.
                    log::info!("Engage during a program's rest: starting the next cycle");
                    if let Err(e) = self.skip_program(now) {
                        log::warn!("Engage during a rest: {}", e);
                    }
                } else {
                    self.start_or_go(now);
                }
            }
            // STOP may ease the belt down first (easy_stop.rs).
            DeckAction::Stop => self.stop_pressed(now),
        }
    }

    /// Whether a held + or − may step again (HOLD_JACK, #676): only while the
    /// deck reports the belt running, with no stop, pause or eased stop on its
    /// way and no program paused or waiting for GO. So on a still, starting,
    /// paused or stopping belt a hold does what its first press did and no
    /// more, and a repeat never crosses a program's wait for GO.
    pub fn held_press_may_repeat(&self) -> bool {
        self.last_status == MachineStatus::Running
            && !self.stop_requested
            && !self.easing_down()
            && !matches!(self.pending_control, Some(Control::Pause | Control::Stop))
            && !self
                .program
                .as_ref()
                .is_some_and(|r| r.paused || r.wait.is_some())
    }

    /// One repeat of a held speed or incline press (HOLD_JACK, #676): the
    /// same step as the press, taken only while `held_press_may_repeat`.
    /// Only the four steps repeat; anything else is never taken. Unlike a
    /// press it never ends a safety stop in flight (`user_took_over`): the
    /// hold began before the stop, so it is no answer to it. Returns whether
    /// the step was taken.
    pub fn trigger_held_repeat(&mut self, action: DeckAction) -> bool {
        let step = matches!(
            action,
            DeckAction::SpeedUp
                | DeckAction::SpeedDown
                | DeckAction::InclineUp
                | DeckAction::InclineDown
        );
        if !step || !self.held_press_may_repeat() {
            log::info!(
                "Held press repeat {} not taken (status {:?})",
                action,
                self.last_status
            );
            return false;
        }
        self.trigger_action(action);
        true
    }

    /// Nudge the manual speed by one hardware unit in `dir` (+1 or -1).
    ///
    /// The intent is physical km/h, but the deck only acts on the hardware
    /// byte, and the engine only sends when that byte changes. With a
    /// calibration scale below 1, a 0.1 km/h step can round to the same byte
    /// and do nothing; stepping the byte itself guarantees every press reaches
    /// the deck. The byte's km/h comes from the curve the transmit path
    /// inverts exactly, so the stored intent is sent as that byte and the next
    /// press steps on from it.
    fn nudge_manual_speed(&mut self, dir: i32) {
        // After a program ended on a still belt the target shown is the speed
        // Engage will use: a nudge steps from that, as a speed set by hand.
        // Otherwise it steps from what the deck runs (`nudge_base`).
        let (cur, deck_byte) = match self.engage_preview() {
            Some(preview) => (preview, None),
            None => self.nudge_base(),
        };
        let hw_byte = |phys: f32| self.speed_byte(phys);
        // A belt kept at its byte after a calibration change steps from that
        // byte, the one it runs (`CurveHold`).
        let cur_byte = deck_byte
            .or_else(|| self.held_speed_byte())
            .unwrap_or_else(|| hw_byte(cur.speed)) as i32;
        let max_byte = (self.top_hw_speed() * 10.0).round() as i32;
        // Down from a running speed stops at the slowest speed sent: the Min
        // speed setting, or the deck's floor once DECK_PROFILE knows it. A
        // byte below it would only be raised back to it when sent, so the
        // next up press would do nothing.
        let floor = ((self.floor_hw_speed() * 10.0).round() as i32).min(max_byte);
        // A moving belt never goes below the floor on a press, whatever the
        // intent says: a byte under it (stored while the belt was still, say)
        // runs as the floor, so the press steps from the byte the deck runs,
        // and only Pause or Stop take the belt to 0 (#177).
        let raised = self.last_status.is_moving() && cur_byte < floor;
        let cur_byte = if raised {
            let running = ((self.hardware_speed * 10.0).round() as i32).clamp(floor, max_byte);
            log::info!(
                "Speed press on a moving belt from deck byte {cur_byte}, below the floor {floor}: steps from byte {running}"
            );
            running
        } else {
            cur_byte
        };
        let min_byte = if cur_byte >= floor { floor } else { 0 };
        // Up from under the floor on a still belt goes straight to the floor:
        // every byte under it is sent as the floor, so stepping through them
        // made the first presses do nothing (#176). The press may start the
        // belt, as any speed set by hand does.
        let mut target_byte = if cur_byte < floor && dir > 0 {
            floor
        } else {
            (cur_byte + dir).clamp(min_byte, max_byte)
        };
        // Two bytes with exactly the same km/h both send as the lower one, and
        // DECK_PROFILE may know the deck skips a byte: step past either so the
        // press still moves the deck.
        while target_byte > min_byte
            && target_byte < max_byte
            && target_byte != cur_byte
            && (hw_byte(self.physical_for_byte(target_byte as u8, cur.incline)) as i32
                != target_byte
                || self.deck_profile.skips(target_byte as u8))
        {
            target_byte += dir;
        }

        // A press at the top speed still takes the deck's own setting, and a
        // press held at the floor stores the floor in place of the byte under it.
        if target_byte != cur_byte || deck_byte.is_some() || raised {
            let phys = self.physical_for_byte(target_byte as u8, cur.incline);
            self.store_editable_intent(ControlIntent {
                speed: phys,
                incline: cur.incline,
            });
            self.note_hand_speed(self.now());
        }
        log::info!(
            "Speed press {}: deck byte {} -> {} (status {:?})",
            if dir > 0 { "up" } else { "down" },
            cur_byte,
            target_byte,
            self.last_status
        );
        self.stamp_manual_interaction(self.now());
    }

    /// The physical speed of a hardware `byte`, which the transmit path
    /// (`calculate_hardware_bytes`, its exact inverse) turns back into that
    /// byte. The incline doesn't change the speed curve.
    pub fn physical_for_byte(&self, byte: u8, _incline: u8) -> f32 {
        self.to_physical_speed(byte as f32 / 10.0).max(0.0)
    }

    fn nudge_incline(&mut self, up: bool, now: Instant) {
        let (mut cur, _) = self.nudge_base();
        let top = self.top_incline_level();
        let mut level = cur.incline.min(top);
        // Step past levels the deck is known to skip, so the press moves it.
        loop {
            let next = if up {
                level.saturating_add(1).min(top)
            } else {
                level.saturating_sub(1)
            };
            if next == level {
                break;
            }
            level = next;
            if !self.deck_profile.skips_level(level) {
                break;
            }
        }
        cur.incline = level;
        self.store_editable_intent(cur);
        self.stamp_manual_interaction(now);
    }

    /// What a speed or incline press steps from: the editable intent, with
    /// the speed and incline the deck set by itself (its remote or buttons)
    /// since the app last sent a target in place of the intent's stale ones.
    /// The press then steps from what the deck runs, and doesn't put the
    /// other value back to the one from before the remote. Takes the deck's
    /// settings, since the press stores them in the intent; also returns the
    /// deck's speed byte when the speed came from the deck.
    fn nudge_base(&mut self) -> (ControlIntent, Option<u8>) {
        let mut cur = self.editable_intent();
        let speed = self.deck_set_speed.take();
        let incline = self.deck_set_incline.take();
        if let Some(byte) = speed {
            cur.speed = self.physical_for_byte(byte, cur.incline);
        }
        if let Some(level) = incline {
            cur.incline = level.min(self.max_incline);
        }
        if speed.is_some() || incline.is_some() {
            self.resend_target = true;
            log::info!(
                "Press steps from the deck's own setting: {:.2} km/h, incline {}",
                cur.speed,
                cur.incline
            );
        }
        (cur, speed)
    }

    /// The intent manual nudges act on: the live step target while a program
    /// is walking, otherwise the manual intent.
    fn editable_intent(&self) -> ControlIntent {
        match &self.program {
            Some(r) if r.phase == ProgramPhase::Walking => r.target,
            _ => self.manual_intent.unwrap_or(ControlIntent {
                speed: 0.0,
                incline: 0,
            }),
        }
    }

    fn store_editable_intent(&mut self, intent: ControlIntent) {
        if !self.adjust_program_target(Some(intent.speed), Some(intent.incline)) {
            self.manual_intent = Some(intent);
        }
    }

    /// Manual input resets the manual lockout, except while a program is
    /// walking: then it edited the program target and must not mask it.
    fn stamp_manual_interaction(&mut self, now: Instant) {
        if !self.program_walking() {
            self.last_manual_interaction = now;
        }
    }

    /// Pause the belt. The deck holds its clock, so a later start resumes the
    /// same session.
    fn do_pause(&mut self) {
        self.pending_control = Some(Control::Pause);
    }

    /// Engage (or the start shortcut). On a paused program (one waiting for GO
    /// included) it is the program's GO, so the belt starts at the step's speed
    /// and the program doesn't pause it again a moment later.
    fn start_or_go(&mut self, now: Instant) {
        if self.program_walking() && self.program.as_ref().is_some_and(|r| r.paused) {
            if let Err(e) = self.resume_program(now) {
                log::warn!("Engage on a paused program: {}", e);
            }
            return;
        }
        self.do_start(now);
    }

    /// Start or resume: prime the handshake, at no less than the belt's floor
    /// (`min_physical_speed`) so the belt actually moves.
    /// After a program ended on a still belt, it starts at the speed from
    /// before the program (`engage_speed`), at the incline shown.
    fn do_start(&mut self, now: Instant) {
        if !self.arm_start_watch(now) {
            return;
        }
        let current = self.manual_intent.unwrap_or(ControlIntent {
            speed: 0.0,
            incline: 0,
        });
        let engage = self.engage_speed.take();
        let floor = self.min_physical_speed();
        if current.speed < floor {
            self.manual_intent = Some(ControlIntent {
                speed: engage.unwrap_or(floor).max(floor),
                incline: current.incline,
            });
        }
        self.handshake_step = HandshakeStep::Priming;
        self.last_manual_interaction = now;
    }

    /// The speed the next Engage will start the still belt at, when it is the
    /// speed a program left for it (`engage_speed`, see `do_start`), with the
    /// incline the manual intent holds (the one Engage uses). For display (the
    /// snapshot's target) and for a speed nudge to step from; the engine never
    /// acts on it.
    pub fn engage_preview(&self) -> Option<ControlIntent> {
        if self.program_walking() || self.last_status.is_moving() {
            return None;
        }
        let current = self.manual_intent.unwrap_or(ControlIntent {
            speed: 0.0,
            incline: 0,
        });
        let floor = self.min_physical_speed();
        if current.speed >= floor {
            return None;
        }
        self.engage_speed.map(|speed| ControlIntent {
            speed: speed.max(floor),
            incline: current.incline,
        })
    }

    /// The speed Engage starts a still belt at, as `do_start` sets it: the
    /// manual intent, or below the floor the speed a program left for it
    /// (`engage_speed`), else the floor. For display (ENGAGE's plain line);
    /// the engine never acts on it.
    pub fn engage_start_speed(&self) -> f32 {
        let current = self.manual_intent.map_or(0.0, |i| i.speed);
        let floor = self.min_physical_speed();
        if current < floor {
            self.engage_speed.unwrap_or(floor).max(floor)
        } else {
            current
        }
    }

    /// Stop the deck and clear every intent, so nothing restarts it. The session
    /// is saved by `manage_session_lifecycle` once the deck reports Stopped.
    pub fn do_stop(&mut self, now: Instant) {
        self.pending_control = Some(Control::Stop);
        self.stop_requested = true;
        self.manual_intent = None;
        self.program_intent = None;
        // Stop means stop: end any program without restoring.
        self.program = None;
        self.engage_speed = None;
        self.handshake_step = HandshakeStep::Idle;
        self.last_manual_interaction = now;
        self.start_requested_at = None;
        self.start_blocked = false;
        log::info!("STOP requested (manual).");
    }

    /// The stop a safety rule makes by itself: the footfall stop
    /// (`footfall_stop.rs`), Lights out, and walk-away (#463).
    /// The deck's Stop at once, never eased by Easy stop; any program ends as
    /// END ends it and every intent clears (`do_stop`); the stop repeats while
    /// in flight (`STOP_REISSUE_INTERVAL`), past `STOP_TIMEOUT` for as long as
    /// the deck reports the belt running (`stop_ignored` once it passed); and
    /// nothing starts or resumes the belt afterwards until the user asks
    /// (`hold_auto_start`). The walk is saved by `manage_session_lifecycle`
    /// once the deck reports Stopped. It never sends anything but the Stop.
    pub fn safety_stop(&mut self, now: Instant) {
        self.stop_now(now);
        self.safety_stop_in_flight = true;
        self.hold_auto_start = true;
    }

    /// A user press that drives the belt (`snapshot::commands::takes_the_belt`,
    /// and the Alt shortcuts other than stop): a safety stop still in flight
    /// ends, so a deck that ignored it and obeys later can't stop the belt
    /// under a walker who chose to carry on (#480). The press itself then does
    /// what it does, `hold_auto_start` included; nothing here sends anything.
    /// END and DUMP are not takeovers: they bring their own stop.
    pub fn user_took_over(&mut self) {
        if !(self.stop_requested && self.safety_stop_in_flight) {
            return;
        }
        log::info!(
            "Safety stop ended by a press{}",
            if self.stop_ignored {
                " (the deck had ignored it)"
            } else {
                ""
            }
        );
        self.end_stop_in_flight();
        if self.pending_control == Some(Control::Stop) {
            self.pending_control = None;
        }
        self.footfall_stop_taken_over();
    }

    /// The stop in flight is over (the belt at rest, given up, or the link
    /// gone).
    fn end_stop_in_flight(&mut self) {
        self.stop_requested = false;
        self.safety_stop_in_flight = false;
        self.stop_ignored = false;
    }

    /// Take the deck's echo of a target, or a nack. The echo is what the deck
    /// took: when it differs from what was sent, say so (log and note). A nack
    /// shortly after a target is that target refused.
    pub fn on_deck_reply(&mut self, reply: protocol::DeckReply) {
        let now = self.now();
        let pending = self
            .target_pending
            .take()
            .filter(|(_, _, at)| now.saturating_duration_since(*at) < TARGET_REPLY_WINDOW);
        let Some((asked_speed, asked_incline, _)) = pending else {
            return;
        };
        self.learn_deck_reply(asked_speed, asked_incline, reply);
        self.target_refused = reply == protocol::DeckReply::Nack;
        let kmh = |b: u8| self.to_physical_speed(b as f32 / 10.0);
        let tilt = |level: u8| self.incline_pct(level);
        let note = match reply {
            protocol::DeckReply::Nack => {
                log::warn!(
                    "Deck refused target: speed byte {asked_speed}, incline {asked_incline}"
                );
                // Name what the press changed, as the plain words under it do.
                let speed = format!("{:.1}\u{a0}km/h", kmh(asked_speed));
                let incline = format!("TILT {:.1}%", tilt(asked_incline));
                let asked = if self.target_speed_changed {
                    speed
                } else if self.target_incline_changed {
                    incline
                } else {
                    format!("{speed} \u{b7} {incline}")
                };
                Some(format!("DECK_REFUSED // {asked}"))
            }
            protocol::DeckReply::TargetEcho { speed, incline }
                if (speed, incline) != (asked_speed, asked_incline) =>
            {
                log::info!(
                    "Deck took a different target: asked speed byte {asked_speed}, incline {asked_incline}; got {speed}, {incline}"
                );
                // The heading names what the deck took, so it stays on one line; the plain
                // words under it give both numbers (`deck_note_hint`).
                let mut parts = vec![];
                if speed != asked_speed {
                    parts.push(format!("{:.1}\u{a0}km/h", kmh(speed)));
                }
                if incline != asked_incline {
                    parts.push(format!("TILT {:.1}%", tilt(incline)));
                }
                Some(format!("DECK_ADJUSTED // {}", parts.join(" \u{b7} ")))
            }
            protocol::DeckReply::TargetEcho { .. } => None,
        };
        self.target_note_hint = note
            .as_ref()
            .map(|_| self.deck_note_hint(asked_speed, asked_incline, reply));
        match note {
            Some(n) => self.target_note = Some((n, now)),
            // The deck took it as asked: an older complaint is stale.
            None => self.target_note = None,
        }
    }

    /// The deck didn't move for the target (`asked_speed`, `asked_incline`)
    /// after every resend: say so on the HUD and the Live page, naming what
    /// the app asked for, for as long as the deck stays where it is
    /// (`ProtocolEngine::notice_deck_changes` keeps the note fresh).
    pub fn note_target_ignored(&mut self, asked_speed: u8, asked_incline: u8, now: Instant) {
        let kmh = self.to_physical_speed(asked_speed as f32 / 10.0);
        let tilt = self.incline_pct(asked_incline);
        self.target_note = Some((
            format!("DECK_IGNORED // {kmh:.1}\u{a0}km/h \u{b7} TILT {tilt:.1}%"),
            now,
        ));
        self.target_note_hint = Some(format!(
            "Your treadmill didn't change to {kmh:.1} km/h and tilt {tilt:.1}%. Set it at the treadmill, or press DUMP to stop."
        ));
    }

    /// The deck's remote or buttons set `speed_byte` and/or `incline` during
    /// a walking program: take them as the step's target, as a press on the
    /// app's + or − would be. False when no program step is walking.
    pub fn adopt_deck_setting(&mut self, speed_byte: Option<u8>, incline: Option<u8>) -> bool {
        let speed = speed_byte.map(|b| self.physical_for_byte(b, self.hardware_incline));
        let incline = incline.map(|l| l.min(self.max_incline));
        if !self.program_walking() || speed.is_some_and(|s| s < STILL_KMH) {
            return false;
        }
        if !self.adjust_program_target(speed, incline) {
            return false;
        }
        if speed.is_some() {
            // A speed set by hand: Neural flow takes it as its base.
            self.speed_hand_epoch = self.speed_hand_epoch.wrapping_add(1);
            self.neural_changed_at = None;
        }
        log::info!(
            "Deck set by its remote or buttons mid-step: step target now {} km/h, incline {}",
            speed.map_or("unchanged".to_string(), |s| format!("{s:.2}")),
            incline.map_or("unchanged".to_string(), |l| l.to_string()),
        );
        true
    }

    /// The plain words under a DECK_REFUSED or DECK_ADJUSTED note: what the
    /// deck did and, where the engine knows one, the limit it met. Called
    /// after `learn_deck_reply`, so a limit just learned counts.
    fn deck_note_hint(
        &self,
        asked_speed: u8,
        asked_incline: u8,
        reply: protocol::DeckReply,
    ) -> String {
        let kmh = |b: u8| self.to_physical_speed(b as f32 / 10.0);
        let tilt = |level: u8| self.incline_pct(level);
        let top_speed = self.deck_profile.ceiling();
        let top_level = self.deck_profile.incline_ceiling();
        match reply {
            protocol::DeckReply::Nack if self.target_speed_changed => {
                let next = match top_speed.filter(|c| asked_speed > *c) {
                    Some(c) => format!("Its top speed is {:.1} km/h.", kmh(c)),
                    None => "Pick another speed.".to_string(),
                };
                format!(
                    "Your treadmill turned down {:.1} km/h. {next}",
                    kmh(asked_speed)
                )
            }
            protocol::DeckReply::Nack if self.target_incline_changed => {
                let next = match top_level.filter(|c| asked_incline > *c) {
                    Some(c) => format!("Its top tilt is {:.1}%.", tilt(c)),
                    None => "Pick another tilt.".to_string(),
                };
                format!(
                    "Your treadmill turned down tilt {:.1}%. {next}",
                    tilt(asked_incline)
                )
            }
            protocol::DeckReply::Nack => {
                "Your treadmill turned down your new target. Pick another speed or tilt."
                    .to_string()
            }
            protocol::DeckReply::TargetEcho { speed, incline } => {
                let speed_moved = speed != asked_speed;
                let incline_moved = incline != asked_incline;
                let took = if speed_moved && incline_moved {
                    format!(
                        "Your treadmill took {:.1} km/h and tilt {:.1}% in place of your targets.",
                        kmh(speed),
                        tilt(incline)
                    )
                } else if speed_moved {
                    format!(
                        "Your treadmill took {:.1} km/h in place of {:.1} km/h.",
                        kmh(speed),
                        kmh(asked_speed)
                    )
                } else {
                    format!(
                        "Your treadmill took tilt {:.1}% in place of {:.1}%.",
                        tilt(incline),
                        tilt(asked_incline)
                    )
                };
                let limit = if speed_moved && top_speed == Some(speed) {
                    Some(format!("Its top speed is {:.1} km/h.", kmh(speed)))
                } else if speed_moved && self.deck_profile.floor() == Some(speed) {
                    Some(format!("Its slowest speed is {:.1} km/h.", kmh(speed)))
                } else if incline_moved && !speed_moved && top_level == Some(incline) {
                    Some(format!("Its top tilt is {:.1}%.", tilt(incline)))
                } else {
                    None
                };
                match limit {
                    Some(l) => format!("{took} {l}"),
                    None => took,
                }
            }
        }
    }

    /// File the deck's reply to a target at `asked` in DECK_PROFILE. A nack
    /// counts against the speed only when the packet changed the speed: one
    /// that changed only the incline says nothing about the speed.
    /// The incline level is filed the same way, a nack only when the packet
    /// changed the incline and not the speed.
    fn learn_deck_reply(&mut self, asked: u8, asked_incline: u8, reply: protocol::DeckReply) {
        use crate::deck_profile::Outcome;
        if !self.profile_learning {
            return;
        }
        match reply {
            protocol::DeckReply::TargetEcho { speed, incline } => {
                self.deck_profile.learn(asked, Outcome::Took(speed));
                self.deck_profile
                    .learn_level(asked_incline, Outcome::Took(incline));
            }
            protocol::DeckReply::Nack => {
                if self.target_speed_changed {
                    self.deck_profile.learn(asked, Outcome::Refused);
                } else if self.target_incline_changed {
                    self.deck_profile
                        .learn_level(asked_incline, Outcome::Refused);
                }
            }
        }
    }

    /// The highest incline level to ask for: the max incline setting, or the
    /// deck's ceiling once DECK_PROFILE has seen it, whichever is lower.
    pub fn top_incline_level(&self) -> u8 {
        match self.deck_profile.incline_ceiling() {
            Some(c) => self.max_incline.min(c),
            None => self.max_incline,
        }
    }

    /// Incline `level` moved to a level the deck runs, by DECK_PROFILE, and
    /// kept at or below the top level.
    pub fn snap_incline_level(&self, level: u8) -> u8 {
        self.deck_profile
            .snap_level(level.min(self.top_incline_level()))
    }

    /// The incline levels the controls may offer, lowest first, from flat to
    /// the top level, without those the deck is known to skip. Empty while no
    /// incline level is learned, so the controls behave as before.
    pub fn deck_incline_levels(&self) -> Vec<u8> {
        if !self.deck_profile.has_levels() {
            return vec![];
        }
        (0..=self.top_incline_level())
            .filter(|l| !self.deck_profile.skips_level(*l))
            .collect()
    }

    /// The fastest hardware speed to ask for: the top speed setting, or the
    /// deck's ceiling once DECK_PROFILE has seen it, whichever is lower.
    pub fn top_hw_speed(&self) -> f32 {
        match self.deck_profile.ceiling() {
            Some(c) => self.max_speed.min(c as f32 / 10.0),
            None => self.max_speed,
        }
    }

    /// The slowest running hardware speed: the min speed setting, or the
    /// deck's floor once DECK_PROFILE has seen it, whichever is higher.
    pub fn floor_hw_speed(&self) -> f32 {
        match self.deck_profile.floor() {
            Some(f) => self.min_speed.max(f as f32 / 10.0),
            None => self.min_speed,
        }
    }

    /// The hardware speed byte the transmit path sends for `kmh`, before
    /// DECK_PROFILE: the calibrated, nearest byte up to the top speed.
    pub fn speed_byte(&self, kmh: f32) -> u8 {
        calculate_hardware_bytes(kmh, 0, &self.calibration_points, self.top_hw_speed()).0
    }

    /// `kmh` moved to a speed the deck runs, by DECK_PROFILE: unchanged unless
    /// its byte is one the deck is known to change or refuse. A still target
    /// stays still.
    pub fn snap_speed(&self, kmh: f32) -> f32 {
        if !kmh.is_finite() || kmh < STILL_KMH {
            return kmh;
        }
        let byte = self.speed_byte(kmh);
        let snapped = self.deck_profile.snap(byte);
        if snapped == byte {
            kmh
        } else {
            self.physical_for_byte(snapped, 0)
        }
    }

    /// The speeds the controls may offer, as (hardware km/h, calibrated km/h),
    /// slowest first: one per byte from the floor to the top that the deck is
    /// not known to skip (a byte with the same km/h as the one before is left
    /// out, as the transmit path would send that one). Empty while DECK_PROFILE
    /// is empty, so the controls behave as before anything is learned.
    pub fn deck_speeds(&self) -> Vec<(f32, f32)> {
        if !self.deck_profile.has_speeds() {
            return vec![];
        }
        let lo = ((self.floor_hw_speed() * 10.0).round() as u8).max(1);
        let hi = (self.top_hw_speed() * 10.0)
            .round()
            .clamp(0.0, u8::MAX as f32) as u8;
        let mut out: Vec<(f32, f32)> = vec![];
        for b in lo..=hi {
            if self.deck_profile.skips(b) {
                continue;
            }
            let kmh = self.physical_for_byte(b, 0);
            if out.last().is_some_and(|(_, k)| (*k - kmh).abs() < 1e-6) {
                continue;
            }
            out.push((b as f32 / 10.0, kmh));
        }
        out
    }

    /// Forget everything DECK_PROFILE learned (System -> Diagnostics).
    /// The poll interval now, ms.
    pub fn poll_every_ms(&self) -> u32 {
        self.poll_every.as_millis() as u32
    }

    /// Diagnostics' POLL_RATE: poll every `ms`, one of `POLL_CHOICES_MS`.
    /// The next poll follows the new interval from the last one.
    pub fn set_poll_every(&mut self, ms: u32) -> Result<(), String> {
        if !POLL_CHOICES_MS.contains(&ms) {
            let choices: Vec<String> = POLL_CHOICES_MS.iter().map(|m| format!("{m} ms")).collect();
            return Err(format!("Poll rate must be one of {}", choices.join(", ")));
        }
        if ms != self.poll_every_ms() {
            log::info!(
                "Status poll every {ms} ms (was {} ms)",
                self.poll_every_ms()
            );
        }
        self.poll_every = Duration::from_millis(ms as u64);
        Ok(())
    }

    pub fn forget_deck_profile(&mut self) {
        self.deck_profile.clear();
        log::info!("Deck profile forgotten");
    }

    /// The note on the last target, while it is fresh.
    pub fn current_target_note(&self) -> Option<String> {
        let (note, at) = self.target_note.as_ref()?;
        (self.now().saturating_duration_since(*at) < TARGET_NOTE_SHOWN).then(|| note.clone())
    }

    /// The plain words under the note on the last target, while the note shows.
    pub fn current_target_note_hint(&self) -> Option<String> {
        self.current_target_note()?;
        self.target_note_hint.clone()
    }

    pub fn reset_connection(&mut self) {
        self.awaiting_first_packet = true;
        // Before the stop in flight is voided below: an armed footfall stop
        // is checked again on the next connection's first frame.
        self.footfall_stop_link_lost();
        self.footfall.on_connect();
        self.session_evaluated_on_connect = false;
        // STOP was pressed before the drop: never back up to the walk speed.
        self.easy_stop_link_lost();
        // An opening still writing its row belongs to the old link; its row is
        // dropped when it lands (`finish_session_open`).
        self.session_opening = None;
        // A stop in flight is void without a link.
        self.end_stop_in_flight();
        self.start_requested_at = None;
        self.start_blocked = false;
        self.start_sent_at = None;
        self.unknown_status_code = None;
        self.target_pending = None;
        self.sent_speed_byte = None;
        self.target_refused = false;
        self.target_note = None;
        self.target_note_hint = None;
        self.deck_standby = false;
        self.last_handshake_tx = None;
        self.deck_set_speed = None;
        self.deck_set_incline = None;
        self.resend_target = false;
        self.curve_hold = None;
        // Nothing starts the belt on this connection until it is seen moving
        // or the user asks; a start half-sent before the drop is void too.
        self.hold_auto_start = true;
        self.handshake_step = HandshakeStep::Idle;
        // A program waiting for GO can't move the belt, so it outlives the
        // link (the treadmill switches itself off when idle, say over lunch):
        // like a run restored after a restart, it re-applies its paused target
        // after the reconnect instead of reading the cleared intents as a stop.
        if let Some(run) = self.program.as_mut().filter(|r| r.wait.is_some()) {
            run.restored = true;
        }

        let now = self.now();
        let was_moving = self.last_status.is_moving();
        let recent = self
            .session
            .last_physics_update
            .is_some_and(|t| now.duration_since(t) < DROPOUT_GRACE);

        if was_moving && recent {
            log::info!("Connection Reset: Preserving Intent for Auto-Resume (Status was Running, recent update)");
            // Still Running, so the engine doesn't start a handshake on the
            // reconnect; the first frame re-seeds speed and incline.
            self.last_status = MachineStatus::Running;
            self.hardware_speed = 0.0;
            self.hardware_incline = 0;
            self.handshake_step = HandshakeStep::Idle;
        } else {
            self.manual_intent = None;
            self.program_intent = None;
            self.engage_speed = None;
            log::info!("Connection Reset: Full State Clear");
            self.last_status = MachineStatus::Stopped;
            self.last_manual_interaction = before(now, Duration::from_secs(3600));
            self.session = SessionState::default();
            log::debug!("Physics/Session CLEARED");
        }
    }

    /// The user set a speed by hand: Neural flow takes it as the new base, and
    /// a deck that went quiet on a start may be asked again.
    pub fn note_hand_speed(&mut self, now: Instant) {
        self.speed_hand_epoch = self.speed_hand_epoch.wrapping_add(1);
        self.press_unsent_since = Some(now);
        // The speed change that follows is the user's: toast it as usual.
        self.neural_changed_at = None;
        // A speed set by hand may start a still belt, as it always has, and
        // replaces the speed a program left for the next Engage.
        self.hold_auto_start = false;
        self.engage_speed = None;
        if self.start_blocked {
            self.arm_start_watch(now);
        }
    }

    /// An explicit start (Engage, a program run): watch for the deck to answer.
    /// False when the deck can't take a start now (see [`Self::start_refusal`]):
    /// nothing is sent, the user is told at once, and, as after an unanswered
    /// Engage, nothing starts the belt later by itself (`start_blocked`).
    pub fn arm_start_watch(&mut self, now: Instant) -> bool {
        if let Some(why) = self.start_refusal() {
            self.refuse_start(why);
            return false;
        }
        self.start_blocked = false;
        self.hold_auto_start = false;
        if !self.last_status.is_moving() {
            self.start_requested_at = Some(now);
            crate::link::start_requested(self.start_press);
        }
        true
    }

    /// Why the deck can't take a start right now, if it can't: it is in
    /// standby (off or asleep; it refuses every start and the app can't wake
    /// it), or winding the belt down after a stop (it refuses anything but
    /// polls until it has stopped).
    pub fn start_refusal(&self) -> Option<&'static str> {
        if self.deck_standby {
            Some(crate::link::START_STANDBY)
        } else if self.last_status == MachineStatus::Stopping {
            Some(crate::link::START_SPINNING_DOWN)
        } else {
            None
        }
    }

    /// Send no start, say why at once, and, as after an unanswered Engage,
    /// start nothing later by itself (`start_blocked`) until the user asks again.
    fn refuse_start(&mut self, why: &str) {
        log::info!("Start refused: {}", why);
        self.start_requested_at = None;
        self.start_blocked = true;
        self.handshake_step = HandshakeStep::Idle;
        crate::link::start_refused(why, self.start_press);
    }

    /// Follow up on an Engage: clear the watch once the deck reports Starting or
    /// Running, or give up after `link::START_TIMEOUT` and say so.
    pub fn check_start_watch(&mut self, now: Instant) {
        // The deck started some other way (its own buttons, the remote): the
        // block after an unanswered Engage no longer applies, or auto-resume
        // after a later pause would stay off for the rest of the session.
        if self.start_blocked && self.last_status.is_moving() {
            self.start_blocked = false;
        }
        let Some(at) = self.start_requested_at else {
            return;
        };
        match crate::link::start_check(now.saturating_duration_since(at), self.last_status) {
            crate::link::StartCheck::Waiting => {}
            crate::link::StartCheck::Started => {
                self.start_requested_at = None;
                crate::link::start_succeeded();
            }
            crate::link::StartCheck::TimedOut => {
                self.start_requested_at = None;
                self.start_blocked = true;
                self.handshake_step = HandshakeStep::Idle;
                crate::link::start_timed_out(self.last_status, self.unknown_status_code);
            }
        }
    }

    /// Physical km/h of one hardware speed step near `base`.
    fn hw_step_kmh(&self, base: f32) -> f32 {
        let b = self.speed_byte(base).max(1);
        let step =
            self.to_physical_speed(b as f32 / 10.0) - self.to_physical_speed((b - 1) as f32 / 10.0);
        if step.is_finite() && step > 0.0 {
            step.clamp(0.05, 0.5)
        } else {
            0.1
        }
    }

    /// Neural flow, once a second. `keys` is the key presses counted since the
    /// last tick (a count only); `quiet` is quiet mode holding the belt for a call.
    /// Labs, typing by speed, once a second with the key presses counted
    /// since the last tick: a whole minute of walking with the switch on
    /// leaves its count for the next sample (`record_sample`).
    pub fn count_typing_minute(&mut self, keys: u32) {
        let walking = self.typing_speed_enabled
            && self.last_status == MachineStatus::Running
            && !self.stop_requested
            && self.session.active_session_id.is_some();
        if let Some(n) = self.typing_minute.tick(walking, keys) {
            self.typing_minute_done = Some(n);
        }
        if !walking {
            self.typing_minute_done = None;
        }
    }

    pub fn update_neural_flow(&mut self, keys: u32, quiet: bool, now: Instant, now_ms: u64) {
        let (base, _, source) = self.resolve_base(now);
        let base = self.drift_speed(base, source);
        let tick = crate::neural::Tick {
            now_ms,
            keys,
            base_kmh: base,
            min_kmh: self.min_physical_speed(),
            step_kmh: self.hw_step_kmh(base),
            running: self.last_status == MachineStatus::Running && !self.stop_requested,
            quiet,
            hand_epoch: self.speed_hand_epoch,
        };
        let cfg = crate::neural::Config {
            enabled: self.focus_stability_enabled,
            floor_pct: self.neural_floor_pct,
            sensitivity: self.neural_sensitivity,
        };
        let was = self.neural.target_kmh();
        if self.neural.tick(&cfg, &tick) {
            self.neural_changed_at = Some(now);
            let kind = match self.neural.last_change_kind() {
                Some(crate::neural::ChangeKind::Recover) => "recovery",
                Some(crate::neural::ChangeKind::Floor) => "floor moved",
                _ => "slowing",
            };
            log::info!(
                "Neural flow {}: {:.2} -> {:.2} km/h (base {:.2}, {:.0} keys/min, typing level {:.0} keys/min)",
                kind,
                was,
                self.neural.target_kmh(),
                self.neural.base_kmh(),
                self.neural.keys_per_min(),
                self.neural.level_kpm()
            );
        }
    }

    /// What the manual and program intents ask for, before Neural flow: the
    /// manual intent within the lockout after a manual change, else a running
    /// program's, else the manual one.
    pub fn resolve_base(&self, now: Instant) -> (f32, u8, TargetSource) {
        let manual_locked =
            now.saturating_duration_since(self.last_manual_interaction) < MANUAL_LOCKOUT;
        match (self.manual_intent, self.program_intent) {
            (Some(m), _) if manual_locked => (m.speed, m.incline, TargetSource::Manual),
            (_, Some(p)) => (p.speed, p.incline, TargetSource::Program),
            (Some(m), None) => (m.speed, m.incline, TargetSource::ManualIdle),
            (None, None) => (0.0, 0, TargetSource::Unset),
        }
    }

    /// The speed and incline to send now: the base eased by Neural flow, held
    /// to at least the belt's floor (`min_physical_speed`) while moving.
    pub fn resolve_target(&self) -> (f32, u8, TargetSource) {
        let (speed, incline, source) = self.resolve_eased();
        // The top speed is enforced in `calculate_hardware_bytes`.
        let floor = self.min_physical_speed();
        let speed = if speed > 0.0 && speed < floor {
            floor
        } else {
            speed
        };
        (speed, incline.min(INCLINE_LEVEL_LIMIT), source)
    }

    /// The base moved by speed drift and eased by Neural flow, before the
    /// belt's floor.
    fn resolve_eased(&self) -> (f32, u8, TargetSource) {
        let (speed, incline, source) = self.resolve_base(self.now());
        // Speed drift moves a manual speed within its band (speed_drift.rs).
        let speed = self.drift_speed(speed, source);
        // A speed set by hand since Neural flow's last tick wins at once; quiet
        // mode on a call takes the lower speed and is never slowed further.
        let speed = self
            .neural
            .speed_for(speed, self.speed_hand_epoch, crate::quiet::active());
        (speed, incline, source)
    }

    /// The engine may drive the deck: it has reported, and no stop is in flight.
    fn may_drive(&self) -> bool {
        !self.awaiting_first_packet && !self.stop_requested
    }

    /// The belt is turning but the manual intent sits at zero (we connected to
    /// an idle deck and the user then started it with its own buttons): take
    /// the deck's speed as the manual intent, or the auto-pause would fight the
    /// walk. Only after the manual lockout, so a deliberate pause from the app
    /// is never overridden.
    fn adopt_physical_start(&mut self, now: Instant) {
        if !self.may_drive() || self.program_walking() {
            return;
        }
        let manual_stale = now.duration_since(self.last_manual_interaction) >= MANUAL_LOCKOUT;
        let belt_moving = self.hardware_speed > STILL_KMH && self.last_status.is_moving();
        let intent_zero = self.manual_intent.is_none_or(|i| i.speed < STILL_KMH);
        if manual_stale && belt_moving && intent_zero {
            let deck_byte = (self.hardware_speed * 10.0).round() as u8;
            let phys = self.physical_for_byte(deck_byte, self.hardware_incline);
            self.manual_intent = Some(ControlIntent {
                speed: phys,
                incline: self.hardware_incline,
            });
            self.last_manual_interaction = now;
            // A start at the treadmill is a press: it replaces the speed a
            // program left for the next Engage.
            self.engage_speed = None;
            log::info!(
                "Adopted physical start: manual intent -> {:.2} km/h (inc {})",
                phys,
                self.hardware_incline
            );
        }
    }

    /// The deck has reported the belt moving on this connection: from here on
    /// the automatic start and resume work as usual (a pause later in this walk
    /// can be resumed by a program step, say). Not while a stop is in flight:
    /// that belt is on its way to still, and a hold set with the stop (lights
    /// out) stays until a press.
    fn release_hold_if_moving(&mut self) {
        if self.hold_auto_start
            && !self.awaiting_first_packet
            && self.last_status.is_moving()
            && !self.stop_requested
        {
            self.hold_auto_start = false;
            log::info!("Belt seen moving on this connection: automatic start allowed");
        }
    }

    /// The handshake runs as a pause, not a start: the belt is running and the
    /// target is zero.
    fn handshake_pauses(&self) -> bool {
        self.last_status == MachineStatus::Running && self.resolve_target().0 < STILL_KMH
    }

    /// The command gap since the last write has passed.
    /// A command may go: `COMMAND_GAP` since the last command, and since the
    /// last write of any kind the gap or, at a POLL_RATE under it, the poll
    /// interval. At the usual rates both are the gap since the last write.
    fn command_gap_passed(&self, now: Instant) -> bool {
        let since_write = COMMAND_GAP.min(self.poll_interval());
        now.duration_since(self.last_command_time) >= COMMAND_GAP
            && now.duration_since(self.last_cmd_time) >= since_write
    }

    /// The poll interval now: POLL_RATE's (`POLL_EVERY` unless picked) while
    /// the belt moves (running, counting down, or still winding down after a
    /// pause or stop), at most `FOOTSTEP_POLL` while GAIT_SYNC counts
    /// footsteps, else `POLL_STILL`.
    pub fn poll_interval(&self) -> Duration {
        let moving = self.last_status.is_moving() || self.hardware_speed >= STILL_KMH;
        if moving && self.footstep_poll {
            self.poll_every.min(FOOTSTEP_POLL)
        } else if moving {
            self.poll_every
        } else {
            POLL_STILL
        }
    }

    /// A packet was written: the command gap restarts from it, and from a
    /// command the gap between commands too.
    pub fn note_written(&mut self, kind: PacketKind, now: Instant) {
        self.last_cmd_time = now;
        if kind != PacketKind::PollStatus {
            self.last_command_time = now;
        }
    }
}

/// What a packet is, for the log and the tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    /// A queued Pause or Stop.
    AtomicAction,
    HandshakeReady,
    HandshakeStart,
    HandshakePausePrime,
    HandshakePause,
    ControlSet,
    PollStatus,
}

impl PacketKind {
    pub fn label(self) -> &'static str {
        match self {
            PacketKind::AtomicAction => "ATOMIC_ACTION",
            PacketKind::HandshakeReady => "HANDSHAKE_READY",
            PacketKind::HandshakeStart => "HANDSHAKE_START",
            PacketKind::HandshakePausePrime => "HANDSHAKE_PAUSE_PRIME",
            PacketKind::HandshakePause => "HANDSHAKE_PAUSE",
            PacketKind::ControlSet => "CONTROL_SET",
            PacketKind::PollStatus => "POLL_STATUS",
        }
    }
}

/// A framed packet ready to write.
#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    pub bytes: Vec<u8>,
    pub kind: PacketKind,
}

impl Packet {
    fn control(kind: PacketKind, control: Control) -> Self {
        Self {
            bytes: protocol::control_packet(control, 0, 0),
            kind,
        }
    }
}

/// How long a speed set by hand may go unsent before the log says why: past
/// the deck's start countdown (about 3 s), during which it takes no target,
/// so a press made while the belt resumes isn't reported.
const PRESS_UNSENT_REPORT: Duration = Duration::from_secs(4);

/// How long the deck reports the same speed or incline, with no target sent
/// in that time, before a value short of the app's target counts as the
/// deck's own setting (`DeckWatch::check`).
/// Five polls: the deck ramps to a target over a second or two, so a value that
/// holds for 3 s is where the deck stopped, not a step on the way.
const DECK_SETTLED: Duration = Duration::from_secs(3);

/// One tick of `ProtocolEngine::notice_deck_changes`.
struct DeckWatch {
    /// The deck is running, with no stop or handshake under way.
    running: bool,
    /// `DECK_SETTLED` has passed since the app last sent a target.
    settled_since_set: bool,
    /// When the app last sent a target.
    last_set_at: Option<Instant>,
    now: Instant,
}

/// Why a reported value is not the one the app sent (`DeckWatch::check`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeckChose {
    /// The value moved away from the app's target: the deck's remote or its
    /// own buttons.
    Moved,
    /// The value sat short of the app's target for `DECK_SETTLED` with no
    /// target sent meanwhile. `unmoved`: it hasn't changed at all since the
    /// target went out, by at least the axis's gap, so the deck may never
    /// have had the target (a write lost on the way, or a deck that let it go
    /// by) rather than chosen a value of its own.
    Held { unmoved: bool },
}

impl DeckWatch {
    /// Take one reported `value` (a speed byte or incline level) against the
    /// one `seen` before it, the app's last `sent` one (255: none yet) and the
    /// deck's own setting `own`. The deck is headed for `own`, else `sent`. A
    /// change that brings the value closer is the deck getting there (a ramp
    /// toward the app's target is the app's own change); any other change is
    /// the deck's own setting ([`DeckChose::Moved`]), and so is a value short
    /// of the app's target that holds for `DECK_SETTLED` with no target sent
    /// meanwhile ([`DeckChose::Held`]). `gap`: how far from the target an
    /// unmoved value must be to count as a target the deck never took.
    fn check(
        &self,
        seen: &mut Option<(u8, Instant)>,
        value: u8,
        sent: u8,
        own: Option<u8>,
        gap: u8,
    ) -> Option<DeckChose> {
        let prev = *seen;
        if prev.is_none_or(|(v, _)| v != value) {
            *seen = Some((value, self.now));
        }
        if !self.running || sent == 255 {
            return None;
        }
        let expected = own.unwrap_or(sent);
        match prev {
            None => None,
            Some((v, _)) if v != value => {
                (value.abs_diff(expected) >= v.abs_diff(expected)).then_some(DeckChose::Moved)
            }
            Some((_, since)) => {
                let held = value != expected
                    && self.settled_since_set
                    && self.now.saturating_duration_since(since) >= DECK_SETTLED;
                held.then(|| DeckChose::Held {
                    unmoved: own.is_none()
                        && value.abs_diff(expected) >= gap
                        && self.last_set_at.is_some_and(|set| since <= set),
                })
            }
        }
    }
}

/// Decides the next packet. One per connection: what it last sent lives here.
pub struct ProtocolEngine {
    pub last_sent_speed: u8,
    pub last_sent_incline: u8,
    /// The target last sent while moving. Auto-resume needs the target to
    /// rise above it.
    pub last_physical_speed: f32,
    /// The "last sent" values have been seeded from the deck's first frame.
    pub has_synced_reality: bool,
    stop_started: Option<Instant>,
    last_stop_issue: Option<Instant>,
    /// The deck's last reported speed byte and incline, each with when it
    /// was first reported, for `notice_deck_changes`.
    seen_speed: Option<(u8, Instant)>,
    seen_incline: Option<(u8, Instant)>,
    /// When the last target was sent.
    last_set_at: Option<Instant>,
    /// Times the last target was sent again because the deck didn't move
    /// for it (`TARGET_RESENDS`).
    target_resends: u8,
    /// The next target sent is one of those resends, not a new target.
    resending: bool,
    /// The deck's speed byte and incline level when it was last found not
    /// following the app's target after every resend: the DECK_IGNORED note
    /// stays up while the deck reports them.
    ignored_at: Option<(u8, u8)>,
}

impl Default for ProtocolEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ProtocolEngine {
    pub fn new() -> Self {
        Self {
            last_sent_speed: 255,
            last_sent_incline: 255,
            last_physical_speed: 0.0,
            has_synced_reality: false,
            stop_started: None,
            last_stop_issue: None,
            seen_speed: None,
            seen_incline: None,
            last_set_at: None,
            target_resends: 0,
            resending: false,
            ignored_at: None,
        }
    }

    /// The packet to write now, if any. In order of priority: a queued Pause or
    /// Stop, the start/pause handshake, a target change (or the automatic
    /// start, resume and pause that arm the handshake), and the status poll.
    pub fn determine_next_packet(
        &mut self,
        state: &mut OrchestratorState,
        now: Instant,
    ) -> Option<Packet> {
        state.check_start_watch(now);
        state.release_hold_if_moving();
        state.track_easy_start(now);
        state.track_easy_stop(now);
        // Before `drive_stop`, so a stop it asks for goes out in this tick.
        state.track_footfall_stop(now);
        self.drive_stop(state, now);
        self.sync_with_deck(state, now);
        self.notice_deck_changes(state, now);
        self.forget_sent_when_stopped(state);
        // A pause at the treadmill pauses a walking program with it, so GO
        // resumes the step (and the start watch below arms on that pause).
        state.notice_deck_pause(now);
        // A start at the treadmill on a program holding the belt still is a
        // press; while it is being confirmed the target isn't followed (no
        // pause, no zero speed sent to the starting belt).
        let deck_start_pending = state.watch_for_deck_start(now);
        state.adopt_physical_start(now);

        // The deck is winding the belt down after a stop: it refuses anything
        // but polls until it reports the belt still, so nothing else is sent
        // (a start or pause asked for now is dropped, not kept for later).
        if state.last_status == MachineStatus::Stopping {
            if let Some(control) = state.pending_control.take() {
                log::info!("Belt spinning down: {:?} not sent", control);
            }
            state.handshake_step = HandshakeStep::Idle;
            return Self::poll_packet(state, now);
        }

        if let Some(control) = state.pending_control.take() {
            if state.command_gap_passed(now) {
                return Some(Packet::control(PacketKind::AtomicAction, control));
            }
            // Too soon after the last write: keep it for the next tick.
            state.pending_control = Some(control);
        }

        let mut packet = Self::handshake_packet(state, now);
        if packet.is_none() && state.handshake_step == HandshakeStep::Idle && !deck_start_pending {
            packet = self.control_packet(state, now);
        }
        self.note_unsent(state, now, deck_start_pending);
        packet.or_else(|| Self::poll_packet(state, now))
    }

    /// While a stop is in flight nothing else drives the deck. The stop is
    /// repeated at most once a second (any faster starves the status poll, so
    /// the deck's "at rest" never arrives), until the belt is at rest or
    /// `STOP_TIMEOUT` passes. A safety stop has no time limit: past
    /// `STOP_TIMEOUT` it is marked ignored and carries on while the deck
    /// reports the belt running.
    fn drive_stop(&mut self, state: &mut OrchestratorState, now: Instant) {
        if !state.stop_requested {
            self.stop_started = None;
            self.last_stop_issue = None;
            return;
        }
        let started = *self.stop_started.get_or_insert(now);
        // Stopping: the deck took the stop and winds the belt down itself;
        // another stop would only be refused.
        let at_rest = state.hardware_speed < STILL_KMH
            || matches!(
                state.last_status,
                MachineStatus::Stopped | MachineStatus::Paused | MachineStatus::Stopping
            );
        let timed_out = now.duration_since(started) >= STOP_TIMEOUT;
        if timed_out && !at_rest && state.safety_stop_in_flight && !state.stop_ignored {
            log::warn!(
                "Safety stop not confirmed by the deck after {} s; still re-issuing while the belt runs.",
                STOP_TIMEOUT.as_secs()
            );
            state.stop_ignored = true;
            state.footfall_stop_ignored();
        }
        if at_rest || (timed_out && !state.safety_stop_in_flight) {
            if timed_out && !at_rest {
                log::warn!("Stop not confirmed by the deck; giving up re-issuing.");
            }
            if at_rest && state.stop_ignored {
                log::info!("Safety stop confirmed by the deck at last.");
            }
            state.end_stop_in_flight();
            self.stop_started = None;
            self.last_stop_issue = None;
        } else if self
            .last_stop_issue
            .is_none_or(|t| now.duration_since(t) >= STOP_REISSUE_INTERVAL)
        {
            state.pending_control = Some(Control::Stop);
            self.last_stop_issue = Some(now);
        }
    }

    /// On the first frame of a connection, take the deck's speed and incline
    /// as already sent (so nothing is sent just because the defaults differ),
    /// and as the manual intent if there is none (so calibration rounding
    /// doesn't nudge the belt).
    fn sync_with_deck(&mut self, state: &mut OrchestratorState, now: Instant) {
        if state.awaiting_first_packet || self.has_synced_reality {
            return;
        }
        self.last_sent_incline = state.hardware_incline;
        self.last_sent_speed = (state.hardware_speed * 10.0).round() as u8;
        self.has_synced_reality = true;

        if state.manual_intent.is_none() {
            // The speed that maps back to the deck's own byte, so adopting a
            // moving belt never sends it a slightly different speed.
            let physical_speed =
                state.physical_for_byte(self.last_sent_speed, state.hardware_incline);
            state.manual_intent = Some(ControlIntent {
                speed: physical_speed,
                incline: state.hardware_incline,
            });
            state.last_manual_interaction = now;
            log::info!(
                "First-Sync: Seeded Manual Intent from Physical Reality (Spd: {:.2}, Inc: {})",
                physical_speed,
                state.hardware_incline
            );
        }
    }

    /// Notice a speed or incline the deck set by itself (its remote or its own
    /// buttons), for the next press to step from (`OrchestratorState::nudge_base`).
    /// Nothing is sent for it. Only while running: a stopped deck forgets its
    /// speed, and a paused or starting one winds the belt down or up.
    fn notice_deck_changes(&mut self, state: &mut OrchestratorState, now: Instant) {
        if state.last_status == MachineStatus::Stopped {
            state.deck_set_speed = None;
            state.deck_set_incline = None;
            state.resend_target = false;
            self.seen_speed = None;
            self.seen_incline = None;
            return;
        }
        if !self.has_synced_reality {
            return;
        }
        let running = state.last_status == MachineStatus::Running
            && !state.stop_requested
            && state.handshake_step == HandshakeStep::Idle;
        let watch = DeckWatch {
            running,
            settled_since_set: self
                .last_set_at
                .is_none_or(|t| now.saturating_duration_since(t) >= DECK_SETTLED),
            last_set_at: self.last_set_at,
            now,
        };
        let speed = (state.hardware_speed * 10.0).round().clamp(0.0, 255.0) as u8;
        let incline = state.hardware_incline;
        // A byte DECK_PROFILE knows the deck changes is the one it runs: the
        // deck taking that one is not a setting of its own.
        let sent_speed = match self.last_sent_speed {
            255 => 255,
            b => state.deck_profile.snap(b),
        };
        let sent_incline = match self.last_sent_incline {
            255 => 255,
            l => state.deck_profile.snap_level(l),
        };
        // Two speed bytes: a deck that runs the byte next to the one asked
        // (one DECK_PROFILE hasn't learned yet) is not a deck ignoring it.
        let speed_chose = watch.check(
            &mut self.seen_speed,
            speed,
            sent_speed,
            state.deck_set_speed,
            2,
        );
        let incline_chose = watch.check(
            &mut self.seen_incline,
            incline,
            sent_incline,
            state.deck_set_incline,
            1,
        );

        // The DECK_IGNORED note stays up while the deck keeps running what it
        // ran when the app gave up on it.
        if let Some(at) = self.ignored_at {
            if running && at == (speed, incline) {
                if let Some((_, shown)) = state.target_note.as_mut() {
                    *shown = now;
                }
            } else {
                self.ignored_at = None;
            }
        }

        // The deck hasn't moved at all for the target the app sent (a program
        // step, a press): it may never have had it. Send it again, a few
        // times, before taking what the deck runs as its own setting. Not
        // for a target it refused (it heard that one), nor during DECK_SWEEP,
        // whose probes the deck may well not take.
        let unmoved = |c: Option<DeckChose>| matches!(c, Some(DeckChose::Held { unmoved: true }));
        if (unmoved(speed_chose) || unmoved(incline_chose))
            && !state.target_refused
            && state.profile_sweep.is_none()
        {
            if self.target_resends < TARGET_RESENDS {
                self.target_resends += 1;
                self.resending = true;
                state.resend_target = true;
                log::warn!(
                    "Deck didn't follow the target sent {:.1} s ago (sent speed byte {}, incline {}; deck runs {}, {}): sending it again ({}/{})",
                    self.last_set_at
                        .map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32()),
                    self.last_sent_speed,
                    self.last_sent_incline,
                    speed,
                    incline,
                    self.target_resends,
                    TARGET_RESENDS
                );
                return;
            }
            log::warn!(
                "Deck still not following the target after {} resends (sent speed byte {}, incline {}; deck runs {}, {})",
                TARGET_RESENDS,
                self.last_sent_speed,
                self.last_sent_incline,
                speed,
                incline
            );
            state.note_target_ignored(self.last_sent_speed, self.last_sent_incline, now);
            self.ignored_at = Some((speed, incline));
        }

        let speed_own = speed_chose.map(|_| speed);
        let incline_own = incline_chose.map(|_| incline);
        if let Some(b) = speed_own {
            state.deck_set_speed = Some(b);
        }
        if let Some(l) = incline_own {
            state.deck_set_incline = Some(l);
        }
        // The remote (or the deck's buttons) changed the belt during a walking
        // program: that is a press on the step, as the app's + and − are. The
        // step's target becomes what the deck runs, so the HUD and Live page
        // show it and the next step is measured against it.
        let moved = |c: Option<DeckChose>, v: u8| (c == Some(DeckChose::Moved)).then_some(v);
        let (moved_speed, moved_incline) =
            (moved(speed_chose, speed), moved(incline_chose, incline));
        if (moved_speed.is_some() || moved_incline.is_some())
            && state.program_walking()
            && state.profile_sweep.is_none()
            && state.adopt_deck_setting(moved_speed, moved_incline)
        {
            if let Some(b) = moved_speed {
                self.last_sent_speed = b;
            }
            if let Some(l) = moved_incline {
                self.last_sent_incline = l;
            }
        }
    }

    /// A stopped deck forgets its speed: the next start runs at the deck's own
    /// start speed. Forget what was sent too, so the target goes out again once
    /// the belt runs, even when it is the same speed as last time.
    fn forget_sent_when_stopped(&mut self, state: &OrchestratorState) {
        if self.has_synced_reality && state.last_status == MachineStatus::Stopped {
            self.last_sent_speed = 255;
            self.last_sent_incline = 255;
        }
    }

    /// The next handshake packet when one is due: Ready then Start, or Pause
    /// twice when the handshake is pausing a running belt.
    fn handshake_packet(state: &mut OrchestratorState, now: Instant) -> Option<Packet> {
        if !state.may_drive() {
            return None;
        }
        // Standby refuses every start; nothing is kept for when it wakes.
        if state.deck_standby && state.handshake_step != HandshakeStep::Idle {
            state.handshake_step = HandshakeStep::Idle;
            return None;
        }
        let waited = |gap: Duration| {
            state
                .last_handshake_tx
                .is_none_or(|t| now.duration_since(t) >= gap)
        };
        let (packet, next) = match state.handshake_step {
            HandshakeStep::Idle => return None,
            HandshakeStep::Priming if waited(HANDSHAKE_PRIME_GAP) => {
                state.handshake_is_pause = state.handshake_pauses();
                let packet = if state.handshake_is_pause {
                    Packet::control(PacketKind::HandshakePausePrime, Control::Pause)
                } else {
                    Packet::control(PacketKind::HandshakeReady, Control::Ready)
                };
                (packet, HandshakeStep::Starting)
            }
            HandshakeStep::Starting if waited(HANDSHAKE_ACT_GAP) => {
                let packet = if state.handshake_is_pause {
                    Packet::control(PacketKind::HandshakePause, Control::Pause)
                } else {
                    state.start_sent_at = Some(now);
                    Packet::control(PacketKind::HandshakeStart, Control::Start)
                };
                (packet, HandshakeStep::Idle)
            }
            _ => return None,
        };
        state.last_handshake_tx = Some(now);
        state.handshake_step = next;
        Some(packet)
    }

    /// Follow the target: arm the handshake to start a stopped deck, resume a
    /// paused one or pause a running one at target zero; otherwise send the
    /// target when its bytes change.
    fn control_packet(&mut self, state: &mut OrchestratorState, now: Instant) -> Option<Packet> {
        // An unknown status byte (an error, say): the deck may not be where
        // the last known status says, so nothing automatic goes out, no start,
        // resume, pause or target, until it reports a known one. A Pause or
        // Stop the user asks for still goes (`pending_control`).
        if !state.may_drive() || state.unknown_status_code.is_some() {
            return None;
        }
        state.release_stale_curve_hold();
        let (target_speed, target_incline, source) = state.resolve_target();
        let has_target = source != TargetSource::Unset;
        // A Start just went out and the deck hasn't answered it yet: the
        // frames until the next poll's still say stopped or paused, and
        // priming again would send a second READY and Start.
        let start_unanswered = state
            .start_sent_at
            .is_some_and(|t| now.saturating_duration_since(t) < START_ANSWER_WAIT);

        match state.last_status {
            // Not after an unanswered Engage (`start_blocked`): the deck is
            // asleep, and sending start again does nothing. Not on a
            // connection that hasn't seen the belt move or a user start
            // (`hold_auto_start`): a stale intent never starts the belt. Not
            // while DECK_SWEEP runs (`profile_sweep`): its speeds are timed
            // steps, not presses, so a belt stopped mid-sweep stays still.
            MachineStatus::Stopped
                if has_target
                    && target_speed > AUTO_START_MIN_KMH
                    && !state.start_blocked
                    && !state.hold_auto_start
                    && !start_unanswered
                    && state.profile_sweep.is_none() =>
            {
                // A speed set by hand on a deck in standby: it would only
                // refuse the start, so say so instead.
                match state.start_refusal() {
                    Some(why) => state.refuse_start(why),
                    None => state.handshake_step = HandshakeStep::Priming,
                }
            }
            // A start the user asked for that the paused deck hasn't acted on
            // (Engage, GO, RE-JACK, SKIP, a program run: the start watch,
            // `start_requested_at`): send it again, as a stopped deck gets it
            // again above, until the deck answers or the watch gives up
            // (`check_start_watch`, `link::START_TIMEOUT`). A program's target
            // counts here: the press asked for the belt, not the program.
            // Without this a start the deck let go by left the belt paused
            // (the owner's log, 2026-11-30 04:40:05: the first GO after a
            // rest went unanswered for 8 s).
            MachineStatus::Paused
                if state.start_requested_at.is_some()
                    && has_target
                    && target_speed > AUTO_START_MIN_KMH
                    && !state.start_blocked
                    && !state.hold_auto_start
                    && !start_unanswered
                    && state.profile_sweep.is_none() =>
            {
                log::info!("Start asked for and not answered by the paused deck: sending it");
                state.handshake_step = HandshakeStep::Priming;
            }
            // Never for a program's own target: a program resumes a paused
            // belt only through a press (GO, SKIP, Engage: `kick_resume`). A
            // program raising its target (a heart rate zone trim, say) just as
            // the deck is paused at the treadmill must not resume it.
            // Nor while DECK_SWEEP runs: a sweep step that lands just after a
            // pause at the treadmill never resumes the belt.
            // Nor for a manual walk's rise nobody pressed (issue #311): the
            // target and `last_physical_speed` lag the deck by up to a poll, so
            // a Neural flow recovery or a call's restore in the same moment as
            // a pause at the treadmill, or a higher floor saved while paused,
            // looks like a rise. Only a speed set by hand since the deck last
            // reported a status other than Paused counts.
            MachineStatus::Paused
                if target_speed > self.last_physical_speed + STILL_KMH
                    && has_target
                    && source != TargetSource::Program
                    && state.speed_hand_epoch != state.hand_epoch_before_pause
                    && !state.start_blocked
                    && !state.hold_auto_start
                    && !start_unanswered
                    && state.profile_sweep.is_none() =>
            {
                state.handshake_step = HandshakeStep::Priming;
            }
            MachineStatus::Running if target_speed < STILL_KMH => {
                state.handshake_step = HandshakeStep::Priming;
                // Auto-resume needs the target above this, so it drops with the
                // belt, or resuming at the same speed would never trigger.
                self.last_physical_speed = 0.0;
                log::info!("Triggering Pause (Source: {})", source);
            }
            // The deck's countdown after a start or resume: it is already
            // starting, and refuses another Ready/Start or a target until it
            // runs. Stopping: nothing but polls (see `determine_next_packet`).
            MachineStatus::Starting | MachineStatus::Stopping => {}
            status if status.is_moving() && has_target && state.command_gap_passed(now) => {
                let (h_speed, h_inc) = calculate_hardware_bytes(
                    target_speed,
                    target_incline,
                    &state.calibration_points,
                    state.top_hw_speed(),
                );
                // New calibration points never move the belt by themselves.
                let h_speed = state.held_speed_byte().unwrap_or(h_speed);
                // Easy start holds a belt that just started below the target.
                let h_speed = state.easy_start_byte(h_speed, now);
                // Easy stop holds a belt easing down to stop below it.
                let h_speed = state.easy_stop_byte(h_speed, now);
                // A byte DECK_PROFILE knows the deck changes or refuses goes
                // out as the one it runs. The byte last sent is compared the
                // same way: after the deck took another byte for it, it is
                // already running the snapped one.
                let h_speed = state.deck_profile.snap(h_speed);
                let sent_speed = state.deck_profile.snap(self.last_sent_speed);
                // The same for the incline level.
                let h_inc = state.snap_incline_level(h_inc);
                let sent_incline = match self.last_sent_incline {
                    255 => 255,
                    l => state.deck_profile.snap_level(l),
                };
                self.last_physical_speed = target_speed;
                if h_speed != sent_speed || h_inc != sent_incline || state.resend_target {
                    state.press_unsent_since = None;
                    log::info!(
                        "SET -> Speed: {:.2}kmh (HW: {}), Incline: Level {} (HW: {}) [Source: {}]",
                        target_speed,
                        h_speed,
                        target_incline,
                        h_inc,
                        source
                    );
                    state.target_speed_changed = h_speed != self.last_sent_speed;
                    state.target_incline_changed = h_inc != self.last_sent_incline;
                    self.last_sent_speed = h_speed;
                    self.last_sent_incline = h_inc;
                    // A new target (not a resend of one the deck didn't move
                    // for) gets its own resends.
                    if !std::mem::take(&mut self.resending) {
                        self.target_resends = 0;
                        self.ignored_at = None;
                    }
                    state.target_refused = false;
                    state.target_pending = Some((h_speed, h_inc, now));
                    state.sent_speed_byte = Some(h_speed);
                    // The deck takes the app's speed and incline from here.
                    state.deck_set_speed = None;
                    state.deck_set_incline = None;
                    state.resend_target = false;
                    self.last_set_at = Some(now);
                    return Some(Packet {
                        bytes: protocol::control_packet(Control::Target, h_speed, h_inc),
                        kind: PacketKind::ControlSet,
                    });
                }
            }
            _ => {}
        }
        None
    }

    /// A speed set by hand that hasn't gone out within `PRESS_UNSENT_REPORT`:
    /// log once why, so a press that never reaches the deck explains itself.
    fn note_unsent(&self, state: &mut OrchestratorState, now: Instant, deck_start_pending: bool) {
        let Some(since) = state.press_unsent_since else {
            return;
        };
        if now.saturating_duration_since(since) < PRESS_UNSENT_REPORT {
            return;
        }
        state.press_unsent_since = None;
        let (speed, incline, source) = state.resolve_target();
        let why = if state.awaiting_first_packet {
            "no frame from the deck yet".to_string()
        } else if state.stop_requested {
            "a stop is in flight".to_string()
        } else if state.handshake_step != HandshakeStep::Idle {
            format!("handshake at {:?}", state.handshake_step)
        } else if deck_start_pending {
            "confirming a start at the treadmill".to_string()
        } else if !state.last_status.is_moving() {
            format!("deck {:?}", state.last_status)
        } else {
            let raw = state.speed_byte(speed);
            format!(
                "target byte {} (snapped {}) equals the last sent {} (snapped {}), resend {}",
                raw,
                state.deck_profile.snap(raw),
                self.last_sent_speed,
                state.deck_profile.snap(self.last_sent_speed),
                state.resend_target
            )
        };
        log::info!(
            "Speed press not sent after {} s: {why}; target {speed:.2} km/h, incline {incline} [{source}], deck {:.1} ({:?}), sweep {}",
            PRESS_UNSENT_REPORT.as_secs(),
            state.hardware_speed,
            state.last_status,
            state.profile_sweep.is_some()
        );
    }

    /// A status request when one is due. The session totals are brought up to
    /// date first.
    fn poll_packet(state: &mut OrchestratorState, now: Instant) -> Option<Packet> {
        // After a command, a poll waits the full gap as at the usual rate.
        if now.duration_since(state.last_poll_time) < state.poll_interval()
            || now.duration_since(state.last_cmd_time) < COMMAND_GAP.min(state.poll_interval())
            || now.duration_since(state.last_command_time) < COMMAND_GAP
        {
            return None;
        }
        state.update_physics();
        state.last_poll_time = now;
        Some(Packet {
            bytes: protocol::status_request(),
            kind: PacketKind::PollStatus,
        })
    }
}

// ---------------------------------------------------------------------------
// The deck's side of the seam: what the transport (the desktop's
// `bluetooth.rs`, the Android app through `ffi`) hands the state.
// ---------------------------------------------------------------------------

/// Take a decoded frame into the orchestrator. Gives the frame's footfalls,
/// for what reacts to a new step (GAIT_SYNC's count, `calibration::on_footfalls`).
pub fn apply_telemetry(
    state: &mut OrchestratorState,
    t: &crate::protocol::Telemetry,
) -> crate::footfall::Footfalls {
    state.take_status(t);
    state.hardware_speed = t.speed_kmh;
    state.hardware_incline = t.incline;
    state.hardware_time = t.time_sec;
    let found = state.take_footfalls(t);
    state.awaiting_first_packet = false;
    state.last_frame_at = Some(std::time::Instant::now());
    found
}

/// Set the manual intent (speed and/or incline) as the user's own change.
pub fn apply_manual_intent(state: &mut OrchestratorState, speed: Option<f32>, incline: Option<u8>) {
    state.set_intent(speed, incline, true);
}

// ---------------------------------------------------------------------------
// Speed and incline set by hand
// ---------------------------------------------------------------------------

/// Below this the engine treats a speed as "pause" on a still belt.
const PAUSE_BELOW_KMH: f32 = STILL_KMH;

/// Manual speed, held inside [calibrated min, calibrated max]. Below the
/// engine's pause threshold on a still belt means "stay still" (0). On a
/// moving belt it is held at the floor: a speed control never takes the belt
/// to 0, only Pause or Stop do (#177). The engine would bump a small positive
/// value up to the floor anyway; doing it here keeps the stored intent honest.
pub fn clamp_manual_speed(state: &OrchestratorState, kmh: f32) -> Result<f32, String> {
    if !kmh.is_finite() {
        return Err("Speed must be a finite number".to_string());
    }
    if kmh < PAUSE_BELOW_KMH {
        if !state.last_status.is_moving() {
            return Ok(0.0);
        }
        log::info!(
            "Speed {kmh:.2} km/h from set_speed (Live page slider or preset) on a moving belt: held at the floor {:.2} km/h, only Pause or Stop take the belt to 0",
            state.min_physical_speed()
        );
    }
    let max = state.to_physical_speed(state.top_hw_speed());
    // Snapped to a speed the deck runs (DECK_PROFILE), then kept in bounds.
    Ok(state
        .snap_speed(kmh.min(max).max(state.min_physical_speed()))
        .min(max))
}

/// A speed set by hand (the desktop's `Command::SetSpeed`), clamped
/// (`clamp_manual_speed`). The sim's scenarios set speeds through here too.
pub fn set_speed(state: &mut OrchestratorState, kmh: f32) -> Result<(), String> {
    let speed = clamp_manual_speed(state, kmh)?;
    log::info!("Speed set by hand: {speed:.2} km/h (asked {kmh:.2})");
    apply_manual_intent(state, Some(speed), None);
    Ok(())
}

pub fn clamp_incline_level(state: &OrchestratorState, level: u8) -> u8 {
    // Snapped to a level the deck runs (DECK_PROFILE), then kept in bounds.
    state.snap_incline_level(level.min(state.max_incline))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_speed_and_incline_clamping() {
        // min 0.6, max 12.0, no calibration
        let state = OrchestratorState {
            max_incline: 12,
            ..OrchestratorState::default()
        };

        assert_eq!(clamp_manual_speed(&state, 0.0).unwrap(), 0.0);
        assert_eq!(clamp_manual_speed(&state, 0.04).unwrap(), 0.0);
        assert_eq!(clamp_manual_speed(&state, -3.0).unwrap(), 0.0);
        assert_eq!(clamp_manual_speed(&state, 0.3).unwrap(), 0.6);
        assert_eq!(clamp_manual_speed(&state, 4.5).unwrap(), 4.5);
        assert_eq!(clamp_manual_speed(&state, 99.0).unwrap(), 12.0);
        assert!(clamp_manual_speed(&state, f32::NAN).is_err());

        // On a moving belt a speed control's lowest setting is the floor.
        let moving = OrchestratorState {
            last_status: crate::protocol::MachineStatus::Running,
            ..OrchestratorState::default()
        };
        assert_eq!(clamp_manual_speed(&moving, 0.0).unwrap(), 0.6);
        assert_eq!(clamp_manual_speed(&moving, -3.0).unwrap(), 0.6);
        assert_eq!(clamp_manual_speed(&moving, 0.04).unwrap(), 0.6);
        assert_eq!(clamp_manual_speed(&moving, 4.5).unwrap(), 4.5);

        assert_eq!(clamp_incline_level(&state, 5), 5);
        assert_eq!(clamp_incline_level(&state, 200), 12);
    }

    /// `min_speed` is hardware units: with a calibration the clamp holds a
    /// speed at the calibrated floor, which the deck gets as its floor byte.
    #[test]
    fn manual_speed_clamps_to_the_calibrated_floor() {
        let mut state = OrchestratorState::default();
        state.sync_config(&slow_floor_config());
        let floor = state.min_physical_speed();
        assert!((floor - 1.2).abs() < 1e-4, "{floor}");
        let kmh = clamp_manual_speed(&state, 0.8).unwrap();
        assert_eq!(kmh, floor);
        let byte = calculate_hardware_bytes(kmh, 0, &state.calibration_points, state.max_speed).0;
        assert_eq!(byte, 6, "the deck's floor byte (0.6 hardware km/h)");
        assert_eq!(clamp_manual_speed(&state, 3.0).unwrap(), 3.0);
    }

    #[test]
    fn session_saved_toast_has_speed_and_today() {
        assert_eq!(
            session_saved_message(1930, 1840.0, 6200.0),
            "SESSION SAVED · 32:10 · 1.84\u{a0}km · 3.4\u{a0}km/h · TODAY 6.20\u{a0}km"
        );
    }

    #[test]
    fn session_saved_toast_skips_speed_for_zero_duration() {
        assert_eq!(
            session_saved_message(0, 0.0, 1500.0),
            "SESSION SAVED · 0:00 · 0.00\u{a0}km · TODAY 1.50\u{a0}km"
        );
    }

    // Hand calculation, 75 kg at 4.0 km/h (S = 4000/60 = 66.667 m/min):
    //   level:   VO2 = 0.1*66.667 + 3.5            = 10.1667 mL/kg/min
    //            kcal/min = 10.1667 * 75 / 1000 * 5 = 3.8125  (228.75 kcal/h)
    //   10 %:    VO2 = 6.6667 + 1.8*66.667*0.10 + 3.5 = 6.6667 + 12.0 + 3.5 = 22.1667
    //            kcal/min = 22.1667 * 75 / 1000 * 5 = 8.3125  (498.75 kcal/h)
    #[test]
    fn walking_kcal_level_and_graded() {
        let level = walking_kcal(4.0, 0.0, 75.0, 60.0);
        assert!((level - 3.8125).abs() < 1e-6, "level: {level}");
        let graded = walking_kcal(4.0, 10.0, 75.0, 60.0);
        assert!((graded - 8.3125).abs() < 1e-6, "10%: {graded}");
        // Integrates linearly in time: one hour at 4 km/h level is 228.75 kcal.
        let hour = walking_kcal(4.0, 0.0, 75.0, 3600.0);
        assert!((hour - 228.75).abs() < 1e-4, "hour: {hour}");
    }

    #[test]
    fn walking_kcal_zero_and_clamps() {
        assert_eq!(walking_kcal(0.0, 5.0, 75.0, 1.0), 0.0);
        assert_eq!(walking_kcal(4.0, 5.0, 75.0, 0.0), 0.0);
        assert_eq!(walking_kcal(4.0, 5.0, 0.0, 1.0), 0.0);
        assert_eq!(walking_kcal(f64::NAN, 5.0, 75.0, 1.0), 0.0);
        // A negative grade counts as level.
        assert_eq!(
            walking_kcal(4.0, -8.0, 75.0, 60.0),
            walking_kcal(4.0, 0.0, 75.0, 60.0)
        );
        // Scales with body mass: 50 kg is two thirds of 75 kg.
        let light = walking_kcal(4.0, 0.0, 50.0, 60.0);
        assert!((light - 3.8125 * 2.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn update_physics_counts_calories_only_while_moving() {
        let mut state = OrchestratorState {
            hardware_speed: 4.0,
            hardware_incline: 0,
            last_status: MachineStatus::Running,
            ..Default::default()
        };
        let t0 = Instant::now();
        state.session.last_physics_update = Some(t0);
        state.set_test_now(t0 + Duration::from_secs(1));
        state.update_physics();
        // About one second at 3.8125 kcal/min = 0.0635 kcal.
        assert!(
            (state.session.calories - 0.0635).abs() < 0.005,
            "{}",
            state.session.calories
        );

        let mut paused = OrchestratorState {
            hardware_speed: 4.0,
            last_status: MachineStatus::Paused,
            ..Default::default()
        };
        paused.session.last_physics_update = Some(t0);
        paused.set_test_now(t0 + Duration::from_secs(1));
        paused.update_physics();
        assert_eq!(paused.session.calories, 0.0);
    }

    /// Ten one-second physics steps at `level` with the deck in `status`.
    fn walked_ten_seconds(level: u8, status: MachineStatus) -> OrchestratorState {
        let mut state = OrchestratorState {
            hardware_speed: 3.6,
            hardware_incline: level,
            last_status: status,
            ..Default::default()
        };
        let t0 = Instant::now();
        state.session.last_physics_update = Some(t0);
        for i in 1..=10 {
            state.set_test_now(t0 + Duration::from_secs(i));
            state.update_physics();
        }
        state
    }

    #[test]
    fn a_flat_walk_climbs_nothing() {
        let state = walked_ten_seconds(0, MachineStatus::Running);
        assert!(state.session.distance_meters > 0.0);
        assert_eq!(state.incline_pct(0), 0.0);
        assert_eq!(state.session.climb_m, 0.0);
    }

    #[test]
    fn a_walk_on_incline_climbs_its_distance_times_the_grade() {
        let state = walked_ten_seconds(5, MachineStatus::Running);
        let grade = state.incline_pct(5) as f64;
        assert!(grade > 0.0);
        let want = state.session.distance_meters * grade / 100.0;
        assert!(want > 0.0);
        assert!(
            (state.session.climb_m - want).abs() < 1e-9,
            "{} vs {want}",
            state.session.climb_m
        );
    }

    #[test]
    fn a_paused_belt_climbs_nothing() {
        let state = walked_ten_seconds(5, MachineStatus::Paused);
        assert_eq!(state.session.distance_meters, 0.0);
        assert_eq!(state.session.climb_m, 0.0);
    }

    /// A state the engine may drive: the deck has reported.
    fn reported() -> OrchestratorState {
        OrchestratorState {
            awaiting_first_packet: false,
            ..Default::default()
        }
    }

    /// An engine whose first sync has happened.
    fn synced() -> ProtocolEngine {
        ProtocolEngine {
            has_synced_reality: true,
            ..ProtocolEngine::new()
        }
    }

    #[test]
    fn test_handshake_progression() {
        let mut engine = synced();
        let mut state = reported();
        state.handshake_step = HandshakeStep::Priming;
        let now = Instant::now();

        let packet = engine
            .determine_next_packet(&mut state, now)
            .expect("ready");
        assert_eq!(packet.kind, PacketKind::HandshakeReady);
        assert_eq!(packet.bytes, protocol::control_packet(Control::Ready, 0, 0));
        assert_eq!(state.handshake_step, HandshakeStep::Starting);

        let packet = engine
            .determine_next_packet(&mut state, now + Duration::from_millis(500))
            .expect("start");
        assert_eq!(packet.kind, PacketKind::HandshakeStart);
        assert_eq!(packet.bytes, protocol::control_packet(Control::Start, 0, 0));
        assert_eq!(state.handshake_step, HandshakeStep::Idle);
    }

    #[test]
    fn the_handshake_waits_between_its_packets() {
        let mut engine = synced();
        let mut state = reported();
        state.handshake_step = HandshakeStep::Priming;
        let now = Instant::now();
        state.last_handshake_tx = Some(now);
        state.last_poll_time = now;
        // 100 ms after the last handshake packet: too soon to prime.
        assert_eq!(
            engine.determine_next_packet(&mut state, now + Duration::from_millis(100)),
            None
        );
        assert_eq!(state.handshake_step, HandshakeStep::Priming);
        let t = now + Duration::from_millis(150);
        assert_eq!(
            engine.determine_next_packet(&mut state, t).map(|p| p.kind),
            Some(PacketKind::HandshakeReady)
        );
        // The start needs 400 ms after the Ready.
        assert_eq!(
            engine.determine_next_packet(&mut state, t + Duration::from_millis(399)),
            None
        );
        assert_eq!(
            engine
                .determine_next_packet(&mut state, t + Duration::from_millis(400))
                .map(|p| p.kind),
            Some(PacketKind::HandshakeStart)
        );
    }

    #[test]
    fn a_handshake_on_a_running_belt_at_zero_target_pauses() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        state.manual_intent = Some(ControlIntent {
            speed: 0.0,
            incline: 0,
        });
        state.last_manual_interaction = Instant::now();
        let now = Instant::now();
        state.last_poll_time = now;
        // The zero target arms the handshake (no packet on that tick)...
        assert_eq!(engine.determine_next_packet(&mut state, now), None);
        assert_eq!(state.handshake_step, HandshakeStep::Priming);
        // ...which then pauses twice.
        let first = engine
            .determine_next_packet(&mut state, now + Duration::from_millis(50))
            .unwrap();
        assert_eq!(first.kind, PacketKind::HandshakePausePrime);
        assert_eq!(first.bytes, protocol::control_packet(Control::Pause, 0, 0));
        let second = engine
            .determine_next_packet(&mut state, now + Duration::from_millis(500))
            .unwrap();
        assert_eq!(second.kind, PacketKind::HandshakePause);
        assert_eq!(second.bytes, protocol::control_packet(Control::Pause, 0, 0));
    }

    #[test]
    fn test_first_sync_authority() {
        let mut engine = ProtocolEngine::new();
        let mut state = reported();
        // The deck is already at incline 12 and 5.0 km/h; no intent yet.
        state.hardware_incline = 12;
        state.hardware_speed = 5.0;
        state.last_status = MachineStatus::Running;
        let now = Instant::now();
        state.last_poll_time = now; // no poll this tick

        // The first tick only seeds.
        assert_eq!(engine.determine_next_packet(&mut state, now), None);
        assert!(engine.has_synced_reality);
        assert_eq!(engine.last_sent_incline, 12);
        assert_eq!(engine.last_sent_speed, 50);
        assert_eq!(state.manual_intent.unwrap().incline, 12);

        // The target now matches the deck, so nothing is sent.
        assert_eq!(
            engine.determine_next_packet(&mut state, now + Duration::from_millis(100)),
            None
        );
    }

    #[test]
    fn a_new_target_is_sent_once_as_a_control_set() {
        let mut engine = synced();
        engine.last_sent_speed = 30;
        engine.last_sent_incline = 0;
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        state.manual_intent = Some(ControlIntent {
            speed: 3.5,
            incline: 4,
        });
        state.last_manual_interaction = Instant::now();
        let now = Instant::now();
        state.last_poll_time = now;
        let p = engine.determine_next_packet(&mut state, now).unwrap();
        assert_eq!(p.kind, PacketKind::ControlSet);
        assert_eq!(p.bytes, protocol::control_packet(Control::Target, 35, 4));
        state.last_cmd_time = now;
        // Unchanged: not sent again.
        assert_eq!(
            engine.determine_next_packet(&mut state, now + Duration::from_millis(100)),
            None
        );
        assert!((engine.last_physical_speed - 3.5).abs() < 1e-6);
    }

    #[test]
    fn a_queued_pause_waits_for_the_command_gap() {
        let mut engine = synced();
        let mut state = reported();
        let now = Instant::now();
        state.last_cmd_time = now;
        state.last_poll_time = now;
        state.trigger_action(DeckAction::Pause);
        assert_eq!(
            engine.determine_next_packet(&mut state, now + Duration::from_millis(100)),
            None
        );
        assert_eq!(state.pending_control, Some(Control::Pause));
        let p = engine
            .determine_next_packet(&mut state, now + Duration::from_millis(150))
            .unwrap();
        assert_eq!(p.kind, PacketKind::AtomicAction);
        assert_eq!(p.bytes, protocol::control_packet(Control::Pause, 0, 0));
        assert_eq!(state.pending_control, None);
    }

    #[test]
    fn a_still_belt_is_polled_every_600_ms() {
        let mut engine = synced();
        let mut state = reported();
        let now = Instant::now();
        state.last_poll_time = now;
        assert_eq!(
            engine.determine_next_packet(&mut state, now + Duration::from_millis(599)),
            None
        );
        let p = engine
            .determine_next_packet(&mut state, now + Duration::from_millis(600))
            .unwrap();
        assert_eq!(p.kind, PacketKind::PollStatus);
        assert_eq!(p.bytes, protocol::status_request());
    }

    #[test]
    fn a_moving_belt_is_polled_every_150_ms_by_default() {
        let mut engine = synced();
        let mut state = OrchestratorState {
            awaiting_first_packet: false,
            last_status: MachineStatus::Running,
            hardware_speed: 3.0,
            ..Default::default()
        };
        assert_eq!(state.poll_interval(), POLL_EVERY);
        assert_eq!(state.poll_interval(), Duration::from_millis(150));
        let sent = drive(&mut engine, &mut state, Instant::now(), 20, |_, _| {});
        let polls: Vec<u64> = sent
            .iter()
            .filter(|(_, k)| *k == PacketKind::PollStatus)
            .map(|(ms, _)| *ms)
            .collect();
        assert!(polls.len() >= 5, "{polls:?}");
        assert!(polls.windows(2).all(|w| w[1] - w[0] == 150), "{polls:?}");
    }

    /// A running deck, with POLL_RATE at `ms`.
    fn polling_at(ms: u32) -> OrchestratorState {
        let mut state = OrchestratorState {
            awaiting_first_packet: false,
            last_status: MachineStatus::Running,
            hardware_speed: 3.0,
            ..Default::default()
        };
        state.set_poll_every(ms).unwrap();
        state
    }

    /// Drive the engine on 50 ms ticks from `t0` for `ticks`, writing what it
    /// sends as the worker does; `at` runs before each tick. The writes, ms
    /// from `t0`.
    fn drive(
        engine: &mut ProtocolEngine,
        state: &mut OrchestratorState,
        t0: Instant,
        ticks: u64,
        mut at: impl FnMut(u64, &mut OrchestratorState),
    ) -> Vec<(u64, PacketKind)> {
        let mut sent = vec![];
        for i in 0..ticks {
            let ms = i * 50;
            let now = t0 + Duration::from_millis(ms);
            at(ms, state);
            if let Some(p) = engine.determine_next_packet(state, now) {
                state.note_written(p.kind, now);
                sent.push((ms, p.kind));
            }
        }
        sent
    }

    #[test]
    fn poll_rate_polls_faster_only_while_the_belt_moves() {
        let mut state = polling_at(150);
        assert_eq!(state.poll_interval(), Duration::from_millis(150));
        // Winding down after a pause or stop still moves the belt.
        for status in [MachineStatus::Paused, MachineStatus::Stopping] {
            state.last_status = status;
            assert_eq!(
                state.poll_interval(),
                Duration::from_millis(150),
                "{status:?}"
            );
        }
        state.hardware_speed = 0.0;
        assert_eq!(state.poll_interval(), POLL_STILL, "paused and still");
        state.last_status = MachineStatus::Stopped;
        assert_eq!(state.poll_interval(), POLL_STILL);
        state.last_status = MachineStatus::Starting;
        assert_eq!(
            state.poll_interval(),
            Duration::from_millis(150),
            "counting down"
        );

        // A still belt polls every 600 ms whatever was picked.
        let mut engine = synced();
        let mut still = polling_at(50);
        still.last_status = MachineStatus::Stopped;
        still.hardware_speed = 0.0;
        let polls: Vec<u64> = drive(&mut engine, &mut still, Instant::now(), 40, |_, _| {})
            .into_iter()
            .map(|(ms, _)| ms)
            .collect();
        assert_eq!(polls, vec![0, 600, 1200, 1800]);
    }

    #[test]
    fn poll_rate_runs_the_poll_every_tick_at_50_ms() {
        let mut engine = synced();
        let mut state = polling_at(50);
        let sent = drive(&mut engine, &mut state, Instant::now(), 20, |_, _| {});
        // Adopting the running belt sends its target first; the polls wait
        // the full gap after that command, then go every tick.
        assert_eq!(sent[0], (0, PacketKind::ControlSet));
        let polls: Vec<u64> = sent[1..]
            .iter()
            .map(|&(ms, k)| {
                assert_eq!(k, PacketKind::PollStatus);
                ms
            })
            .collect();
        assert_eq!(polls, (3..20).map(|i| i * 50).collect::<Vec<u64>>());
    }

    #[test]
    fn fast_polls_never_hold_a_command_back_and_commands_keep_their_gap() {
        let mut engine = synced();
        let mut state = polling_at(50);
        // A pause asked for at 500 ms, and again at once after it went out.
        let sent = drive(&mut engine, &mut state, Instant::now(), 30, |ms, s| {
            if ms == 500 || (ms > 500 && s.pending_control.is_none() && ms < 600) {
                s.trigger_action(DeckAction::Pause);
            }
        });
        let commands: Vec<u64> = sent
            .iter()
            .filter(|(_, k)| *k == PacketKind::AtomicAction)
            .map(|(ms, _)| *ms)
            .collect();
        assert_eq!(commands[0], 500, "the next tick, polls or not");
        assert_eq!(commands[1], 650, "the full gap after the first command");
        // A poll waits the full gap after a command, then polls go on.
        let after: Vec<u64> = sent
            .iter()
            .filter(|(ms, k)| *k == PacketKind::PollStatus && *ms > 650)
            .map(|(ms, _)| *ms)
            .collect();
        assert_eq!(after.first(), Some(&800));
        assert!(sent.windows(2).all(|w| w[1].0 - w[0].0 >= 50));
    }

    #[test]
    fn poll_rate_takes_only_the_offered_intervals() {
        let mut state = OrchestratorState::default();
        assert_eq!(state.poll_every_ms(), 150, "the usual rate at every start");
        for ms in POLL_CHOICES_MS {
            state.set_poll_every(ms).unwrap();
            assert_eq!(state.poll_every_ms(), ms);
        }
        for bad in [0, 10, 49, 75, 200, 1000] {
            let err = state.set_poll_every(bad).unwrap_err();
            assert!(
                err.contains("150 ms, 100 ms, 50 ms, 300 ms, 600 ms"),
                "{err}"
            );
        }
        assert_eq!(state.poll_every_ms(), 600, "a refused rate changes nothing");
        assert_eq!(POLL_CHOICES_MS[0] as u128, POLL_EVERY.as_millis());
    }

    #[test]
    fn at_the_usual_rates_a_command_waits_the_gap_after_a_poll() {
        let mut engine = synced();
        let mut state = polling_at(150);
        let t0 = Instant::now();
        state.last_poll_time = t0;
        state.note_written(PacketKind::PollStatus, t0);
        state.trigger_action(DeckAction::Pause);
        assert_eq!(
            engine.determine_next_packet(&mut state, t0 + Duration::from_millis(100)),
            None
        );
        let p = engine
            .determine_next_packet(&mut state, t0 + Duration::from_millis(150))
            .unwrap();
        assert_eq!(p.kind, PacketKind::AtomicAction);
    }

    #[test]
    fn nothing_but_polls_before_the_first_frame() {
        let mut engine = ProtocolEngine::new();
        let mut state = OrchestratorState {
            manual_intent: Some(ControlIntent {
                speed: 3.0,
                incline: 0,
            }),
            handshake_step: HandshakeStep::Priming,
            ..Default::default()
        };
        let sent = kinds(&mut engine, &mut state, Instant::now(), 40);
        assert!(
            sent.iter().all(|k| *k == PacketKind::PollStatus),
            "{sent:?}"
        );
        assert!(!engine.has_synced_reality);
    }

    /// Drive the engine like the protocol worker does (50 ms ticks, stamping
    /// last_cmd_time on every send) and count what goes out.
    fn run_ticks(
        engine: &mut ProtocolEngine,
        state: &mut OrchestratorState,
        start: Instant,
        ticks: u64,
    ) -> (usize, usize) {
        let sent = kinds(engine, state, start, ticks);
        let count = |k: PacketKind| sent.iter().filter(|s| **s == k).count();
        (
            count(PacketKind::AtomicAction),
            count(PacketKind::PollStatus),
        )
    }

    /// Kinds of the packets sent over `ticks` 50 ms ticks from `start`.
    #[test]
    fn a_pause_stays_a_pause_when_the_deck_reports_paused_mid_handshake() {
        let mut engine = ProtocolEngine::new();
        engine.has_synced_reality = true;
        let mut state = OrchestratorState {
            awaiting_first_packet: false,
            hold_auto_start: false,
            last_status: MachineStatus::Running,
            hardware_speed: 3.0,
            handshake_step: HandshakeStep::Priming,
            ..Default::default()
        };
        let t0 = Instant::now();
        // A pause just asked for by hand: target zero, inside the lockout.
        state.manual_intent = Some(ControlIntent {
            speed: 0.0,
            incline: 0,
        });
        state.last_manual_interaction = t0;
        let first = engine.determine_next_packet(&mut state, t0).map(|p| p.kind);
        assert_eq!(first, Some(PacketKind::HandshakePausePrime));
        state.last_cmd_time = t0;
        // The deck answers the first packet before the second goes out.
        state.last_status = MachineStatus::Paused;
        let rest = kinds(&mut engine, &mut state, t0 + Duration::from_millis(50), 20);
        assert!(rest.contains(&PacketKind::HandshakePause), "{rest:?}");
        assert!(!rest.contains(&PacketKind::HandshakeStart), "{rest:?}");
    }

    fn kinds(
        engine: &mut ProtocolEngine,
        state: &mut OrchestratorState,
        start: Instant,
        ticks: u64,
    ) -> Vec<PacketKind> {
        let mut out = vec![];
        for i in 0..ticks {
            let now = start + Duration::from_millis(50 * i);
            state.set_test_now(now);
            if let Some(packet) = engine.determine_next_packet(state, now) {
                state.last_cmd_time = now;
                out.push(packet.kind);
            }
        }
        out
    }

    #[test]
    fn an_unanswered_engage_gives_up_after_eight_seconds() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Stopped;

        let t0 = Instant::now();
        state.trigger_action(DeckAction::Start);
        assert!(state.start_requested_at.is_some());

        // The deck stays Stopped (screen off): start is tried while we wait...
        let sent = kinds(&mut engine, &mut state, t0, 170);
        assert!(sent.contains(&PacketKind::HandshakeStart), "{sent:?}");
        // ...then given up, and never re-sent by the auto-start.
        assert!(state.start_requested_at.is_none());
        assert!(state.start_blocked);
        let later = kinds(
            &mut engine,
            &mut state,
            t0 + Duration::from_millis(8_500),
            400,
        );
        assert!(
            !later.iter().any(|k| k.label().starts_with("HANDSHAKE")),
            "{later:?}"
        );
        assert_eq!(state.handshake_step, HandshakeStep::Idle);
        assert!(later.contains(&PacketKind::PollStatus));

        // Engage again, 30 s in: tried again.
        state.set_test_now(t0 + Duration::from_secs(30));
        state.trigger_action(DeckAction::Start);
        assert!(!state.start_blocked);
        assert_eq!(state.start_requested_at, Some(t0 + Duration::from_secs(30)));
        let again = kinds(&mut engine, &mut state, t0 + Duration::from_secs(30), 40);
        assert!(again.contains(&PacketKind::HandshakeStart), "{again:?}");
    }

    #[test]
    fn a_deck_started_by_hand_clears_the_block() {
        let mut state = reported();
        state.start_blocked = true;
        state.last_status = MachineStatus::Running;
        state.check_start_watch(Instant::now());
        assert!(!state.start_blocked);
    }

    #[test]
    fn an_answered_engage_clears_the_watch() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Stopped;
        let t0 = Instant::now();
        state.trigger_action(DeckAction::Start);
        kinds(&mut engine, &mut state, t0, 20);
        state.last_status = MachineStatus::Starting;
        kinds(&mut engine, &mut state, t0 + Duration::from_secs(1), 2);
        assert!(state.start_requested_at.is_none());
        assert!(!state.start_blocked);
    }

    #[test]
    fn neural_flow_eases_a_manual_walk_and_a_hand_change_wins() {
        let mut state = OrchestratorState {
            focus_stability_enabled: true,
            neural_floor_pct: 80.0,
            last_status: MachineStatus::Running,
            manual_intent: Some(ControlIntent {
                speed: 4.0,
                incline: 0,
            }),
            ..Default::default()
        };
        let t0 = Instant::now();
        let ms0 = 1_000_000u64;
        for s in 0..60u64 {
            state.update_neural_flow(4, false, t0 + Duration::from_secs(s), ms0 + s * 1000);
        }
        let (slowed, _, _) = state.resolve_target();
        assert!((3.2 - 1e-3..4.0).contains(&slowed), "{slowed}");
        assert!(state.neural_changed_at.is_some());
        // The user sets 4.5: it applies at once, unslowed.
        crate::engine::apply_manual_intent(&mut state, Some(4.5), None);
        assert!((state.resolve_target().0 - 4.5).abs() < 1e-4);
        assert!(state.neural_changed_at.is_none());
        // Quiet mode moves the base without counting as a hand change.
        let epoch = state.speed_hand_epoch;
        state.set_intent(Some(2.0), None, false);
        assert_eq!(state.speed_hand_epoch, epoch);
    }

    #[test]
    fn stop_is_reissued_slowly_and_does_not_starve_polling() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;

        let start = Instant::now() + Duration::from_secs(1);
        state.trigger_action(DeckAction::Stop);

        // 5 s of wind-down with the deck still reporting Running.
        let (stops, polls) = run_ticks(&mut engine, &mut state, start, 100);
        assert!((4..=6).contains(&stops), "stop sent {} times in 5s", stops);
        assert!(polls >= 4, "only {} status polls in 5s", polls);
        assert!(state.stop_requested);

        // Deck reports the belt at rest: the stop is released and not re-sent.
        state.last_status = MachineStatus::Stopped;
        state.hardware_speed = 0.0;
        let later = start + Duration::from_secs(5);
        let (stops, _) = run_ticks(&mut engine, &mut state, later, 40);
        assert_eq!(stops, 0);
        assert!(!state.stop_requested);
    }

    #[test]
    fn a_stop_sends_the_stop_packet_and_clears_every_intent() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        state.manual_intent = Some(ControlIntent {
            speed: 3.0,
            incline: 2,
        });
        state.program_intent = Some(ControlIntent {
            speed: 3.0,
            incline: 2,
        });
        state.handshake_step = HandshakeStep::Priming;
        state.trigger_action(DeckAction::Stop);
        assert_eq!((state.manual_intent, state.program_intent), (None, None));
        assert_eq!(state.handshake_step, HandshakeStep::Idle);
        let p = engine
            .determine_next_packet(&mut state, Instant::now() + Duration::from_secs(1))
            .unwrap();
        assert_eq!(p.kind, PacketKind::AtomicAction);
        assert_eq!(p.bytes, protocol::control_packet(Control::Stop, 0, 0));
    }

    #[test]
    fn stop_gives_up_if_the_deck_never_confirms() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;

        let start = Instant::now() + Duration::from_secs(1);
        state.trigger_action(DeckAction::Stop);
        run_ticks(&mut engine, &mut state, start, 20 * 25); // 25 s
        assert!(!state.stop_requested);
    }

    /// A safety stop (DEADMAN_SWITCH, Lights out) never gives up while the
    /// deck reports the belt running (#480): past `STOP_TIMEOUT` it is marked
    /// ignored and still goes out once a second, the hold on automatic starts
    /// stays, and the deck reporting the belt still ends it.
    #[test]
    fn a_safety_stop_keeps_going_while_the_deck_reports_the_belt_running() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;

        let start = Instant::now() + Duration::from_secs(1);
        state.safety_stop(start);
        // 19 s: an ordinary stop in flight.
        run_ticks(&mut engine, &mut state, start, 20 * 19);
        assert!(state.stop_requested && !state.stop_ignored);
        // 30 s in: ignored, and the Stop still goes out once a second.
        run_ticks(
            &mut engine,
            &mut state,
            start + Duration::from_secs(19),
            20 * 11,
        );
        assert!(state.stop_requested && state.stop_ignored);
        let later = start + Duration::from_secs(30);
        let (stops, polls) = run_ticks(&mut engine, &mut state, later, 20 * 10);
        assert!((9..=11).contains(&stops), "{stops} stops in 10 s");
        assert!(polls >= 8, "only {polls} polls in 10 s");
        assert!(state.hold_auto_start, "nothing may start the belt");
        assert_eq!(state.handshake_step, HandshakeStep::Idle);

        // The deck obeys at last: released, and nothing more is sent.
        state.last_status = MachineStatus::Stopped;
        state.hardware_speed = 0.0;
        let later = start + Duration::from_secs(40);
        let (stops, _) = run_ticks(&mut engine, &mut state, later, 40);
        assert_eq!(stops, 0);
        assert!(!state.stop_requested && !state.safety_stop_in_flight && !state.stop_ignored);
        assert!(state.hold_auto_start);
    }

    /// A press that drives the belt ends a safety stop the deck is ignoring:
    /// the queued Stop is dropped and none goes out again. A user's own stop
    /// is not ended by it (END and DUMP bring their own stop).
    #[test]
    fn a_press_ends_a_safety_stop_but_not_a_users_stop() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        let start = Instant::now() + Duration::from_secs(1);
        state.safety_stop(start);
        run_ticks(&mut engine, &mut state, start, 20 * 25);
        assert!(state.stop_ignored);
        state.pending_control = Some(Control::Stop);
        state.user_took_over();
        assert!(!state.stop_requested && !state.safety_stop_in_flight && !state.stop_ignored);
        assert_eq!(state.pending_control, None);
        let later = start + Duration::from_secs(25);
        let (stops, _) = run_ticks(&mut engine, &mut state, later, 20 * 10);
        assert_eq!(stops, 0, "no Stop after the press");

        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        state.trigger_action(DeckAction::Stop);
        state.user_took_over();
        assert!(state.stop_requested, "a user's stop stays");
    }

    /// The link going voids a safety stop like any stop in flight.
    #[test]
    fn a_dropped_link_ends_a_safety_stop_in_flight() {
        let mut engine = synced();
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        let start = Instant::now() + Duration::from_secs(1);
        state.safety_stop(start);
        run_ticks(&mut engine, &mut state, start, 20 * 25);
        assert!(state.stop_ignored);
        state.reset_connection();
        assert!(!state.stop_requested && !state.safety_stop_in_flight && !state.stop_ignored);
    }

    #[test]
    fn toggle_start_pauses_a_moving_belt_and_starts_a_still_one() {
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.trigger_action(DeckAction::ToggleStart);
        assert_eq!(state.pending_control, Some(Control::Pause));
        assert_eq!(state.handshake_step, HandshakeStep::Idle);

        let mut state = reported();
        state.last_status = MachineStatus::Paused;
        state.trigger_action(DeckAction::ToggleStart);
        assert_eq!(state.pending_control, None);
        assert_eq!(state.handshake_step, HandshakeStep::Priming);
        // A start is never below the slowest speed.
        assert_eq!(
            state.manual_intent.map(|i| i.speed),
            Some(state.min_physical_speed())
        );
    }

    /// The belt's floor is `min_speed` in hardware units; with a calibration
    /// whose scale isn't 1 the physical floor differs, and every clamp must
    /// land on the deck's own floor byte, not below it (issue #61).
    #[test]
    fn the_speed_floor_is_the_deck_floor_through_the_calibration() {
        let mut state = reported();
        state.sync_config(&slow_floor_config());
        let floor = state.min_physical_speed();
        assert!((floor - 1.2).abs() < 1e-4, "{floor}");
        let floor_byte = (state.min_speed * 10.0).round() as u8;
        assert_eq!(floor_byte, 6);
        let byte = |s: &OrchestratorState, kmh: f32| {
            calculate_hardware_bytes(kmh, 0, &s.calibration_points, s.max_speed).0
        };
        assert_eq!(byte(&state, floor), floor_byte);

        // A positive speed under the floor is sent as the floor byte.
        state.manual_intent = Some(ControlIntent {
            speed: 0.8,
            incline: 0,
        });
        let (target, _, _) = state.resolve_target();
        assert_eq!(target, floor);
        assert_eq!(byte(&state, target), floor_byte);

        // Engage on a still belt starts at the floor, and the engage preview
        // never shows less.
        state.manual_intent = Some(ControlIntent {
            speed: 1.0,
            incline: 0,
        });
        state.last_status = MachineStatus::Paused;
        state.trigger_action(DeckAction::ToggleStart);
        assert_eq!(state.manual_intent.map(|i| i.speed), Some(floor));
        state.manual_intent = None;
        state.engage_speed = Some(0.9);
        assert_eq!(state.engage_preview().map(|i| i.speed), Some(floor));
    }

    #[test]
    fn deck_actions_round_trip_their_names() {
        for a in DeckAction::ALL {
            assert_eq!(DeckAction::parse(a.as_str()), Some(a));
        }
        assert_eq!(
            DeckAction::parse("toggle-start"),
            Some(DeckAction::ToggleStart)
        );
        assert_eq!(DeckAction::parse("toggle-automation"), None);
        assert_eq!(DeckAction::parse(""), None);
    }

    #[test]
    fn the_manual_intent_wins_only_during_the_lockout() {
        let now = Instant::now();
        let manual = ControlIntent {
            speed: 3.0,
            incline: 1,
        };
        let program = ControlIntent {
            speed: 4.0,
            incline: 2,
        };
        let mut state = OrchestratorState {
            manual_intent: Some(manual),
            program_intent: Some(program),
            ..reported()
        };
        state.last_manual_interaction = now;
        assert_eq!(
            state.resolve_base(now + Duration::from_millis(4_999)),
            (3.0, 1, TargetSource::Manual)
        );
        assert_eq!(
            state.resolve_base(now + MANUAL_LOCKOUT),
            (4.0, 2, TargetSource::Program)
        );
        state.program_intent = None;
        assert_eq!(
            state.resolve_base(now + MANUAL_LOCKOUT),
            (3.0, 1, TargetSource::ManualIdle)
        );
        state.manual_intent = None;
        assert_eq!(state.resolve_base(now), (0.0, 0, TargetSource::Unset));
        state.program_intent = Some(program);
        assert_eq!(state.resolve_base(now), (4.0, 2, TargetSource::Program));
        assert_eq!(TargetSource::Unset.to_string(), "NONE");
    }

    #[test]
    fn a_dropout_mid_walk_keeps_the_session() {
        let mut state = reported();
        state.last_status = MachineStatus::Running;
        state.manual_intent = Some(ControlIntent {
            speed: 3.0,
            incline: 0,
        });
        state.session.active_session_id = Some(9);
        state.session.last_physics_update = Some(Instant::now());
        state.reset_connection();
        assert!(state.awaiting_first_packet);
        assert_eq!(state.last_status, MachineStatus::Running);
        assert_eq!(state.session.active_session_id, Some(9));
        assert!(state.manual_intent.is_some());

        // Not moving: everything starts over.
        let mut state = reported();
        state.last_status = MachineStatus::Paused;
        state.manual_intent = Some(ControlIntent {
            speed: 3.0,
            incline: 0,
        });
        state.session.active_session_id = Some(9);
        state.session.last_physics_update = Some(Instant::now());
        state.reset_connection();
        assert_eq!(state.last_status, MachineStatus::Stopped);
        assert_eq!(state.session.active_session_id, None);
        assert!(state.manual_intent.is_none());
    }

    fn saved(start: i64, end: i64, strava: Option<&str>) -> Session {
        Session {
            id: Some(1),
            start_time: start,
            end_time: end,
            duration_seconds: 0,
            distance_meters: 0.0,
            raw_distance_meters: 0.0,
            calories: 0.0,
            steps: 0.0,
            raw_steps: 0.0,
            estimated_steps: 0.0,
            avg_speed: 0.0,
            raw_avg_speed: 0.0,
            avg_incline: 0.0,
            strava_id: strava.map(String::from),
            neural_heat: 0.0,
            neural_ticks: 0,
            last_hardware_time: 0,
            hardware_time_offset: 0,
            avg_heart_rate: None,
            max_heart_rate: None,
            program_name: None,
            program_runs: Vec::new(),
            climb_m: 0.0,
            avg_cadence: None,
            backed_up: false,
            from_device: None,
        }
    }

    /// A belt the deck reports as running, with no session open.
    fn belt_running() -> OrchestratorState {
        OrchestratorState {
            last_status: MachineStatus::Running,
            ..reported()
        }
    }

    const TOTALS: ConnectTotals = ConnectTotals {
        time_s: 600,
        distance_m: 500.0,
        steps: 700.0,
        calories: 30.0,
    };

    #[test]
    fn a_claimed_opening_keeps_every_other_path_from_opening_a_session() {
        let mut state = belt_running();
        assert!(state.should_start_session());
        let ticket = state.claim_session_open();
        // The worker loop and the status listener both ask; neither opens.
        assert!(!state.should_start_session());
        assert!(state.finish_session_open(ticket, 41));
        assert_eq!(state.session.active_session_id, Some(41));
        assert!(!state.should_start_session());
    }

    #[test]
    fn a_row_that_lands_after_the_belt_stopped_is_not_used() {
        let mut state = belt_running();
        let ticket = state.claim_session_open();
        state.last_status = MachineStatus::Stopped;
        assert!(!state.finish_session_open(ticket, 41));
        assert_eq!(state.session.active_session_id, None);
        // The opening is free again for the next walk.
        state.last_status = MachineStatus::Running;
        assert!(state.should_start_session());
    }

    #[test]
    fn a_row_from_before_a_reconnect_is_not_used() {
        let mut state = belt_running();
        let old = state.claim_session_open();
        state.reset_connection();
        state.last_status = MachineStatus::Running;
        let new = state.claim_session_open();
        assert!(!state.finish_session_open(old, 41), "the old link's row");
        assert!(!state.should_start_session(), "the new opening still holds");
        assert!(state.finish_session_open(new, 42));
        assert_eq!(state.session.active_session_id, Some(42));
    }

    #[test]
    fn a_failed_row_write_frees_the_opening() {
        let mut state = belt_running();
        let ticket = state.claim_session_open();
        assert!(state.release_session_open(ticket));
        assert!(state.should_start_session());
    }

    #[test]
    fn the_connect_decision_asks_the_database_once_and_only_for_a_running_deck() {
        let mut idle = belt_running();
        assert_eq!(idle.begin_session_on_connect(RESUME_MARGIN_S), None);
        // Left to `should_start_session` once walking starts.
        assert!(idle.should_start_session());

        let mut state = belt_running();
        let ticket = state
            .begin_session_on_connect(600)
            .expect("asks the database");
        assert!(!state.should_start_session(), "held while it is asked");
        assert_eq!(
            state.begin_session_on_connect(600),
            None,
            "once per connection"
        );
        let row = ConnectRow {
            id: 7,
            latest: None,
            created: true,
            heart_rate: Default::default(),
            cadence: Default::default(),
        };
        assert_eq!(
            state.finish_session_on_connect(ticket, Ok(row), TOTALS),
            None
        );
        assert_eq!(state.session.active_session_id, Some(7));
        assert_eq!(state.session.duration_seconds, 600);
        assert_eq!(state.session.raw_distance_meters, 500.0);
        // A walk first met already running: the deck's total is all there
        // is, with the estimate beside it (500 m at the default stride).
        assert_eq!(state.session.steps, 700.0);
        assert_eq!(state.session.raw_steps, 700.0);
        let estimate = 500.0 * 100.0 / DEFAULT_STRIDE_CM as f64;
        assert!((state.session.estimated_steps - estimate).abs() < 0.01);

        // The same on a deck that counts nothing: the estimate is recorded.
        let mut state = belt_running();
        let ticket = state.begin_session_on_connect(600).unwrap();
        let row = ConnectRow {
            id: 8,
            latest: None,
            created: true,
            heart_rate: Default::default(),
            cadence: Default::default(),
        };
        let no_counter = ConnectTotals {
            steps: 0.0,
            ..TOTALS
        };
        state.finish_session_on_connect(ticket, Ok(row), no_counter);
        assert!((state.session.steps - estimate).abs() < 0.01);
        assert_eq!(state.session.raw_steps, 0.0);

        let mut kept = belt_running();
        kept.session.active_session_id = Some(3);
        assert_eq!(kept.begin_session_on_connect(600), None, "a kept session");
    }

    const HR_SO_FAR: persistence::HeartRateTotals = persistence::HeartRateTotals {
        sum: 1_200,
        count: 10,
        max: Some(131),
    };

    const CADENCE_SO_FAR: persistence::CadenceTotals = persistence::CadenceTotals {
        sum: 9_600,
        count: 100,
        max: Some(104),
    };

    #[test]
    fn the_connect_decision_resumes_the_saved_walk() {
        let mut state = belt_running();
        let ticket = state.begin_session_on_connect(600).unwrap();
        let mut prior = saved(0, 0, None);
        prior.id = Some(5);
        prior.duration_seconds = 300;
        prior.program_name = Some("Brisk".to_string());
        prior.program_runs = vec![crate::programs::ProgramRan {
            id: Some(5),
            name: "Brisk".to_string(),
        }];
        prior.climb_m = 12.5;
        prior.steps = 410.0;
        prior.raw_steps = 440.0;
        prior.estimated_steps = 395.0;
        let row = ConnectRow {
            id: 5,
            latest: Some(prior),
            created: false,
            heart_rate: HR_SO_FAR,
            cadence: CADENCE_SO_FAR,
        };
        assert_eq!(
            state.finish_session_on_connect(ticket, Ok(row), TOTALS),
            None
        );
        assert_eq!(state.session.active_session_id, Some(5));
        assert_eq!(state.session.moving_seconds, 300.0);
        assert_eq!(state.session.program_name.as_deref(), Some("Brisk"));
        assert_eq!(state.session.program_runs[0].id, Some(5));
        assert_eq!(
            state.session.heart_rate, HR_SO_FAR,
            "the saved heart rate carries on"
        );
        assert_eq!(state.session.climb_m, 12.5, "ALTITUDE_GAIN carries on");
        assert_eq!(
            state.session.cadence, CADENCE_SO_FAR,
            "the saved cadence carries on"
        );
        assert_eq!(state.session_record(5).avg_cadence, Some(96));
        // The steps carry on from the saved walk, never from the deck's
        // running total (700), and the walk stays counted by the deck.
        let s = &state.session;
        assert_eq!(
            (s.steps, s.raw_steps, s.estimated_steps),
            (410.0, 440.0, 395.0)
        );
        assert!(s.deck_counted);
        let t0 = Instant::now();
        state.set_test_now(t0);
        state.take_footfalls(&step_frame(700));
        state.set_test_now(t0 + Duration::from_millis(700));
        state.take_footfalls(&step_frame(701));
        assert_eq!(
            (state.session.steps, state.session.raw_steps),
            (411.0, 441.0)
        );
    }

    /// A running status frame whose step counter reads `steps`.
    fn step_frame(steps: u16) -> protocol::Telemetry {
        protocol::Telemetry {
            status: MachineStatus::Running,
            status_code: 3,
            status_known: true,
            speed_kmh: 3.0,
            incline: 0,
            time_sec: 60,
            distance_km: 0.05,
            calories: 1.0,
            steps,
        }
    }

    /// Frames 700 ms apart from `t0 + start_ms`, the counter reading each of
    /// `counts` in turn.
    fn feed_frames(state: &mut OrchestratorState, t0: Instant, start_ms: u64, counts: &[u16]) {
        for (i, count) in counts.iter().enumerate() {
            state.set_test_now(t0 + Duration::from_millis(start_ms + 700 * i as u64));
            state.take_footfalls(&step_frame(*count));
        }
    }

    /// The first walk on a connection runs on the estimate until the deck's
    /// counter has shown it counts; then the estimate so far is swapped for
    /// the deck's count, and the walk follows the deck from there.
    #[test]
    fn a_walk_takes_the_decks_count_once_the_counter_is_live() {
        let mut state = belt_running();
        state.hardware_speed = 3.0;
        let t0 = Instant::now();
        state.set_test_now(t0);
        state.take_footfalls(&step_frame(0));
        state.start_session(1);
        assert!(!state.session.deck_counted);
        // 1.4 s of belt with two counts: still the estimate.
        state.set_test_now(t0 + Duration::from_millis(700));
        state.update_physics();
        feed_frames(&mut state, t0, 700, &[1]);
        state.set_test_now(t0 + Duration::from_millis(1400));
        state.update_physics();
        feed_frames(&mut state, t0, 1400, &[2]);
        let estimate = state.session.estimated_steps;
        assert!(estimate > 1.0, "{estimate}");
        assert_eq!(state.session.steps, estimate);
        assert_eq!(state.session.raw_steps, 2.0);
        // The third counting frame makes the counter live.
        feed_frames(&mut state, t0, 2100, &[3]);
        assert!(state.session.deck_counted);
        assert_eq!(state.session.steps, 3.0);
        // From here the estimate runs beside the count, not into it.
        state.set_test_now(t0 + Duration::from_millis(2800));
        state.update_physics();
        assert_eq!(state.session.steps, 3.0);
        assert!(state.session.estimated_steps > estimate);
        // A reset (3 to 0) adds nothing; a double adds to the deck's count only.
        feed_frames(&mut state, t0, 2800, &[0]);
        for (ms, count) in [(3300, 0), (3500, 1), (3600, 2)] {
            state.set_test_now(t0 + Duration::from_millis(ms));
            state.take_footfalls(&step_frame(count));
        }
        assert_eq!((state.session.steps, state.session.raw_steps), (4.0, 5.0));

        // The next walk on this connection counts from its first step.
        state.stop_session();
        state.start_session(2);
        assert!(state.session.deck_counted);
        state.set_test_now(t0 + Duration::from_millis(4600));
        state.update_physics();
        assert_eq!(state.session.steps, 0.0, "an empty belt counts nothing");
        assert!(state.session.estimated_steps > 0.0);
    }

    /// A deck whose counter never moves keeps the estimate, as before.
    #[test]
    fn a_deck_that_counts_nothing_records_the_estimate() {
        let mut state = belt_running();
        state.hardware_speed = 3.0;
        let t0 = Instant::now();
        state.set_test_now(t0);
        state.take_footfalls(&step_frame(0));
        state.start_session(1);
        for i in 1..=20u64 {
            state.set_test_now(t0 + Duration::from_millis(700 * i));
            state.update_physics();
            state.take_footfalls(&step_frame(0));
        }
        let s = &state.session;
        assert!(!s.deck_counted);
        assert!(s.steps > 10.0, "{}", s.steps);
        assert_eq!(s.steps, s.estimated_steps);
        assert_eq!(s.raw_steps, 0.0);
        let row = state.session_record(1);
        assert_eq!(
            (row.steps, row.raw_steps, row.estimated_steps),
            (s.steps, 0.0, s.estimated_steps)
        );
    }

    /// A treadmill whose counter proved live before: the first walk after a
    /// connection counts the deck's steps from its first step, with no swap
    /// when the counter goes live. The safety live rule still waits.
    #[test]
    fn a_known_live_deck_counts_the_first_walk_from_the_first_step() {
        let mut state = belt_running();
        state.hardware_speed = 3.0;
        state
            .deck_steps_known_live
            .load(crate::footfall::known_live_key_for("AABB"), true);
        let t0 = Instant::now();
        state.set_test_now(t0);
        state.take_footfalls(&step_frame(0));
        state.start_session(1);
        assert!(state.session.deck_counted && state.session.deck_on_trust);
        // 10 s of belt with nobody on it: the estimate climbs, the steps don't.
        for i in 1..=14u64 {
            state.set_test_now(t0 + Duration::from_millis(700 * i));
            state.update_physics();
            state.take_footfalls(&step_frame(0));
        }
        assert!(state.session.estimated_steps > 10.0);
        assert_eq!(state.session.steps, 0.0);
        // The first steps count one by one; going live changes nothing.
        let mut seen = Vec::new();
        for (i, count) in (1..=5u16).enumerate() {
            state.set_test_now(t0 + Duration::from_millis(10_500 + 700 * i as u64));
            state.update_physics();
            state.take_footfalls(&step_frame(count));
            seen.push(state.session.steps);
            assert!(!state.footfall.live() || i >= 2);
        }
        assert_eq!(seen, vec![1.0, 2.0, 3.0, 4.0, 5.0]);
        assert!(state.footfall.live());
        assert!(state.session.deck_counted && !state.session.deck_on_trust);
        assert_eq!(
            state.deck_steps_known_live.take_unsaved(),
            None,
            "already known"
        );
    }

    /// A counter that goes live is remembered for the treadmill, once.
    #[test]
    fn a_counter_going_live_is_remembered() {
        let mut state = belt_running();
        state
            .deck_steps_known_live
            .load(crate::footfall::known_live_key_for("AABB"), false);
        let t0 = Instant::now();
        feed_frames(&mut state, t0, 0, &[0, 1, 2]);
        assert_eq!(state.deck_steps_known_live.take_unsaved(), None);
        feed_frames(&mut state, t0, 2100, &[3, 4]);
        assert_eq!(
            state.deck_steps_known_live.take_unsaved(),
            Some(("deckStepsLive:AABB".into(), true))
        );
        assert_eq!(state.deck_steps_known_live.take_unsaved(), None);
    }

    /// A remembered counter that stays still for KNOWN_LIVE_FROZEN of running
    /// belt is forgotten: the walk swaps back to the estimate and goes on as
    /// on a deck never seen counting, and the counter going live after all
    /// swaps it to the deck's count again.
    #[test]
    fn a_known_live_counter_that_stays_still_falls_back_to_the_estimate() {
        let mut state = belt_running();
        state.hardware_speed = 3.0;
        state
            .deck_steps_known_live
            .load(crate::footfall::known_live_key_for("AABB"), true);
        let t0 = Instant::now();
        state.set_test_now(t0);
        state.take_footfalls(&step_frame(7));
        state.start_session(1);
        // One count (a quirk, not live), then a still counter.
        state.set_test_now(t0 + Duration::from_millis(700));
        state.update_physics();
        state.take_footfalls(&step_frame(8));
        assert_eq!(state.session.steps, 1.0);
        let frozen_ms = crate::footfall::KNOWN_LIVE_FROZEN.as_millis() as u64;
        let mut ms = 700;
        while ms < 700 + frozen_ms - 700 {
            ms += 700;
            state.set_test_now(t0 + Duration::from_millis(ms));
            state.update_physics();
            state.take_footfalls(&step_frame(8));
        }
        assert!(state.session.deck_counted, "not yet");
        ms += 700;
        state.set_test_now(t0 + Duration::from_millis(ms));
        state.update_physics();
        state.take_footfalls(&step_frame(8));
        let s = &state.session;
        assert!(!s.deck_counted && !s.deck_on_trust);
        assert!(
            (s.steps - s.estimated_steps).abs() < 0.01,
            "{} {}",
            s.steps,
            s.estimated_steps
        );
        assert!(!state.deck_steps_known_live.get());
        assert_eq!(
            state.deck_steps_known_live.take_unsaved(),
            Some(("deckStepsLive:AABB".into(), false))
        );
        // The counter goes live after all: the walk takes the deck's count.
        feed_frames(&mut state, t0, ms + 700, &[9, 10, 11]);
        assert!(state.session.deck_counted);
        assert_eq!(state.session.steps, 4.0);
        assert!(state.deck_steps_known_live.get());
    }

    /// The link drops mid-walk and comes back: the walk stays counted by the
    /// deck while the live rule starts over, the steps taken meanwhile count,
    /// and a deck switched off and on (its counter back at 0) loses nothing.
    #[test]
    fn a_reconnect_mid_walk_keeps_the_steps_counted() {
        let mut state = belt_running();
        let t0 = Instant::now();
        state.set_test_now(t0);
        state.take_footfalls(&step_frame(10));
        state.start_session(1);
        state.session.last_physics_update = Some(t0);
        feed_frames(&mut state, t0, 700, &[11, 12, 13, 14]);
        assert_eq!(state.session.steps, 4.0);
        state.set_test_now(t0 + Duration::from_secs(4));
        state.session.last_physics_update = Some(state.now());
        state.reset_connection();
        assert_eq!(state.session.active_session_id, Some(1));
        assert!(!state.footfall.live() && state.session.deck_counted);
        feed_frames(&mut state, t0, 6000, &[17, 18]);
        assert_eq!(state.session.steps, 8.0);
        // Off and on: the counter restarts from 0.
        state.session.last_physics_update = Some(state.now());
        state.reset_connection();
        feed_frames(&mut state, t0, 20_000, &[0, 1, 2]);
        assert_eq!((state.session.steps, state.session.raw_steps), (10.0, 10.0));
    }

    #[test]
    fn a_connect_row_from_before_a_reconnect_is_dropped_only_when_new() {
        let mut state = belt_running();
        let ticket = state.begin_session_on_connect(600).unwrap();
        state.reset_connection();
        let created = ConnectRow {
            id: 8,
            latest: None,
            created: true,
            heart_rate: Default::default(),
            cadence: Default::default(),
        };
        assert_eq!(
            state.finish_session_on_connect(ticket, Ok(created), TOTALS),
            Some(8)
        );
        assert_eq!(state.session.active_session_id, None);

        let mut state = belt_running();
        let ticket = state.begin_session_on_connect(600).unwrap();
        state.reset_connection();
        let resumed = ConnectRow {
            id: 5,
            latest: None,
            created: false,
            heart_rate: Default::default(),
            cadence: Default::default(),
        };
        // A saved walk is never deleted.
        assert_eq!(
            state.finish_session_on_connect(ticket, Ok(resumed), TOTALS),
            None
        );

        let mut state = belt_running();
        let ticket = state.begin_session_on_connect(600).unwrap();
        let failed = state.finish_session_on_connect(ticket, Err("disk".into()), TOTALS);
        assert_eq!(failed, None);
        assert!(
            state.should_start_session(),
            "a failed write frees the opening"
        );
    }

    #[test]
    fn resume_only_matches_the_decks_current_workout() {
        let hour = 3_600_000;
        let midnight = 1_000 * hour;
        let now = midnight + 15 * hour;
        // Saved 10 min ago, deck has been going 20 min: same walk.
        assert!(resumable(
            &saved(now - hour, now - 600_000, None),
            1200,
            now,
            midnight
        ));
        // Last saved yesterday evening: new walk even though the deck is counting.
        assert!(!resumable(
            &saved(midnight - 3 * hour, midnight - 2 * hour, None),
            1200,
            now,
            midnight
        ));
        // Earlier today but long before this workout (+2 h pause slack) began.
        assert!(!resumable(
            &saved(now - 6 * hour, now - 5 * hour, None),
            1200,
            now,
            midnight
        ));
        // Already on Strava: never extend it.
        assert!(!resumable(
            &saved(now - hour, now - 600_000, Some("42")),
            1200,
            now,
            midnight
        ));
    }

    /// Cadence comes from the deck's steps with the belt running: frames
    /// 700 ms apart with a step each are 86 steps a minute, whatever the belt
    /// speed; a paused belt or a counter that isn't live shows none.
    #[test]
    fn deck_cadence_comes_from_the_steps_while_the_belt_runs() {
        let mut state = belt_running();
        state.hardware_speed = 5.0;
        let t0 = Instant::now();
        let counts: Vec<u16> = (0..=30).collect();
        feed_frames(&mut state, t0, 0, &counts);
        let spm = state.deck_cadence_spm();
        assert_eq!(spm, Some(86), "{spm:?}");
        state.last_status = MachineStatus::Paused;
        assert_eq!(state.deck_cadence_spm(), None);
        state.last_status = MachineStatus::Running;
        state.reset_connection();
        assert_eq!(state.deck_cadence_spm(), None, "a new link");

        // A deck that counts nothing: none, never speed over stride.
        let mut flat = belt_running();
        feed_frames(&mut flat, t0, 0, &[0; 30]);
        assert_eq!(flat.deck_cadence_spm(), None);
    }

    /// Each sample's cadence feeds the walk's average.
    #[test]
    fn session_record_writes_the_running_cadence() {
        let mut state = OrchestratorState::default();
        assert_eq!(state.session_record(1).avg_cadence, None);
        for spm in [Some(100), None, Some(105)] {
            state.session.cadence.add(spm);
        }
        assert_eq!(state.session_record(1).avg_cadence, Some(103));
        state.start_session(2);
        assert_eq!(state.session_record(2).avg_cadence, None);
    }

    #[test]
    fn session_record_writes_the_running_heart_rate() {
        let mut state = OrchestratorState::default();
        assert_eq!(state.session_record(1).avg_heart_rate, None);
        // A resumed walk's saved totals, then two new seconds and a drop.
        state.session.heart_rate = persistence::HeartRateTotals {
            sum: 229,
            count: 2,
            max: Some(131),
        };
        for bpm in [Some(105), None, Some(120)] {
            state.session.heart_rate.add(bpm);
        }
        let row = state.session_record(1);
        assert_eq!(
            (row.avg_heart_rate, row.max_heart_rate),
            (Some(114), Some(131))
        );
        // A new session starts from nothing.
        state.start_session(2);
        let row = state.session_record(2);
        assert_eq!((row.avg_heart_rate, row.max_heart_rate), (None, None));
    }

    #[test]
    fn session_averages_use_session_time_and_moving_incline() {
        let mut state = OrchestratorState::default();
        state.session.duration_seconds = 1800;
        state.session.distance_meters = 1500.0;
        state.session.raw_distance_meters = 1650.0;
        // 10 min at 4% and 20 min at 7% of moving time -> 6%.
        state.session.moving_seconds = 1800.0;
        state.session.incline_pct_seconds = 600.0 * 4.0 + 1200.0 * 7.0;
        let (speed, raw, incline) = state.session_averages();
        assert!((speed - 3.0).abs() < 1e-4);
        assert!((raw - 3.3).abs() < 1e-4);
        assert!((incline - 6.0).abs() < 1e-4);

        // Nothing walked yet: zeros, not NaN.
        assert_eq!(
            OrchestratorState::default().session_averages(),
            (0.0, 0.0, 0.0)
        );
    }

    fn point(speed: f32, stride: f32, scale: f32) -> CalibrationPoint {
        CalibrationPoint {
            speed,
            stride_length_cm: stride,
            distance_scale: scale,
            runs: 1,
            stride_runs: 0,
            stride_only: false,
            learned_walks: 0,
        }
    }

    #[test]
    fn test_speed_scaling_clamped() {
        let points = vec![point(1.0, 0.0, 1.0), point(10.0, 0.0, 2.0)];
        // Physical 10.0 sits past the last point (physical 5.0), so scale 2.0:
        // hardware 20.0, clamped to the 12.0 maximum, byte 120.
        let (raw, _) = calculate_hardware_bytes(10.0, 0, &points, 12.0);
        assert_eq!(raw, 120);
    }

    #[test]
    fn hardware_bytes_interpolate_the_scale() {
        // Hardware 2.0 is 2.0 km/h (scale 1.0), hardware 5.0 is 4.0 (5.0 / 1.25).
        let points = vec![point(5.0, 70.0, 1.25), point(2.0, 60.0, 1.0)];
        assert_eq!(calculate_hardware_bytes(2.0, 3, &points, 12.0), (20, 3));
        assert_eq!(calculate_hardware_bytes(4.0, 3, &points, 12.0), (50, 3));
        // Between them the scale runs along the hardware axis, as in
        // `to_physical_speed`: hardware 3.3 has scale 1.1, so 3.0 km/h.
        assert_eq!(calculate_hardware_bytes(3.0, 3, &points, 12.0).0, 33);
        // Below the first point the first scale holds.
        assert_eq!(calculate_hardware_bytes(1.0, 0, &points, 12.0).0, 10);
        // No calibration: tenths of km/h, clamped.
        assert_eq!(calculate_hardware_bytes(3.46, 0, &[], 12.0).0, 35);
        assert_eq!(calculate_hardware_bytes(30.0, 0, &[], 12.0).0, 120);
        assert_eq!(calculate_hardware_bytes(-1.0, 0, &[], 12.0).0, 0);
    }

    #[test]
    fn physical_speed_and_stride_follow_the_calibration() {
        let mut state = OrchestratorState::default();
        let config = persistence::AppConfig {
            calibration_points: vec![point(5.0, 70.0, 1.25), point(2.0, 60.0, 1.0)],
            ..Default::default()
        };
        state.sync_config(&config);
        assert_eq!(state.sorted_points[0].speed, 2.0);
        assert!((state.to_physical_speed(2.0) - 2.0).abs() < 1e-5);
        assert!((state.to_physical_speed(5.0) - 4.0).abs() < 1e-5);
        // Past the table (12.0 + headroom) the curve is computed directly.
        assert!((state.to_physical_speed(20.0) - 16.0).abs() < 1e-4);
        // Stride: by physical speed, held at the ends, interpolated between.
        assert_eq!(state.calculate_stride_length(1.0), 60.0);
        assert_eq!(state.calculate_stride_length(9.0), 70.0);
        assert!((state.calculate_stride_length(3.0) - 65.0).abs() < 1e-4);
        assert_eq!(
            OrchestratorState::default().calculate_stride_length(3.0),
            DEFAULT_STRIDE_CM
        );
        assert_eq!(OrchestratorState::default().to_physical_speed(3.3), 3.3);
    }

    /// HOLD_JACK (#676): a held press repeats only on a running belt with no
    /// stop, pause or wait for GO on its way.
    #[test]
    fn a_held_repeat_is_taken_only_while_the_belt_runs() {
        let mut state = OrchestratorState {
            manual_intent: Some(ControlIntent {
                speed: 3.0,
                incline: 2,
            }),
            ..Default::default()
        };
        let before = state.manual_intent;
        for status in [
            MachineStatus::Stopped,
            MachineStatus::Starting,
            MachineStatus::Paused,
            MachineStatus::Stopping,
        ] {
            state.last_status = status;
            assert!(
                !state.trigger_held_repeat(DeckAction::SpeedUp),
                "{status:?}"
            );
            assert!(
                !state.trigger_held_repeat(DeckAction::InclineUp),
                "{status:?}"
            );
            assert_eq!(state.manual_intent, before, "{status:?}");
        }
        state.last_status = MachineStatus::Running;
        assert!(!state.trigger_held_repeat(DeckAction::Start));
        assert!(!state.trigger_held_repeat(DeckAction::Stop));
        assert!(state.trigger_held_repeat(DeckAction::InclineUp));
        assert_eq!(state.manual_intent.unwrap().incline, 3);
        state.pending_control = Some(Control::Pause);
        assert!(!state.held_press_may_repeat());
        state.pending_control = None;
        state.stop_requested = true;
        assert!(!state.held_press_may_repeat());
        state.stop_requested = false;
        assert!(state.held_press_may_repeat());
    }

    #[test]
    fn speed_nudges_move_the_hardware_byte_by_one() {
        let mut state = OrchestratorState::default();
        let config = persistence::AppConfig {
            calibration_points: vec![point(2.0, 60.0, 0.9), point(8.0, 70.0, 0.9)],
            ..Default::default()
        };
        state.sync_config(&config);
        state.manual_intent = Some(ControlIntent {
            speed: 3.0,
            incline: 0,
        });
        let byte = |s: &OrchestratorState| {
            calculate_hardware_bytes(
                s.manual_intent.unwrap().speed,
                0,
                &s.calibration_points,
                s.max_speed,
            )
            .0
        };
        let before = byte(&state);
        state.trigger_action(DeckAction::SpeedUp);
        assert_eq!(byte(&state), before + 1);
        state.trigger_action(DeckAction::SpeedDown);
        state.trigger_action(DeckAction::SpeedDown);
        assert_eq!(byte(&state), before - 1);
        state.trigger_action(DeckAction::InclineUp);
        assert_eq!(state.manual_intent.unwrap().incline, 1);
        state.trigger_action(DeckAction::InclineDown);
        state.trigger_action(DeckAction::InclineDown);
        assert_eq!(state.manual_intent.unwrap().incline, 0);
    }

    /// The curve from issue #60: its physical speeds go up, then down, then
    /// up again (hardware 1.5 reads faster than hardware 2.0).
    fn non_monotonic_calibration(max_speed: f32) -> persistence::AppConfig {
        persistence::AppConfig {
            calibration_points: vec![
                point(0.6, 50.0, 0.6 / 1.46),
                point(1.5, 60.0, 1.5 / 4.84),
                point(2.0, 65.0, 2.0 / 2.97),
            ],
            max_speed,
            ..Default::default()
        }
    }

    fn monotonic_calibration(max_speed: f32) -> persistence::AppConfig {
        persistence::AppConfig {
            calibration_points: vec![point(1.0, 50.0, 0.8), point(4.0, 70.0, 0.95)],
            max_speed,
            ..Default::default()
        }
    }

    /// The byte the transmit path sends for the current manual intent.
    fn manual_byte(s: &OrchestratorState) -> u8 {
        calculate_hardware_bytes(
            s.manual_intent.map_or(0.0, |i| i.speed),
            0,
            &s.calibration_points,
            s.max_speed,
        )
        .0
    }

    /// From still, the first speed-up press goes to the Min speed setting
    /// and every later one up a byte until the top speed, and every
    /// speed-down press down a byte until the Min speed setting, whatever the
    /// curve: a byte below it is sent as the Min speed, so a press there
    /// would do nothing and leave the next up press dead.
    #[test]
    fn speed_nudges_step_every_byte_from_the_floor_to_max_and_back() {
        for config in [
            non_monotonic_calibration(5.0),
            monotonic_calibration(5.0),
            persistence::AppConfig {
                max_speed: 5.0,
                ..Default::default()
            },
        ] {
            let mut state = OrchestratorState::default();
            state.sync_config(&config);
            let max_byte = (state.max_speed * 10.0).round() as u8;
            let min_byte = (state.min_speed * 10.0).round() as u8;
            assert_eq!(manual_byte(&state), 0);
            state.trigger_action(DeckAction::SpeedUp);
            let mut byte = manual_byte(&state);
            assert_eq!(byte, min_byte, "first press from still: {config:?}");
            for _ in min_byte..max_byte {
                state.trigger_action(DeckAction::SpeedUp);
                let next = manual_byte(&state);
                assert_eq!(next, byte + 1, "up from byte {byte}: {config:?}");
                byte = next;
            }
            state.trigger_action(DeckAction::SpeedUp);
            assert_eq!(manual_byte(&state), max_byte, "held at the top");
            for _ in min_byte..max_byte {
                state.trigger_action(DeckAction::SpeedDown);
                let next = manual_byte(&state);
                assert_eq!(next + 1, byte, "down from byte {byte}: {config:?}");
                byte = next;
            }
            state.trigger_action(DeckAction::SpeedDown);
            assert_eq!(manual_byte(&state), min_byte, "held at the Min speed");
        }
    }

    /// A moving belt whose intent sits under the floor runs the floor: a
    /// down press holds it there and an up press steps one byte above it.
    /// Neither ever takes the intent to 0, which would pause the belt.
    #[test]
    fn a_press_on_a_moving_belt_never_goes_below_the_floor() {
        let mut state = OrchestratorState::default();
        state.sync_config(&persistence::AppConfig::default());
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 0.6;
        let floor = (state.min_speed * 10.0).round() as u8;
        let below = |s: &mut OrchestratorState| {
            s.manual_intent = Some(ControlIntent {
                speed: s.physical_for_byte(2, 0),
                incline: 0,
            })
        };
        below(&mut state);
        for _ in 0..4 {
            state.trigger_action(DeckAction::SpeedDown);
            assert_eq!(manual_byte(&state), floor);
            assert!(state.resolve_target().0 >= state.min_physical_speed());
        }
        below(&mut state);
        state.trigger_action(DeckAction::SpeedUp);
        assert_eq!(manual_byte(&state), floor + 1);
    }

    /// Forward (hardware to km/h) and inverse (km/h to hardware) lookups
    /// agree: a byte's km/h is sent as that byte.
    #[test]
    fn the_inverse_speed_lookup_undoes_the_forward_one() {
        for config in [non_monotonic_calibration(5.0), monotonic_calibration(12.0)] {
            let mut state = OrchestratorState::default();
            state.sync_config(&config);
            let max_byte = (state.max_speed * 10.0).round() as u8;
            for byte in 0..=max_byte {
                let phys = state.to_physical_speed(byte as f32 / 10.0);
                let back =
                    calculate_hardware_bytes(phys, 0, &state.calibration_points, state.max_speed).0;
                assert_eq!(back, byte, "byte {byte} -> {phys} km/h -> {back}");
            }
        }
    }

    #[test]
    fn a_tilt_calibration_change_applies_without_a_reconnect() {
        let mut state = reported();
        state.sync_config(&persistence::AppConfig::default());
        assert_eq!(state.incline_pct(4), 4.0);
        let config = persistence::AppConfig {
            tilt_multiplier: 0.5,
            incline_offset: 1.0,
            ..Default::default()
        };
        state.sync_config(&config);
        assert_eq!(state.tilt_multiplier, 0.5);
        assert_eq!(state.incline_offset, 1.0);
        assert_eq!(state.incline_pct(4), 3.0);
    }

    /// Mid-walk, a new tilt or offset relabels the deck's level; the incline
    /// byte (and so the deck) stays where it is.
    #[test]
    fn a_tilt_change_mid_walk_sends_nothing_new() {
        let mut engine = synced();
        engine.last_sent_speed = 30;
        engine.last_sent_incline = 4;
        let mut state = reported();
        state.sync_config(&persistence::AppConfig::default());
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        state.hardware_incline = 4;
        state.manual_intent = Some(ControlIntent {
            speed: 3.0,
            incline: 4,
        });
        let now = Instant::now();
        state.last_poll_time = now;
        assert_eq!(engine.determine_next_packet(&mut state, now), None);

        state.sync_config(&persistence::AppConfig {
            tilt_multiplier: 0.5,
            incline_offset: 1.0,
            ..Default::default()
        });
        let later = now + Duration::from_millis(200);
        state.last_poll_time = later;
        assert_eq!(engine.determine_next_packet(&mut state, later), None);
        assert_eq!(engine.last_sent_incline, 4);
        let (_, level, _) = state.resolve_target();
        assert_eq!(level, 4);
        // The same level, shown in the new calibration: 4 * 0.5 + 1.0.
        assert_eq!(state.incline_pct(level), 3.0);
    }

    // -----------------------------------------------------------------------
    // The belt never starts by itself after a restart or reconnect
    // -----------------------------------------------------------------------

    /// A calibration whose two directions disagree by a byte between points.
    fn skewed_calibration() -> persistence::AppConfig {
        persistence::AppConfig {
            calibration_points: vec![point(1.0, 50.0, 0.6), point(4.0, 70.0, 0.9)],
            ..Default::default()
        }
    }

    /// Take one status frame, as the status listener does.
    fn frame(state: &mut OrchestratorState, status: MachineStatus, hw_speed: f32, incline: u8) {
        state.last_status = status;
        state.hardware_speed = hw_speed;
        state.hardware_incline = incline;
        state.awaiting_first_packet = false;
    }

    /// Anything sent that would move the belt: a start or resume handshake,
    /// or a new speed or incline.
    fn moves_belt(sent: &[PacketKind]) -> bool {
        sent.iter().any(|k| {
            matches!(
                k,
                PacketKind::HandshakeReady | PacketKind::HandshakeStart | PacketKind::ControlSet
            )
        })
    }

    #[test]
    fn the_physical_speed_for_a_byte_maps_back_to_that_byte() {
        for config in [persistence::AppConfig::default(), skewed_calibration()] {
            let mut state = OrchestratorState::default();
            state.sync_config(&config);
            for byte in 0..=120u8 {
                let phys = state.physical_for_byte(byte, 0);
                let back = calculate_hardware_bytes(phys, 0, &state.calibration_points, 12.0).0;
                assert_eq!(back, byte, "byte {byte} -> {phys} km/h -> {back}");
            }
        }
    }

    /// A running belt at a hand-set 3.0 km/h on the default (uncalibrated)
    /// curve: byte 30.
    fn running_at_three() -> OrchestratorState {
        let mut state = OrchestratorState::default();
        state.sync_config(&persistence::AppConfig::default());
        frame(&mut state, MachineStatus::Running, 3.0, 0);
        state.manual_intent = Some(ControlIntent {
            speed: 3.0,
            incline: 0,
        });
        state
    }

    /// Issue #167: new points on a running belt keep the byte the old curve
    /// sent, through a second change too, until a press, even to the same km/h.
    #[test]
    fn a_new_curve_keeps_a_running_belts_byte_until_a_press() {
        let mut state = running_at_three();
        state.sync_config(&skewed_calibration());
        assert_ne!(
            state.speed_byte(3.0),
            30,
            "the new curve sends another byte"
        );
        assert_eq!(state.held_speed_byte(), Some(30));
        state.set_calibration_points(vec![point(4.0, 70.0, 0.5)]);
        assert_eq!(state.held_speed_byte(), Some(30), "the first byte stays");
        // The same settings again change nothing.
        let points = state.calibration_points.clone();
        state.set_calibration_points(points);
        assert_eq!(state.held_speed_byte(), Some(30));

        state.note_hand_speed(state.now());
        assert_eq!(state.held_speed_byte(), None, "a press to the same speed");
        state.release_stale_curve_hold();
        assert_eq!(state.curve_hold, None);
    }

    #[test]
    fn a_new_curve_applies_at_once_to_a_still_or_paused_belt() {
        for status in [MachineStatus::Stopped, MachineStatus::Paused] {
            let mut state = running_at_three();
            state.last_status = status;
            state.sync_config(&skewed_calibration());
            assert_eq!(state.curve_hold, None, "{status:?}");
        }
        // A belt that pauses after the change drops the hold.
        let mut state = running_at_three();
        state.sync_config(&skewed_calibration());
        state.last_status = MachineStatus::Paused;
        assert_eq!(state.held_speed_byte(), None);
    }

    /// The transmit path sends the held byte, and a new target sends the new
    /// curve's byte for it.
    #[test]
    fn the_held_byte_is_sent_until_the_target_changes() {
        let mut state = running_at_three();
        state.hold_auto_start = false;
        let mut engine = ProtocolEngine::new();
        engine.last_sent_speed = 30;
        engine.last_sent_incline = 0;
        let now = state.now() + Duration::from_secs(10);
        state.sync_config(&skewed_calibration());
        let sent = kinds(&mut engine, &mut state, now, 200);
        assert!(!moves_belt(&sent), "{sent:?}");

        state.manual_intent = Some(ControlIntent {
            speed: 3.5,
            incline: 0,
        });
        let sent = kinds(&mut engine, &mut state, now + Duration::from_secs(20), 200);
        assert!(sent.contains(&PacketKind::ControlSet), "{sent:?}");
        assert_eq!(engine.last_sent_speed, state.speed_byte(3.5));
        assert_eq!(state.curve_hold, None);
    }

    /// The app restarts (an update, say) while the belt keeps going: the new
    /// connection adopts the belt and sends it nothing but status polls, past
    /// the manual lockout, whatever the calibration.
    #[test]
    fn a_restart_adopts_a_moving_belt_without_sending_it_anything() {
        for config in [persistence::AppConfig::default(), skewed_calibration()] {
            for hw in [1.2_f32, 2.5, 3.0, 4.4] {
                let mut state = OrchestratorState::default();
                state.sync_config(&config);
                state.reset_connection();
                assert!(state.hold_auto_start);
                frame(&mut state, MachineStatus::Running, hw, 3);
                let mut engine = ProtocolEngine::new();
                let sent = kinds(&mut engine, &mut state, Instant::now(), 200);
                assert!(
                    sent.iter().all(|k| *k == PacketKind::PollStatus),
                    "{hw} km/h: {sent:?}"
                );
                assert!(!state.hold_auto_start, "a moving belt releases the hold");
                let intent = state.manual_intent.unwrap();
                assert_eq!(intent.incline, 3);
                let byte = calculate_hardware_bytes(
                    intent.speed,
                    3,
                    &state.calibration_points,
                    state.max_speed,
                )
                .0;
                assert_eq!(byte, (hw * 10.0).round() as u8);
            }
        }
    }

    /// A dropout mid-walk keeps the intent; the belt is still running at it on
    /// the reconnect, so nothing is sent.
    #[test]
    fn a_dropout_reconnect_to_the_same_walk_sends_nothing() {
        let mut state = reported();
        state.sync_config(&skewed_calibration());
        let speed = state.physical_for_byte(30, 2);
        state.manual_intent = Some(ControlIntent { speed, incline: 2 });
        state.last_status = MachineStatus::Running;
        state.hardware_speed = 3.0;
        state.session.last_physics_update = Some(Instant::now());
        state.reset_connection();
        frame(&mut state, MachineStatus::Running, 3.0, 2);
        let mut engine = ProtocolEngine::new();
        let sent = kinds(&mut engine, &mut state, Instant::now(), 200);
        assert!(
            sent.iter().all(|k| *k == PacketKind::PollStatus),
            "{sent:?}"
        );
    }

    /// The belt stopped or paused while the link was down (the treadmill's own
    /// buttons): the intent kept from the dropout must not start it again, and
    /// neither may a paused deck that still reports its speed. Engage does.
    #[test]
    fn a_stale_intent_never_starts_a_still_belt_after_a_reconnect() {
        for (status, hw) in [
            (MachineStatus::Paused, 0.0),
            (MachineStatus::Paused, 3.0),
            (MachineStatus::Stopped, 0.0),
        ] {
            let mut state = reported();
            state.manual_intent = Some(ControlIntent {
                speed: 3.0,
                incline: 0,
            });
            state.last_status = MachineStatus::Running;
            state.session.last_physics_update = Some(Instant::now());
            state.reset_connection();
            assert!(state.manual_intent.is_some(), "the dropout kept the intent");
            frame(&mut state, status, hw, 0);
            let mut engine = ProtocolEngine::new();
            let t0 = Instant::now();
            let sent = kinds(&mut engine, &mut state, t0, 200);
            assert!(!moves_belt(&sent), "{status:?} {hw}: {sent:?}");
            assert_eq!(state.handshake_step, HandshakeStep::Idle);

            state.trigger_action(DeckAction::Start);
            state.start_requested_at = Some(t0 + Duration::from_secs(10));
            let sent = kinds(&mut engine, &mut state, t0 + Duration::from_secs(10), 20);
            assert!(
                sent.contains(&PacketKind::HandshakeStart),
                "{status:?}: {sent:?}"
            );
        }

        // A fresh start (no intent kept) on a paused deck reporting its speed.
        let mut state = OrchestratorState::default();
        state.reset_connection();
        frame(&mut state, MachineStatus::Paused, 3.0, 0);
        let mut engine = ProtocolEngine::new();
        let sent = kinds(&mut engine, &mut state, Instant::now(), 200);
        assert!(!moves_belt(&sent), "{sent:?}");
    }

    /// A start half-sent when the link dropped is not finished on the reconnect.
    #[test]
    fn a_handshake_in_flight_is_dropped_by_a_reconnect() {
        let mut state = reported();
        state.handshake_step = HandshakeStep::Starting;
        state.reset_connection();
        assert_eq!(state.handshake_step, HandshakeStep::Idle);
        frame(&mut state, MachineStatus::Stopped, 0.0, 0);
        let sent = kinds(&mut synced(), &mut state, Instant::now(), 40);
        assert!(!moves_belt(&sent), "{sent:?}");
    }

    /// Setting a speed by hand on a still belt starts it, as before.
    #[test]
    fn a_speed_set_by_hand_after_a_reconnect_starts_the_belt() {
        let mut state = OrchestratorState::default();
        state.reset_connection();
        frame(&mut state, MachineStatus::Stopped, 0.0, 0);
        let mut engine = ProtocolEngine::new();
        let t0 = Instant::now();
        assert!(!moves_belt(&kinds(&mut engine, &mut state, t0, 40)));
        crate::engine::apply_manual_intent(&mut state, Some(3.0), None);
        assert!(!state.hold_auto_start);
        let sent = kinds(&mut engine, &mut state, t0 + Duration::from_secs(3), 40);
        assert!(sent.contains(&PacketKind::HandshakeStart), "{sent:?}");
    }

    /// A speed nudge on a still belt is a speed set by hand: it starts the
    /// belt, one step up from the target shown (here 0, so straight to the
    /// min speed, #176).
    #[test]
    fn a_speed_nudge_on_a_still_belt_starts_it() {
        for status in [MachineStatus::Stopped, MachineStatus::Paused] {
            let mut state = reported();
            frame(&mut state, status, 0.0, 1);
            state.manual_intent = Some(ControlIntent {
                speed: 0.0,
                incline: 1,
            });
            state.hold_auto_start = true;
            let mut engine = synced();
            let t0 = Instant::now();
            assert!(!moves_belt(&kinds(&mut engine, &mut state, t0, 40)));
            state.trigger_action(DeckAction::SpeedUp);
            assert!(!state.hold_auto_start, "{status:?}");
            let m = state.manual_intent.unwrap();
            assert!(
                (m.speed - state.min_physical_speed()).abs() < 0.01,
                "{status:?}: {m:?}"
            );
            assert_eq!(
                state.resolve_target().0,
                state.min_physical_speed(),
                "{status:?}"
            );
            let sent = kinds(&mut engine, &mut state, t0 + Duration::from_secs(3), 40);
            assert!(
                sent.contains(&PacketKind::HandshakeStart),
                "{status:?}: {sent:?}"
            );
        }
    }

    // -----------------------------------------------------------------------
    // Replays of a traffic recording (Jogwell Ares 11 Elite, 2026-11-15)
    // -----------------------------------------------------------------------

    /// A full 0x51 frame as the deck sends it (17 bytes, counters filled in).
    fn deck_frame(status: u8, speed: u8, time_s: u16) -> Vec<u8> {
        let [lo, hi] = time_s.to_le_bytes();
        let mut f = vec![
            0x02, 0x51, status, speed, 0x00, lo, hi, 0x0b, 0x00, 0x0f, 0x00, 0x2d, 0x00, 0x00, 0x00,
        ];
        f.push(f.iter().skip(1).fold(0, |a, b| a ^ b));
        f.push(0x03);
        f
    }

    /// The short countdown frame `02 51 02 <n>`.
    fn countdown_frame(n: u8) -> Vec<u8> {
        vec![0x02, 0x51, 0x02, n, 0x51 ^ 0x02 ^ n, 0x03]
    }

    const IDLE_FRAME: [u8; 5] = [0x02, 0x51, 0x00, 0x51, 0x03];
    /// Standby, as recorded after a power-off held on the remote.
    const STANDBY_FRAME: [u8; 6] = [0x02, 0x51, 0x06, 0x02, 0x55, 0x03];

    enum Ev {
        /// A status frame arrives (and keeps arriving every 600 ms until the next).
        Rx(Vec<u8>),
        Press(DeckAction),
    }

    /// The real engine fed a recorded sequence: frames go through
    /// `bluetooth::apply_telemetry`, the session opens and closes as
    /// `manage_session_lifecycle` does, and every packet sent is kept.
    struct Replay {
        engine: ProtocolEngine,
        state: OrchestratorState,
        t0: Instant,
        sent: Vec<(u64, Packet)>,
        sessions_started: u32,
        /// The duration each finalised session was saved with.
        finalised: Vec<i64>,
    }

    impl Replay {
        fn new() -> Self {
            let mut state = reported();
            // The user's own Engage releases the hold; a deck seen moving too.
            state.hold_auto_start = false;
            Self {
                engine: synced(),
                state,
                t0: Instant::now(),
                sent: vec![],
                sessions_started: 0,
                finalised: vec![],
            }
        }

        fn rx(&mut self, bytes: &[u8]) {
            let t = protocol::parse_status(bytes).expect("a status frame");
            crate::engine::apply_telemetry(&mut self.state, &t);
            self.state.update_physics();
            if self.state.should_start_session() {
                self.sessions_started += 1;
                self.state.start_session(self.sessions_started as i64);
            }
            if self.state.should_stop_session() {
                self.finalised.push(self.state.session.duration_seconds);
                self.state.stop_session();
            }
        }

        /// Run `events` (ms from now, in order) until `until_ms`, ticking the
        /// engine every 50 ms and repeating the latest frame every 600 ms as
        /// the deck answers polls.
        fn play(&mut self, events: Vec<(u64, Ev)>, until_ms: u64) {
            let mut events = events.into_iter().peekable();
            let mut last_frame: Option<(u64, Vec<u8>)> = None;
            let mut ms = 0;
            while ms <= until_ms {
                let now = self.t0 + Duration::from_millis(ms);
                self.state.set_test_now(now);
                while let Some((_, ev)) = events.next_if(|(at, _)| *at <= ms) {
                    match ev {
                        Ev::Rx(bytes) => {
                            self.rx(&bytes);
                            last_frame = Some((ms, bytes));
                        }
                        Ev::Press(action) => self.state.trigger_action(action),
                    }
                }
                if let Some((at, bytes)) = last_frame.clone() {
                    if ms > at && (ms - at) % 600 == 0 {
                        self.rx(&bytes);
                    }
                }
                if let Some(packet) = self.engine.determine_next_packet(&mut self.state, now) {
                    self.state.last_cmd_time = now;
                    self.sent.push((ms, packet));
                }
                ms += 50;
            }
            self.t0 += Duration::from_millis(until_ms + 50);
        }

        fn count(&self, kind: PacketKind) -> usize {
            self.sent.iter().filter(|(_, p)| p.kind == kind).count()
        }

        fn controls(&self, control: Control) -> usize {
            let bytes = protocol::control_packet(control, 0, 0);
            self.sent.iter().filter(|(_, p)| p.bytes == bytes).count()
        }

        /// Everything sent but status polls.
        fn commands(&self) -> Vec<PacketKind> {
            self.sent
                .iter()
                .map(|(_, p)| p.kind)
                .filter(|k| *k != PacketKind::PollStatus)
                .collect()
        }
    }

    /// Engage on an idle deck as recorded: READY, the deck counts down 3-2-1
    /// in status 2, then runs (3) at its own 0.6 km/h.
    fn engage_events() -> Vec<(u64, Ev)> {
        vec![
            (0, Ev::Rx(IDLE_FRAME.to_vec())),
            (300, Ev::Press(DeckAction::ToggleStart)),
            (660, Ev::Rx(countdown_frame(3))),
            (1620, Ev::Rx(countdown_frame(2))),
            (2585, Ev::Rx(countdown_frame(1))),
            (4140, Ev::Rx(deck_frame(3, 0x06, 0))),
        ]
    }

    /// Running frames, one a second, from `from_s` to `to_s` of deck time.
    fn walking(at_ms: u64, from_s: u16, to_s: u16) -> Vec<(u64, Ev)> {
        (from_s..=to_s)
            .map(|s| {
                (
                    at_ms + (s - from_s) as u64 * 1000,
                    Ev::Rx(deck_frame(3, 0x0b, s)),
                )
            })
            .collect()
    }

    #[test]
    fn engage_sends_one_ready_and_one_start_through_the_countdown() {
        let mut r = Replay::new();
        r.play(engage_events(), 6000);
        assert_eq!(r.count(PacketKind::HandshakeReady), 1, "{:?}", r.commands());
        assert_eq!(r.count(PacketKind::HandshakeStart), 1, "{:?}", r.commands());
        assert!(
            r.state.start_requested_at.is_none(),
            "the countdown answered"
        );
        assert!(!r.state.start_blocked);
        // Nothing but polls during the countdown; the target once running.
        let first_running_ms = 4140;
        assert!(r
            .sent
            .iter()
            .filter(|(_, p)| p.kind == PacketKind::ControlSet)
            .all(|(t, _)| *t >= first_running_ms));
        assert_eq!(r.state.last_status, MachineStatus::Running);
        assert_eq!(r.sessions_started, 1);
    }

    #[test]
    fn a_deck_that_never_counts_down_still_gets_the_engage_retries_and_timeout() {
        let mut r = Replay::new();
        r.play(
            vec![
                (0, Ev::Rx(IDLE_FRAME.to_vec())),
                (300, Ev::Press(DeckAction::ToggleStart)),
            ],
            9000,
        );
        assert!(
            r.count(PacketKind::HandshakeReady) > 1,
            "{:?}",
            r.commands()
        );
        assert!(r.state.start_blocked, "gave up after 8 s");
        let late = r.sent.iter().filter(|(t, p)| {
            *t > 8_400
                && matches!(
                    p.kind,
                    PacketKind::HandshakeReady | PacketKind::HandshakeStart
                )
        });
        assert_eq!(late.count(), 0);
    }

    #[test]
    fn dump_sends_one_stop_and_no_pause_while_the_deck_winds_down() {
        let mut r = Replay::new();
        r.play(engage_events(), 4500);
        r.play(walking(0, 1, 30), 30_000);
        assert_eq!(r.sessions_started, 1);
        r.sent.clear();
        // As recorded: stop, the belt winds down in 4, the workout ends (1)
        // about 1.3 s after it is still, and 0 three seconds later.
        r.play(
            vec![
                (0, Ev::Rx(deck_frame(3, 0x0b, 36))),
                (100, Ev::Press(DeckAction::Stop)),
                (520, Ev::Rx(deck_frame(4, 0x08, 36))),
                (1120, Ev::Rx(deck_frame(4, 0x05, 36))),
                (1840, Ev::Rx(deck_frame(4, 0x01, 36))),
                (2680, Ev::Rx(deck_frame(4, 0x00, 36))),
                (4000, Ev::Rx(deck_frame(1, 0x00, 36))),
                (7120, Ev::Rx(IDLE_FRAME.to_vec())),
            ],
            10_000,
        );
        assert_eq!(r.controls(Control::Stop), 1, "{:?}", r.commands());
        assert_eq!(r.commands(), vec![PacketKind::AtomicAction]);
        assert_eq!(r.controls(Control::Pause), 0);
        // Saved once, when the deck said the workout ended, with its time.
        assert_eq!(r.finalised, vec![36]);
        assert_eq!(r.sessions_started, 1);
        assert!(!r.state.stop_requested);
        assert_eq!(r.state.last_status, MachineStatus::Stopped);
    }

    /// Labs, typing by speed: with Neural flow off the switch alone turns key
    /// counting on for a running belt, and only a whole minute of walking in
    /// a session leaves a count for the next sample.
    #[test]
    fn typing_by_speed_counts_whole_walking_minutes_only() {
        let mut state = OrchestratorState {
            last_status: MachineStatus::Running,
            ..OrchestratorState::default()
        };
        state.session.active_session_id = Some(1);
        assert!(!state.neural_monitor_wanted());
        state.typing_speed_enabled = true;
        assert!(state.neural_monitor_wanted());
        for _ in 0..59 {
            state.count_typing_minute(2);
        }
        assert_eq!(state.typing_minute_done, None);
        state.count_typing_minute(2);
        assert_eq!(state.typing_minute_done, Some(120));
        // A pause drops the waiting count and the part minute.
        state.count_typing_minute(1);
        state.last_status = MachineStatus::Paused;
        state.count_typing_minute(1);
        assert_eq!(state.typing_minute_done, None);
        // Switched off, nothing is counted.
        state.last_status = MachineStatus::Running;
        state.typing_speed_enabled = false;
        for _ in 0..120 {
            state.count_typing_minute(5);
        }
        assert_eq!(state.typing_minute_done, None);
        assert!(!state.neural_monitor_wanted());
    }

    /// Status 1 (workout ended) is not a running belt: no session opens, no
    /// key counting for Neural flow, and no pause is triggered.
    #[test]
    fn a_workout_ended_frame_is_a_still_belt() {
        let mut r = Replay::new();
        r.state.focus_stability_enabled = true;
        r.play(vec![(0, Ev::Rx(deck_frame(1, 0x00, 36)))], 3_000);
        assert!(!r.state.neural_monitor_wanted());
        assert_eq!(r.sessions_started, 0);
        assert_eq!(r.commands(), Vec::<PacketKind>::new());
    }

    #[test]
    fn nothing_is_sent_while_the_belt_spins_down_even_on_a_press() {
        let mut r = Replay::new();
        r.play(engage_events(), 4500);
        r.play(walking(0, 1, 5), 5_000);
        r.sent.clear();
        r.play(
            vec![
                (100, Ev::Press(DeckAction::Stop)),
                (520, Ev::Rx(deck_frame(4, 0x08, 6))),
                (700, Ev::Press(DeckAction::Stop)),
                (900, Ev::Press(DeckAction::Pause)),
                (1000, Ev::Press(DeckAction::ToggleStart)),
                (1120, Ev::Rx(deck_frame(4, 0x05, 6))),
                (2000, Ev::Rx(deck_frame(1, 0x00, 6))),
                (5000, Ev::Rx(IDLE_FRAME.to_vec())),
            ],
            9_000,
        );
        assert_eq!(r.commands(), vec![PacketKind::AtomicAction], "{:?}", r.sent);
        // The Engage was refused (and said so), not kept for later: the deck
        // reaching 0 doesn't start the belt.
        assert!(r.state.start_requested_at.is_none());
        assert!(r.state.start_blocked);
        assert_eq!(r.state.last_status, MachineStatus::Stopped);
    }

    #[test]
    fn pause_then_resume_through_the_countdown() {
        let mut r = Replay::new();
        r.play(engage_events(), 4500);
        r.play(walking(0, 1, 30), 30_000);
        r.sent.clear();
        r.play(
            vec![
                (0, Ev::Rx(deck_frame(3, 0x0b, 31))),
                (100, Ev::Press(DeckAction::ToggleStart)),
                (520, Ev::Rx(deck_frame(10, 0x08, 31))),
                (1120, Ev::Rx(deck_frame(10, 0x05, 31))),
                (1720, Ev::Rx(deck_frame(10, 0x02, 31))),
                (2500, Ev::Rx(deck_frame(10, 0x00, 31))),
            ],
            5_000,
        );
        assert_eq!(r.controls(Control::Pause), 1, "{:?}", r.commands());
        assert_eq!(r.commands(), vec![PacketKind::AtomicAction]);
        r.sent.clear();
        // Resume as recorded: READY, the countdown (2), then running (3).
        r.play(
            vec![
                (0, Ev::Press(DeckAction::ToggleStart)),
                (360, Ev::Rx(countdown_frame(3))),
                (1560, Ev::Rx(countdown_frame(2))),
                (2280, Ev::Rx(countdown_frame(1))),
                (3480, Ev::Rx(deck_frame(3, 0x0b, 31))),
            ],
            6_000,
        );
        assert_eq!(r.count(PacketKind::HandshakeReady), 1, "{:?}", r.commands());
        assert_eq!(r.count(PacketKind::HandshakeStart), 1, "{:?}", r.commands());
        assert_eq!(r.sessions_started, 1, "a resume continues the session");
        assert!(r.finalised.is_empty());
    }

    #[test]
    fn a_pause_that_ends_on_the_deck_saves_the_session_once_and_sends_nothing() {
        let mut r = Replay::new();
        r.play(engage_events(), 4500);
        r.play(walking(0, 1, 20), 20_000);
        r.play(
            vec![
                (0, Ev::Press(DeckAction::Pause)),
                (400, Ev::Rx(deck_frame(10, 0x05, 21))),
                (1500, Ev::Rx(deck_frame(10, 0x00, 21))),
            ],
            3_000,
        );
        r.sent.clear();
        // The deck's own pause timeout (or a stop at the treadmill): 10, 1, 0.
        r.play(
            vec![
                (0, Ev::Rx(deck_frame(1, 0x00, 21))),
                (3000, Ev::Rx(IDLE_FRAME.to_vec())),
            ],
            8_000,
        );
        assert_eq!(r.commands(), Vec::<PacketKind>::new());
        assert_eq!(r.finalised, vec![21]);
        assert_eq!(r.sessions_started, 1);
    }

    /// Everything that starts the belt, pressed on a deck in standby: no
    /// start goes out, the refusal is at once, and the deck waking (6, then 0)
    /// starts nothing by itself.
    #[test]
    fn a_start_on_a_deck_in_standby_sends_nothing_and_says_so() {
        let presses: [fn(&mut OrchestratorState); 4] = [
            |s| s.trigger_action(DeckAction::ToggleStart),
            |s| s.trigger_action(DeckAction::Start),
            |s| s.set_intent(Some(3.0), None, true),
            |s| {
                s.programs = vec![Program {
                    id: 1,
                    name: "Walk".into(),
                    steps: vec![crate::programs::ProgramStep {
                        duration_minutes: Some(10.0),
                        speed_kmh: 3.0,
                        incline_pct: 0.0,
                        zone: None,
                        kind: None,
                        pulse_end: None,
                    }],
                    repeat_every_minutes: None,
                    note: None,
                }];
                let now = s.now();
                s.run_program(1, now).unwrap();
            },
        ];
        for (i, press) in presses.into_iter().enumerate() {
            let mut r = Replay::new();
            r.state.hold_auto_start = true;
            r.play(vec![(0, Ev::Rx(STANDBY_FRAME.to_vec()))], 1_000);
            assert!(r.state.deck_standby);
            press(&mut r.state);
            // Refused before any packet: nothing waits for an answer.
            assert!(r.state.start_requested_at.is_none(), "press {i}");
            assert_eq!(r.state.start_refusal(), Some(crate::link::START_STANDBY));
            r.play(vec![], 9_000);
            assert!(r.state.start_blocked, "press {i}");
            // The deck wakes: still nothing starts the belt.
            r.play(
                vec![
                    (0, Ev::Rx(IDLE_FRAME.to_vec())),
                    (6_000, Ev::Rx(IDLE_FRAME.to_vec())),
                ],
                12_000,
            );
            assert!(!r.state.deck_standby);
            assert_eq!(r.commands(), Vec::<PacketKind>::new(), "press {i}");
            // Engage again, now it is awake: a real start.
            r.state.trigger_action(DeckAction::Start);
            r.play(vec![], 1_000);
            assert!(
                r.commands().contains(&PacketKind::HandshakeReady),
                "press {i}"
            );
        }
    }

    #[test]
    fn a_start_at_the_treadmill_counts_down_and_opens_one_session() {
        let mut r = Replay::new();
        r.state.hold_auto_start = true;
        r.play(
            vec![
                (0, Ev::Rx(IDLE_FRAME.to_vec())),
                (1000, Ev::Rx(countdown_frame(3))),
                (2000, Ev::Rx(countdown_frame(2))),
                (3000, Ev::Rx(countdown_frame(1))),
                (4000, Ev::Rx(deck_frame(3, 0x06, 0))),
            ],
            6_000,
        );
        // The app sends no start of its own (the deck's speed may be echoed
        // back as the target once it runs).
        assert!(!r.commands().iter().any(|k| matches!(
            k,
            PacketKind::HandshakeReady | PacketKind::HandshakeStart | PacketKind::HandshakePause
        )));
        assert!(!r.state.hold_auto_start, "seen moving");
        assert_eq!(r.sessions_started, 1);
    }
}

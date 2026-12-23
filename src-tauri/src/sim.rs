//! A simulated FitShow deck (the Jogwell Ares 11 Elite) at the byte level,
//! and scenario tests that run the real engine and programs against it.
//! Test and dev builds only: `lib.rs` has
//! `#[cfg(any(test, debug_assertions))] mod sim;`, so release builds never
//! contain it. Dev builds drive the same deck through `sim_link.rs` (the
//! "simulated treadmill" in the Bluetooth scan list); the [`Rig`] and the
//! scenarios are test-only.
//!
//! [`SimDeck`] takes the exact packets the engine writes and answers the way
//! the deck does (docs/protocol.md): a status frame for each poll, an echo or
//! a nack for each control packet. It models the 3-2-1 countdown, the speed
//! ramp, the pause and stop wind-downs, standby (screen off), power-off and
//! the link dropping. [`Rig`] wires the real `ProtocolEngine`,
//! `OrchestratorState` and program tick to it on the test clock, the way
//! `bluetooth::spawn_protocol_worker` and the status listener do.
//!
//! Add a scenario at the bottom of this file for any change to how the app
//! drives the belt.
//!
//! Timings come from the traffic recording the engine's replay tests use
//! (engine.rs, "Replays of a traffic recording", 2026-11-15) and from
//! docs/protocol.md. Ones nobody has measured say "assumed".

#[cfg(test)]
use crate::bluetooth::apply_telemetry;
#[cfg(test)]
use crate::engine::{OrchestratorState, Packet, PacketKind, ProtocolEngine};
use crate::protocol::{self, Control};
use std::time::{Duration, Instant};

/// A write is answered this long after it: the poll at 600 ms and its frame
/// at 655 ms in the docs/protocol.md sample recording.
const REPLY_DELAY: Duration = Duration::from_millis(55);
/// Each count of the 3-2-1 countdown: recorded frames for 3, 2, 1 at 660,
/// 1620 and 2585 ms, about a second apart.
const COUNT_STEP: Duration = Duration::from_millis(1000);
/// READY to running: recorded READY at about 300 ms, first running frame at
/// 4140 ms; the polls lag the deck by up to 600 ms, so 3.5 s.
const COUNTDOWN: Duration = Duration::from_millis(3500);
/// The belt's speed when a countdown from stopped ends: the recorded first
/// running frame says 0x06.
const START_KMH: f32 = 0.6;
/// The wind-down in a pause or a stop: recorded 1.1 to 0 km/h in about
/// 2.2 s (0x0b, 08, 05, 01, 00 at 0, 520, 1120, 1840, 2680 ms).
const DECEL_KMH_PER_S: f32 = 0.5;
/// Speeding up toward a new target. Assumed: the same rate as the wind-down.
const ACCEL_KMH_PER_S: f32 = 0.5;
/// After a stop the belt sits still in status 4 this long before 1: recorded
/// still at 2680 ms, status 1 at 4000 ms.
const STOP_SETTLE: Duration = Duration::from_millis(1300);
/// Status 1 (workout ended) shows "for about 3 s, then 0" (docs; recorded
/// 4000 to 7120 ms).
const ENDED_FOR: Duration = Duration::from_millis(3000);
/// An idle deck goes to standby after this long: docs/protocol.md, the log
/// showed byte 6 "about 14 minutes after a stop".
const STANDBY_AFTER: Duration = Duration::from_secs(14 * 60);
/// Assumed counters: a 74 cm stride (the engine's default) and about
/// 0.057 kcal a metre (4 km/h at 75 kg), in the deck's 0.1 kcal units.
/// The walker on the belt takes one step every `STRIDE_M` of belt.
const STRIDE_M: f64 = 0.74;
/// On a slow belt the walker shortens the stride instead: a step at least
/// this often while the belt moves. The recordings' longest gap between
/// steps was 2.4 s, and at 1.0 km/h the deck counted 80 steps a minute
/// (`footfall_stop::STEP_SILENCE`, `footfall::DOUBLE_STEP_GAP`); 1.5 s is a
/// slow shuffle, and it only shows below 1.8 km/h.
const SLOWEST_STEP: Duration = Duration::from_millis(1500);
/// A double step: the footfall sensor counts the same step again this long
/// after it. Recorded pairs land in the same frame or the next one at the
/// 150 ms poll (docs/protocol.md, "The step counter"); 100 ms assumed.
const DOUBLE_AFTER: Duration = Duration::from_millis(100);
const CALORIES_RAW_PER_M: f64 = 0.57;
/// The epoch-ms time a rig starts at (any fixed instant: only differences count).
#[cfg(test)]
const SIM_EPOCH_MS: u64 = 1_800_000_000_000;
/// The physics step, so a long `advance` still ramps smoothly.
const SIM_STEP: Duration = Duration::from_millis(50);

/// The deck's answer to a READY, as docs/protocol.md gives it (no checksum).
const READY_ACK: [u8; 4] = [0x02, 0x53, 0x01, 0x03];
/// The answer to a refused control packet.
const NACK: [u8; 4] = [0x02, 0x53, 0x53, 0x03];

/// What the deck is doing; each maps to one status byte (docs/protocol.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// 0: stopped, idle.
    Idle,
    /// 1: workout ended, totals still shown.
    Ended,
    /// 2: the 3-2-1 countdown.
    Countdown,
    /// 3: running.
    Running,
    /// 4: winding down after a stop.
    Stopping,
    /// 6: standby, screen off.
    Standby,
    /// 10: paused (the belt winds down here too).
    Paused,
}

impl Phase {
    fn code(self) -> u8 {
        match self {
            Phase::Idle => 0,
            Phase::Ended => 1,
            Phase::Countdown => 2,
            Phase::Running => 3,
            Phase::Stopping => 4,
            Phase::Standby => protocol::STATUS_STANDBY,
            Phase::Paused => 10,
        }
    }
}

/// A full 0x51 frame (17 bytes) with every counter, framed by protocol.rs.
fn status_frame(
    code: u8,
    speed: u8,
    incline: u8,
    time_s: u16,
    dist_m: u16,
    cal: u16,
    steps: u16,
) -> Vec<u8> {
    let mut body = vec![0x51, code, speed, incline];
    for v in [time_s, dist_m, cal, steps] {
        body.extend_from_slice(&v.to_le_bytes());
    }
    body.extend_from_slice(&[0, 0]);
    protocol::raw_packet(&body).expect("a status body fits one write")
}

/// The control packet in `bytes`, if it is one protocol.rs would build.
fn decode_control(bytes: &[u8]) -> Option<(Control, u8, u8)> {
    if bytes.len() != 15 || bytes[1] != 0x53 {
        return None;
    }
    let control = [
        Control::Ready,
        Control::Target,
        Control::Stop,
        Control::Start,
        Control::Pause,
    ]
    .into_iter()
    .find(|c| *c as u8 == bytes[2])?;
    (protocol::control_packet(control, bytes[3], bytes[4]) == bytes)
        .then_some((control, bytes[3], bytes[4]))
}

pub(crate) struct SimDeck {
    phase: Phase,
    since: Instant,
    clock: Instant,
    speed: f32,
    /// What the belt runs at; kept across a pause, so a resume returns to it.
    target: f32,
    incline: u8,
    workout_s: f64,
    distance_m: f64,
    /// The footfall sensor's counter (bytes 11 and 12 of a full frame). It
    /// counts the walker's steps, not the belt: it stays put while nobody
    /// walks, and starts at 0 with each new workout.
    step_count: u16,
    /// Somebody walks on the belt. Off, the belt runs empty.
    walker_on: bool,
    /// Belt metres since the walker's last step.
    stride_progress_m: f64,
    /// When the walker last stepped on the moving belt (`SLOWEST_STEP`).
    last_step: Option<Instant>,
    /// Steps the walker has really taken since the deck was made.
    walker_steps: u64,
    /// Every this-many-th step is counted twice (0: never), the second
    /// count `DOUBLE_AFTER` later.
    double_every: u64,
    double_due: Option<Instant>,
    still_since: Option<Instant>,
    powered: bool,
    linked: bool,
    /// Another device (a PC) holds the deck's one link: it neither
    /// advertises nor takes a connection from anyone else.
    held_elsewhere: bool,
    outbox: Vec<(Instant, Vec<u8>)>,
    /// Every status byte the deck has been in, each change once.
    pub(crate) history: Vec<u8>,
    /// Control packets refused.
    pub(crate) nacks: u32,
    /// The slowest and fastest speed byte a target is taken at: outside, the
    /// deck clamps and echoes the byte it took.
    floor: u8,
    ceiling: u8,
    /// In-between speeds the deck skips: (asked byte, byte it runs instead).
    skips: Vec<(u8, u8)>,
    /// The highest incline level a target is taken at, and in-between levels
    /// the deck skips: (asked level, level it runs instead).
    incline_ceiling: u8,
    incline_skips: Vec<(u8, u8)>,
    /// A status byte the frames report instead of the phase's own, while the
    /// belt carries on as before (an unknown byte such as 5 or 7). Full
    /// frames only: running, paused, stopping.
    status_override: Option<u8>,
    /// The app's subscription went stale (a deck power cycle or the PC
    /// sleeping): the link still reads as up and the deck still answers, but
    /// no frame reaches the app. A new connection subscribes again.
    muted: bool,
    /// A running belt ignores every Stop until then: the deck echoes it and
    /// carries on (#480).
    ignore_stops_until: Option<Instant>,
    /// A still deck takes this many more Ready and Start handshakes without
    /// acting on them: it acknowledges each and stays where it is, as the
    /// owner's paused deck did on 2026-11-30 at 04:40:05.
    starts_to_drop: u32,
    /// The next this many target packets are lost on the way: the deck's
    /// control characteristic takes writes without a response, so a target
    /// can vanish with no echo, no nack and no change on the belt.
    targets_to_lose: u32,
    /// Windows closed the app's GATT session: the link still reads as up,
    /// but every write fails with RO_E_CLOSED and no frame arrives. A new
    /// connection opens a new session.
    closed: bool,
}

/// What Windows returns for a write on a GATT session it has closed, as
/// btleplug formats it (the app's log, 2026-11-22).
pub(crate) const CLOSED_WRITE: &str =
    r#"Error { code: HRESULT(0x80000013), message: "The object has been closed." }"#;

impl SimDeck {
    /// A deck switched on, idle, not yet connected.
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            phase: Phase::Idle,
            since: now,
            clock: now,
            speed: 0.0,
            target: 0.0,
            incline: 0,
            workout_s: 0.0,
            distance_m: 0.0,
            step_count: 0,
            walker_on: true,
            stride_progress_m: 0.0,
            last_step: None,
            walker_steps: 0,
            double_every: 0,
            double_due: None,
            still_since: None,
            powered: true,
            linked: false,
            held_elsewhere: false,
            outbox: vec![],
            history: vec![0],
            nacks: 0,
            floor: 0,
            ceiling: u8::MAX,
            skips: vec![],
            incline_ceiling: u8::MAX,
            incline_skips: vec![],
            status_override: None,
            muted: false,
            ignore_stops_until: None,
            starts_to_drop: 0,
            targets_to_lose: 0,
            closed: false,
        }
    }

    /// A running belt ignores the Stop until `until`, echoing it and carrying
    /// on, then obeys again.
    #[cfg(test)]
    pub(crate) fn ignore_stops_until(&mut self, until: Instant) {
        self.ignore_stops_until = Some(until);
    }

    /// The next `n` Ready and Start handshakes on a still deck are acknowledged
    /// and not acted on: the belt stays where it is.
    #[cfg(test)]
    pub(crate) fn drop_starts(&mut self, n: u32) {
        self.starts_to_drop = n;
    }

    /// The next `n` target packets never reach the deck (see `targets_to_lose`).
    #[cfg(test)]
    pub(crate) fn lose_targets(&mut self, n: u32) {
        self.targets_to_lose = n;
    }

    /// Frames report status byte `code` (None: the phase's own again); the
    /// belt carries on as it was.
    #[cfg(test)]
    pub(crate) fn report_status(&mut self, code: Option<u8>, now: Instant) {
        self.advance(now);
        self.status_override = code;
    }

    /// The walker steps onto the belt (`on`) or off it. Off, the step
    /// counter stops dead while the belt carries on.
    #[cfg(test)]
    pub(crate) fn set_walker(&mut self, on: bool, now: Instant) {
        self.advance(now);
        self.walker_on = on;
    }

    /// The footfall sensor counts every `n`th step twice (0: never).
    #[cfg(test)]
    pub(crate) fn double_every(&mut self, n: u64) {
        self.double_every = n;
    }

    /// The step counter drops to 0 mid-run, as recorded (438 to 0).
    #[cfg(test)]
    pub(crate) fn reset_step_count(&mut self, now: Instant) {
        self.advance(now);
        self.step_count = 0;
    }

    /// The counter as the next frame will report it.
    #[cfg(test)]
    pub(crate) fn step_count(&self) -> u16 {
        self.step_count
    }

    /// Steps the walker has really taken, doubles not included.
    #[cfg(test)]
    pub(crate) fn walker_steps(&self) -> u64 {
        self.walker_steps
    }

    /// A deck that runs only `floor`..=`ceiling` (speed bytes, 0.1 km/h).
    #[cfg(test)]
    pub(crate) fn set_limits(&mut self, floor: u8, ceiling: u8) {
        self.floor = floor;
        self.ceiling = ceiling;
    }

    /// A deck whose top incline level is `ceiling`.
    #[cfg(test)]
    pub(crate) fn set_incline_ceiling(&mut self, ceiling: u8) {
        self.incline_ceiling = ceiling;
    }

    /// A deck that runs incline `took` when asked for `asked`.
    #[cfg(test)]
    pub(crate) fn set_incline_skip(&mut self, asked: u8, took: u8) {
        self.incline_skips.push((asked, took));
    }

    /// A deck that runs `took` when asked for `asked` (speed bytes).
    #[cfg(test)]
    pub(crate) fn set_skip(&mut self, asked: u8, took: u8) {
        self.skips.push((asked, took));
    }

    #[cfg(test)]
    pub(crate) fn status_code(&self) -> u8 {
        self.phase.code()
    }

    #[cfg(test)]
    pub(crate) fn speed_kmh(&self) -> f32 {
        self.speed
    }

    #[cfg(test)]
    pub(crate) fn workout_s(&self) -> u16 {
        self.workout_s as u16
    }

    /// Running at `kmh` (to the 0.1 km/h the deck speaks).
    #[cfg(test)]
    pub(crate) fn running_at(&self, kmh: f32) -> bool {
        self.phase == Phase::Running && (self.speed - kmh).abs() < 0.05
    }

    #[cfg(test)]
    pub(crate) fn belt_still(&self) -> bool {
        self.speed == 0.0 && self.phase != Phase::Running
    }

    fn set(&mut self, phase: Phase, t: Instant) {
        self.phase = phase;
        self.since = t;
        if self.history.last() != Some(&phase.code()) {
            self.history.push(phase.code());
        }
    }

    fn begin_countdown(&mut self, t: Instant) {
        if self.phase != Phase::Paused {
            // A new workout: the deck's own start speed and fresh counters.
            self.target = START_KMH;
            self.workout_s = 0.0;
            self.distance_m = 0.0;
            self.step_count = 0;
            self.stride_progress_m = 0.0;
            self.double_due = None;
        }
        self.set(Phase::Countdown, t);
    }

    /// Run the deck's own physics up to `now`.
    pub(crate) fn advance(&mut self, now: Instant) {
        while self.clock < now {
            let t = (self.clock + SIM_STEP).min(now);
            let dt = t.duration_since(self.clock).as_secs_f32();
            self.clock = t;
            self.step(t, dt);
        }
    }

    fn step(&mut self, t: Instant, dt: f32) {
        let in_phase = t.saturating_duration_since(self.since);
        match self.phase {
            Phase::Countdown if in_phase >= COUNTDOWN => {
                self.set(Phase::Running, t);
                self.speed = START_KMH.min(self.target);
            }
            Phase::Running => {
                let d = self.target - self.speed;
                let rate = if d > 0.0 {
                    ACCEL_KMH_PER_S
                } else {
                    DECEL_KMH_PER_S
                };
                let step = rate * dt;
                self.speed = if d.abs() <= step {
                    self.target
                } else {
                    self.speed + step.copysign(d)
                };
                self.workout_s += dt as f64;
            }
            Phase::Paused | Phase::Stopping => {
                self.speed = (self.speed - DECEL_KMH_PER_S * dt).max(0.0);
                if self.phase == Phase::Stopping && self.speed == 0.0 {
                    let still = *self.still_since.get_or_insert(t);
                    if t.saturating_duration_since(still) >= STOP_SETTLE {
                        self.set(Phase::Ended, t);
                    }
                }
            }
            Phase::Ended if in_phase >= ENDED_FOR => {
                self.set(Phase::Idle, t);
                self.workout_s = 0.0;
                self.distance_m = 0.0;
                self.target = 0.0;
            }
            Phase::Idle if in_phase >= STANDBY_AFTER => self.set(Phase::Standby, t),
            _ => {}
        }
        let moved_m = (self.speed / 3.6 * dt) as f64;
        self.distance_m += moved_m;
        self.count_steps(t, moved_m);
    }

    /// The footfall sensor: one count per step of the walker, and a second
    /// one for a step it counts twice.
    fn count_steps(&mut self, t: Instant, moved_m: f64) {
        if self.double_due.is_some_and(|due| due <= t) {
            self.double_due = None;
            self.step_count = self.step_count.wrapping_add(1);
        }
        if !self.walker_on || moved_m <= 0.0 {
            self.last_step = None;
            return;
        }
        self.stride_progress_m += moved_m;
        // A short step on a slow belt (`SLOWEST_STEP`), counted from the
        // moment the walker is on the moving belt.
        let last = *self.last_step.get_or_insert(t);
        if self.stride_progress_m < STRIDE_M && t.duration_since(last) >= SLOWEST_STEP {
            self.stride_progress_m = STRIDE_M;
        }
        while self.stride_progress_m >= STRIDE_M {
            self.stride_progress_m -= STRIDE_M;
            self.last_step = Some(t);
            self.step_count = self.step_count.wrapping_add(1);
            self.walker_steps += 1;
            if self.double_every > 0 && self.walker_steps.is_multiple_of(self.double_every) {
                self.double_due = Some(t + DOUBLE_AFTER);
            }
        }
    }

    /// The frame the deck answers a status poll with now.
    fn current_frame(&self) -> Vec<u8> {
        let code = self.status_override.unwrap_or(self.phase.code());
        let short = |b: &[u8]| protocol::raw_packet(b).expect("short frame");
        match self.phase {
            Phase::Idle => short(&[0x51, code]),
            Phase::Countdown => {
                let counts = self.clock.saturating_duration_since(self.since).as_millis()
                    / COUNT_STEP.as_millis();
                short(&[0x51, code, 3 - counts.min(2) as u8])
            }
            // As recorded after a power-off held on the remote.
            Phase::Standby => short(&[0x51, code, 0x02]),
            _ => status_frame(
                code,
                (self.speed * 10.0).round() as u8,
                self.incline,
                self.workout_s as u16,
                self.distance_m as u16,
                (self.distance_m * CALORIES_RAW_PER_M) as u16,
                self.step_count,
            ),
        }
    }

    /// A packet written over the link, as the app's write sees it: an error
    /// on a closed session (`CLOSED_WRITE`), else the deck takes it.
    pub(crate) fn write(&mut self, bytes: &[u8], now: Instant) -> Result<(), String> {
        if self.closed {
            return Err(CLOSED_WRITE.to_string());
        }
        self.receive(bytes, now);
        Ok(())
    }

    /// A packet the engine wrote. Nothing reaches a deck that isn't linked.
    pub(crate) fn receive(&mut self, bytes: &[u8], now: Instant) {
        if !self.linked {
            return;
        }
        self.advance(now);
        if self.targets_to_lose > 0
            && decode_control(bytes).is_some_and(|(c, _, _)| c == Control::Target)
        {
            self.targets_to_lose -= 1;
            return;
        }
        let reply = if bytes == protocol::status_request() {
            self.current_frame()
        } else {
            self.control(bytes, now)
        };
        self.outbox.push((now + REPLY_DELAY, reply));
    }

    /// Act on a control packet; the echo or nack to send back.
    fn control(&mut self, bytes: &[u8], t: Instant) -> Vec<u8> {
        use Phase::*;
        let Some((control, speed, incline)) = decode_control(bytes) else {
            self.nacks += 1;
            return NACK.to_vec();
        };
        let mut echo_speed = None;
        let mut echo_incline = None;
        let accepted = match (self.phase, control) {
            // Standby refuses every start; the countdown and the stop's
            // wind-down refuse everything but polls (docs/protocol.md).
            (Standby | Countdown | Stopping, _) => false,
            (Idle | Ended | Paused, Control::Ready | Control::Start) if self.starts_to_drop > 0 => {
                if control == Control::Start {
                    self.starts_to_drop -= 1;
                }
                true
            }
            (Idle | Ended | Paused, Control::Ready | Control::Start) => {
                self.begin_countdown(t);
                true
            }
            (Running, Control::Target) => {
                // A speed outside the deck's range is clamped, and the echo
                // below says which byte it took.
                let taken = self
                    .skips
                    .iter()
                    .find(|(asked, _)| *asked == speed)
                    .map_or(speed.clamp(self.floor, self.ceiling), |(_, took)| *took);
                self.target = taken as f32 / 10.0;
                let took_incline = self
                    .incline_skips
                    .iter()
                    .find(|(asked, _)| *asked == incline)
                    .map_or(incline.min(self.incline_ceiling), |(_, took)| *took);
                self.incline = took_incline;
                echo_speed = Some(taken);
                echo_incline = Some(took_incline);
                true
            }
            (Running, Control::Pause) => {
                self.set(Paused, t);
                true
            }
            // Assumed: the handshake's second Pause is a no-op.
            (Paused, Control::Pause) => true,
            (Running, Control::Stop) if self.ignore_stops_until.is_some_and(|u| t < u) => true,
            (Running, Control::Stop) => {
                self.still_since = None;
                self.set(Stopping, t);
                true
            }
            // A pause that ends: 10, 1, 0.
            (Paused, Control::Stop) => {
                self.set(Ended, t);
                true
            }
            // A stop on a still deck puts it to sleep: byte 6 a second after
            // Lights out's Stop to a deck at 0 (log, 2026-11-29 05:56).
            (Idle, Control::Stop) => {
                self.set(Standby, t);
                true
            }
            // Assumed: a stop while the workout-ended byte shows is a no-op.
            (Ended, Control::Stop) => true,
            // Assumed: a target or pause with the belt not running is refused.
            _ => false,
        };
        if !accepted {
            self.nacks += 1;
            return NACK.to_vec();
        }
        match control {
            Control::Ready => READY_ACK.to_vec(),
            Control::Target => protocol::control_packet(
                Control::Target,
                echo_speed.unwrap_or(speed),
                echo_incline.unwrap_or(incline),
            ),
            // `02 53 03 50 03` for a Stop (docs); the same shape assumed for the rest.
            other => protocol::raw_packet(&[0x53, other as u8]).expect("echo"),
        }
    }

    /// The notifications due by `now`.
    pub(crate) fn take_notifications(&mut self, now: Instant) -> Vec<Vec<u8>> {
        self.advance(now);
        let (due, later) = std::mem::take(&mut self.outbox)
            .into_iter()
            .partition(|(at, _)| *at <= now);
        self.outbox = later;
        if self.muted || self.closed {
            return vec![];
        }
        due.into_iter().map(|(_, b)| b).collect()
    }

    /// Every reply still on its way, as if it had arrived now. For a test that
    /// acts at the treadmill at a moment a poll's reply is in flight: BLE
    /// delivers in order, so those frames reach the app before any later one.
    #[cfg(test)]
    pub(crate) fn drain_in_flight(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.outbox)
            .into_iter()
            .map(|(_, b)| b)
            .collect()
    }

    /// The subscription goes stale: frames stop reaching the app while the
    /// link stays up (`muted`).
    #[cfg(test)]
    pub(crate) fn mute(&mut self) {
        self.muted = true;
    }

    /// Windows closes the app's GATT session while the link reads as up
    /// (`closed`).
    #[cfg(test)]
    pub(crate) fn close_session(&mut self) {
        self.closed = true;
    }

    /// Start pressed on the deck's own buttons or remote.
    #[cfg(test)]
    pub(crate) fn press_start(&mut self, now: Instant) {
        self.advance(now);
        if matches!(self.phase, Phase::Idle | Phase::Ended | Phase::Paused) {
            self.begin_countdown(now);
        }
    }

    /// Pause pressed on the deck's own buttons or remote.
    #[cfg(test)]
    pub(crate) fn press_pause(&mut self, now: Instant) {
        self.advance(now);
        if self.phase == Phase::Running {
            self.set(Phase::Paused, now);
        }
    }

    /// Stop pressed on the deck's own buttons or remote, while running.
    #[cfg(test)]
    pub(crate) fn press_stop(&mut self, now: Instant) {
        self.advance(now);
        if self.phase == Phase::Running {
            self.still_since = None;
            self.set(Phase::Stopping, now);
        }
    }

    /// One speed press on the deck's own buttons or remote (`up` or down),
    /// 0.1 km/h, while running: the deck takes it as its own target and ramps
    /// to it, as it does for a target the app sends.
    #[cfg(test)]
    pub(crate) fn press_speed(&mut self, up: bool, now: Instant) {
        self.advance(now);
        if self.phase == Phase::Running {
            let byte = (self.target * 10.0).round() as i32 + if up { 1 } else { -1 };
            self.target = byte.clamp(0, u8::MAX as i32) as f32 / 10.0;
        }
    }

    /// One incline press on the deck's own buttons or remote, while running.
    #[cfg(test)]
    pub(crate) fn press_incline(&mut self, up: bool, now: Instant) {
        self.advance(now);
        if self.phase == Phase::Running {
            self.incline = if up {
                self.incline.saturating_add(1)
            } else {
                self.incline.saturating_sub(1)
            };
        }
    }

    /// The screen goes off (standby), as it does by itself after idling.
    #[cfg(test)]
    pub(crate) fn enter_standby(&mut self, now: Instant) {
        self.advance(now);
        self.set(Phase::Standby, now);
    }

    /// Woken at the deck: back to idle.
    pub(crate) fn wake(&mut self, now: Instant) {
        self.advance(now);
        if self.phase == Phase::Standby {
            self.set(Phase::Idle, now);
        }
    }

    /// Switched off at the wall: the belt stops dead, the link drops, and
    /// nothing answers until it is switched on and connected again.
    #[cfg(test)]
    pub(crate) fn power_off(&mut self, now: Instant) {
        self.advance(now);
        self.powered = false;
        self.linked = false;
        self.outbox.clear();
        self.speed = 0.0;
        self.target = 0.0;
        self.workout_s = 0.0;
        self.distance_m = 0.0;
        self.step_count = 0;
        self.double_due = None;
    }

    /// Switched on again: it boots idle (assumed: counters at zero).
    #[cfg(test)]
    pub(crate) fn power_on(&mut self, now: Instant) {
        self.advance(now);
        self.powered = true;
        self.set(Phase::Idle, now);
    }

    /// The Bluetooth link drops; the deck carries on doing what it was doing.
    pub(crate) fn drop_link(&mut self) {
        self.linked = false;
        self.outbox.clear();
    }

    /// Linked to the app.
    pub(crate) fn linked(&self) -> bool {
        self.linked
    }

    /// Connect; only a deck that is switched on answers.
    pub(crate) fn connect(&mut self) -> bool {
        if self.held_elsewhere {
            return false;
        }
        self.muted = false;
        self.closed = false;
        self.linked = self.powered;
        self.linked
    }

    /// Another device takes the deck's one link (`on`), or lets it go.
    #[cfg(test)]
    pub(crate) fn hold_elsewhere(&mut self, on: bool) {
        self.held_elsewhere = on;
    }

    /// A scan hears the deck: switched on, and no device holds its link.
    #[cfg(test)]
    pub(crate) fn advertising(&self) -> bool {
        self.powered && !self.linked && !self.held_elsewhere
    }
}

/// The real engine and programs driven against a [`SimDeck`] on the test
/// clock: 50 ms worker ticks (200 ms while stopped), the program tick once a
/// second, every packet written to the deck, every notification taken in as
/// the status listener does. Sessions open and close as in the engine's
/// replay tests (no database).
#[cfg(test)]
pub(crate) struct Rig {
    pub(crate) deck: SimDeck,
    pub(crate) state: OrchestratorState,
    engine: ProtocolEngine,
    linked: bool,
    pub(crate) t: Instant,
    /// When the rig began: epoch-ms times (speed drift) count from it.
    t0: Instant,
    last_second: Instant,
    pub(crate) sent: Vec<Packet>,
    pub(crate) sessions_started: u32,
    /// The duration each closed session was saved with.
    pub(crate) finalised: Vec<i64>,
    /// The cut each closed session's final save made (walk-away's empty
    /// stretch), as `engine_host` takes it.
    pub(crate) cuts: Vec<Option<crate::engine::SessionCut>>,
    pub(crate) toasts: Vec<crate::programs::ProgramToast>,
    /// When the link came up and the last status frame, for the worker's
    /// silent-link rule (`link::log_frame_flow`).
    linked_at: Instant,
    last_frame: Option<Instant>,
    /// Links dropped for staying silent.
    pub(crate) silent_drops: u32,
    /// Links dropped because a write found them closed.
    pub(crate) closed_drops: u32,
    /// Writes that failed.
    pub(crate) failed_writes: u32,
    /// Frames feed GROUND_TRUTH's footstep phase (`calibration::on_footfalls`).
    pub(crate) gait_sync: bool,
}

#[cfg(test)]
impl Rig {
    /// A fresh app connected to an idle deck, with the seeded programs.
    pub(crate) fn new() -> Self {
        let t = Instant::now();
        let mut state = OrchestratorState {
            programs: crate::programs::classic_programs(),
            program_next_id: 4,
            ..Default::default()
        };
        state.set_test_now(t);
        let mut rig = Self {
            deck: SimDeck::new(t),
            state,
            engine: ProtocolEngine::new(),
            linked: false,
            t,
            t0: t,
            last_second: t,
            sent: vec![],
            sessions_started: 0,
            finalised: vec![],
            cuts: vec![],
            toasts: vec![],
            linked_at: t,
            last_frame: None,
            silent_drops: 0,
            closed_drops: 0,
            failed_writes: 0,
            gait_sync: false,
        };
        assert!(rig.reconnect());
        rig
    }

    /// Connect again, as `bluetooth::connect_to` and a new worker do: reset
    /// the connection state, apply the settings, a new engine. False if the
    /// deck is off.
    pub(crate) fn reconnect(&mut self) -> bool {
        if !self.deck.connect() {
            return false;
        }
        self.state.set_test_now(self.t);
        self.state.reset_connection();
        self.state
            .sync_config(&crate::persistence::AppConfig::default());
        self.engine = ProtocolEngine::new();
        self.linked = true;
        self.linked_at = self.t;
        self.last_frame = None;
        true
    }

    pub(crate) fn drop_link(&mut self) {
        self.deck.drop_link();
        self.linked = false;
    }

    /// Take one notification, as `bluetooth::listen_for_status` does.
    fn rx(&mut self, bytes: &[u8]) {
        let Some(t) = protocol::parse_status(bytes) else {
            if let Some(reply) = protocol::parse_reply(bytes) {
                self.state.set_test_now(self.t);
                self.state.on_deck_reply(reply);
            }
            return;
        };
        self.last_frame = Some(self.t);
        self.state.set_test_now(self.t);
        let found = apply_telemetry(&mut self.state, &t);
        if self.gait_sync {
            // As `bluetooth::listen_for_status`; only rigs that open a
            // GROUND_TRUTH run, so other tests' frames never reach it.
            crate::calibration::on_footfalls(&mut self.state, &found);
        }
        self.state.update_physics();
        self.open_session_if_due();
        if self.state.should_stop_session() {
            self.finalised.push(self.state.session.duration_seconds);
            let id = self.state.session.active_session_id;
            self.cuts.push(
                self.state
                    .session_cut
                    .take()
                    .filter(|c| Some(c.session_id) == id),
            );
            self.state.stop_session();
        }
    }

    /// The poll replies on their way reach the app first, as BLE delivers in
    /// order (at 150 ms a poll's reply is nearly always in flight).
    fn settle_in_flight(&mut self) {
        for frame in self.deck.drain_in_flight() {
            self.rx(&frame);
        }
    }

    fn open_session_if_due(&mut self) {
        if self.state.should_start_session() {
            self.sessions_started += 1;
            self.state.start_session(self.sessions_started as i64);
        }
    }

    /// One worker tick at `self.t`.
    fn tick(&mut self) {
        let now = self.t;
        self.state.set_test_now(now);
        self.deck.advance(now);
        if !self.linked {
            return; // no worker without a link; the deck carries on
        }
        for frame in self.deck.take_notifications(now) {
            self.rx(&frame);
        }
        if now.duration_since(self.last_second) >= Duration::from_secs(1) {
            self.last_second = now;
            // The worker drops a link that reads as up but stays silent.
            let since = Some(self.linked_at).max(self.last_frame);
            if crate::link::silent_for(since, now).is_some() {
                self.drop_link();
                self.silent_drops += 1;
                return;
            }
            // As `bluetooth::tick_each_second`: drift before the program;
            // no call or calibration run here.
            let now_ms = SIM_EPOCH_MS + now.duration_since(self.t0).as_millis() as u64;
            self.state.tick_speed_drift(now, now_ms, false, false);
            self.state.tick_profile_sweep(now);
            self.toasts.extend(self.state.tick_program(now));
        }
        if let Some(packet) = self.engine.determine_next_packet(&mut self.state, now) {
            // As `bluetooth::write_packet` and the worker: a failed write
            // leaves the command gap alone, and one on a closed link drops it.
            if let Err(e) = self.deck.write(&packet.bytes, now) {
                self.failed_writes += 1;
                if crate::link::write_lost_link(&e) {
                    self.drop_link();
                    self.closed_drops += 1;
                }
                return;
            }
            self.state.note_written(packet.kind, now);
            self.sent.push(packet);
        }
        self.toasts.extend(self.state.take_program_toast());
        self.open_session_if_due();
    }

    /// Run for `secs` seconds of simulated time.
    pub(crate) fn run(&mut self, secs: f64) {
        let end = self.t + Duration::from_secs_f64(secs);
        while self.t < end {
            self.tick();
            let stopped = self.linked && self.state.last_status == protocol::MachineStatus::Stopped;
            self.t += Duration::from_millis(if stopped { 200 } else { 50 });
        }
    }

    /// A press on the HUD or a shortcut: any but stop ends a safety stop in
    /// flight first, as `Command`s and the Alt shortcuts do.
    pub(crate) fn press(&mut self, action: crate::engine::DeckAction) {
        self.state.set_test_now(self.t);
        if action != crate::engine::DeckAction::Stop {
            self.state.user_took_over();
        }
        self.state.trigger_action(action);
    }

    /// One repeat of a held + or − (HOLD_JACK, `Command::NudgeRepeat`): never
    /// a takeover of a safety stop, and taken only while the belt runs.
    pub(crate) fn held(&mut self, action: crate::engine::DeckAction) -> bool {
        self.state.set_test_now(self.t);
        self.state.trigger_held_repeat(action)
    }

    /// A speed set by hand (the dashboard slider, a preset), through the same
    /// code as `Command::SetSpeed`.
    pub(crate) fn set_speed(&mut self, kmh: f32) {
        self.state.set_test_now(self.t);
        crate::snapshot::commands::note_press(
            &mut self.state,
            &crate::snapshot::Command::SetSpeed { kmh },
        );
        crate::snapshot::commands::set_speed(&mut self.state, kmh).unwrap();
    }

    /// `n` speed presses on the deck's remote, `up` or down, 0.3 s apart.
    pub(crate) fn remote_speed(&mut self, up: bool, n: u32) {
        for _ in 0..n {
            self.deck.press_speed(up, self.t);
            self.run(0.3);
        }
    }

    /// `n` incline presses on the deck's remote, `up` or down, 0.3 s apart.
    pub(crate) fn remote_incline(&mut self, up: bool, n: u32) {
        for _ in 0..n {
            self.deck.press_incline(up, self.t);
            self.run(0.3);
        }
    }

    pub(crate) fn run_program(&mut self, id: u32) {
        self.state.set_test_now(self.t);
        self.state.run_program(id, self.t).unwrap();
    }

    /// GO on the HUD or dashboard (`Command::ProgramResume`).
    pub(crate) fn go(&mut self) {
        self.state.set_test_now(self.t);
        self.state.go_program(self.t).unwrap();
    }

    /// The rig's time on the epoch-ms clock the desk features use.
    pub(crate) fn now_ms(&self) -> u64 {
        SIM_EPOCH_MS + self.t.duration_since(self.t0).as_millis() as u64
    }

    /// Where `commands_since` starts counting.
    pub(crate) fn mark(&self) -> usize {
        self.sent.len()
    }

    /// Everything sent since `mark` but status polls.
    pub(crate) fn commands_since(&self, mark: usize) -> Vec<PacketKind> {
        self.sent[mark..]
            .iter()
            .map(|p| p.kind)
            .filter(|k| *k != PacketKind::PollStatus)
            .collect()
    }

    /// How many `control` packets went out since `mark`.
    pub(crate) fn controls_since(&self, mark: usize, control: Control) -> usize {
        self.sent[mark..]
            .iter()
            .filter(|p| p.bytes.len() == 15 && p.bytes[1] == 0x53 && p.bytes[2] == control as u8)
            .count()
    }

    pub(crate) fn program(&self) -> crate::programs::ActiveProgram {
        self.state.active_program().expect("a program is running")
    }
}

/// The phone's lifecycle against the same deck (POCKET_DECK, `pocket.rs`).
#[cfg(test)]
mod phone;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::DeckAction;
    use crate::programs::{
        HeartZone, Program, ProgramPhase, ProgramStep, ProgramToast, ProgramWait, PulseEnd,
        StepKind,
    };

    const POST_MEAL: u32 = 1; // 10 min at 4.0 km/h, 10 %
    const WORKDAY: u32 = 2; // 5 min at 3.0 km/h, every 20 min

    /// Anything the app sends that would start or speed up the belt.
    fn moves_belt(sent: &[PacketKind]) -> bool {
        sent.iter().any(|k| {
            matches!(
                k,
                PacketKind::HandshakeReady | PacketKind::HandshakeStart | PacketKind::ControlSet
            )
        })
    }

    fn app_starts(sent: &[PacketKind]) -> bool {
        sent.iter()
            .any(|k| matches!(k, PacketKind::HandshakeReady | PacketKind::HandshakeStart))
    }

    /// The deck's bytes against literal ones from docs/protocol.md and the
    /// recording, so the sim can't drift along with a protocol.rs bug.
    #[test]
    fn the_sim_speaks_the_recorded_bytes() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut deck = SimDeck::new(t);
        assert!(deck.connect());
        let poll = [0x02, 0x51, 0x51, 0x03];
        let ready = [0x02, 0x53, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x52, 0x03];
        let start = [0x02, 0x53, 0x09, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x5A, 0x03];
        let stop = [0x02, 0x53, 0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x50, 0x03];
        let ask = |deck: &mut SimDeck, bytes: &[u8], at: u64| {
            deck.receive(bytes, ms(at));
            deck.take_notifications(ms(at + 100)).pop().unwrap()
        };
        assert_eq!(ask(&mut deck, &poll, 0), [0x02, 0x51, 0x00, 0x51, 0x03]);
        assert_eq!(ask(&mut deck, &ready, 200), READY_ACK);
        assert_eq!(
            ask(&mut deck, &poll, 400),
            [0x02, 0x51, 0x02, 0x03, 0x50, 0x03]
        );
        // The Start after a READY is refused: the deck is counting down.
        assert_eq!(ask(&mut deck, &start, 600), [0x02, 0x53, 0x53, 0x03]);
        assert_eq!(ask(&mut deck, &poll, 1400)[3], 2);
        assert_eq!(ask(&mut deck, &poll, 2400)[3], 1);
        assert_eq!(ask(&mut deck, &poll, 4000)[2], 3);
        assert_eq!(ask(&mut deck, &stop, 4200), [0x02, 0x53, 0x03, 0x50, 0x03]);
        deck.enter_standby(ms(20_000));
        assert_eq!(
            ask(&mut deck, &poll, 20_000),
            [0x02, 0x51, 0x06, 0x02, 0x55, 0x03]
        );
        assert_eq!(ask(&mut deck, &ready, 20_200), [0x02, 0x53, 0x53, 0x03]);
        // A recorded running frame: 1.3 km/h, 5 s, 1 m, 0.1 kcal, 5 steps.
        assert_eq!(
            status_frame(3, 0x0d, 0, 5, 1, 1, 5),
            [
                0x02, 0x51, 0x03, 0x0d, 0x00, 0x05, 0x00, 0x01, 0x00, 0x01, 0x00, 0x05, 0x00, 0x00,
                0x00, 0x5f, 0x03
            ]
        );
        assert_eq!(deck.history, vec![0, 2, 3, 4, 1, 0, 6]);
    }

    #[test]
    fn engage_counts_down_ramps_and_runs_at_the_target() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        assert_eq!(r.deck.history, vec![0, 2, 3], "countdown, then running");
        assert!(r.deck.running_at(START_KMH));
        r.set_speed(3.0);
        let mut speeds = vec![];
        for _ in 0..8 {
            r.run(1.0);
            speeds.push(r.deck.speed_kmh());
        }
        assert!(speeds.windows(2).all(|w| w[0] <= w[1]), "{speeds:?}");
        assert!(speeds[0] < 3.0, "a ramp, not a jump: {speeds:?}");
        assert!(r.deck.running_at(3.0));
        assert_eq!(r.controls_since(0, Control::Pause), 0);
        assert_eq!(r.sessions_started, 1);
        assert!(r.state.start_requested_at.is_none() && !r.state.start_blocked);
    }

    /// The deck counts down for 3.5 s after READY, but the engine only learns
    /// it from the next poll. Whatever the poll phase, the app should send one
    /// READY and one Start per Engage.
    #[test]
    fn engage_sends_one_ready_and_one_start_whatever_the_poll_phase() {
        for offset_ms in (0..600).step_by(50) {
            let mut r = Rig::new();
            r.run(1.0 + offset_ms as f64 / 1000.0);
            let mark = r.mark();
            r.press(DeckAction::Start);
            r.run(6.0);
            let ready = r.controls_since(mark, Control::Ready);
            let start = r.controls_since(mark, Control::Start);
            assert_eq!(
                (ready, start),
                (1, 1),
                "offset {offset_ms} ms: {:?}",
                r.commands_since(mark)
            );
        }
    }

    /// The top speed is the treadmill's own (#578): a 4 km/h limit kept for
    /// one treadmill holds the belt to 4 on it, and never reaches another
    /// treadmill, which starts from the defaults.
    #[test]
    fn a_treadmills_own_top_speed_holds_its_belt() {
        let stored = |key: &str| match key {
            "maxSpeed:AABBCCDDEEFF" => Some("4".to_string()),
            _ => None,
        };
        let mine = crate::persistence::config_from_settings(stored, Some("AABBCCDDEEFF"));
        let other = crate::persistence::config_from_settings(stored, Some("112233445566"));
        assert_eq!(
            other.max_speed,
            crate::persistence::AppConfig::default().max_speed
        );
        let mut r = Rig::new();
        r.state.sync_config(&mine);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        r.set_speed(6.0);
        r.run(120.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
    }

    /// A top speed stored past the setting's range (40 km/h, which the dashboard
    /// can't type) loads as 25 km/h, so a speed asked for by hand runs the belt
    /// at 25, never 40, on a deck that would take either.
    #[test]
    fn a_stored_top_speed_past_its_range_holds_the_belt_to_the_range() {
        let mut r = Rig::new();
        let stored = |key: &str| match key {
            "maxSpeed" => Some("40".to_string()),
            _ => None,
        };
        let config = crate::persistence::config_from_settings(stored, None);
        assert_eq!(config.max_speed, crate::persistence::MAX_SPEED_SETTING_KMH);
        r.state.sync_config(&config);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        r.set_speed(40.0);
        r.run(120.0);
        assert!(r.deck.running_at(25.0), "{} km/h", r.deck.speed_kmh());
    }

    /// Fixture: Post-meal run from a still deck, walking at 4.0 km/h.
    fn post_meal_walking() -> Rig {
        let mut r = Rig::new();
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        r
    }

    #[test]
    fn a_program_paused_by_hand_and_re_jacked_keeps_running() {
        let mut r = post_meal_walking();
        r.press(DeckAction::Pause);
        r.run(12.0);
        assert_eq!(r.deck.status_code(), 10);
        assert!(r.deck.belt_still());
        assert!(r.program().paused);
        // RE-JACK: Engage on the paused deck.
        r.press(DeckAction::Start);
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.run(30.0);
        assert!(r.deck.running_at(4.0), "still running 30 s later");
        assert_eq!(r.commands_since(mark), vec![], "nothing pauses it again");
        let a = r.program();
        assert_eq!(
            (a.phase, a.paused, a.step_index),
            (ProgramPhase::Walking, false, 0)
        );
        assert_eq!(r.sessions_started, 1);
    }

    #[test]
    fn pause_and_resume_by_the_user() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(20.0);
        let mark = r.mark();
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert_eq!(r.deck.status_code(), 10);
        assert!(r.deck.belt_still());
        let held = r.deck.workout_s();
        r.run(20.0);
        assert_eq!(r.deck.workout_s(), held, "the deck holds its clock");
        assert_eq!(r.commands_since(mark), vec![PacketKind::AtomicAction]);
        assert_eq!(r.controls_since(mark, Control::Pause), 1);
        // Resume: Engage again, the countdown, back at the speed from before.
        r.press(DeckAction::Start);
        r.run(10.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(r.deck.workout_s() > held, "the clock runs again");
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(r.sessions_started, 1, "a resume continues the session");
        assert!(r.finalised.is_empty());
    }

    /// The STASIS clock counts from the first paused frame, clears on
    /// RE-JACK and on a stop, and sends the deck nothing of its own.
    #[test]
    fn the_stasis_clock_counts_the_pause_and_clears_on_resume_and_stop() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(20.0);
        assert_eq!(r.state.paused_for(), None, "walking");
        r.press(DeckAction::Pause);
        // Run until the deck reports the pause, then time from there.
        let mut waited = 0;
        while r.state.paused_for().is_none() && waited < 200 {
            r.run(0.05);
            waited += 1;
        }
        assert!(r.state.paused_for().is_some(), "paused");
        let mark = r.mark();
        r.run(200.0);
        let s = r.state.paused_for().unwrap().as_secs();
        assert!((199..=201).contains(&s), "{s} s");
        assert_eq!(r.commands_since(mark), vec![], "the clock sends nothing");

        // RE-JACK clears it.
        r.press(DeckAction::Start);
        r.run(10.0);
        assert!(r.deck.running_at(3.0));
        assert_eq!(r.state.paused_for(), None, "resumed");

        // A second pause starts from zero, and a stop clears it.
        r.press(DeckAction::Pause);
        r.run(30.0);
        let s = r.state.paused_for().unwrap().as_secs();
        assert!(s < 30, "{s} s, counted afresh");
        r.press(DeckAction::Stop);
        r.run(15.0);
        assert!(r.deck.belt_still());
        assert_eq!(r.state.paused_for(), None, "stopped");
    }

    /// A pause at the treadmill's own buttons counts the same way.
    #[test]
    fn the_stasis_clock_counts_a_pause_at_the_treadmill() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(20.0);
        r.deck.press_pause(r.t);
        r.run(65.0);
        let s = r.state.paused_for().unwrap().as_secs();
        assert!((60..=65).contains(&s), "{s} s");
    }

    #[test]
    fn a_reconnect_while_walking_carries_on_and_sends_nothing() {
        let mut r = post_meal_walking();
        r.run(10.0);
        let left = r.program().seconds_remaining.unwrap();
        r.drop_link();
        r.run(5.0);
        assert!(
            r.deck.running_at(4.0),
            "the belt carries on without the app"
        );
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(20.0);
        assert_eq!(r.commands_since(mark), vec![], "only polls");
        assert!(r.deck.running_at(4.0));
        let a = r.program();
        assert_eq!(
            (a.phase, a.paused, a.wait),
            (ProgramPhase::Walking, false, None)
        );
        assert!(
            a.seconds_remaining.unwrap() <= left - 20,
            "the step timer ran on"
        );
        assert_eq!(
            (r.sessions_started, r.finalised.len()),
            (1, 0),
            "same session"
        );
    }

    /// A stale subscription mid-walk: frames stop while the link reads as up.
    /// The worker drops it after 10 s, the reconnect subscribes again and
    /// adopts the moving belt; nothing is sent that changes it.
    #[test]
    fn a_silent_link_mid_walk_is_dropped_and_the_reconnect_carries_on() {
        let mut r = post_meal_walking();
        let left = r.program().seconds_remaining.unwrap();
        r.deck.mute();
        r.run(9.0);
        assert_eq!(r.silent_drops, 0, "not before 10 s");
        r.run(3.0);
        assert_eq!(r.silent_drops, 1);
        assert!(!r.linked);
        assert!(r.deck.running_at(4.0), "dropping the link sends nothing");
        // The watchdog's reconnect.
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(20.0);
        assert_eq!(r.commands_since(mark), vec![], "only polls");
        assert_eq!(r.silent_drops, 1, "frames flow again");
        assert!(r.deck.running_at(4.0));
        let a = r.program();
        assert_eq!(
            (a.phase, a.paused, a.wait),
            (ProgramPhase::Walking, false, None)
        );
        assert!(a.seconds_remaining.unwrap() <= left - 30);
        assert_eq!((r.sessions_started, r.finalised.len()), (1, 0));
    }

    /// Windows closes the link mid-walk while it still reads as up (the app's
    /// log, 2026-11-22: about 9,700 writes into a closed link over 1 h 45 m).
    /// The first write that fails that way drops it, long before the 10 s
    /// silent-link rule; the reconnect adopts the moving belt and sends
    /// nothing that changes it.
    #[test]
    fn a_closed_link_mid_walk_is_dropped_on_the_first_failed_write() {
        let mut r = post_meal_walking();
        let left = r.program().seconds_remaining.unwrap();
        r.deck.close_session();
        r.run(1.0);
        assert_eq!(
            (r.closed_drops, r.failed_writes),
            (1, 1),
            "one write, then dropped"
        );
        assert_eq!(r.silent_drops, 0);
        assert!(!r.linked);
        assert!(r.deck.running_at(4.0), "dropping the link sends nothing");
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(20.0);
        assert_eq!(r.commands_since(mark), vec![], "only polls");
        assert_eq!((r.closed_drops, r.failed_writes, r.silent_drops), (1, 1, 0));
        assert!(r.deck.running_at(4.0));
        let a = r.program();
        assert_eq!(
            (a.phase, a.paused, a.wait),
            (ProgramPhase::Walking, false, None)
        );
        assert!(a.seconds_remaining.unwrap() <= left - 20);
        assert_eq!((r.sessions_started, r.finalised.len()), (1, 0));
    }

    /// A closed link on a still belt: dropped at the next poll, and the
    /// reconnect starts nothing.
    #[test]
    fn a_closed_link_on_a_still_belt_reconnects_and_starts_nothing() {
        let mut r = Rig::new();
        r.run(2.0);
        r.deck.close_session();
        r.run(2.0);
        assert_eq!((r.closed_drops, r.failed_writes), (1, 1));
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(30.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.belt_still() && r.deck.status_code() == 0);
        assert!(r.state.hold_auto_start);
        assert_eq!(r.failed_writes, 1);
    }

    /// The same on a still belt: the reconnect holds the automatic start, so
    /// nothing starts it.
    #[test]
    fn a_silent_link_on_a_still_belt_reconnects_and_starts_nothing() {
        let mut r = Rig::new();
        r.run(2.0);
        r.deck.mute();
        r.run(12.0);
        assert_eq!(r.silent_drops, 1);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(30.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.belt_still() && r.deck.status_code() == 0);
        assert!(r.state.hold_auto_start);
        assert_eq!(r.silent_drops, 1);
    }

    #[test]
    fn a_reconnect_to_a_still_belt_sends_no_start_and_the_program_waits_for_go() {
        let mut r = post_meal_walking();
        r.drop_link();
        // Paused at the treadmill while the app wasn't connected.
        let t = r.t;
        r.deck.press_pause(t);
        r.run(10.0);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(30.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert_eq!(r.deck.status_code(), 10);
        assert!(r.deck.belt_still());
        assert!(r.state.hold_auto_start);
        let a = r.program();
        assert_eq!((a.paused, a.wait), (true, Some(ProgramWait::BeltStill)));
        assert_eq!(
            r.toasts,
            vec![ProgramToast::WaitingForGo(ProgramWait::BeltStill)]
        );
        // GO starts it.
        r.go();
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.program().wait, None);
    }

    #[test]
    fn a_rest_that_ends_waits_for_go_and_go_starts_the_belt() {
        let mut r = Rig::new();
        r.run(1.0);
        r.run_program(WORKDAY);
        r.run(5.0 * 60.0 + 20.0);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        assert_eq!(r.deck.status_code(), 10, "the rest pauses the belt");
        let mark = r.mark();
        // The rest is 25 minutes; then a minute more of nobody pressing GO.
        r.run(26.0 * 60.0);
        let a = r.program();
        assert_eq!(
            (a.phase, a.cycle, a.paused, a.wait),
            (
                ProgramPhase::Walking,
                2,
                true,
                Some(ProgramWait::RestComplete)
            )
        );
        assert!(r.deck.belt_still() && r.deck.status_code() == 10);
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r
            .toasts
            .contains(&ProgramToast::WaitingForGo(ProgramWait::RestComplete)));
        r.go();
        r.run(15.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.program().wait, None);
    }

    /// The owner's log (2026-11-30, v2.7.1): Workday (5 min every 20) from a
    /// still belt; during the rest the belt walked by hand at the floor, then
    /// paused at the treadmill; the rest ended into a wait for GO; the first
    /// GO got no answer from the paused deck for 8 s, and only a second press
    /// started the belt. Every guard of the program's GO passes here, so the
    /// start goes out; the deck acting on none of it is what the log shows,
    /// and nothing sent the start again while the press waited for its answer.
    #[test]
    fn go_after_a_rest_with_a_paused_hand_walk_starts_the_belt_on_the_first_press() {
        let mut r = Rig::new();
        r.state
            .programs
            .iter_mut()
            .find(|p| p.id == WORKDAY)
            .unwrap()
            .repeat_every_minutes = Some(20.0);
        r.run(1.0);
        r.run_program(WORKDAY);
        r.run(5.0 * 60.0 + 20.0);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        assert_eq!(r.deck.status_code(), 10, "the rest pauses the belt");
        // Four minutes into the rest the belt walks by hand at the floor.
        r.run(4.0 * 60.0);
        let t = r.t;
        r.deck.press_start(t);
        r.run(8.0 * 60.0);
        assert_eq!(r.deck.status_code(), 3);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        // Paused at the treadmill, still resting.
        let t = r.t;
        r.deck.press_pause(t);
        r.run(3.0 * 60.0);
        let a = r.program();
        assert_eq!(
            (a.phase, a.cycle, a.paused, a.wait),
            (
                ProgramPhase::Walking,
                2,
                true,
                Some(ProgramWait::RestComplete)
            )
        );
        assert!(r.deck.belt_still() && r.deck.status_code() == 10);
        r.run(30.0);
        // GO, once. The deck lets the first start go by.
        r.deck.drop_starts(1);
        let mark = r.mark();
        r.press(DeckAction::ToggleStart);
        r.run(crate::link::START_TIMEOUT.as_secs_f64());
        assert!(
            r.deck.history.ends_with(&[10, 2, 3]),
            "GO left the belt paused: {:?} {:?}",
            r.deck.history,
            r.commands_since(mark)
        );
        assert!(!r.state.start_blocked);
        r.run(15.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!((a.cycle, a.paused, a.wait), (2, false, None));
        // The start went out again once, and nothing after the belt ran.
        assert_eq!(r.controls_since(mark, Control::Start), 2);
    }

    /// ENGAGE during a rest (`toggle_start`: the HUD's main button, the Alt
    /// start shortcut, the tray's Engage) ends the rest early: the next cycle
    /// starts at its step's speed, as SKIP REST does, not a walk by hand.
    #[test]
    fn engage_during_a_rest_starts_the_next_cycle_at_its_speed() {
        let mut r = Rig::new();
        r.run(1.0);
        r.run_program(WORKDAY);
        r.run(5.0 * 60.0 + 20.0);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        assert_eq!(r.deck.status_code(), 10, "the rest pauses the belt");
        r.run(4.0 * 60.0);
        let mark = r.mark();
        r.press(DeckAction::ToggleStart);
        r.run(15.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!(
            (a.phase, a.cycle, a.paused, a.wait),
            (ProgramPhase::Walking, 2, false, None)
        );
        // Straight at the step's speed: no walk by hand at the floor first.
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.iter().all(|b| *b == 30), "{bytes:?}");
        assert_eq!(r.controls_since(mark, Control::Start), 1);
        // The step counts from here, and the press is a pause once moving.
        r.run(60.0);
        let left = r.program().seconds_remaining.unwrap();
        assert!(left < 5 * 60 - 50, "{left} s left");
        r.press(DeckAction::ToggleStart);
        r.run(3.0);
        assert_eq!(r.deck.status_code(), 10);
    }

    /// PASS (#428) mid-walk on the simulated deck: the belt the program
    /// started pauses as at a cycle's end, the next cycle comes at its usual
    /// time and waits for GO, and nothing in between starts the belt.
    #[test]
    fn pass_mid_walk_pauses_the_belt_and_the_next_cycle_waits_for_go_on_time() {
        let mut r = Rig::new();
        r.run(1.0);
        r.run_program(WORKDAY);
        r.run(2.0 * 60.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        r.state.set_test_now(r.t);
        r.state.pass_program(r.t).unwrap();
        r.run(20.0);
        let a = r.program();
        assert_eq!((a.phase, a.cycle), (ProgramPhase::Resting, 1));
        assert_eq!(r.deck.status_code(), 10, "the rest pauses the belt");
        let mark = r.mark();
        // Cycle 2 is due 30 minutes after cycle 1 began: about 27:40 from here.
        r.run(27.0 * 60.0);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        r.run(60.0);
        let a = r.program();
        assert_eq!(
            (a.phase, a.cycle, a.wait),
            (ProgramPhase::Walking, 2, Some(ProgramWait::RestComplete))
        );
        assert!(r.deck.belt_still());
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    /// A 20 minute step at 4.0 km/h holding 85 to 95 % of 200 bpm (170 to 190).
    const ZONE: u32 = 9;
    fn zone_rig() -> Rig {
        let mut r = Rig::new();
        r.state.max_heart_rate = 200;
        r.state.programs.push(Program {
            id: ZONE,
            name: "Zone".into(),
            steps: vec![ProgramStep {
                duration_minutes: Some(20.0),
                speed_kmh: 4.0,
                incline_pct: 0.0,
                zone: Some(HeartZone {
                    low_pct: 85.0,
                    high_pct: 95.0,
                    trim: None,
                    reach: None,
                }),
                kind: None,
                pulse_end: None,
            }],
            repeat_every_minutes: None,
            note: None,
        });
        r.run(1.0);
        r
    }

    /// `programs::ZONE_SETTLE_MIN` in seconds: a zone step trims nothing
    /// before (a steady pulse gives the trend to read by then).
    const SETTLE: f64 = crate::programs::ZONE_SETTLE_MIN.as_secs_f64();

    /// A zone step with a pulse below the zone holds the step's speed while
    /// the pulse settles, then trims it up by targets alone. A pause and GO
    /// holds it again for the same wait.
    #[test]
    fn a_zone_holds_the_speed_while_the_pulse_settles_then_trims() {
        let mut r = zone_rig();
        r.state.heart_bpm = Some(150);
        r.run_program(ZONE);
        r.run(SETTLE - 5.0);
        // The countdown took about 4 s of that, so the belt has run under the wait.
        assert!(r.deck.running_at(4.0), "held: {} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.run(30.0);
        assert!(
            r.deck.speed_kmh() > 4.05,
            "trimmed up once settled: {} km/h",
            r.deck.speed_kmh()
        );
        assert_eq!(controls(&r.commands_since(mark)), vec![]);

        // Paused and GO: the step's trimmed speed holds for the wait again.
        r.press(DeckAction::Pause);
        r.run(10.0);
        r.go();
        r.run(15.0);
        let resumed = r.deck.speed_kmh();
        assert!(resumed > 4.05, "{resumed} km/h");
        r.run(SETTLE - 30.0);
        assert!(
            (r.deck.speed_kmh() - resumed).abs() < 0.001,
            "held after GO: {} km/h",
            r.deck.speed_kmh()
        );
        r.run(30.0);
        assert!(
            r.deck.speed_kmh() > resumed + 0.05,
            "{} km/h",
            r.deck.speed_kmh()
        );
    }

    fn controls(sent: &[PacketKind]) -> Vec<PacketKind> {
        sent.iter()
            .copied()
            .filter(|k| {
                matches!(
                    k,
                    PacketKind::HandshakeReady
                        | PacketKind::HandshakeStart
                        | PacketKind::HandshakePausePrime
                        | PacketKind::HandshakePause
                        | PacketKind::AtomicAction
                )
            })
            .collect()
    }

    /// A zone step trims a running belt's speed down above the zone and up
    /// below it, by targets alone: no start, pause or stop.
    #[test]
    fn a_heart_rate_zone_trims_a_running_belt_and_sends_only_targets() {
        let mut r = zone_rig();
        r.run_program(ZONE);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        r.run(SETTLE);
        let mark = r.mark();
        r.state.heart_bpm = Some(195);
        r.run(70.0);
        assert!(
            r.deck.speed_kmh() < 3.95,
            "slowed: {} km/h",
            r.deck.speed_kmh()
        );
        let slowed = r.deck.speed_kmh();
        r.state.heart_bpm = Some(150);
        r.run(70.0);
        assert!(
            r.deck.speed_kmh() > slowed + 0.05,
            "sped up: {} km/h",
            r.deck.speed_kmh()
        );
        assert_eq!(controls(&r.commands_since(mark)), vec![]);
    }

    /// The deck is paused at the treadmill just as the zone trims the speed up
    /// (before the Paused status arrives): the higher target never resumes it.
    #[test]
    fn a_zone_trim_racing_a_pause_at_the_treadmill_never_resumes_the_belt() {
        let mut r = zone_rig();
        r.run_program(ZONE);
        // No readings until now, so no trend: the fixed wait.
        r.run(20.0 + crate::programs::ZONE_SETTLE.as_secs_f64());
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        let t = r.t;
        r.deck.press_pause(t);
        r.state.heart_bpm = Some(120);
        r.state.set_test_now(t);
        r.state.tick_program(t);
        assert!(
            r.state.program_intent.expect("intent").speed > 4.05,
            "the trim raised the target"
        );
        // The Paused frame lands before the engine sends the raised target.
        let frame = r.deck.current_frame();
        r.rx(&frame);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Paused);
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    /// A zone step on a still belt (the program waits for GO) with a low heart
    /// rate leaves the belt still.
    #[test]
    fn a_zone_never_starts_a_still_belt() {
        let mut r = zone_rig();
        r.run_program(ZONE);
        r.run(20.0);
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert_eq!(r.deck.status_code(), 10, "paused");
        let mark = r.mark();
        r.state.heart_bpm = Some(120);
        r.run(120.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    /// STRIDE_FIT at the step's 4.0 km/h (#227): a pulse below the zone
    /// raises the deck's incline one level a minute, up to 2 %, by targets
    /// alone, and the belt never runs faster than the fit. Easing off then
    /// takes the climb back before any speed trim.
    #[test]
    fn at_stride_fit_a_zone_climbs_instead_of_speeding_up() {
        let mut r = zone_rig();
        r.state.stride_fit_kmh = Some(4.0);
        r.run_program(ZONE);
        r.run(20.0 + SETTLE);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, 0);
        let mark = r.mark();
        r.state.heart_bpm = Some(150);
        let mut seen = vec![r.deck.incline];
        for _ in 0..300 {
            r.run(1.0);
            seen.push(r.deck.incline);
            assert!(r.deck.speed_kmh() < 4.05, "{} km/h", r.deck.speed_kmh());
        }
        seen.dedup();
        assert_eq!(seen, vec![0, 1, 2], "2 % above the step at most");
        r.state.heart_bpm = Some(195);
        // Two levels a minute apart: the climb goes first, at the fit speed.
        for _ in 0..200 {
            if r.deck.incline == 0 {
                break;
            }
            assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
            r.run(1.0);
        }
        assert_eq!(r.deck.incline, 0, "the climb went first");
        r.run(70.0);
        assert!(r.deck.speed_kmh() < 3.95, "{} km/h", r.deck.speed_kmh());
        assert_eq!(controls(&r.commands_since(mark)), vec![]);
    }

    /// Paused with a pulse below the zone and STRIDE_FIT set, the climb that
    /// stands in for speed sends nothing that moves the belt.
    #[test]
    fn a_stride_fit_zone_never_starts_a_still_belt() {
        let mut r = zone_rig();
        r.state.stride_fit_kmh = Some(4.0);
        r.run_program(ZONE);
        r.run(20.0 + SETTLE);
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert_eq!(r.deck.status_code(), 10, "paused");
        let mark = r.mark();
        r.state.heart_bpm = Some(150);
        r.run(300.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert_eq!(r.deck.incline, 0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    // ---- Cool-down ending on heart rate (#233) ----

    /// A 1 minute walk at 4.0 km/h, then a 1 minute COOL_DOWN at 3.0 km/h
    /// that ends at or under 60 % of 200 bpm (120).
    const COOL: u32 = 10;
    fn cool_down_rig() -> Rig {
        let mut r = Rig::new();
        r.state.max_heart_rate = 200;
        let step = |speed_kmh, kind, pulse_end| ProgramStep {
            duration_minutes: Some(1.0),
            speed_kmh,
            incline_pct: 0.0,
            zone: None,
            kind: Some(kind),
            pulse_end,
        };
        r.state.programs.push(Program {
            id: COOL,
            name: "Cool".into(),
            steps: vec![
                step(4.0, StepKind::Walk, None),
                step(3.0, StepKind::CoolDown, Some(PulseEnd { below_pct: 60.0 })),
            ],
            repeat_every_minutes: None,
            note: None,
        });
        r.run(1.0);
        r
    }

    /// A faked heart rate source, as `bluetooth::tick_each_second` reads the
    /// sensor: `pulse(s)` is the reading `s` seconds from now (None: no
    /// fresh reading), set once a second for `secs` seconds.
    fn run_with_pulse(r: &mut Rig, secs: u32, pulse: impl Fn(f64) -> Option<u32>) {
        for s in 0..secs {
            r.state.heart_bpm = pulse(s as f64);
            r.run(1.0);
        }
    }

    /// A walk falling from 150 bpm toward 100 with the 58 s time constant
    /// of `docs/research.md` (Hunt et al. 2015), from the cool-down's start.
    fn falling(s: f64) -> Option<u32> {
        Some((100.0 + 50.0 * (-s / 58.0).exp()).round() as u32)
    }

    /// Run the program from a still belt and walk it into the cool-down.
    fn into_the_cool_down(r: &mut Rig) {
        r.run_program(COOL);
        // The countdown, then the 60 s walk (its timer runs once the belt runs).
        while r.state.active_program().map(|a| a.step_index) == Some(0) {
            r.state.heart_bpm = Some(150);
            r.run(1.0);
        }
        assert!(r.program().kind.unwrap().label == "COOL_DOWN");
    }

    /// The pulse reaches 120 about 53 s into the cool-down: the 60 s minimum
    /// runs first, the step walks on until 30 s at or under 120, then the
    /// program ends: the belt walked nothing before the program, so it stops
    /// and the walk ends. Nothing starts the belt.
    #[test]
    fn a_cool_down_walks_until_the_pulse_has_dropped_then_the_program_ends() {
        let mut r = cool_down_rig();
        into_the_cool_down(&mut r);
        let mark = r.mark();
        // 70 s in: past the minimum, the pulse is down but not for 30 s yet.
        run_with_pulse(&mut r, 70, falling);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!((a.pulse_to_bpm, a.seconds_remaining), (Some(120), None));
        // Down from about 54 s, so 30 s later (84 s) it ends.
        run_with_pulse(&mut r, 20, |s| falling(s + 70.0));
        assert!(r.state.program.is_none(), "ended once the pulse held down");
        run_with_pulse(&mut r, 15, |_| Some(110));
        assert!(r.deck.belt_still(), "{} km/h", r.deck.speed_kmh());
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        // Still afterwards, whatever the pulse does.
        run_with_pulse(&mut r, 60, |_| Some(150));
        assert!(r.deck.belt_still());
    }

    /// The watch stops broadcasting mid cool-down, past its minutes: the
    /// step ends at once on its minutes. With no sensor at all, the step's
    /// minutes are the whole story.
    #[test]
    fn a_cool_down_without_a_reading_ends_on_its_minutes() {
        let mut r = cool_down_rig();
        into_the_cool_down(&mut r);
        run_with_pulse(&mut r, 75, |_| Some(140));
        assert_eq!(r.program().pulse_to_bpm, Some(120), "held past 60 s");
        run_with_pulse(&mut r, 2, |_| None);
        assert!(r.state.program.is_none());

        let mut r = cool_down_rig();
        into_the_cool_down(&mut r);
        run_with_pulse(&mut r, 55, |_| None);
        assert!(r.state.program.is_some());
        run_with_pulse(&mut r, 10, |_| None);
        assert!(r.state.program.is_none(), "ended on its 60 s");
    }

    /// A paused cool-down with a falling pulse stays paused: heart rate never
    /// resumes the belt, and GO walks the step on with a fresh 30 s hold.
    #[test]
    fn a_falling_pulse_never_resumes_a_paused_cool_down() {
        let mut r = cool_down_rig();
        into_the_cool_down(&mut r);
        run_with_pulse(&mut r, 70, |_| Some(140));
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert_eq!(r.deck.status_code(), 10, "paused");
        let mark = r.mark();
        run_with_pulse(&mut r, 120, |_| Some(100));
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(r.state.program.is_some());
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        r.go();
        run_with_pulse(&mut r, 15, |_| Some(100));
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(r.state.program.is_some());
        run_with_pulse(&mut r, 35, |_| Some(100));
        assert!(r.state.program.is_none());
    }

    /// The pulse levels off at 140 over the cool-down's 120: past its 60 s
    /// the deck is eased 0.5 km/h every 2 minutes (the program's targets,
    /// nothing else sent), the belt never stops or pauses, and 10 minutes
    /// past its minutes the step ends anyway. The program started from a
    /// still belt, so its end stops the belt and the walk saves once.
    #[test]
    fn a_cool_down_whose_pulse_levels_off_eases_the_belt_then_ends_the_walk() {
        let mut r = cool_down_rig();
        into_the_cool_down(&mut r);
        let mark = r.mark();
        run_with_pulse(&mut r, 60 + 125, |_| Some(140));
        assert!(r.deck.running_at(2.5), "{} km/h", r.deck.speed_kmh());
        run_with_pulse(&mut r, 120, |_| Some(140));
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert!(r.state.program.is_some());
        // 10 minutes past the 60 s, the step and the program end.
        run_with_pulse(&mut r, 360, |_| Some(140));
        assert!(r.state.program.is_none(), "ended on the cap");
        run_with_pulse(&mut r, 30, |_| Some(140));
        assert_eq!(r.controls_since(mark, Control::Pause), 0, "never paused");
        assert!(r.controls_since(mark, Control::Stop) >= 1, "the Stop went");
        assert!(r.deck.belt_still(), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.finalised.len(), 1, "the walk was saved once");
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    /// ZONE_TILT on, a 60 minute walk at 4.0 km/h and 5 % (level 5) holding
    /// 85 to 95 % of 200 bpm by incline alone, on a deck that tops out at
    /// level 6 and runs 5 when asked for 4 (both already in DECK_PROFILE).
    const TILT: u32 = 10;
    fn incline_zone_rig() -> Rig {
        use crate::deck_profile::Outcome;
        let mut r = Rig::new();
        r.deck.set_incline_ceiling(6);
        r.deck.set_incline_skip(4, 5);
        r.state.deck_profile.learn_level(4, Outcome::Took(5));
        r.state.deck_profile.learn_level(9, Outcome::Took(6));
        r.state.max_heart_rate = 200;
        r.state.programs.push(Program {
            id: TILT,
            name: "Tilt".into(),
            steps: vec![ProgramStep {
                duration_minutes: Some(60.0),
                speed_kmh: 4.0,
                incline_pct: 5.0,
                zone: Some(HeartZone {
                    low_pct: 85.0,
                    high_pct: 95.0,
                    trim: Some(crate::programs::ZoneTrim::Incline),
                    reach: None,
                }),
                kind: None,
                pulse_end: None,
            }],
            repeat_every_minutes: None,
            note: None,
        });
        r.run(1.0);
        r
    }

    /// The incline holds while the pulse settles, then moves one level at a
    /// time, only to levels the deck runs within 2 % of the step's 5 %, by
    /// targets alone; the speed stays at 4.0 km/h throughout.
    #[test]
    fn an_incline_zone_trims_only_to_levels_the_deck_runs_and_keeps_the_speed() {
        let mut r = incline_zone_rig();
        r.state.heart_bpm = Some(150);
        r.run_program(TILT);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, 5);
        r.run(SETTLE - 30.0);
        assert_eq!(r.deck.incline, 5, "held while the pulse settles");
        let mark = r.mark();
        let mut seen = vec![r.deck.incline];
        for _ in 0..300 {
            r.run(1.0);
            seen.push(r.deck.incline);
            assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        }
        r.state.heart_bpm = Some(195);
        for _ in 0..300 {
            r.run(1.0);
            seen.push(r.deck.incline);
            assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        }
        seen.dedup();
        assert_eq!(
            seen,
            vec![5, 6, 5, 3],
            "never 4 (skipped) or 7 (past the top)"
        );
        assert_eq!(controls(&r.commands_since(mark)), vec![]);
    }

    /// Paused with a pulse below the zone, an incline zone sends nothing that
    /// moves the belt and leaves the incline where it was.
    #[test]
    fn an_incline_zone_never_starts_a_still_belt() {
        let mut r = incline_zone_rig();
        r.run_program(TILT);
        r.run(20.0 + SETTLE);
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert_eq!(r.deck.status_code(), 10, "paused");
        let mark = r.mark();
        r.state.heart_bpm = Some(150);
        r.run(300.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert_eq!(r.deck.incline, 5);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    /// The seeded VO2 max against the deck. With no heart rate reading its
    /// climb runs the set 6.0 km/h. With a pulse above the zone the warm-up
    /// (no zone) is left alone and the climb is trimmed down by targets alone;
    /// paused at the treadmill mid-climb with a low pulse, the belt stays
    /// paused until a start press.
    #[test]
    fn the_seeded_vo2_max_trims_its_climbs_and_never_starts_a_still_belt() {
        let seeded = || {
            crate::programs::seed_programs()
                .into_iter()
                .find(|p| p.name == "VO2 max")
                .expect("seeded")
        };
        let rig = || {
            let mut r = Rig::new();
            r.state.programs.push(seeded());
            r.state.max_heart_rate = 190; // The zone is 161.5 to 180.5 bpm.
            r.run(1.0);
            r.run_program(seeded().id);
            r
        };

        // No reading: the climb holds its set speed.
        let mut r = rig();
        r.run(330.0);
        assert_eq!(r.program().step_index, 1);
        r.run(90.0);
        assert!(r.deck.running_at(6.0), "{} km/h", r.deck.speed_kmh());

        let mut r = rig();
        r.run(20.0);
        assert!(r.deck.running_at(4.5), "{} km/h", r.deck.speed_kmh());
        r.state.heart_bpm = Some(185);
        r.run(60.0);
        assert!(
            r.deck.running_at(4.5),
            "warm-up: {} km/h",
            r.deck.speed_kmh()
        );

        // Into the first climb (6.0 km/h at 10 %), still above the zone:
        // the climb holds its speed while the pulse settles, then trims.
        r.run(230.0);
        assert_eq!(r.program().step_index, 1);
        let mark = r.mark();
        r.run(SETTLE - 10.0);
        assert!(
            r.deck.running_at(6.0),
            "settling: {} km/h",
            r.deck.speed_kmh()
        );
        // ZONE_TILT (#126): the climb trims both, so the incline eases first,
        // a level every 30 s at most, and the speed holds while it can.
        r.run(40.0);
        assert!(
            r.deck.incline < 10,
            "incline first: level {}",
            r.deck.incline
        );
        assert!(
            r.deck.running_at(6.0),
            "speed held: {} km/h",
            r.deck.speed_kmh()
        );
        assert_eq!(controls(&r.commands_since(mark)), vec![]);

        // Paused at the treadmill, a pulse below the zone never resumes it.
        let t = r.t;
        r.deck.press_pause(t);
        r.run(10.0);
        assert_eq!(r.deck.status_code(), 10, "paused");
        let mark = r.mark();
        r.state.heart_bpm = Some(120);
        r.run(120.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );

        // A start press (Engage or RE-JACK) moves it again.
        r.press(DeckAction::Start);
        r.run(15.0);
        assert!(r.deck.speed_kmh() > 4.0, "{} km/h", r.deck.speed_kmh());
    }

    // ---- Zone 2 on a simulated walker ----

    /// A walker whose pulse answers the belt: heading for the share of their
    /// heart rate reserve that the walk's oxygen cost is of their VO2 max (the
    /// ACSM walking equation), with the 58 s time constant of Hunt et al.
    /// (2015), drifting up as the walk goes on, and read by a sensor that
    /// wanders a beat or two. A model for the control loop, not of a person.
    #[derive(Clone, Copy)]
    struct Walker {
        vo2_max: f32,
        rest: f32,
        /// Upward drift after the first 10 minutes, bpm a minute.
        drift: f32,
        pulse: f32,
        second: u32,
    }

    const WALKER_MAX_BPM: f32 = 190.0;

    impl Walker {
        fn new(vo2_max: f32, rest: f32, drift: f32) -> Self {
            Walker {
                vo2_max,
                rest,
                drift,
                pulse: rest + 12.0,
                second: 0,
            }
        }

        /// One second on the deck; what the sensor reads.
        fn step(&mut self, deck: &SimDeck) -> u32 {
            let cost = crate::programs::fit_to_deck::walking_vo2(
                deck.speed_kmh(),
                f32::from(deck.incline),
            );
            let share = ((cost - 3.5) / (self.vo2_max - 3.5)).clamp(0.0, 1.0);
            let drift = self.drift * (self.second as f32 / 60.0 - 10.0).max(0.0);
            let heading = self.rest + (WALKER_MAX_BPM - self.rest) * share + drift;
            self.pulse += (heading - self.pulse) / 58.0;
            self.second += 1;
            // A repeatable wander of up to 2 bpm either way.
            let wander = [0.0, 1.0, -1.0, 2.0, 0.0, -2.0, 1.0, -1.0][self.second as usize * 5 % 8];
            (self.pulse + wander).round() as u32
        }
    }

    /// The seeded Zone 2 on a deck of 0.6 to 8.0 km/h and 10 levels.
    fn zone_2_rig() -> Rig {
        let p = crate::programs::seed_programs()
            .into_iter()
            .find(|p| p.name == "Zone 2")
            .expect("seeded");
        let mut r = Rig::new();
        r.deck.set_limits(6, 80);
        r.deck.set_incline_ceiling(10);
        r.state.max_heart_rate = WALKER_MAX_BPM as u32;
        let id = p.id;
        r.state.programs.push(p);
        r.run(1.0);
        r.run_program(id);
        r
    }

    /// What a walk through the 40 minutes came to.
    #[derive(Debug, Default)]
    struct Hold {
        /// Seconds the 40 minutes ran, and of those with the true pulse in the zone.
        counted: u32,
        in_zone: u32,
        /// Seconds of climbing before they began.
        climb: u32,
        highest_pulse: f32,
        fastest: f32,
        steepest: u8,
    }

    /// Run Zone 2 to the end of its hold, `reading(second of the hold)` saying
    /// whether the sensor is there.
    fn hold_zone_2(r: &mut Rig, w: &mut Walker, sensor: impl Fn(u32) -> bool) -> Hold {
        let mut h = Hold::default();
        for _ in 0..70 * 60 {
            let on_hold = r.program().step_index == 1;
            if r.program().step_index > 1 {
                break;
            }
            let reading = w.step(&r.deck);
            r.state.heart_bpm = sensor(h.counted).then_some(reading);
            let before = r.program().seconds_remaining;
            r.run(1.0);
            if !on_hold || r.program().step_index != 1 {
                continue;
            }
            if r.program().seconds_remaining == before {
                h.climb += 1;
            } else {
                h.counted += 1;
                if (133.0..=142.5).contains(&w.pulse) {
                    h.in_zone += 1;
                }
            }
            h.highest_pulse = h.highest_pulse.max(w.pulse);
            h.fastest = h.fastest.max(r.deck.speed_kmh());
            h.steepest = h.steepest.max(r.deck.incline);
        }
        assert_eq!(r.program().step_index, 2, "into the cool-down: {h:?}");
        h
    }

    /// The hold against walkers the 4.5 km/h and 4 % start is far too easy
    /// for, about right for and too hard for, each with their pulse drifting up:
    /// the belt finds the zone and keeps the pulse there for the 40 minutes, by
    /// targets alone.
    #[test]
    fn zone_2_holds_the_pulse_for_40_minutes_whoever_walks() {
        // The last number: the fewest of the 40 minutes in the zone. The very
        // fit walker is still climbing when the wait for the zone runs out.
        for (who, vo2_max, rest, drift, least) in [
            ("very unfit, big drift", 20.0, 80.0, 0.5, 37),
            ("unfit", 25.0, 75.0, 0.25, 39),
            ("below average", 32.0, 70.0, 0.25, 39),
            ("average", 40.0, 65.0, 0.25, 39),
            ("average, big drift", 40.0, 65.0, 0.5, 39),
            ("fit", 50.0, 55.0, 0.25, 39),
            ("very fit", 60.0, 48.0, 0.25, 35),
        ] {
            let mut r = zone_2_rig();
            r.run(10.0);
            let mark = r.mark();
            let h = hold_zone_2(&mut r, &mut Walker::new(vo2_max, rest, drift), |_| true);
            println!(
                "{who}: {h:?}, ends {} km/h {} %",
                r.deck.speed_kmh(),
                r.deck.incline
            );
            assert!((2380..=2420).contains(&h.counted), "{who}: {h:?}");
            assert!(h.in_zone >= least * 60, "{who}: {h:?}");
            assert!(h.climb <= 10 * 60, "{who}: {h:?}");
            assert!(h.fastest < 8.05 && h.steepest <= 10, "{who}: {h:?}");
            assert_eq!(controls(&r.commands_since(mark)), vec![], "{who}");
        }
    }

    /// STRIDE_FIT caps the hold's speed where the walker set it. At 6.0 km/h the
    /// fit walker still gets 40 minutes in the zone; at 4.5 km/h the top
    /// incline is all there is above the start, and the belt stays at 4.5.
    #[test]
    fn stride_fit_caps_the_speed_zone_2_reaches() {
        for fit in [6.0, 4.5] {
            let mut r = zone_2_rig();
            r.state.stride_fit_kmh = Some(fit);
            let h = hold_zone_2(&mut r, &mut Walker::new(50.0, 55.0, 0.25), |_| true);
            println!("STRIDE_FIT {fit}: {h:?}");
            assert!(h.fastest < fit + 0.05, "{h:?}");
            assert_eq!(h.steepest, 10, "{h:?}");
            assert_eq!(h.in_zone >= 36 * 60, fit > 5.0, "{h:?}");
        }
    }

    /// The same fit walker with a near zone never gets there: what the full
    /// reach is for.
    #[test]
    fn a_near_zone_2_leaves_a_fit_walker_under_the_zone() {
        let mut r = zone_2_rig();
        let run = r.state.program.as_mut().unwrap();
        run.program.steps[1].zone.as_mut().unwrap().reach = None;
        let h = hold_zone_2(&mut r, &mut Walker::new(50.0, 55.0, 0.25), |_| true);
        println!("near: {h:?}");
        assert!(h.in_zone < 10 * 60, "{h:?}");
    }

    /// The sensor drops out for 5 minutes mid-hold: the belt keeps exactly the
    /// speed and incline it had, the minutes run on, and the hold picks up when
    /// the reading is back.
    #[test]
    fn zone_2_keeps_the_belt_as_it_is_while_the_reading_is_lost() {
        let mut r = zone_2_rig();
        let mut w = Walker::new(40.0, 65.0, 0.25);
        let lost = 900..1200;
        let mut held = None;
        for _ in 0..70 * 60 {
            if r.program().step_index > 1 {
                break;
            }
            let on_hold = r.program().step_index == 1;
            let done = 2400 - r.program().seconds_remaining.unwrap_or(0).min(2400);
            let gone = on_hold && lost.contains(&done);
            let reading = w.step(&r.deck);
            r.state.heart_bpm = (!gone).then_some(reading);
            r.run(1.0);
            // 5 s for a trim already on its way to reach the belt.
            if gone && done > lost.start + 5 {
                let now = (r.deck.speed_kmh(), r.deck.incline);
                assert_eq!(*held.get_or_insert(now), now, "at {done} s");
            }
            // The last minutes: back in the zone.
            if on_hold && done > 1800 {
                assert!(
                    (132.0..=143.5).contains(&w.pulse),
                    "{} at {done} s",
                    w.pulse
                );
            }
        }
        assert!(held.is_some());
        assert_eq!(r.program().step_index, 2);
    }

    /// No sensor at all: 5 minutes, 40 minutes at the step's own 4.5 km/h and
    /// 4 %, 5 minutes, and the walk ends.
    #[test]
    fn zone_2_without_a_sensor_runs_as_set() {
        let mut r = zone_2_rig();
        r.run(5.0 * 60.0 + 60.0);
        assert_eq!(r.program().step_index, 1);
        for _ in 0..38 {
            assert!(r.deck.running_at(4.5), "{} km/h", r.deck.speed_kmh());
            assert_eq!(r.deck.incline, 4);
            r.run(60.0);
        }
        r.run(2.0 * 60.0);
        assert_eq!(r.program().step_index, 2);
        r.run(6.0 * 60.0);
        assert!(r.state.program.is_none(), "done");
        assert!(r.deck.belt_still());
    }

    /// A low pulse with the belt paused mid-hold, by the app or at the
    /// treadmill, never starts it, however far the zone could reach.
    #[test]
    fn zone_2_never_starts_a_still_belt() {
        for at_the_treadmill in [false, true] {
            let mut r = zone_2_rig();
            r.run(6.0 * 60.0);
            r.state.heart_bpm = Some(100);
            r.run(120.0);
            if at_the_treadmill {
                let t = r.t;
                r.deck.press_pause(t);
            } else {
                r.press(DeckAction::Pause);
            }
            r.run(10.0);
            assert_eq!(r.deck.status_code(), 10, "paused");
            let mark = r.mark();
            r.run(15.0 * 60.0);
            assert_eq!(r.deck.status_code(), 10, "still paused");
            assert!(
                !moves_belt(&r.commands_since(mark)),
                "{:?}",
                r.commands_since(mark)
            );
        }
    }

    /// The seeded Interval walk against the deck: one press runs the warm-up
    /// and all five brisk and easy rounds with the belt moving throughout, no
    /// step waits for GO, and the end leaves a belt that was still before
    /// the program still.
    #[test]
    fn the_seeded_interval_walk_runs_every_round_without_waiting_for_go() {
        let seeded = crate::programs::seed_programs()
            .into_iter()
            .find(|p| p.name == "Interval walk")
            .expect("seeded");
        let mut r = Rig::new();
        r.state.programs.push(seeded.clone());
        r.run(1.0);
        r.run_program(seeded.id);
        r.run(60.0);
        assert!(
            r.deck.running_at(4.0),
            "warm-up: {} km/h",
            r.deck.speed_kmh()
        );

        // Each step, 60 s in: the belt runs at the step's speed, no wait.
        r.run(240.0);
        for (i, step) in seeded.steps.iter().enumerate().skip(1) {
            r.run(60.0);
            let a = r.program();
            assert_eq!((a.step_index as usize, a.wait), (i, None), "step {}", i);
            assert!(
                r.deck.running_at(step.speed_kmh),
                "step {}: {} km/h",
                i,
                r.deck.speed_kmh()
            );
            r.run(120.0);
        }

        // 35 minutes in, the program is over and the belt is still again.
        r.run(30.0);
        assert!(r.state.active_program().is_none());
        let mark = r.mark();
        r.run(30.0);
        assert!(r.deck.belt_still(), "{} km/h", r.deck.speed_kmh());
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    #[test]
    fn a_start_at_the_treadmill_on_a_waiting_program_is_its_go() {
        let mut r = Rig::new();
        r.state.programs.push(Program {
            id: 5,
            name: "Hold then walk".into(),
            steps: vec![
                ProgramStep {
                    duration_minutes: Some(1.0),
                    speed_kmh: 0.0,
                    incline_pct: 0.0,
                    zone: None,
                    kind: None,
                    pulse_end: None,
                },
                ProgramStep {
                    duration_minutes: Some(2.0),
                    speed_kmh: 3.0,
                    incline_pct: 0.0,
                    zone: None,
                    kind: None,
                    pulse_end: None,
                },
            ],
            repeat_every_minutes: None,
            note: None,
        });
        r.run(1.0);
        r.run_program(5);
        r.run(65.0);
        let a = r.program();
        assert_eq!((a.step_index, a.wait), (1, Some(ProgramWait::HoldComplete)));
        assert!(r.deck.belt_still() && r.deck.status_code() == 0);
        assert_eq!(r.commands_since(0), vec![], "the hold sent nothing");
        let mark = r.mark();
        let t = r.t;
        r.deck.press_start(t);
        r.run(15.0);
        let sent = r.commands_since(mark);
        assert!(!app_starts(&sent), "the deck started it: {sent:?}");
        assert!(sent.contains(&PacketKind::ControlSet), "{sent:?}");
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!((a.paused, a.wait), (false, None));
        assert!(r.toasts.contains(&ProgramToast::deck_go("Hold then walk")));
    }

    /// Post-meal walking at 4.0 km/h for a minute, then paused with the
    /// treadmill's own button and left for 5 s.
    fn post_meal_paused_at_the_treadmill() -> Rig {
        let mut r = Rig::new();
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(60.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let t = r.t;
        r.deck.press_pause(t);
        r.run(5.0);
        assert_eq!(r.deck.status_code(), 10, "paused");
        r
    }

    /// #158: a pause at the treadmill mid-step pauses the program with it.
    /// Its step timer stops, and nothing restarts the belt by itself.
    #[test]
    fn a_pause_at_the_treadmill_mid_step_pauses_the_program() {
        let mut r = post_meal_paused_at_the_treadmill();
        let a = r.program();
        assert_eq!((a.step_index, a.paused, a.wait), (0, true, None));
        let left = a.seconds_remaining;
        let mark = r.mark();
        r.run(300.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        let sent = r.commands_since(mark);
        assert!(!moves_belt(&sent), "{sent:?}");
        let a = r.program();
        assert!(a.paused);
        assert_eq!(a.seconds_remaining, left, "the step timer held");
    }

    /// #158: GO after a pause at the treadmill resumes the same step at its
    /// speed, and its timer runs again.
    #[test]
    fn go_resumes_the_step_after_a_pause_at_the_treadmill() {
        let mut r = post_meal_paused_at_the_treadmill();
        let left = r.program().seconds_remaining.expect("timed step");
        r.go();
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!((a.step_index, a.paused, a.wait), (0, false, None));
        r.run(30.0);
        let now_left = r.program().seconds_remaining.expect("timed step");
        assert!(now_left < left, "the timer runs: {now_left} vs {left}");
    }

    /// #158: a start at the treadmill on a program paused there stays its GO.
    #[test]
    fn a_start_at_the_treadmill_after_its_pause_is_the_programs_go() {
        let mut r = post_meal_paused_at_the_treadmill();
        let mark = r.mark();
        let t = r.t;
        r.deck.press_start(t);
        r.run(15.0);
        let sent = r.commands_since(mark);
        assert!(!app_starts(&sent), "the deck started it: {sent:?}");
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!((a.paused, a.wait), (false, None));
        assert!(r.toasts.contains(&ProgramToast::deck_go("Post-meal")));
    }

    #[test]
    fn engage_in_standby_is_refused_at_once_and_sends_no_start() {
        let mut r = Rig::new();
        let t = r.t;
        r.deck.enter_standby(t);
        r.run(2.0);
        assert!(r.state.deck_standby);
        r.press(DeckAction::Start);
        assert!(
            r.state.start_requested_at.is_none(),
            "refused before any packet"
        );
        assert!(r.state.start_blocked);
        r.run(10.0);
        assert_eq!(r.commands_since(0), vec![]);
        assert_eq!(r.deck.nacks, 0, "nothing reached the deck to refuse");
        // Woken at the deck: still nothing starts by itself.
        let t = r.t;
        r.deck.wake(t);
        r.run(10.0);
        assert_eq!(r.commands_since(0), vec![]);
        assert_eq!(r.deck.status_code(), 0);
    }

    /// The deck clamps a target to its floor and says so in the echo; the app
    /// shows "asked X, got Y" and keeps the note only for a while.
    #[test]
    fn a_target_below_the_decks_floor_is_noted_from_the_echo() {
        let mut r = Rig::new();
        r.deck.set_limits(8, 40);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(2.0);
        r.run(5.0);
        assert!(r.deck.running_at(2.0));
        assert_eq!(r.state.current_target_note(), None, "taken as asked");
        // Engage started at 0.6 and the deck took 0.8: DECK_PROFILE knows the
        // floor, so 0.6 now goes out as 0.8 and needs no note.
        assert_eq!(r.state.deck_profile.floor(), Some(8));
        let mark = r.mark();
        r.set_speed(0.6);
        r.run(3.0);
        assert!(r.deck.running_at(0.8), "{} km/h", r.deck.speed_kmh());
        assert_eq!(target_bytes_since(&r, mark), vec![8]);
        assert_eq!(r.state.current_target_note(), None);
        r.set_speed(5.0);
        r.run(2.0);
        let note = r.state.current_target_note().expect("a note");
        assert!(
            note.ends_with("4.0\u{a0}km/h") && !note.contains("5.0"),
            "the heading names what the deck took: {note}"
        );
        let hint = r.state.current_target_note_hint().expect("plain words");
        assert!(hint.ends_with("Its top speed is 4.0 km/h."), "{hint}");
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        r.run(10.0);
        assert_eq!(r.state.current_target_note(), None, "the note fades");
        r.set_speed(2.0);
        r.run(3.0);
        assert_eq!(r.state.current_target_note(), None);
    }

    #[test]
    fn a_nack_just_after_a_target_is_that_target_refused() {
        let mut r = Rig::new();
        r.state.set_test_now(r.t);
        r.state.target_pending = Some((30, 0, r.t));
        r.state.target_speed_changed = true;
        r.state.on_deck_reply(protocol::DeckReply::Nack);
        let note = r.state.current_target_note().expect("a note");
        assert!(note.starts_with("DECK_REFUSED"), "{note}");
        // The press changed the speed, so the note names the speed alone, in km/h.
        assert!(
            note.ends_with("\u{a0}km/h") && !note.contains("TILT"),
            "{note}"
        );
        let hint = r.state.current_target_note_hint().expect("plain words");
        assert!(hint.starts_with("Your treadmill turned down"), "{hint}");
        assert!(hint.ends_with("Pick another speed."), "{hint}");
        // A nack with no target in flight says nothing.
        r.state.target_note = None;
        r.state.on_deck_reply(protocol::DeckReply::Nack);
        assert_eq!(r.state.current_target_note(), None);
    }

    /// Target bytes sent since `mark`.
    fn target_bytes_since(r: &Rig, mark: usize) -> Vec<u8> {
        r.sent[mark..]
            .iter()
            .filter(|p| {
                p.bytes.len() == 15 && p.bytes[1] == 0x53 && p.bytes[2] == Control::Target as u8
            })
            .map(|p| p.bytes[3])
            .collect()
    }

    fn walking_rig(floor: u8, ceiling: u8) -> Rig {
        let mut r = Rig::new();
        r.deck.set_limits(floor, ceiling);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(2.0);
        r.run(3.0);
        assert!(r.deck.running_at(2.0));
        r
    }

    /// DECK_PROFILE learns the floor and ceiling from the echoes alone: the
    /// app sends only the targets it was asked for, and afterwards the limits
    /// shown, the stepper and a typed speed keep to them.
    #[test]
    fn the_deck_profile_learns_the_floor_and_ceiling_from_echoes() {
        // Engage starts at the 0.6 setting; the deck takes 0.8 and says so.
        let mut r = walking_rig(8, 40);
        assert_eq!(r.state.deck_profile.floor(), Some(8));
        assert_eq!(r.state.deck_profile.ceiling(), None);
        let mark = r.mark();
        r.set_speed(5.0);
        r.run(3.0);
        assert_eq!(
            target_bytes_since(&r, mark),
            vec![50],
            "nothing sent to learn"
        );
        assert_eq!(r.state.deck_profile.ceiling(), Some(40));
        assert!((r.state.min_physical_speed() - 0.8).abs() < 1e-5);
        assert!((r.state.top_hw_speed() - 4.0).abs() < 1e-5);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());

        // The deck already runs 4.0: asking 5.0 again sends nothing.
        let mark = r.mark();
        r.set_speed(4.5);
        r.run(2.0);
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.is_empty(), "{bytes:?}");
        r.press(DeckAction::SpeedUp);
        r.run(2.0);
        assert!(
            target_bytes_since(&r, mark).is_empty(),
            "the stepper stops at 4.0"
        );

        let steps = r.state.deck_speeds();
        assert_eq!(steps.first().map(|s| s.0), Some(0.8));
        assert_eq!(steps.last().map(|s| s.0), Some(4.0));

        // Down to the floor and no further: a down press there sends nothing.
        r.set_speed(0.9);
        r.run(8.0);
        r.press(DeckAction::SpeedDown);
        r.run(5.0);
        assert!(r.deck.running_at(0.8), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.press(DeckAction::SpeedDown);
        r.run(2.0);
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.is_empty(), "{bytes:?}");
        assert!(r.deck.running_at(0.8));

        // The profile outlives the connection.
        r.drop_link();
        r.run(1.0);
        assert!(r.reconnect());
        assert_eq!(r.state.deck_profile.ceiling(), Some(40));
    }

    /// A skipped in-between speed is learned from its echo, and the stepper
    /// then steps over it both ways.
    #[test]
    fn the_stepper_steps_over_a_speed_the_deck_skips() {
        let mut r = walking_rig(6, 40);
        r.deck.set_skip(15, 16);
        r.set_speed(1.4);
        r.run(3.0);
        r.press(DeckAction::SpeedUp);
        r.run(3.0);
        assert!(r.deck.running_at(1.6), "{} km/h", r.deck.speed_kmh());
        assert!(r.state.deck_profile.skips(15));
        assert!(
            r.state.current_target_note().is_some(),
            "the first time is noted"
        );
        let shown = r.state.snap_speed(1.5);
        assert!((shown - 1.6).abs() < 1e-5, "{shown}");

        let mark = r.mark();
        r.press(DeckAction::SpeedDown);
        r.run(3.0);
        r.press(DeckAction::SpeedUp);
        r.run(3.0);
        assert_eq!(
            target_bytes_since(&r, mark),
            vec![14, 16],
            "1.5 never asked again"
        );
        assert!(r.deck.running_at(1.6));
        assert!(!r
            .state
            .deck_speeds()
            .iter()
            .any(|s| (s.0 - 1.5).abs() < 1e-5));
    }

    /// HOLD_JACK (#676): + held for 3 s on a still belt does what one press
    /// does, and no more: its repeats are not taken while the belt is not
    /// running, so the belt starts (as a press may) at the same speed.
    #[test]
    fn a_held_speed_press_on_a_still_belt_is_one_press() {
        let mut once = Rig::new();
        once.run(1.0);
        once.press(DeckAction::SpeedUp);
        once.run(8.0);

        let mut held = Rig::new();
        held.run(1.0);
        held.press(DeckAction::SpeedUp);
        held.run(0.4);
        let mut taken = 0;
        for _ in 0..10 {
            taken += usize::from(held.held(DeckAction::SpeedUp));
            held.run(0.3);
        }
        held.run(4.6);
        assert_eq!(taken, 0, "no repeat on a belt that was not running");
        assert_eq!(held.deck.speed_kmh(), once.deck.speed_kmh());
        assert_eq!(held.deck.history, once.deck.history);
        assert_eq!(target_bytes_since(&held, 0), target_bytes_since(&once, 0));
    }

    /// HOLD_JACK (#676): a hold on a running belt steps once per repeat, the
    /// status polls keep going between the targets at a 300 ms repeat, and a
    /// pause mid-hold ends the steps: GO resumes at the speed from before it.
    #[test]
    fn a_held_speed_press_steps_while_the_belt_runs_and_stops_at_a_pause() {
        let mut r = walking_rig(6, 40);
        let mark = r.mark();
        r.press(DeckAction::SpeedUp);
        r.run(0.4);
        for _ in 0..5 {
            assert!(r.held(DeckAction::SpeedUp));
            r.run(0.3);
        }
        r.run(2.0);
        assert_eq!(target_bytes_since(&r, mark), vec![21, 22, 23, 24, 25, 26]);
        assert!(r.deck.running_at(2.6), "{} km/h", r.deck.speed_kmh());
        let polls = r.sent[mark..]
            .iter()
            .filter(|p| p.kind == PacketKind::PollStatus)
            .count();
        // 3.9 s at the 150 ms poll: every other write slot is still a poll.
        assert!(polls >= 12, "{polls} polls during the hold");

        r.press(DeckAction::Pause);
        r.run(0.05);
        let mark = r.mark();
        let mut taken = 0;
        for _ in 0..10 {
            taken += usize::from(r.held(DeckAction::SpeedUp));
            r.run(0.3);
        }
        assert_eq!(taken, 0, "no repeat once a pause is on its way");
        assert!(target_bytes_since(&r, mark).iter().all(|&b| b <= 26));
        r.press(DeckAction::Start);
        r.run(8.0);
        assert!(r.deck.running_at(2.6), "{} km/h", r.deck.speed_kmh());
    }

    /// HOLD_JACK (#676): a repeat never ends a safety stop in flight, as a
    /// fresh press would: the hold began before the stop.
    #[test]
    fn a_held_repeat_never_takes_over_a_safety_stop() {
        let mut r = walking_rig(6, 40);
        let now = r.t;
        r.state.set_test_now(now);
        r.state.safety_stop(now);
        assert!(!r.held(DeckAction::SpeedUp));
        assert!(r.state.stop_requested && r.state.safety_stop_in_flight);
        r.run(15.0);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Stopped);
    }

    /// After the remote moves the belt, a press steps from the deck's speed
    /// and still steps over a speed the deck skips, and keeps to the floor.
    #[test]
    fn a_press_after_the_remote_steps_from_the_deck_and_over_a_skipped_speed() {
        let mut r = walking_rig(6, 40);
        r.deck.set_skip(15, 16);
        r.set_speed(1.4);
        r.run(3.0);
        r.press(DeckAction::SpeedUp);
        r.run(3.0);
        assert!(r.deck.running_at(1.6), "{} km/h", r.deck.speed_kmh());
        assert!(r.state.deck_profile.skips(15));

        // Down to 1.4 on the remote; up on the HUD lands on the skipped 1.5,
        // so 1.6 goes out, though the app last sent 1.6 itself.
        r.remote_speed(false, 2);
        r.run(5.0);
        assert!(r.deck.running_at(1.4), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.press(DeckAction::SpeedUp);
        r.run(3.0);
        assert_eq!(target_bytes_since(&r, mark), vec![16], "1.5 skipped");
        assert!(r.deck.running_at(1.6), "{} km/h", r.deck.speed_kmh());

        // Up to 1.7 on the remote; down twice on the HUD steps 1.6, then
        // over 1.5 to 1.4.
        r.remote_speed(true, 1);
        r.run(5.0);
        assert!(r.deck.running_at(1.7), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.press(DeckAction::SpeedDown);
        r.run(3.0);
        r.press(DeckAction::SpeedDown);
        r.run(3.0);
        assert_eq!(target_bytes_since(&r, mark), vec![16, 14]);
        assert!(r.deck.running_at(1.4), "{} km/h", r.deck.speed_kmh());

        // Down to the floor on the remote; down on the HUD stays there.
        r.remote_speed(false, 8);
        r.run(5.0);
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.press(DeckAction::SpeedDown);
        r.run(3.0);
        assert!(target_bytes_since(&r, mark).iter().all(|b| *b >= 6));
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.controls_since(0, Control::Pause), 0);
    }

    /// DECK_PROFILE never moves a still belt: with a profile learned, a
    /// reconnect to a still deck, a down press and a 0 speed send no start.
    #[test]
    fn a_learned_profile_never_starts_a_still_belt() {
        let mut r = walking_rig(8, 40);
        assert_eq!(r.state.deck_profile.floor(), Some(8));
        r.press(DeckAction::Stop);
        r.run(15.0);
        assert!(r.deck.belt_still());
        r.drop_link();
        r.run(1.0);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(5.0);
        r.press(DeckAction::SpeedDown);
        r.run(5.0);
        r.set_speed(0.0);
        r.run(5.0);
        assert!(!app_starts(&r.commands_since(mark)));
        assert!(r.deck.belt_still());
        assert_eq!(r.state.snap_speed(0.0), 0.0);
    }

    /// The simulated deck in dev builds teaches the profile nothing.
    #[test]
    fn replies_are_not_learned_while_learning_is_off() {
        let mut r = Rig::new();
        r.state.profile_learning = false;
        r.deck.set_limits(8, 40);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(5.0);
        r.run(2.0);
        assert!(r.state.deck_profile.is_empty());
        assert!(r.state.current_target_note().is_some(), "still noted");
    }

    /// Incline levels are learned from the echoes like speeds: the ceiling
    /// and a skipped level, then the stepper and every send keep to them.
    #[test]
    fn the_deck_profile_learns_incline_levels_and_the_stepper_keeps_to_them() {
        let mut r = walking_rig(6, 40);
        r.deck.set_incline_ceiling(10);
        r.deck.set_incline_skip(4, 5);
        for level in [4, 15] {
            r.state.set_intent(None, Some(level), true);
            r.run(3.0);
        }
        assert!(r.state.deck_profile.skips_level(4));
        assert_eq!(r.state.deck_profile.incline_ceiling(), Some(10));
        assert_eq!(
            r.state.deck_incline_levels(),
            vec![0, 1, 2, 3, 5, 6, 7, 8, 9, 10]
        );
        assert_eq!(r.state.snap_incline_level(4), 5);
        assert_eq!(r.state.snap_incline_level(14), 10);

        // Up from 3 lands on 5, and a press at the top stays there.
        r.state.set_intent(None, Some(3), true);
        r.run(3.0);
        r.press(DeckAction::InclineUp);
        r.run(3.0);
        assert_eq!(r.state.manual_intent.map(|i| i.incline), Some(5));
        for _ in 0..8 {
            r.press(DeckAction::InclineUp);
            r.run(3.0);
        }
        assert_eq!(r.state.manual_intent.map(|i| i.incline), Some(10));
    }

    #[test]
    fn an_incline_the_deck_changed_is_noted_in_percent() {
        let mut r = Rig::new();
        r.state.set_test_now(r.t);
        r.state.target_pending = Some((30, 3, r.t));
        r.state.on_deck_reply(protocol::DeckReply::TargetEcho {
            speed: 30,
            incline: 4,
        });
        let note = r.state.current_target_note().expect("a note");
        let (a, b) = (r.state.incline_pct(3), r.state.incline_pct(4));
        assert_eq!(note, format!("DECK_ADJUSTED // TILT {b:.1}%"));
        assert_eq!(
            r.state.current_target_note_hint().as_deref(),
            Some(format!("Your treadmill took tilt {b:.1}% in place of {a:.1}%.").as_str())
        );
    }

    #[test]
    fn a_stop_spins_down_to_stopped_and_sends_nothing_after() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(30.0);
        let mark = r.mark();
        r.press(DeckAction::Stop);
        r.run(15.0);
        assert_eq!(r.commands_since(mark), vec![PacketKind::AtomicAction]);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert!(
            r.deck.history.ends_with(&[3, 4, 1, 0]),
            "{:?}",
            r.deck.history
        );
        assert!(r.deck.belt_still());
        assert_eq!(r.finalised.len(), 1, "saved once");
        assert!(
            r.finalised[0] >= 30,
            "with the deck's time: {:?}",
            r.finalised
        );
        let mark = r.mark();
        r.run(20.0);
        assert_eq!(r.commands_since(mark), vec![]);
        assert_eq!(r.sessions_started, 1);
    }

    /// POLL_RATE at its fastest: the belt still starts, changes speed,
    /// pauses, resumes and stops as at the usual rate, polls come every tick
    /// only while it moves, and a still belt is polled every `POLL_STILL` (600 ms).
    #[test]
    fn at_the_fastest_poll_rate_every_press_still_reaches_the_deck() {
        let polls = |r: &Rig, mark: usize| {
            r.sent[mark..]
                .iter()
                .filter(|p| p.kind == PacketKind::PollStatus)
                .count()
        };
        let mut r = Rig::new();
        r.state.set_poll_every(50).unwrap();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());

        let mark = r.mark();
        r.run(5.0);
        assert!(polls(&r, mark) >= 95, "{} polls in 5 s", polls(&r, mark));

        let mark = r.mark();
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert_eq!(r.controls_since(mark, Control::Pause), 1);
        assert!(r.deck.belt_still() && r.deck.status_code() == 10);
        // Paused and still: the usual rate.
        let mark = r.mark();
        r.run(6.0);
        assert!(polls(&r, mark) <= 11, "{} polls in 6 s", polls(&r, mark));

        r.press(DeckAction::Start);
        r.run(10.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());

        let mark = r.mark();
        r.press(DeckAction::Stop);
        r.run(15.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert!(r.deck.belt_still() && r.deck.status_code() == 0);
        let mark = r.mark();
        r.run(12.0);
        assert!(polls(&r, mark) <= 21, "{} polls in 12 s", polls(&r, mark));
        assert_eq!(r.commands_since(mark), vec![]);
    }

    /// Diagnostics' POLL_TEST at POLL_RATE's fastest, as on the hardware:
    /// its speeds, its 0 km/h step's pause, GO for its last step, and the
    /// end stopping the belt (it started from a still one), saving the walk.
    #[test]
    fn poll_test_runs_at_the_fastest_poll_rate() {
        let mut r = Rig::new();
        r.state.set_poll_every(50).unwrap();
        crate::traffic::add_poll_test(&mut r.state).unwrap();
        let id = r.state.programs.last().unwrap().id;
        r.run(1.0);
        r.run_program(id);
        r.run(55.0);
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        r.run(60.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        r.run(60.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        r.run(60.0);
        assert!(
            r.deck.belt_still() && r.deck.status_code() == 10,
            "the 0 km/h step pauses"
        );
        r.run(20.0);
        assert!(r.program().wait.is_some(), "the last step waits for GO");
        assert!(r.deck.belt_still(), "nothing resumes it but GO");

        r.go();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.run(45.0);
        assert!(r.state.active_program().is_none(), "the program ended");
        r.run(15.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1, "its end stops");
        assert!(r.deck.belt_still() && r.deck.status_code() == 0);
        assert_eq!(r.finalised.len(), 1, "the walk was saved");
    }

    /// The deck forgets the speed when it stops (it starts again at its own
    /// start speed), so the same speed has to be sent again after the next
    /// start on the same connection.
    #[test]
    fn a_program_run_again_after_a_stop_reaches_its_speed() {
        let mut r = post_meal_walking();
        r.press(DeckAction::Stop);
        r.run(20.0);
        assert!(r.deck.belt_still() && r.deck.status_code() == 0);
        r.run_program(POST_MEAL);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
    }

    /// The same after a pause: a paused deck resumes at its own speed only
    /// if that is what it was told last.
    #[test]
    fn engage_after_a_stop_reaches_the_speed_from_before() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(20.0);
        assert!(r.deck.running_at(3.0));
        r.press(DeckAction::Stop);
        r.run(20.0);
        assert!(r.deck.belt_still());
        r.set_speed(3.0);
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
    }

    /// Issue #58/#60: on a calibration whose km/h dips between points, the
    /// HUD's speed-up stuck at one byte (about 3.8 km/h). Every press now
    /// reaches the deck as one more 0.1 hardware step, up to the max speed,
    /// and speed-down walks it back the same way.
    #[test]
    fn speed_up_presses_reach_the_max_speed_on_a_dipping_calibration() {
        let mut r = Rig::new();
        r.state.sync_config(&crate::persistence::AppConfig {
            calibration_points: vec![
                protocol::CalibrationPoint {
                    speed: 0.6,
                    stride_length_cm: 50.0,
                    distance_scale: 0.6 / 1.46,
                    runs: 1,
                    stride_runs: 0,
                    stride_only: false,
                    learned_walks: 0,
                },
                protocol::CalibrationPoint {
                    speed: 1.5,
                    stride_length_cm: 60.0,
                    distance_scale: 1.5 / 4.84,
                    runs: 1,
                    stride_runs: 0,
                    stride_only: false,
                    learned_walks: 0,
                },
                protocol::CalibrationPoint {
                    speed: 2.0,
                    stride_length_cm: 65.0,
                    distance_scale: 2.0 / 2.97,
                    runs: 1,
                    stride_runs: 0,
                    stride_only: false,
                    learned_walks: 0,
                },
            ],
            max_speed: 5.0,
            ..Default::default()
        });
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        assert_eq!(r.deck.status_code(), 3, "running");
        r.set_speed(r.state.to_physical_speed(1.0));
        r.run(5.0);
        assert!(r.deck.running_at(1.0), "{} km/h", r.deck.speed_kmh());

        let tenths = |kmh: f32| (kmh * 10.0).round() as i32;
        let mut targets = vec![tenths(r.deck.target)];
        for _ in 0..45 {
            r.press(DeckAction::SpeedUp);
            r.run(0.5);
            targets.push(tenths(r.deck.target));
        }
        let climb: Vec<i32> = (10..=50).chain([50; 5]).collect();
        assert_eq!(targets, climb, "one byte a press, held at the top");
        r.run(10.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());

        let mut targets = vec![];
        for _ in 0..10 {
            r.press(DeckAction::SpeedDown);
            r.run(0.5);
            targets.push(tenths(r.deck.target));
        }
        assert_eq!(targets, (40..50).rev().collect::<Vec<_>>());
    }

    #[test]
    fn a_power_cut_mid_walk_comes_back_still_and_nothing_starts_it() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(15.0);
        let t = r.t;
        r.deck.power_off(t);
        r.drop_link();
        r.run(10.0);
        assert!(!r.reconnect(), "a deck that is off doesn't connect");
        let t = r.t;
        r.deck.power_on(t);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(20.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.belt_still() && r.deck.status_code() == 0);
        assert_eq!(r.finalised.len(), 1, "the walk was saved once");
    }

    /// Guided calibration: RUN on a still belt is his press. It starts the
    /// belt and brings the deck to the target's hardware speed through the
    /// current calibration; the reconnect hold never lets it start by itself.
    #[test]
    fn a_calibration_run_starts_the_belt_at_the_target_deck_speed() {
        let mut r = Rig::new();
        r.state.sync_config(&crate::persistence::AppConfig {
            calibration_points: vec![protocol::CalibrationPoint {
                speed: 4.0,
                stride_length_cm: 70.0,
                distance_scale: 0.8,
                runs: 1,
                stride_runs: 0,
                stride_only: false,
                learned_walks: 0,
            }],
            ..Default::default()
        });
        r.run(5.0);
        assert!(r.deck.belt_still(), "nothing starts before RUN");
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 4.0).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.state.hardware_speed, 4.0);
        // A repeat at another speed changes the belt without stopping it.
        let mark = r.mark();
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 2.5).unwrap();
        r.run(10.0);
        assert!(r.deck.running_at(2.5), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
    }

    /// A calibration run's belt paused at the treadmill's own buttons.
    fn paused_at_treadmill_during_a_run(kmh: f32) -> Rig {
        let mut r = Rig::new();
        r.run(5.0);
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, kmh).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(kmh), "{} km/h", r.deck.speed_kmh());
        let t = r.t;
        r.deck.press_pause(t);
        r.run(5.0);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Paused);
        r
    }

    /// GROUND_TRUTH (#169): the belt paused at the treadmill stays paused
    /// with no press, and RUN at the speed it paused at resumes it, as GO
    /// does, though the target is no higher than the paused speed.
    #[test]
    fn a_calibration_run_at_the_same_speed_resumes_a_belt_paused_at_the_treadmill() {
        let mut r = paused_at_treadmill_during_a_run(3.0);
        let mark = r.mark();
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "no resume without the press");
        assert!(!app_starts(&r.commands_since(mark)));

        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 3.0).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
    }

    /// GROUND_TRUTH (#169): RUN at another speed, slower than the paused
    /// one, resumes the paused belt at the run's speed.
    #[test]
    fn a_calibration_run_at_another_speed_resumes_a_paused_belt_at_that_speed() {
        let mut r = paused_at_treadmill_during_a_run(3.0);
        r.run(10.0);
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 2.0).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.state.hardware_speed, 2.0);
    }

    /// GROUND_TRUTH (#169): after STOP the belt stays still with no press,
    /// and RUN starts it at the run's speed.
    #[test]
    fn a_calibration_run_starts_a_stopped_belt() {
        let mut r = Rig::new();
        r.run(5.0);
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 3.0).unwrap();
        r.run(20.0);
        r.press(crate::engine::DeckAction::Stop);
        r.run(15.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        r.run(60.0);
        assert!(r.deck.belt_still(), "no start without the press");
        assert!(!app_starts(&r.commands_since(mark)));

        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 3.0).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
    }

    /// GROUND_TRUTH: tapping the passes of the belt mark only reads the
    /// deck. Nine taps measure the belt without one packet that could move
    /// it; the belt keeps the run's speed; after STOP a tap on the still belt
    /// is not taken and nothing starts the belt again.
    #[test]
    fn tapping_a_calibration_run_never_moves_the_belt() {
        let mut r = Rig::new();
        r.run(5.0);
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 3.0).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());

        // A 3 m loop at 3.0 km/h passes every 3.6 s.
        let mut run = crate::calibration::Run::new(3.0, 300.0);
        let mark = r.mark();
        for _ in 0..9 {
            run.tap(r.t, r.state.hardware_speed, |_| 70.0);
            r.run(3.6);
            run.sample(r.state.hardware_speed);
        }
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let v = run.view(r.t);
        assert_eq!(v.phase, crate::calibration::CalibrationPhase::Measured);
        let res = v.result.unwrap();
        assert!((res.real_kmh - 3.0).abs() < 0.05, "{}", res.real_kmh);
        assert!((res.point.distance_scale - 1.0).abs() < 0.02);

        // STOP, then a tap on the still belt: not taken, nothing moves it.
        r.press(crate::engine::DeckAction::Stop);
        r.run(10.0);
        assert!(r.deck.belt_still());
        let mut run = crate::calibration::Run::new(3.0, 300.0);
        let mark = r.mark();
        for _ in 0..5 {
            run.tap(r.t, r.state.hardware_speed, |_| 70.0);
            r.run(3.6);
        }
        assert_eq!(run.view(r.t).passes, 0);
        assert!(!moves_belt(&r.commands_since(mark)));
        assert!(r.deck.belt_still(), "a tap never starts the belt");
    }

    /// GROUND_TRUTH's footstep phase: on a measured belt, TAP STEPS and 21
    /// footsteps only read the deck. Not one packet that could move the belt;
    /// the belt keeps the timed speed; the stride is the belt over the
    /// cadence. STOP mid-steps ends the steps, keeps the belt result, and a
    /// footstep on the still belt never starts it again.
    #[test]
    fn tapping_footsteps_never_moves_the_belt() {
        let mut r = Rig::new();
        r.run(5.0);
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 3.0).unwrap();
        r.run(20.0);
        let mut run = crate::calibration::Run::new(3.0, 300.0);
        for _ in 0..9 {
            run.tap(r.t, r.state.hardware_speed, |_| 70.0);
            r.run(3.6);
            run.sample(r.state.hardware_speed);
        }
        assert_eq!(
            run.view(r.t).phase,
            crate::calibration::CalibrationPhase::Measured
        );

        // A step every 0.6 s at 3.0 km/h: 100 a minute, 50 cm. The footstep
        // that settles it saves the stride by itself, in the points alone.
        run.autosave(&mut r.state).unwrap();
        let mark = r.mark();
        run.start_steps(&mut r.state).unwrap();
        assert!(run.listening(), "footsteps are taps too");
        let mut saved = None;
        for _ in 0..21 {
            saved = saved.or(run.step_tap(r.t, &mut r.state));
            r.run(0.6);
            run.sample(r.state.hardware_speed);
        }
        assert!(saved.is_some(), "saved by itself");
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let v = run.view(r.t);
        let steps = v.steps.unwrap();
        assert_eq!(steps.phase, crate::calibration::CalibrationPhase::Measured);
        let res = steps.result.unwrap();
        assert!((res.cadence_spm.unwrap() - 100.0).abs() < 1.0);
        assert!((res.point.stride_length_cm - 50.0).abs() < 1.0);
        assert!(!run.listening());

        // UNDO and TAP AGAIN on the steps change only the points.
        let mark = r.mark();
        run.steps_undo(&mut r.state).unwrap();
        run.start_steps(&mut r.state).unwrap();
        for _ in 0..5 {
            run.step_tap(r.t, &mut r.state);
            r.run(0.6);
        }
        assert!(!moves_belt(&r.commands_since(mark)));
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());

        // STOP mid-steps, then footsteps on the still belt.
        r.press(crate::engine::DeckAction::Stop);
        r.run(10.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        for _ in 0..5 {
            run.step_tap(r.t, &mut r.state);
            r.run(0.6);
            run.sample(r.state.hardware_speed);
        }
        assert_eq!(
            run.view(r.t).steps.unwrap().steps,
            0,
            "no step on a still belt"
        );
        assert!(!moves_belt(&r.commands_since(mark)));
        assert!(r.deck.belt_still(), "a footstep never starts the belt");
    }

    /// Tap the open GROUND_TRUTH run until it measures, as if the belt really
    /// ran at the deck's speed over `factor`: a 300 cm loop's passes come
    /// that far apart. Gives what the taps saved.
    fn tap_until_measured(
        r: &mut Rig,
        factor: f32,
    ) -> Option<Vec<crate::protocol::CalibrationPoint>> {
        let mut saved = None;
        for _ in 0..12 {
            let real_ms = r.state.hardware_speed / factor / 3.6;
            saved = saved.or(crate::calibration::tap(&mut r.state, r.t).unwrap());
            r.run(3.0 / real_ms as f64);
        }
        saved
    }

    /// A GROUND_TRUTH run at 3.0 km/h measured and saved over a deck that
    /// really runs at the deck's speed over 0.95, its frames feeding the
    /// footstep phase. `walker` is somebody walking on the belt meanwhile
    /// (off: the user stood on the rails, so the counter never counted).
    /// The poll is left at its 600 ms start rate: the phase raises it.
    fn gait_sync_rig(walker: bool, double_every: u64) -> Rig {
        crate::calibration::close_all();
        crate::calibration::set_belt_for_test(Some(300.0));
        let mut r = Rig::new();
        r.gait_sync = true;
        r.state.easy_start_enabled = false;
        r.deck.double_every(double_every);
        r.deck.set_walker(walker, r.t);
        r.run(5.0);
        r.state.set_test_now(r.t);
        crate::calibration::run_start(&mut r.state, 3.0).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(tap_until_measured(&mut r, 0.95).is_some(), "the belt saved");
        assert_eq!(r.state.footfall.live(), walker);
        // POLL_RATE at 600 ms (picked in Diagnostics; 150 is the default since
        // #473), so the footstep phase's own FOOTSTEP_POLL shows.
        r.state.set_poll_every(600).unwrap();
        r
    }

    /// The open run's footstep phase as the windows see it.
    fn gait_sync_view(r: &Rig) -> crate::calibration::StepRunView {
        crate::calibration::snapshot(&r.state)
            .run
            .and_then(|v| v.steps)
            .expect("the footstep phase is open")
    }

    /// GAIT_SYNC on a deck whose counter is live: TAP STEPS, then the user
    /// only walks. The deck's steps are counted with its doubles dropped
    /// (the phase polls at 150 ms for the rule), a counter reset mid-count
    /// loses nothing, and about a minute in the cadence settles and the
    /// stride saves by itself, through the same save and UNDO as a tapped
    /// one. Not one packet that could move the belt; the poll goes back to
    /// 600 ms once the stride is saved.
    #[test]
    fn gait_sync_counts_the_decks_steps_and_saves_the_stride() {
        let _globals = crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut r = gait_sync_rig(true, 5);
        let belt_point = r.state.calibration_points.clone();
        assert_eq!(r.state.poll_interval(), Duration::from_millis(600));
        let mark = r.mark();
        r.state.set_test_now(r.t);
        assert_eq!(crate::calibration::steps_start(&mut r.state), Ok(None));
        assert_eq!(
            r.state.poll_interval(),
            crate::engine::FOOTSTEP_POLL,
            "the double-step rule needs the fast poll"
        );
        r.run(20.0);
        let v = gait_sync_view(&r);
        assert_eq!(v.source, crate::calibration::StepSource::Deck);
        assert_eq!(v.phase, crate::calibration::CalibrationPhase::Tapping);
        assert!(v.steps > 15 && v.doubles > 2, "{v:?}");
        // The counter drops to 0 mid-count.
        r.deck.reset_step_count(r.t);
        r.run(30.0);
        let v = gait_sync_view(&r);
        assert_eq!(v.result, None, "{v:?}");
        assert_eq!(v.note, None, "a reset says nothing");
        r.run(25.0);
        let v = gait_sync_view(&r);
        assert_eq!(
            v.phase,
            crate::calibration::CalibrationPhase::Measured,
            "{v:?}"
        );
        assert!(v.saved);
        // The walker steps every 0.74 m the deck reports, 67.6 steps a minute.
        // The belt run measured the real speed (3.0 / 0.95 km/h in the sim,
        // within the tap run's error), and the stride is that speed over the
        // cadence: 74 cm scaled by the measured real/reported speed.
        let res = v.result.unwrap();
        let want_cm = 74.0 * res.real_kmh / res.reported_kmh;
        assert!(
            (res.point.stride_length_cm - want_cm).abs() < 0.8,
            "{want_cm} cm, {res:?}"
        );
        assert!((res.cadence_spm.unwrap() - 3.0 / 3.6 / 0.74 * 60.0).abs() < 0.7);
        let p = &r.state.calibration_points[0];
        assert_eq!(p.stride_runs, 1, "counted like a tapped stride");
        assert_eq!(p.distance_scale, belt_point[0].distance_scale);
        assert_eq!(p.runs, belt_point[0].runs);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        r.run(1.0);
        assert_eq!(r.state.poll_interval(), Duration::from_millis(600));

        // UNDO puts the belt's point back, as for a tapped stride.
        r.state.set_test_now(r.t);
        crate::calibration::steps_undo(&mut r.state).unwrap();
        assert_eq!(r.state.calibration_points, belt_point);
        crate::calibration::close_all();
    }

    /// GAIT_SYNC on a deck whose counter never counted: the user taps, as
    /// before, and the poll stays fast only while the phase is open. Once
    /// the link drops mid-count on a live deck, the phase falls back to
    /// tapping and says so, then counts again when the counter is live
    /// again with no tap taken.
    #[test]
    fn gait_sync_taps_without_a_live_counter_and_after_a_link_drop() {
        let _globals = crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // The walker stays on the rails: the counter never counts.
        let mut r = gait_sync_rig(false, 0);
        r.state.set_test_now(r.t);
        crate::calibration::steps_start(&mut r.state).unwrap();
        r.run(5.0);
        assert_eq!(
            gait_sync_view(&r).source,
            crate::calibration::StepSource::Taps
        );
        let mut saved = None;
        for _ in 0..22 {
            saved = saved.or(crate::calibration::tap(&mut r.state, r.t).unwrap());
            r.run(0.6);
        }
        assert!(saved.is_some(), "tapped strides save as before");
        assert!(gait_sync_view(&r).result.is_some());
        r.run(1.0);
        assert_eq!(r.state.poll_interval(), Duration::from_millis(600));
        crate::calibration::close_all();

        // A live deck, the link dropping 20 s into the count.
        let mut r = gait_sync_rig(true, 0);
        r.state.set_test_now(r.t);
        crate::calibration::steps_start(&mut r.state).unwrap();
        r.run(20.0);
        assert_eq!(
            gait_sync_view(&r).source,
            crate::calibration::StepSource::Deck
        );
        r.drop_link();
        r.run(3.0);
        assert!(r.reconnect());
        r.run(0.7);
        // From here on (the reconnect itself sends the belt's target again).
        let mark = r.mark();
        let v = gait_sync_view(&r);
        assert_eq!(
            (v.source, v.steps),
            (crate::calibration::StepSource::Taps, 0)
        );
        assert!(v
            .note
            .unwrap()
            .contains("press TAP or Space at each footstep"));
        // Walking on: the counter is live again within a few frames.
        r.run(5.0);
        assert_eq!(
            gait_sync_view(&r).source,
            crate::calibration::StepSource::Deck
        );
        r.run(70.0);
        assert!(gait_sync_view(&r).saved, "{:?}", gait_sync_view(&r));
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        crate::calibration::close_all();
    }

    /// The whole guided walk: "What's the fastest you'll walk?" plans the
    /// speeds and moves nothing. Each speed's RUN is the only thing that
    /// moves the belt: the taps, the saves and the plan never do, STOP stops
    /// it and nothing starts it again until his next RUN. The deck here is
    /// straight, so the midpoint check agrees and the walk ends there.
    #[test]
    fn a_guided_calibration_only_moves_the_belt_on_his_run() {
        let _globals = crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::calibration::close_all();
        crate::calibration::set_belt_for_test(Some(300.0));
        let mut r = Rig::new();
        r.run(5.0);
        let factor = |kmh: f32| 0.9 + 0.02 * kmh;

        // The question plans; the belt stays still.
        let mark = r.mark();
        crate::calibration::guide_start(&r.state, 5.0).unwrap();
        r.run(20.0);
        assert!(!moves_belt(&r.commands_since(mark)));
        assert!(
            r.deck.belt_still(),
            "picking a top speed never starts the belt"
        );
        let slow = crate::calibration::snapshot(&r.state)
            .guide
            .unwrap()
            .slow_kmh;

        // RUN on the slowest speed, his press: the belt starts there.
        r.state.set_test_now(r.t);
        crate::calibration::guide_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(slow), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        assert!(
            tap_until_measured(&mut r, factor(slow)).is_some(),
            "saved by itself"
        );
        r.run(20.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.running_at(slow), "the belt waits at {slow} for RUN");

        // RUN on the top speed, then STOP mid-tapping: the run closes, the
        // walk waits on the same speed, and nothing restarts the belt.
        r.state.set_test_now(r.t);
        crate::calibration::guide_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        crate::calibration::tap(&mut r.state, r.t).unwrap();
        crate::calibration::on_stop();
        r.press(crate::engine::DeckAction::Stop);
        r.run(20.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        r.run(30.0);
        assert!(!moves_belt(&r.commands_since(mark)));
        assert!(r.deck.belt_still(), "nothing restarts the belt after STOP");
        let snap = crate::calibration::snapshot(&r.state);
        assert_eq!(snap.run, None);
        assert_eq!(snap.guide.as_ref().unwrap().next_kmh, Some(5.0));

        // His RUN again, then the taps.
        r.state.set_test_now(r.t);
        crate::calibration::guide_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        assert!(tap_until_measured(&mut r, factor(5.0)).is_some());
        r.run(20.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?} at {} km/h",
            r.commands_since(mark),
            r.deck.speed_kmh()
        );
        let guide = crate::calibration::snapshot(&r.state).guide.unwrap();
        let mid = guide.next_kmh.expect("the midpoint check is next");
        assert_eq!(guide.checks.len(), 1);
        assert!(r.deck.running_at(5.0), "the belt waits at 5.0 for RUN");

        // RUN on the midpoint: the check agrees and the walk is done.
        r.state.set_test_now(r.t);
        crate::calibration::guide_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(mid), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        assert!(tap_until_measured(&mut r, factor(mid)).is_some());
        r.run(30.0);
        assert!(!moves_belt(&r.commands_since(mark)));
        let guide = crate::calibration::snapshot(&r.state).guide.unwrap();
        assert_eq!(guide.next_kmh, None, "done: {guide:?}");
        assert_eq!(
            guide.checks[0].verdict,
            crate::calibration::CheckVerdict::Agreed
        );
        assert!(guide.remaining_error_pct.unwrap() < 2.0);
        assert_eq!(r.state.calibration_points.len(), 3);
        assert!(crate::calibration::guide_run(&mut r.state).is_err());
        crate::calibration::close_all();
    }

    /// The owner's walk on hardware (#169): the belt paused at the treadmill,
    /// RUN on the slowest speed resumes it there, then the remote takes the
    /// deck 0.6 faster before the taps. The run is measured and saved at the
    /// speed the deck ran, the walk's slowest end moves there and says so,
    /// the belt keeps that speed, and the walk carries on to the top speed
    /// and the midpoint check.
    #[test]
    fn a_guided_run_the_deck_ran_faster_moves_the_walk_to_that_speed() {
        let _globals = crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::calibration::close_all();
        crate::calibration::set_belt_for_test(Some(300.0));
        let mut r = Rig::new();
        r.run(5.0);
        crate::calibration::guide_start(&r.state, 4.0).unwrap();
        let slow = crate::calibration::snapshot(&r.state)
            .guide
            .unwrap()
            .slow_kmh;
        r.state.set_test_now(r.t);
        crate::calibration::guide_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(slow), "{} km/h", r.deck.speed_kmh());
        let t = r.t;
        r.deck.press_pause(t);
        r.run(5.0);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Paused);

        // RUN on the paused belt at the same speed resumes it.
        r.state.set_test_now(r.t);
        crate::calibration::guide_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(slow), "{} km/h", r.deck.speed_kmh());

        // The remote takes the deck faster, then the taps.
        r.remote_speed(true, 6);
        r.run(10.0);
        let ran = ((slow + 0.6) * 10.0).round() / 10.0;
        assert!(r.deck.running_at(ran), "{} km/h", r.deck.speed_kmh());
        assert!(tap_until_measured(&mut r, 0.9).is_some(), "saved");
        r.run(20.0);
        assert!(
            r.deck.running_at(ran),
            "the belt keeps {ran}: {}",
            r.deck.speed_kmh()
        );

        let snap = crate::calibration::snapshot(&r.state);
        let result = snap.run.as_ref().unwrap().result.as_ref().unwrap();
        assert!((result.point.speed - ran).abs() < 0.05);
        let speeds: Vec<f32> = r.state.calibration_points.iter().map(|p| p.speed).collect();
        assert_eq!(speeds.len(), 1);
        assert!((speeds[0] - ran).abs() < 0.05, "{speeds:?}");
        let guide = snap.guide.unwrap();
        assert!((guide.slow_kmh - ran).abs() < 0.05, "{guide:?}");
        assert!(!guide.speeds.iter().any(|s| (s.kmh - slow).abs() < 0.05));
        assert!(guide.note.as_deref().unwrap().contains("slowest"));
        assert_eq!(guide.next_kmh, Some(4.0));

        // The walk carries on: RUN on the top speed, then the midpoint.
        r.state.set_test_now(r.t);
        crate::calibration::guide_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert!(tap_until_measured(&mut r, 0.9).is_some());
        r.run(10.0);
        let guide = crate::calibration::snapshot(&r.state).guide.unwrap();
        let mid = guide.next_kmh.expect("the midpoint is next");
        assert!(mid > ran && mid < 4.0, "{mid}");
        assert_eq!(guide.note, None);
        crate::calibration::close_all();
    }

    /// RUN ALL: the press runs the slowest speed. Taps and saving never move
    /// the belt; STOP stops it, closes the open run, and nothing starts the
    /// belt again until his RUN on the next speed.
    #[test]
    fn a_calibration_sweep_only_moves_the_belt_on_his_run() {
        let _globals = crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut r = Rig::new();
        r.run(5.0);
        r.state.set_test_now(r.t);
        crate::calibration::set_belt_for_test(None);
        let refused = crate::calibration::sweep_start_over(&mut r.state, &[4.0, 3.0]).unwrap_err();
        assert!(refused.contains("belt loop"), "{refused}");
        r.run(5.0);
        assert!(r.deck.belt_still(), "no belt length, no RUN");
        crate::calibration::set_belt_for_test(Some(300.0));
        r.state.set_test_now(r.t);
        crate::calibration::sweep_start_over(&mut r.state, &[4.0, 3.0]).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());

        // Taps through the shared command path, as the TAP button and
        // Alt+Space send them: the run listens, and nothing reaches the belt.
        assert!(crate::calibration::tap_listening());
        let mark = r.mark();
        for _ in 0..4 {
            crate::calibration::tap(&mut r.state, r.t).unwrap();
            r.run(3.6);
        }
        assert!(!moves_belt(&r.commands_since(mark)));
        let snap = crate::calibration::snapshot(&r.state);
        assert_eq!(snap.run.as_ref().map(|v| v.passes), Some(4));
        assert_eq!(snap.belt_cm, Some(300.0));

        // SAVE: the belt keeps 3.0 until RUN.
        crate::calibration::sweep_next(true).unwrap();
        r.run(10.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());

        // RUN on 4.0, then STOP mid-settle: the run closes, the sweep waits.
        r.state.set_test_now(r.t);
        crate::calibration::sweep_run(&mut r.state).unwrap();
        r.run(10.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        crate::calibration::on_stop();
        r.press(crate::engine::DeckAction::Stop);
        r.run(10.0);
        assert!(r.deck.belt_still());
        let snap = crate::calibration::snapshot(&r.state);
        assert_eq!(snap.run, None);
        assert_eq!(snap.sweep.as_ref().and_then(|s| s.current), Some(1));

        let mark = r.mark();
        r.run(20.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.belt_still(), "nothing restarts the belt after STOP");

        r.state.set_test_now(r.t);
        crate::calibration::sweep_run(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        crate::calibration::sweep_next(false).unwrap();
        let snap = crate::calibration::snapshot(&r.state);
        assert_eq!(snap.sweep.unwrap().current, None, "both speeds done");
        crate::calibration::close_all();

        // RUN ALL from the dashboard walks the stored list (the defaults
        // here), and its press runs the slowest.
        r.state.set_test_now(r.t);
        crate::calibration::sweep_start(&mut r.state).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        let snap = crate::calibration::snapshot(&r.state);
        assert_eq!(
            snap.sweep.unwrap().targets_kmh,
            crate::calibration::targets()
        );
        crate::calibration::close_all();
    }

    /// DECK_SWEEP: on a moving belt it asks every unlearned speed in turn,
    /// learns the deck's floor, ceiling and skipped speeds from the replies,
    /// sends no start, pause or stop, and puts the belt back at its speed.
    #[test]
    fn a_deck_sweep_learns_every_speed_and_returns_the_belt() {
        let mut r = walking_rig(8, 30);
        r.deck.set_skip(15, 16);
        r.state.max_speed = 3.5;
        r.run(3.0);
        let mark = r.mark();
        r.state.profile_sweep_start().unwrap();
        r.run(120.0);
        assert!(r.state.profile_sweep.is_none(), "the sweep finished");
        assert_eq!(r.state.deck_profile.floor(), Some(8));
        assert_eq!(r.state.deck_profile.ceiling(), Some(30));
        assert!(r.state.deck_profile.skips(15));
        assert!(r.state.deck_profile.knows(22));
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        assert_eq!(r.controls_since(mark, Control::Start), 0);
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
    }

    /// DECK_SWEEP only runs on a moving belt, and anything else that takes the
    /// belt (STOP, a speed set by hand) ends it without starting anything.
    #[test]
    fn a_deck_sweep_needs_a_moving_belt_and_ends_when_the_belt_is_taken() {
        let mut r = Rig::new();
        r.run(5.0);
        assert!(r.state.profile_sweep_start().is_err(), "a still belt");
        assert!(r.deck.belt_still());

        let mut r = walking_rig(0, u8::MAX);
        r.state.profile_sweep_start().unwrap();
        r.run(6.0);
        assert!(r.state.profile_sweep.is_some());
        r.set_speed(3.0);
        r.run(5.0);
        assert!(r.state.profile_sweep.is_none(), "a hand speed ends it");
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());

        r.state.profile_sweep_start().unwrap();
        r.run(4.0);
        r.press(DeckAction::Stop);
        r.run(10.0);
        assert!(r.state.profile_sweep.is_none());
        assert!(r.deck.belt_still(), "nothing restarts the belt");
    }

    /// A walking rig with the DECK_SWEEP switch on and a sweep running.
    fn sweeping_rig() -> Rig {
        let mut r = walking_rig(0, u8::MAX);
        r.state.max_speed = 6.0;
        r.state.profile_sweep_start().unwrap();
        r.run(9.0);
        assert!(r.state.profile_sweep.is_some());
        r
    }

    /// A pause at the treadmill mid-sweep: the next sweep step lands before
    /// the deck's paused status arrives, and still nothing resumes the belt.
    /// The speed goes back to the one from before the sweep, and GO resumes
    /// the belt there.
    #[test]
    fn a_pause_at_the_treadmill_mid_sweep_is_never_resumed_by_the_sweep() {
        let mut r = sweeping_rig();
        let mark = r.mark();
        r.deck.press_pause(r.t);
        // Force the next step at once, while the engine still reads Running.
        assert!(r.state.last_status.is_moving());
        let before = r.state.manual_intent.expect("an intent").speed;
        r.state.profile_sweep_step_due_for_test();
        r.state.tick_profile_sweep(r.t);
        let stepped = r.state.manual_intent.expect("an intent").speed;
        assert!(
            stepped > before,
            "the sweep stepped up: {before} -> {stepped}"
        );
        // Then the paused status arrives before the engine sends that step.
        let frame = r.deck.current_frame();
        r.rx(&frame);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Paused);
        // The engine runs before the next once-a-second sweep tick.
        r.last_second = r.t;
        r.run(30.0);
        assert!(r.state.profile_sweep.is_none(), "the pause ends the sweep");
        assert!(!r.deck.running_at(0.1), "{} km/h", r.deck.speed_kmh());
        assert!(!app_starts(&r.commands_since(mark)), "no start or resume");
        assert_eq!(r.controls_since(mark, Control::Start), 0);
        assert!(
            r.state.hold_auto_start,
            "automatic starts held until a press"
        );
        let back = r.state.manual_intent.expect("an intent").speed;
        assert!((back - 2.0).abs() < 0.06, "back at the start speed: {back}");

        r.press(DeckAction::Start);
        r.run(10.0);
        assert!(
            r.deck.running_at(2.0),
            "GO resumes at {} km/h",
            r.deck.speed_kmh()
        );
    }

    /// A speed press on the deck's own remote takes the belt: the sweep ends
    /// and the remote's speed stands.
    #[test]
    fn a_remote_speed_press_ends_the_deck_sweep() {
        let mut r = sweeping_rig();
        r.remote_speed(true, 2);
        let deck_speed = r.deck.speed_kmh();
        r.run(5.0);
        assert!(r.state.profile_sweep.is_none(), "the remote ends it");
        r.run(10.0);
        assert!(
            (r.deck.speed_kmh() - deck_speed).abs() < 0.15,
            "{} km/h after {deck_speed}",
            r.deck.speed_kmh()
        );
    }

    /// DECK_SWEEP has no switch: a press on a still belt is refused, and
    /// neither kind of sweep sends a start or any target, so the belt stays
    /// still.
    #[test]
    fn a_deck_sweep_on_a_still_belt_is_refused_and_starts_nothing() {
        let mut r = Rig::new();
        r.state.max_incline = 15;
        r.run(1.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        let err = r.state.profile_sweep_start().unwrap_err();
        assert!(err.contains("Start your belt first"), "{err}");
        let err = r.state.profile_sweep_incline_start().unwrap_err();
        assert!(err.contains("Start your belt first"), "{err}");
        r.run(10.0);
        assert!(r.state.profile_sweep.is_none());
        assert!(r
            .commands_since(mark)
            .iter()
            .all(|k| !matches!(k, PacketKind::ControlSet | PacketKind::HandshakeStart)));
        assert!(r.deck.belt_still());
    }

    /// DECK_SWEEP over the incline levels: on a moving belt it asks every
    /// unlearned level in turn, learns the deck's top level and a skipped
    /// level from the replies, leaves the speed alone, sends no start, pause
    /// or stop, and puts the incline back where it was.
    #[test]
    fn an_incline_sweep_learns_every_level_and_returns_the_incline() {
        let mut r = walking_rig(0, u8::MAX);
        r.deck.set_incline_ceiling(10);
        r.deck.set_incline_skip(4, 5);
        r.state.max_incline = 15;
        r.press(DeckAction::InclineUp);
        r.press(DeckAction::InclineUp);
        r.run(5.0);
        assert_eq!(r.deck.incline, 2);
        let mark = r.mark();
        r.state.profile_sweep_incline_start().unwrap();
        assert_eq!(
            r.state.profile_sweep_kind(),
            Some(crate::profile_sweep::SweepKind::Incline)
        );
        let view = r.state.profile_sweep_view().expect("a view");
        assert_eq!(view.level, Some(1), "lowest first");
        r.run(20.0);
        assert!(r.state.profile_sweep.is_some());
        assert!(r.deck.running_at(2.0), "the speed stays");
        r.run(100.0);
        assert!(r.state.profile_sweep.is_none(), "the sweep finished");
        let p = &r.state.deck_profile;
        assert_eq!(p.incline_ceiling(), Some(10));
        assert!(p.skips_level(4));
        assert!(p.knows_level(1) && p.knows_level(9));
        assert!(
            !p.knows_level(14),
            "nothing asked above the top level once seen"
        );
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        assert_eq!(r.controls_since(mark, Control::Start), 0);
        assert_eq!(r.deck.incline, 2, "back at the start incline");
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        let err = r.state.profile_sweep_incline_start().unwrap_err();
        assert!(err.contains("already learned"), "{err}");
    }

    /// The incline sweep never goes above the Highest incline level setting.
    #[test]
    fn an_incline_sweep_stops_at_the_highest_incline_level_setting() {
        let mut r = walking_rig(0, u8::MAX);
        r.state.max_incline = 5;
        r.state.profile_sweep_incline_start().unwrap();
        assert_eq!(r.state.profile_sweep_view().map(|v| v.total), Some(5));
        let mut highest = 0;
        for _ in 0..60 {
            r.run(1.0);
            highest = highest.max(r.deck.incline);
        }
        assert!(r.state.profile_sweep.is_none());
        assert_eq!(highest, 5);
        assert!(!r.state.deck_profile.knows_level(6));
    }

    /// The incline sweep needs the switch and a moving belt, one sweep runs at
    /// a time, and an incline set by hand, a speed set by hand or STOP on the
    /// sweep ends it. STOP on the sweep puts the incline back.
    #[test]
    fn an_incline_sweep_needs_a_moving_belt_and_ends_when_the_belt_is_taken() {
        let mut r = Rig::new();
        r.run(5.0);
        assert!(
            r.state.profile_sweep_incline_start().is_err(),
            "a still belt"
        );
        assert!(r.deck.belt_still());

        let mut r = walking_rig(0, u8::MAX);
        r.state.max_incline = 15;
        r.state.profile_sweep_incline_start().unwrap();
        assert!(
            r.state.profile_sweep_start().is_err(),
            "one sweep at a time"
        );
        r.run(9.0);
        assert!(r.state.profile_sweep.is_some());
        r.press(DeckAction::InclineDown);
        r.run(3.0);
        assert!(r.state.profile_sweep.is_none(), "an incline press ends it");
        let pressed = r.deck.incline;
        r.run(10.0);
        assert_eq!(r.deck.incline, pressed, "the press stands");

        r.state.profile_sweep_incline_start().unwrap();
        r.run(9.0);
        r.set_speed(2.5);
        r.run(3.0);
        assert!(r.state.profile_sweep.is_none(), "a hand speed ends it");
        assert!(r.deck.running_at(2.5), "{} km/h", r.deck.speed_kmh());

        let start = r.deck.incline;
        r.state.profile_sweep_incline_start().unwrap();
        r.run(9.0);
        assert_ne!(r.deck.incline, start, "the sweep moved the incline");
        let mark = r.mark();
        r.state.profile_sweep_stop();
        r.run(5.0);
        assert_eq!(r.deck.incline, start, "STOP on the sweep puts it back");
        assert!(r.deck.running_at(2.5), "the belt keeps going");
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// A walking rig with an incline sweep running, from flat.
    fn incline_sweeping_rig() -> Rig {
        let mut r = walking_rig(0, u8::MAX);
        r.state.max_incline = 15;
        r.state.profile_sweep_incline_start().unwrap();
        r.run(9.0);
        assert!(r.state.profile_sweep.is_some());
        assert!(r.deck.incline > 0);
        r
    }

    /// A pause at the treadmill mid incline sweep: the next sweep step lands
    /// before the deck's paused status arrives, and still nothing resumes the
    /// belt. The incline goes back to the one from before the sweep, and GO
    /// resumes the belt there.
    #[test]
    fn a_pause_at_the_treadmill_mid_incline_sweep_is_never_resumed() {
        let mut r = incline_sweeping_rig();
        let mark = r.mark();
        r.deck.press_pause(r.t);
        // Force the next step at once, while the engine still reads Running.
        assert!(r.state.last_status.is_moving());
        let before = r.state.manual_intent.expect("an intent").incline;
        r.state.profile_sweep_step_due_for_test();
        r.state.tick_profile_sweep(r.t);
        let stepped = r.state.manual_intent.expect("an intent").incline;
        assert!(
            stepped > before,
            "the sweep stepped up: {before} -> {stepped}"
        );
        // Then the paused status arrives before the engine sends that step.
        let frame = r.deck.current_frame();
        r.rx(&frame);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Paused);
        r.last_second = r.t;
        r.run(30.0);
        assert!(r.state.profile_sweep.is_none(), "the pause ends the sweep");
        assert!(!r.deck.running_at(0.1), "{} km/h", r.deck.speed_kmh());
        assert!(!app_starts(&r.commands_since(mark)), "no start or resume");
        assert_eq!(r.controls_since(mark, Control::Start), 0);
        assert!(
            r.state.hold_auto_start,
            "automatic starts held until a press"
        );
        let back = r.state.manual_intent.expect("an intent");
        assert_eq!(back.incline, 0, "back at the start incline");
        assert!((back.speed - 2.0).abs() < 0.06, "and speed: {}", back.speed);

        r.press(DeckAction::Start);
        r.run(10.0);
        assert!(
            r.deck.running_at(2.0),
            "GO resumes at {} km/h",
            r.deck.speed_kmh()
        );
        assert_eq!(r.deck.incline, 0, "GO resumes flat");
    }

    /// The belt stopped at the treadmill mid incline sweep: nothing restarts
    /// it, and the incline waits at the start one.
    #[test]
    fn a_stop_at_the_treadmill_mid_incline_sweep_restores_the_incline() {
        let mut r = incline_sweeping_rig();
        let mark = r.mark();
        r.deck.press_stop(r.t);
        r.run(30.0);
        assert!(r.state.profile_sweep.is_none());
        assert!(r.deck.belt_still());
        assert!(!app_starts(&r.commands_since(mark)), "nothing restarts it");
        assert!(r.state.hold_auto_start);
        if let Some(i) = r.state.manual_intent {
            assert_eq!(i.incline, 0, "the incline waits at the start one");
        }
    }

    /// An incline press on the deck's own remote takes the belt: the incline
    /// sweep ends and the remote's incline stands.
    #[test]
    fn a_remote_incline_press_ends_the_incline_sweep() {
        let mut r = incline_sweeping_rig();
        r.remote_incline(true, 2);
        let deck_incline = r.deck.incline;
        r.run(5.0);
        assert!(r.state.profile_sweep.is_none(), "the remote ends it");
        r.run(10.0);
        assert_eq!(r.deck.incline, deck_incline);
    }

    /// Stop sweep on a speed sweep puts the belt back at the speed it had
    /// before the sweep, and starts or stops nothing.
    #[test]
    fn stop_sweep_on_a_speed_sweep_returns_to_the_start_speed() {
        let mut r = sweeping_rig();
        assert!(
            !r.deck.running_at(2.0),
            "the sweep moved the belt: {} km/h",
            r.deck.speed_kmh()
        );
        let mark = r.mark();
        r.state.profile_sweep_stop();
        assert!(r.state.profile_sweep.is_none());
        r.run(8.0);
        assert!(
            r.deck.running_at(2.0),
            "back at the start speed: {} km/h",
            r.deck.speed_kmh()
        );
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// Stop sweep pressed just after a pause at the treadmill, before the
    /// sweep's tick saw it: the start speed is put back without resuming
    /// the belt, and automatic starts wait for a press.
    #[test]
    fn stop_sweep_on_a_paused_belt_never_resumes_it() {
        let mut r = sweeping_rig();
        r.settle_in_flight();
        let mark = r.mark();
        r.deck.press_pause(r.t);
        let frame = r.deck.current_frame();
        r.rx(&frame);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Paused);
        r.state.profile_sweep_stop();
        r.run(30.0);
        assert!(!r.deck.running_at(0.1), "{} km/h", r.deck.speed_kmh());
        assert!(!app_starts(&r.commands_since(mark)), "no start or resume");
        assert!(r.state.hold_auto_start);
        let back = r.state.manual_intent.expect("an intent").speed;
        assert!((back - 2.0).abs() < 0.06, "back at the start speed: {back}");
    }

    /// An incline press on the remote ends a speed sweep too, so the sweep's
    /// next speed never puts the incline back to the app's.
    #[test]
    fn a_remote_incline_press_ends_the_speed_sweep() {
        let mut r = sweeping_rig();
        r.remote_incline(true, 3);
        r.run(5.0);
        assert!(r.state.profile_sweep.is_none(), "the remote ends it");
        r.run(10.0);
        assert_eq!(r.deck.incline, 3, "the remote's incline stands");
    }

    #[test]
    fn a_calibration_run_is_refused_while_a_program_runs() {
        let mut r = post_meal_walking();
        r.state.set_test_now(r.t);
        assert!(crate::calibration::begin_run(&mut r.state, 3.0).is_err());
        r.run(5.0);
        assert!(r.deck.running_at(4.0), "the program keeps its speed");
    }

    /// Issue #61: `min_speed` is the deck's floor in hardware units. With a
    /// calibration at scale 0.5 there, 0.6 hardware km/h is 1.2 km/h on the
    /// belt; a speed set under that ends at the floor byte (0.6 on the deck),
    /// never below it.
    #[test]
    fn a_speed_set_under_the_calibrated_floor_runs_at_the_floor_byte() {
        let mut r = Rig::new();
        r.state.sync_config(&crate::engine::slow_floor_config());
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        assert!(r.deck.running_at(START_KMH), "{} km/h", r.deck.speed_kmh());
        r.set_speed(3.0);
        r.run(15.0);
        // 3.0 km/h: the nearest deck byte is 1.7 (3.03 km/h at scale 0.56).
        assert!(r.deck.running_at(1.7), "{} km/h", r.deck.speed_kmh());
        // 0.8 km/h is above the raw 0.6 but under the belt's 1.2 km/h floor.
        r.set_speed(0.8);
        let mut lowest = f32::MAX;
        for _ in 0..20 {
            r.run(1.0);
            lowest = lowest.min(r.deck.speed_kmh());
        }
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        assert!(lowest >= 0.6 - 0.05, "dipped to {lowest} km/h");
        assert_eq!(r.controls_since(0, Control::Pause), 0);
    }

    /// Lights out (`snapshot/lights_out.rs`) as `desk.rs` runs it: once a
    /// second, with the display `off` or on, for `secs` seconds. Returns the
    /// effects it applied.
    fn lights_out_for(
        r: &mut Rig,
        m: &mut crate::snapshot::lights_out::LightsOut,
        off: bool,
        secs: u32,
    ) -> Vec<crate::snapshot::lights_out::Effect> {
        use crate::snapshot::lights_out;
        let mut applied = vec![];
        for _ in 0..secs {
            r.run(1.0);
            let input = lights_out::Input {
                connected: r.linked && !r.state.awaiting_first_packet,
                display_off: off,
                belt: lights_out::belt(&r.state),
            };
            if let Some(effect) = m.tick(true, &input) {
                r.state.set_test_now(r.t);
                lights_out::apply(&mut r.state, effect);
                applied.push(effect);
            }
        }
        applied
    }

    /// Display off: a Stop, the deck winds down and the session is saved
    /// once; still and awake 10 s later, a second Stop puts it to sleep.
    /// Display back on: nothing is sent, the belt stays still and the hold
    /// stands.
    fn lights_out_stops_and_sleeps(r: &mut Rig) {
        use crate::snapshot::lights_out::{Effect, LightsOut};
        let mut m = LightsOut::default();
        assert!(lights_out_for(r, &mut m, false, 5).is_empty());
        let mark = r.mark();
        assert_eq!(
            lights_out_for(r, &mut m, true, 30),
            vec![Effect::Stop, Effect::Again]
        );
        assert_eq!(
            r.commands_since(mark),
            vec![PacketKind::AtomicAction, PacketKind::AtomicAction]
        );
        assert_eq!(r.controls_since(mark, Control::Stop), 2);
        assert_eq!(r.deck.status_code(), 6, "standby, screen off");
        assert!(
            r.deck.history.ends_with(&[3, 4, 1, 0, 6]),
            "{:?}",
            r.deck.history
        );
        assert_eq!(r.finalised.len(), 1, "the walk was saved once");
        assert!(r.state.hold_auto_start);

        assert!(lights_out_for(r, &mut m, true, 15 * 60).is_empty());
        assert_eq!(r.deck.status_code(), 6, "still asleep");

        let mark = r.mark();
        assert_eq!(lights_out_for(r, &mut m, false, 1), vec![Effect::Back]);
        assert!(lights_out_for(r, &mut m, false, 5 * 60).is_empty());
        assert_eq!(r.commands_since(mark), vec![]);
        assert!(r.deck.belt_still());
        assert!(r.state.hold_auto_start);
        assert_eq!(r.sessions_started, 1);
        assert_eq!(r.finalised.len(), 1);
    }

    #[test]
    fn lights_out_stops_a_walk_and_the_display_waking_starts_nothing() {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(30.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        lights_out_stops_and_sleeps(&mut r);
    }

    #[test]
    fn lights_out_ends_a_walking_program() {
        let mut r = post_meal_walking();
        lights_out_stops_and_sleeps(&mut r);
        assert!(r.state.active_program().is_none(), "the program ended");
    }

    /// A program rest holds the belt still on a timer: the display going off
    /// sends nothing and the rest carries on. Once it runs out into a wait
    /// for GO with the display still off, nobody is walking: lights out ends
    /// the program and puts the deck to sleep.
    #[test]
    fn lights_out_leaves_a_rest_alone_then_ends_its_wait_for_go() {
        use crate::snapshot::lights_out::Effect;
        let mut r = Rig::new();
        r.run(1.0);
        r.run_program(WORKDAY);
        r.run(5.0 * 60.0 + 20.0);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        assert_eq!(r.deck.status_code(), 10, "the rest pauses the belt");
        let mark = r.mark();
        let mut m = crate::snapshot::lights_out::LightsOut::default();
        assert!(lights_out_for(&mut r, &mut m, true, 20).is_empty());
        assert_eq!(r.controls_since(mark, Control::Stop), 0, "no Stop");
        assert_eq!(r.program().phase, ProgramPhase::Resting, "still resting");
        // The rest runs out with the display still off.
        let effects = lights_out_for(&mut r, &mut m, true, 25 * 60);
        assert_eq!(effects.first(), Some(&Effect::Stop), "{effects:?}");
        assert!(r.state.active_program().is_none(), "the program ended");
        assert_eq!(r.deck.status_code(), 6, "asleep");
        assert!(r.state.hold_auto_start);
        assert!(!moves_belt(&r.commands_since(mark)));
        // The display back on starts nothing.
        let mark = r.mark();
        assert_eq!(
            lights_out_for(&mut r, &mut m, false, 60),
            vec![Effect::Back]
        );
        assert_eq!(r.commands_since(mark), vec![]);
        assert!(r.deck.belt_still());
    }

    /// A program waiting for GO after its rest: the display going off ends
    /// it as END does and the deck sleeps (log, 2026-11-30 00:25: the deck
    /// stayed awake ten minutes with program 2 waiting for GO).
    #[test]
    fn lights_out_ends_a_program_waiting_for_go() {
        use crate::snapshot::lights_out::Effect;
        let mut r = Rig::new();
        r.run(1.0);
        r.run_program(WORKDAY);
        r.run(5.0 * 60.0 + 20.0 + 26.0 * 60.0);
        assert_eq!(r.program().wait, Some(ProgramWait::RestComplete));
        let saved = r.finalised.len();
        let mark = r.mark();
        let mut m = crate::snapshot::lights_out::LightsOut::default();
        let effects = lights_out_for(&mut r, &mut m, true, 60);
        assert_eq!(effects.first(), Some(&Effect::Stop), "{effects:?}");
        assert!(r.state.active_program().is_none(), "the program ended");
        assert_eq!(r.deck.status_code(), 6, "asleep");
        assert!(!moves_belt(&r.commands_since(mark)));
        assert!(r.finalised.len() <= saved + 1, "saved at most once");
        assert!(lights_out_for(&mut r, &mut m, true, 600).is_empty());
        assert_eq!(r.deck.status_code(), 6, "still asleep");
    }

    /// Paused by hand, a walking program is not a rest: lights out still
    /// stops the deck and ends it.
    #[test]
    fn lights_out_still_ends_a_program_paused_by_hand() {
        let mut r = post_meal_walking();
        r.state.set_test_now(r.t);
        r.state.pause_program(r.t).unwrap();
        r.run(5.0);
        assert!(r.program().paused);
        let mark = r.mark();
        let mut m = crate::snapshot::lights_out::LightsOut::default();
        use crate::snapshot::lights_out::Effect;
        assert_eq!(
            lights_out_for(&mut r, &mut m, true, 30),
            vec![Effect::Stop, Effect::Again]
        );
        assert_eq!(r.controls_since(mark, Control::Stop), 2);
        assert_eq!(r.deck.status_code(), 6, "asleep");
        assert!(r.state.active_program().is_none(), "the program ended");
    }

    #[test]
    fn lights_out_puts_a_still_awake_deck_to_sleep_with_one_stop() {
        use crate::snapshot::lights_out::{Effect, LightsOut};
        let mut r = Rig::new();
        r.run(5.0);
        assert_eq!(r.deck.status_code(), 0);
        let mark = r.mark();
        let mut m = LightsOut::default();
        assert_eq!(lights_out_for(&mut r, &mut m, true, 60), vec![Effect::Stop]);
        assert_eq!(r.controls_since(mark, Control::Stop), 1, "sent once");
        assert_eq!(r.deck.status_code(), 6, "asleep");
        assert!(!r.state.stop_requested, "nothing left waiting");
        let mark = r.mark();
        assert_eq!(
            lights_out_for(&mut r, &mut m, false, 60),
            vec![Effect::Back]
        );
        assert_eq!(r.commands_since(mark), vec![]);
    }

    /// The app restarts (an update) with the display already off: a fresh
    /// machine, no link for the first minutes, then the link comes up on a
    /// still, awake deck. One Stop puts it to sleep (log, 2026-11-29 18:35:
    /// it stayed awake an hour).
    #[test]
    fn lights_out_sleeps_a_still_deck_found_on_a_late_link() {
        use crate::snapshot::lights_out::{Effect, LightsOut};
        let mut r = Rig::new();
        r.run(5.0);
        r.drop_link();
        let mut m = LightsOut::default();
        assert!(lights_out_for(&mut r, &mut m, true, 170).is_empty());
        assert_eq!(r.deck.status_code(), 0, "awake, screen on");
        assert!(r.reconnect());
        let mark = r.mark();
        assert_eq!(lights_out_for(&mut r, &mut m, true, 60), vec![Effect::Stop]);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert_eq!(r.deck.status_code(), 6, "asleep");
        assert!(lights_out_for(&mut r, &mut m, true, 600).is_empty());
    }

    /// The deck asleep with the display off, woken at the treadmill and left
    /// still: a minute on, one Stop puts it back to sleep.
    #[test]
    fn lights_out_sleeps_a_deck_woken_at_the_treadmill_again() {
        use crate::snapshot::lights_out::{Effect, LightsOut};
        let mut r = Rig::new();
        r.run(5.0);
        let mut m = LightsOut::default();
        assert_eq!(lights_out_for(&mut r, &mut m, true, 10), vec![Effect::Stop]);
        assert_eq!(r.deck.status_code(), 6, "asleep");
        let t = r.t;
        r.deck.wake(t);
        let mark = r.mark();
        assert!(lights_out_for(&mut r, &mut m, true, 50).is_empty());
        assert_eq!(r.deck.status_code(), 0, "awake, screen on");
        assert_eq!(
            lights_out_for(&mut r, &mut m, true, 20),
            vec![Effect::Again]
        );
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert_eq!(r.deck.status_code(), 6, "asleep again");
    }

    /// The same late link on a belt someone is walking on at the treadmill:
    /// left alone.
    #[test]
    fn lights_out_leaves_a_walk_found_on_a_late_link_alone() {
        use crate::snapshot::lights_out::LightsOut;
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(30.0);
        r.drop_link();
        let mut m = LightsOut::default();
        assert!(lights_out_for(&mut r, &mut m, true, 60).is_empty());
        assert!(r.reconnect());
        let mark = r.mark();
        assert!(lights_out_for(&mut r, &mut m, true, 120).is_empty());
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
    }

    // -- Eye breaks ----------------------------------------------------------

    // ---- Walk-away (#463): the walk ends, never paused ----

    /// Walk-away as `desk.rs` runs it: once a second for `secs` seconds,
    /// with the PC `locked` or not and the last keyboard or mouse input at
    /// `input_at_ms` (epoch ms). Returns the stops it made.
    fn walk_away_for(
        r: &mut Rig,
        m: &mut crate::snapshot::walkaway::WalkAway,
        locked: bool,
        input_at_ms: u64,
        secs: u32,
    ) -> Vec<crate::snapshot::walkaway::Effect> {
        use crate::snapshot::{desk, walkaway};
        let cfg = walkaway::Config::default();
        let mut made = vec![];
        for _ in 0..secs {
            r.run(1.0);
            r.state.set_test_now(r.t);
            let now = r.now_ms();
            let input = walkaway::Input {
                connected: r.linked && !r.state.awaiting_first_packet,
                walking: desk::belt_walking(&r.state),
                stop_in_flight: r.state.stop_requested,
                locked,
                idle_ms: Some(now.saturating_sub(input_at_ms)),
                call_active: false,
                deck: desk::deck_footfall(&r.state, now),
            };
            if let Some(effect) = m.tick(&cfg, now, &input) {
                let walkaway::Effect::Stop(reason) = effect;
                desk::walkaway_stop(&mut r.state, reason, m.empty_stretch());
                made.push(effect);
            }
        }
        made
    }

    /// No input or footsteps after the walker leaves a manual walk with Easy
    /// stop on: the warning at 10 minutes, then at 10:30 the deck's Stop at once (never
    /// eased), the walk saved once and cut where the walk-away began, the
    /// stopped card, and nothing sent to the belt for the next hour (the
    /// deck goes to standby by itself). OK hides the card and sends nothing.
    #[test]
    fn walk_away_stops_the_belt_at_once_and_cuts_the_empty_stretch() {
        use crate::snapshot::walkaway::{Effect, WalkAway, WalkAwayCard, WalkAwayReason};
        let mut r = Rig::new();
        r.state.easy_stop_enabled = true;
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(15.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        // The walker steps off and leaves the PC (DEADMAN_SWITCH is off in
        // the rig, so only walk-away is left to stop the belt).
        assert!(!r.state.footfall_stop_enabled);
        r.deck.set_walker(false, r.t);
        let mut m = WalkAway::default();
        let left = r.now_ms();
        assert!(walk_away_for(&mut r, &mut m, false, left, 10 * 60 + 5).is_empty());
        assert_eq!(m.card(), WalkAwayCard::Warning);
        assert!(r.deck.running_at(3.0), "still walking under the warning");
        let mark = r.mark();
        assert_eq!(
            walk_away_for(&mut r, &mut m, false, left, 30),
            vec![Effect::Stop(WalkAwayReason::Idle)]
        );
        assert!(!r.state.easing_down(), "never eased");
        assert!(r.controls_since(mark, Control::Stop) >= 1, "the Stop went");
        r.run(10.0);
        assert!(r.deck.belt_still());
        assert_eq!(r.controls_since(mark, Control::Pause), 0, "never a pause");
        assert_eq!(r.finalised.len(), 1, "the walk was saved once");
        let cut = r.cuts[0].expect("cut where the walk-away began");
        assert_eq!(cut.session_id, 1);
        // The walk-away began with the first tick that saw the belt walking,
        // a second after the last input.
        assert!(
            (cut.at_ms - left as i64).abs() <= 1000,
            "{} vs {left}",
            cut.at_ms
        );
        assert!((630..=632).contains(&cut.empty_s), "{} s", cut.empty_s);
        assert!(r.state.hold_auto_start);

        // An hour on: the card stays, nothing goes to the belt.
        let mark = r.mark();
        assert!(walk_away_for(&mut r, &mut m, false, left, 60 * 60).is_empty());
        assert!(!app_starts(&r.commands_since(mark)));
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert!(r.deck.belt_still());
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        assert!(m.belt_stopped());
        assert_eq!(r.sessions_started, 1);
        let mark = r.mark();
        assert!(m.ok(r.now_ms()));
        assert_eq!(m.card(), WalkAwayCard::None);
        r.run(5.0);
        assert_eq!(r.commands_since(mark), vec![]);
    }

    /// Locking the PC mid-program: the Stop at once, the program ended (as
    /// END ends it, nothing kept to resume), the walk saved uncut, and
    /// unlocking starts nothing.
    #[test]
    fn walk_away_on_lock_ends_the_program_and_unlocking_starts_nothing() {
        use crate::snapshot::walkaway::{Effect, WalkAway, WalkAwayCard, WalkAwayReason};
        let mut r = post_meal_walking();
        let mut m = WalkAway::default();
        let now = r.now_ms();
        assert!(walk_away_for(&mut r, &mut m, false, now, 5).is_empty());
        let mark = r.mark();
        let now = r.now_ms();
        assert_eq!(
            walk_away_for(&mut r, &mut m, true, now, 1),
            vec![Effect::Stop(WalkAwayReason::Lock)]
        );
        assert!(r.state.active_program().is_none(), "the program ended");
        r.run(10.0);
        assert!(r.deck.belt_still());
        assert_eq!(r.controls_since(mark, Control::Pause), 0, "never a pause");
        assert_eq!(r.finalised.len(), 1);
        assert_eq!(r.cuts[0], None, "a lock stops at once: nothing to cut");
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        // Unlocked, the user back at the keyboard: still nothing moves.
        let mark = r.mark();
        let now = r.now_ms();
        assert!(walk_away_for(&mut r, &mut m, false, now, 120).is_empty());
        assert!(!app_starts(&r.commands_since(mark)));
        assert!(r.deck.belt_still());
        assert!(r.state.active_program().is_none());
        // A new start is an ordinary one, and the card goes with it.
        r.press(DeckAction::Start);
        let now = r.now_ms();
        assert!(walk_away_for(&mut r, &mut m, false, now, 10).is_empty());
        assert!(!r.deck.belt_still());
        assert_eq!(m.card(), WalkAwayCard::None);
        assert_eq!(r.sessions_started, 2);
    }

    /// The eye-break machine on a fake epoch clock that follows the rig's
    /// time, ticked once a second as `desk.rs` does.
    struct Eyes {
        rt: crate::snapshot::eyebreak::Runtime,
        t0: Instant,
        /// The treadmill is linked (`desk.rs`'s `ready`).
        linked: bool,
    }

    impl Eyes {
        /// Breaks every 10 minutes of screen use, 20 seconds long, pausing the belt.
        fn new(r: &Rig) -> Self {
            let rt = crate::snapshot::eyebreak::Runtime {
                cfg: crate::snapshot::eyebreak::Config {
                    enabled: true,
                    minutes: 10,
                    seconds: 20,
                    sound: true,
                    pause_belt: true,
                    fit_rests: true,
                },
                ..Default::default()
            };
            Self {
                rt,
                t0: r.t,
                linked: true,
            }
        }

        /// Run the rig `secs` seconds with the user at the keyboard, ticking the
        /// machine each second.
        fn run(&mut self, r: &mut Rig, secs: u32) {
            for _ in 0..secs {
                r.run(1.0);
                let now = 1_800_000_000_000 + r.t.duration_since(self.t0).as_millis() as u64;
                crate::snapshot::desk::eye_break_tick(
                    &mut r.state,
                    &mut self.rt,
                    self.linked,
                    now,
                    crate::snapshot::desk::EyeScreen {
                        idle_ms: Some(0),
                        ..Default::default()
                    },
                );
            }
        }

        fn shown(&self) -> crate::snapshot::eyebreak::EyeBreakPhase {
            self.rt.machine.shown_phase()
        }

        fn snapshot(&self) -> crate::snapshot::EyeBreakSnapshot {
            crate::snapshot::eyebreak::snapshot_of(&self.rt)
        }

        /// RESUME on the card.
        fn resume(&mut self, r: &mut Rig) {
            r.state.set_test_now(r.t);
            crate::snapshot::desk::eye_break_resume_on(&mut r.state, true, &mut self.rt.machine)
                .unwrap();
        }
    }

    /// A 30 minute step at 4.0 km/h, so a walk outlasts a break's wait.
    const LONG_WALK: u32 = 11;
    fn long_walk(r: &mut Rig) {
        r.state.programs.push(Program {
            id: LONG_WALK,
            name: "Long walk".into(),
            steps: vec![ProgramStep {
                duration_minutes: Some(30.0),
                speed_kmh: 4.0,
                incline_pct: 0.0,
                zone: None,
                kind: None,
                pulse_end: None,
            }],
            repeat_every_minutes: None,
            note: None,
        });
    }

    /// #423: a break due mid-walk waits for the stop. The walk is never paused
    /// and nothing starts the belt.
    #[test]
    fn an_eye_break_due_mid_walk_waits_for_the_stop_and_never_pauses_it() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        let mut eyes = Eyes::new(&r);
        // Nine and a half minutes at the screen, then a walk at 3 km/h.
        eyes.run(&mut r, 570);
        r.press(DeckAction::Start);
        eyes.run(&mut r, 5);
        r.set_speed(3.0);
        eyes.run(&mut r, 20);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle, "no heads-up mid-walk");
        let mark = r.mark();
        // Due at ten minutes: it waits, and the belt walks on.
        eyes.run(&mut r, 15);
        assert_eq!(eyes.shown(), EyeBreakPhase::Waiting);
        assert!(eyes.snapshot().remaining_s > 500);
        eyes.run(&mut r, 240);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(eyes.shown(), EyeBreakPhase::Waiting);
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        // STOP: the break begins once the belt is still, and pauses nothing.
        r.press(DeckAction::Stop);
        eyes.run(&mut r, 10);
        assert!(r.deck.belt_still());
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        assert!(!eyes.rt.machine.holds_belt());
        eyes.run(&mut r, 30);
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle, "no resume card");
        assert_eq!(eyes.rt.machine.end_seq(), 1);
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        let sent = r.commands_since(mark);
        assert!(!app_starts(&sent), "{:?}", sent);
        assert!(r.deck.belt_still());
    }

    /// #423: past the 10 minute wait the walk is paused; only RESUME (RE-JACK)
    /// starts it again.
    #[test]
    fn an_eye_break_still_waiting_after_ten_minutes_pauses_and_only_resume_starts_it_again() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        let mut eyes = Eyes::new(&r);
        // Nine and a half minutes at the screen, then a walk at 3 km/h.
        eyes.run(&mut r, 570);
        r.press(DeckAction::Start);
        eyes.run(&mut r, 5);
        r.set_speed(3.0);
        eyes.run(&mut r, 20);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        // Due at ten minutes, still walking almost ten minutes later.
        eyes.run(&mut r, 600);
        assert_eq!(eyes.shown(), EyeBreakPhase::Waiting);
        assert!(r.deck.running_at(3.0));
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        // The cap: the break starts and pauses the belt.
        eyes.run(&mut r, 15);
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        assert!(r.deck.belt_still() && r.deck.status_code() == 10);
        assert_eq!(r.controls_since(mark, Control::Pause), 1);
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        // It ends: the resume card, and the belt stays still for minutes.
        eyes.run(&mut r, 20);
        assert_eq!(eyes.shown(), EyeBreakPhase::Complete);
        eyes.run(&mut r, 180);
        assert_eq!(eyes.shown(), EyeBreakPhase::Complete);
        assert!(r.deck.belt_still() && r.deck.status_code() == 10);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        // RESUME is the press: the countdown, back at 3 km/h, same session.
        eyes.resume(&mut r);
        eyes.run(&mut r, 10);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle);
        assert_eq!(r.sessions_started, 1);
        assert!(r.finalised.is_empty());
    }

    #[test]
    fn an_eye_break_pauses_a_program_at_its_step_past_the_wait_and_resume_is_its_go() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        long_walk(&mut r);
        let mut eyes = Eyes::new(&r);
        eyes.run(&mut r, 570);
        r.run_program(LONG_WALK);
        eyes.run(&mut r, 25);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        eyes.run(&mut r, 600);
        assert_eq!(eyes.shown(), EyeBreakPhase::Waiting);
        assert!(!r.program().paused);
        eyes.run(&mut r, 15);
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        let a = r.program();
        assert_eq!(
            (a.phase, a.paused, a.wait, a.step_index),
            (ProgramPhase::Walking, true, None, 0)
        );
        assert!(r.deck.belt_still());
        // The break ends and nobody presses anything for three minutes.
        eyes.run(&mut r, 200);
        assert_eq!(eyes.shown(), EyeBreakPhase::Complete);
        assert!(r.program().paused, "the program is still paused");
        assert!(r.deck.belt_still());
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        eyes.resume(&mut r);
        eyes.run(&mut r, 15);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!((a.paused, a.step_index), (false, 0));
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle);
        assert_eq!(r.sessions_started, 1);
    }

    /// #423: Post-meal (10 minutes) started just before a break's time ends
    /// before the wait does: the break comes at its end and pauses nothing.
    #[test]
    fn an_eye_break_due_mid_program_waits_for_the_program_to_end() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        let mut eyes = Eyes::new(&r);
        eyes.run(&mut r, 570);
        r.run_program(POST_MEAL);
        eyes.run(&mut r, 25);
        let mark = r.mark();
        eyes.run(&mut r, 275);
        assert_eq!(eyes.shown(), EyeBreakPhase::Waiting);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        // The program ends at about 10 minutes and stops the belt.
        eyes.run(&mut r, 320);
        assert!(r.deck.belt_still());
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        assert!(!eyes.rt.machine.holds_belt());
        eyes.run(&mut r, 30);
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle, "no resume card");
        let sent = r.commands_since(mark);
        assert!(!app_starts(&sent), "{:?}", sent);
        // Only the program's own end: the same as Post-meal with no eye breaks.
        let mut plain = Rig::new();
        let mut off = Eyes::new(&plain);
        off.rt.cfg.enabled = false;
        off.run(&mut plain, 570);
        plain.run_program(POST_MEAL);
        off.run(&mut plain, 25);
        let plain_mark = plain.mark();
        off.run(&mut plain, 625);
        assert_eq!(
            r.controls_since(mark, Control::Pause),
            plain.controls_since(plain_mark, Control::Pause)
        );
    }

    #[test]
    fn go_during_an_eye_break_takes_the_belt_back_and_no_card_follows() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        long_walk(&mut r);
        let mut eyes = Eyes::new(&r);
        eyes.run(&mut r, 570);
        r.run_program(LONG_WALK);
        eyes.run(&mut r, 640);
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        assert!(r.program().paused);
        // GO on the HUD in the middle of the break.
        r.go();
        eyes.run(&mut r, 15);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert!(!eyes.rt.machine.holds_belt());
        let mark = r.mark();
        eyes.run(&mut r, 30);
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle, "no resume card");
        assert_eq!(
            r.controls_since(mark, Control::Pause),
            0,
            "nothing pauses it again"
        );
        assert!(r.deck.running_at(4.0));
    }

    #[test]
    fn an_eye_break_due_mid_walk_waits_for_the_program_rest_and_never_pauses_the_walk() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        let mut eyes = Eyes::new(&r);
        // Seven minutes at the screen, then Workday: 5 min at 3 km/h, rest 25.
        eyes.run(&mut r, 420);
        r.run_program(WORKDAY);
        // Past the break's time (10 min of screen use), still walking.
        eyes.run(&mut r, 200);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(!r.program().paused);
        assert_ne!(eyes.shown(), EyeBreakPhase::Break);
        assert!(eyes.rt.machine.phase() == EyeBreakPhase::Idle);
        let mark = r.mark();
        // The heads-up, then the rest: the break starts there.
        eyes.run(&mut r, 50);
        assert_eq!(eyes.shown(), EyeBreakPhase::Upcoming);
        assert!(crate::snapshot::eyebreak::snapshot_of(&eyes.rt).at_rest);
        assert!(r.deck.running_at(3.0));
        eyes.run(&mut r, 70);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        assert!(!eyes.rt.machine.holds_belt());
        assert!(r.deck.belt_still());
        // Only the rest's own pauses: the same as Workday with no eye breaks.
        let mut plain = Rig::new();
        let mut off = Eyes::new(&plain);
        off.rt.cfg.enabled = false;
        off.run(&mut plain, 420);
        plain.run_program(WORKDAY);
        off.run(&mut plain, 200);
        let plain_mark = plain.mark();
        off.run(&mut plain, 120);
        assert_eq!(
            r.controls_since(mark, Control::Pause),
            plain.controls_since(plain_mark, Control::Pause)
        );
        // No resume card after the break.
        eyes.run(&mut r, 30);
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle);
        // The rest runs out and the next cycle waits for GO; nothing starts it.
        eyes.run(&mut r, 26 * 60);
        let a = r.program();
        assert_eq!((a.paused, a.wait), (true, Some(ProgramWait::RestComplete)));
        assert!(r.deck.belt_still());
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(!eyes.rt.machine.holds_belt());
    }

    #[test]
    fn an_eye_break_leaves_a_still_belt_alone() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        let mut eyes = Eyes::new(&r);
        eyes.run(&mut r, 5);
        let mark = r.mark();
        eyes.run(&mut r, 635);
        assert_eq!(eyes.rt.machine.end_seq(), 1, "a break came and went");
        assert_eq!(r.commands_since(mark), vec![]);
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle);
    }

    /// Fresh Brewed Design, 2026-11-19: eye breaks show even when nothing is running. With
    /// no treadmill linked, the heads-up, the break with its blink tones and
    /// the end tone come at the screen-time interval, and nothing is sent.
    #[test]
    fn an_eye_break_comes_with_no_treadmill_linked() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        let mut eyes = Eyes::new(&r);
        eyes.linked = false;
        let mark = r.mark();
        eyes.run(&mut r, 560);
        assert_eq!(eyes.shown(), EyeBreakPhase::Upcoming);
        eyes.run(&mut r, 45);
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        let blinks = eyes.rt.machine.blink_seq();
        eyes.run(&mut r, 20);
        assert!(eyes.rt.machine.blink_seq() > blinks, "blink tones");
        assert_eq!(eyes.rt.machine.end_seq(), 1, "the end tone");
        assert_eq!(eyes.shown(), EyeBreakPhase::Idle, "no resume card");
        assert_eq!(r.commands_since(mark), vec![]);
    }

    /// The link drops mid-walk, so the last status still reads Running. A break
    /// then still comes, and sends nothing: unlinked, the belt is not the
    /// break's to pause.
    #[test]
    fn an_eye_break_after_the_link_drops_mid_walk_sends_nothing() {
        use crate::snapshot::eyebreak::EyeBreakPhase;
        let mut r = Rig::new();
        let mut eyes = Eyes::new(&r);
        eyes.run(&mut r, 5);
        r.press(DeckAction::Start);
        eyes.run(&mut r, 5);
        r.set_speed(3.0);
        eyes.run(&mut r, 20);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        eyes.linked = false;
        let mark = r.mark();
        eyes.run(&mut r, 580);
        assert_eq!(eyes.shown(), EyeBreakPhase::Break);
        assert!(!eyes.rt.machine.holds_belt());
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
    }

    /// A manual walk at 3.0 km/h, level, settled.
    fn manual_walk_at_3() -> Rig {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(10.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        r
    }

    fn deck_byte(r: &Rig) -> i32 {
        (r.deck.target * 10.0).round() as i32
    }

    #[test]
    fn a_speed_nudge_after_the_remote_steps_from_the_remote_speed() {
        let mut r = manual_walk_at_3();
        let mark = r.mark();
        r.remote_speed(true, 10);
        r.run(5.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(
            r.commands_since(mark),
            vec![],
            "the app leaves the remote alone"
        );
        r.press(DeckAction::SpeedUp);
        r.run(2.0);
        assert_eq!(deck_byte(&r), 41, "up from the remote's 4.0");
        assert!(r.deck.running_at(4.1), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::SpeedDown);
        r.run(1.0);
        r.press(DeckAction::SpeedDown);
        r.run(2.0);
        assert_eq!(deck_byte(&r), 39, "down from 4.1, twice");

        // Down on the remote, then down on the HUD.
        r.remote_speed(false, 5);
        r.run(3.0);
        assert!(r.deck.running_at(3.4), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::SpeedDown);
        r.run(2.0);
        assert_eq!(deck_byte(&r), 33, "down from the remote's 3.4");

        // One up on the remote, one down on the HUD: back to the speed the
        // app last sent, which still goes out.
        r.remote_speed(true, 1);
        r.run(3.0);
        assert!(r.deck.running_at(3.4), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::SpeedDown);
        r.run(2.0);
        assert!(r.deck.running_at(3.3), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.controls_since(0, Control::Pause), 0);
    }

    #[test]
    fn an_incline_nudge_after_the_remote_steps_from_the_remote_incline() {
        let mut r = manual_walk_at_3();
        let mark = r.mark();
        r.remote_incline(true, 5);
        r.run(3.0);
        assert_eq!(r.deck.incline, 5);
        assert_eq!(
            r.commands_since(mark),
            vec![],
            "the app leaves the remote alone"
        );
        r.press(DeckAction::InclineUp);
        r.run(2.0);
        assert_eq!(r.deck.incline, 6, "up from the remote's 5");
        r.press(DeckAction::InclineDown);
        r.run(1.0);
        r.press(DeckAction::InclineDown);
        r.run(2.0);
        assert_eq!(r.deck.incline, 4, "down from 6, twice");
        assert!(r.deck.running_at(3.0), "the speed stays put");

        r.remote_incline(false, 3);
        r.run(2.0);
        assert_eq!(r.deck.incline, 1);
        r.press(DeckAction::InclineUp);
        r.run(2.0);
        assert_eq!(r.deck.incline, 2, "up from the remote's 1");
    }

    #[test]
    fn a_nudge_of_one_keeps_what_the_remote_set_on_the_other() {
        let mut r = manual_walk_at_3();
        r.remote_speed(true, 5);
        r.remote_incline(true, 4);
        r.run(3.0);
        assert!(r.deck.running_at(3.5), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::InclineUp);
        r.run(2.0);
        assert_eq!(r.deck.incline, 5);
        assert!(
            r.deck.running_at(3.5),
            "an incline press keeps the remote's speed"
        );
        r.remote_incline(false, 2);
        r.run(2.0);
        r.press(DeckAction::SpeedUp);
        r.run(2.0);
        assert!(r.deck.running_at(3.6), "{} km/h", r.deck.speed_kmh());
        assert_eq!(
            r.deck.incline, 3,
            "a speed press keeps the remote's incline"
        );
    }

    #[test]
    fn a_nudge_during_a_program_steps_from_the_remote_speed() {
        let mut r = post_meal_walking();
        r.remote_speed(true, 5);
        r.run(3.0);
        assert!(r.deck.running_at(4.5), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::SpeedUp);
        r.run(2.0);
        assert!(r.deck.running_at(4.6), "{} km/h", r.deck.speed_kmh());
        let a = r.program();
        assert_eq!(
            (a.phase, a.paused, a.step_index),
            (ProgramPhase::Walking, false, 0)
        );
    }

    #[test]
    fn app_presses_mid_ramp_still_step_from_the_app_target() {
        let mut r = manual_walk_at_3();
        // A slider to 5.0, and + while the belt is still ramping up to it.
        r.set_speed(5.0);
        r.run(1.0);
        assert!(r.deck.speed_kmh() < 4.5, "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::SpeedUp);
        r.run(8.0);
        assert!(r.deck.running_at(5.1), "{} km/h", r.deck.speed_kmh());
        // Quick presses before the deck reports any of them all count.
        r.press(DeckAction::SpeedUp);
        r.run(0.05);
        r.press(DeckAction::SpeedUp);
        r.run(0.05);
        r.press(DeckAction::SpeedUp);
        r.run(3.0);
        assert!(r.deck.running_at(5.4), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::InclineUp);
        r.run(0.05);
        r.press(DeckAction::InclineUp);
        r.run(3.0);
        assert_eq!(r.deck.incline, 2);
    }

    #[test]
    fn a_remote_press_against_an_app_ramp_is_the_base_once_the_deck_settles() {
        let mut r = manual_walk_at_3();
        r.set_speed(5.0);
        r.run(1.0);
        // Down on the remote while the belt ramps up to the app's 5.0: the
        // deck still climbs, but stops at its own 4.9.
        r.remote_speed(false, 1);
        r.run(10.0);
        assert!(r.deck.running_at(4.9), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::SpeedUp);
        r.run(2.0);
        assert_eq!(deck_byte(&r), 50, "up from the deck's 4.9");
    }

    /// A program for the remote scenarios: two minutes at 4.0 km/h and 5 %,
    /// two at 5.0 and 10 %, then two at 4.0 and 0 %.
    fn intervals_walking() -> Rig {
        let step = |speed_kmh: f32, incline_pct: f32| ProgramStep {
            duration_minutes: Some(2.0),
            speed_kmh,
            incline_pct,
            zone: None,
            kind: None,
            pulse_end: None,
        };
        let mut r = Rig::new();
        r.state.programs.push(Program {
            id: 9,
            name: "Remote intervals".into(),
            steps: vec![step(4.0, 5.0), step(5.0, 10.0), step(4.0, 0.0)],
            repeat_every_minutes: None,
            note: None,
        });
        r.run(1.0);
        r.run_program(9);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        r
    }

    fn step_levels(r: &Rig) -> Vec<u8> {
        let run = r.state.program.as_ref().expect("a program");
        run.program
            .steps
            .iter()
            .map(|s| r.state.step_intent(s).incline)
            .collect()
    }

    /// The owner's VO2 max walk, 2026-12-05: speed and tilt raised on the
    /// treadmill's remote mid-step. The step's target follows the remote, so
    /// the HUD shows what the belt runs, and every later step still takes the
    /// belt, whatever the remote set.
    #[test]
    fn the_remote_mid_step_sets_the_step_target_and_the_next_step_still_drives_the_deck() {
        let mut r = intervals_walking();
        let levels = step_levels(&r);
        r.run(30.0);
        assert_eq!(r.deck.incline, levels[0]);
        let mark = r.mark();
        r.remote_speed(true, 3);
        r.remote_incline(true, 2);
        r.run(5.0);
        assert!(r.deck.running_at(4.3), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, levels[0] + 2);
        assert_eq!(
            target_bytes_since(&r, mark),
            Vec::<u8>::new(),
            "the app leaves the remote's setting alone"
        );
        let run = r.state.program.as_ref().unwrap();
        assert_eq!(run.step_index, 0);
        let a = r.program();
        assert!((a.speed_kmh - 4.3).abs() < 0.05, "target {}", a.speed_kmh);
        assert_eq!(run.target.incline, levels[0] + 2, "the remote's tilt");
        let (speed, incline, _) = r.state.resolve_target();
        assert!((speed - 4.3).abs() < 0.05, "{speed}");
        assert_eq!(incline, levels[0] + 2);

        // The next step: 5.0 km/h and its own tilt, sent and taken.
        r.run(90.0);
        assert_eq!(r.program().step_index, 1);
        r.run(10.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, levels[1]);

        // The remote again, then the third step: back down.
        r.remote_speed(true, 2);
        r.remote_incline(false, 1);
        r.run(110.0);
        assert_eq!(r.program().step_index, 2);
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, levels[2]);
    }

    /// The remote sets exactly what the next step asks for: the step still
    /// sends its target (the deck may be anywhere), and nothing moves.
    #[test]
    fn a_step_sends_its_target_even_when_the_remote_already_set_it() {
        let mut r = intervals_walking();
        let levels = step_levels(&r);
        r.remote_speed(true, 10);
        r.remote_incline(true, u32::from(levels[1] - levels[0]));
        r.run(5.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        r.run(80.0);
        assert_eq!(r.program().step_index, 0);
        let mark = r.mark();
        r.run(15.0);
        assert_eq!(r.program().step_index, 1);
        assert_eq!(
            target_bytes_since(&r, mark).len(),
            1,
            "the step goes out once"
        );
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, levels[1]);
    }

    /// A step's target lost on the way (the deck takes writes without a
    /// response): the deck doesn't move, so the app sends it again, and the
    /// belt follows the step.
    #[test]
    fn a_step_target_the_deck_never_got_is_sent_again() {
        let mut r = intervals_walking();
        let levels = step_levels(&r);
        r.run(95.0);
        assert_eq!(r.program().step_index, 0);
        r.deck.lose_targets(2);
        let mark = r.mark();
        r.run(10.0);
        assert_eq!(r.program().step_index, 1);
        assert!(r.deck.running_at(4.0), "the first two are lost");
        r.run(10.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, levels[1]);
        assert_eq!(
            target_bytes_since(&r, mark).len(),
            3,
            "sent, then twice again"
        );
        assert_eq!(r.state.current_target_note(), None);
        // Taken: nothing more goes out for it.
        let mark = r.mark();
        r.run(30.0);
        assert_eq!(target_bytes_since(&r, mark), Vec::<u8>::new());
    }

    /// A deck that never follows the step: three resends, then the HUD says
    /// so for as long as the deck stays where it is, and the app stops
    /// sending.
    #[test]
    fn a_deck_that_never_follows_a_step_gets_the_deck_ignored_note() {
        let mut r = intervals_walking();
        r.run(95.0);
        r.deck.lose_targets(100);
        let mark = r.mark();
        r.run(30.0);
        assert_eq!(r.program().step_index, 1);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(
            target_bytes_since(&r, mark).len(),
            4,
            "once and three resends"
        );
        let note = r.state.current_target_note().expect("a note");
        assert!(note.starts_with("DECK_IGNORED // 5.0"), "{note}");
        let hint = r.state.current_target_note_hint().expect("plain words");
        assert!(hint.contains("DUMP"), "{hint}");
        // Still up long after the usual note would fade, while the deck stays.
        r.run(30.0);
        assert!(r.state.current_target_note().is_some());
        let mark = r.mark();
        r.run(30.0);
        assert_eq!(
            target_bytes_since(&r, mark),
            Vec::<u8>::new(),
            "no endless resends"
        );
        // The next step is a new target: it goes out and the deck takes it.
        r.deck.lose_targets(0);
        r.run(40.0);
        assert_eq!(r.program().step_index, 2);
        r.run(10.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.deck.incline, step_levels(&r)[2]);
        r.run(10.0);
        assert_eq!(
            r.state.current_target_note(),
            None,
            "gone once the deck follows"
        );
    }

    /// The owner's calibration from 2026-11-20: deck 1.2 runs 1.86 km/h, 2.3
    /// runs 3.62 and 4.0 runs 6.20.
    fn his_calibration() -> crate::persistence::AppConfig {
        let point = |hw: f32, real: f32| protocol::CalibrationPoint {
            speed: hw,
            stride_length_cm: 60.0,
            distance_scale: hw / real,
            runs: 1,
            stride_runs: 0,
            stride_only: false,
            learned_walks: 0,
        };
        crate::persistence::AppConfig {
            calibration_points: vec![point(1.2, 1.86), point(2.3, 3.62), point(4.0, 6.20)],
            max_speed: 6.0,
            ..Default::default()
        }
    }

    /// 2026-11-20 on the owner's treadmill: started at the treadmill on its
    /// 0.6 floor, an incline sweep, then a down and up presses. Before
    /// DECK_PROFILE knew the floor, the down press stored 0.6's step below
    /// the Min speed setting, so the first up press only came back to 0.6
    /// and sent nothing. Every up press now reaches the deck.
    #[test]
    fn a_down_press_at_the_min_speed_leaves_every_up_press_sending() {
        let mut r = Rig::new();
        r.state.sync_config(&his_calibration());
        r.deck.set_limits(6, 60);
        r.deck.set_incline_ceiling(6);
        r.state.max_incline = 6;
        r.run(10.0);
        r.deck.press_start(r.t);
        r.run(8.0);
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.state.deck_profile.floor(), None, "floor not learned yet");
        r.state.profile_sweep_incline_start().unwrap();
        r.run(60.0);
        assert!(r.state.profile_sweep.is_none(), "the sweep finished");
        assert_eq!(r.deck.incline, 0, "back at the start incline");
        r.run(10.0);

        let mark = r.mark();
        r.press(DeckAction::SpeedDown);
        r.run(4.0);
        assert!(target_bytes_since(&r, mark).is_empty(), "nothing below 0.6");
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        let shown = r.state.resolve_target().0;
        assert!((shown - 0.93).abs() < 0.01, "shown {shown}");
        for want in [7u8, 8, 9] {
            let mark = r.mark();
            r.press(DeckAction::SpeedUp);
            r.run(4.0);
            assert_eq!(target_bytes_since(&r, mark), vec![want], "one byte a press");
            assert!(
                r.deck.running_at(want as f32 / 10.0),
                "{} km/h",
                r.deck.speed_kmh()
            );
        }
        assert_eq!(r.controls_since(0, Control::Start), 0);
        assert_eq!(r.controls_since(0, Control::Ready), 0);
    }

    /// Fixture: Engage, then a walk at 3.0 km/h set by hand.
    fn walking_at_three() -> Rig {
        let mut r = Rig::new();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        r.set_speed(3.0);
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        r
    }

    /// An unknown status byte mid-walk (7, study, documented but never seen)
    /// changes nothing: the session carries on, nothing is sent for it, and
    /// the walk is saved once with its whole belt time.
    #[test]
    fn an_unknown_status_byte_mid_walk_keeps_the_session() {
        let mut r = walking_at_three();
        let mark = r.mark();
        r.deck.report_status(Some(7), r.t);
        r.run(3.0);
        assert_eq!(r.state.unknown_status_code, Some(7));
        assert_eq!(r.state.last_status, protocol::MachineStatus::Running);
        assert!(r.finalised.is_empty(), "the session didn't end");
        assert_eq!(r.commands_since(mark), vec![], "nothing sent for it");
        r.deck.report_status(None, r.t);
        r.run(10.0);
        assert_eq!(r.state.unknown_status_code, None);
        assert!(r.deck.running_at(3.0));
        let walked = r.deck.workout_s() as i64;
        r.press(DeckAction::Stop);
        r.run(12.0);
        assert!(r.deck.belt_still());
        assert_eq!(r.sessions_started, 1, "one session");
        assert_eq!(r.finalised.len(), 1);
        assert!(
            (r.finalised[0] - walked).abs() <= 2,
            "saved {} s, walked {walked} s",
            r.finalised[0]
        );
    }

    /// While the deck reports an unknown byte (5, error) nothing automatic
    /// goes out: a speed set then waits for a known status, and a Stop the
    /// user asks for still goes.
    #[test]
    fn an_unknown_status_byte_holds_automatic_commands() {
        let mut r = walking_at_three();
        let mark = r.mark();
        r.deck.report_status(Some(5), r.t);
        r.run(1.0);
        r.set_speed(4.0);
        r.run(3.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.running_at(3.0));
        r.deck.report_status(None, r.t);
        r.run(8.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());

        r.deck.report_status(Some(5), r.t);
        r.run(1.0);
        let mark = r.mark();
        r.press(DeckAction::Stop);
        r.run(12.0);
        assert!(r.controls_since(mark, Control::Stop) >= 1, "the stop went");
        assert!(r.deck.belt_still());
        assert!(r.finalised.is_empty(), "no session end on the unknown byte");
        r.deck.report_status(None, r.t);
        r.run(5.0);
        assert_eq!((r.sessions_started, r.finalised.len()), (1, 1));
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// One point at 4.0 hardware km/h reading 0.8 of it: 3.2 km/h runs as
    /// byte 40, and without the point it would be byte 32.
    fn one_point() -> crate::persistence::AppConfig {
        crate::persistence::AppConfig {
            calibration_points: vec![protocol::CalibrationPoint {
                speed: 4.0,
                stride_length_cm: 70.0,
                distance_scale: 0.8,
                runs: 1,
                stride_runs: 0,
                stride_only: false,
                learned_walks: 0,
            }],
            ..Default::default()
        }
    }

    /// Issue #167: a points change through the settings sync (a row deleted in
    /// the old point panel) while the belt runs leaves the deck where it is.
    /// The new curve applies at the next speed set by hand, and a press steps
    /// from the byte the deck runs.
    #[test]
    fn a_calibration_sync_never_moves_a_running_belt() {
        let mut r = Rig::new();
        r.state.sync_config(&one_point());
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        r.set_speed(r.state.to_physical_speed(4.0));
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());

        let mark = r.mark();
        r.state.set_test_now(r.t);
        r.state
            .sync_config(&crate::persistence::AppConfig::default());
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(target_bytes_since(&r, mark), Vec::<u8>::new());
        assert!(!moves_belt(&r.commands_since(mark)));

        // His press: one step up from the byte the deck runs.
        r.press(DeckAction::SpeedUp);
        r.run(3.0);
        assert!(r.deck.running_at(4.1), "{} km/h", r.deck.speed_kmh());
        // A speed set by hand goes through the new curve.
        r.set_speed(3.0);
        r.run(5.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
    }

    /// The same for a program's belt: a new curve mid-step keeps the deck at
    /// the step's byte until the next step.
    #[test]
    fn a_calibration_sync_never_moves_a_programs_belt() {
        let mut r = post_meal_walking();
        let mark = r.mark();
        r.state.set_test_now(r.t);
        r.state.sync_config(&one_point());
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(target_bytes_since(&r, mark), Vec::<u8>::new());
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
    }

    /// #164: START FRESH empties the points and RESTORE brings them back,
    /// both on a running belt; neither moves the deck off its byte, and
    /// RESTORE ending a walk leaves the belt going.
    #[test]
    fn start_fresh_and_restore_never_move_a_running_belt() {
        let _globals = crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::calibration::close_all();
        crate::calibration::set_belt_for_test(Some(300.0));
        let mut r = Rig::new();
        r.state.sync_config(&one_point());
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(6.0);
        r.set_speed(r.state.to_physical_speed(4.0));
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());

        let mark = r.mark();
        r.state.set_test_now(r.t);
        crate::calibration::start_fresh(&mut r.state).unwrap();
        assert!(r.state.calibration_points.is_empty());
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());

        crate::calibration::guide_start(&r.state, 5.0).unwrap();
        r.state.set_test_now(r.t);
        crate::calibration::restore(&mut r.state).unwrap();
        assert_eq!(r.state.calibration_points, one_point().calibration_points);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(target_bytes_since(&r, mark), Vec::<u8>::new());
        assert!(!moves_belt(&r.commands_since(mark)));
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
    }

    /// 2026-11-20 on the owner's treadmill: a belt walking under speed
    /// presses paused with "Triggering Pause (Source: MANUAL)", with no press
    /// logged then: the Live page's speed slider sent its lowest setting, 0.
    /// A speed set by hand on a moving belt now stops at the floor; only
    /// Pause or Stop take the belt to 0.
    #[test]
    fn the_speed_slider_at_its_lowest_holds_a_moving_belt_at_the_floor() {
        let mut r = walking_rig(6, 60);
        let mark = r.mark();
        for kmh in [2.0, 1.0, 0.4, 0.0, -1.0, 0.0] {
            r.set_speed(kmh);
            r.run(0.3);
        }
        r.run(10.0);
        assert_eq!(r.controls_since(mark, Control::Pause), 0, "never paused");
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        // Pause and Stop still take it to 0.
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert_eq!(r.deck.status_code(), 10);
        assert!(r.deck.belt_still());
        r.press(DeckAction::Start);
        r.run(10.0);
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::Stop);
        r.run(15.0);
        assert!(r.deck.belt_still());
    }

    /// A still belt keeps a slider at 0 as still: nothing starts.
    #[test]
    fn the_speed_slider_at_zero_leaves_a_still_belt_still() {
        let mut r = Rig::new();
        r.run(1.0);
        let mark = r.mark();
        r.set_speed(0.0);
        r.run(10.0);
        assert!(!app_starts(&r.commands_since(mark)));
        assert!(r.deck.belt_still());
    }

    /// Speed down presses on a belt moving at the floor while the intent sits
    /// below it (the up presses from still stored bytes under the floor) hold
    /// the belt at the floor; before, they stepped the intent to 0 and paused
    /// the belt.
    #[test]
    fn speed_down_presses_never_pause_a_belt_moving_at_the_floor() {
        let mut r = Rig::new();
        r.deck.set_limits(6, 60);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(8.0);
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        // An intent below the floor on a moving belt, as up presses from
        // still left it before #176.
        r.state.manual_intent = Some(protocol::ControlIntent {
            speed: r.state.physical_for_byte(2, 0),
            incline: 0,
        });
        let mark = r.mark();
        for _ in 0..4 {
            r.press(DeckAction::SpeedDown);
            r.run(1.0);
        }
        r.run(8.0);
        assert_eq!(r.controls_since(mark, Control::Pause), 0, "never paused");
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        // The next up press steps one byte above the floor.
        let mark = r.mark();
        r.press(DeckAction::SpeedUp);
        r.run(4.0);
        assert_eq!(target_bytes_since(&r, mark), vec![7]);
    }

    /// From a still belt the first speed-up press goes straight to the floor
    /// and starts the belt there, as a speed set by hand does; the second
    /// goes one byte above it. Before, the presses stepped bytes 1 to 5 one
    /// at a time, each sent as the floor, so they seemed to do nothing.
    #[test]
    fn the_first_speed_up_from_still_lands_on_the_floor_and_the_second_one_above() {
        let mut r = Rig::new();
        r.deck.set_limits(6, 60);
        r.run(1.0);
        let mark = r.mark();
        r.press(DeckAction::SpeedUp);
        assert_eq!(r.state.speed_byte(r.state.resolve_target().0), 6);
        let intent = r.state.manual_intent.map(|i| i.speed).unwrap();
        assert_eq!(r.state.speed_byte(intent), 6, "the intent is the floor");
        r.run(10.0);
        assert!(app_starts(&r.commands_since(mark)), "the press starts it");
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.press(DeckAction::SpeedUp);
        r.run(4.0);
        assert_eq!(target_bytes_since(&r, mark), vec![7], "one above the floor");
        assert!(r.deck.running_at(0.7), "{} km/h", r.deck.speed_kmh());
        // Stop still takes it to 0, and the next press from still is the floor again.
        r.press(DeckAction::Stop);
        r.run(15.0);
        assert!(r.deck.belt_still());
        r.press(DeckAction::SpeedUp);
        let intent = r.state.manual_intent.map(|i| i.speed).unwrap();
        assert_eq!(r.state.speed_byte(intent), 6);
    }

    /// A press from still on a new connection is still a press: it starts
    /// the belt as before, and nothing else does (no new automatic start).
    #[test]
    fn a_speed_up_from_still_after_a_reconnect_starts_only_on_the_press() {
        let mut r = Rig::new();
        r.deck.set_limits(6, 60);
        r.run(1.0);
        r.press(DeckAction::SpeedUp);
        r.run(10.0);
        r.press(DeckAction::Stop);
        r.run(15.0);
        assert!(r.deck.belt_still());
        r.drop_link();
        r.run(1.0);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(20.0);
        assert!(
            !app_starts(&r.commands_since(mark)),
            "nothing starts by itself"
        );
        assert!(r.deck.belt_still());
        r.press(DeckAction::SpeedUp);
        r.run(10.0);
        assert!(app_starts(&r.commands_since(mark)));
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
    }

    // ---- Speed drift (#251) ----

    /// A manual walk at 3.5 km/h with speed drift on (3.2 to 3.8 km/h, every
    /// 2 minutes), the belt already running by a press.
    fn drift_rig() -> Rig {
        let mut r = Rig::new();
        r.state.speed_drift.cfg = crate::speed_drift::Config {
            enabled: true,
            low_kmh: 3.2,
            high_kmh: 3.8,
            every_minutes: 2,
        };
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.5);
        r.run(10.0);
        assert!(r.deck.running_at(3.5));
        r
    }

    /// Drift waits an interval, then moves the running belt within its band
    /// by targets alone, one deck step at a time, and never starts, pauses or
    /// stops it.
    #[test]
    fn speed_drift_varies_a_manual_walk_within_its_band() {
        let mut r = drift_rig();
        let mark = r.mark();
        r.run(100.0);
        assert!(
            target_bytes_since(&r, mark).is_empty(),
            "nothing before the interval"
        );
        r.run(40.0 * 60.0);
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.len() >= 3, "it varies: {bytes:?}");
        assert!(bytes.iter().all(|b| (32..=38).contains(b)), "{bytes:?}");
        let mut last = 35;
        for b in &bytes {
            assert!(b.abs_diff(last) <= 1, "one deck step at a time: {bytes:?}");
            last = *b;
        }
        let sent = r.commands_since(mark);
        assert!(!app_starts(&sent), "{sent:?}");
        assert_eq!(r.controls_since(mark, Control::Pause), 0);
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert!(r.deck.speed_kmh() >= 3.15 && r.deck.speed_kmh() <= 3.85);
        assert_eq!(
            r.state.manual_intent.map(|i| i.speed),
            Some(3.5),
            "the speed set by hand stays the user's"
        );
    }

    /// With STRIDE_FIT at 3.6 km/h, drift never asks a faster speed.
    #[test]
    fn speed_drift_stays_at_or_below_stride_fit() {
        let mut r = drift_rig();
        r.state.stride_fit_kmh = Some(3.6);
        let mark = r.mark();
        r.run(60.0 * 60.0);
        let bytes = target_bytes_since(&r, mark);
        assert!(!bytes.is_empty());
        assert!(bytes.iter().all(|b| (32..=36).contains(b)), "{bytes:?}");
    }

    /// A speed set by hand while drift has the belt wins at once and ends
    /// drift for the walk: the belt stays at the speed set.
    #[test]
    fn a_speed_set_by_hand_ends_speed_drift_for_the_walk() {
        let mut r = drift_rig();
        r.run(5.0 * 60.0);
        assert_eq!(
            r.state.speed_drift.machine.state(),
            crate::speed_drift::SpeedDriftState::Drifting
        );
        r.set_speed(3.0);
        r.run(10.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.run(30.0 * 60.0);
        assert!(target_bytes_since(&r, mark).iter().all(|b| *b == 30));
        assert!(r.deck.running_at(3.0));
        assert_eq!(
            r.state.speed_drift.machine.state(),
            crate::speed_drift::SpeedDriftState::Ended
        );
    }

    /// The deck's remote is a hand too.
    #[test]
    fn the_remote_ends_speed_drift_for_the_walk() {
        let mut r = drift_rig();
        r.run(5.0 * 60.0);
        r.remote_speed(true, 6);
        r.run(5.0);
        let at = r.deck.speed_kmh();
        let mark = r.mark();
        r.run(20.0 * 60.0);
        assert!(
            target_bytes_since(&r, mark).is_empty(),
            "the deck's setting stays"
        );
        assert!((r.deck.speed_kmh() - at).abs() < 0.05);
        assert_eq!(
            r.state.speed_drift.machine.state(),
            crate::speed_drift::SpeedDriftState::Ended
        );
    }

    /// A pause wins: nothing moves the paused belt, however long, and the
    /// resume (a press) goes back to the user's own speed, where drift waits
    /// a full interval again.
    #[test]
    fn a_pause_wins_over_speed_drift_and_never_resumes_the_belt() {
        let mut r = drift_rig();
        r.run(5.0 * 60.0);
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert!(r.deck.belt_still(), "{:?}", r.commands_since(0));
        let mark = r.mark();
        r.run(30.0 * 60.0);
        assert!(
            !moves_belt(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        assert!(r.deck.belt_still());
        assert_eq!(r.deck.status_code(), 10);
        r.press(DeckAction::Start);
        r.run(15.0);
        assert!(r.deck.running_at(3.5), "{} km/h", r.deck.speed_kmh());
        let mark = r.mark();
        r.run(90.0);
        assert!(
            target_bytes_since(&r, mark).is_empty(),
            "a fresh wait after the resume"
        );
    }

    /// A pause at the treadmill the moment after a drift step (the step may
    /// not have reached the deck yet) never resumes the belt.
    #[test]
    fn a_pause_at_the_treadmill_right_after_a_drift_step_never_resumes() {
        let mut r = drift_rig();
        let mark = r.mark();
        let mut n = 0;
        while target_bytes_since(&r, mark).is_empty() {
            r.run(0.2);
            n += 1;
            assert!(n < 5 * 60 * 10, "no drift step");
        }
        r.deck.press_pause(r.t);
        let paused = r.mark();
        r.run(10.0 * 60.0);
        assert!(
            !app_starts(&r.commands_since(paused)),
            "{:?}",
            r.commands_since(paused)
        );
        assert!(r.deck.belt_still());
    }

    /// A program wins: while one runs, drift asks nothing and the belt runs
    /// the program's speed.
    #[test]
    fn a_program_wins_over_speed_drift() {
        let mut r = drift_rig();
        r.run(5.0 * 60.0);
        r.run_program(POST_MEAL);
        r.run(20.0);
        let mark = r.mark();
        r.run(5.0 * 60.0);
        assert!(target_bytes_since(&r, mark).iter().all(|b| *b == 40));
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
    }

    /// Switched on with the belt still, drift starts nothing.
    #[test]
    fn speed_drift_never_starts_a_still_belt() {
        let mut r = Rig::new();
        r.state.speed_drift.cfg = crate::speed_drift::Config {
            enabled: true,
            every_minutes: 2,
            ..Default::default()
        };
        r.run(1.0);
        let mark = r.mark();
        r.run(30.0 * 60.0);
        assert!(!moves_belt(&r.commands_since(mark)));
        assert!(r.deck.belt_still());
    }

    // ---- Easy start (#259) ----

    /// A fresh app with Easy start switched on, as the saved default is.
    fn eased_rig() -> Rig {
        let mut r = Rig::new();
        r.state.easy_start_enabled = true;
        r
    }

    /// From a start just pressed: the deck runs at the slowest speed first,
    /// then eases up to `target` over about 30 s in steps it runs, and the app
    /// asked only rising targets from the floor (0.6 km/h) to `target`.
    fn assert_eases_up(r: &mut Rig, mark: usize, target: f32) {
        assert_eases_up_from(r, mark, target, 6);
    }

    /// As `assert_eases_up`, from at most byte `from`: a start at the
    /// treadmill eases on from the speed the deck already runs.
    fn assert_eases_up_from(r: &mut Rig, mark: usize, target: f32, from: u8) {
        let mut waited = 0.0;
        while r.deck.status_code() != 3 && waited < 10.0 {
            r.run(0.1);
            waited += 0.1;
        }
        assert_eq!(r.deck.status_code(), 3, "the start ran the belt");
        let mut speeds = vec![];
        for _ in 0..40 {
            r.run(1.0);
            speeds.push(r.deck.speed_kmh());
        }
        assert!(speeds[3] < 1.5, "slow at first: {speeds:?}");
        assert!(
            speeds[14] < target - 0.8,
            "still easing up at 15 s: {speeds:?}"
        );
        assert!(
            speeds[3..].windows(2).all(|w| w[1] >= w[0] - 0.01),
            "only up: {speeds:?}"
        );
        assert!(r.deck.running_at(target), "{speeds:?}");
        assert!(!r.state.easing_up(), "the ramp is over");
        let bytes = target_bytes_since(r, mark);
        assert!(
            bytes.first().is_some_and(|b| (6..=from).contains(b)),
            "from the floor: {bytes:?}"
        );
        assert!(bytes.windows(2).all(|w| w[0] <= w[1]), "{bytes:?}");
        assert_eq!(bytes.last(), Some(&((target * 10.0).round() as u8)));
        assert!(bytes.len() >= 10, "in steps: {bytes:?}");
    }

    #[test]
    fn easy_start_eases_a_speed_set_by_hand_on_a_still_belt() {
        let mut r = eased_rig();
        r.run(1.0);
        let mark = r.mark();
        r.set_speed(4.0);
        assert_eases_up(&mut r, mark, 4.0);
    }

    #[test]
    fn easy_start_eases_a_program_start_and_the_step_timer_counts_it() {
        let mut r = eased_rig();
        r.run(1.0);
        let mark = r.mark();
        r.run_program(POST_MEAL);
        assert_eases_up(&mut r, mark, 4.0);
        // The ramp is part of the step: its 10 minutes count from the start.
        let left = r.program().seconds_remaining.expect("timed step");
        assert!(left < 600 - 35, "{left} s left");
    }

    #[test]
    fn easy_start_eases_a_resume_after_a_pause_on_a_manual_walk() {
        let mut r = eased_rig();
        r.run(1.0);
        r.set_speed(3.0);
        r.run(45.0);
        assert!(r.deck.running_at(3.0));
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        // GO on the paused manual walk.
        r.press(DeckAction::Start);
        assert_eases_up(&mut r, mark, 3.0);
        assert_eq!(r.sessions_started, 1, "the same walk");
    }

    #[test]
    fn easy_start_eases_re_jack_on_a_paused_program() {
        let mut r = eased_rig();
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(60.0);
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert!(r.program().paused);
        let mark = r.mark();
        r.press(DeckAction::Start);
        assert_eases_up(&mut r, mark, 4.0);
    }

    #[test]
    fn easy_start_eases_go_on_the_step_after_a_rest() {
        let mut r = eased_rig();
        r.run(1.0);
        r.run_program(WORKDAY);
        r.run(5.0 * 60.0 + 20.0);
        assert_eq!(r.program().phase, ProgramPhase::Resting);
        r.run(26.0 * 60.0);
        assert_eq!(r.program().wait, Some(ProgramWait::RestComplete));
        let mark = r.mark();
        r.go();
        assert_eases_up(&mut r, mark, 3.0);
    }

    #[test]
    fn easy_start_eases_a_start_at_the_treadmill_that_is_a_programs_go() {
        let mut r = eased_rig();
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(60.0);
        let t = r.t;
        r.deck.press_pause(t);
        r.run(5.0);
        assert!(r.program().paused);
        let mark = r.mark();
        let t = r.t;
        r.deck.press_start(t);
        // The deck winds up on its own before the app's GO: from there.
        assert_eases_up_from(&mut r, mark, 4.0, 10);
        let sent = r.commands_since(mark);
        assert!(!app_starts(&sent), "the deck started it: {sent:?}");
    }

    /// A start at the treadmill on a manual walk keeps the deck's own speed:
    /// the app takes that speed as its target, so there is nothing to ease.
    #[test]
    fn easy_start_leaves_a_start_at_the_treadmill_at_its_own_speed() {
        let mut r = eased_rig();
        // Past the manual lockout after connecting, so the start is adopted.
        r.run(10.0);
        let mark = r.mark();
        let t = r.t;
        r.deck.press_start(t);
        r.run(40.0);
        assert!(r.deck.running_at(0.6), "{} km/h", r.deck.speed_kmh());
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.iter().all(|b| *b == 6), "its own speed: {bytes:?}");
    }

    #[test]
    fn a_pause_during_easy_start_wins_at_once() {
        let mut r = eased_rig();
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(12.0);
        assert!(r.state.easing_up());
        let mark = r.mark();
        r.press(DeckAction::Pause);
        r.run(0.3);
        assert_eq!(r.commands_since(mark), vec![PacketKind::AtomicAction]);
        r.run(1.0);
        assert!(!r.state.easing_up());
        r.run(30.0);
        assert_eq!(r.deck.status_code(), 10);
        assert!(!moves_belt(&r.commands_since(mark)), "nothing resumes it");
    }

    #[test]
    fn a_stop_during_easy_start_wins_at_once() {
        let mut r = eased_rig();
        r.run(1.0);
        r.set_speed(4.0);
        r.run(12.0);
        assert!(r.state.easing_up());
        let mark = r.mark();
        r.press(DeckAction::Stop);
        r.run(0.3);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert!(!r.state.easing_up());
        r.run(30.0);
        assert!(r.deck.belt_still());
        assert!(!moves_belt(&r.commands_since(mark)));
    }

    #[test]
    fn a_speed_set_by_hand_ends_easy_start() {
        let mut r = eased_rig();
        r.run(1.0);
        r.set_speed(4.0);
        r.run(10.0);
        assert!(r.state.easing_up());
        let mark = r.mark();
        r.set_speed(5.0);
        r.run(1.0);
        assert!(!r.state.easing_up());
        assert_eq!(target_bytes_since(&r, mark), vec![50], "straight to it");
        r.run(15.0);
        assert!(r.deck.running_at(5.0));
    }

    #[test]
    fn easy_start_steps_over_speeds_deck_profile_says_the_deck_skips() {
        use crate::deck_profile::Outcome;
        let mut r = eased_rig();
        r.deck.set_skip(15, 16);
        r.state.deck_profile.learn(15, Outcome::Took(16));
        r.state.deck_profile.learn(14, Outcome::Refused);
        r.run(1.0);
        let mark = r.mark();
        r.set_speed(4.0);
        assert_eases_up(&mut r, mark, 4.0);
        let bytes = target_bytes_since(&r, mark);
        assert!(!bytes.contains(&14) && !bytes.contains(&15), "{bytes:?}");
    }

    /// A belt found moving (a restart, a reconnect) carries on as it was.
    #[test]
    fn a_reconnect_to_a_moving_belt_never_eases_it_again() {
        let mut r = eased_rig();
        r.run(1.0);
        r.set_speed(4.0);
        r.run(45.0);
        assert!(r.deck.running_at(4.0));
        r.drop_link();
        r.run(2.0);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(20.0);
        assert!(!r.state.easing_up());
        assert_eq!(r.commands_since(mark), vec![], "nothing sent");
        assert!(r.deck.running_at(4.0));
    }

    #[test]
    fn with_easy_start_off_the_belt_runs_straight_to_the_target() {
        let mut r = Rig::new();
        r.run(1.0);
        let mark = r.mark();
        r.set_speed(4.0);
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(target_bytes_since(&r, mark), vec![40]);
    }

    /// GROUND_TRUTH's RUN (RUN ALL and the guided walk open theirs the same
    /// way, `calibration::begin_run`): the belt starts at the run's speed at
    /// once, so taps never time a belt still easing up.
    #[test]
    fn a_calibration_run_is_never_eased() {
        let mut r = eased_rig();
        r.run(5.0);
        let mark = r.mark();
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 4.0).unwrap();
        r.run(5.0);
        assert!(!r.state.easing_up());
        r.run(10.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(target_bytes_since(&r, mark), vec![40], "straight to it");
        // A pause and Engage mid-run resume at the run's speed too.
        r.press(DeckAction::Pause);
        r.run(10.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        r.press(DeckAction::Start);
        r.run(5.0);
        assert!(!r.state.easing_up());
        r.run(10.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.iter().all(|b| *b == 40), "no slower step: {bytes:?}");
    }

    /// A calibration run started on an easing belt ends the ease at once.
    #[test]
    fn a_calibration_run_ends_an_ease_under_way() {
        let mut r = eased_rig();
        r.run(1.0);
        r.set_speed(4.0);
        r.run(10.0);
        assert!(r.state.easing_up());
        let mark = r.mark();
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 3.0).unwrap();
        r.run(1.0);
        assert!(!r.state.easing_up());
        assert_eq!(target_bytes_since(&r, mark), vec![30]);
    }

    /// After calibrating, the next walk eases again: a stop and a speed set
    /// by hand end the calibration's hold.
    #[test]
    fn the_walk_after_a_calibration_run_eases_again() {
        let mut r = eased_rig();
        r.run(5.0);
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 4.0).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(4.0));
        r.press(DeckAction::Stop);
        r.run(20.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        r.set_speed(3.0);
        assert_eases_up(&mut r, mark, 3.0);
    }

    /// A pause with the treadmill's own button mid-ease: the ramp sends a
    /// slower byte than the target, but the engine's auto-resume compares
    /// against the target itself (`last_physical_speed`), so nothing resumes
    /// the belt. GO resumes it, eased again.
    #[test]
    fn a_pause_at_the_treadmill_mid_ease_stays_paused_until_go() {
        let mut r = eased_rig();
        r.run(1.0);
        r.set_speed(4.0);
        r.run(14.0);
        assert!(r.state.easing_up(), "about 10 s into the ease");
        let t = r.t;
        r.deck.press_pause(t);
        let pressed = r.mark();
        // Until the next poll reports the pause, the engine still reads the
        // belt as running: a ramp step in that window reaches a paused deck,
        // which refuses it (as any target then). Never a start.
        while r.state.last_status != protocol::MachineStatus::Paused {
            r.run(0.05);
        }
        assert!(r.t - t < Duration::from_secs(1), "the poll reports it");
        let mark = r.mark();
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(r.deck.belt_still());
        let sent = r.commands_since(mark);
        assert!(!moves_belt(&sent), "nothing resumes it: {sent:?}");
        let all = r.commands_since(pressed);
        assert!(!app_starts(&all), "{all:?}");
        assert!(
            all.iter().filter(|k| **k == PacketKind::ControlSet).count() <= 1,
            "{all:?}"
        );
        assert!(!r.state.easing_up());
        let mark = r.mark();
        r.press(DeckAction::Start);
        assert_eases_up(&mut r, mark, 4.0);
    }

    /// The same on a program: the pause at the treadmill pauses the program,
    /// and only GO starts the belt again.
    #[test]
    fn a_pause_at_the_treadmill_mid_ease_holds_a_program_until_go() {
        let mut r = eased_rig();
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(14.0);
        assert!(r.state.easing_up(), "about 10 s into the ease");
        let t = r.t;
        r.deck.press_pause(t);
        let pressed = r.mark();
        // Until the next poll reports the pause, the engine still reads the
        // belt as running: a ramp step in that window reaches a paused deck,
        // which refuses it (as any target then). Never a start.
        while r.state.last_status != protocol::MachineStatus::Paused {
            r.run(0.05);
        }
        assert!(r.t - t < Duration::from_secs(1), "the poll reports it");
        let mark = r.mark();
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(r.deck.belt_still());
        let sent = r.commands_since(mark);
        assert!(!moves_belt(&sent), "nothing resumes it: {sent:?}");
        let all = r.commands_since(pressed);
        assert!(!app_starts(&all), "{all:?}");
        assert!(
            all.iter().filter(|k| **k == PacketKind::ControlSet).count() <= 1,
            "{all:?}"
        );
        assert!(r.program().paused);
        let mark = r.mark();
        r.go();
        assert_eases_up(&mut r, mark, 4.0);
    }

    /// A manual walk at 3 km/h paused at the treadmill, with the Paused frame
    /// taken in at once: whatever `raise` does to the target in between lands
    /// before the engine sends anything for the walk at the old speed.
    fn paused_at_the_treadmill_after(raise: impl FnOnce(&mut Rig)) -> (Rig, usize) {
        let mut r = walking_at_three();
        r.settle_in_flight();
        let mark = r.mark();
        let t = r.t;
        r.deck.press_pause(t);
        r.state.set_test_now(t);
        raise(&mut r);
        let frame = r.deck.current_frame();
        r.rx(&frame);
        assert_eq!(r.state.last_status, protocol::MachineStatus::Paused);
        (r, mark)
    }

    /// The speed a call's end restores, written the way the desk loop does it
    /// (`desk::apply_speed`): the manual intent, not a speed set by hand.
    fn call_restore(r: &mut Rig, kmh: f32) {
        let incline = r.state.manual_intent.map_or(0, |i| i.incline);
        r.state.set_intent(Some(kmh), Some(incline), false);
    }

    /// Issue #311: a call ends and restores the speed in the same moment the
    /// belt is paused at the treadmill. The deck still reported running when
    /// the call logic looked, so the restore went in; the belt stays paused.
    #[test]
    fn a_call_restore_racing_a_pause_at_the_treadmill_never_resumes_the_belt() {
        let (mut r, mark) = paused_at_the_treadmill_after(|r| call_restore(r, 4.0));
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(
            !app_starts(&r.commands_since(mark)),
            "{:?}",
            r.commands_since(mark)
        );
        // GO resumes it, at the restored speed.
        r.press(DeckAction::Start);
        r.run(15.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
    }

    /// Issue #311: a rise nobody pressed that lands after the pause frame
    /// leaves the belt paused too.
    #[test]
    fn an_automatic_rise_on_a_belt_paused_at_the_treadmill_never_resumes_it() {
        let (mut r, mark) = paused_at_the_treadmill_after(|_| {});
        r.run(5.0);
        call_restore(&mut r, 4.0);
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// Issue #311: a higher minimum speed saved while the belt is paused at
    /// the treadmill lifts the walk's target to the new floor; the belt stays
    /// paused until a press.
    #[test]
    fn a_higher_floor_saved_while_paused_at_the_treadmill_never_resumes_the_belt() {
        let (mut r, mark) = paused_at_the_treadmill_after(|_| {});
        r.run(5.0);
        r.state.set_test_now(r.t);
        r.state.sync_config(&crate::persistence::AppConfig {
            min_speed: 3.5,
            ..Default::default()
        });
        assert!(
            r.state.resolve_target().0 > 3.4,
            "the floor lifts the target"
        );
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// A speed set by hand on a belt paused at the treadmill is a press: it
    /// resumes the belt at that speed, as it always has.
    #[test]
    fn a_speed_set_by_hand_resumes_a_belt_paused_at_the_treadmill() {
        let (mut r, mark) = paused_at_the_treadmill_after(|_| {});
        r.run(5.0);
        r.set_speed(3.5);
        r.run(15.0);
        assert!(app_starts(&r.commands_since(mark)));
        assert!(r.deck.running_at(3.5), "{} km/h", r.deck.speed_kmh());
    }

    /// A speed press on the HUD or a shortcut on a belt paused at the
    /// treadmill resumes it one step up.
    #[test]
    fn a_speed_up_press_resumes_a_belt_paused_at_the_treadmill() {
        let (mut r, mark) = paused_at_the_treadmill_after(|_| {});
        r.run(5.0);
        r.press(DeckAction::SpeedUp);
        r.run(15.0);
        assert!(app_starts(&r.commands_since(mark)));
        assert!(r.deck.running_at(3.1), "{} km/h", r.deck.speed_kmh());
    }

    // ---- Quiet now (#345) ----

    /// QUIET on the HUD or QUIET NOW in the tray, through the desk's own code
    /// (`desk::quiet_now_on`) with the default 2.0 km/h quiet speed.
    fn quiet_now(r: &mut Rig, m: &mut crate::snapshot::calls::CallMachine) -> Result<(), String> {
        r.state.set_test_now(r.t);
        let cfg = crate::snapshot::calls::Config::default();
        crate::snapshot::desk::quiet_now_on(&mut r.state, true, m, &cfg)
    }

    /// One desk-loop pass of the call machine with the microphone free.
    fn quiet_tick(r: &Rig, m: &mut crate::snapshot::calls::CallMachine) {
        let input = crate::snapshot::calls::Input {
            mic_in_use: false,
            belt: crate::snapshot::desk::belt_view(&r.state),
        };
        let cfg = crate::snapshot::calls::Config::default();
        assert_eq!(m.tick(&cfg, crate::util::now_ms_u64(), &input), None);
    }

    #[test]
    fn quiet_now_eases_a_walk_down_and_a_second_press_puts_it_back() {
        let mut r = walking_at_three();
        let mut m = Default::default();
        let mark = r.mark();
        quiet_now(&mut r, &mut m).unwrap();
        r.run(20.0);
        quiet_tick(&r, &mut m);
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        assert!(m.quiet_now());
        quiet_now(&mut r, &mut m).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(!m.quiet_now());
        let sent = r.commands_since(mark);
        assert!(!app_starts(&sent), "{sent:?}");
    }

    #[test]
    fn quiet_now_on_a_paused_belt_sends_nothing() {
        let mut r = walking_at_three();
        let mut m = Default::default();
        r.press(DeckAction::Pause);
        r.run(12.0);
        assert!(r.deck.belt_still());
        let mark = r.mark();
        let e = quiet_now(&mut r, &mut m).unwrap_err();
        assert_eq!(e, "Quiet now works on a running belt.");
        r.run(30.0);
        assert!(r.deck.belt_still(), "still paused");
        assert!(!moves_belt(&r.commands_since(mark)));
    }

    #[test]
    fn quiet_now_held_through_a_pause_never_resumes_the_belt() {
        let mut r = walking_at_three();
        let mut m = Default::default();
        quiet_now(&mut r, &mut m).unwrap();
        r.run(20.0);
        r.press(DeckAction::Pause);
        r.run(12.0);
        quiet_tick(&r, &mut m);
        assert!(m.quiet_now(), "a pause keeps the hold");
        let mark = r.mark();
        let e = quiet_now(&mut r, &mut m).unwrap_err();
        assert_eq!(e, "Quiet now puts your speed back once your belt runs.");
        r.run(30.0);
        assert!(r.deck.belt_still());
        assert!(!moves_belt(&r.commands_since(mark)));
        // RE-JACK walks on at the quiet speed; the second press puts 3.0 back.
        r.press(DeckAction::Start);
        r.run(15.0);
        quiet_tick(&r, &mut m);
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        quiet_now(&mut r, &mut m).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
    }

    #[test]
    fn a_speed_set_by_hand_during_quiet_now_stays() {
        let mut r = walking_at_three();
        let mut m = Default::default();
        quiet_now(&mut r, &mut m).unwrap();
        r.run(20.0);
        r.set_speed(2.5);
        r.run(15.0);
        quiet_tick(&r, &mut m);
        assert!(!m.quiet_now(), "the hand speed ends the hold");
        assert!(r.deck.running_at(2.5), "{} km/h", r.deck.speed_kmh());
    }

    #[test]
    fn quiet_now_eases_a_program_step_and_leaves_the_saved_program_alone() {
        let mut r = post_meal_walking();
        let mut m = Default::default();
        quiet_now(&mut r, &mut m).unwrap();
        r.run(20.0);
        quiet_tick(&r, &mut m);
        assert!(r.deck.running_at(2.0), "{} km/h", r.deck.speed_kmh());
        let saved = r.state.programs.iter().find(|p| p.id == POST_MEAL).unwrap();
        assert_eq!(saved.steps[0].speed_kmh, 4.0);
        quiet_now(&mut r, &mut m).unwrap();
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
    }

    // ---- Easy stop (#302) ----

    /// A manual walk at 5 km/h with Easy stop switched on, the belt started
    /// by a press.
    fn easy_stop_rig() -> Rig {
        let mut r = Rig::new();
        r.state.easy_stop_enabled = true;
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(5.0);
        r.run(15.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        r
    }

    /// STOP eases the belt down to the slowest speed over about 20 s in falling
    /// steps, then sends the Stop; the walk's saved time includes the ramp.
    #[test]
    fn easy_stop_eases_a_manual_walk_down_then_stops_it() {
        let mut r = easy_stop_rig();
        let walked = r.state.session.duration_seconds;
        let mark = r.mark();
        r.press(DeckAction::Stop);
        assert!(r.state.easing_down());
        let mut speeds = vec![];
        for _ in 0..19 {
            r.run(1.0);
            speeds.push(r.deck.speed_kmh());
        }
        assert_eq!(r.controls_since(mark, Control::Stop), 0, "no Stop yet");
        assert!(speeds[1] < 5.0, "slowing at once: {speeds:?}");
        assert!(speeds[8] > 1.5, "still easing at 9 s: {speeds:?}");
        assert!(
            speeds.windows(2).all(|w| w[1] <= w[0] + 0.01),
            "only down: {speeds:?}"
        );
        assert!(r.deck.running_at(0.6), "at the floor: {speeds:?}");
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.windows(2).all(|w| w[0] > w[1]), "{bytes:?}");
        assert_eq!(bytes.last(), Some(&6));
        assert!(bytes.len() >= 8, "in steps: {bytes:?}");
        let snap = r.state.easy_stop_snapshot();
        assert!(snap.easing && snap.stop_in_s.is_some_and(|s| s <= 2));
        r.run(2.0);
        assert!(!r.state.easing_down());
        assert!(r.controls_since(mark, Control::Stop) >= 1, "the Stop went");
        r.run(10.0);
        assert!(r.deck.belt_still());
        assert_eq!(r.finalised.len(), 1, "one walk saved");
        assert!(
            r.finalised[0] >= walked + 19,
            "{} s saved, {walked} s before STOP",
            r.finalised[0]
        );
        assert!(!app_starts(&r.commands_since(mark)));
    }

    #[test]
    fn a_second_stop_during_easy_stop_stops_at_once() {
        let mut r = easy_stop_rig();
        let mark = r.mark();
        r.press(DeckAction::Stop);
        r.run(5.0);
        assert!(r.state.easing_down());
        let second = r.mark();
        r.press(DeckAction::Stop);
        assert!(!r.state.easing_down());
        r.run(0.3);
        assert_eq!(r.controls_since(second, Control::Stop), 1);
        r.run(15.0);
        assert!(r.deck.belt_still());
        assert!(
            target_bytes_since(&r, second).is_empty(),
            "nothing but the Stop"
        );
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// A pause during the ramp wins at once: the belt pauses, no Stop follows,
    /// and the walk waits for GO, which resumes it at the walk's speed.
    #[test]
    fn a_pause_during_easy_stop_pauses_and_waits_for_go() {
        let mut r = easy_stop_rig();
        r.press(DeckAction::Stop);
        // Mid-step, so no ramp step lands in the pause's own poll.
        r.run(7.0);
        let mark = r.mark();
        r.press(DeckAction::Pause);
        r.run(0.3);
        assert_eq!(r.commands_since(mark), vec![PacketKind::AtomicAction]);
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "paused");
        assert!(!r.state.easing_down());
        assert_eq!(r.controls_since(mark, Control::Stop), 0, "no Stop");
        assert!(!moves_belt(&r.commands_since(mark)), "nothing resumes it");
        assert!(r.finalised.is_empty(), "the walk goes on");
        r.press(DeckAction::Start);
        r.run(20.0);
        assert!(r.deck.running_at(5.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.sessions_started, 1, "the same walk");
    }

    /// A pause with the treadmill's own button mid-ramp: the ramp ends, the
    /// belt stays paused and no Stop or start follows.
    #[test]
    fn a_pause_at_the_treadmill_during_easy_stop_stays_paused() {
        let mut r = easy_stop_rig();
        r.press(DeckAction::Stop);
        r.run(6.0);
        let t = r.t;
        r.deck.press_pause(t);
        let mark = r.mark();
        r.run(60.0);
        assert_eq!(r.deck.status_code(), 10, "still paused");
        assert!(!r.state.easing_down());
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// A speed set by hand during the ramp ends it: the walk goes on there.
    #[test]
    fn a_speed_set_by_hand_during_easy_stop_keeps_walking() {
        let mut r = easy_stop_rig();
        r.press(DeckAction::Stop);
        r.run(6.0);
        let mark = r.mark();
        r.set_speed(3.0);
        r.run(1.0);
        assert!(!r.state.easing_down());
        r.run(60.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(target_bytes_since(&r, mark), vec![30]);
    }

    /// A speed press during the ramp is a speed set by hand too: the walk goes
    /// on from the speed the belt runs.
    #[test]
    fn a_speed_press_during_easy_stop_keeps_walking() {
        let mut r = easy_stop_rig();
        r.press(DeckAction::Stop);
        r.run(6.0);
        let mark = r.mark();
        r.press(DeckAction::SpeedUp);
        r.run(30.0);
        assert!(!r.state.easing_down());
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        assert_eq!(r.deck.status_code(), 3, "still walking");
    }

    /// Stops other than the STOP press on a manual walk stay immediate with
    /// easy stop on: Lights out, and STOP on a program.
    #[test]
    fn lights_out_and_a_program_stop_at_once_with_easy_stop_on() {
        let mut r = easy_stop_rig();
        let mark = r.mark();
        r.state.set_test_now(r.t);
        crate::snapshot::lights_out::apply(&mut r.state, crate::snapshot::lights_out::Effect::Stop);
        assert!(!r.state.easing_down());
        r.run(0.3);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        r.run(15.0);
        assert!(r.deck.belt_still());

        let mut r = Rig::new();
        r.state.easy_stop_enabled = true;
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(30.0);
        let mark = r.mark();
        r.press(DeckAction::Stop);
        assert!(!r.state.easing_down());
        r.run(0.3);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
    }

    /// Switched off mid-ramp: STOP was pressed, so the belt stops at once.
    #[test]
    fn switching_easy_stop_off_mid_ramp_stops_at_once() {
        let mut r = easy_stop_rig();
        r.press(DeckAction::Stop);
        r.run(5.0);
        let mark = r.mark();
        r.state.easy_stop_enabled = false;
        r.run(0.5);
        assert!(!r.state.easing_down());
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        r.run(15.0);
        assert!(r.deck.belt_still());
    }

    /// A lost link mid-ramp: the reconnect adopts the belt's speed and never
    /// sends the walk's 5 km/h again.
    #[test]
    fn a_lost_link_during_easy_stop_never_speeds_the_belt_back_up() {
        let mut r = easy_stop_rig();
        r.press(DeckAction::Stop);
        r.run(8.0);
        let at_drop = (r.deck.speed_kmh() * 10.0).round() as u8;
        assert!(at_drop < 50, "eased down: byte {at_drop}");
        r.drop_link();
        r.run(2.0);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(30.0);
        assert!(!r.state.easing_down());
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.iter().all(|b| *b <= at_drop), "{bytes:?}");
        assert!(r.deck.speed_kmh() <= at_drop as f32 / 10.0 + 0.05);
        assert!(!app_starts(&r.commands_since(mark)));
    }

    /// Speed drift holds while the belt eases down: every target in the ramp
    /// falls, and the Stop follows.
    #[test]
    fn speed_drift_never_fights_easy_stop() {
        let mut r = drift_rig();
        r.state.easy_stop_enabled = true;
        r.run(5.0 * 60.0);
        let mark = r.mark();
        r.press(DeckAction::Stop);
        r.run(19.0);
        let bytes = target_bytes_since(&r, mark);
        assert!(bytes.windows(2).all(|w| w[0] > w[1]), "{bytes:?}");
        assert_eq!(bytes.last(), Some(&6));
        r.run(15.0);
        assert!(r.controls_since(mark, Control::Stop) >= 1);
        assert!(r.deck.belt_still());
    }

    /// STOP during an easy start: the belt eases down from where it got to.
    #[test]
    fn easy_stop_during_easy_start_eases_down_from_where_the_belt_is() {
        let mut r = eased_rig();
        r.state.easy_stop_enabled = true;
        r.run(1.0);
        r.set_speed(5.0);
        r.run(16.0);
        assert!(r.state.easing_up());
        let now_byte = (r.deck.speed_kmh() * 10.0).round() as u8;
        let mark = r.mark();
        r.press(DeckAction::Stop);
        assert!(!r.state.easing_up() && r.state.easing_down());
        r.run(19.0);
        let bytes = target_bytes_since(&r, mark);
        assert!(
            bytes.iter().all(|b| *b <= now_byte),
            "{now_byte}: {bytes:?}"
        );
        r.run(15.0);
        assert!(r.deck.belt_still());
    }

    /// Fixture: a walk at 3.0 km/h polled every 150 ms (Diagnostics'
    /// POLL_RATE), the rate the too-close rule for double steps needs.
    fn footfall_walk(double_every: u64) -> Rig {
        let mut r = Rig::new();
        r.state.easy_start_enabled = false;
        r.state.set_poll_every(150).unwrap();
        r.deck.double_every(double_every);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(10.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        r
    }

    /// The deck counts every 5th step twice. The walk's recorded steps are
    /// the walker's real ones; the deck's own count keeps the doubles; the
    /// estimate runs beside them.
    #[test]
    fn a_walk_records_the_decks_steps_with_the_doubles_dropped() {
        let mut r = footfall_walk(5);
        r.run(120.0);
        let real = r.deck.walker_steps() as f64;
        let s = &r.state.session;
        assert!(real > 100.0, "{real}");
        assert!(s.deck_counted);
        assert!((s.steps - real).abs() <= 1.0, "{} of {real}", s.steps);
        let doubles = (real / 5.0).floor();
        assert!(
            (s.raw_steps - (real + doubles)).abs() <= 2.0,
            "{} of {}",
            s.raw_steps,
            real + doubles
        );
        // The sim walks the engine's default stride, so the estimate agrees.
        assert!(
            (s.estimated_steps - real).abs() <= 4.0,
            "{} of {real}",
            s.estimated_steps
        );
        assert_eq!(r.state.footfall.totals().doubles as f64, doubles);
    }

    /// The counter drops to 0 mid-run, and the link drops for 3 s: the walk
    /// is the sum of the counter's increases, so neither loses the steps
    /// already counted, and the steps taken during the drop count too.
    #[test]
    fn a_counter_reset_and_a_reconnect_mid_walk_keep_the_steps() {
        let mut r = footfall_walk(0);
        r.run(40.0);
        let before = r.state.session.steps;
        assert!(r.deck.step_count() > 30);
        r.deck.reset_step_count(r.t);
        r.run(30.0);
        assert!(r.deck.step_count() < 40, "the deck counts from 0 again");
        let s = &r.state.session;
        assert!(s.steps > before + 30.0, "{} after {before}", s.steps);
        assert!((s.steps - r.deck.walker_steps() as f64).abs() <= 1.0);
        assert_eq!(r.state.footfall.totals().resets, 1);

        r.drop_link();
        r.run(3.0);
        assert!(r.reconnect());
        r.run(30.0);
        let s = &r.state.session;
        assert!(
            (s.steps - r.deck.walker_steps() as f64).abs() <= 1.0,
            "{} of {}",
            s.steps,
            r.deck.walker_steps()
        );
        assert_eq!((r.sessions_started, r.finalised.len()), (1, 0));
        assert_eq!(s.steps, s.raw_steps, "no doubles in this walk");
    }

    /// Nobody on the belt: the counter stops dead while the belt runs. On a
    /// counter not yet seen counting the walk runs on the estimate; once the
    /// walker's first steps show it counts, the walk holds the deck's count,
    /// and stepping off again adds nothing. Reading steps moves nothing.
    #[test]
    fn an_empty_belt_counts_no_steps_once_the_counter_is_live() {
        let mut r = Rig::new();
        r.state.easy_start_enabled = false;
        r.state.set_poll_every(150).unwrap();
        r.deck.set_walker(false, r.t);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(30.0);
        let s = &r.state.session;
        assert!(!s.deck_counted);
        assert!(s.steps > 20.0, "the estimate: {}", s.steps);
        assert_eq!(s.raw_steps, 0.0);

        let mark = r.mark();
        r.deck.set_walker(true, r.t);
        r.run(10.0);
        let walked = r.deck.walker_steps() as f64;
        assert!(walked >= 10.0, "{walked}");
        assert!(r.state.session.deck_counted);
        assert!((r.state.session.steps - walked).abs() <= 1.0);

        r.deck.set_walker(false, r.t);
        r.run(1.0);
        let steps = r.state.session.steps;
        r.run(60.0);
        assert_eq!(r.state.session.steps, steps);
        assert!(r.state.session.estimated_steps > steps + 60.0);
        assert!(r.deck.running_at(3.0), "the belt is left alone");
        assert_eq!(r.commands_since(mark), vec![], "only polls");
    }

    // ---- DECK_GAIT: strides learned from the deck's steps (#470) ----

    /// A belt point (a factor of 1, so the sim's real speed is the deck's)
    /// with this stride.
    fn gait_point(speed: f32, stride_cm: f32) -> protocol::CalibrationPoint {
        protocol::CalibrationPoint {
            speed,
            stride_length_cm: stride_cm,
            distance_scale: 1.0,
            runs: 1,
            stride_runs: 0,
            stride_only: false,
            learned_walks: 0,
        }
    }

    /// The sim walker's stride (`STRIDE_M`), cm.
    const WALKER_CM: f32 = (STRIDE_M * 100.0) as f32;

    /// Points from 2.0 to 4.0 km/h: right at 3 and 4 km/h, and 40 % long at
    /// 2.0, so every walk below 2.0 (held flat there) is far off.
    fn gait_points() -> Vec<protocol::CalibrationPoint> {
        vec![
            gait_point(2.0, WALKER_CM * 1.4),
            gait_point(3.0, WALKER_CM),
            gait_point(4.0, WALKER_CM),
        ]
    }

    /// A rig polled every 150 ms (Diagnostics' POLL_RATE; #466 makes it the
    /// default while the belt moves) with `points`.
    fn gait_rig(points: Vec<protocol::CalibrationPoint>) -> Rig {
        let mut r = Rig::new();
        r.state.easy_start_enabled = false;
        r.state.set_poll_every(150).unwrap();
        r.state.set_calibration_points(points);
        r.run(1.0);
        r
    }

    /// One walk of `secs` at `kmh`, stopped at the end: what DECK_GAIT is
    /// handed when it ends.
    fn gait_walk(r: &mut Rig, kmh: f32, secs: f64) -> Vec<crate::calibration::WalkCadence> {
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(kmh);
        r.run(secs);
        assert!(r.deck.running_at(kmh), "{} km/h", r.deck.speed_kmh());
        r.press(DeckAction::Stop);
        r.run(20.0);
        assert!(r.deck.belt_still());
        r.state
            .stride_walk
            .take()
            .expect("the walk was handed over")
    }

    /// The byte each tenth from 0.5 to 4.0 km/h is sent as.
    fn gait_bytes(r: &Rig) -> Vec<u8> {
        (5..=40)
            .map(|b| {
                crate::engine::calculate_hardware_bytes(
                    b as f32 / 10.0,
                    0,
                    &r.state.calibration_points,
                    12.0,
                )
                .0
            })
            .collect()
    }

    /// A slow walk at 1.9 km/h, below the slowest point, where the stride is
    /// held flat at 2.0's: the first walk only counts, the second adds a
    /// stride-only point with the walker's own stride. Speeds stay as they
    /// were. 1.9 km/h, not slower: under about 1.8 km/h the sim walker's
    /// stride takes longer than `SLOWEST_STEP` and it takes short steps.
    #[test]
    fn two_slow_walks_below_the_slowest_point_add_a_stride_only_point() {
        let mut r = gait_rig(gait_points());
        let bytes_before = gait_bytes(&r);
        let mut kept = Vec::new();
        let walk = gait_walk(&mut r, 1.9, 240.0);
        assert_eq!(walk.len(), 1);
        assert_eq!(walk[0].byte, 19);
        assert!(walk[0].secs > 150.0, "{}", walk[0].secs);
        let walker_spm = 1900.0 / 60.0 / (WALKER_CM / 100.0);
        assert!(
            (walk[0].spm() - walker_spm).abs() < 1.5,
            "{} vs {walker_spm}",
            walk[0].spm()
        );
        assert!(crate::calibration::learn_into(&mut r.state, &mut kept, &walk).is_none());
        assert_eq!(r.state.calibration_points, gait_points());

        let walk = gait_walk(&mut r, 1.9, 240.0);
        let points = crate::calibration::learn_into(&mut r.state, &mut kept, &walk).unwrap();
        assert_eq!(points.len(), 4);
        let p = &points[0];
        assert_eq!(p.speed, 1.9);
        assert!(p.stride_only && p.learned_walks == 2 && p.stride_runs == 0);
        assert!(
            (p.stride_length_cm - WALKER_CM).abs() < 1.5,
            "{}",
            p.stride_length_cm
        );
        assert_eq!(r.state.calibration_points, points);
        assert!((r.state.calculate_stride_length(1.9) - p.stride_length_cm).abs() < 1e-3);
        // The stride-only point is on the stride curve only.
        assert_eq!(bytes_before, gait_bytes(&r));

        // The next walks agree with the learned stride: nothing more changes.
        for _ in 0..2 {
            let walk = gait_walk(&mut r, 1.9, 240.0);
            assert!(crate::calibration::learn_into(&mut r.state, &mut kept, &walk).is_none());
        }
    }

    /// From 3 to 4 km/h the calibration matches the walker: walks there
    /// change nothing.
    #[test]
    fn walks_where_the_calibration_agrees_change_nothing() {
        let mut r = gait_rig(gait_points());
        let mut kept = Vec::new();
        for kmh in [3.0, 3.5, 4.0, 3.0] {
            let walk = gait_walk(&mut r, kmh, 200.0);
            assert_eq!(walk.len(), 1, "{kmh}");
            assert!(crate::calibration::learn_into(&mut r.state, &mut kept, &walk).is_none());
        }
        assert_eq!(r.state.calibration_points, gait_points());
    }

    /// The deck counts every 3rd step twice at 1.9 km/h with points that
    /// already fit the walker. The raw count is a third over the curve, so
    /// learned from it the stride would shrink by a quarter; with the
    /// doubles dropped the walks agree and nothing is learned.
    #[test]
    fn doubles_left_in_would_not_be_learned() {
        let points = vec![gait_point(2.0, WALKER_CM), gait_point(4.0, WALKER_CM)];
        let mut r = gait_rig(points.clone());
        r.deck.double_every(3);
        let mut kept = Vec::new();
        for _ in 0..3 {
            let walk = gait_walk(&mut r, 1.9, 240.0);
            let s = &r.state.session;
            assert!(
                s.raw_steps > s.steps * 1.25,
                "{} raw, {} steps",
                s.raw_steps,
                s.steps
            );
            assert!(crate::calibration::learn_into(&mut r.state, &mut kept, &walk).is_none());
        }
        assert_eq!(r.state.calibration_points, points);
    }

    /// At the 600 ms poll the doubles can't be told, so a walk counts nothing.
    #[test]
    fn a_slow_poll_counts_nothing() {
        let mut r = gait_rig(gait_points());
        r.state.set_poll_every(600).unwrap();
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(1.0);
        r.run(240.0);
        r.press(DeckAction::Stop);
        r.run(20.0);
        assert_eq!(r.state.stride_walk, None);
    }

    /// A learned stride saved while the belt runs (at the walk's own speed)
    /// keeps the deck at its byte: only polls go out, and the next speed set
    /// by hand runs as before.
    #[test]
    fn saving_a_learned_stride_never_moves_a_running_belt() {
        let mut points = gait_points();
        points[1].stride_length_cm = WALKER_CM * 1.3;
        let mut r = gait_rig(points);
        let mut kept = Vec::new();
        let first = gait_walk(&mut r, 3.0, 200.0);
        assert!(crate::calibration::learn_into(&mut r.state, &mut kept, &first).is_none());
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(200.0);
        assert!(r.deck.running_at(3.0));
        let kmh = r.deck.speed_kmh();
        let mark = r.mark();
        let walk = r.state.session.stride_tally.take();
        let points = crate::calibration::learn_into(&mut r.state, &mut kept, &walk).unwrap();
        let p = points.iter().find(|p| p.speed == 3.0).unwrap();
        assert!(
            (p.stride_length_cm - WALKER_CM).abs() < 1.5,
            "{}",
            p.stride_length_cm
        );
        r.run(30.0);
        assert_eq!(r.deck.speed_kmh(), kmh);
        assert_eq!(r.commands_since(mark), vec![], "only polls");
        r.set_speed(3.5);
        r.run(10.0);
        assert!(r.deck.running_at(3.5));
    }

    /// A treadmill whose counter proved live on an earlier connection
    /// (#481). The belt runs empty for 30 s, then the walker steps on: STEPS
    /// stays at 0 and then follows the walker's steps from the first one,
    /// with no estimate and no jump when the counter goes live.
    #[test]
    fn a_known_live_deck_counts_the_first_walk_from_the_first_step() {
        let mut r = Rig::new();
        r.state.easy_start_enabled = false;
        // 150 ms is the default once #473 merges.
        r.state.set_poll_every(150).unwrap();
        r.state
            .deck_steps_known_live
            .load(crate::footfall::known_live_key_for("SIMDECK"), true);
        r.deck.set_walker(false, r.t);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(30.0);
        let s = &r.state.session;
        assert!(s.deck_counted && s.deck_on_trust);
        assert_eq!(s.steps, 0.0, "an empty belt");
        assert!(s.estimated_steps > 20.0, "{}", s.estimated_steps);

        r.deck.set_walker(true, r.t);
        let mut last = 0.0;
        for _ in 0..40 {
            r.run(0.25);
            let steps = r.state.session.steps;
            let walked = r.deck.walker_steps() as f64;
            assert!(steps >= last, "{steps} after {last}");
            assert!(steps <= walked + 1.0, "{steps} of {walked}");
            assert!(steps - last <= 2.0, "a jump: {last} to {steps}");
            last = steps;
        }
        assert!(r.state.footfall.live());
        let s = &r.state.session;
        assert!(s.deck_counted && !s.deck_on_trust);
        assert!((s.steps - r.deck.walker_steps() as f64).abs() <= 1.0);
    }

    /// A remembered counter that does not count: the walk records nothing
    /// for KNOWN_LIVE_FROZEN of running belt, then falls back to the
    /// estimate, and the treadmill is no longer taken as known live.
    #[test]
    fn a_known_live_deck_that_stops_counting_falls_back_to_the_estimate() {
        let mut r = Rig::new();
        r.state.easy_start_enabled = false;
        r.state.set_poll_every(150).unwrap();
        r.state
            .deck_steps_known_live
            .load(crate::footfall::known_live_key_for("SIMDECK"), true);
        r.deck.set_walker(false, r.t);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(100.0);
        assert!(r.state.session.deck_counted, "an empty start is no proof");
        r.run(30.0);
        let s = &r.state.session;
        assert!(!s.deck_counted);
        assert!(s.steps > 60.0, "the estimate: {}", s.steps);
        assert!((s.steps - s.estimated_steps).abs() < 1.0);
        assert!(!r.state.deck_steps_known_live.get());
        assert!(r.deck.running_at(3.0), "the belt is left alone");
    }

    // ---- DEADMAN_SWITCH, the footfall safety stop (footfall_stop.rs, #468) ----

    /// Fixture: the footfall stop on, a walker on the belt at 3.0 km/h (a
    /// step every 0.9 s), the counter live and the stop armed. Polled every
    /// 150 ms, which becomes the default while the belt moves with #466.
    fn deadman_walk() -> Rig {
        let mut r = Rig::new();
        r.state.footfall_stop_enabled = true;
        r.state.easy_start_enabled = false;
        r.state.set_poll_every(150).unwrap();
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(15.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(r.state.footfall.live());
        assert!(r.state.footfall_stop_armed());
        r
    }

    fn deadman_card(r: &Rig) -> Option<crate::footfall_stop::FootfallStopCard> {
        r.state.footfall_stop_snapshot(true).card
    }

    /// After the stop: the belt stays still for ten minutes whatever the
    /// walker does, and the app sent nothing but Stops since `mark`.
    fn stays_stopped(r: &mut Rig, mark: usize) {
        r.run(15.0);
        assert!(r.deck.belt_still(), "{} km/h", r.deck.speed_kmh());
        r.deck.set_walker(true, r.t);
        r.run(600.0);
        assert!(r.deck.belt_still(), "nothing starts the belt again");
        let sent = r.commands_since(mark);
        assert!(!sent.is_empty());
        assert!(
            sent.iter().all(|k| *k == PacketKind::AtomicAction),
            "{sent:?}"
        );
        assert_eq!(r.controls_since(mark, Control::Stop), sent.len());
        assert!(r.state.hold_auto_start);
        assert!(r.state.manual_intent.is_none() && r.state.program.is_none());
    }

    /// Stepping off: 3 s after the last step the deck gets a Stop, the walk
    /// is saved once the belt is still, the card says why, and nothing ever
    /// starts the belt again.
    #[test]
    fn stepping_off_stops_the_belt_three_seconds_after_the_last_step() {
        let mut r = deadman_walk();
        r.run(60.0);
        assert_eq!(
            r.controls_since(0, Control::Stop),
            0,
            "walking is left alone"
        );
        let mark = r.mark();
        r.deck.set_walker(false, r.t);
        // The last step came up to 0.9 s before stepping off.
        r.run(2.0);
        assert_eq!(r.commands_since(mark), vec![], "under 3 s without a step");
        assert!(deadman_card(&r).is_none());
        r.run(1.5);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert_eq!(
            deadman_card(&r).map(|c| c.reason),
            Some(crate::footfall_stop::FootfallStopReason::NoSteps)
        );
        r.run(10.0);
        assert!(r.deck.belt_still());
        assert_eq!(deadman_card(&r).map(|c| c.stopped), Some(true));
        assert_eq!(
            (r.sessions_started, r.finalised.len()),
            (1, 1),
            "the walk is saved, ending at the stop"
        );
        stays_stopped(&mut r, mark);

        // OK hides the card; Engage afterwards is an ordinary new start.
        r.state.footfall_stop_ok();
        assert!(deadman_card(&r).is_none());
        r.press(DeckAction::Start);
        r.run(10.0);
        assert!(!r.deck.belt_still(), "Engage starts a new walk");
        assert_eq!(r.sessions_started, 2);
    }

    /// A deck that ignores the Stop for 30 s, then obeys (#480). The Stop
    /// goes out once a second all along, past `STOP_TIMEOUT`; the card turns
    /// from STOPPING to saying the treadmill has not stopped; nothing starts
    /// the belt or changes its speed; and once the deck takes a Stop the
    /// belt winds down, the walk is saved and the card says BELT STOPPED.
    #[test]
    fn a_stop_the_deck_ignores_for_30_s_keeps_going_until_it_obeys() {
        let mut r = deadman_walk();
        let mark = r.mark();
        // The stop fires 3 s after the last step, up to 3.9 s from here.
        r.deck.ignore_stops_until(r.t + Duration::from_secs(33));
        r.deck.set_walker(false, r.t);
        r.run(3.5);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        let card = |r: &Rig| deadman_card(r).map(|c| (c.stopped, c.ignored));
        r.run(19.0);
        assert!(r.deck.running_at(3.0));
        assert_eq!(card(&r), Some((false, false)), "STOPPING");
        r.run(2.0);
        assert!(r.deck.running_at(3.0), "the deck ignores it");
        assert_eq!(
            card(&r),
            Some((false, true)),
            "not stopped, past STOP_TIMEOUT"
        );
        assert!(r.state.stop_requested, "the Stop never gives up");
        r.run(8.5);
        let stops = r.controls_since(mark, Control::Stop);
        assert!((29..=32).contains(&stops), "{stops} Stops in 30 s");
        assert_eq!(
            r.commands_since(mark).len(),
            stops,
            "nothing but Stops: no start, no target"
        );
        assert!(r.deck.running_at(3.0));
        // 30 s in, the deck takes the next Stop.
        r.run(15.0);
        assert!(r.deck.belt_still(), "{} km/h", r.deck.speed_kmh());
        assert_eq!(card(&r), Some((true, false)), "BELT STOPPED");
        assert_eq!(
            (r.sessions_started, r.finalised.len()),
            (1, 1),
            "the walk is saved"
        );
        stays_stopped(&mut r, mark);
    }

    /// The deck ignores the Stop and the walker carries on: setting a speed
    /// ends the safety stop, so no more Stops go out and the deck obeying
    /// later stops nothing; the card goes; DEADMAN_SWITCH arms again at the
    /// next step and catches the walker stepping off later. Engage (or GO)
    /// does the same.
    #[test]
    fn a_press_during_an_ignored_stop_hands_the_belt_back() {
        for engage in [false, true] {
            let mut r = deadman_walk();
            let mark = r.mark();
            r.deck.ignore_stops_until(r.t + Duration::from_secs(60));
            r.deck.set_walker(false, r.t);
            r.run(25.0);
            assert_eq!(deadman_card(&r).map(|c| c.ignored), Some(true));
            // Back on the belt, and a press.
            r.deck.set_walker(true, r.t);
            if engage {
                r.press(DeckAction::Start);
            } else {
                r.set_speed(3.5);
            }
            assert!(!r.state.stop_requested, "the stop ended");
            assert!(deadman_card(&r).is_none(), "the card went");
            let stops = r.controls_since(mark, Control::Stop);
            // Past the time the deck would have obeyed: nothing stops it.
            r.run(60.0);
            assert_eq!(
                r.controls_since(mark, Control::Stop),
                stops,
                "no more Stops"
            );
            assert!(!r.deck.belt_still(), "{} km/h", r.deck.speed_kmh());
            if !engage {
                assert!(r.deck.running_at(3.5), "{} km/h", r.deck.speed_kmh());
            }
            assert!(r.state.footfall_stop_armed(), "armed by the next step");
            // Stepping off later is caught as usual, on a deck that now obeys.
            r.deck.set_walker(false, r.t);
            r.run(4.0);
            assert_eq!(r.controls_since(mark, Control::Stop), stops + 1);
            r.run(10.0);
            assert!(r.deck.belt_still());
        }
    }

    /// The stop ends a running program as END does: no program left, no
    /// wait for GO, and the belt stays still.
    #[test]
    fn stepping_off_mid_program_ends_the_program() {
        let mut r = Rig::new();
        r.state.footfall_stop_enabled = true;
        r.state.easy_start_enabled = false;
        r.state.set_poll_every(150).unwrap();
        r.run(1.0);
        r.run_program(POST_MEAL);
        r.run(20.0);
        assert!(r.deck.running_at(4.0), "{} km/h", r.deck.speed_kmh());
        assert!(r.state.footfall_stop_armed());
        let mark = r.mark();
        r.deck.set_walker(false, r.t);
        r.run(4.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert_eq!(
            r.controls_since(mark, Control::Pause),
            0,
            "a stop, not a pause"
        );
        assert!(r.state.active_program().is_none());
        stays_stopped(&mut r, mark);
    }

    /// Easy stop never eases this stop: the belt gets the Stop itself, at
    /// once, with no slower targets first.
    #[test]
    fn the_footfall_stop_is_never_eased_by_easy_stop() {
        let mut r = deadman_walk();
        r.state.easy_stop_enabled = true;
        let mark = r.mark();
        r.deck.set_walker(false, r.t);
        r.run(3.5);
        assert_eq!(r.commands_since(mark), vec![PacketKind::AtomicAction]);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert!(!r.state.easing_down());
        stays_stopped(&mut r, mark);
    }

    /// DUMP with Easy stop on, then stepping off mid-ramp: the Stop comes
    /// 3 s after the last step instead of at the ramp's end, and with no
    /// card, since the user asked for the stop.
    #[test]
    fn stepping_off_during_an_easy_stop_cuts_the_ramp_short() {
        let mut r = deadman_walk();
        r.state.easy_stop_enabled = true;
        r.press(DeckAction::Stop);
        r.run(2.0);
        assert!(r.state.easing_down());
        let mark = r.mark();
        r.deck.set_walker(false, r.t);
        r.run(4.5);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert!(!r.state.easing_down());
        assert!(deadman_card(&r).is_none());
        r.run(10.0);
        assert!(r.deck.belt_still());
    }

    /// Silence: the frames stop arriving while the link reads as up. 3 s
    /// with no frame showing a step fires the stop the same way, well before
    /// the silent link is dropped, and the Stop is repeated once a second.
    #[test]
    fn frames_going_silent_stop_the_belt_too() {
        let mut r = deadman_walk();
        let mark = r.mark();
        r.deck.mute();
        r.run(2.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 0);
        r.run(1.5);
        let stops = r.controls_since(mark, Control::Stop);
        assert!((1..=2).contains(&stops), "{stops}");
        assert_eq!(deadman_card(&r).map(|c| c.stopped), Some(false));
        assert_eq!(r.silent_drops, 0, "long before the link is dropped");
        // No frame says the belt is still, so the Stop goes out again.
        r.run(3.0);
        assert!(r.controls_since(mark, Control::Stop) >= 3);
        assert!(r.deck.belt_still() || r.deck.status_code() == 4);
        // The link is dropped as silent; the reconnect finds the belt still.
        r.run(15.0);
        assert_eq!(r.silent_drops, 1);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(600.0);
        assert!(r.deck.belt_still());
        assert_eq!(
            r.commands_since(mark),
            vec![],
            "only polls after the reconnect"
        );
        assert_eq!(deadman_card(&r).map(|c| c.stopped), Some(true));
    }

    /// The link drops and the walker steps off. The Stop can't reach the
    /// deck, so the belt runs on; the reconnect's first frame shows it
    /// running with the counter where the drop left it, and it is stopped at
    /// once.
    #[test]
    fn a_reconnect_stops_a_belt_left_running_empty_during_the_drop() {
        let mut r = deadman_walk();
        // Off the belt just before the drop, so the last frame has every step.
        r.deck.set_walker(false, r.t);
        r.run(0.4);
        r.drop_link();
        r.run(20.0);
        assert!(r.deck.running_at(3.0), "the belt ran on, unreachable");
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(1.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        assert_eq!(
            deadman_card(&r).map(|c| c.reason),
            Some(crate::footfall_stop::FootfallStopReason::LinkLost)
        );
        stays_stopped(&mut r, mark);
        assert_eq!((r.sessions_started, r.finalised.len()), (1, 1));
    }

    /// The walker took a few more steps after the link dropped, then left:
    /// the counter moved, so the first frame stops nothing, and 3 s later
    /// with no new step the belt is stopped.
    #[test]
    fn a_reconnect_catches_a_walker_who_left_during_the_drop() {
        let mut r = deadman_walk();
        r.drop_link();
        r.run(4.0);
        r.deck.set_walker(false, r.t);
        r.run(16.0);
        assert!(r.deck.running_at(3.0));
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(2.5);
        assert_eq!(r.commands_since(mark), vec![]);
        r.run(1.5);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        stays_stopped(&mut r, mark);
    }

    /// The link drops and the walker keeps walking: the counter moved, so
    /// the reconnect stops nothing, sends nothing, and the walk carries on.
    /// Stepping off afterwards stops the belt as usual.
    #[test]
    fn a_reconnect_leaves_a_walker_who_kept_walking_alone() {
        let mut r = deadman_walk();
        r.drop_link();
        r.run(20.0);
        assert!(r.reconnect());
        let mark = r.mark();
        r.run(30.0);
        assert_eq!(r.commands_since(mark), vec![], "only polls");
        assert!(r.deck.running_at(3.0));
        assert!(deadman_card(&r).is_none());
        assert_eq!((r.sessions_started, r.finalised.len()), (1, 0));
        assert!(r.state.footfall_stop_armed(), "armed again on this link");
        r.deck.set_walker(false, r.t);
        r.run(4.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
    }

    /// A belt nobody ever steps onto is never armed: it runs on (walk-away's
    /// idle timer covers it), on a fresh link and after a pause and RE-JACK
    /// of a walk whose counter is live.
    #[test]
    fn a_belt_nobody_steps_onto_is_left_running() {
        let mut r = Rig::new();
        r.state.footfall_stop_enabled = true;
        r.state.easy_start_enabled = false;
        r.state.set_poll_every(150).unwrap();
        r.deck.set_walker(false, r.t);
        r.run(1.0);
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(3.0);
        r.run(300.0);
        assert!(r.deck.running_at(3.0));
        assert!(!r.state.footfall_stop_armed());
        assert_eq!(r.controls_since(0, Control::Stop), 0);

        let mut r = deadman_walk();
        r.press(DeckAction::Pause);
        r.run(8.0);
        assert!(r.deck.belt_still());
        assert!(!r.state.footfall_stop_armed(), "a pause disarms");
        r.deck.set_walker(false, r.t);
        r.press(DeckAction::Start);
        r.run(300.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(!r.state.footfall_stop_armed());
        assert_eq!(r.controls_since(0, Control::Stop), 0);
    }

    /// A resume arms again at the walker's first step: pause, RE-JACK, walk
    /// on, and stepping off stops the belt.
    #[test]
    fn a_resume_arms_again_at_the_first_step() {
        let mut r = deadman_walk();
        r.press(DeckAction::Pause);
        r.run(8.0);
        assert!(!r.state.footfall_stop_armed());
        r.press(DeckAction::Start);
        r.run(15.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(r.state.footfall_stop_armed());
        assert_eq!(r.controls_since(0, Control::Stop), 0);
        let mark = r.mark();
        r.deck.set_walker(false, r.t);
        r.run(4.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        stays_stopped(&mut r, mark);

        // A start at the treadmill's own buttons arms it the same way.
        let mut r = deadman_walk();
        r.deck.press_pause(r.t);
        r.run(8.0);
        r.deck.press_start(r.t);
        r.run(15.0);
        assert!(r.state.footfall_stop_armed());
        let mark = r.mark();
        r.deck.set_walker(false, r.t);
        r.run(4.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
    }

    /// Easy start's slow first seconds never fire it: the walker's steps on
    /// the slow belt come closer together than 3 s.
    #[test]
    fn an_easy_start_ramp_never_fires_the_footfall_stop() {
        let mut r = deadman_walk();
        r.state.easy_start_enabled = true;
        r.press(DeckAction::Pause);
        r.run(8.0);
        r.press(DeckAction::Start);
        r.run(60.0);
        assert!(r.deck.running_at(3.0), "{} km/h", r.deck.speed_kmh());
        assert!(r.state.footfall_stop_armed());
        assert_eq!(r.controls_since(0, Control::Stop), 0);
    }

    /// GROUND_TRUTH: while the belt mark is timed the user stands on the
    /// rails, so the stop is disarmed for the whole belt-mark run. The
    /// GAIT_SYNC footstep phase has the user walking: its first step arms the
    /// stop again, and stepping off then stops the belt.
    #[test]
    fn a_belt_mark_run_is_disarmed_and_the_footstep_phase_arms_again() {
        let mut r = deadman_walk();
        r.state.set_test_now(r.t);
        crate::calibration::begin_run(&mut r.state, 3.0).unwrap();
        let mut run = crate::calibration::Run::new(3.0, 300.0);
        // As the worker does before each tick (`calibration::belt_mark_run`).
        r.state.set_belt_mark_run(run.times_belt_mark());
        r.deck.set_walker(false, r.t);
        r.run(20.0);
        for _ in 0..9 {
            run.tap(r.t, r.state.hardware_speed, |_| 70.0);
            r.run(3.6);
            run.sample(r.state.hardware_speed);
        }
        assert_eq!(
            run.view(r.t).phase,
            crate::calibration::CalibrationPhase::Measured
        );
        assert!(r.deck.running_at(3.0), "the belt ran on with nobody on it");
        assert_eq!(r.controls_since(0, Control::Stop), 0);
        assert!(!r.state.footfall_stop_armed());

        run.autosave(&mut r.state).unwrap();
        run.start_steps(&mut r.state).unwrap();
        r.state.set_belt_mark_run(run.times_belt_mark());
        r.run(10.0);
        assert_eq!(
            r.controls_since(0, Control::Stop),
            0,
            "still on the rails: only a new step arms it"
        );
        r.deck.set_walker(true, r.t);
        r.run(5.0);
        assert!(r.state.footfall_stop_armed());
        let mark = r.mark();
        r.deck.set_walker(false, r.t);
        r.run(4.0);
        assert_eq!(r.controls_since(mark, Control::Stop), 1);
        stays_stopped(&mut r, mark);
    }

    /// DECK_SWEEP: the user stands on the rails while the deck is
    /// asked every speed (or incline level), so the stop is disarmed for the
    /// sweep, and after it only a new step arms it.
    #[test]
    fn a_deck_sweep_is_disarmed() {
        for incline in [false, true] {
            let mut r = deadman_walk();
            r.state.max_speed = 3.5;
            r.state.max_incline = 15;
            if incline {
                r.state.profile_sweep_incline_start().unwrap();
            } else {
                r.state.profile_sweep_start().unwrap();
            }
            r.deck.set_walker(false, r.t);
            r.run(10.0);
            assert!(r.state.profile_sweep.is_some());
            assert!(!r.state.footfall_stop_armed());
            r.run(240.0);
            assert!(r.state.profile_sweep.is_none(), "the sweep finished");
            r.run(30.0);
            assert_eq!(r.controls_since(0, Control::Stop), 0, "incline {incline}");
            assert!(!r.deck.belt_still());

            r.deck.set_walker(true, r.t);
            r.run(5.0);
            assert!(r.state.footfall_stop_armed());
            let mark = r.mark();
            r.deck.set_walker(false, r.t);
            r.run(4.0);
            assert_eq!(r.controls_since(mark, Control::Stop), 1);
        }
    }

    /// Switched off in System, an empty belt is left running, as before.
    #[test]
    fn switched_off_an_empty_belt_runs_on() {
        let mut r = deadman_walk();
        r.state.footfall_stop_enabled = false;
        r.deck.set_walker(false, r.t);
        r.run(120.0);
        assert!(r.deck.running_at(3.0));
        assert_eq!(r.controls_since(0, Control::Stop), 0);
        assert!(deadman_card(&r).is_none());
    }

    // ---- MARK_STOP: the walk's distance mark (mark_stop.rs, #585) ----

    /// `secs` seconds of the rig with MARK_STOP's once-a-second tick, as the
    /// desk loop runs it.
    fn run_with_mark(r: &mut Rig, mark: &mut crate::snapshot::mark_stop::MarkStop, secs: u32) {
        for _ in 0..secs {
            r.run(1.0);
            r.state.set_test_now(r.t);
            crate::snapshot::mark_stop::tick_on(&mut r.state, mark);
        }
    }

    /// A manual walk at 5 km/h with a 0.5 km mark: one Stop at the mark, the
    /// walk saved once, the mark gone with it, and nothing that moves the
    /// belt afterwards.
    #[test]
    fn mark_stop_ends_the_walk_once_at_its_distance() {
        let mut r = Rig::new();
        r.run(1.0);
        let mut mark = crate::snapshot::mark_stop::MarkStop::default();
        // Set with the belt still: nothing goes out.
        let before = r.mark();
        mark.raise(0.0).unwrap();
        run_with_mark(&mut r, &mut mark, 3);
        assert!(
            r.commands_since(before).is_empty(),
            "{:?}",
            r.commands_since(before)
        );
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(5.0);
        // 0.5 km at 5 km/h is 6 minutes; the ramp up takes a little longer.
        run_with_mark(&mut r, &mut mark, 5 * 60);
        assert_eq!(r.controls_since(0, Control::Stop), 0, "not there yet");
        let at = r.mark();
        run_with_mark(&mut r, &mut mark, 3 * 60);
        assert_eq!(r.controls_since(at, Control::Stop), 1);
        assert!(r.deck.belt_still());
        assert_eq!(r.finalised.len(), 1, "saved once");
        assert_eq!(mark.km(), None, "cleared with its walk");
        assert!(!moves_belt(&r.commands_since(at)));
        let km = r.state.session.distance_meters / 1000.0;
        assert!((0.5..0.52).contains(&km), "{km} km");
    }

    /// A mark reached mid-program ends the program and the walk as DUMP does.
    #[test]
    fn mark_stop_ends_a_running_program() {
        let mut r = Rig::new();
        r.run(1.0);
        let mut mark = crate::snapshot::mark_stop::MarkStop::default();
        mark.raise(0.0).unwrap();
        r.run_program(POST_MEAL);
        run_with_mark(&mut r, &mut mark, 3 * 60);
        assert!(r.state.active_program().is_some());
        let at = r.mark();
        run_with_mark(&mut r, &mut mark, 6 * 60);
        assert_eq!(r.controls_since(at, Control::Stop), 1);
        assert!(r.state.active_program().is_none());
        assert!(r.deck.belt_still());
        assert_eq!(r.finalised.len(), 1);
        assert_eq!(mark.km(), None);
    }

    /// STASIS: a paused belt's distance holds, so the mark waits; RE-JACK
    /// carries on to it.
    #[test]
    fn mark_stop_waits_through_a_pause() {
        let mut r = Rig::new();
        r.run(1.0);
        let mut mark = crate::snapshot::mark_stop::MarkStop::default();
        mark.raise(0.0).unwrap();
        r.press(DeckAction::Start);
        r.run(5.0);
        r.set_speed(5.0);
        run_with_mark(&mut r, &mut mark, 4 * 60);
        r.press(DeckAction::Pause);
        let at = r.mark();
        run_with_mark(&mut r, &mut mark, 10 * 60);
        assert_eq!(r.controls_since(at, Control::Stop), 0);
        assert_eq!(mark.km(), Some(0.5));
        r.press(DeckAction::Start);
        run_with_mark(&mut r, &mut mark, 4 * 60);
        assert_eq!(r.controls_since(at, Control::Stop), 1);
        assert!(r.deck.belt_still());
        assert_eq!(mark.km(), None);
    }
}

//! DEADMAN_SWITCH, the footfall safety stop (#468; System -> Treadmill, on by
//! default): the belt stops soon after the walker steps off, from the deck's
//! footfall sensor (`footfall.rs`).
//!
//! - **Armed** at the first new real step seen while the belt runs (status 3)
//!   after each start or resume (Engage, GO, RE-JACK, the treadmill's own
//!   buttons or remote), on a deck whose counter is live on this connection
//!   (`FootfallTracker::live`). Any frame that is not Running disarms, so a
//!   belt nobody steps onto is never armed (walk-away's idle timer covers it),
//!   and a deck without a live counter never arms.
//! - **Fires** when the belt runs, the stop is armed and [`STEP_SILENCE`]
//!   passes with no new real step. The clock is the arrival of the frame that
//!   showed the newest step (`FootfallTracker::last_step_seen_at`) and it is
//!   checked on every engine tick (`track_footfall_stop`), so silence counts:
//!   frames that stop arriving fire it as frames with a flat counter do. A
//!   counter reset is not a step.
//! - **Action**: `OrchestratorState::safety_stop`, the deck's Stop at once.
//!   Never eased by Easy stop, any program ends as END ends it, every intent
//!   clears and nothing restarts the belt. The stop repeats like any stop in
//!   flight (`engine::STOP_REISSUE_INTERVAL`), and the walk is saved by the
//!   usual session end once the deck reports the belt still.
//! - **Ignored** (#480): a deck still reporting the belt running
//!   `engine::STOP_TIMEOUT` after the stop keeps getting the Stop once a
//!   second for as long as it runs (a safety stop has no time limit), and the
//!   card turns from STOPPING to say the treadmill has not stopped and to stop
//!   the belt at the treadmill. The deck reporting the belt still turns it to
//!   BELT STOPPED as for any stop.
//! - **Link lost**: the Stop can't reach the deck. If the stop was armed (or
//!   had fired without the deck confirming) when the link went, the first
//!   frame of the next connection decides: a belt still running whose counter
//!   reads what it read at the drop is stopped at once. A counter that moved
//!   means the walker was on the belt for at least part of the drop: the stop
//!   stays armed and the 3 s count from that frame, so a walker who left
//!   during the drop is still caught.
//! - **Disarmed** while a GROUND_TRUTH belt-mark run is open (the user may
//!   stand on the rails to tap the mark; `calibration::belt_mark_run`, armed
//!   again by the first step of the GAIT_SYNC footstep phase) and during
//!   LABS // DECK_SWEEP speed and incline sweeps.
//! - **The deck's own step-target stop** is an ordinary stop: the deck leaves
//!   Running by itself, which disarms.
//!
//! It only ever stops the belt. Nothing here starts, resumes or speeds it up;
//! the tests here and the scenarios in `sim.rs` pin that.
//!
//! The HUD card (`snapshot.footfall_stop.card`, picked by `card_queue`) stays
//! until OK, or until the belt runs again after it was seen still.

use crate::engine::OrchestratorState;
use crate::footfall::Footfalls;
use crate::protocol::{MachineStatus, Telemetry};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// The settings key of the switch.
const KEY_ENABLED: &str = "footfall_stop";

/// No new step for this long on an armed, running belt stops it. From the
/// traffic recordings of the Jogwell Ares 11 Elite (2026-11-15 to 2026-11-28,
/// five recordings, about 3,500 steps at 0.6 to 2.5 km/h on the deck, polled
/// every 50 to 780 ms), measured between the arrivals of frames that showed a
/// new step: the longest gap while walking was 2.4 s (2.3 s in the first
/// seconds after a start at 0.7 km/h) and none was over 3 s. An empty belt
/// kept the counter flat for 26 to 88 s while frames kept arriving. 3 s is
/// the shortest whole second above every walking gap.
pub(crate) const STEP_SILENCE: Duration = Duration::from_secs(3);

/// Why the stop fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum FootfallStopReason {
    /// [`STEP_SILENCE`] with no new step on the running belt.
    NoSteps,
    /// The link dropped mid-walk and the belt was found still running with
    /// its counter where it was at the drop.
    LinkLost,
}

/// The HUD card after the stop fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct FootfallStopCard {
    pub reason: FootfallStopReason,
    /// The deck has reported the belt out of Running since the stop. False
    /// while the Stop is still on its way (or can't reach a silent deck).
    pub stopped: bool,
    /// The deck still reported the belt running `engine::STOP_TIMEOUT` after
    /// the stop: it is ignoring the Stop, which keeps going out. The user is
    /// asked to stop the belt at the treadmill. Only while not `stopped`.
    pub ignored: bool,
}

/// The switch, the sensor and the card as the windows see them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct FootfallStopSnapshot {
    /// The switch (System -> Treadmill), on unless switched off.
    pub enabled: bool,
    /// The connected deck's step counter is live, so the stop can arm.
    pub live: bool,
    /// Armed right now: the next [`STEP_SILENCE`] without a step stops the belt.
    pub armed: bool,
    /// [`STEP_SILENCE`] in whole seconds, for the card and the setting.
    pub silence_s: u32,
    /// The card to show, once the stop fired, until OK or the next walk.
    pub card: Option<FootfallStopCard>,
}

/// Armed (or fired and unconfirmed) when the link went down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LinkLost {
    /// The deck's counter in the last frame before the drop.
    count: u16,
    /// The stop had fired and the deck had not yet left Running.
    fired: bool,
}

/// The stop's state on the engine.
#[derive(Debug, Clone, Default)]
pub struct FootfallStop {
    /// A real step was seen on the running belt since its last start or
    /// resume, on a live counter.
    armed: bool,
    /// The silence counts from here when it is later than the newest step's
    /// frame: the first frame of a reconnect whose counter had moved.
    silence_from: Option<Instant>,
    /// The stop fired and the deck has not yet been seen out of Running.
    unconfirmed: bool,
    /// Set by `reset_connection`, read by the next connection's first frame.
    link_lost: Option<LinkLost>,
    card: Option<FootfallStopCard>,
    /// A GROUND_TRUTH belt-mark run is open (`calibration::belt_mark_run`);
    /// the worker sets it before each engine tick.
    belt_mark_run: bool,
    /// The stop fired since the worker last asked (`take_footfall_stop_fired`).
    just_fired: bool,
}

/// Load the saved switch at startup (on when never set).
pub async fn init(app: &tauri::AppHandle) {
    let app_c = app.clone();
    let on = crate::util::blocking(move || {
        Ok::<_, String>(crate::persistence::parse_setting::<bool>(
            crate::persistence::read_setting(&app_c, KEY_ENABLED).as_deref(),
        ))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or(true);
    crate::bluetooth::ORCHESTRATOR
        .lock()
        .await
        .footfall_stop_enabled = on;
}

/// The switch (System -> Treadmill), saved. Off disarms at the next tick.
pub async fn set_enabled(app: &tauri::AppHandle, on: bool) -> Result<(), String> {
    let app_c = app.clone();
    crate::util::blocking(move || {
        crate::persistence::write_setting(&app_c, KEY_ENABLED, if on { "true" } else { "false" })
    })
    .await?;
    crate::bluetooth::ORCHESTRATOR
        .lock()
        .await
        .footfall_stop_enabled = on;
    log::info!("Footfall stop {}", if on { "on" } else { "off" });
    Ok(())
}

impl OrchestratorState {
    /// The stop may not arm or fire now: switched off, a GROUND_TRUTH
    /// belt-mark run, or a DECK_SWEEP.
    fn footfall_stop_held(&self) -> bool {
        !self.footfall_stop_enabled
            || self.footfall_stop.belt_mark_run
            || self.profile_sweep.is_some()
    }

    /// A GROUND_TRUTH belt-mark run is open (or not): the worker says so
    /// before each engine tick.
    pub(crate) fn set_belt_mark_run(&mut self, open: bool) {
        self.footfall_stop.belt_mark_run = open;
    }

    /// One status frame, after the tracker took it (`take_footfalls`): the
    /// reconnect check, disarming on a belt that is not running, and arming
    /// on a new real step.
    pub(crate) fn footfall_stop_frame(&mut self, t: &Telemetry, found: &Footfalls) {
        if !t.status_known {
            // An unknown status byte says nothing about the belt.
            return;
        }
        let running = t.status == MachineStatus::Running;
        if let Some(lost) = self.footfall_stop.link_lost.take() {
            self.footfall_stop_after_reconnect(lost, t.steps, running, found.at);
        }
        if !running {
            let stop = &mut self.footfall_stop;
            stop.armed = false;
            stop.silence_from = None;
            stop.unconfirmed = false;
            if let Some(card) = stop.card.as_mut() {
                card.stopped = true;
                card.ignored = false;
            }
            return;
        }
        // Running again after the stop was seen through: a new walk, begun by
        // the user. The card has nothing left to say.
        if self.footfall_stop.card.is_some_and(|c| c.stopped) {
            self.footfall_stop.card = None;
        }
        if self.footfall_stop_held() {
            self.footfall_stop.armed = false;
            return;
        }
        if found.steps > 0 && self.footfall.live() && !self.footfall_stop.armed {
            self.footfall_stop.armed = true;
            log::info!("Footfall stop armed: a step on the running belt");
        }
    }

    /// The first frame of a connection that followed a drop with the stop
    /// armed. A belt still running with the counter where the drop left it
    /// ran empty: stop it at once. A counter that moved is the walker, on
    /// the belt for at least part of the drop: armed, the 3 s from now.
    fn footfall_stop_after_reconnect(
        &mut self,
        lost: LinkLost,
        count: u16,
        running: bool,
        now: Instant,
    ) {
        if !running || self.footfall_stop_held() {
            return;
        }
        if count != lost.count {
            log::info!(
                "Footfall stop: the counter moved while the link was down ({} to {count}); armed, 3 s from now",
                lost.count
            );
            // A stop that never reached the deck, on a belt the walker was on.
            self.footfall_stop.card = None;
            self.footfall_stop.armed = true;
            self.footfall_stop.silence_from = Some(now);
            return;
        }
        let silent = self
            .footfall
            .last_step_seen_at()
            .is_none_or(|seen| now.saturating_duration_since(seen) >= STEP_SILENCE);
        if lost.fired || silent {
            self.fire_footfall_stop(FootfallStopReason::LinkLost, now);
        } else {
            // A drop shorter than the silence: the clock carries on.
            self.footfall_stop.armed = true;
        }
    }

    /// Once per engine tick: fire when the armed, running belt has shown no
    /// new step for [`STEP_SILENCE`].
    pub(crate) fn track_footfall_stop(&mut self, now: Instant) {
        if !self.footfall_stop.armed {
            return;
        }
        if self.footfall_stop_held() {
            self.footfall_stop.armed = false;
            log::info!("Footfall stop disarmed: switched off, a belt-mark run or DECK_SWEEP");
            return;
        }
        if self.last_status != MachineStatus::Running
            || self.awaiting_first_packet
            || self.stop_requested
        {
            return;
        }
        let Some(seen) = self
            .footfall
            .last_step_seen_at()
            .max(self.footfall_stop.silence_from)
        else {
            return;
        };
        if now.saturating_duration_since(seen) >= STEP_SILENCE {
            self.fire_footfall_stop(FootfallStopReason::NoSteps, now);
        }
    }

    fn fire_footfall_stop(&mut self, reason: FootfallStopReason, now: Instant) {
        // STOP was already pressed and the belt was easing down: the stop
        // only comes sooner, so no card.
        let user_stopping = self.easing_down();
        log::warn!(
            "Footfall stop: {} on the running belt (counter {:?}); stopping{}",
            match reason {
                FootfallStopReason::NoSteps => "no step for 3 s",
                FootfallStopReason::LinkLost => "no step since the link dropped",
            },
            self.footfall.count(),
            if user_stopping {
                " (easy stop cut short)"
            } else {
                ""
            }
        );
        let stop = &mut self.footfall_stop;
        stop.armed = false;
        stop.unconfirmed = true;
        stop.just_fired = true;
        if !user_stopping {
            // A stop fired again on a reconnect after the deck had ignored
            // it: the card keeps saying so.
            let ignored = stop.card.is_some_and(|c| !c.stopped && c.ignored);
            stop.card = Some(FootfallStopCard {
                reason,
                stopped: false,
                ignored,
            });
        }
        self.safety_stop(now);
    }

    /// The link is going (`reset_connection`): remember an armed stop, or one
    /// the deck never confirmed, for the next connection's first frame.
    pub(crate) fn footfall_stop_link_lost(&mut self) {
        let stop = &mut self.footfall_stop;
        let pending = stop.armed || stop.unconfirmed;
        stop.link_lost = match (pending, self.footfall.count()) {
            (true, Some(count)) => Some(LinkLost {
                count,
                fired: stop.unconfirmed,
            }),
            // A drop already waiting for its first frame stays.
            _ => stop.link_lost,
        };
        stop.armed = false;
        stop.unconfirmed = false;
    }

    /// The safety stop in flight passed `engine::STOP_TIMEOUT` with the deck
    /// still reporting the belt running (`drive_stop`): the card says so. The
    /// Stop itself keeps going out; nothing else changes.
    pub(crate) fn footfall_stop_ignored(&mut self) {
        if let Some(card) = self.footfall_stop.card.as_mut() {
            if !card.stopped {
                card.ignored = true;
            }
        }
    }

    /// The user pressed something that drives the belt while the stop was in
    /// flight (`OrchestratorState::user_took_over`): the walk carries on, so
    /// the card goes and a link drop doesn't fire the stop again. The next
    /// step arms DEADMAN_SWITCH as after any start.
    pub(crate) fn footfall_stop_taken_over(&mut self) {
        let stop = &mut self.footfall_stop;
        if stop.card.is_some_and(|c| !c.stopped) {
            stop.card = None;
        }
        stop.unconfirmed = false;
    }

    /// The stop fired since the last call: the worker closes what a STOP
    /// press closes outside the engine (a GROUND_TRUTH run still tapping).
    pub(crate) fn take_footfall_stop_fired(&mut self) -> bool {
        std::mem::take(&mut self.footfall_stop.just_fired)
    }

    /// OK on the card.
    pub(crate) fn footfall_stop_ok(&mut self) {
        self.footfall_stop.card = None;
    }

    #[cfg(test)]
    pub(crate) fn footfall_stop_armed(&self) -> bool {
        self.footfall_stop.armed
    }

    pub(crate) fn footfall_stop_snapshot(&self, connected: bool) -> FootfallStopSnapshot {
        FootfallStopSnapshot {
            enabled: self.footfall_stop_enabled,
            live: connected && self.footfall.live(),
            armed: connected && self.footfall_stop.armed,
            silence_s: STEP_SILENCE.as_secs() as u32,
            card: self.footfall_stop.card,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bluetooth::apply_telemetry;
    use crate::engine::{PacketKind, ProtocolEngine};
    use crate::protocol::{self, Control};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A status frame: `status` byte, 3.0 km/h unless still, `steps` on the
    /// counter.
    fn frame(status: u8, steps: u16) -> Telemetry {
        let speed = if status == 3 { 30 } else { 0 };
        let [lo, hi] = steps.to_le_bytes();
        let bytes =
            protocol::raw_packet(&[0x51, status, speed, 0, 60, 0, 10, 0, 5, 0, lo, hi, 0, 0])
                .unwrap();
        protocol::parse_status(&bytes).unwrap()
    }

    /// The engine and a clock, fed frames and ticked like the worker.
    struct Bench {
        state: OrchestratorState,
        engine: ProtocolEngine,
        t: Instant,
        count: u16,
        sent: Vec<crate::engine::Packet>,
    }

    impl Bench {
        fn new() -> Self {
            let t = Instant::now();
            let mut state = OrchestratorState {
                footfall_stop_enabled: true,
                ..Default::default()
            };
            state.set_test_now(t);
            state.reset_connection();
            Self {
                state,
                engine: ProtocolEngine::new(),
                t,
                count: 100,
                sent: vec![],
            }
        }

        /// One 150 ms poll: a frame with `status`, the counter `add` higher,
        /// then the engine's tick.
        fn poll(&mut self, status: u8, add: u16) {
            self.t += ms(150);
            self.count += add;
            self.state.set_test_now(self.t);
            apply_telemetry(&mut self.state, &frame(status, self.count));
            self.tick();
        }

        /// 150 ms with no frame at all: only the engine's tick.
        fn silent(&mut self) {
            self.t += ms(150);
            self.state.set_test_now(self.t);
            self.tick();
        }

        fn tick(&mut self) {
            if let Some(p) = self.engine.determine_next_packet(&mut self.state, self.t) {
                self.state.note_written(p.kind, self.t);
                self.sent.push(p);
            }
        }

        /// `secs` of walking: a step every 600 ms.
        fn walk(&mut self, secs: f64) {
            for i in 0..(secs / 0.15).round() as u32 {
                self.poll(3, (i % 4 == 0) as u16);
            }
        }

        /// `secs` of the belt running with a flat counter.
        fn empty(&mut self, secs: f64) {
            for _ in 0..(secs / 0.15).round() as u32 {
                self.poll(3, 0);
            }
        }

        fn stops(&self) -> usize {
            self.controls(Control::Stop)
        }

        fn controls(&self, control: Control) -> usize {
            self.sent
                .iter()
                .filter(|p| {
                    p.kind != PacketKind::PollStatus
                        && p.bytes.len() > 2
                        && p.bytes[1] == 0x53
                        && p.bytes[2] == control as u8
                })
                .count()
        }

        fn card(&self) -> Option<FootfallStopCard> {
            self.state.footfall_stop_snapshot(true).card
        }
    }

    #[test]
    fn it_arms_at_the_first_step_on_a_live_counter_and_fires_after_three_silent_seconds() {
        let mut b = Bench::new();
        b.poll(0, 0);
        b.poll(3, 0);
        assert!(!b.state.footfall_stop_armed(), "no step yet");
        // The live rule needs three counting frames on this connection.
        b.poll(3, 1);
        b.poll(3, 0);
        b.poll(3, 1);
        assert!(
            !b.state.footfall_stop_armed(),
            "the counter is not live yet"
        );
        b.poll(3, 0);
        b.poll(3, 1);
        assert!(b.state.footfall_stop_armed());

        b.walk(20.0);
        assert_eq!(b.stops(), 0, "walking never fires it");
        // The last step of `walk` came up to 450 ms before its end.
        b.empty(2.4);
        assert_eq!(b.stops(), 0, "under 3 s since the last step");
        assert!(b.card().is_none());
        b.empty(0.75);
        assert_eq!(b.stops(), 1);
        assert_eq!(
            b.card(),
            Some(FootfallStopCard {
                reason: FootfallStopReason::NoSteps,
                stopped: false,
                ignored: false,
            })
        );
        assert!(b.state.stop_requested && b.state.hold_auto_start);
        assert!(b.state.manual_intent.is_none() && b.state.program.is_none());
    }

    #[test]
    fn the_stop_repeats_until_the_deck_reports_the_belt_still() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        b.empty(3.6);
        assert_eq!(b.stops(), 1);
        // The deck keeps reporting Running: the Stop goes out again, once a
        // second (`STOP_REISSUE_INTERVAL`), and never a start.
        b.empty(3.0);
        assert!((3..=4).contains(&b.stops()), "{}", b.stops());
        b.poll(4, 0);
        b.poll(0, 0);
        assert_eq!(b.card().map(|c| c.stopped), Some(true));
        let stops = b.stops();
        for _ in 0..40 {
            b.poll(0, 0);
        }
        assert_eq!(b.stops(), stops, "nothing more once the belt is still");
        assert_eq!(b.controls(Control::Start) + b.controls(Control::Ready), 0);
    }

    /// A deck that ignores the Stop for 30 s, then obeys (#480): the card
    /// says STOPPING until `STOP_TIMEOUT`, then that the treadmill has not
    /// stopped; the Stop keeps going out once a second the whole time; the
    /// deck reporting the belt still turns the card to BELT STOPPED.
    #[test]
    fn a_stop_the_deck_ignores_keeps_going_and_the_card_says_so() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        b.empty(3.6);
        assert_eq!(b.stops(), 1);
        let ignored = |b: &Bench| b.card().map(|c| (c.stopped, c.ignored));
        b.empty(19.0);
        assert_eq!(ignored(&b), Some((false, false)), "STOPPING");
        b.empty(1.5);
        assert_eq!(ignored(&b), Some((false, true)), "past STOP_TIMEOUT");
        assert!(b.state.stop_requested, "never given up");
        // 30 s after the stop, still running: a Stop every second throughout.
        b.empty(9.0);
        assert!((29..=32).contains(&b.stops()), "{}", b.stops());
        assert!(b.state.hold_auto_start);
        // Steps on the running belt again do not end the stop.
        b.walk(3.0);
        assert!(b.state.stop_requested);
        // The deck obeys.
        b.poll(4, 0);
        b.poll(0, 0);
        assert_eq!(ignored(&b), Some((true, false)), "BELT STOPPED");
        assert!(!b.state.stop_requested);
        let stops = b.stops();
        for _ in 0..100 {
            b.poll(0, 0);
        }
        assert_eq!(b.stops(), stops);
        assert_eq!(b.controls(Control::Start) + b.controls(Control::Ready), 0);
    }

    /// The link drops while the deck ignores the Stop; the reconnect finds the
    /// belt running empty and stops it again, and the card still says the
    /// treadmill has not stopped.
    #[test]
    fn an_ignored_stop_stays_ignored_across_a_reconnect() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        b.empty(25.0);
        assert_eq!(b.card().map(|c| c.ignored), Some(true));
        b.state.reset_connection();
        b.engine = ProtocolEngine::new();
        let before = b.stops();
        b.poll(3, 0);
        assert_eq!(b.stops(), before + 1);
        assert_eq!(
            b.card().map(|c| (c.stopped, c.ignored)),
            Some((false, true))
        );
    }

    #[test]
    fn frames_that_stop_arriving_fire_it_too() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        for _ in 0..16 {
            b.silent();
        }
        assert_eq!(b.stops(), 0, "2.4 s of silence");
        for _ in 0..5 {
            b.silent();
        }
        assert_eq!(b.stops(), 1, "silence counts as no steps");
        assert_eq!(b.card().map(|c| c.stopped), Some(false));
    }

    #[test]
    fn a_counter_reset_is_not_a_step() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        b.empty(1.5);
        // The counter falls to 0, then jumps by 40: resets, never steps.
        b.count = 0;
        b.poll(3, 0);
        b.poll(3, 40);
        assert_eq!(b.stops(), 0);
        b.empty(1.5);
        assert_eq!(b.stops(), 1, "the resets did not restart the 3 s");
    }

    #[test]
    fn a_belt_nobody_steps_onto_never_arms() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        // Paused and started again with nobody on it: the earlier walk's
        // arming is gone, and a flat counter never arms.
        for _ in 0..10 {
            b.poll(10, 0);
        }
        assert!(!b.state.footfall_stop_armed());
        b.empty(120.0);
        assert!(!b.state.footfall_stop_armed());
        assert_eq!(b.stops(), 0);
        // The first step after the resume arms it again.
        b.poll(3, 1);
        assert!(b.state.footfall_stop_armed());
        b.empty(3.3);
        assert_eq!(b.stops(), 1);
    }

    #[test]
    fn a_deck_whose_counter_never_counts_never_arms() {
        let mut b = Bench::new();
        b.count = 0;
        b.empty(600.0);
        assert!(!b.state.footfall.live());
        assert!(!b.state.footfall_stop_armed());
        assert_eq!(b.stops(), 0);
    }

    #[test]
    fn switched_off_it_neither_arms_nor_fires() {
        let mut b = Bench::new();
        b.state.footfall_stop_enabled = false;
        b.poll(3, 0);
        b.walk(5.0);
        assert!(!b.state.footfall_stop_armed());
        b.empty(30.0);
        assert_eq!(b.stops(), 0);
        // Switched off while armed: disarmed at the next tick.
        b.state.footfall_stop_enabled = true;
        b.walk(2.0);
        assert!(b.state.footfall_stop_armed());
        b.state.footfall_stop_enabled = false;
        b.empty(30.0);
        assert!(!b.state.footfall_stop_armed());
        assert_eq!(b.stops(), 0);
        // Back on with nobody on the belt: no step, so not armed.
        b.state.footfall_stop_enabled = true;
        b.empty(30.0);
        assert_eq!(b.stops(), 0);
    }

    #[test]
    fn a_belt_mark_run_disarms_and_the_next_step_arms_again() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        b.state.set_belt_mark_run(true);
        // On the rails, tapping the mark.
        b.empty(60.0);
        assert_eq!(b.stops(), 0);
        // A step during the run arms nothing either.
        b.poll(3, 1);
        b.empty(10.0);
        assert_eq!(b.stops(), 0);
        // GAIT_SYNC: the footstep phase is not a belt-mark run.
        b.state.set_belt_mark_run(false);
        b.empty(10.0);
        assert_eq!(b.stops(), 0, "armed only by a new step");
        b.walk(5.0);
        assert!(b.state.footfall_stop_armed());
        b.empty(3.6);
        assert_eq!(b.stops(), 1);
    }

    #[test]
    fn the_decks_own_stop_is_an_ordinary_stop() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        // The deck reaches its step target and stops itself.
        b.poll(4, 0);
        for _ in 0..40 {
            b.poll(0, 0);
        }
        assert_eq!(b.stops(), 0);
        assert!(b.card().is_none());
        assert!(!b.state.footfall_stop_armed());
    }

    #[test]
    fn a_reconnect_stops_a_belt_that_ran_empty_since_the_drop() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        assert!(b.state.footfall_stop_armed());
        // The link drops; 8 s later a new connection.
        b.t += ms(8000);
        b.state.set_test_now(b.t);
        b.state.reset_connection();
        b.engine = ProtocolEngine::new();
        assert!(!b.state.footfall_stop_armed());
        b.poll(3, 0);
        assert_eq!(b.stops(), 1, "stopped on the first frame");
        assert_eq!(
            b.card().map(|c| c.reason),
            Some(FootfallStopReason::LinkLost)
        );
    }

    #[test]
    fn a_reconnect_leaves_a_belt_the_walker_is_still_on() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        b.t += ms(8000);
        b.state.set_test_now(b.t);
        b.state.reset_connection();
        b.engine = ProtocolEngine::new();
        // 13 steps while the link was down: a jump the tracker reads as a
        // reset, and still the walker.
        b.poll(3, 13);
        assert_eq!(b.stops(), 0);
        assert!(b.card().is_none());
        assert!(b.state.footfall_stop_armed(), "still armed");
        b.walk(20.0);
        assert_eq!(b.stops(), 0);
    }

    /// The walker took a few more steps after the link dropped, then left.
    /// The counter moved, so the first frame stops nothing; 3 s later, with
    /// no new step, the belt is stopped.
    #[test]
    fn a_reconnect_catches_a_walker_who_left_during_the_drop() {
        for moved in [2, 13] {
            let mut b = Bench::new();
            b.poll(3, 0);
            b.walk(5.0);
            b.t += ms(8000);
            b.state.set_test_now(b.t);
            b.state.reset_connection();
            b.engine = ProtocolEngine::new();
            b.poll(3, moved);
            assert_eq!(b.stops(), 0);
            b.empty(2.7);
            assert_eq!(b.stops(), 0, "{moved}");
            b.empty(0.3);
            assert_eq!(b.stops(), 1, "{moved}");
            assert_eq!(
                b.card().map(|c| c.reason),
                Some(FootfallStopReason::NoSteps)
            );
        }
    }

    #[test]
    fn a_reconnect_with_the_stop_unarmed_at_the_drop_stops_nothing() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.empty(5.0);
        assert!(!b.state.footfall_stop_armed());
        b.t += ms(8000);
        b.state.set_test_now(b.t);
        b.state.reset_connection();
        b.engine = ProtocolEngine::new();
        b.empty(30.0);
        assert_eq!(b.stops(), 0);
    }

    #[test]
    fn a_short_drop_keeps_the_clock_running() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        // A 1 s drop, the counter unchanged: under 3 s, so armed, not fired.
        b.t += ms(1000);
        b.state.set_test_now(b.t);
        b.state.reset_connection();
        b.engine = ProtocolEngine::new();
        b.poll(3, 0);
        assert_eq!(b.stops(), 0);
        assert!(b.state.footfall_stop_armed());
        b.empty(2.4);
        assert_eq!(b.stops(), 1, "3 s after the last step before the drop");
    }

    #[test]
    fn a_stop_that_never_reached_a_silent_deck_fires_again_on_the_reconnect() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        for _ in 0..30 {
            b.silent();
        }
        assert!(b.stops() >= 1);
        let before = b.stops();
        b.state.reset_connection();
        b.engine = ProtocolEngine::new();
        assert!(!b.state.stop_requested, "void without a link");
        b.poll(3, 0);
        assert_eq!(b.stops(), before + 1);
        assert_eq!(b.card().map(|c| c.stopped), Some(false));
    }

    #[test]
    fn ok_dismisses_the_card_and_a_new_walk_clears_it() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        b.empty(3.6);
        b.poll(0, 0);
        assert!(b.card().is_some());
        b.state.footfall_stop_ok();
        assert!(b.card().is_none());

        // Again, and this time the user starts a new walk with the card up.
        b.state.hold_auto_start = false;
        b.poll(3, 1);
        b.walk(5.0);
        b.empty(3.6);
        b.poll(0, 0);
        assert_eq!(b.card().map(|c| c.stopped), Some(true));
        b.poll(3, 0);
        assert!(b.card().is_none(), "the belt runs again: a new walk");
    }

    /// Whatever the frames, the stop's own packets are Stops. No Start, no
    /// Ready, no target: it never starts the belt or changes its speed.
    #[test]
    fn it_only_ever_sends_a_stop() {
        let mut b = Bench::new();
        b.poll(3, 0);
        b.walk(5.0);
        let before = b.sent.len();
        b.empty(3.6);
        b.poll(4, 0);
        for _ in 0..600 {
            b.poll(0, 0);
        }
        let later: Vec<_> = b.sent[before..]
            .iter()
            .filter(|p| p.kind != PacketKind::PollStatus)
            .collect();
        assert!(!later.is_empty());
        assert!(
            later
                .iter()
                .all(|p| p.bytes[1] == 0x53 && p.bytes[2] == Control::Stop as u8),
            "{later:?}"
        );
        assert!(b.state.hold_auto_start, "and nothing starts it afterwards");
    }
}

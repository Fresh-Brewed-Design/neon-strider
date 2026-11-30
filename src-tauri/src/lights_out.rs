//! Lights out: the treadmill goes dark when the PC's display does.
//!
//! When the display turns off (`platform::display_off`: the power plan's
//! timeout, the lock screen's, a monitor-off tool) while the treadmill is
//! awake, the app sends the normal Stop: on a walk, a manual pause, a program
//! walking or paused by hand (it ends, as END does), or a belt that is already
//! still. A program waiting for GO is ended the same way: nobody is walking,
//! and the deck should sleep. A program that holds the belt still on a timer
//! (its rest, a 0 km/h step) gets nothing (#426); if the rest runs out into a
//! wait for GO while the display is still off, that wait is ended then. The
//! session is saved once.
//!
//! The goal is a deck asleep, screen off (status byte 6), for as long as the
//! display is off. The deck has no known command for standby or power-off,
//! but a Stop to a still deck puts it to sleep within a second
//! (docs/protocol.md). A Stop to a moving or paused belt only stops it, so
//! while the deck is still and awake more Stops go out: 10 s apart for the
//! first three, then one a minute (a write can be lost), until it sleeps or
//! the display comes back on.
//!
//! Nothing is sent to a deck in standby. During a start (the 3-2-1 countdown,
//! when the deck refuses a Stop) it waits for the belt to run, then stops it.
//!
//! Only the first second of the display-off period stops a moving belt.
//! After it, a walk or pause started at the treadmill is left alone, and so
//! is a belt found moving when the link comes up late (the app restarting
//! for an update, a reconnect, the treadmill switched on later). A still
//! deck found on a late link is put to sleep at once, however late. A deck
//! woken at the treadmill, or still again after a walk there, gets a minute
//! to start a walk before it is put back to sleep. The display coming back
//! on never starts anything: the Stop cleared every intent and ended any
//! program, and `hold_auto_start` is set. Off by default.
//!
//! `LightsOut` is the pure decision; `belt` and `apply` read and act on the
//! orchestrator for `desk.rs`, which runs it once a second.
//!
//! This file is declared from `snapshot.rs` (`#[path]`), not `lib.rs`.

use crate::engine::OrchestratorState;
use crate::persistence;
use crate::protocol::MachineStatus;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::AppHandle;

const KEY_ENABLED: &str = "lights_out_enabled";

/// The HUD toast type (`SYS // LIGHTS_OUT`).
pub const TOAST_KIND: &str = "LIGHTS_OUT";
/// The HUD toast when the Stop goes out.
pub const TOAST_STOPPED: &str = "DISPLAY DARK // DECK SHUTDOWN";
/// The HUD toast when the display comes back on after it.
pub const TOAST_BACK: &str = "DISPLAY BACK // BELT HELD STILL";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct LightsOutSnapshot {
    /// Stop the treadmill (ending any program) when the PC's display turns off.
    pub enabled: bool,
}

/// What the deck is doing, as lights out sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Belt {
    /// Walking or paused: a Stop goes out.
    Awake,
    /// Still with its screen on: a Stop puts it to sleep.
    Still,
    /// A start is on its way (requested, or the deck's 3-2-1 countdown, when
    /// it refuses a Stop): wait for it to run, then stop it.
    Starting,
    /// Winding down, or a stop in flight: wait for it to be still.
    Stopping,
    /// In standby, screen off: nothing to send.
    Asleep,
    /// A running program holds the belt still on a timer (a rest, a 0 km/h
    /// step): nothing to send, and the program carries on.
    Held,
}

/// What the desk loop tells the machine each second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Input {
    /// The treadmill link is up and has reported.
    pub connected: bool,
    pub display_off: bool,
    pub belt: Belt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Send the normal Stop (ends the session and any program).
    Stop,
    /// The deck is still and awake after that: send Stop again so it
    /// sleeps. No toast.
    Again,
    /// The display is back on after a Stop: say what happened. Touches
    /// nothing.
    Back,
}

/// Seconds a still, awake deck waits for the next Stop after one went out.
/// A Stop to a still deck put it to sleep within a second (log, 2026-11-29
/// 05:56); one to a paused belt only stopped it (18:32).
const AGAIN_AFTER_S: u32 = 10;
/// Stops that go out `AGAIN_AFTER_S` apart; after them, one every
/// `RETRY_EVERY_S` for as long as the display is off and the deck awake (a
/// lost write: Bluetooth writes timed out before a lost Stop, 2026-11-28).
const QUICK_STOPS: u32 = 3;
const RETRY_EVERY_S: u32 = 60;
/// Seconds a deck woken at the treadmill (it was asleep) may sit still and
/// awake before it is put back to sleep: time to press start there.
const WOKEN_AFTER_S: u32 = 60;

/// One display-off period.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Off {
    /// Its first second has passed: from then on a belt that moves was
    /// started at the treadmill (or found moving on a late link), and is
    /// left alone.
    started: bool,
    /// It began during a start: stop the belt once it runs.
    armed: bool,
    /// A Stop went out this period (for the toasts).
    acted: bool,
    /// Stops since the deck was last seen asleep.
    stops: u32,
    /// A Stop went out and the belt has not been seen still since.
    landing: bool,
    /// Seconds towards the next Stop.
    wait_s: u32,
    /// The deck was seen asleep: a still deck now was woken at the treadmill.
    woken: bool,
}

impl Off {
    fn stop(&mut self, landing: bool) -> Option<Effect> {
        let effect = if self.acted {
            Effect::Again
        } else {
            Effect::Stop
        };
        self.acted = true;
        self.stops += 1;
        self.wait_s = 0;
        self.landing = landing;
        Some(effect)
    }

    /// Seconds a still, awake deck waits for its next Stop.
    fn still_wait(&self) -> u32 {
        match self.stops {
            0 if self.woken => WOKEN_AFTER_S,
            // Found still (a late link, a stop that just finished): at once.
            0 => 1,
            n if n < QUICK_STOPS => AGAIN_AFTER_S,
            _ => RETRY_EVERY_S,
        }
    }
}

#[derive(Debug, Default)]
pub struct LightsOut {
    off: Option<Off>,
}

impl LightsOut {
    /// Advance one second. Returns what to do, if anything. Never starts or
    /// resumes the belt.
    pub fn tick(&mut self, enabled: bool, input: &Input) -> Option<Effect> {
        if !input.display_off {
            let acted = self.off.take().is_some_and(|o| o.acted);
            return acted.then_some(Effect::Back);
        }
        let o = self.off.get_or_insert_with(Off::default);
        if !enabled || !input.connected {
            o.started = true;
            o.armed = false;
            o.landing = false;
            o.wait_s = 0;
            return None;
        }
        let first = !o.started;
        o.started = true;
        match input.belt {
            Belt::Asleep => {
                o.woken = true;
                o.stops = 0;
                o.landing = false;
                o.wait_s = 0;
                None
            }
            Belt::Held => {
                o.landing = false;
                o.wait_s = 0;
                None
            }
            Belt::Stopping => {
                o.landing = false;
                o.wait_s = 0;
                None
            }
            Belt::Starting => {
                o.armed |= first;
                o.wait_s = 0;
                None
            }
            Belt::Awake if first || o.armed => {
                o.armed = false;
                o.stop(true)
            }
            // A Stop that never landed: the belt walks on as before.
            Belt::Awake if o.landing => {
                o.wait_s += 1;
                if o.wait_s >= AGAIN_AFTER_S {
                    o.stop(true)
                } else {
                    None
                }
            }
            // Walking or paused at the treadmill: left alone. Still again
            // afterwards, it gets the woken deck's minute.
            Belt::Awake => {
                o.stops = 0;
                o.woken = true;
                o.wait_s = 0;
                None
            }
            Belt::Still => {
                o.landing = false;
                o.armed = false;
                o.wait_s += 1;
                if first || o.wait_s >= o.still_wait() {
                    o.stop(false)
                } else {
                    None
                }
            }
        }
    }
}

/// What the deck is doing on the orchestrator.
pub fn belt(state: &OrchestratorState) -> Belt {
    if state.deck_standby {
        return Belt::Asleep;
    }
    if state.stop_requested || state.last_status == MachineStatus::Stopping {
        return Belt::Stopping;
    }
    if program_holds_belt_still(state) {
        return Belt::Held;
    }
    let starting = state.last_status == MachineStatus::Starting
        || (state.last_status == MachineStatus::Stopped && state.start_requested_at.is_some());
    if starting {
        Belt::Starting
    } else if state.last_status == MachineStatus::Stopped || program_waits_for_go(state) {
        Belt::Still
    } else {
        Belt::Awake
    }
}

/// A running program holds a still belt by itself, on a timer: resting on
/// it, or on a 0 km/h step. A program paused by hand or waiting for GO is not
/// holding it.
fn program_holds_belt_still(state: &OrchestratorState) -> bool {
    let Some(run) = state.program.as_ref() else {
        return false;
    };
    let still = !state.last_status.is_moving();
    let holds = match run.phase {
        crate::programs::ProgramPhase::Resting => true,
        crate::programs::ProgramPhase::Walking => {
            run.wait.is_none() && run.on_hold_step() && !run.paused
        }
    };
    still && holds
}

/// A program waits for GO on a still belt (paused or stopped). Nobody is
/// walking: lights out ends it and puts the deck to sleep, as for a still
/// deck.
fn program_waits_for_go(state: &OrchestratorState) -> bool {
    state.program.as_ref().is_some_and(|run| run.wait.is_some()) && !state.last_status.is_moving()
}

/// The HUD toast for an effect: none for the follow-up Stops.
pub fn toast(effect: Effect) -> Option<&'static str> {
    match effect {
        Effect::Stop => Some(TOAST_STOPPED),
        Effect::Again => None,
        Effect::Back => Some(TOAST_BACK),
    }
}

/// Do the Stop on the orchestrator. `Back` touches nothing.
pub fn apply(state: &mut OrchestratorState, effect: Effect) {
    match effect {
        Effect::Stop => {
            let program = state.program.as_ref().map(|r| r.program.id);
            match (state.last_status, program) {
                (MachineStatus::Stopped, Some(id)) => log::info!(
                    "Lights out: the display is off; ending program {} (waiting for GO)                      and sending Stop to the still deck so it can sleep",
                    id
                ),
                (MachineStatus::Stopped, None) => log::info!(
                    "Lights out: the display turned off; sending Stop to the still deck \
                     so it can sleep (it may refuse it)"
                ),
                (_, Some(id)) => log::info!(
                    "Lights out: the display turned off; stopping the belt and ending program {}",
                    id
                ),
                (status, None) => log::info!(
                    "Lights out: the display turned off; stopping the belt ({:?})",
                    status
                ),
            }
            // As END: stops the deck, ends any program, clears every intent.
            // At once, never eased (easy stop is for the STOP press only).
            // And no automatic start or resume when the display wakes.
            let now = state.now();
            state.safety_stop(now);
        }
        Effect::Again => {
            log::info!("Lights out: the deck is still awake; sending Stop again so it sleeps");
            let now = state.now();
            state.safety_stop(now);
        }
        Effect::Back => log::info!("Lights out: the display is back on; the belt stays still"),
    }
}

// ---------------------------------------------------------------------------
// Settings and shared state
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Runtime {
    pub enabled: bool,
    pub machine: LightsOut,
}

static STATE: Mutex<Option<Runtime>> = Mutex::new(None);

/// Run `f` on the shared setting and machine.
pub fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Runtime::default))
}

/// The stored value; anything unreadable is off.
pub fn enabled_from_raw(raw: Option<&str>) -> bool {
    persistence::parse_setting(raw).unwrap_or(false)
}

/// Load the setting. Blocking; call once after the DB is initialised.
pub fn init(app: &AppHandle) {
    let enabled = enabled_from_raw(persistence::read_setting(app, KEY_ENABLED).as_deref());
    with(|rt| rt.enabled = enabled);
}

/// Blocking (SQLite).
pub fn set_enabled(app: &AppHandle, enabled: bool) -> Result<(), String> {
    persistence::write_setting(app, KEY_ENABLED, &enabled.to_string())?;
    with(|rt| rt.enabled = enabled);
    log::info!("Lights out {}", if enabled { "on" } else { "off" });
    Ok(())
}

/// For the snapshot. No I/O.
pub fn snapshot() -> LightsOutSnapshot {
    with(|rt| LightsOutSnapshot {
        enabled: rt.enabled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(display_off: bool, belt: Belt) -> Input {
        Input {
            connected: true,
            display_off,
            belt,
        }
    }

    /// Display on for a while, then off: what the first off second does.
    fn off_with(enabled: bool, belt: Belt) -> Option<Effect> {
        let mut m = LightsOut::default();
        for _ in 0..5 {
            assert_eq!(m.tick(enabled, &input(false, belt)), None);
        }
        m.tick(enabled, &input(true, belt))
    }

    #[test]
    fn display_off_stops_an_awake_deck() {
        assert_eq!(off_with(true, Belt::Awake), Some(Effect::Stop));
    }

    #[test]
    fn a_deck_asleep_or_stopping_gets_nothing() {
        assert_eq!(off_with(true, Belt::Asleep), None);
    }

    #[test]
    fn a_belt_a_program_holds_still_gets_nothing() {
        assert_eq!(off_with(true, Belt::Held), None);
    }

    #[test]
    fn off_by_default_and_does_nothing_when_off() {
        assert!(!Runtime::default().enabled);
        assert!(!enabled_from_raw(None));
        assert!(!enabled_from_raw(Some("junk")));
        assert!(enabled_from_raw(Some("true")));
        for belt in [Belt::Awake, Belt::Starting] {
            assert_eq!(off_with(false, belt), None, "{belt:?}");
        }
    }

    #[test]
    fn offline_does_nothing() {
        let mut m = LightsOut::default();
        let offline = Input {
            connected: false,
            ..input(true, Belt::Awake)
        };
        assert_eq!(m.tick(true, &offline), None);
    }

    /// Ticks with the display off and the belt as `belt`; the effects, by
    /// the second they came on.
    fn run(m: &mut LightsOut, secs: u32, belt: Belt) -> Vec<(u32, Effect)> {
        (0..secs)
            .filter_map(|s| m.tick(true, &input(true, belt)).map(|e| (s, e)))
            .collect()
    }

    #[test]
    fn a_stopped_walk_gets_the_stop_that_sleeps_it() {
        let mut m = LightsOut::default();
        assert_eq!(m.tick(true, &input(true, Belt::Awake)), Some(Effect::Stop));
        assert_eq!(run(&mut m, 3, Belt::Stopping), vec![]);
        // Still and awake 10 s on (past the deck's workout-ended byte): the
        // Stop that puts it to sleep.
        assert_eq!(run(&mut m, 10, Belt::Still), vec![(9, Effect::Again)]);
        assert_eq!(run(&mut m, 1, Belt::Stopping), vec![]);
        assert_eq!(run(&mut m, 600, Belt::Asleep), vec![]);
        assert_eq!(
            m.tick(true, &input(false, Belt::Asleep)),
            Some(Effect::Back)
        );
    }

    #[test]
    fn a_deck_that_stays_awake_gets_a_stop_until_it_sleeps() {
        let mut m = LightsOut::default();
        assert_eq!(m.tick(true, &input(true, Belt::Still)), Some(Effect::Stop));
        // A lost write or a refusal: two more 10 s apart, then one a minute.
        let fx = run(&mut m, 200, Belt::Still);
        let at: Vec<u32> = fx.iter().map(|(s, _)| *s).collect();
        assert_eq!(at, vec![9, 19, 79, 139, 199]);
        assert!(fx.iter().all(|(_, e)| *e == Effect::Again), "no toast");
        assert_eq!(run(&mut m, 600, Belt::Asleep), vec![]);
    }

    #[test]
    fn a_stop_that_never_landed_goes_out_again() {
        let mut m = LightsOut::default();
        assert_eq!(m.tick(true, &input(true, Belt::Awake)), Some(Effect::Stop));
        assert_eq!(
            run(&mut m, 20, Belt::Awake),
            vec![(9, Effect::Again), (19, Effect::Again)]
        );
    }

    #[test]
    fn a_walk_started_at_the_treadmill_after_the_stop_is_left_alone() {
        let mut m = LightsOut::default();
        assert_eq!(m.tick(true, &input(true, Belt::Awake)), Some(Effect::Stop));
        assert_eq!(run(&mut m, 3, Belt::Stopping), vec![]);
        for belt in [Belt::Starting, Belt::Awake] {
            assert_eq!(run(&mut m, 600, belt), vec![], "{belt:?}");
        }
        // Still again afterwards: back to sleep.
        assert_eq!(run(&mut m, 60, Belt::Still), vec![(59, Effect::Again)]);
    }

    #[test]
    fn a_belt_stopping_as_the_display_goes_off_is_put_to_sleep() {
        let mut m = LightsOut::default();
        assert_eq!(run(&mut m, 5, Belt::Stopping), vec![]);
        assert_eq!(run(&mut m, 5, Belt::Still), vec![(0, Effect::Stop)]);
    }

    /// The display goes off with no link (the app restarting for an update,
    /// a reconnect, the treadmill switched on later), then the link comes up
    /// `after` seconds later.
    fn late_link(after: u32, belt: Belt) -> Vec<(u32, Effect)> {
        let mut m = LightsOut::default();
        let offline = Input {
            connected: false,
            ..input(true, belt)
        };
        for _ in 0..after {
            assert_eq!(m.tick(true, &offline), None);
        }
        // Under 10 s: the follow-up Stops are tested above.
        run(&mut m, 5, belt)
    }

    #[test]
    fn a_late_link_puts_a_still_deck_to_sleep_however_late() {
        for after in [1, 170, 8 * 3600] {
            assert_eq!(late_link(after, Belt::Still), vec![(0, Effect::Stop)]);
        }
    }

    #[test]
    fn a_late_link_leaves_a_moving_or_sleeping_deck_alone() {
        for belt in [Belt::Awake, Belt::Starting, Belt::Asleep, Belt::Held] {
            assert_eq!(late_link(170, belt), vec![], "{belt:?}");
        }
    }

    #[test]
    fn a_deck_woken_at_the_treadmill_goes_back_to_sleep_after_a_minute() {
        let mut m = LightsOut::default();
        assert_eq!(run(&mut m, 60, Belt::Asleep), vec![]);
        // Woken, and nobody walks: back to sleep a minute on.
        assert_eq!(run(&mut m, 60, Belt::Still), vec![(59, Effect::Stop)]);
        assert_eq!(run(&mut m, 2, Belt::Stopping), vec![]);
        assert_eq!(run(&mut m, 60, Belt::Asleep), vec![]);
        // Woken again, and a walk starts inside the minute: left alone.
        assert_eq!(run(&mut m, 30, Belt::Still), vec![]);
        assert_eq!(run(&mut m, 3, Belt::Starting), vec![]);
        assert_eq!(run(&mut m, 600, Belt::Awake), vec![]);
    }

    #[test]
    fn a_walk_started_with_the_display_already_off_is_left_alone() {
        let mut m = LightsOut::default();
        for _ in 0..60 {
            assert_eq!(m.tick(true, &input(true, Belt::Asleep)), None);
        }
        for _ in 0..600 {
            assert_eq!(m.tick(true, &input(true, Belt::Awake)), None);
        }
    }

    #[test]
    fn turned_on_while_the_display_is_off_waits_for_the_next_off() {
        let mut m = LightsOut::default();
        assert_eq!(m.tick(false, &input(true, Belt::Awake)), None);
        assert_eq!(m.tick(true, &input(true, Belt::Awake)), None);
        assert_eq!(m.tick(true, &input(false, Belt::Awake)), None);
        assert_eq!(m.tick(true, &input(true, Belt::Awake)), Some(Effect::Stop));
    }

    #[test]
    fn a_start_in_flight_is_stopped_once_it_runs() {
        let mut m = LightsOut::default();
        for _ in 0..4 {
            assert_eq!(m.tick(true, &input(true, Belt::Starting)), None);
        }
        assert_eq!(m.tick(true, &input(true, Belt::Awake)), Some(Effect::Stop));
    }

    #[test]
    fn the_display_back_on_never_starts_anything() {
        let mut m = LightsOut::default();
        assert!(m.tick(true, &input(true, Belt::Awake)).is_some());
        for _ in 0..600 {
            assert_eq!(m.tick(true, &input(true, Belt::Asleep)), None);
        }
        // Back on: only the notice, once; never a start.
        assert_eq!(m.tick(true, &input(false, Belt::Awake)), Some(Effect::Back));
        for _ in 0..600 {
            assert_eq!(m.tick(true, &input(false, Belt::Awake)), None);
        }
        // Nothing was sent: no notice either.
        let mut m = LightsOut::default();
        m.tick(true, &input(true, Belt::Asleep));
        assert_eq!(m.tick(true, &input(false, Belt::Asleep)), None);
    }

    fn deck(status: MachineStatus) -> OrchestratorState {
        OrchestratorState {
            last_status: status,
            hold_auto_start: false,
            ..OrchestratorState::default()
        }
    }

    #[test]
    fn belt_reads_the_orchestrator() {
        for status in [MachineStatus::Running, MachineStatus::Paused] {
            assert_eq!(belt(&deck(status)), Belt::Awake, "{status:?}");
        }
        assert_eq!(belt(&deck(MachineStatus::Stopped)), Belt::Still);
        assert_eq!(belt(&deck(MachineStatus::Starting)), Belt::Starting);
        let s = OrchestratorState {
            start_requested_at: Some(std::time::Instant::now()),
            ..deck(MachineStatus::Stopped)
        };
        assert_eq!(belt(&s), Belt::Starting, "a start requested");
        assert_eq!(belt(&deck(MachineStatus::Stopping)), Belt::Stopping);
        let s = OrchestratorState {
            stop_requested: true,
            ..deck(MachineStatus::Running)
        };
        assert_eq!(belt(&s), Belt::Stopping, "a stop in flight");
        let s = OrchestratorState {
            deck_standby: true,
            ..deck(MachineStatus::Stopped)
        };
        assert_eq!(belt(&s), Belt::Asleep, "standby");
    }

    #[test]
    fn the_stop_clears_the_intents_and_holds_automatic_starts() {
        let mut s = deck(MachineStatus::Running);
        apply(&mut s, Effect::Stop);
        assert!(s.stop_requested);
        assert!(s.hold_auto_start);
        assert_eq!(s.manual_intent, None);
        assert_eq!(s.program_intent, None);
        assert!(s.program.is_none());
        // The display back on touches nothing.
        let before = (s.stop_requested, s.hold_auto_start, s.manual_intent);
        apply(&mut s, Effect::Back);
        assert_eq!(
            (s.stop_requested, s.hold_auto_start, s.manual_intent),
            before
        );
    }
}

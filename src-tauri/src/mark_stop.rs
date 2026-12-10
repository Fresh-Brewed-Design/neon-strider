//! MARK_STOP (#585): an optional distance mark for one walk, set on the Live
//! page ("stop after 2.0 km"). When the walk's distance reaches it, the walk
//! ends through DUMP's own path (`DeckAction::Stop`, `stop_pressed`): the same
//! stop, the same program end and the same save as the press, so the usual
//! SESSION SAVED toast follows and nothing else celebrates it.
//!
//! The mark lives here, in memory, for the current walk only: it is never a
//! setting, never a goal and never saved, so an app restart forgets it. A
//! mark set with no walk open belongs to the next walk; once a walk ends
//! (its session closes, whatever ended it) the mark clears.
//!
//! It only ever stops the belt. Setting, raising, lowering or clearing a mark
//! sends nothing to the treadmill, starts nothing and changes no speed.
//!
//! Interactions, decided here:
//! - A program and a mark may both be active. Whichever ends first ends the
//!   walk: the mark reached mid-program stops the belt and ends the program
//!   as DUMP does; a program that ends first leaves the mark for the rest of
//!   the walk, and a program's end that closes the walk clears it.
//! - STASIS (a paused belt) needs nothing special: a paused belt's distance
//!   does not grow, so the mark cannot be reached while paused. The walk
//!   stays open through a pause, and so does the mark.
//! - Easy stop, when on, eases a manual walk down before the Stop, exactly as
//!   it does for DUMP; the mark fires once and never again for that walk.
//!
//! `MarkStop` is the pure machine; `tick_on` reads the orchestrator and acts
//! on it for `desk.rs`, which runs it once a second. A second at desk speeds
//! is under 2 m of belt, well inside the readout's hundredths of a km.
//!
//! This file is declared from `snapshot.rs` (`#[path]`), not `lib.rs`.

use crate::engine::{DeckAction, OrchestratorState};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

/// The step one press moves the mark: half a kilometre, a few minutes of
/// walking at a desk pace (3.5 km/h is about 9 minutes), so a mark a few km
/// off is a handful of presses and every mark reads cleanly at one decimal.
pub const STEP_KM: f32 = 0.5;
/// The smallest mark: one step. A shorter walk is over before a mark would
/// be worth setting.
pub const MIN_KM: f32 = STEP_KM;
/// The largest mark: 60 km, the same top as DAILY_QUOTA's daily target,
/// past a full working day at the desk (8 hours at 6 km/h is 48 km). One
/// walk will not go further.
pub const MAX_KM: f32 = 60.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct MarkStopSnapshot {
    /// The mark in km; none while no mark is set.
    pub mark_km: Option<f32>,
    /// The open walk's distance in km (0 with no walk open).
    pub walked_km: f32,
    /// What is left to the mark in km, to the hundredth; 0 with no mark.
    pub left_km: f32,
    /// The mark was reached and the walk is stopping.
    pub reached: bool,
    /// TIME_LEFT (#668): roughly the whole minutes of walking `left_km`
    /// takes at the pace `time_left::pace_kmh` picks (0 for under a minute);
    /// none with no mark, once reached, or with no pace known.
    pub minutes_left: Option<u32>,
    /// The minutes as the windows show them ("9 min", "1 h 5 min"); empty
    /// with none.
    pub time_left: String,
    /// A press on + would raise (or set) the mark.
    pub can_raise: bool,
    /// A press on − would lower the mark, or clear it from its lowest.
    pub can_lower: bool,
    /// Rust's sentence for the tooltip; empty with no mark.
    pub message: String,
}

/// What the desk loop reads from the orchestrator each second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walk {
    /// The open walk's session, none with no walk open.
    pub session: Option<i64>,
    /// The open walk's distance in metres.
    pub distance_m: f64,
}

/// What the machine asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The mark is reached: stop as DUMP does.
    Stop,
}

/// The mark and the walk it belongs to.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MarkStop {
    km: Option<f32>,
    /// The walk the mark belongs to; none until a walk is open.
    session: Option<i64>,
    /// The Stop went out for this walk; it never goes out twice.
    reached: bool,
}

/// A distance in km, rounded to the mark's half-kilometre steps' tenths, so
/// float sums never leave 2.4999.
fn tenths(km: f32) -> f32 {
    (km * 10.0).round() / 10.0
}

/// The lowest mark a press may set now: the first step past what the walk
/// has walked, and never under `MIN_KM`. A mark at or under the walk's
/// distance would stop the belt the moment it was set.
pub fn lowest_km(walked_km: f32) -> f32 {
    let next = ((walked_km.max(0.0) / STEP_KM).floor() + 1.0) * STEP_KM;
    tenths(next.max(MIN_KM))
}

impl MarkStop {
    pub fn km(&self) -> Option<f32> {
        self.km
    }

    pub fn reached(&self) -> bool {
        self.reached
    }

    /// The + press on the Live page: set the mark at its lowest, or one step higher, up
    /// to `MAX_KM`. Refused past it, or once the walk is stopping at its mark.
    pub fn raise(&mut self, walked_km: f32) -> Result<(), String> {
        if self.reached {
            return Err("Your walk is already stopping at its MARK_STOP.".into());
        }
        let lowest = lowest_km(walked_km);
        let next = match self.km {
            None => lowest,
            Some(km) => tenths((km + STEP_KM).max(lowest)),
        };
        if next > MAX_KM {
            return Err(format!("MARK_STOP goes up to {MAX_KM:.0} km."));
        }
        self.km = Some(next);
        log::info!("MARK_STOP set to {next:.1} km");
        Ok(())
    }

    /// The − press on the Live page: one step lower, or no mark once a lower one would
    /// be at or under the walk's distance. Refused with no mark, or once the
    /// walk is stopping at its mark.
    pub fn lower(&mut self, walked_km: f32) -> Result<(), String> {
        if self.reached {
            return Err("Your walk is already stopping at its MARK_STOP.".into());
        }
        let Some(km) = self.km else {
            return Err("No MARK_STOP is set.".into());
        };
        let next = tenths(km - STEP_KM);
        if next < lowest_km(walked_km) {
            self.clear("cleared");
        } else {
            self.km = Some(next);
            log::info!("MARK_STOP lowered to {next:.1} km");
        }
        Ok(())
    }

    fn clear(&mut self, why: &str) {
        if self.km.is_some() {
            log::info!("MARK_STOP {why}");
        }
        *self = Self::default();
    }

    /// Once a second: bind a mark to the walk it waits for, clear it when its
    /// walk ends, and ask for the Stop once the walk's distance reaches it.
    pub fn tick(&mut self, walk: Walk) -> Option<Effect> {
        let Some(id) = walk.session else {
            // No walk open: a mark that belonged to one has seen it end; a
            // mark set before any walk waits for the next.
            if self.session.is_some() {
                self.clear("cleared: the walk ended");
            }
            return None;
        };
        let km = self.km?;
        match self.session {
            Some(bound) if bound != id => {
                // Its walk ended between two ticks and another began.
                self.clear("cleared: the walk ended");
                return None;
            }
            Some(_) => {}
            None => {
                // A walk found already past a mark set while none was open
                // (a reconnect adopting a long walk): the mark was meant for
                // a walk still to come, so it never stops this one.
                if walk.distance_m >= f64::from(km) * 1000.0 {
                    self.clear("cleared: the walk was already past it");
                    return None;
                }
                self.session = Some(id);
            }
        }
        if !self.reached && walk.distance_m >= f64::from(km) * 1000.0 {
            self.reached = true;
            log::info!("MARK_STOP reached at {km:.1} km: stopping as DUMP does");
            return Some(Effect::Stop);
        }
        None
    }

    /// For the snapshot, with the minutes left at `pace_kmh` (none when no
    /// pace is known). Pure.
    pub fn snapshot(&self, walked_km: f32, pace_kmh: Option<f32>) -> MarkStopSnapshot {
        let walked_km = walked_km.max(0.0);
        let can_raise = !self.reached
            && match self.km {
                None => lowest_km(walked_km) <= MAX_KM,
                Some(km) => tenths(km + STEP_KM) <= MAX_KM,
            };
        let Some(km) = self.km else {
            return MarkStopSnapshot {
                walked_km,
                can_raise,
                ..MarkStopSnapshot::default()
            };
        };
        let left_km = ((km - walked_km).max(0.0) * 100.0).round() / 100.0;
        let minutes_left = if self.reached {
            None
        } else {
            crate::time_left::minutes(left_km, pace_kmh)
        };
        let time_left = crate::time_left::text(minutes_left);
        let message = if self.reached {
            format!("MARK_STOP reached at {km:.1} km. Your walk is stopping.")
        } else if minutes_left == Some(0) {
            format!("Your walk stops at {km:.1} km, {left_km:.2} km and under 1 min from now.")
        } else if minutes_left.is_some() {
            format!(
                "Your walk stops at {km:.1} km, {left_km:.2} km and about {time_left} from now."
            )
        } else {
            format!("Your walk stops at {km:.1} km, {left_km:.2} km from now.")
        };
        MarkStopSnapshot {
            mark_km: Some(km),
            walked_km,
            left_km,
            reached: self.reached,
            minutes_left,
            time_left,
            can_raise,
            can_lower: !self.reached,
            message,
        }
    }
}

/// The orchestrator's open walk.
pub fn walk_of(state: &OrchestratorState) -> Walk {
    Walk {
        session: state.session.active_session_id,
        distance_m: state.session.distance_meters,
    }
}

/// The open walk's distance in km, 0 with none open.
pub fn walked_km(state: &OrchestratorState) -> f32 {
    match state.session.active_session_id {
        Some(_) => (state.session.distance_meters.max(0.0) / 1000.0) as f32,
        None => 0.0,
    }
}

/// One second of `mark` against the orchestrator: the Stop, when due, is
/// DUMP's own (`DeckAction::Stop`).
pub fn tick_on(state: &mut OrchestratorState, mark: &mut MarkStop) {
    if mark.tick(walk_of(state)) == Some(Effect::Stop) {
        state.trigger_action(DeckAction::Stop);
    }
}

static MARK: Mutex<MarkStop> = Mutex::new(MarkStop {
    km: None,
    session: None,
    reached: false,
});

/// Run `f` on the shared mark.
pub fn with<R>(f: impl FnOnce(&mut MarkStop) -> R) -> R {
    let mut guard = MARK.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// The + or − press on the Live page (`Command::MarkStopNudge`). Sends
/// nothing to the treadmill.
pub fn nudge(state: &OrchestratorState, up: bool) -> Result<(), String> {
    let walked = walked_km(state);
    with(|m| if up { m.raise(walked) } else { m.lower(walked) })
}

/// For the snapshot, with the pace `time_left::pace_kmh` picked. No I/O.
pub fn snapshot(state: &OrchestratorState, pace_kmh: Option<f32>) -> MarkStopSnapshot {
    let walked = walked_km(state);
    with(|m| m.snapshot(walked, pace_kmh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::MachineStatus;

    fn walk(session: Option<i64>, km: f64) -> Walk {
        Walk {
            session,
            distance_m: km * 1000.0,
        }
    }

    #[test]
    fn the_lowest_mark_is_the_first_step_past_the_walk() {
        assert_eq!(lowest_km(0.0), 0.5);
        assert_eq!(lowest_km(0.49), 0.5);
        assert_eq!(lowest_km(0.5), 1.0);
        assert_eq!(lowest_km(1.23), 1.5);
        assert_eq!(lowest_km(-1.0), 0.5);
    }

    #[test]
    fn presses_step_by_half_a_km_and_stop_at_the_top() {
        let mut m = MarkStop::default();
        m.raise(1.23).unwrap();
        assert_eq!(m.km(), Some(1.5));
        m.raise(1.23).unwrap();
        assert_eq!(m.km(), Some(2.0));
        m.lower(1.23).unwrap();
        assert_eq!(m.km(), Some(1.5));
        // Lower than the walk's next step: the mark goes.
        m.lower(1.23).unwrap();
        assert_eq!(m.km(), None);
        assert!(m.lower(1.23).is_err());

        let mut m = MarkStop {
            km: Some(MAX_KM),
            ..MarkStop::default()
        };
        assert!(m.raise(0.0).is_err());
        assert_eq!(m.km(), Some(MAX_KM));
        assert!(!m.snapshot(0.0, None).can_raise);
    }

    #[test]
    fn a_mark_left_behind_by_the_walk_rises_to_the_lowest_on_a_raise() {
        let mut m = MarkStop {
            km: Some(1.0),
            ..MarkStop::default()
        };
        m.raise(1.7).unwrap();
        assert_eq!(m.km(), Some(2.0));
    }

    #[test]
    fn reaching_the_mark_stops_once() {
        let mut m = MarkStop::default();
        m.raise(0.0).unwrap();
        m.raise(0.0).unwrap(); // 1.0 km
        assert_eq!(m.tick(walk(Some(7), 0.2)), None);
        assert_eq!(m.tick(walk(Some(7), 0.99)), None);
        assert_eq!(m.tick(walk(Some(7), 1.0)), Some(Effect::Stop));
        assert!(m.reached());
        // The belt winds down and the walk is still open: no second Stop.
        assert_eq!(m.tick(walk(Some(7), 1.003)), None);
        assert_eq!(m.tick(walk(Some(7), 1.004)), None);
        let s = m.snapshot(1.004, Some(3.5));
        assert!(s.reached && !s.can_raise && !s.can_lower);
        assert!(m.raise(1.0).is_err());
    }

    #[test]
    fn the_mark_clears_when_its_walk_ends() {
        let mut m = MarkStop::default();
        m.raise(0.0).unwrap();
        m.tick(walk(Some(3), 0.1));
        assert_eq!(m.tick(walk(None, 0.0)), None);
        assert_eq!(m, MarkStop::default());

        // Ended by a stop the user pressed before the mark: cleared too, and
        // the next walk starts with none.
        let mut m = MarkStop::default();
        m.raise(0.0).unwrap();
        m.tick(walk(Some(3), 0.2));
        m.tick(walk(Some(4), 0.0));
        assert_eq!(m.km(), None);
    }

    #[test]
    fn a_mark_set_with_no_walk_waits_for_the_next_walk() {
        let mut m = MarkStop::default();
        m.raise(0.0).unwrap();
        for _ in 0..5 {
            assert_eq!(m.tick(walk(None, 0.0)), None);
        }
        assert_eq!(m.km(), Some(0.5));
        assert_eq!(m.tick(walk(Some(9), 0.0)), None);
        assert_eq!(m.tick(walk(Some(9), 0.5)), Some(Effect::Stop));
    }

    #[test]
    fn a_walk_already_past_a_waiting_mark_is_never_stopped_by_it() {
        let mut m = MarkStop::default();
        m.raise(0.0).unwrap();
        assert_eq!(m.tick(walk(Some(2), 3.1)), None);
        assert_eq!(m.km(), None);
    }

    #[test]
    fn a_paused_walk_keeps_its_mark_and_does_not_reach_it() {
        let mut m = MarkStop::default();
        m.raise(0.0).unwrap(); // 0.5 km
        m.tick(walk(Some(1), 0.4));
        // STASIS: the distance holds, the session stays open.
        for _ in 0..600 {
            assert_eq!(m.tick(walk(Some(1), 0.4)), None);
        }
        assert_eq!(m.km(), Some(0.5));
        assert!(!m.reached());
    }

    #[test]
    fn the_snapshot_reads_the_walk_against_the_mark() {
        let m = MarkStop::default();
        let s = m.snapshot(1.2, Some(3.5));
        assert_eq!(s.mark_km, None);
        assert!(s.can_raise && !s.can_lower);
        assert!(s.message.is_empty());

        let m = MarkStop {
            km: Some(2.0),
            ..MarkStop::default()
        };
        let s = m.snapshot(1.234, None);
        assert_eq!(s.mark_km, Some(2.0));
        assert!((s.left_km - 0.77).abs() < 1e-4);
        assert!(s.can_raise && s.can_lower);
        assert_eq!(s.minutes_left, None);
        assert_eq!(s.time_left, "");
        assert_eq!(s.message, "Your walk stops at 2.0 km, 0.77 km from now.");
    }

    #[test]
    fn the_snapshot_gives_the_minutes_to_the_mark() {
        let m = MarkStop {
            km: Some(2.0),
            ..MarkStop::default()
        };
        // 0.77 km at 3.2 km/h is 14.4 min.
        let s = m.snapshot(1.234, Some(3.2));
        assert_eq!(s.minutes_left, Some(14));
        assert_eq!(s.time_left, "14 min");
        assert_eq!(
            s.message,
            "Your walk stops at 2.0 km, 0.77 km and about 14 min from now."
        );
        // 30 m to go.
        let s = m.snapshot(1.97, Some(3.2));
        assert_eq!(s.time_left, "under 1 min");
        assert_eq!(
            s.message,
            "Your walk stops at 2.0 km, 0.03 km and under 1 min from now."
        );
        // Far off: hours and minutes.
        let far = MarkStop {
            km: Some(10.0),
            ..MarkStop::default()
        };
        assert_eq!(far.snapshot(0.0, Some(3.5)).time_left, "2 h 51 min");
        // Reached: the walk is stopping, nothing left to time.
        let done = MarkStop {
            km: Some(2.0),
            reached: true,
            ..MarkStop::default()
        };
        assert_eq!(done.snapshot(2.004, Some(3.2)).minutes_left, None);
    }

    // ---- Against the orchestrator ----

    fn walking(session: i64, km: f64) -> OrchestratorState {
        let mut state = OrchestratorState {
            last_status: MachineStatus::Running,
            hardware_speed: 3.5,
            ..OrchestratorState::default()
        };
        state.session.active_session_id = Some(session);
        state.session.distance_meters = km * 1000.0;
        state
    }

    #[test]
    fn the_mark_stops_through_dumps_path_once() {
        let mut state = walking(5, 0.9);
        let mut m = MarkStop::default();
        m.raise(0.9).unwrap(); // 1.0 km
        tick_on(&mut state, &mut m);
        assert!(!state.stop_requested, "not there yet");
        state.session.distance_meters = 1000.2;
        tick_on(&mut state, &mut m);
        assert!(state.stop_requested, "DUMP's stop went out");
        assert!(state.manual_intent.is_none());
        // Once: the stop in flight is not asked for again by the mark.
        state.stop_requested = false;
        state.session.distance_meters = 1000.6;
        tick_on(&mut state, &mut m);
        assert!(!state.stop_requested);
    }

    #[test]
    fn a_program_and_a_mark_whichever_comes_first_ends_the_walk() {
        let mut state = walking(5, 0.0);
        state.programs = crate::programs::classic_programs();
        state.run_program(1, std::time::Instant::now()).unwrap();
        assert!(state.program.is_some());
        let mut m = MarkStop::default();
        m.raise(0.0).unwrap(); // 0.5 km, well before the program's 10 minutes end
        tick_on(&mut state, &mut m);
        assert!(!state.stop_requested);
        state.session.distance_meters = 500.0;
        tick_on(&mut state, &mut m);
        assert!(state.stop_requested);
        assert!(state.program.is_none(), "the program ends as DUMP ends it");
    }

    #[test]
    fn setting_a_mark_sends_nothing() {
        let state = OrchestratorState::default();
        with(|m| *m = MarkStop::default());
        nudge(&state, true).unwrap();
        nudge(&state, true).unwrap();
        assert!(state.pending_control.is_none());
        assert!(state.manual_intent.is_none());
        assert_eq!(snapshot(&state, None).mark_km, Some(1.0));
        nudge(&state, false).unwrap();
        nudge(&state, false).unwrap();
        assert_eq!(snapshot(&state, None).mark_km, None);
    }
}

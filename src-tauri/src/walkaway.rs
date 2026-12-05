//! Walk-away safety.
//!
//! While the belt is walking, leaving the PC ends the walk (#463):
//!
//! - **Lock:** locking Windows (Win+L) stops the belt at once.
//! - **Idle:** after N minutes without keyboard or mouse input, the HUD warns
//!   (`WALK-AWAY // STOPPING IN 30s`, with STAY); any input or STAY cancels it,
//!   and when the 30 seconds run out the belt stops. The timeout is long and
//!   the warning visible because watching a video while walking is normal.
//! - **FOOTFALL** (#469; on by default, `walkaway_steps_input`): on a deck
//!   whose footfall sensor is live on this connection (`footfall.rs`, the
//!   tracker's live rule, the same one the walk's steps and DEADMAN_SWITCH
//!   use), each real step the deck counts is input for the idle timer, for as
//!   long as the walk goes on. A hands-free walk (a full-screen video,
//!   reading) never sets off the warning. A belt nobody stepped onto gets no
//!   steps, so the idle timer runs from the belt starting as before; a deck
//!   without a live counter leaves walk-away as it was. Stepping off is
//!   DEADMAN_SWITCH's job (`footfall_stop.rs`, a stop 3 s after the last
//!   step), so walk-away has no "no steps" warning or reason of its own.
//!
//! The stop is `OrchestratorState::safety_stop`, the one a safety rule makes:
//! the deck's Stop at once (never eased by Easy stop), any program ended as
//! END ends it, repeated by the engine while in flight, and no automatic
//! start afterwards. Resuming a program after ten minutes away is pointless,
//! so nothing is kept to resume. The walk is saved without the stretch the
//! belt ran empty (`empty_stretch`, the cut DUMP used to make). The HUD then
//! shows `WALK-AWAY // BELT STOPPED` with the reason and OK; walking again
//! is an ordinary new start. Nothing here ever starts the belt. The deck goes
//! to standby by itself about 14 minutes after a stop (docs/protocol.md); the
//! app has no command for it.
//!
//! Two parts: `WalkAway`, the pure decision logic driven with injected epoch-ms
//! times, and the settings and snapshot. The session lock comes from
//! `platform::session_locked`.
//!
//! `desk.rs` runs the machine once a second, using the same last-input time as
//! the sit-too-long nudge (`hooks::input_idle_ms`) and the deck's steps from
//! `OrchestratorState::footfall`.
//!
//! This file is declared from `snapshot.rs` (`#[path]`), not `lib.rs`.

use crate::persistence;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::AppHandle;

// Settings keys (raw values in the `settings` table).
const KEY_LOCK_ENABLED: &str = "walkaway_lock_enabled";
const KEY_IDLE_ENABLED: &str = "walkaway_idle_enabled";
const KEY_IDLE_MINUTES: &str = "walkaway_idle_minutes";
/// FOOTFALL: the deck's steps count as input. On unless saved off.
const KEY_STEPS_INPUT: &str = "walkaway_steps_input";
/// FOOTFALL's old Labs switch (#427, off by default), deleted at start-up and
/// never read. It switched on a different rule (45 s without a step warned
/// and paused, steps held the warning off for an hour at most), so neither
/// value says what the user wants from steps as input: "off" was the default
/// almost everyone kept, and "true" only opted into the trial. Mapping it
/// onto the new key would keep the feature off for everyone who never
/// touched Labs, so the old value is dropped and the new key starts on.
const KEY_OLD_LABS_STEPS: &str = "labs_walkaway_steps";

/// Defaults and range: docs/research.md, Walk-away timings. DeskSection reads
/// the range from `SettingLimits`.
const DEFAULT_IDLE_MINUTES: u32 = 10;
pub(crate) const MIN_IDLE_MINUTES: u32 = 2;
pub(crate) const MAX_IDLE_MINUTES: u32 = 30;

const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
/// How long the idle warning shows before the belt stops.
/// Time to notice the card and touch the mouse (docs/research.md). DeskSection's text quotes it.
const WARNING_MS: u64 = 30 * SECOND;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub lock_enabled: bool,
    pub idle_enabled: bool,
    pub idle_minutes: u32,
    /// FOOTFALL: the deck's steps count as input for the idle timer (needs
    /// `idle_enabled`).
    pub steps_input: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lock_enabled: true,
            idle_enabled: true,
            idle_minutes: DEFAULT_IDLE_MINUTES,
            steps_input: true,
        }
    }
}

/// Why the belt was stopped, or why the warning is up.
///
/// There is no "no steps" reason (#469): the footfall safety stop
/// (DEADMAN_SWITCH) stops a belt the walker stepped off seconds after the
/// last step, long before walk-away would. The stopped card names only
/// these two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum WalkAwayReason {
    Lock,
    /// No keyboard or mouse input (and, with FOOTFALL on a live counter, no
    /// steps) for the idle minutes.
    Idle,
}

/// Which HUD card shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum WalkAwayCard {
    #[default]
    None,
    /// `WALK-AWAY // STOPPING IN 30s` with STAY.
    Warning,
    /// `WALK-AWAY // BELT STOPPED` with the reason and OK.
    Stopped,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct WalkAwaySnapshot {
    pub lock_enabled: bool,
    pub idle_enabled: bool,
    /// Minutes without input before the warning, 2 to 30.
    pub idle_minutes: u32,
    pub card: WalkAwayCard,
    /// While `card` is `warning`: whole seconds left before the stop.
    pub stop_in_s: u32,
    /// While `card` is `warning` or `stopped`: why.
    pub reason: Option<WalkAwayReason>,
    /// While `card` is `stopped`: the treadmill has reported the belt still
    /// since the stop went out (until then the stop is on its way).
    pub belt_stopped: bool,
    /// FOOTFALL: the deck's steps count as input (the setting).
    pub steps_input: bool,
    /// The deck's step counter as walk-away sees it, for Diagnostics and
    /// the FOOTFALL setting (`live`: steps count on this connection).
    pub deck_steps: DeckStepsReading,
}

/// The deck's own step counter on this connection, switch on or off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DeckStepsReading {
    /// The count in the deck's latest status frame; none with no fresh frame
    /// on this connection.
    pub count: Option<u32>,
    /// Frames that showed the count moving while the belt ran, on this
    /// connection.
    pub moves: u32,
    /// The count is a live footfall sensor on this connection
    /// (`footfall::LIVE_MOVES`).
    pub live: bool,
    /// While the belt walks: whole seconds since the frame that showed the
    /// newest real step (or since the belt started, if later).
    pub still_s: Option<u32>,
}

/// The deck's footfall sensor as the desk loop reads it from
/// `OrchestratorState::footfall` each second.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DeckSteps {
    /// The counter in the latest status frame on this connection, while
    /// frames still arrive; none otherwise. Only shown, never decided on.
    pub count: Option<u16>,
    /// Frames that showed the counter counting while the belt ran
    /// (`FootfallTracker::live_moves`).
    pub moves: u32,
    /// `FootfallTracker::live`: the counter counts on this connection.
    pub live: bool,
    /// When the frame that showed the newest real step arrived (epoch ms,
    /// from `FootfallTracker::last_step_seen_at`).
    pub last_step_ms: Option<u64>,
}

/// What the desk loop tells the machine each second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Input {
    /// The treadmill link is up.
    pub connected: bool,
    /// The belt is walking and may be stopped: running, no stop in flight,
    /// and either manual or a program's walking phase that is not paused.
    pub walking: bool,
    /// A stop is in flight (`OrchestratorState::stop_requested`): the deck
    /// has not reported the belt at rest yet.
    pub stop_in_flight: bool,
    /// The user's session is locked.
    pub locked: bool,
    /// Time since the last keyboard or mouse input; `None` if none was seen yet.
    pub idle_ms: Option<u64>,
    /// A call is going on (an app holds the microphone). People talk on calls
    /// without touching the PC, so the idle timer does not run.
    pub call_active: bool,
    /// The deck's footfall sensor. Never the app's own derived steps.
    pub deck: DeckSteps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Stop the belt and end any program (`OrchestratorState::safety_stop`),
    /// cutting the walk at `empty_stretch`.
    Stop(WalkAwayReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Watching,
    /// The idle warning is up; the belt stops at `stop_at_ms`.
    Warning {
        stop_at_ms: u64,
        reason: WalkAwayReason,
    },
    /// The stop went out; the card shows until OK or the belt runs again.
    /// The engine repeats the stop while it is in flight.
    Stopped {
        reason: WalkAwayReason,
        /// The deck has since reported the belt at rest (no stop in flight
        /// and not walking).
        took: bool,
        /// Where the walk-away began: the last sign of the user (input, STAY,
        /// a counted step or the belt starting) for an idle stop, the stop
        /// itself for a lock. The belt ran empty from here to `stopped_at_ms`.
        away_since_ms: u64,
        /// When the stop was sent.
        stopped_at_ms: u64,
    },
}

// ---------------------------------------------------------------------------
// The state machine
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct WalkAway {
    phase: Phase,
    /// When the belt started walking (this stretch).
    walking_since_ms: Option<u64>,
    /// STAY or OK: counts as input.
    stay_ms: Option<u64>,
    /// The belt was started again (at the treadmill, say) while the PC was
    /// still locked from the lock that stopped it: that lock has had its say,
    /// so it doesn't pause the belt again. Cleared on unlock.
    lock_spent: bool,
    /// The deck's footfall sensor this tick (none while offline), for
    /// Diagnostics.
    deck: DeckSteps,
    /// This tick the belt walked on a ready link.
    walking_now: bool,
}

impl WalkAway {
    fn stop(&mut self, reason: WalkAwayReason, now_ms: u64, away_since_ms: u64) -> Option<Effect> {
        self.phase = Phase::Stopped {
            reason,
            took: false,
            away_since_ms: away_since_ms.min(now_ms),
            stopped_at_ms: now_ms,
        };
        Some(Effect::Stop(reason))
    }

    /// Advance to `now_ms`. Returns a stop to make, if any. Never starts the
    /// belt.
    pub fn tick(&mut self, cfg: &Config, now_ms: u64, input: &Input) -> Option<Effect> {
        if !input.locked {
            self.lock_spent = false;
        }
        self.deck = if input.connected {
            input.deck
        } else {
            DeckSteps::default()
        };
        self.walking_now = input.connected && input.walking;
        if let Phase::Stopped { took, .. } = &mut self.phase {
            if !input.connected {
                // The card stays: it says why the belt stopped, link or no
                // link (the deck goes to standby by itself after a stop).
                return None;
            }
            if !input.walking {
                if !input.stop_in_flight {
                    *took = true;
                }
                return None;
            }
            if *took {
                // Walking again after the stop took: an ordinary new start
                // (Engage, the treadmill's buttons), so the person is there.
                // The card has done its job, and the same lock doesn't stop
                // the belt again.
                self.phase = Phase::Watching;
                self.walking_since_ms = Some(now_ms);
                self.lock_spent = input.locked;
                return None;
            }
            // Walking with the stop no longer in flight and never seen to
            // land: a press took the belt back (its input counts below), or
            // the link went and came back with the belt still running. Decide
            // again from the same times, so an empty belt is stopped again.
            self.phase = Phase::Watching;
        }

        if !input.connected || !input.walking {
            self.phase = Phase::Watching;
            self.walking_since_ms = None;
            return None;
        }
        let walking_since = *self.walking_since_ms.get_or_insert(now_ms);

        if cfg.lock_enabled && input.locked && !self.lock_spent {
            return self.stop(WalkAwayReason::Lock, now_ms, now_ms);
        }

        if !cfg.idle_enabled || input.call_active {
            self.phase = Phase::Watching;
            return None;
        }

        // Idle since the latest of: the last input, STAY, the belt starting,
        // and (FOOTFALL, a live counter) the newest step. `None` (no input
        // seen since launch) counts from the belt starting. A step from
        // before the belt started is older than the start, so a belt nobody
        // stepped onto still runs the idle timer from the start.
        let last_input = input.idle_ms.map(|i| now_ms.saturating_sub(i));
        let last_step = input
            .deck
            .last_step_ms
            .filter(|_| cfg.steps_input && input.deck.live);
        let human_at = [last_input, self.stay_ms, last_step, Some(walking_since)]
            .into_iter()
            .flatten()
            .max()
            .unwrap_or(now_ms)
            .min(now_ms);
        let warn_at = human_at + cfg.idle_minutes as u64 * MINUTE;
        let stop_at = warn_at + WARNING_MS;
        if now_ms >= stop_at {
            return self.stop(WalkAwayReason::Idle, now_ms, human_at);
        }
        self.phase = if now_ms >= warn_at {
            Phase::Warning {
                stop_at_ms: stop_at,
                reason: WalkAwayReason::Idle,
            }
        } else {
            Phase::Watching
        };
        None
    }

    /// STAY on the warning card.
    pub fn stay(&mut self, now_ms: u64) {
        self.stay_ms = Some(now_ms);
        if matches!(self.phase, Phase::Warning { .. }) {
            self.phase = Phase::Watching;
        }
    }

    /// OK on the stopped card: the card goes. Nothing is sent. Returns
    /// whether the card was showing.
    pub fn ok(&mut self, now_ms: u64) -> bool {
        let was = matches!(self.phase, Phase::Stopped { .. });
        if was {
            self.phase = Phase::Watching;
            self.stay_ms = Some(now_ms);
        }
        was
    }

    /// The settings changed: a warning the new settings no longer allow goes.
    /// A stopped card stays (it says why the belt stopped). FOOTFALL switched on
    /// mid-warning needs nothing here: the next tick counts the steps.
    pub fn reconfigure(&mut self, cfg: &Config) {
        if matches!(self.phase, Phase::Warning { .. }) && !cfg.idle_enabled {
            self.phase = Phase::Watching;
        }
    }

    pub fn card(&self) -> WalkAwayCard {
        match self.phase {
            Phase::Watching => WalkAwayCard::None,
            Phase::Warning { .. } => WalkAwayCard::Warning,
            Phase::Stopped { .. } => WalkAwayCard::Stopped,
        }
    }

    /// Whole seconds until the stop while warning (rounded up), else 0.
    pub fn stop_in_s(&self, now_ms: u64) -> u32 {
        match self.phase {
            Phase::Warning { stop_at_ms, .. } => {
                stop_at_ms.saturating_sub(now_ms).div_ceil(SECOND) as u32
            }
            _ => 0,
        }
    }

    /// While the stopped card shows: the stretch the belt ran with nobody on
    /// it, from where the walk-away began to the stop (epoch ms). The walk is
    /// cut there. None for a lock (it stops at once) or no card.
    pub fn empty_stretch(&self) -> Option<(u64, u64)> {
        match self.phase {
            Phase::Stopped {
                away_since_ms,
                stopped_at_ms,
                ..
            } if away_since_ms < stopped_at_ms => Some((away_since_ms, stopped_at_ms)),
            _ => None,
        }
    }

    pub fn reason(&self) -> Option<WalkAwayReason> {
        match self.phase {
            Phase::Stopped { reason, .. } | Phase::Warning { reason, .. } => Some(reason),
            Phase::Watching => None,
        }
    }

    /// The stopped card shows and the deck has reported the belt at rest.
    pub fn belt_stopped(&self) -> bool {
        matches!(self.phase, Phase::Stopped { took: true, .. })
    }

    /// The deck's step counter for Diagnostics.
    pub fn deck_steps(&self, now_ms: u64) -> DeckStepsReading {
        let d = &self.deck;
        DeckStepsReading {
            count: d.count.map(u32::from),
            moves: d.moves,
            live: d.live,
            still_s: self
                .walking_since_ms
                .filter(|_| self.walking_now)
                .map(|since| {
                    let from = d.last_step_ms.unwrap_or(since).max(since);
                    (now_ms.saturating_sub(from) / SECOND) as u32
                }),
        }
    }
}

// ---------------------------------------------------------------------------
// Settings and shared state
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Runtime {
    pub cfg: Config,
    pub machine: WalkAway,
}

static STATE: Mutex<Option<Runtime>> = Mutex::new(None);

/// Run `f` on the shared config and machine.
pub fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Runtime::default))
}

/// Build the config from raw stored values. Bad values fall back to the
/// defaults (all on, 10 minutes).
pub fn config_from_raw(
    lock: Option<&str>,
    idle: Option<&str>,
    minutes: Option<&str>,
    steps: Option<&str>,
) -> Config {
    Config {
        lock_enabled: persistence::parse_setting(lock).unwrap_or(true),
        idle_enabled: persistence::parse_setting(idle).unwrap_or(true),
        idle_minutes: persistence::setting_in(
            minutes,
            MIN_IDLE_MINUTES..=MAX_IDLE_MINUTES,
            DEFAULT_IDLE_MINUTES,
        ),
        steps_input: persistence::parse_setting(steps).unwrap_or(true),
    }
}

/// 2 to 30 minutes.
fn validate_minutes(minutes: u32) -> Result<u32, String> {
    if !(MIN_IDLE_MINUTES..=MAX_IDLE_MINUTES).contains(&minutes) {
        return Err(format!(
            "Idle time must be between {} and {} minutes",
            MIN_IDLE_MINUTES, MAX_IDLE_MINUTES
        ));
    }
    Ok(minutes)
}

/// Load the settings. Blocking; call once after the DB is initialised.
pub fn init(app: &AppHandle) {
    let read = |k: &str| persistence::read_setting(app, k);
    // See `KEY_OLD_LABS_STEPS` for why the old value is dropped unread.
    if let Err(e) = persistence::delete_setting(app, KEY_OLD_LABS_STEPS) {
        log::warn!("Walk-away: could not drop the old FOOTFALL switch: {}", e);
    }
    let cfg = config_from_raw(
        read(KEY_LOCK_ENABLED).as_deref(),
        read(KEY_IDLE_ENABLED).as_deref(),
        read(KEY_IDLE_MINUTES).as_deref(),
        read(KEY_STEPS_INPUT).as_deref(),
    );
    with(|rt| rt.cfg = cfg);
}

/// Blocking (SQLite).
pub fn set_config(
    app: &AppHandle,
    lock_enabled: bool,
    idle_enabled: bool,
    idle_minutes: u32,
) -> Result<(), String> {
    let idle_minutes = validate_minutes(idle_minutes)?;
    persistence::write_setting(app, KEY_LOCK_ENABLED, &lock_enabled.to_string())?;
    persistence::write_setting(app, KEY_IDLE_ENABLED, &idle_enabled.to_string())?;
    persistence::write_setting(app, KEY_IDLE_MINUTES, &idle_minutes.to_string())?;
    with(|rt| {
        rt.cfg = Config {
            lock_enabled,
            idle_enabled,
            idle_minutes,
            ..rt.cfg
        };
        let cfg = rt.cfg;
        rt.machine.reconfigure(&cfg);
    });
    Ok(())
}

/// FOOTFALL: the deck's steps count as input, on or off. Blocking (SQLite).
pub fn set_steps_input(app: &AppHandle, on: bool) -> Result<(), String> {
    persistence::write_setting(app, KEY_STEPS_INPUT, &on.to_string())?;
    with(|rt| {
        rt.cfg.steps_input = on;
        let cfg = rt.cfg;
        rt.machine.reconfigure(&cfg);
    });
    Ok(())
}

/// For the snapshot. No I/O.
pub fn snapshot(now_ms: u64) -> WalkAwaySnapshot {
    with(|rt| WalkAwaySnapshot {
        lock_enabled: rt.cfg.lock_enabled,
        idle_enabled: rt.cfg.idle_enabled,
        idle_minutes: rt.cfg.idle_minutes,
        card: rt.machine.card(),
        stop_in_s: rt.machine.stop_in_s(now_ms),
        reason: rt.machine.reason(),
        belt_stopped: rt.machine.belt_stopped(),
        steps_input: rt.cfg.steps_input,
        deck_steps: rt.machine.deck_steps(now_ms),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000_000;

    fn cfg() -> Config {
        Config::default()
    }

    /// Walking, unlocked, input `idle_ms` ago.
    fn walking(idle_ms: u64) -> Input {
        Input {
            connected: true,
            walking: true,
            stop_in_flight: false,
            locked: false,
            idle_ms: Some(idle_ms),
            call_active: false,
            deck: DeckSteps::default(),
        }
    }

    /// Run one tick per second from `from` (inclusive) to `to` (exclusive),
    /// with the last input at `input_at`. Returns the effects seen.
    fn run(m: &mut WalkAway, c: &Config, from: u64, to: u64, input_at: u64) -> Vec<(u64, Effect)> {
        let mut out = Vec::new();
        let mut t = from;
        while t < to {
            if let Some(e) = m.tick(c, t, &walking(t - input_at)) {
                out.push((t, e));
            }
            t += SECOND;
        }
        out
    }

    /// The engine's stop in flight: the deck still reports the belt running.
    fn stopping(idle_ms: u64) -> Input {
        Input {
            walking: false,
            stop_in_flight: true,
            ..walking(idle_ms)
        }
    }

    /// The deck reports the belt at rest after the stop.
    fn at_rest(idle_ms: u64) -> Input {
        Input {
            walking: false,
            ..walking(idle_ms)
        }
    }

    #[test]
    fn lock_while_running_stops_at_once() {
        let mut m = WalkAway::default();
        let c = cfg();
        assert_eq!(m.tick(&c, T0, &walking(0)), None);
        let locked = Input {
            locked: true,
            ..walking(1000)
        };
        assert_eq!(
            m.tick(&c, T0 + 1000, &locked),
            Some(Effect::Stop(WalkAwayReason::Lock))
        );
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        assert_eq!(m.reason(), Some(WalkAwayReason::Lock));
        assert!(!m.belt_stopped(), "the stop is on its way");
        // The engine repeats the stop while the deck still reports the belt
        // running: nothing more from here.
        let still_going = Input {
            locked: true,
            ..stopping(2000)
        };
        for i in 2..10 {
            assert_eq!(m.tick(&c, T0 + i * SECOND, &still_going), None);
        }
        assert!(!m.belt_stopped());
        // The deck reports the belt at rest: the card says so and stays.
        let still = Input {
            locked: true,
            ..at_rest(10_000)
        };
        assert_eq!(m.tick(&c, T0 + 10 * SECOND, &still), None);
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        assert!(m.belt_stopped());
        assert_eq!(
            m.empty_stretch(),
            None,
            "a lock stops at once: nothing ran empty"
        );
    }

    #[test]
    fn lock_while_stopped_or_paused_does_nothing() {
        let mut m = WalkAway::default();
        let c = cfg();
        let stopped = Input {
            walking: false,
            locked: true,
            ..walking(0)
        };
        for i in 0..10 {
            assert_eq!(m.tick(&c, T0 + i * SECOND, &stopped), None);
        }
        assert_eq!(m.card(), WalkAwayCard::None);
        // Treadmill offline and locked: nothing either.
        let offline = Input {
            connected: false,
            ..stopped
        };
        assert_eq!(m.tick(&c, T0 + 20 * SECOND, &offline), None);
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn idle_warning_then_input_cancels() {
        let mut m = WalkAway::default();
        let c = cfg();
        let start = T0;
        // No input for 10 minutes: no stop yet, the warning is up.
        assert!(run(&mut m, &c, start, start + 10 * MINUTE + SECOND, start).is_empty());
        assert_eq!(m.card(), WalkAwayCard::Warning);
        assert_eq!(m.stop_in_s(start + 10 * MINUTE), 30);
        assert_eq!(m.stop_in_s(start + 10 * MINUTE + 12_500), 18);
        // Input: the warning goes.
        let now = start + 10 * MINUTE + 10 * SECOND;
        assert_eq!(m.tick(&c, now, &walking(0)), None);
        assert_eq!(m.card(), WalkAwayCard::None);
        assert_eq!(m.stop_in_s(now), 0);
    }

    #[test]
    fn idle_warning_then_stay_cancels() {
        let mut m = WalkAway::default();
        let c = cfg();
        run(&mut m, &c, T0, T0 + 10 * MINUTE + 5 * SECOND, T0);
        assert_eq!(m.card(), WalkAwayCard::Warning);
        let now = T0 + 10 * MINUTE + 5 * SECOND;
        m.stay(now);
        assert_eq!(m.card(), WalkAwayCard::None);
        // Still no keyboard or mouse input, but STAY counts as input: the next
        // warning is a full 10 minutes later.
        assert!(run(&mut m, &c, now, now + 10 * MINUTE, T0).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
        run(
            &mut m,
            &c,
            now + 10 * MINUTE,
            now + 10 * MINUTE + SECOND,
            T0,
        );
        assert_eq!(m.card(), WalkAwayCard::Warning);
    }

    #[test]
    fn idle_warning_then_stop() {
        let mut m = WalkAway::default();
        let c = cfg();
        let effects = run(&mut m, &c, T0, T0 + 10 * MINUTE + WARNING_MS + SECOND, T0);
        assert_eq!(
            effects,
            vec![(
                T0 + 10 * MINUTE + WARNING_MS,
                Effect::Stop(WalkAwayReason::Idle)
            )]
        );
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        assert_eq!(m.reason(), Some(WalkAwayReason::Idle));
        // The belt ran empty from the last input to the stop; the stop in
        // flight and the belt at rest keep both ends.
        let stopped_at = T0 + 10 * MINUTE + WARNING_MS;
        assert_eq!(m.empty_stretch(), Some((T0, stopped_at)));
        m.tick(&c, stopped_at + SECOND, &stopping(stopped_at + SECOND - T0));
        m.tick(
            &c,
            stopped_at + 5 * SECOND,
            &at_rest(stopped_at + 5 * SECOND - T0),
        );
        assert_eq!(m.empty_stretch(), Some((T0, stopped_at)));
        assert!(m.ok(stopped_at + 20 * SECOND));
        assert_eq!(m.card(), WalkAwayCard::None);
        assert_eq!(m.empty_stretch(), None, "gone with the card");
    }

    #[test]
    fn idle_counts_from_the_belt_starting() {
        // Input was 20 minutes ago (a program started on its own when the
        // treadmill connected): the timer starts with the walk, not before.
        let mut m = WalkAway::default();
        let c = cfg();
        assert_eq!(m.tick(&c, T0, &walking(20 * MINUTE)), None);
        assert_eq!(m.card(), WalkAwayCard::None);
        assert!(run(&mut m, &c, T0, T0 + 10 * MINUTE, T0 - 20 * MINUTE).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn never_starts_the_belt_and_the_card_waits_for_ok() {
        let mut m = WalkAway::default();
        let c = cfg();
        let locked = Input {
            locked: true,
            ..walking(0)
        };
        assert!(m.tick(&c, T0, &locked).is_some());
        // Unlock, fresh input, hours pass: no effect, the card stays.
        for i in 1..3600 {
            let input = Input {
                locked: i < 10,
                ..at_rest(0)
            };
            assert_eq!(m.tick(&c, T0 + i * SECOND, &input), None);
        }
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        // OK clears the card and sends nothing; a second OK has no card.
        assert!(m.ok(T0 + 3600 * SECOND));
        assert_eq!(m.card(), WalkAwayCard::None);
        assert!(!m.ok(T0 + 3601 * SECOND));
    }

    #[test]
    fn ok_leaves_a_warning_alone() {
        let mut m = WalkAway::default();
        let c = cfg();
        run(&mut m, &c, T0, T0 + 10 * MINUTE + SECOND, T0);
        assert_eq!(m.card(), WalkAwayCard::Warning);
        assert!(!m.ok(T0 + 10 * MINUTE + SECOND));
        assert_eq!(m.card(), WalkAwayCard::Warning);
    }

    #[test]
    fn the_card_stays_through_a_link_loss() {
        // The deck goes to standby by itself after a stop, and the link may
        // go with it: the card still says why the belt stopped.
        let mut m = WalkAway::default();
        let c = cfg();
        run(&mut m, &c, T0, T0 + 10 * MINUTE + WARNING_MS + SECOND, T0);
        let t = T0 + 11 * MINUTE;
        m.tick(&c, t, &at_rest(t - T0));
        let offline = Input {
            connected: false,
            ..at_rest(0)
        };
        for i in 1..60 {
            assert_eq!(m.tick(&c, t + i * MINUTE, &offline), None);
        }
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        assert_eq!(m.reason(), Some(WalkAwayReason::Idle));
        assert!(m.belt_stopped());
    }

    #[test]
    fn started_again_clears_the_card() {
        let mut m = WalkAway::default();
        let c = cfg();
        let locked = Input {
            locked: true,
            ..walking(0)
        };
        m.tick(&c, T0, &locked);
        m.tick(&c, T0 + SECOND, &at_rest(0));
        // A new walk from Engage: walking again, unlocked.
        assert_eq!(m.tick(&c, T0 + 60 * SECOND, &walking(0)), None);
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn a_belt_that_never_stopped_is_stopped_again() {
        // The link went mid-stop and came back with the belt still running
        // (the stop in flight is void on a new connection): nobody is back,
        // so the same times decide again and the belt is stopped again.
        let mut m = WalkAway::default();
        let c = cfg();
        let effects = run(&mut m, &c, T0, T0 + 10 * MINUTE + WARNING_MS + SECOND, T0);
        assert_eq!(effects.len(), 1);
        let t = T0 + 10 * MINUTE + WARNING_MS + SECOND;
        m.tick(&c, t, &stopping(t - T0));
        let offline = Input {
            connected: false,
            ..walking(0)
        };
        m.tick(&c, t + SECOND, &offline);
        assert_eq!(m.card(), WalkAwayCard::Stopped);
        let back = t + 10 * SECOND;
        assert_eq!(
            m.tick(&c, back, &walking(back - T0)),
            Some(Effect::Stop(WalkAwayReason::Idle))
        );
        assert_eq!(m.empty_stretch(), Some((T0, back)));
        // The same for a lock that never landed.
        let mut m = WalkAway::default();
        let locked = Input {
            locked: true,
            ..walking(0)
        };
        assert!(m.tick(&c, T0, &locked).is_some());
        m.tick(
            &c,
            T0 + SECOND,
            &Input {
                locked: true,
                ..stopping(0)
            },
        );
        assert_eq!(
            m.tick(&c, T0 + 5 * SECOND, &locked),
            Some(Effect::Stop(WalkAwayReason::Lock))
        );
    }

    #[test]
    fn a_press_that_takes_the_belt_back_keeps_it_going() {
        // The deck ignored the stop and the user pressed Engage on the HUD
        // (`user_took_over` ends the stop in flight): the press is input, so
        // the walk carries on with a fresh idle period.
        let mut m = WalkAway::default();
        let c = cfg();
        run(&mut m, &c, T0, T0 + 10 * MINUTE + WARNING_MS + SECOND, T0);
        let t = T0 + 10 * MINUTE + WARNING_MS + SECOND;
        for i in 0..25 {
            m.tick(&c, t + i * SECOND, &stopping(t + i * SECOND - T0));
        }
        let pressed = t + 25 * SECOND;
        assert!(run(&mut m, &c, pressed, pressed + 10 * MINUTE, pressed).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    /// Was `pin_started_at_the_treadmill_while_still_locked_pauses_again`:
    /// the person is at the treadmill, so the lock that stopped the belt
    /// doesn't stop it again. The next lock does.
    #[test]
    fn started_at_the_treadmill_while_still_locked_carries_on() {
        let mut m = WalkAway::default();
        let c = cfg();
        let locked = Input {
            locked: true,
            ..walking(0)
        };
        assert!(m.tick(&c, T0, &locked).is_some());
        let still = Input {
            walking: false,
            ..locked
        };
        assert_eq!(m.tick(&c, T0 + SECOND, &still), None);
        // The PC is still locked; the user starts the belt at the treadmill.
        for i in 60..600 {
            assert_eq!(m.tick(&c, T0 + i * SECOND, &locked), None, "{i}");
        }
        assert_eq!(m.card(), WalkAwayCard::None);
        // Unlocked, then locked again: that lock stops as usual.
        assert_eq!(m.tick(&c, T0 + 600 * SECOND, &walking(0)), None);
        assert_eq!(
            m.tick(&c, T0 + 601 * SECOND, &locked),
            Some(Effect::Stop(WalkAwayReason::Lock))
        );
    }

    #[test]
    fn started_at_the_treadmill_after_an_idle_stop_gets_a_full_idle_period() {
        let mut m = WalkAway::default();
        let c = cfg();
        // No input since T0: the idle stop.
        let effects = run(&mut m, &c, T0, T0 + 10 * MINUTE + WARNING_MS + SECOND, T0);
        assert_eq!(effects.len(), 1);
        let at = T0 + 10 * MINUTE + WARNING_MS + SECOND;
        assert_eq!(m.tick(&c, at, &at_rest(at - T0)), None);
        // Started at the treadmill, still no keyboard or mouse input: the
        // card goes, and the idle timer counts from the belt starting.
        let start = at + 5 * SECOND;
        assert!(run(&mut m, &c, start, start + 10 * MINUTE, T0).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
        assert!(run(
            &mut m,
            &c,
            start + 10 * MINUTE,
            start + 10 * MINUTE + SECOND,
            T0
        )
        .is_empty());
        assert_eq!(m.card(), WalkAwayCard::Warning);
    }

    #[test]
    fn disabled_settings_do_nothing() {
        let off = Config {
            lock_enabled: false,
            idle_enabled: false,
            idle_minutes: 10,
            steps_input: false,
        };
        let mut m = WalkAway::default();
        let locked = Input {
            locked: true,
            ..walking(0)
        };
        for i in 0..(40 * 60) {
            assert_eq!(
                m.tick(
                    &off,
                    T0 + i * SECOND,
                    &Input {
                        idle_ms: Some(i * SECOND),
                        ..locked
                    }
                ),
                None
            );
        }
        assert_eq!(m.card(), WalkAwayCard::None);

        // Lock off, idle on: locking alone does nothing; the idle timer still runs.
        let idle_only = Config {
            lock_enabled: false,
            ..cfg()
        };
        let mut m = WalkAway::default();
        assert_eq!(m.tick(&idle_only, T0, &locked), None);
        assert_eq!(m.card(), WalkAwayCard::None);

        // Idle off, lock on: no warning ever, but a lock still stops.
        let lock_only = Config {
            idle_enabled: false,
            ..cfg()
        };
        let mut m = WalkAway::default();
        assert!(run(&mut m, &lock_only, T0, T0 + 40 * MINUTE, T0).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
        assert!(m.tick(&lock_only, T0 + 40 * MINUTE, &locked).is_some());
    }

    #[test]
    fn turning_idle_off_drops_a_warning() {
        let mut m = WalkAway::default();
        run(&mut m, &cfg(), T0, T0 + 10 * MINUTE + SECOND, T0);
        assert_eq!(m.card(), WalkAwayCard::Warning);
        m.reconfigure(&Config {
            idle_enabled: false,
            ..cfg()
        });
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn calls_hold_the_idle_timer() {
        let mut m = WalkAway::default();
        let c = cfg();
        for i in 0..(20 * 60) {
            let t = T0 + i * SECOND;
            let input = Input {
                call_active: true,
                ..walking(t - T0)
            };
            assert_eq!(m.tick(&c, t, &input), None);
        }
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn not_walking_never_warns() {
        // Stopped, paused, a stop in flight or a resting program all reach the
        // machine as `walking: false`.
        let mut m = WalkAway::default();
        let c = cfg();
        for i in 0..(20 * 60) {
            let t = T0 + i * SECOND;
            let input = Input {
                walking: false,
                ..walking(t - T0)
            };
            assert_eq!(m.tick(&c, t, &input), None);
        }
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn settings_parse_and_validate() {
        assert_eq!(config_from_raw(None, None, None, None), Config::default());
        assert_eq!(
            config_from_raw(Some("false"), Some("\"false\""), Some("25"), Some("false")),
            Config {
                lock_enabled: false,
                idle_enabled: false,
                idle_minutes: 25,
                steps_input: false,
            }
        );
        assert_eq!(
            config_from_raw(None, None, Some("1"), None).idle_minutes,
            DEFAULT_IDLE_MINUTES
        );
        assert_eq!(
            config_from_raw(None, None, Some("31"), None).idle_minutes,
            DEFAULT_IDLE_MINUTES
        );
        assert!(config_from_raw(Some("junk"), None, None, None).lock_enabled);
        assert!(config_from_raw(None, None, None, Some("junk")).steps_input);
        assert!(Config::default().steps_input, "on by default");
        assert!(validate_minutes(1).is_err());
        assert!(validate_minutes(31).is_err());
        assert_eq!(validate_minutes(2), Ok(2));
        assert_eq!(validate_minutes(30), Ok(30));
    }

    // ---- FOOTFALL: the deck's steps count as input ----

    /// A live counter whose newest step was seen at `last_step` (or none).
    fn live_deck(last_step: Option<u64>) -> DeckSteps {
        DeckSteps {
            count: Some(2318),
            moves: 40,
            live: true,
            last_step_ms: last_step,
        }
    }

    /// One tick per second from `from` to `to`, the last input at `input_at`
    /// and the deck's footfall sensor at each second from `deck`.
    fn run_deck(
        m: &mut WalkAway,
        c: &Config,
        from: u64,
        to: u64,
        input_at: u64,
        deck: impl Fn(u64) -> DeckSteps,
    ) -> Vec<(u64, Effect)> {
        let mut out = Vec::new();
        let mut t = from;
        while t < to {
            let input = Input {
                deck: deck(t),
                ..walking(t - input_at)
            };
            if let Some(e) = m.tick(c, t, &input) {
                out.push((t, e));
            }
            t += SECOND;
        }
        out
    }

    /// A walker stepping every second up to `until`, then gone.
    fn stepping_until(until: u64) -> impl Fn(u64) -> DeckSteps {
        move |t| live_deck(Some(t.min(until)))
    }

    #[test]
    fn steps_hold_the_warning_off_for_a_whole_hands_free_walk() {
        // Two hours of a video walk: no keyboard or mouse, feet moving. No
        // time cap: the steps hold the warning off for as long as they go on.
        let mut m = WalkAway::default();
        let c = cfg();
        let end = T0 + 120 * MINUTE;
        assert!(run_deck(&mut m, &c, T0, end, T0, stepping_until(u64::MAX)).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
        let r = m.deck_steps(end - SECOND);
        assert!(r.live);
        assert_eq!(r.count, Some(2318));
        assert_eq!(r.still_s, Some(0));
    }

    #[test]
    fn the_idle_minutes_count_from_the_last_step() {
        let mut m = WalkAway::default();
        let c = cfg();
        // Twenty minutes of stepping with no input, then the walker leaves
        // (DEADMAN_SWITCH off, say): the usual warning, 10 minutes on.
        let left = T0 + 20 * MINUTE;
        let deck = stepping_until(left);
        let warn_at = left + 10 * MINUTE;
        assert!(run_deck(&mut m, &c, T0, warn_at, T0, &deck).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
        assert_eq!(
            m.deck_steps(warn_at - SECOND).still_s,
            Some(10 * 60 - 1),
            "still since the last step"
        );
        run_deck(&mut m, &c, warn_at, warn_at + SECOND, T0, &deck);
        assert_eq!(m.card(), WalkAwayCard::Warning);
        assert_eq!(m.reason(), Some(WalkAwayReason::Idle));
        let effects = run_deck(
            &mut m,
            &c,
            warn_at + SECOND,
            warn_at + WARNING_MS + SECOND,
            T0,
            &deck,
        );
        assert_eq!(
            effects,
            vec![(warn_at + WARNING_MS, Effect::Stop(WalkAwayReason::Idle))]
        );
        // The walk is cut at the last step.
        assert_eq!(m.empty_stretch(), Some((left, warn_at + WARNING_MS)));
    }

    #[test]
    fn a_step_cancels_the_warning_like_input() {
        let mut m = WalkAway::default();
        let c = cfg();
        // No steps and no input: the warning at 10 minutes.
        let quiet = |_: u64| live_deck(None);
        run_deck(&mut m, &c, T0, T0 + 10 * MINUTE + SECOND, T0, quiet);
        assert_eq!(m.card(), WalkAwayCard::Warning);
        // A step: the warning goes, and the next one is 10 minutes on.
        let back = T0 + 10 * MINUTE + 5 * SECOND;
        let deck = move |_: u64| live_deck(Some(back));
        assert!(run_deck(&mut m, &c, back, back + 10 * MINUTE, T0, deck).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
        run_deck(
            &mut m,
            &c,
            back + 10 * MINUTE,
            back + 10 * MINUTE + SECOND,
            T0,
            deck,
        );
        assert_eq!(m.card(), WalkAwayCard::Warning);
    }

    #[test]
    fn a_belt_nobody_stepped_onto_is_left_to_the_idle_timer() {
        // A live counter whose newest step is from before this start (an
        // earlier walk on this connection): the timer runs from the start.
        let mut m = WalkAway::default();
        let c = cfg();
        let old = |_: u64| live_deck(Some(T0 - 30 * MINUTE));
        assert!(run_deck(&mut m, &c, T0, T0 + 10 * MINUTE, T0, old).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
        run_deck(
            &mut m,
            &c,
            T0 + 10 * MINUTE,
            T0 + 10 * MINUTE + SECOND,
            T0,
            old,
        );
        assert_eq!(m.card(), WalkAwayCard::Warning);
        assert_eq!(
            m.deck_steps(T0 + 10 * MINUTE).still_s,
            Some(10 * 60),
            "still since the belt started"
        );
    }

    #[test]
    fn a_counter_that_is_not_live_changes_nothing() {
        // Steps seen, but fewer moves than the live rule asks (a reset as the
        // walk starts), or no counter at all: walk-away as it was.
        for deck in [
            DeckSteps {
                live: false,
                moves: 2,
                ..live_deck(None)
            },
            DeckSteps::default(),
        ] {
            let mut m = WalkAway::default();
            let c = cfg();
            let d = move |t: u64| DeckSteps {
                last_step_ms: Some(t),
                ..deck
            };
            assert!(run_deck(&mut m, &c, T0, T0 + 10 * MINUTE, T0, d).is_empty());
            run_deck(
                &mut m,
                &c,
                T0 + 10 * MINUTE,
                T0 + 10 * MINUTE + SECOND,
                T0,
                d,
            );
            assert_eq!(m.card(), WalkAwayCard::Warning);
            assert_eq!(m.reason(), Some(WalkAwayReason::Idle));
        }
    }

    #[test]
    fn switch_off_ignores_a_live_count() {
        // Feet moving, no input: the warning comes at the idle minutes, as
        // with no steps at all.
        let mut m = WalkAway::default();
        let c = Config {
            steps_input: false,
            ..cfg()
        };
        let deck = stepping_until(u64::MAX);
        assert!(run_deck(&mut m, &c, T0, T0 + 10 * MINUTE, T0, &deck).is_empty());
        run_deck(
            &mut m,
            &c,
            T0 + 10 * MINUTE,
            T0 + 10 * MINUTE + SECOND,
            T0,
            &deck,
        );
        assert_eq!(m.card(), WalkAwayCard::Warning);
        // Diagnostics still shows the count moving.
        assert!(m.deck_steps(T0 + 10 * MINUTE).live);
        // Switching FOOTFALL back on mid-warning: the next tick counts the
        // steps and the warning goes.
        m.reconfigure(&cfg());
        run_deck(
            &mut m,
            &cfg(),
            T0 + 10 * MINUTE + SECOND,
            T0 + 10 * MINUTE + 2 * SECOND,
            T0,
            &deck,
        );
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn idle_off_ignores_steps_too() {
        let mut m = WalkAway::default();
        let c = Config {
            idle_enabled: false,
            ..cfg()
        };
        let quiet = |_: u64| live_deck(None);
        assert!(run_deck(&mut m, &c, T0, T0 + 40 * MINUTE, T0, quiet).is_empty());
        assert_eq!(m.card(), WalkAwayCard::None);
    }

    #[test]
    fn going_offline_clears_the_reading() {
        let mut m = WalkAway::default();
        let c = cfg();
        run_deck(&mut m, &c, T0, T0 + MINUTE, T0, stepping_until(u64::MAX));
        assert!(m.deck_steps(T0 + MINUTE).live);
        let offline = Input {
            connected: false,
            walking: false,
            deck: live_deck(Some(T0 + MINUTE)),
            ..walking(0)
        };
        m.tick(&c, T0 + MINUTE, &offline);
        let r = m.deck_steps(T0 + MINUTE);
        assert!(!r.live);
        assert_eq!(r.count, None);
        assert_eq!(r.still_s, None, "not walking");
    }

    #[test]
    fn a_stop_never_starts_the_belt_when_steps_come_back() {
        let mut m = WalkAway::default();
        let c = cfg();
        let quiet = |_: u64| live_deck(None);
        let effects = run_deck(
            &mut m,
            &c,
            T0,
            T0 + 10 * MINUTE + WARNING_MS + SECOND,
            T0,
            quiet,
        );
        assert_eq!(effects.len(), 1);
        // The belt reports at rest for an hour; steps even come (the walker
        // back on the deck): nothing but the card.
        let stopped = T0 + 10 * MINUTE + WARNING_MS + SECOND;
        for i in 0..3600 {
            let t = stopped + i * SECOND;
            let input = Input {
                walking: false,
                deck: live_deck(Some(t)),
                ..walking(t - T0)
            };
            assert_eq!(m.tick(&c, t, &input), None);
        }
        assert_eq!(m.card(), WalkAwayCard::Stopped);
    }
}

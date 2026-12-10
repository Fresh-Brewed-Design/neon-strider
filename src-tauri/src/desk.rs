//! Desk features at runtime: the sit-too-long nudge, eye breaks, program
//! tones, VELOCITY's speed trace, slow-down-on-calls, walk-away safety, lights
//! out, and whether Windows says the user is presenting (`presenting`, which
//! holds cards back).
//!
//! One loop, once a second. It reads the belt and the treadmill link under one
//! short lock of the orchestrator, runs the pure state machines (`seated.rs`,
//! `eyebreak.rs`, `calls.rs`, `walkaway.rs`, `lights_out.rs`) and applies what
//! they decide: start a remembered program, pause the belt for an eye break,
//! ease the belt to the quiet speed and back, or stop it and end the walk
//! when the user walks away. The microphone is polled on its own thread (`calls::mic`), the
//! session lock is watched on another (`platform::spawn_session_lock_watcher`).
//!
//! This file is declared from `snapshot.rs` (`#[path]`), not `lib.rs`.

use crate::bluetooth::{self, ORCHESTRATOR};
use crate::engine::{DeckAction, OrchestratorState, SessionCut};
use crate::programs::{self, ProgramPhase};
use crate::protocol::MachineStatus;
use crate::snapshot::{
    calls, card_queue, desk_resume, desk_sync, eyebreak, lights_out, pc_walk_share, presenting,
    program_tones, seated, speed_trace, walkaway, wheel_steps,
};
use crate::util::{blocking, now_ms_u64 as now_ms};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// The desk features count in seconds (walk-away's 30 s warning, the eye-break
/// blink steps of 2 s), so once a second is fine enough.
const TICK: Duration = Duration::from_secs(1);
/// How long a freshly created HUD window gets to load before a toast is sent to it.
/// The HUD's small bundle loads in well under a second; 1.5 s leaves room on a
/// slow start so the page is listening when the toast is sent.
const HUD_LOAD_GRACE: Duration = Duration::from_millis(1500);

const TOAST_QUIET: &str = "CALL DETECTED // QUIET MODE";
const TOAST_RESTORED: &str = "CALL ENDED // RESTORED";

/// The treadmill is connected and has reported at least once, so a program can
/// be started on it now.
fn treadmill_ready(connected: bool, state: &OrchestratorState) -> bool {
    connected && !state.awaiting_first_packet && !state.is_connecting
}

fn belt_running(state: &OrchestratorState) -> bool {
    state.last_status == MachineStatus::Running
}

/// What the sit-too-long machine sees this second. The belt counts as
/// running only on a treadmill that is ready (#575): a link lost mid-walk
/// keeps `last_status` at Running for the reconnect to carry the walk on, and
/// read as a walk that would keep the seated time at zero for as long as the
/// treadmill stays off.
fn seated_tick(ready: bool, state: &OrchestratorState, idle_ms: Option<u64>) -> seated::Tick {
    seated::Tick {
        idle_ms,
        belt_running: ready && belt_running(state),
        ready,
    }
}

/// The belt is walking and walk-away may stop it: running, no stop in flight,
/// and either manual or a program's walking phase that is not already paused.
pub(crate) fn belt_walking(state: &OrchestratorState) -> bool {
    belt_running(state)
        && !state.stop_requested
        && state
            .program
            .as_ref()
            .is_none_or(|r| r.phase == ProgramPhase::Walking && !r.paused)
}

/// The deck's footfall sensor for walk-away, from the one tracker
/// (`OrchestratorState::footfall`), so walk-away, the walk's steps and
/// DEADMAN_SWITCH share one live rule. Never the walk's recorded steps,
/// which are the distance/stride estimate on a deck that counts nothing and
/// would then move with the belt. `now_ms` is the epoch time the newest
/// step's frame is placed against.
pub(crate) fn deck_footfall(state: &OrchestratorState, now_ms: u64) -> walkaway::DeckSteps {
    let f = &state.footfall;
    let fresh =
        !state.awaiting_first_packet && fresh_frame(state.last_frame_at.map(|t| t.elapsed()));
    let at = state.now();
    walkaway::DeckSteps {
        count: f.count().filter(|_| fresh),
        moves: f.live_moves(),
        live: f.live(),
        last_step_ms: f.last_step_seen_at().map(|seen| {
            now_ms.saturating_sub(at.saturating_duration_since(seen).as_millis() as u64)
        }),
    }
}

/// The last frame is younger than the HUD's silence (`stasis::SILENCE`,
/// 4 s): the deck reports about twice a second, so an older count is a
/// stalled link, not a frozen counter. Only the Diagnostics count uses it:
/// a stalled link brings no new steps, so the idle timer runs on its own.
fn fresh_frame(frame_age: Option<Duration>) -> bool {
    frame_age.is_some_and(|age| age < super::stasis::SILENCE)
}

/// Stop the belt for walk-away (#463): the safety stop (the deck's Stop at
/// once, never eased, any program ended as END ends it, repeated while in
/// flight, no automatic start afterwards), with the walk cut where the
/// walk-away began (`stretch`, `walkaway::WalkAway::empty_stretch`), so the
/// minutes the belt ran with nobody on it are not in it.
pub(crate) fn walkaway_stop(
    state: &mut OrchestratorState,
    reason: walkaway::WalkAwayReason,
    stretch: Option<(u64, u64)>,
) {
    let why = match reason {
        walkaway::WalkAwayReason::Lock => "the PC was locked",
        walkaway::WalkAwayReason::Idle => "no keyboard or mouse input or counted steps",
    };
    match state.program.as_ref() {
        Some(run) => log::info!(
            "Walk-away: stopping the belt and ending program {} ({})",
            run.program.id,
            why
        ),
        None => log::info!("Walk-away: stopping the belt ({})", why),
    }
    state.session_cut = walkaway_cut(stretch, state.session.active_session_id);
    let now = state.now();
    state.safety_stop(now);
}

/// The belt as the eye-break machine sees it: walking (and how it would be
/// paused), paused that way, held still by a running program (a rest), or
/// anything else.
fn eye_belt(ready: bool, state: &OrchestratorState) -> eyebreak::Belt {
    use eyebreak::{Belt, Hold};
    if !ready {
        return Belt::Other;
    }
    let moving = belt_running(state) && !state.stop_requested;
    let still = !state.last_status.is_moving() && !state.stop_requested;
    match &state.program {
        Some(r) if r.phase == ProgramPhase::Walking => {
            let hold = Hold::Program(r.program.id);
            let hold_step = r.on_hold_step();
            if r.paused && r.wait.is_none() {
                Belt::Paused(hold)
            } else if (r.wait.is_some() || (hold_step && !r.paused)) && still {
                // Waiting for GO, or on a 0 km/h step: the program holds it.
                Belt::Rest
            } else if !r.paused && moving {
                Belt::Walking(hold)
            } else {
                Belt::Other
            }
        }
        // Resting on a still belt; a rest that carries on a manual walk is
        // left alone.
        Some(_) if still => Belt::Rest,
        Some(_) => Belt::Other,
        None if moving => Belt::Walking(Hold::Manual),
        None if state.last_status == MachineStatus::Paused && !state.stop_requested => {
            Belt::Paused(Hold::Manual)
        }
        None => Belt::Other,
    }
}

/// The running program's next still stretch for the eye-break machine: walking
/// time until it, and how long it lasts; at a rest, what is left of it.
fn eye_rest(belt: eyebreak::Belt, state: &OrchestratorState) -> (Option<u64>, Option<u64>) {
    let ms = |s: f64| (s * 1000.0).round() as u64;
    let Some(run) = state.program.as_ref() else {
        return (None, None);
    };
    match belt {
        eyebreak::Belt::Rest => (None, run.still_left_s().map(ms)),
        eyebreak::Belt::Walking(_) => match run.next_still_s() {
            Some((walk, len)) => (Some(ms(walk)), len.map(ms)),
            None => (None, None),
        },
        _ => (None, None),
    }
}

/// Pause the belt for an eye break: the program's pause (as the HUD's pause
/// button), or the treadmill's own (as the HUD's pause on a manual walk).
fn eye_break_pause(state: &mut OrchestratorState, hold: eyebreak::Hold) {
    match hold {
        eyebreak::Hold::Program(id) => {
            log::info!("Eye break: pausing program {}", id);
            if let Err(e) = state.pause_program(std::time::Instant::now()) {
                log::warn!("Eye break: could not pause the program: {}", e);
            }
        }
        eyebreak::Hold::Manual => {
            log::info!("Eye break: pausing the belt");
            state.trigger_action(DeckAction::Pause);
        }
    }
}

/// The screen as the eye-break machine sees it each second.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EyeScreen {
    pub idle_ms: Option<u64>,
    pub locked: bool,
    pub display_off: bool,
    /// The HUD holds its non-urgent cards back (`presenting`).
    pub held: bool,
    /// Some app uses the microphone (a call): the break plays no tones.
    pub mic_in_use: bool,
}

/// One eye-break tick against the belt: runs the machine and applies a pause.
/// It never starts the belt.
pub(crate) fn eye_break_tick(
    state: &mut OrchestratorState,
    rt: &mut eyebreak::Runtime,
    ready: bool,
    now: u64,
    screen: EyeScreen,
) {
    let belt = eye_belt(ready, state);
    let (rest_in_ms, rest_len_ms) = eye_rest(belt, state);
    let tick = eyebreak::Tick {
        idle_ms: screen.idle_ms,
        locked: screen.locked,
        display_off: screen.display_off,
        held: screen.held,
        belt,
        rest_in_ms,
        rest_len_ms,
        mic_in_use: screen.mic_in_use,
    };
    if let Some(eyebreak::Effect::Pause(hold)) = rt.machine.tick(&rt.cfg, now, &tick) {
        eye_break_pause(state, hold);
    }
}

/// RESUME on the eye-break card, the press itself: Engage's start, which is GO
/// on a paused program and the treadmill's resume on a manual walk (at the
/// speed it had). A deck in standby refuses it (the engine says why) and the
/// card stays. Without a link nothing is sent.
pub(crate) fn eye_break_resume_on(
    state: &mut OrchestratorState,
    ready: bool,
    machine: &mut eyebreak::EyeBreak,
) -> Result<(), String> {
    if !ready {
        return Err(ENGAGE_OFFLINE.to_string());
    }
    if !machine.holds_belt() {
        return Ok(());
    }
    let refused = state.start_refusal().is_some();
    state.start_press = crate::link::StartPress::SeatedEngage;
    state.trigger_action(DeckAction::Start);
    state.start_press = crate::link::StartPress::Engage;
    if !refused {
        log::info!("Eye break: RESUME from the card");
        machine.release();
    }
    Ok(())
}

/// The target speed the call logic reads and writes: the running program's live
/// step target, or the manual one (falling back to what the deck reports).
pub(crate) fn belt_view(state: &OrchestratorState) -> calls::Belt {
    let program = state.program_walking();
    let target_kmh = if program {
        state.active_program().map_or(0.0, |a| a.speed_kmh)
    } else {
        state
            .manual_intent
            .map(|i| i.speed)
            .unwrap_or_else(|| state.to_physical_speed(state.hardware_speed))
    };
    calls::Belt {
        running: belt_running(state),
        paused: state.last_status == MachineStatus::Paused,
        program,
        target_kmh,
        min_kmh: state.min_physical_speed(),
    }
}

/// Set the target speed the same way a manual speed edit does: into the live
/// program step while one is walking (never the saved program), otherwise the
/// manual intent with its incline kept. Not a speed set by hand, so Neural flow
/// keeps its slowdown (and defers to quiet mode while it lasts).
fn apply_speed(state: &mut OrchestratorState, kmh: f32) {
    let incline = state
        .manual_intent
        .map(|i| i.incline)
        .unwrap_or(state.hardware_incline);
    state.set_intent(Some(kmh), Some(incline), false);
}

/// What one pass decided, to be done once the orchestrator lock is released.
#[derive(Default)]
struct Outcome {
    started_program: Option<u32>,
    /// The toast's type and message.
    toast: Option<(&'static str, &'static str)>,
    /// The connected belt is Running, for the PC walk share.
    belt_running: bool,
    /// This second's point for VELOCITY's speed trace (none is a gap).
    speed_trace: Option<f32>,
}

async fn step(connected: bool, now: u64, idle_ms: Option<u64>) -> Outcome {
    let mut out = Outcome::default();
    let mut guard = ORCHESTRATOR.lock().await;
    let state: &mut OrchestratorState = &mut guard;
    let locked = crate::platform::session_locked();

    // Eye breaks. First, so a break's pause is in before walk-away looks.
    let ready = treadmill_ready(connected, state);
    out.belt_running = ready && belt_running(state);
    out.speed_trace = speed_trace::reading(
        ready,
        state.session.active_session_id.is_some(),
        state.to_physical_speed(state.hardware_speed),
    );
    let screen = EyeScreen {
        idle_ms,
        locked,
        display_off: crate::platform::display_off(),
        // The presenting hold, or a card above the eye break holding its card
        // back (`card_queue`, decided with the last snapshot).
        held: presenting::holding() || card_queue::eye_break_waits(),
        mic_in_use: calls::mic::in_use_now(),
    };
    eyebreak::with(|rt| eye_break_tick(state, rt, ready, now, screen));

    // Program tones: only reads the program and the belt.
    let tick = program_tones::Tick {
        ready,
        belt_running: belt_running(state),
        program: state.active_program().as_ref().map(program_tones::View::of),
    };
    program_tones::with(|rt| rt.machine.tick(rt.enabled, now, &tick));

    // Sit-too-long nudge.
    let tick = seated_tick(ready, state, idle_ms);
    let effect = seated::with(|rt| rt.machine.tick(&rt.cfg, now, &tick));
    if let Some(seated::Effect::StartProgram(id)) = effect {
        out.started_program = start_program(state, id);
    }

    // Calls.
    let cfg = calls::config();
    let input = calls::Input {
        mic_in_use: calls::mic::in_use_now(),
        belt: belt_view(state),
    };
    match calls::with_machine(|m| m.tick(&cfg, now, &input)) {
        Some(calls::Action::Quiet { to_kmh }) => {
            log::info!(
                "Call detected: easing the belt from {:.1} to {:.1} km/h",
                input.belt.target_kmh,
                to_kmh
            );
            apply_speed(state, to_kmh);
            out.toast = Some(("CALL", TOAST_QUIET));
        }
        Some(calls::Action::Restore { to_kmh }) => {
            log::info!("Call ended: restoring {:.1} km/h", to_kmh);
            apply_speed(state, to_kmh);
            out.toast = Some(("CALL", TOAST_RESTORED));
        }
        None => {}
    }

    // Walk-away. After the call logic, which never restarts a paused belt.
    let input = walkaway::Input {
        connected: treadmill_ready(connected, state),
        walking: belt_walking(state),
        stop_in_flight: state.stop_requested,
        locked,
        idle_ms,
        call_active: input.mic_in_use,
        deck: deck_footfall(state, now),
    };
    let effect = walkaway::with(|rt| {
        rt.machine
            .tick(&rt.cfg, now, &input)
            .map(|e| (e, rt.machine.empty_stretch()))
    });
    if let Some((walkaway::Effect::Stop(reason), stretch)) = effect {
        walkaway_stop(state, reason, stretch);
    }

    // MARK_STOP: the walk's distance mark. It only ever stops, through DUMP's path.
    super::mark_stop::with(|mark| super::mark_stop::tick_on(state, mark));

    // Lights out. Last: it only ever stops.
    let input = lights_out::Input {
        connected: treadmill_ready(connected, state),
        display_off: crate::platform::display_off(),
        belt: lights_out::belt(state),
    };
    if let Some(effect) = lights_out::with(|rt| rt.machine.tick(rt.enabled, &input)) {
        lights_out::apply(state, effect);
        if let Some(text) = lights_out::toast(effect) {
            out.toast = Some((lights_out::TOAST_KIND, text));
        }
    }
    out
}

/// Start a program on the orchestrator. Returns the id if it started.
fn start_program(state: &mut OrchestratorState, id: u32) -> Option<u32> {
    match state.run_program(id, std::time::Instant::now()) {
        Ok(()) => {
            log::info!("Nudge: started program {}", id);
            Some(id)
        }
        Err(e) => {
            log::warn!("Nudge: could not start program {}: {}", id, e);
            None
        }
    }
}

/// Send a toast to the HUD, creating the window first if there is none.
fn announce(app: &AppHandle, kind: &'static str, message: &'static str) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.get_webview_window(crate::hud::HUD_LABEL).is_none() {
            crate::hud::ensure_hud_native(&app);
            // A page that is still loading has no listener yet.
            tokio::time::sleep(HUD_LOAD_GRACE).await;
        }
        crate::hud::toast(
            &app,
            serde_json::json!({ "type": kind, "message": message }),
        );
    });
}

/// Load the settings. Blocking; call once after the DB is initialised.
pub fn init(app: &AppHandle) {
    seated::init(app);
    eyebreak::init(app);
    program_tones::init(app);
    calls::init(app);
    walkaway::init(app);
    lights_out::init(app);
    presenting::init(app);
    wheel_steps::init(app);
    crate::daily_quota::init(app);
    // After the settings: a restart carries on the timers where they were.
    desk_resume::restore(app);
}

/// Start the microphone poller and the one-second loop.
pub fn spawn(app: AppHandle) {
    calls::mic::spawn_poller();
    crate::platform::spawn_session_lock_watcher();
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut saver = desk_resume::Saver::default();
        loop {
            ticker.tick().await;
            // Asked before the orchestrator lock is taken (see snapshot.rs's locking rule).
            let connected = bluetooth::is_bluetooth_connected().await;
            let now = now_ms();
            let idle_ms = crate::hooks::input_idle_ms(now);
            // The PC's own idle time where the platform has one, else the hooks'.
            let idle =
                crate::platform::input_idle_for().or_else(|| idle_ms.map(Duration::from_millis));
            // Before the desk features run, so this second's cards already
            // follow it.
            presenting::observe(crate::platform::presenting());
            desk_sync::note_input(&app, idle);
            let out = step(connected, now, idle_ms).await;
            // Read before the desk features acted, so a walk-away pause this
            // second still counts the second it ends.
            pc_walk_share::tick(&app, idle, out.belt_running);
            speed_trace::record(out.speed_trace);
            if let Some(id) = out.started_program {
                let app_c = app.clone();
                let saved = blocking(move || programs::persist_last_run(&app_c, Some(id))).await;
                if let Err(e) = saved {
                    log::warn!("Could not remember the last program: {}", e);
                }
            }
            if let Some((kind, message)) = out.toast {
                announce(&app, kind, message);
            }
            // Keep the timers on disk so a restart carries them on.
            let kept = desk_resume::capture(now);
            if saver.due(kept, std::time::Instant::now()) {
                let app_c = app.clone();
                let _ = blocking(move || {
                    desk_resume::write(&app_c, &kept);
                    Ok(())
                })
                .await;
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Commands from the HUD card
// ---------------------------------------------------------------------------

/// Quiet now on the orchestrator: the press on `machine`, its speed applied
/// the way a call's is (`apply_speed`). It only lowers a running belt or puts
/// back the speed it lowered; it never starts, resumes or pauses the belt.
pub(crate) fn quiet_now_on(
    state: &mut OrchestratorState,
    ready: bool,
    machine: &mut calls::CallMachine,
    cfg: &calls::Config,
) -> Result<(), String> {
    if !ready {
        return Err(ENGAGE_OFFLINE.to_string());
    }
    let belt = belt_view(state);
    match machine.press_quiet_now(cfg, &belt) {
        Ok(Some(calls::Action::Quiet { to_kmh })) => {
            log::info!(
                "Quiet now: easing the belt from {:.1} to {:.1} km/h",
                belt.target_kmh,
                to_kmh
            );
            apply_speed(state, to_kmh);
        }
        Ok(Some(calls::Action::Restore { to_kmh })) => {
            log::info!("Quiet now off: restoring {:.1} km/h", to_kmh);
            apply_speed(state, to_kmh);
        }
        Ok(None) if machine.quiet_now() => {
            log::info!("Quiet now: taking over the call's quiet speed");
        }
        Ok(None) => log::info!("Quiet now off: the speed was changed since, left as it is"),
        Err(refusal) => return Err(refusal.message()),
    }
    Ok(())
}

/// QUIET on the HUD, QUIET NOW in the tray.
pub async fn press_quiet_now() -> Result<(), String> {
    let connected = bluetooth::is_bluetooth_connected().await;
    let mut state = ORCHESTRATOR.lock().await;
    let ready = treadmill_ready(connected, &state);
    let cfg = calls::config();
    calls::with_machine(|m| quiet_now_on(&mut state, ready, m, &cfg))
}

/// STAY on the walk-away warning card.
pub fn walkaway_stay() {
    walkaway::with(|rt| rt.machine.stay(now_ms()));
}

/// Where walk-away's stop cuts the open walk: at the start of the stretch the
/// belt ran empty (`walkaway::WalkAway::empty_stretch`), taking off its
/// running time.
fn walkaway_cut(stretch: Option<(u64, u64)>, session_id: Option<i64>) -> Option<SessionCut> {
    let (from_ms, paused_ms) = stretch?;
    Some(SessionCut {
        session_id: session_id?,
        at_ms: from_ms as i64,
        empty_s: (paused_ms.saturating_sub(from_ms) / 1000) as i64,
    })
}

/// OK on the walk-away stopped card: the card goes. Sends nothing.
pub fn walkaway_ok() {
    if walkaway::with(|rt| rt.machine.ok(now_ms())) {
        log::info!("Walk-away: OK on the stopped card");
    }
}

/// RESUME on the eye-break card.
pub async fn eye_break_resume() -> Result<(), String> {
    let connected = bluetooth::is_bluetooth_connected().await;
    let mut state = ORCHESTRATOR.lock().await;
    let ready = treadmill_ready(connected, &state);
    eyebreak::with(|rt| eye_break_resume_on(&mut state, ready, &mut rt.machine))
}

/// STAY STILL on the eye-break card: the card goes and the belt stays paused
/// (the HUD's GO or Engage starts it later, like any pause).
pub fn eye_break_stay_still() {
    if eyebreak::with(|rt| rt.machine.release()) {
        log::info!("Eye break: STAY STILL from the card");
    }
}

/// SNOOZE on the card (15, 30, then 60 minutes).
pub fn snooze() {
    seated::with(|rt| rt.machine.snooze(now_ms()));
}

/// Shown under the card's buttons for ENGAGE without a usable link.
const ENGAGE_OFFLINE: &str = "Your treadmill is offline";

/// ENGAGE on the card, the press itself: Engage's own start on a still belt
/// (`DeckAction::Start`, which is also GO on a paused program). Nothing is
/// remembered for later: without a link it fails at once. A deck in standby
/// refuses the start in the engine, which says why (`start_result`, shown
/// under the card's buttons), and the card stays up. The start belongs to the
/// card (`StartPress::SeatedEngage`), so its result shows there and nowhere
/// else while the card is up.
fn engage(
    state: &mut OrchestratorState,
    ready: bool,
    machine: &mut seated::Seated,
    now: u64,
) -> Result<(), String> {
    if !ready {
        return Err(ENGAGE_OFFLINE.to_string());
    }
    let refused = state.start_refusal().is_some();
    state.start_press = crate::link::StartPress::SeatedEngage;
    state.trigger_action(DeckAction::Start);
    state.start_press = crate::link::StartPress::Engage;
    if !refused {
        log::info!("Nudge: Engage from the card");
        machine.engaged(now);
    }
    Ok(())
}

/// ENGAGE on the card.
pub async fn press_engage() -> Result<(), String> {
    let connected = bluetooth::is_bluetooth_connected().await;
    let mut state = ORCHESTRATOR.lock().await;
    let ready = treadmill_ready(connected, &state);
    seated::with(|rt| engage(&mut state, ready, &mut rt.machine, now_ms()))
}

/// A program button on the card: start it now when the treadmill is connected,
/// otherwise remember it for when it connects.
pub async fn press_program(app: &AppHandle, id: u32) -> Result<(), String> {
    let connected = bluetooth::is_bluetooth_connected().await;
    let started = {
        let mut state = ORCHESTRATOR.lock().await;
        if !state.programs.iter().any(|p| p.id == id) {
            return Err("Program not found".to_string());
        }
        let ready = treadmill_ready(connected, &state);
        let effect = seated::with(|rt| rt.machine.press(id, ready, now_ms()));
        match effect {
            Some(seated::Effect::StartProgram(id)) => {
                state.run_program(id, std::time::Instant::now())?;
                Some(id)
            }
            None => {
                log::info!(
                    "Nudge: remembered program {} until the treadmill connects",
                    id
                );
                None
            }
        }
    };
    if let Some(id) = started {
        let app_c = app.clone();
        blocking(move || programs::persist_last_run(&app_c, Some(id))).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::HandshakeStep;

    const T0: u64 = 1_800_000_000_000;
    const MIN: u64 = 60_000;

    #[test]
    fn walk_away_reads_the_deck_count_never_the_walks_own_steps() {
        let mut state = OrchestratorState::default();
        assert_eq!(deck_footfall(&state, T0).count, None, "no frame yet");
        // The walk's own steps (distance over stride) climb with the belt;
        // the deck sends a short frame with no counters.
        state.session.steps = 5000.0;
        let short = crate::protocol::raw_packet(&[0x51, 3]).unwrap();
        let t = crate::protocol::parse_status(&short).unwrap();
        bluetooth::apply_telemetry(&mut state, &t);
        assert_eq!(deck_footfall(&state, T0).count, Some(0));
        state.session.steps = 6000.0;
        bluetooth::apply_telemetry(&mut state, &t);
        let d = deck_footfall(&state, T0);
        assert_eq!(d.count, Some(0), "still the deck's 0");
        assert!(!d.live);
        assert_eq!(d.last_step_ms, None);
        state.reset_connection();
        assert_eq!(
            deck_footfall(&state, T0).count,
            None,
            "a new link starts with none"
        );
    }

    #[test]
    fn a_count_from_a_silent_link_is_not_fresh() {
        let s = Duration::from_secs;
        assert!(fresh_frame(Some(s(1))));
        assert!(!fresh_frame(Some(s(4))));
        assert!(!fresh_frame(None));
    }

    /// A running 0x51 frame from the deck with `steps` in bytes 11 and 12.
    fn running_frame(steps: u16) -> crate::protocol::Telemetry {
        let mut body = vec![0x51, 3, 30, 0];
        for v in [600u16, 500, 300, steps] {
            body.extend_from_slice(&v.to_le_bytes());
        }
        body.extend_from_slice(&[0, 0]);
        let raw = crate::protocol::raw_packet(&body).unwrap();
        crate::protocol::parse_status(&raw).unwrap()
    }

    /// Walk-away fed from real frames through `apply_telemetry` and the
    /// footfall tracker: a frame every 600 ms for `minutes`, the counter
    /// moving by one each frame until `steps_until_ms` after the start, no
    /// keyboard or mouse input since the start. Returns the machine's card.
    fn walk_from_frames(
        minutes: u64,
        steps_until_ms: u64,
        steps_input: bool,
    ) -> walkaway::WalkAwayCard {
        let mut state = OrchestratorState::default();
        let t0 = std::time::Instant::now();
        let cfg = walkaway::Config {
            steps_input,
            ..walkaway::Config::default()
        };
        let mut m = walkaway::WalkAway::default();
        let mut count = 100u16;
        let end = minutes * MIN;
        let mut ms = 0;
        while ms <= end {
            state.set_test_now(t0 + Duration::from_millis(ms));
            if ms % 600 == 0 {
                if ms <= steps_until_ms {
                    count += 1;
                }
                bluetooth::apply_telemetry(&mut state, &running_frame(count));
            }
            if ms % 1000 == 0 {
                let input = walkaway::Input {
                    connected: true,
                    walking: true,
                    stop_in_flight: false,
                    locked: false,
                    idle_ms: Some(ms),
                    call_active: false,
                    deck: deck_footfall(&state, T0 + ms),
                };
                m.tick(&cfg, T0 + ms, &input);
            }
            // Frames every 600 ms (the still poll), ticks every second.
            ms += 200;
        }
        m.card()
    }

    #[test]
    fn a_hands_free_walk_never_warns_while_the_deck_counts_steps() {
        // 25 minutes, no input, a step in every frame: no warning.
        assert_eq!(
            walk_from_frames(25, u64::MAX, true),
            walkaway::WalkAwayCard::None
        );
        // The same walk with FOOTFALL off warns at the idle minutes.
        assert_ne!(
            walk_from_frames(25, u64::MAX, false),
            walkaway::WalkAwayCard::None
        );
        // Steps stop at 5 minutes: the warning 10 minutes after the last step.
        assert_eq!(
            walk_from_frames(14, 5 * MIN, true),
            walkaway::WalkAwayCard::None
        );
        assert_eq!(
            walk_from_frames(15, 5 * MIN, true),
            walkaway::WalkAwayCard::Warning
        );
    }

    /// #575: the treadmill is switched off mid-walk and stays off for hours
    /// while the PC is in use. The lost link keeps `last_status` at Running
    /// (for a reconnect to carry the walk on), and the nudge must still come.
    #[test]
    fn the_nudge_comes_with_the_treadmill_off_after_a_walk() {
        let t0 = std::time::Instant::now();
        let mut state = OrchestratorState::default();
        state.set_test_now(t0);
        bluetooth::apply_telemetry(&mut state, &running_frame(100));
        // The walk's distance was counted a moment ago.
        state.session.last_physics_update = Some(t0);
        assert!(belt_running(&state));
        // The deck goes off: the link drops while it reads Running.
        state.reset_connection();
        assert!(belt_running(&state), "kept for the reconnect");
        let cfg = seated::Config::default();
        let mut m = seated::Seated::default();
        let mut shown_at = None;
        let mut t = 0;
        // Three hours of typing with no treadmill linked.
        while t <= 180 * MIN {
            let ready = treadmill_ready(false, &state);
            m.tick(&cfg, T0 + t, &seated_tick(ready, &state, Some(0)));
            if m.show_card() && shown_at.is_none() {
                shown_at = Some(t);
            }
            t += 1000;
        }
        assert_eq!(shown_at, Some(20 * MIN), "due at 20 minutes idle");
        assert!(m.show_card(), "still due three hours on");
        assert_eq!(m.seated_minutes(), 180);
    }

    /// A machine with the card up: 16 minutes of typing, belt off, at 15 minutes.
    fn card_up() -> (seated::Seated, seated::Config) {
        let cfg = seated::Config {
            minutes: 15,
            ..seated::Config::default()
        };
        let mut m = seated::Seated::default();
        let mut t = 0;
        while t <= 16 * MIN {
            m.tick(
                &cfg,
                T0 + t,
                &seated::Tick {
                    idle_ms: Some(0),
                    belt_running: false,
                    ready: true,
                },
            );
            t += 1000;
        }
        assert!(m.show_card());
        (m, cfg)
    }

    /// A still deck on a fresh connection: the hold is on until a press.
    fn still_deck() -> OrchestratorState {
        OrchestratorState {
            hold_auto_start: true,
            ..OrchestratorState::default()
        }
    }

    #[test]
    fn the_stop_cuts_the_walk_where_the_walk_away_began() {
        let from = T0;
        let stopped = T0 + 10 * MIN + 30_000;
        assert_eq!(
            walkaway_cut(Some((from, stopped)), Some(7)),
            Some(SessionCut {
                session_id: 7,
                at_ms: T0 as i64,
                empty_s: 630,
            })
        );
        assert_eq!(
            walkaway_cut(None, Some(7)),
            None,
            "a lock: nothing ran empty"
        );
        assert_eq!(
            walkaway_cut(Some((from, stopped)), None),
            None,
            "no walk open"
        );
    }

    /// #463: walk-away is the safety stop, never a pause: the Stop goes out
    /// at once, any program ends, nothing starts the belt afterwards, and the
    /// walk's final save cuts it where the walk-away began.
    #[test]
    fn walk_away_stops_the_belt_and_ends_the_walk() {
        let t0 = std::time::Instant::now();
        let mut state = OrchestratorState::default();
        state.set_test_now(t0);
        bluetooth::apply_telemetry(&mut state, &running_frame(100));
        state.session.active_session_id = Some(7);
        let stopped = T0 + 10 * MIN + 30_000;
        walkaway_stop(
            &mut state,
            walkaway::WalkAwayReason::Idle,
            Some((T0, stopped)),
        );
        assert!(state.stop_requested && state.safety_stop_in_flight);
        assert_eq!(state.pending_control, Some(crate::protocol::Control::Stop));
        assert!(state.hold_auto_start, "no automatic start afterwards");
        assert!(state.program.is_none());
        assert_eq!(
            state.session_cut,
            Some(SessionCut {
                session_id: 7,
                at_ms: T0 as i64,
                empty_s: 630,
            })
        );
        assert!(!belt_walking(&state), "walk-away sees the stop in flight");
    }

    #[test]
    fn engage_on_the_card_is_the_engage_press() {
        let (mut m, _) = card_up();
        let mut card = still_deck();
        engage(&mut card, true, &mut m, T0 + 16 * MIN).unwrap();

        // The HUD's Engage on a still belt (`toggle_start`), and the start
        // shortcut: the same start.
        for action in [DeckAction::ToggleStart, DeckAction::Start] {
            let mut hud = still_deck();
            hud.trigger_action(action);
            assert_eq!(card.handshake_step, hud.handshake_step);
            assert_eq!(card.manual_intent, hud.manual_intent);
            assert_eq!(card.hold_auto_start, hud.hold_auto_start);
            assert_eq!(
                card.start_requested_at.is_some(),
                hud.start_requested_at.is_some()
            );
        }
        assert_eq!(card.handshake_step, HandshakeStep::Priming);
        assert!(!card.hold_auto_start, "the press releases the hold");
        assert!(!m.show_card(), "the card steps aside for the walk");
    }

    #[test]
    fn engage_without_a_link_starts_nothing_and_says_so() {
        let (mut m, _) = card_up();
        let mut state = still_deck();
        let r = engage(&mut state, false, &mut m, T0 + 16 * MIN);
        assert_eq!(r, Err(ENGAGE_OFFLINE.to_string()));
        assert_eq!(state.handshake_step, HandshakeStep::Idle);
        assert_eq!(state.manual_intent, None);
        assert!(state.hold_auto_start);
        assert!(m.show_card(), "the card stays to be pressed again");
        assert_eq!(m.pending_program_id(), None, "nothing is kept for later");
    }

    #[test]
    fn engage_on_a_deck_in_standby_is_refused_and_the_card_stays() {
        let (mut m, _) = card_up();
        let mut state = OrchestratorState {
            deck_standby: true,
            ..still_deck()
        };
        engage(&mut state, true, &mut m, T0 + 16 * MIN).unwrap();
        assert_eq!(state.handshake_step, HandshakeStep::Idle);
        assert!(state.start_requested_at.is_none());
        assert!(state.start_blocked, "nothing starts it once it wakes");
        assert!(m.show_card());
        assert_eq!(
            state.start_press,
            crate::link::StartPress::Engage,
            "the next start is Engage's again"
        );
    }
}

// The persistent HUD cards. Unlike toasts, each stays until it is acted on;
// Rust names the one that shows (`hud_card`).

import { useEffect, useState } from "react";
import type { AppSnapshot, BlinkStep, HudCard } from "../ipc";
import { formatDuration } from "../format";
import { PLAIN } from "../names";
import { formatChange, formatDeskDays } from "../dashboard/history/weekly";
import { describePlan, finishClock } from "../dashboard/programs/format";
import { isMoving, startOf } from "../state/linkStatus";
import { deckAsleep, RESUME_WORDS, resumeWord, startLine, WAKE_FIRST } from "./status";
import { Swap } from "../components/Swap";
import { HudNote } from "./HudNote";
import { Codename } from "./Codename";
import { SmallButton } from "./SmallButton";
import { WrapRow } from "../dashboard/lineup";
import { useHudSend } from "./useHudSend";

/**
 * Belt service reminder. Not a toast: it stays until the service is marked
 * done, and that takes two clicks so a stray one can't clear it.
 */
/** A codename in a sentence kept whole: RE-JACK's hyphen never breaks the line (U+2011). */
const unbroken = (word: string) => word.replace(/-/g, "‑");

/** The service button's two presses. */
const SERVICED_WORDS = ["MARK SERVICED", "CONFIRM?"];

export function MaintenanceCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const [arming, setArming] = useState(false);
  useEffect(() => {
    if (!arming) return;
    const t = setTimeout(() => setArming(false), 4000); // time for the second press, short enough that a stray one disarms
    return () => clearTimeout(t);
  }, [arming]);

  const m = snapshot.maintenance;
  const usage = m.basis === "hours" ? `${m.hours_since.toFixed(1)} h` : `${Math.round(m.distance_since_km)} km`;
  return (
    <div className="hud-toast hud-card hud-maint accent-yellow" role="alert">
      <div className="hud-toast-body">
        <span className="hud-label">BELT SERVICE DUE</span>
        <span className="hud-toast-message">
          {usage} · {m.days_since} days since last
        </span>
        <span className="hud-sub">Lubricate your deck with silicone oil.</span>
      </div>
      <WrapRow className="hud-card-actions">
        <SmallButton
          onClick={() => {
            if (arming) send({ type: "maintenance_mark_serviced" });
            setArming(!arming);
          }}
        >
          <Swap shown={arming ? "CONFIRM?" : "MARK SERVICED"} all={SERVICED_WORDS} glitch />
        </SmallButton>
      </WrapRow>
      <HudNote error={error} />
    </div>
  );
}

/**
 * Last week's summary, shown on the first walk of a new week. Persistent like
 * the maintenance card: it stays until OK, which Rust remembers per ISO week.
 */
export function WeeklyCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const w = snapshot.weekly.last_week;
  const change = formatChange(snapshot.weekly.distance_change);
  return (
    <div className="hud-toast hud-card hud-weekly accent-cyan" role="status">
      <div className="hud-toast-body">
        <span className="hud-label">LAST WEEK</span>
        <div className="hud-weekly-main">
          <span className="hud-value">
            {w.distance_km.toFixed(1)}
            <span className="hud-unit">km</span>
          </span>
          {change && <span className={`hud-weekly-change tone-${change.tone}`}>{change.text}</span>}
        </div>
        <span className="hud-sub">
          {formatDeskDays(w)} · {formatDuration(w.duration_s)}
        </span>
      </div>
      <WrapRow className="hud-card-actions">
        <SmallButton onClick={() => send({ type: "weekly_summary_ack" })}>OK</SmallButton>
      </WrapRow>
      <HudNote error={error} />
    </div>
  );
}

/** The card's one line under its buttons, if the treadmill's state needs one. */
function seatedLine(snapshot: AppSnapshot, programs: number): string | null {
  const queued = snapshot.programs.find((p) => p.id === snapshot.seated.pending_program_id);
  if (queued) return `${queued.name} starts when your treadmill is on.`;
  // Only an unlinked treadmill queues a program; one linked but asleep refuses every start.
  if (!snapshot.connection.connected && programs > 0) return "Treadmill offline. Turn on your treadmill or queue a program.";
  if (!snapshot.connection.connected) return "Treadmill offline. Turn on your treadmill to engage.";
  if (snapshot.deck.standby) return WAKE_FIRST;
  return null;
}

/** SNOOZE's lengths in turn (Rust's 15, 30, then 60 minutes), so the button keeps one size. */
const SNOOZE_LENGTHS = ["wait 15 min", "wait 30 min", "wait 60 min"];

/**
 * Belt still too long: a nudge to get up and walk. Persistent like the maintenance
 * card: it stays until acted on. ENGAGE is the HUD's Engage (a plain walk), and
 * needs the treadmill on; a program button starts it now, or, with the
 * treadmill off, remembers it and starts it as soon as the treadmill connects
 * (Rust drops it after 15 minutes). SNOOZE brings it back in 15 minutes, then
 * 30, then 60. Left unanswered for a minute, it folds into the strip's
 * ATROPHY_WARNING readout (`SeatedReadout`).
 */
export function SeatedCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const s = snapshot.seated;
  const programs = s.program_ids.flatMap((id) => snapshot.programs.find((p) => p.id === id) ?? []);
  const line = seatedLine(snapshot, programs.length);
  // Only a start this card's own ENGAGE made: a failed Engage or GO elsewhere shows under that control.
  const note = error ?? startOf(snapshot, "seated_engage").failure;
  // Linked but asleep: every button here is refused until the deck wakes. The card's one line
  // says so once (`seatedLine`), and each button's tooltip repeats it; the buttons carry no line of their own.
  const asleep = deckAsleep(snapshot);
  return (
    <div className={`hud-toast hud-card hud-seated accent-yellow${asleep ? " is-asleep" : ""}`} role="alert">
      <div className="hud-toast-body">
        <span className="hud-label">
        <Codename text="ATROPHY_WARNING" />
      </span>
        <span className="hud-plain">{PLAIN.ATROPHY_WARNING}</span>
        <span className="hud-toast-message">{s.seated_minutes} min idle</span>
        {/* Read before the buttons: why they wait, or what is queued. A failed press says more, under the buttons. */}
        {!note && line && <span className="hud-sub">{line}</span>}
      </div>
      {/* Two to a row, like RUN PROGRAM's tiles; an odd last one takes the row (hud.css).
          While the deck sleeps the buttons dim; a press still goes to Rust, which refuses it. */}
      {programs.length > 0 && (
        <div className="hud-seated-programs">
          {programs.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`hud-btn hud-btn-program wrap-item${p.id === s.pending_program_id ? " is-queued" : ""}`}
              aria-pressed={p.id === s.pending_program_id}
              title={asleep ? `${p.name}: ${WAKE_FIRST}` : describePlan(p)}
              onClick={() => send({ type: "seated_start", id: p.id })}
            >
              {p.name}
            </button>
          ))}
        </div>
      )}
      {/* One action row across the card: SNOOZE, then ENGAGE outlined with its plain line, as the
          panel's (a fill means a toggle that is on). */}
      <WrapRow className="hud-card-actions">
        {/* SNOOZE over its length, the same two-line shape as ENGAGE beside it, so both fit one row. */}
        <SmallButton
          className="hud-btn-secondary"
          sub={`wait ${s.snooze_minutes} min`}
          subs={SNOOZE_LENGTHS}
          onClick={() => send({ type: "seated_snooze" })}
        >
          SNOOZE
        </SmallButton>
        <SmallButton
          className="hud-seated-engage accent-cyan"
          // The speed a press starts at; the card's own line says once why a press would wait.
          sub={startLine(snapshot.deck.engage_speed_kmh)}
          disabled={!snapshot.connection.connected}
          title={asleep ? WAKE_FIRST : "Start a plain walk, the same as ENGAGE on your HUD."}
          onClick={() => void send({ type: "seated_engage" })}
        >
          ENGAGE
        </SmallButton>
      </WrapRow>
      {/* One line at a time, under the buttons: a failed press says more than the standing hint. */}
      <HudNote error={note} />
    </div>
  );
}

/**
 * Eye break (OCULAR_IMPLANT): a quiet heads-up a minute ahead, then the
 * cooldown with its countdown and SKIP. A break set for a running program's
 * rest (`at_rest`) waits for it and pauses nothing; one moved earlier to fit
 * the rest (`moved_to_rest`) says so. A break due while the belt walks waits
 * for the walk to end (`waiting`, DEFERRED, with the clock time the belt
 * is paused for it); past that wait the belt is paused (with "Pause the belt"
 * on). No tones while the microphone is in use (`silent`). After the break, while that pause holds, the card asks
 * GO or RE-JACK (the word for what the press resumes) or STAY STILL. Nothing here
 * starts the belt by itself. During the break the card shows the guided blink
 * step (`blink`: SHUTTER // CLOSE, SQUEEZE, OPEN). Rust counts the time and owns
 * the pause; the tones are played by the HUD (`useEyeBreakTones`).
 */

/** When a DEFERRED break pauses the walk, on the PC clock and kept whole on one line. */
const pauseClock = (seconds: number) => finishClock(seconds, new Date()).replace(/ /g, String.fromCharCode(160));

const shutterCue = (step: BlinkStep) => `SHUTTER // ${step.toUpperCase()}`;
const BLINK_STEPS: BlinkStep[] = ["close", "squeeze", "open"];

/**
 * The cooldown's one line under its countdown. With tones on, what ends the break (eyes closed,
 * that is the line that matters); with no guided step, look away; else that your belt is paused.
 * A guided step's own words (SHUTTER // CLOSE) already say what to do, so no line repeats them.
 * The line stays the same for the whole break, so nothing under it moves.
 */
function breakLine(e: AppSnapshot["eye_break"]): string | null {
  if (!e.blink) return "Look away from your screen.";
  if (e.sound) return e.silent ? "No tones while your microphone is on." : "Two rising tones end the break.";
  return e.holds_belt ? "Your belt is paused." : null;
}

/**
 * Whether this break pauses your belt, for the card's one colour in every phase: yellow (with a
 * yellow SKIP BREAK) when it does, cyan when it leaves your belt alone. A heads-up pauses it when
 * "Pause the belt" is on, your belt walks and the break isn't set for a program's rest; a wait for
 * the walk to end always does; the break and the resume card while it holds your belt.
 */
function breakPausesBelt(snapshot: AppSnapshot): boolean {
  const e = snapshot.eye_break;
  if (e.phase === "waiting") return true;
  if (e.phase === "upcoming") return e.pause_belt && !e.at_rest && isMoving(snapshot.deck);
  return e.holds_belt;
}

export function EyeBreakCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const e = snapshot.eye_break;
  const accent = breakPausesBelt(snapshot) ? "yellow" : "cyan";
  if (e.phase === "complete") {
    const resume = resumeLook(snapshot);
    return (
      <div className={`hud-toast hud-card hud-eyebreak accent-${accent}`} role="alert">
        <div className="hud-toast-body">
          <span className="hud-toast-message">
            <Codename text="OCULAR_IMPLANT // RECALIBRATED" />
          </span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          <span className="hud-sub">Your belt stays paused until you press {unbroken(resumeWord(snapshot))}.</span>
        </div>
        {/* GO (or RE-JACK) as the panel draws it, word, line and colour, then STAY STILL: one
            row across the card while both fit, else one a row (a wrap row, lineup.css). */}
        <WrapRow className="hud-card-actions hud-card-transport hud-eyebreak-actions">
          <SmallButton
            className={`accent-${resume.accent}`}
            sub={resume.sub}
            subs={["resume belt", "resume program"]}
            onClick={() => send({ type: "eye_break_resume" })}
          >
            <Swap shown={resumeWord(snapshot)} all={RESUME_WORDS} glitch />
          </SmallButton>
          {/* A plain line like the button beside it, so the two names share a baseline. */}
          <SmallButton className="hud-btn-secondary" sub="keep belt paused" title="Keep your belt paused." onClick={() => send({ type: "eye_break_stay_still" })}>
            STAY STILL
          </SmallButton>
        </WrapRow>
        <HudNote error={error} />
      </div>
    );
  }
  const onBreak = e.phase === "break";
  const line = onBreak ? breakLine(e) : null;
  return (
    <div className={`hud-toast hud-card hud-eyebreak accent-${accent}`} role="alert">
      {onBreak ? (
        <div className="hud-toast-body">
          <span className="hud-toast-message">
            <Codename text="OCULAR_IMPLANT // COOLDOWN" />
          </span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          {/* The step on one line, under the countdown in size: the count is the number to glance at. */}
          {e.blink && <Swap glitch className="hud-eyebreak-cue" shown={shutterCue(e.blink)} all={BLINK_STEPS.map(shutterCue)} align="start" />}
          <Swap className="hud-eyebreak-count" shown={`${e.remaining_s} s`} keep align="start" />
          {/* END_TONE (eyeBreakTones.ts) plays as the break ends, only while tones are on and the mic is free. */}
          {line && <span className="hud-sub">{line}</span>}
        </div>
      ) : e.phase === "waiting" ? (
        <div className="hud-toast-body">
          <span className="hud-toast-message">
            <Codename text="OCULAR_IMPLANT // DEFERRED" />
          </span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          {/* A clock time, like the program's ENDS, so the two never read as one countdown.
              Stopping the belt sooner starts the break sooner. */}
          <span className="hud-sub">{`Your belt pauses for your eye break at ${pauseClock(e.remaining_s)}.`}</span>
        </div>
      ) : (
        <div className="hud-toast-body">
          <span className="hud-label">
            <Codename text="OCULAR_IMPLANT" />
          </span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          <Swap className="hud-toast-message" shown={`COOLDOWN in ${e.remaining_s}\u00a0s`} keep align="start" />
          <span className="hud-sub">
            Finish what you are typing, then look away.
            {e.moved_to_rest
              ? " Your eye break moved earlier to fit your program's rest."
              : e.at_rest
                ? " Your eye break starts at your program's rest."
                : ""}
          </span>
        </div>
      )}
      <WrapRow className="hud-card-actions">
        <SmallButton title="Skip the eye break." onClick={() => send({ type: "eye_break_skip" })}>
          SKIP BREAK
        </SmallButton>
      </WrapRow>
      <HudNote error={error} />
    </div>
  );
}

/**
 * A new version is ready, shown once per version. NOTES opens the dashboard
 * on the release notes, where Install is (the HUD never installs blind);
 * LATER just hides the card.
 */
export function UpdateCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const version = snapshot.update.offer?.version;
  if (!version) return null;
  return (
    <div className="hud-toast hud-card hud-update accent-cyan" role="status">
      <div className="hud-toast-body">
        <span className="hud-toast-message">
          UPDATE READY // <span className="hud-keep-case">v{version}</span>
        </span>
        <span className="hud-sub">NOTES opens your release notes and INSTALL.</span>
      </div>
      <WrapRow className="hud-card-actions">
        <SmallButton title="Open the release notes in the dashboard." onClick={() => send({ type: "update_hud_card", open: true })}>
          NOTES
        </SmallButton>
        <SmallButton className="hud-btn-secondary" onClick={() => send({ type: "update_hud_card", open: false })}>
          NOT NOW
        </SmallButton>
      </WrapRow>
      <HudNote error={error} />
    </div>
  );
}

/** RE-JACK, or GO on a paused program, as the panel's main button draws it: word, plain line, colour. */
function resumeLook(snapshot: AppSnapshot): { sub: string; accent: "cyan" | "yellow" } {
  return resumeWord(snapshot) === "GO" ? { sub: "resume program", accent: "yellow" } : { sub: "resume belt", accent: "cyan" };
}

/** The stopped card's title while the Stop is on its way, then once the treadmill reports the belt still. */
const WALKAWAY_TITLES = ["WALK-AWAY // STOPPING", "WALK-AWAY // BELT STOPPED"];

/**
 * Walk-away safety (Rust's `walkaway.rs`, #463). The warning counts down to a
 * stop after a long time with no keyboard or mouse input (any input or STAY
 * cancels it). Walk-away ends the walk: Rust stops the belt at once, ends any
 * program and saves the walk without the minutes the belt ran empty. The
 * stopped card only reports it: OK hides it, and walking again is an ordinary
 * new start (Engage). No RE-JACK: there is nothing kept to resume.
 */
export function WalkAwayCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const w = snapshot.walkaway;
  // FOOTFALL: the treadmill's steps count as input on this connection.
  const steps = w.steps_input && w.deck_steps.live;
  if (w.card === "warning") {
    return (
      <div className="hud-toast hud-card hud-walkaway accent-yellow" role="alert">
        <div className="hud-toast-body">
          <Swap className="hud-toast-message" shown={`WALK-AWAY // STOPPING in ${w.stop_in_s}\u00a0s`} keep align="start" />
          <span className="hud-sub">
            {`No ${steps ? "footsteps or input" : "input"} for ${w.idle_minutes}\u00a0min. Move your mouse or press STAY to keep walking.`}
          </span>
        </div>
        <WrapRow className="hud-card-actions">
          <SmallButton onClick={() => send({ type: "walkaway_stay" })}>STAY</SmallButton>
        </WrapRow>
        <HudNote error={error} />
      </div>
    );
  }
  if (w.card !== "stopped") return null;
  const why =
    w.reason === "lock"
      ? `You locked your ${snapshot.platform.computer}.`
      : `No ${steps ? "footsteps, keyboard or mouse input" : "keyboard or mouse input"} for ${w.idle_minutes}\u00a0min.`;
  return (
    <div className="hud-toast hud-card hud-walkaway accent-yellow" role="alert">
      <div className="hud-toast-body">
        <Swap className="hud-toast-message" shown={WALKAWAY_TITLES[w.belt_stopped ? 1 : 0]} all={WALKAWAY_TITLES} glitch align="start" />
        <span className="hud-sub">{why}</span>
        {w.belt_stopped ? (
          <span className="hud-sub">
            {w.reason === "lock" ? "Walk saved to History." : "Walk saved to History without the empty minutes."}
          </span>
        ) : (
          <span className="hud-sub">Waiting for your treadmill to report a still belt.</span>
        )}
      </div>
      <WrapRow className="hud-card-actions">
        <SmallButton title="Hide WALK-AWAY card." onClick={() => send({ type: "walkaway_ok" })}>
          OK
        </SmallButton>
      </WrapRow>
      <HudNote error={error} />
    </div>
  );
}

/**
 * The card's title while the Stop is on its way, once the treadmill has ignored it past
 * Rust's `STOP_TIMEOUT` (Rust keeps sending it), and once the treadmill reports the belt out of Running.
 */
const DEADMAN_TITLES = ["DEADMAN_SWITCH // STOPPING", "DEADMAN_SWITCH // BELT RUNNING", "DEADMAN_SWITCH // BELT STOPPED"];

/**
 * DEADMAN_SWITCH, the footfall safety stop (Rust's `footfall_stop.rs`): the
 * deck's step sensor saw no step for `silence_s` on a running belt, and Rust
 * stopped it and ended any program. The card only reports the stop: OK hides
 * it, and walking again is an ordinary new start (Engage). Yellow, the warning
 * role: the card carries no destructive control, and magenta is kept for those.
 */
export function FootfallStopCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const f = snapshot.footfall_stop;
  if (!f.card) return null;
  const why =
    f.card.reason === "link_lost"
      ? "Bluetooth link dropped while your belt ran with no footsteps."
      : `No footsteps for ${f.silence_s}\u00a0s on a running belt.`;
  return (
    <div className="hud-toast hud-card hud-walkaway accent-yellow" role="alert">
      <div className="hud-toast-body">
        <Swap className="hud-toast-message" shown={DEADMAN_TITLES[f.card.stopped ? 2 : f.card.ignored ? 1 : 0]} all={DEADMAN_TITLES} glitch align="start" />
        <span className="hud-plain">{PLAIN.DEADMAN_SWITCH}</span>
        <span className="hud-sub">{why}</span>
        {f.card.stopped ? (
          <span className="hud-sub">Walk saved to History.</span>
        ) : f.card.ignored ? (
          <>
            <span className="hud-sub">Your treadmill ignores every stop command.</span>
            <span className="hud-sub">Press stop on your treadmill's console or remote.</span>
          </>
        ) : (
          <span className="hud-sub">Waiting for your treadmill to report a still belt.</span>
        )}
      </div>
      <WrapRow className="hud-card-actions">
        <SmallButton title="Hide DEADMAN_SWITCH card." onClick={() => send({ type: "footfall_stop_ok" })}>
          OK
        </SmallButton>
      </WrapRow>
      <HudNote error={error} />
    </div>
  );
}

/** The one card Rust picked (`hud_card`), or nothing. */
export function HudCardView({ card, snapshot }: { card: HudCard; snapshot: AppSnapshot }) {
  switch (card) {
    case "footfall_stop":
      return <FootfallStopCard snapshot={snapshot} />;
    case "walk_away":
      return <WalkAwayCard snapshot={snapshot} />;
    case "eye_break":
      return snapshot.eye_break.phase === "idle" ? null : <EyeBreakCard snapshot={snapshot} />;
    case "seated":
      return <SeatedCard snapshot={snapshot} />;
    case "weekly":
      return <WeeklyCard snapshot={snapshot} />;
    case "maintenance":
      return <MaintenanceCard snapshot={snapshot} />;
    case "update":
      return <UpdateCard snapshot={snapshot} />;
    case "none":
      return null;
  }
}

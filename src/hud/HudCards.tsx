// The persistent HUD cards. Unlike toasts, each stays until it is acted on;
// Rust names the one that shows (`hud_card`).

import { useEffect, useState } from "react";
import type { AppSnapshot, BlinkStep, HudCard } from "../ipc";
import { formatDuration } from "../format";
import { PLAIN } from "../names";
import { formatChange, formatDeskDays } from "../dashboard/history/weekly";
import { describePlan, finishClock } from "../dashboard/programs/format";
import { startOf } from "../state/linkStatus";
import { deckAsleep, RESUME_WORDS, resumeWord, WAKE_FIRST, WAKE_FIRST_SUB } from "./status";
import { Swap } from "../components/Swap";
import { HudNote } from "./HudNote";
import { DumpName } from "./DumpName";
import { SmallButton } from "./SmallButton";
import { useHudSend } from "./useHudSend";

/**
 * Belt service reminder. Not a toast: it stays until the service is marked
 * done, and that takes two clicks so a stray one can't clear it.
 */
/** The service button's two presses. */
const SERVICED_WORDS = ["SERVICED", "CONFIRM?"];

export function MaintenanceCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const [arming, setArming] = useState(false);
  useEffect(() => {
    if (!arming) return;
    const t = setTimeout(() => setArming(false), 4000); // time for the second press, short enough that a stray one disarms
    return () => clearTimeout(t);
  }, [arming]);

  const m = snapshot.maintenance;
  const usage = m.basis === "hours" ? `${m.hours_since.toFixed(1)} H` : `${Math.round(m.distance_since_km)} KM`;
  return (
    <div className="hud-toast hud-maint accent-yellow" role="alert">
      <div className="hud-toast-body">
        <span className="hud-label">BELT SERVICE DUE</span>
        <span className="hud-toast-message">
          {usage} · {m.days_since} DAYS SINCE LAST
        </span>
        <span className="hud-sub">Lubricate your deck with silicone oil.</span>
        <HudNote error={error} />
      </div>
      <SmallButton
        onClick={() => {
          if (arming) send({ type: "maintenance_mark_serviced" });
          setArming(!arming);
        }}
      >
        <Swap shown={arming ? "CONFIRM?" : "SERVICED"} all={SERVICED_WORDS} glitch />
      </SmallButton>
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
    <div className="hud-toast hud-weekly accent-cyan" role="status">
      <div className="hud-toast-body">
        <span className="hud-label">LAST WEEK</span>
        <div className="hud-weekly-main">
          <span className="hud-value">
            {w.distance_km.toFixed(1)}
            <span className="hud-unit">KM</span>
          </span>
          {change && <span className={`hud-weekly-change tone-${change.tone}`}>{change.text}</span>}
        </div>
        <span className="hud-sub">
          {formatDeskDays(w).toUpperCase()} · {formatDuration(w.duration_s).toUpperCase()}
        </span>
        <HudNote error={error} />
      </div>
      <SmallButton onClick={() => send({ type: "weekly_summary_ack" })}>OK</SmallButton>
    </div>
  );
}

/** The card's one line under its buttons, if the treadmill's state needs one. */
function seatedLine(snapshot: AppSnapshot, programs: number): string | null {
  const queued = snapshot.programs.find((p) => p.id === snapshot.seated.pending_program_id);
  if (queued) return `${queued.name} starts when your treadmill is on.`;
  // Only an unlinked treadmill queues a program; one linked but asleep refuses every start.
  if (!snapshot.connection.connected && programs > 0) return "Treadmill off. Turn on your treadmill or queue a program.";
  if (!snapshot.connection.connected) return "Treadmill off. Turn on your treadmill to engage.";
  if (snapshot.deck.standby) return WAKE_FIRST;
  return null;
}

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
  // Linked but asleep: every button here is refused until the deck wakes, so each says so before the press.
  const asleep = deckAsleep(snapshot);
  return (
    <div className="hud-toast hud-seated accent-yellow" role="alert">
      <div className="hud-toast-body">
        <span className="hud-label">ATROPHY_WARNING</span>
        <span className="hud-plain">{PLAIN.ATROPHY_WARNING}</span>
        <span className="hud-toast-message">{s.seated_minutes} MIN IDLE</span>
      </div>
      <button
        type="button"
        className={`hud-btn hud-seated-engage accent-cyan${asleep ? " is-asleep" : ""}`}
        disabled={!snapshot.connection.connected}
        title={asleep ? WAKE_FIRST : "Start a plain walk, the same as Engage."}
        onClick={() => void send({ type: "seated_engage" })}
      >
        ENGAGE
        {asleep && " "}
        {asleep && <span className="hud-btn-sub">{WAKE_FIRST_SUB}</span>}
      </button>
      {programs.length > 0 && (
        <div className="hud-seated-programs">
          {programs.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`hud-btn hud-btn-program${p.id === s.pending_program_id ? " is-queued" : ""}${asleep ? " is-asleep" : ""}`}
              aria-pressed={p.id === s.pending_program_id}
              title={asleep ? `${p.name}: ${WAKE_FIRST}` : describePlan(p)}
              onClick={() => send({ type: "seated_start", id: p.id })}
            >
              {p.name}
              {asleep && " "}
              {asleep && <span className="hud-btn-sub">{WAKE_FIRST_SUB}</span>}
            </button>
          ))}
        </div>
      )}
      {/* One line at a time: a failed press says more than the standing hint. */}
      {note ? <HudNote error={note} /> : line && <span className="hud-sub">{line}</span>}
      <div className="hud-seated-actions">
        <SmallButton onClick={() => send({ type: "seated_snooze" })}>SNOOZE {s.snooze_minutes} MIN</SmallButton>
      </div>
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
/** The cooldown's line: the blink step's hint, or look away; and whether the belt is paused for it. */
const breakHint = (blink: BlinkStep | null, holdsBelt: boolean) =>
  `${blink ? BLINK_HINT[blink] : "Look away from your screen."}${holdsBelt ? " Your belt is paused." : ""}`;

/** What each guided blink step asks, for when the tones are off. */
const BLINK_HINT: Record<BlinkStep, string> = {
  close: "Close your eyes and hold them closed.",
  squeeze: "Squeeze your eyelids gently.",
  open: "Open your eyes and look far away.",
};

export function EyeBreakCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const e = snapshot.eye_break;
  if (e.phase === "complete") {
    return (
      <div className="hud-toast hud-eyebreak accent-cyan" role="alert">
        <div className="hud-toast-body">
          <span className="hud-toast-message">OCULAR_IMPLANT // RECALIBRATED</span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          <span className="hud-sub">Your belt stays paused until you press {resumeWord(snapshot)}.</span>
        </div>
        <HudNote error={error} />
        <div className="hud-seated-actions">
          <SmallButton onClick={() => send({ type: "eye_break_resume" })}>
            <Swap shown={resumeWord(snapshot)} all={RESUME_WORDS} glitch />
          </SmallButton>
          <SmallButton onClick={() => send({ type: "eye_break_stay_still" })}>STAY STILL</SmallButton>
        </div>
      </div>
    );
  }
  const onBreak = e.phase === "break";
  return (
    <div className="hud-toast hud-eyebreak accent-cyan" role="alert">
      {onBreak ? (
        <div className="hud-toast-body">
          <span className="hud-toast-message">OCULAR_IMPLANT // COOLDOWN</span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          {e.blink && <Swap glitch className="hud-eyebreak-cue" shown={shutterCue(e.blink)} all={(Object.keys(BLINK_HINT) as BlinkStep[]).map(shutterCue)} align="start" />}
          <Swap className="hud-eyebreak-count" shown={`${e.remaining_s} S`} keep align="start" />
          {/* Each blink step's hint keeps the room of the longest, so SKIP BREAK under it stays put. */}
          <Swap
            className="hud-sub"
            shown={breakHint(e.blink, e.holds_belt)}
            all={e.blink ? (Object.keys(BLINK_HINT) as BlinkStep[]).map((b) => breakHint(b, e.holds_belt)) : []}
            align="start"
          />
          {/* END_TONE (eyeBreakTones.ts) plays as the break ends, only while tones are on and the mic is free. */}
          {e.sound && !e.silent && <span className="hud-sub">Two rising tones end the break.</span>}
          {e.sound && e.silent && <span className="hud-sub">No tones while your microphone is on.</span>}
        </div>
      ) : e.phase === "waiting" ? (
        <div className="hud-toast-body">
          <span className="hud-toast-message">OCULAR_IMPLANT // DEFERRED</span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          {/* A clock time, like the program's ENDS, so the two never read as one countdown.
              Stopping the belt sooner starts the break sooner. */}
          <span className="hud-sub">{`Your belt pauses for your eye break at ${pauseClock(e.remaining_s)}.`}</span>
        </div>
      ) : (
        <div className="hud-toast-body">
          <span className="hud-label">OCULAR_IMPLANT</span>
          <span className="hud-plain">{PLAIN.OCULAR_IMPLANT}</span>
          <Swap className="hud-toast-message" shown={`IMPLANT COOLDOWN IN ${e.remaining_s} S`} keep align="start" />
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
      <HudNote error={error} />
      <div className="hud-seated-actions">
        <SmallButton title="Skip the eye break." onClick={() => send({ type: "eye_break_skip" })}>
          SKIP BREAK
        </SmallButton>
      </div>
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
    <div className="hud-toast hud-update accent-cyan" role="status">
      <div className="hud-toast-body">
        <span className="hud-toast-message">UPDATE READY // v{version}</span>
        <span className="hud-sub">Read the release notes in the dashboard, then press Install.</span>
        <HudNote error={error} />
      </div>
      <div className="hud-walkaway-actions">
        <SmallButton title="Open the release notes in the dashboard." onClick={() => send({ type: "update_hud_card", open: true })}>
          NOTES
        </SmallButton>
        <SmallButton onClick={() => send({ type: "update_hud_card", open: false })}>LATER</SmallButton>
      </div>
    </div>
  );
}

/**
 * Walk-away safety. The warning counts down to a pause after a long time with
 * no keyboard or mouse input (any input or STAY cancels it); after a pause,
 * the belt never restarts by itself, so the card waits for RE-JACK (GO on a paused program) or DUMP.
 */
export function WalkAwayCard({ snapshot }: { snapshot: AppSnapshot }) {
  const { send, error } = useHudSend();
  const w = snapshot.walkaway;
  // FOOTFALL: the treadmill's steps count as input on this connection.
  const steps = w.steps_input && w.deck_steps.live;
  if (w.card === "warning") {
    return (
      <div className="hud-toast hud-walkaway accent-yellow" role="alert">
        <div className="hud-toast-body">
          <Swap className="hud-toast-message" shown={`WALK-AWAY // PAUSING IN ${w.pause_in_s}s`} keep align="start" />
          <span className="hud-sub">
            {`No ${steps ? "footsteps or input" : "input"} for ${w.idle_minutes} minutes. Move your mouse or press STAY to keep walking.`}
          </span>
          <HudNote error={error} />
        </div>
        <div className="hud-walkaway-actions">
          <SmallButton onClick={() => send({ type: "walkaway_stay" })}>STAY</SmallButton>
        </div>
      </div>
    );
  }
  const why =
    w.reason === "lock"
      ? `You locked the ${snapshot.platform.computer}.`
      : `No ${steps ? "footsteps, keyboard or mouse input" : "keyboard or mouse input"} for ${w.idle_minutes} minutes.`;
  return (
    <div className="hud-toast hud-walkaway accent-yellow" role="alert">
      <div className="hud-toast-body">
        <span className="hud-toast-message">WALK-AWAY // BELT PAUSED</span>
        <span className="hud-sub">{why} Your session is kept. Press {resumeWord(snapshot)} when you are back.</span>
        <HudNote error={error} />
      </div>
      <div className="hud-walkaway-actions">
        <SmallButton className="hud-btn-primary accent-cyan" onClick={() => send({ type: "walkaway_resume" })}>
          <Swap shown={resumeWord(snapshot)} all={RESUME_WORDS} glitch />
        </SmallButton>
        <SmallButton
          className="hud-btn-dump"
          sub="end walk"
          title="Stop your belt and end your session."
          onClick={() => send({ type: "walkaway_end" })}
        >
          <DumpName />
        </SmallButton>
      </div>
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
    <div className="hud-toast hud-walkaway accent-yellow" role="alert">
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
        <HudNote error={error} />
      </div>
      <div className="hud-walkaway-actions">
        <SmallButton title="Hide DEADMAN_SWITCH card." onClick={() => send({ type: "footfall_stop_ok" })}>
          OK
        </SmallButton>
      </div>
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

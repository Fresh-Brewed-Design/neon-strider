import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { ActiveProgram, AppSnapshot, Command, HudWidget, ProgramWait, PulseTarget, ZoneBand } from "../ipc";
import { describePlan, doneForms, endSub, endSubs, NEXT_SUB, nowReading, PASS_SUB, PROGRAM_WAITS, progressText, READOUT, waitHeadline, type NowReading } from "../dashboard/programs/format";
import { thenForms } from "./programLine";
import { statWidget } from "../widgets/registry";
import { QuotaBar } from "../widgets/QuotaBar";
import { StatDetail, StatValue } from "../widgets/StatValue";
import { Sparkline } from "../widgets/Sparkline";
import { targetAccent, targetRange, ZONE_ACCENT, zoneSpan } from "../widgets/zone";
import { NoteRow, type PanelNote } from "./HudNote";
import { isMoving, linkState, linkView } from "../state/linkStatus";
import { SmallButton } from "./SmallButton";
import { DumpName } from "./DumpName";
import { beltPauseOnly, DUMP_SUBS, dumpSub, deckAsleep, PROGRAM_LABELS, dumpTitle, engageCommand, engageSubs, ENGAGE_WORDS, engageLabel, engageSub, engageTitle, firstStepLine, FIRST_STEP_HEAD, linkDownTone, offlineText, quietHold, spinningDown, stasisClockOf, WAKE_FIRST, WAKE_FIRST_SUB } from "./status";
import { Swap } from "../components/Swap";
import { STASIS_CLOCK_FORMS } from "../format";
import type { useRelink } from "./useRelink";
import { useWheelSteps } from "./useWheelSteps";

type Send = (c: Command) => Promise<boolean>;

/** One pinned stat, read through the shared widget registry. */
export function StatCell({ id, snapshot }: { id: HudWidget; snapshot: AppSnapshot }) {
  const def = statWidget(id);
  if (!def) return null;
  const { of, unit } = def.read(snapshot);
  const spark = def.spark?.(snapshot);
  const zone = def.zone?.(snapshot);
  const target = def.target?.(snapshot);
  const hasDetail = def.detail !== undefined && def.panelDetail !== false;
  const detail = hasDetail ? def.detail?.(snapshot) : null;
  const quota = def.quota?.(snapshot);
  return (
    <div className={`hud-stat lineup-item accent-${def.accent}${def.walk && !isMoving(snapshot.deck) ? " is-still" : ""}`}>
      <span className="hud-label">{def.label}</span>
      {/* The cell's lines (a lineup item, hud.css): the label, the value, then whatever goes under it. */}
      <span className="hud-stat-line">
        <span className="hud-value">
          <StatValue def={def} snapshot={snapshot} start />
          {/* Dropped in a narrow cell (hud.css), where it would wrap and make the cell taller; the bar stays. */}
          {of && <span className="hud-unit hud-quota-of">{of}</span>}
          {unit && <span className="hud-unit">{unit}</span>}
        </span>
      </span>
      <div className="hud-stat-more">
      {spark && <Sparkline data={spark} className="hud-spark" />}
      {!spark && (typeof def.reserveSpark === "function" ? def.reserveSpark(snapshot) : def.reserveSpark) && <span className="hud-spark hud-reserve" aria-hidden="true" data-testid="hud-spark-reserve" />}
      {zone && <ZoneLine zone={zone} />}
      {target && <TargetLine target={target} />}
      {/* Room for a zone or pulse target line that comes and goes with program steps, so the panel keeps its height. */}
      {!zone && !target && def.reserveZone?.(snapshot) && (
        <div className="hud-zone hud-reserve" aria-hidden="true">
          <span className="hud-zone-label">{BLANK}</span>
          <span className="hud-sub">{BLANK}</span>
        </div>
      )}
      {hasDetail && (
        <span className={`hud-sub hud-stat-detail${detail ? "" : " hud-reserve"}`} aria-hidden={detail ? undefined : true}>
          {detail ? <StatDetail def={def} snapshot={snapshot} text={detail} /> : BLANK}
        </span>
      )}
      </div>
      {quota && <QuotaBar quota={quota} className="hud-quota" />}
    </div>
  );
}

/**
 * Rust's zone word ("ZONE // LOCKED") on one line: a cell too narrow for the whole word drops
 * its "ZONE //" (hud.css), so the word never wraps and the cell keeps the reserve's two lines.
 */
function ZoneWord({ label, accent }: { label: string; accent: string | null }) {
  const cut = label.indexOf("// ");
  const word = cut >= 0 ? label.slice(cut + 3) : label;
  const cls = accent ? `hud-zone-label is-placed accent-${accent}` : "hud-zone-label";
  return (
    <>
      <span className={`${cls} hud-zone-whole`}>{label}</span>
      {word !== label && (
        <span className={`${cls} hud-zone-word`} aria-hidden="true">
          {word}
        </span>
      )}
    </>
  );
}

/** The heart rate zone under PULSE_RATE: Rust's word for under, in or over,
 *  then the range, each on one line. Rust's sentence is the tooltip. */
function ZoneLine({ zone }: { zone: ZoneBand }) {
  const accent = zone.position ? ZONE_ACCENT[zone.position] : null;
  return (
    <div className="hud-zone" title={zone.message} data-testid="hud-zone">
      <ZoneWord label={zone.label} accent={accent} />
      <span className="hud-sub">
        {zoneSpan(zone)}
        <span className="hud-unit"> BPM</span>
      </span>
    </div>
  );
}

/** A cool-down's pulse target under PULSE_RATE: Rust's word for where the
 *  pulse is, then the target. Rust's sentence is the tooltip. */
function TargetLine({ target }: { target: PulseTarget }) {
  const accent = targetAccent(target);
  return (
    <div className="hud-zone" title={target.message} data-testid="hud-pulse-target">
      <ZoneWord label={target.label} accent={accent} />
      <span className="hud-sub">
        {targetRange(target)}
        <span className="hud-unit"> BPM</span>
      </span>
    </div>
  );
}

function Stepper({
  name,
  label,
  spoken,
  value,
  hold,
  accent,
  disabled,
  onDown,
  onUp,
  wheelHint,
}: {
  /** The codename the buttons are named by ("VEL up"). */
  name: string;
  /** The label over the stepper, which says it sets the target. */
  label: string;
  /** What the stepper sets, with its unit, for screen readers ("Velocity target, km/h"). The label
   *  shows no unit: the VEL and TILT readings over it carry KM/H and %. */
  spoken: string;
  value: string;
  /** The value's longest form (the deck's top), so the cell keeps its room. */
  hold: string;
  accent: "cyan" | "magenta";
  disabled: boolean;
  onDown: () => void;
  onUp: () => void;
  wheelHint: string;
}) {
  const wheel = useWheelSteps<HTMLSpanElement>((up) => (up ? onUp() : onDown()), disabled);
  return (
    <div className={`hud-stepper lineup-item accent-${accent}`} role="group" aria-label={spoken}>
      <span className="hud-label">{label}</span>
      <div className="hud-stepper-row">
        <button type="button" className="hud-btn hud-btn-step" disabled={disabled} onClick={onDown} aria-label={`${name} down`}>
          −
        </button>
        <span ref={wheel} className="hud-stepper-value" title={wheelHint}>
          <Swap shown={value} all={[hold]} />
        </span>
        <button type="button" className="hud-btn hud-btn-step" disabled={disabled} onClick={onUp} aria-label={`${name} up`}>
          +
        </button>
      </div>
    </div>
  );
}

/** Quiet note while Neural flow eases the belt off: no toast per change. */
export function NeuralLine({ snapshot }: { snapshot: AppSnapshot }) {
  const n = snapshot.neural;
  if (!n.enabled || !n.active) return null;
  return (
    <div className="hud-neural accent-cyan" title={`Typing: easing ${n.base_kmh.toFixed(1)} to ${n.target_kmh.toFixed(1)} km/h.`}>
      <span className="hud-label">NEURAL_FLUIDITY // {Math.round(n.factor * 100)}%</span>
      <SpeedOf snapshot={snapshot} kmh={n.target_kmh} of={n.base_kmh} />
    </div>
  );
}

/**
 * Quiet line while the belt runs faster than STRIDE_FIT, by hand or from a
 * program. Rust decides when it shows (`deck.above_stride_fit`); it stays
 * while above, with no toast, and nothing here changes the speed.
 */
export function StrideFitLine({ snapshot }: { snapshot: AppSnapshot }) {
  const { deck } = snapshot;
  const fit = deck.stride_fit_kmh;
  if (!deck.above_stride_fit || fit === null) return null;
  return (
    <div
      className="hud-stride accent-yellow"
      data-testid="hud-stride"
      title={`Your belt runs faster than your STRIDE_FIT of ${fit.toFixed(1)} km/h. Slow to ${fit.toFixed(1)} km/h or under.`}
    >
      <span className="hud-label">ABOVE STRIDE_FIT</span>
      {/* "limit" stays at every width: the number is your stride's limit, not your belt's speed. */}
      <span className="hud-stride-speed">
        <span className="hud-stride-limit">limit</span>
        <Speed snapshot={snapshot} kmh={fit} />
        <span className="hud-unit hud-unit-kmh">km/h</span>
      </span>
    </div>
  );
}

/**
 * Quiet line while speed drift sets the belt's speed, so a slow change never
 * looks like a fault. Rust decides when (`speed_drift.state`); its sentence
 * is the tooltip. A speed set by hand ends drift and the line goes.
 */
export function SpeedDriftLine({ snapshot }: { snapshot: AppSnapshot }) {
  const d = snapshot.speed_drift;
  const drifting = d.state === "drifting" || d.state === "held";
  if (!drifting || d.band_low_kmh === null || d.band_high_kmh === null) return null;
  return (
    <div className="hud-drift accent-cyan" data-testid="hud-drift" title={d.message}>
      <span className="hud-label">SPEED DRIFT</span>
      <span className="hud-drift-speed">
        <Speed snapshot={snapshot} kmh={d.band_low_kmh} /> to <Speed snapshot={snapshot} kmh={d.band_high_kmh} />
        <span className="hud-unit">km/h</span>
      </span>
    </div>
  );
}

/**
 * Quiet line while easy stop eases the belt down before stopping it, so a
 * slowing belt never looks like a fault. Rust decides when
 * (`easy_stop.easing`) and gives the countdown; its sentence is the tooltip.
 */
export function EasyStopLine({ snapshot }: { snapshot: AppSnapshot }) {
  const e = snapshot.easy_stop;
  if (!e.easing || e.to_kmh === null) return null;
  return (
    <div className="hud-easystop accent-yellow" data-testid="hud-easystop" title={e.message ?? undefined}>
      <span className="hud-label">EASY STOP</span>
      <span className="hud-easystop-speed">
        to <Speed snapshot={snapshot} kmh={e.to_kmh} />
        <span className="hud-unit">km/h</span>
        {e.stop_in_s !== null && (
          <span className="hud-unit">
            <Swap shown={`${e.stop_in_s} s`} all={[`${Math.max(e.stop_in_s, e.ramp_s)} s`]} align="end" />
          </span>
        )}
      </span>
    </div>
  );
}

/** The speed Quiet now eases to: the quiet setting, never under the deck's slowest. */
function quietKmh(snapshot: AppSnapshot): number {
  return Math.max(snapshot.calls.quiet_kmh, snapshot.deck.min_speed_kmh);
}

/**
 * Quiet line while the belt is held at the quiet speed, by Quiet now or by a
 * call (`quietHold`). A speed set by hand, a program step or a stop ends a
 * press's hold, the call's end puts the speed back, and the line goes.
 */
export function QuietNowLine({ snapshot }: { snapshot: AppSnapshot }) {
  const hold = quietHold(snapshot);
  if (!hold) return null;
  const back = hold.back;
  return (
    <div
      className="hud-quiet accent-cyan"
      data-testid="hud-quiet"
      title={hold.by === "call" ? `After a call, your belt goes back to ${back.toFixed(1)} km/h.` : `QUIET puts ${back.toFixed(1)} km/h back.`}
    >
      <span className="hud-label">QUIET // DAMPED</span>
      <SpeedOf snapshot={snapshot} kmh={quietKmh(snapshot)} of={back} />
    </div>
  );
}

/**
 * A folded ATROPHY_WARNING on the whole panel (#422): the card showed once and
 * went unanswered, so the seated time stays in the status row, last in line.
 * The strip shows the same readout (`SeatedReadout`).
 */
export function SeatedLine({ snapshot }: { snapshot: AppSnapshot }) {
  if (!snapshot.seated.folded) return null;
  return (
    <div className="hud-seated-line accent-yellow" data-testid="hud-seated-line" title="Minutes at your PC since your last walk of 2 minutes or more.">
      <span className="hud-label">ATROPHY_WARNING</span>
      <span className="hud-seated-mins">
        <SeatedMinutes minutes={snapshot.seated.seated_minutes} />
        <span className="hud-unit">min idle</span>
      </span>
    </div>
  );
}

/** A speed in a status line, holding the room of the deck's top speed; it sits against its unit. */
function Speed({ snapshot, kmh }: { snapshot: AppSnapshot; kmh: number }) {
  return <Swap shown={kmh.toFixed(1)} all={[Math.max(snapshot.deck.max_speed_kmh, kmh).toFixed(1)]} align="end" />;
}

/**
 * A status line's speed and the one it comes back to, one format for QUIET and NEURAL_FLUIDITY:
 * "2.0 / 3.5 km/h". A narrow row drops "/ 3.5" first, then the unit (hud.css), so the label keeps
 * its room.
 */
function SpeedOf({ snapshot, kmh, of }: { snapshot: AppSnapshot; kmh: number; of: number }) {
  return (
    <span className="hud-speed-of">
      <Speed snapshot={snapshot} kmh={kmh} />
      <span className="hud-unit hud-back">/ {of.toFixed(1)}</span>
      <span className="hud-unit hud-unit-kmh">km/h</span>
    </span>
  );
}

/** Minutes at the PC since the last walk, holding three digits' room. */
export function SeatedMinutes({ minutes }: { minutes: number }) {
  return <Swap shown={String(minutes)} all={[String(Math.max(minutes, 100))]} align="end" />;
}

/** The STASIS clock's tooltip, the same on the panel and both strips. */
export const STASIS_CLOCK_TITLE = "Time since your belt paused.";

/**
 * The STASIS clock's reading: the time, then PAUSED for a pause you made on your belt. A program
 * that holds or waits for GO says so on its own card, so there the clock stands alone (`paused`).
 */
export function StasisClock({ clock, paused = true }: { clock: string; paused?: boolean }) {
  return (
    <span className="hud-stasis-clock">
      <Swap shown={clock} all={STASIS_CLOCK_FORMS} align="end" />
      {paused && " "}
      {paused && <span className="hud-unit">PAUSED</span>}
    </span>
  );
}

/**
 * The STASIS clock in the whole panel's status row while the belt is paused:
 * how long the pause has lasted (Rust's `deck.paused_for_s`). It has the row
 * to itself, so RE-JACK keeps its plain line and nothing moves as it counts.
 */
export function StasisLine({ snapshot }: { snapshot: AppSnapshot }) {
  const clock = stasisClockOf(snapshot);
  if (clock === null) return null;
  return (
    <div className="hud-stasis-line accent-cyan" data-testid="hud-stasis-line" title={STASIS_CLOCK_TITLE}>
      <span className="hud-label">STASIS</span>{" "}
      <StasisClock clock={clock} paused={beltPauseOnly(snapshot)} />
    </div>
  );
}

/**
 * Quiet line while the HUD holds its non-urgent cards and toasts back,
 * because Windows says a presentation or full-screen app is in front. Rust
 * decides when (`presenting.holding`); the held cards show once it ends.
 */
export function PresentingLine({ snapshot }: { snapshot: AppSnapshot }) {
  if (!snapshot.presenting.holding) return null;
  return (
    <div
      className="hud-presenting accent-cyan"
      data-testid="hud-presenting"
      title="Cards wait until your presentation or full-screen app closes."
    >
      <span className="hud-label">PRESENTING // CARDS DELAYED</span>
    </div>
  );
}

/**
 * Engage / Stasis: one `toggle_start` to Rust, the same press as the shortcut. While a
 * program walks it is the program's HOLD (`program_pause`), and on a paused program its GO,
 * both in the programs' yellow: the one pause and resume on the panel (the program card
 * drops its own HOLD / GO while this button shows). A wait for GO lights it as the card did.
 */
export function EngageButton({
  snapshot,
  send,
  sub = false,
}: {
  snapshot: AppSnapshot;
  send: Send;
  /** A plain line under the codename (the panel and both strips). */
  sub?: boolean;
}) {
  const word = engageLabel(snapshot);
  const program = word === "GO" || word === "HOLD";
  const wait = word === "GO" && snapshot.active_program?.wait != null;
  return (
    <button
      type="button"
      className={`hud-btn hud-btn-main${sub ? " hud-btn-stack lineup-item" : ""}${wait ? " hud-btn-go" : ""} accent-${program ? "yellow" : "cyan"}`}
      disabled={!snapshot.connection.connected || spinningDown(snapshot)}
      title={engageTitle(snapshot)}
      onClick={() => void send(engageCommand(snapshot))}
    >
      {/* Every word and line it can take share one cell each, so it keeps one size and DUMP never moves. */}
      <Swap shown={engageLabel(snapshot)} all={ENGAGE_WORDS} glitch />
      {sub && " "}
      {sub && <Swap glitch className="hud-btn-sub" shown={engageSub(snapshot)} all={engageSubs(snapshot)} tight={[WAKE_FIRST_SUB]} />}
    </button>
  );
}

/**
 * QUIET: Quiet now, one `quiet_now` to Rust. The first press eases a running
 * belt to the quiet speed and the second puts the speed back. Rust refuses a
 * still belt or one already as slow, and says why in the panel's note. While
 * the belt is held quiet, by a press or by a call, the button is filled and
 * its line says what a press does: put the speed back, or during a call keep
 * the belt slow after the call (Rust takes the call's hold over). Every line
 * shares one cell, so the button keeps its width and nothing beside it moves.
 */
/** QUIET's plain lines, each a verb and what it acts on; a press's "set 3.5" holds the room of the deck's top speed. */
const quietBack = (kmh: number) => `set ${kmh.toFixed(1)}`;

function QuietButton({ snapshot, send }: { snapshot: AppSnapshot; send: Send }) {
  const hold = quietHold(snapshot);
  const quiet = quietKmh(snapshot).toFixed(1);
  const back = hold?.back.toFixed(1) ?? "";
  const title =
    hold?.by === "press"
      ? `QUIET holds your belt at ${quiet} km/h. Press again for ${back} km/h.`
      : hold?.by === "call"
        ? `A call holds your belt at ${quiet} km/h. Press to keep ${quiet} km/h after the call.`
        : isMoving(snapshot.deck)
          ? `Ease your belt to ${quiet} km/h.`
          : "Your belt is still. QUIET slows a moving belt.";
  const sub = hold?.by === "press" ? quietBack(hold.back) : hold?.by === "call" ? "keep slow" : "slow down";
  const subs = ["slow down", "keep slow", quietBack(Math.max(snapshot.deck.max_speed_kmh, hold?.back ?? 0))];
  return (
    <button
      type="button"
      className={`hud-btn hud-btn-quiet hud-btn-stack lineup-item accent-cyan${hold ? " is-on" : ""}`}
      aria-pressed={hold !== null}
      disabled={!snapshot.connection.connected || (hold === null && !isMoving(snapshot.deck))}
      title={title}
      onClick={() => void send({ type: "quiet_now" })}
    >
      QUIET{" "}
      <Swap glitch className="hud-btn-sub" shown={sub} all={subs} />
    </button>
  );
}

/**
 * Engage / Stasis, Dump, QUIET and the speed and tilt steppers. A refused
 * press, a deck reply or the link being down shows in the status row over
 * them (`StatusRow`), never between them.
 */
export function Controls({ snapshot, send }: { snapshot: AppSnapshot; send: Send }) {
  const { deck, connection } = snapshot;
  // Every button sends one command to Rust. Nothing here derives the next value
  // from what is on screen, so rapid clicks can't collapse into one step.
  return (
    <div className="hud-module hud-controls">
      <div className="hud-transport lineup">
        {/* Engage keeps its slot in every state, GO included, so a press from habit never lands on DUMP. */}
        <EngageButton snapshot={snapshot} send={send} sub />
        <button
          type="button"
          className="hud-btn hud-btn-stop hud-btn-dump hud-btn-stack lineup-item"
          disabled={!connection.connected || deck.status === "Stopped" || deck.status === "Stopping"}
          title={dumpTitle(snapshot)}
          onClick={() => send({ type: "stop" })}
        >
          <DumpName />{" "}
          <Swap glitch className="hud-btn-sub" shown={dumpSub(snapshot)} all={DUMP_SUBS} />
        </button>
        <QuietButton snapshot={snapshot} send={send} />
      </div>
      <div className="hud-steppers lineup">
        <Stepper
          name="VEL"
          label="VEL TARGET"
          spoken="Velocity target, km/h"
          accent="cyan"
          disabled={!connection.connected}
          value={deck.target_speed_kmh.toFixed(1)}
          hold={Math.max(deck.max_speed_kmh, deck.target_speed_kmh).toFixed(1)}
          onDown={() => send({ type: "nudge_speed", up: false })}
          onUp={() => send({ type: "nudge_speed", up: true })}
          wheelHint="Scroll to change your target speed."
        />
        <Stepper
          name="TILT"
          label="TILT TARGET"
          spoken="Tilt target, %"
          accent="magenta"
          disabled={!connection.connected}
          value={deck.target_incline_pct.toFixed(1)}
          hold={Math.max(deck.max_incline_pct, deck.target_incline_pct).toFixed(1)}
          onDown={() => send({ type: "nudge_incline", up: false })}
          onUp={() => send({ type: "nudge_incline", up: true })}
          wheelHint="Scroll to change your target incline."
        />
      </div>
    </div>
  );
}

/** Every word and plain line HOLD / GO takes, so the button keeps one size in every state. */
const HOLD_WORDS = ["HOLD", "GO"] as const;
const HOLD_SUBS = ["pause program", "resume program", "start belt", WAKE_FIRST_SUB] as const;

/** Whether `el` or anything in it is cut: wider than its box (an ellipsis, or text past its edge). */
function isCut(el: HTMLElement): boolean {
  // Any overflow at all: a part a fraction of a pixel short of room already ends in an ellipsis.
  if (el.scrollWidth > el.clientWidth) return true;
  return Array.from(el.querySelectorAll<HTMLElement>("*")).some((c) => c.clientWidth > 0 && c.scrollWidth > c.clientWidth);
}

/**
 * One readout line in the first of its forms (longest first) that shows whole on one line, so the
 * least useful parts give way before anything is cut; only the last form may end in an ellipsis.
 * Each width starts again from the longest form and steps down while the line is cut.
 */
function FitLine({ forms, className, testId, render }: { forms: string[]; className: string; testId?: string; render: (text: string) => ReactNode }) {
  const box = useRef<HTMLSpanElement>(null);
  const key = forms.join("|");
  // `round` counts each fresh start, so starting again from the longest form checks again even
  // when the longest was already the one shown.
  const [fit, setFit] = useState({ key, pick: 0, round: 0 });
  const pick = fit.key === key ? fit.pick : 0;
  // A cut line steps down one form; the next render checks again, until a form shows whole.
  useLayoutEffect(() => {
    const el = box.current;
    const step = () => {
      if (el && pick < forms.length - 1 && isCut(el)) setFit((f) => ({ key, pick: pick + 1, round: f.round }));
    };
    step();
  }, [pick, key, forms.length, fit.round]);
  // A new width, or a font that loads late and widens the text, starts again from the longest form.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const again = () => setFit((f) => ({ key, pick: 0, round: f.round + 1 }));
    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      let width = el.clientWidth;
      ro = new ResizeObserver(() => {
        if (el.clientWidth === width) return;
        width = el.clientWidth;
        again();
      });
      ro.observe(el);
    }
    const fonts = typeof document !== "undefined" ? document.fonts : undefined;
    fonts?.addEventListener?.("loadingdone", again);
    return () => {
      ro?.disconnect();
      fonts?.removeEventListener?.("loadingdone", again);
    };
  }, [key]);
  return (
    <span ref={box} className={className} data-testid={testId}>
      {render(forms[Math.min(pick, forms.length - 1)] ?? "")}
    </span>
  );
}

/** END's tooltip, the same outcome in a sentence. */
function endTitle(a: ActiveProgram | null, moving: boolean, offline = false): string {
  if (!a || a.phase !== "walking" || !moving || offline) return "End your program.";
  return a.end_back_kmh != null
    ? `End your program and go back to ${a.end_back_kmh.toFixed(1)} km/h.`
    : "End your program and pause your belt.";
}

/**
 * HOLD / GO, NEXT, PASS and END. `a` null draws them for the reserve, unlabelled by state.
 * PASS keeps its slot on a program that does not repeat (greyed out), so the row never changes.
 * `hold`: HOLD / GO shows here, full width, only while the panel has no main button (no
 * CONTROLS); with one, the main button is the program's HOLD and GO.
 * `asleep`: the deck refuses starts, so GO says to wake it first (the press is the same).
 * END discards the program, so it takes magenta. The three plain lines share one shape, a verb
 * and its object: skip step, skip cycle, and what END does to your belt.
 */
function ProgramActions({
  a,
  offline,
  asleep = false,
  hold = true,
  moving = false,
  topKmh = 0,
  send,
}: {
  a: ActiveProgram | null;
  offline: boolean;
  asleep?: boolean;
  hold?: boolean;
  moving?: boolean;
  /** The deck's top speed, so END's longest line keeps its room. */
  topKmh?: number;
  send: Send;
}) {
  const wait = a?.wait ?? null;
  const paused = a?.paused ?? false;
  return (
    <div className="hud-auto-actions lineup">
      {hold && (
        <SmallButton
          className={`hud-btn-hold${wait ? " hud-btn-go" : ""}`}
          disabled={offline}
          sub={paused && asleep ? WAKE_FIRST_SUB : wait ? "start belt" : paused ? "resume program" : "pause program"}
          subs={HOLD_SUBS}
          tight={[WAKE_FIRST_SUB]}
          title={
            offline
              ? "Treadmill not connected."
              : paused && asleep
                ? WAKE_FIRST
                : wait
                ? "Start your belt and carry on with your program."
                : paused
                  ? "Resume your program."
                  : "Hold your program."
          }
          onClick={() => send({ type: paused ? "program_resume" : "program_pause" })}
        >
          <Swap shown={paused ? "GO" : "HOLD"} all={HOLD_WORDS} glitch />
        </SmallButton>
      )}
      <SmallButton
        disabled={offline}
        sub={NEXT_SUB}
        title={offline ? "Treadmill not connected." : "Go to your next step."}
        onClick={() => send({ type: "program_skip" })}
      >
        NEXT
      </SmallButton>
      <SmallButton
        disabled={offline || a?.repeat_every_minutes == null}
        sub={PASS_SUB}
        title={
          offline
            ? "Treadmill not connected."
            : a?.repeat_every_minutes == null
              ? "Only a program that repeats has a cycle to pass."
              : "Skip one cycle and keep your schedule."
        }
        onClick={() => send({ type: "program_pass" })}
      >
        PASS
      </SmallButton>
      <SmallButton
        className="hud-btn-end accent-magenta"
        sub={endSub(a, moving, offline)}
        subs={endSubs(topKmh)}
        title={endTitle(a, moving, offline)}
        onClick={() => send({ type: "program_end" })}
      >
        END
      </SmallButton>
    </div>
  );
}

/** A wait for GO's headline without its "// PRESS GO": the filled GO says it (also on the strips and toasts). */
const waitWord = (w: ProgramWait) => waitHeadline(w).replace(/ \/\/ PRESS GO$/, "");
/** Every form the heading takes while a program waits for GO. */
const WAIT_HEADS: string[] = PROGRAM_WAITS.map(waitWord);

/**
 * Where the program is: one segment a step (done, the running one, to come) and the count in
 * words beside them ("cycle 3 · step 6 of 11"). The row keeps its line with nothing to show
 * (one step, first cycle), so every program's rows sit at one height.
 */
function ProgressRow({ a }: { a: ActiveProgram | null }) {
  const text = a ? progressText(a) : null;
  const steps = a && a.step_count > 1 ? a.step_count : 0;
  // A rest sits between cycles: every step of the cycle before is done.
  const at = a?.phase === "resting" ? steps : (a?.step_index ?? 0);
  return (
    <div className="hud-progress" data-testid="hud-progress">
      {steps > 0 && (
        <span className="hud-progress-steps" aria-hidden="true">
          {Array.from({ length: steps }, (_, i) => (
            <span key={i} className={`hud-progress-step${i < at ? " is-done" : i === at ? " is-now" : ""}`} />
          ))}
        </span>
      )}
      <span className="hud-progress-text">{text ?? BLANK}</span>
    </div>
  );
}

/** Every label a readout row takes: each label holds the room of the widest, so the value column starts at one x in every state. */
const ROW_LABELS = Object.values(READOUT);

/** One labelled row of the readout: the label's column, then the value's (the readout's own two columns, hud.css). */
function ReadoutRow({ label, className = "", children }: { label: string; className?: string; children: ReactNode }) {
  return (
    <div className={`hud-row ${className}`}>
      <Swap className="hud-row-label" shown={label} all={ROW_LABELS} align="start" />
      {children}
    </div>
  );
}

/**
 * The NOW row's value: the step's code, then the one number to glance at set large (the step's
 * clock, or a cool-down's pulse target) with its words small beside it. The number is never cut;
 * the code gives way to an ellipsis first.
 */
function NowValue({ now }: { now: NowReading }) {
  return (
    <span className="hud-row-value hud-run-status" data-testid="hud-run-status">
      <span className="hud-now-code">{now.code}</span>
      {/* A space for copying and screen readers; the layout sets the two apart. */}
      {(now.glance || now.tail) && " "}
      {(now.glance || now.tail) && (
        <span className="hud-now-reading">
          {now.lead && <span className="hud-now-words">{now.lead} </span>}
          {now.glance && <span className="hud-run-time">{now.glance}</span>}
          {now.tail && <span className="hud-now-words">{now.glance ? " " : ""}{now.tail}</span>}
        </span>
      )}
    </span>
  );
}

/**
 * The running program as labelled rows on one grid: the program's name, where it is, then what
 * the belt does NOW (with the step's clock, the readout's one countdown), what comes THEN and
 * when the program is DONE, over its buttons.
 */
function RunLayer({
  a,
  offline,
  asleep,
  hold,
  moving,
  topKmh,
  send,
}: {
  a: ActiveProgram;
  offline: boolean;
  asleep: boolean;
  hold: boolean;
  moving: boolean;
  topKmh: number;
  send: Send;
}) {
  // Waiting for GO: the next step would start a still belt, so nothing moves
  // until GO (Rust says why in `wait`).
  const wait = a.wait;
  const now = nowReading(a);
  const then = thenForms(a);
  const done = doneForms(a);
  // The heading names the program: its name, PAUSED with it, Rust's words after a PASS, or
  // while waiting for GO the headline, the one prompt. The filled GO under it already says to
  // press it, so the headline never adds "// PRESS GO". Every line whole, for the tooltip.
  const head = wait ? waitWord(wait) : (a.pass_note?.label ?? (a.paused ? `${PROGRAM_LABELS[1]} · ${a.name}` : a.name));
  const lines = [
    head,
    wait ? a.name : null,
    progressText(a),
    `${READOUT.now} ${[now.code, now.lead, now.glance, now.tail].filter(Boolean).join(" ")}`,
    then[0] ? `${READOUT.then} ${then[0]}` : null,
    done[0] ? `${READOUT.done} ${done[0]}` : null,
  ].filter((l): l is string => !!l);
  return (
    <div className="hud-program-run">
      {/* The readout shares its cell with a blank one, so the buttons under it keep their place. */}
      <div className="hud-program-readout">
        <ReadoutReserve done={a.repeat_every_minutes == null} />
        <div className="hud-auto-readout" title={lines.join(" · ")}>
          {/* Heading forms share one cell, so the lines under them keep their place (#454). */}
          <Swap
            glitch
            className="hud-readout-head"
            shown={head}
            all={[a.name, `${PROGRAM_LABELS[1]} · ${a.name}`, ...WAIT_HEADS]}
            align="start"
            variantClass={(w) =>
              w === a.pass_note?.label ? "hud-label hud-pass-label" : WAIT_HEADS.includes(w) ? "hud-ready-headline" : "hud-label hud-program-name"
            }
          />
          <ProgressRow a={a} />
          <ReadoutRow label={READOUT.now} className="hud-row-now">
            <NowValue now={now} />
          </ReadoutRow>
          {/* An open-ended step has nothing after it: the row keeps its line, blank. */}
          <ReadoutRow label={then.length > 0 ? READOUT.then : BLANK}>
            {then.length > 0 ? <FitLine forms={then} className="hud-row-value hud-then" testId="hud-then" render={(t) => t} /> : <span className="hud-row-value">{BLANK}</span>}
          </ReadoutRow>
          {done.length > 0 && (
            <ReadoutRow label={READOUT.done}>
              <FitLine forms={done} className="hud-row-value hud-done" testId="hud-done" render={(t) => <DoneValue text={t} />} />
            </ReadoutRow>
          )}
        </div>
      </div>
      <ProgramActions a={a} offline={offline} asleep={asleep} hold={hold} moving={moving} topKmh={topKmh} send={send} />
    </div>
  );
}

/** The DONE row's value: the end time in the program's yellow, its time left quieter after it. */
function DoneValue({ text }: { text: string }) {
  const [first, ...rest] = text.split(" · ");
  return (
    <>
      {first}
      {rest.length > 0 && <span className="hud-done-left"> · {rest.join(" · ")}</span>}
    </>
  );
}

/** A no-break space: a blank line that still takes its height. */
const BLANK = "\u00a0";

/**
 * A running program's readout with blank rows: the heading, where the program is, NOW and THEN,
 * plus DONE only for a program that can show it (one that doesn't repeat).
 */
function ReadoutReserve({ done = true }: { done?: boolean }) {
  return (
    <div className="hud-auto-readout hud-reserve" aria-hidden="true">
      <span className="hud-ready-headline">{BLANK}</span>
      <ProgressRow a={null} />
      <ReadoutRow label={BLANK} className="hud-row-now">
        <span className="hud-row-value hud-run-status">
          <span className="hud-now-code">{BLANK}</span>
          <span className="hud-now-reading">
            <span className="hud-run-time">{BLANK}</span>
          </span>
        </span>
      </ReadoutRow>
      <ReadoutRow label={BLANK}>
        <span className="hud-row-value">{BLANK}</span>
      </ReadoutRow>
      {done && (
        <ReadoutRow label={BLANK}>
          <span className="hud-row-value">{BLANK}</span>
        </ReadoutRow>
      )}
    </div>
  );
}

/**
 * A blank running program over its buttons. Laid unseen under whatever
 * the module shows, so the module is never shorter than a running program and
 * nothing moves when one starts, waits, rests or ends.
 */
function RunReserve({ hold }: { hold: boolean }) {
  return (
    <div className="hud-program-run hud-reserve" aria-hidden="true" inert>
      <ReadoutReserve />
      <ProgramActions a={null} offline hold={hold} send={() => Promise.resolve(false)} />
    </div>
  );
}

/**
 * One row per quick program (`seated.program_ids`, picked on the dashboard's HUD page: the same up to three
 * the sit-too-long card offers, by default the first three saved); one tap starts it. A row is the
 * name, then its first step's speed at the right.
 */
function ProgramGrid({
  programs,
  offline,
  send,
  reserve = false,
}: {
  programs: AppSnapshot["programs"];
  offline: boolean;
  send: Send;
  /** Laid unseen under a running program, so the module keeps the grid's height. */
  reserve?: boolean;
}) {
  return (
    <div className={`hud-program-grid${reserve ? " hud-reserve" : ""}`} aria-hidden={reserve || undefined} inert={reserve || undefined}>
      <div className="hud-program-head">
        <span className="hud-label">RUN PROGRAM</span>
        <span className="hud-plain">{FIRST_STEP_HEAD}</span>
      </div>
      <div className="hud-programs">
        {programs.map((p) => (
          <button
            key={p.id}
            type="button"
            className="hud-btn hud-btn-program"
            disabled={offline || reserve}
            title={`${p.name}: ${describePlan(p)}`}
            onClick={() => send({ type: "program_run", id: p.id })}
          >
            <span className="hud-btn-program-name">{p.name}</span>{" "}
            <span className="hud-btn-sub">{firstStepLine(p)}</span>
          </button>
        ))}
      </div>
    </div>
  );
}

/** The programs RUN PROGRAM offers, in the order picked (Rust resolves the default and drops deleted ones). */
function quickPrograms(snapshot: AppSnapshot): AppSnapshot["programs"] {
  return snapshot.seated.program_ids.flatMap((id) => snapshot.programs.find((p) => p.id === id) ?? []);
}

/**
 * The running program's controls, or one button per quick program. Both
 * shapes, and a blank running program, share one cell. While the panel grows
 * upward (`reserve`: a bottom corner, or a dragged spot pinned to the
 * screen's foot) the cell is as tall as the tallest of them in every state,
 * so nothing over it moves when a program starts, waits for GO, rests, pauses
 * or ends. In a top corner the module sits under every other control, so the
 * cell takes only what shows and the panel's foot may move.
 */
/** `hold`: the panel shows no main button (no CONTROLS), so the card keeps its own HOLD / GO.
 *  `status`: the panel's status row, which also carries the panel's note; the cell keeps its room
 *  (hud.css). */
export function ProgramsModule({
  snapshot,
  send,
  reserve,
  hold = true,
  status = null,
}: {
  snapshot: AppSnapshot;
  send: Send;
  reserve: boolean;
  hold?: boolean;
  status?: ReactNode;
}) {
  const a = snapshot.active_program;
  // HOLD, GO and SKIP act on the walk, which needs the treadmill; END always works.
  const offline = !snapshot.connection.connected;
  const programs = quickPrograms(snapshot);
  if (!a && programs.length === 0) return null;
  const wait = a?.wait ?? null;
  return (
    <div className={`hud-module hud-program accent-yellow${wait ? " hud-ready" : ""}`} role={wait ? "alert" : undefined}>
      <div className={`hud-program-stack${reserve ? " is-reserved" : ""}`}>
        <RunReserve hold={hold} />
        {/* Unseen under a running program; and while the cell is reserved, under the live grid
            too, so the cell keeps the status row's room over its tallest shape (hud.css). */}
        {programs.length > 0 && (a !== null || reserve) && <ProgramGrid programs={programs} offline={offline} send={send} reserve />}
        {/* What shows, with the status row (and the note in it) over it in the same cell. */}
        <div className="hud-program-live">
          {status}
          {a ? (
            <RunLayer
              a={a}
              offline={offline}
              asleep={deckAsleep(snapshot)}
              hold={hold}
              moving={isMoving(snapshot.deck)}
              topKmh={snapshot.deck.max_speed_kmh}
              send={send}
            />
          ) : (
            // While the belt winds down your treadmill refuses a start, so the programs dim with ENGAGE.
            <ProgramGrid programs={programs} offline={offline || spinningDown(snapshot)} send={send} />
          )}
        </div>
      </div>
    </div>
  );
}

/** Why the belt and program buttons are off while no treadmill is linked, with
 *  the same relink the header's link label does. It only links; it never starts the belt.
 *  Only for states the header's label leaves to it (Bluetooth off, a saved treadmill not tried
 *  yet, none saved, scanning, linking, NO SIGNAL): a countdown, a failed try and a click in flight
 *  are the label's alone (`RelinkView.inChip`), so CONNECT is the button's one word here.
 *  The reason has the row's width, up to two lines; CONNECT sits beside it while both fit,
 *  else under it at the right (hud.css). */
function OfflineLine({ connection, relink }: { connection: AppSnapshot["connection"]; relink: ReturnType<typeof useRelink> }) {
  return (
    <div className="hud-offline accent-cyan" data-testid="hud-offline" title={linkView(connection).title}>
      <span className={`hud-offline-text tone-${linkDownTone(connection)}`}>{offlineText(connection)}</span>
      {relink.view?.clickable && (
        <button type="button" className="hud-btn hud-btn-connect" onClick={relink.relink}>
          CONNECT
        </button>
      )}
    </div>
  );
}

/**
 * The whole panel's status row, right under the controls: the offline (or NO SIGNAL) line first
 * (unless the header's link label covers it),
 * else the most pressing quiet line (STASIS and its clock, EASY STOP, QUIET // DAMPED,
 * ABOVE STRIDE_FIT, NEURAL_FLUIDITY, SPEED DRIFT, PRESENTING, a folded ATROPHY_WARNING; hud.css
 * shows only the first), else nothing. The panel's note goes ahead of them all while it shows
 * (`NoteRow`, one line). With nothing to say the row takes no room (`fold`), so the panel has no
 * empty band: a line that comes moves only what is under the controls. A panel that grows upward
 * keeps the row's room instead, so the
 * controls over it never move: at the program block's foot when it sits in that block
 * (`inProgram`, hud.css), else as the row itself, the panel's last (`fold` off).
 */
export function StatusRow({
  snapshot,
  relink,
  note = null,
  fold = true,
  inProgram = false,
}: {
  snapshot: AppSnapshot;
  relink: ReturnType<typeof useRelink>;
  /** The panel's note: while it shows it is the row's line, ahead of every other (`NoteRow`). */
  note?: PanelNote | null;
  /** Take no room while there is nothing to say. Off only for a panel that grows upward with no program block. */
  fold?: boolean;
  /** At the top of the program block, spanning the panel's width. */
  inProgram?: boolean;
}) {
  // A countdown, a failed try or a click in flight: the header's link label says it and offers the
  // retry (`RelinkView.inChip`), so the row does not say it twice.
  const quiet = (!snapshot.connection.connected || linkState(snapshot.connection).state === "no_data") && !relink.view?.inChip;
  return (
    // grows-down: the offline line's second line grows down, away from the controls over the row.
    <div className={`hud-status-row grows-down${fold ? " folds" : ""}${inProgram ? " in-program" : ""}`} data-testid="hud-status-row">
      <div className="hud-status-line">
        <NoteRow note={note} />
        {quiet && <OfflineLine connection={snapshot.connection} relink={relink} />}
        <StasisLine snapshot={snapshot} />
        <EasyStopLine snapshot={snapshot} />
        <QuietNowLine snapshot={snapshot} />
        <StrideFitLine snapshot={snapshot} />
        <NeuralLine snapshot={snapshot} />
        <SpeedDriftLine snapshot={snapshot} />
        <PresentingLine snapshot={snapshot} />
        <SeatedLine snapshot={snapshot} />
      </div>
    </div>
  );
}

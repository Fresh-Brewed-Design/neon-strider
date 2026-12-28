import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { ActiveProgram, AppSnapshot, Command, HudWidget, ProgramWait, PulseTarget, ZoneBand } from "../ipc";
import { describePlan, doneForms, endSub, endSubs, nextSub, nextSubs, nextTitle, nowReading, PASS_SUB, PROGRAM_WAITS, progressText, READOUT, waitHeadline, type NowReading } from "../dashboard/programs/format";
import { thenForms } from "./programLine";
import { cycleRestMinutes, stepCode } from "../dashboard/programs/stepMap";
import { formatClock } from "../format";
import { statWidget } from "../widgets/registry";
import { QuotaBar } from "../widgets/QuotaBar";
import { StatDetail, StatValue } from "../widgets/StatValue";
import { Sparkline } from "../widgets/Sparkline";
import { targetAccent, targetRange, ZONE_ACCENT, zoneSpan } from "../widgets/zone";
import { NoteRow, type PanelNote } from "./HudNote";
import { isMoving, linkState, linkView } from "../state/linkStatus";
import { SmallButton } from "./SmallButton";
import { Codename } from "./Codename";
import { DumpName } from "./DumpName";
import { beltPauseOnly, DUMP_SUBS, dumpSub, deckAsleep, PROGRAM_LABELS, dumpTitle, engageCommand, engageSubs, ENGAGE_WORDS, engageLabel, engageSub, engageTitle, firstStepLine, FIRST_STEP_HEAD, linkDownTone, OFFLINE_LINES, offlineText, quietHold, spinningDown, stasisClockOf, WAKE_FIRST, WAKE_FIRST_SUB } from "./status";
import { Figures, Swap } from "../components/Swap";
import { STASIS_CLOCK_FORMS } from "../format";
import type { useRelink } from "./useRelink";
import { useWheelSteps } from "./useWheelSteps";
import { holdRepeats, useHoldRepeat } from "../components/useHoldRepeat";
import { MARK_LABEL, MARK_READING_HOLD, MARK_TIME_HOLD, markReading, markTime } from "./markStop";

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
 * Rust's zone word ("ZONE // LOCKED") on one line: the whole word while it fits the cell, else its
 * last part alone ("LOCKED"), never cut (`FitLine`, as main dropped "ZONE //" in a narrow cell). One
 * line in every state, so the zone line keeps the reserve's height.
 */
function ZoneWord({ label, accent }: { label: string; accent: string | null }) {
  const cut = label.indexOf("// ");
  const forms = cut >= 0 ? [label, label.slice(cut + 3)] : [label];
  const cls = accent ? `hud-zone-label is-placed accent-${accent}` : "hud-zone-label";
  return <FitLine forms={forms} className={cls} render={(t) => t} />;
}

/** The zone's or the target's range in bpm on one line: with its unit while it fits, else the number alone. */
function ZoneRange({ range }: { range: string }) {
  return (
    <FitLine
      forms={[`${range} BPM`, range]}
      className="hud-sub"
      render={(t) =>
        t === range ? (
          t
        ) : (
          <>
            {range}
            <span className="hud-unit"> BPM</span>
          </>
        )
      }
    />
  );
}

/** The heart rate zone under PULSE_RATE: Rust's word for under, in or over,
 *  then the range, each on one line. Rust's sentence is the tooltip. */
function ZoneLine({ zone }: { zone: ZoneBand }) {
  const accent = zone.position ? ZONE_ACCENT[zone.position] : null;
  return (
    <div className="hud-zone" title={zone.message} data-testid="hud-zone">
      <ZoneWord label={zone.label} accent={accent} />
      <ZoneRange range={zoneSpan(zone)} />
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
      <ZoneRange range={targetRange(target)} />
    </div>
  );
}

/** One of a stepper's − and + buttons: a click steps once, a hold keeps stepping (HOLD_JACK). */
function StepButton({ label, disabled, repeats, onStep, children }: { label: string; disabled: boolean; repeats: boolean; onStep: (held: boolean) => Promise<boolean>; children: ReactNode }) {
  const hold = useHoldRepeat({ step: onStep, disabled, repeats });
  return (
    <button type="button" className="hud-btn hud-btn-step" disabled={disabled} aria-label={label} {...hold}>
      {children}
    </button>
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
  repeats,
  onStep,
  wheelHint,
  wheel,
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
  /** A held button keeps stepping (`holdRepeats`: only while the belt runs). */
  repeats: boolean;
  /** One step; `held` for a held button's repeat. Resolves false when refused. */
  onStep: (up: boolean, held: boolean) => Promise<boolean>;
  /** Tooltip on the value, shown only while `wheel` is on. */
  wheelHint: string;
  /** The mouse wheel over the value steps it (WHEEL_JOG, `snapshot.wheel_steps`). */
  wheel: boolean;
}) {
  const wheelRef = useWheelSteps<HTMLSpanElement>((up) => void onStep(up, false), disabled || !wheel);
  return (
    <div className={`hud-stepper accent-${accent}`} role="group" aria-label={spoken}>
      <span className="hud-label">{label}</span>
      <div className="hud-stepper-row">
        <StepButton label={`${name} down`} disabled={disabled} repeats={repeats} onStep={(held) => onStep(false, held)}>
          −
        </StepButton>
        <span ref={wheelRef} className="hud-stepper-value" title={wheel ? wheelHint : undefined}>
          <Swap shown={value} all={[hold]} />
        </span>
        <StepButton label={`${name} up`} disabled={disabled} repeats={repeats} onStep={(held) => onStep(true, held)}>
          +
        </StepButton>
      </div>
    </div>
  );
}

/**
 * A status line's `reserve` form: drawn unseen at its widest (the deck's top speed, the longest
 * clock), whatever the state, so the status row keeps the room of its tallest line (`StatusRow`).
 */
interface LineProps {
  snapshot: AppSnapshot;
  reserve?: boolean;
}

/** Quiet note while Neural flow eases the belt off: no toast per change. */
export function NeuralLine({ snapshot, reserve = false }: LineProps) {
  const n = snapshot.neural;
  if (!reserve && (!n.enabled || !n.active)) return null;
  const top = snapshot.deck.max_speed_kmh;
  return (
    <div className="hud-neural accent-cyan" title={reserve ? undefined : `Typing: easing ${n.base_kmh.toFixed(1)} to ${n.target_kmh.toFixed(1)} km/h.`}>
      <span className="hud-label">NEURAL_FLUIDITY // {reserve ? 100 : Math.round(n.factor * 100)}%</span>
      <SpeedOf snapshot={snapshot} kmh={reserve ? top : n.target_kmh} of={reserve ? top : n.base_kmh} />
    </div>
  );
}

/**
 * Quiet line while the belt runs faster than STRIDE_FIT, by hand or from a
 * program. Rust decides when it shows (`deck.above_stride_fit`); it stays
 * while above, with no toast, and nothing here changes the speed.
 */
export function StrideFitLine({ snapshot, reserve = false }: LineProps) {
  const { deck } = snapshot;
  const fit = reserve ? deck.max_speed_kmh : deck.stride_fit_kmh;
  if (fit === null || (!reserve && !deck.above_stride_fit)) return null;
  return (
    <div
      className="hud-stride accent-yellow"
      data-testid={reserve ? undefined : "hud-stride"}
      title={reserve ? undefined : `Your belt runs faster than your STRIDE_FIT of ${fit.toFixed(1)} km/h. Slow to ${fit.toFixed(1)} km/h or under.`}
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
export function SpeedDriftLine({ snapshot, reserve = false }: LineProps) {
  const d = snapshot.speed_drift;
  const drifting = d.state === "drifting" || d.state === "held";
  const top = snapshot.deck.max_speed_kmh;
  const [low, high] = reserve ? [top, top] : [d.band_low_kmh, d.band_high_kmh];
  if (low === null || high === null || (!reserve && !drifting)) return null;
  return (
    <div className="hud-drift accent-cyan" data-testid={reserve ? undefined : "hud-drift"} title={reserve ? undefined : d.message}>
      <span className="hud-label">SPEED DRIFT</span>
      <span className="hud-drift-speed">
        <Speed snapshot={snapshot} kmh={low} /> to <Speed snapshot={snapshot} kmh={high} />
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
export function EasyStopLine({ snapshot, reserve = false }: LineProps) {
  const e = snapshot.easy_stop;
  const to = reserve ? snapshot.deck.max_speed_kmh : e.to_kmh;
  const stopIn = reserve ? e.ramp_s : e.stop_in_s;
  if (to === null || (!reserve && !e.easing)) return null;
  return (
    <div className="hud-easystop accent-yellow" data-testid={reserve ? undefined : "hud-easystop"} title={reserve ? undefined : (e.message ?? undefined)}>
      <span className="hud-label">EASY STOP</span>
      <span className="hud-easystop-speed">
        to <Speed snapshot={snapshot} kmh={to} />
        <span className="hud-unit">km/h</span>
        {stopIn !== null && (
          <span className="hud-unit">
            <Swap shown={`${stopIn} s`} all={[`${Math.max(stopIn, e.ramp_s)} s`]} align="end" />
          </span>
        )}
      </span>
    </div>
  );
}

/**
 * MARK_STOP's km: the walk's km over the mark, in the line's colour, with the room of the longest
 * reading so the line never shifts as the km tick up.
 */
export function MarkKm({ snapshot, reserve = false }: LineProps) {
  const reading = reserve ? MARK_READING_HOLD : markReading(snapshot.mark_stop);
  if (reading === null) return null;
  return (
    <span className="hud-mark-km">
      <Swap shown={reading} all={[MARK_READING_HOLD]} align="end" />
      <span className="hud-unit">km</span>
    </span>
  );
}

/**
 * MARK's label with TIME_LEFT's minutes to the mark after it (#668), quieter, while Rust knows a
 * pace: "MARK  12 min". The minutes keep the room of their longest form shown so far, so the line
 * never shifts as they tick down.
 */
export function MarkHead({ snapshot, reserve = false }: LineProps) {
  const time = reserve ? null : markTime(snapshot.mark_stop);
  return (
    <span className="hud-mark-head">
      <span className="hud-label">{MARK_LABEL}</span>
      {time !== null && (
        <span className="hud-sub hud-mark-time" data-testid="hud-mark-time">
          <Swap shown={time} all={[MARK_TIME_HOLD]} keep align="start" />
        </span>
      )}
    </span>
  );
}

/**
 * Quiet line while MARK_STOP is set for the walk: the walk's km against the mark, and the minutes
 * to it beside MARK, so the stop at the mark never comes as a surprise. Rust owns the mark
 * (`mark_stop`); its sentence is the tooltip. Reaching the mark stops the belt as DUMP does, and
 * the line goes with the walk.
 */
export function MarkLine({ snapshot, reserve = false }: LineProps) {
  const m = snapshot.mark_stop;
  if (!reserve && m.mark_km === null) return null;
  return (
    <div className="hud-mark accent-cyan" data-testid={reserve ? undefined : "hud-mark"} title={reserve ? undefined : m.message}>
      <MarkHead snapshot={snapshot} reserve={reserve} />
      <MarkKm snapshot={snapshot} reserve={reserve} />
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
export function QuietNowLine({ snapshot, reserve = false }: LineProps) {
  const hold = quietHold(snapshot);
  if (!hold && !reserve) return null;
  const top = snapshot.deck.max_speed_kmh;
  const back = hold?.back ?? top;
  return (
    <div
      className="hud-quiet accent-cyan"
      data-testid={reserve ? undefined : "hud-quiet"}
      title={!hold || reserve ? undefined : hold.by === "call" ? `After a call, your belt goes back to ${back.toFixed(1)} km/h.` : `QUIET puts ${back.toFixed(1)} km/h back.`}
    >
      <span className="hud-label">QUIET // DAMPED</span>
      <SpeedOf snapshot={snapshot} kmh={reserve ? top : quietKmh(snapshot)} of={reserve ? top : back} />
    </div>
  );
}

/**
 * A folded ATROPHY_WARNING on the whole panel (#422): the card showed once and
 * went unanswered, so the seated time stays in the status row, last in line.
 * The strip shows the same readout (`SeatedReadout`).
 */
export function SeatedLine({ snapshot, reserve = false }: LineProps) {
  if (!reserve && !snapshot.seated.folded) return null;
  return (
    <div
      className="hud-seated-line accent-yellow"
      data-testid={reserve ? undefined : "hud-seated-line"}
      title={reserve ? undefined : "Minutes at your PC since your last walk of 2 minutes or more."}
    >
      <span className="hud-label">
        <Codename text="ATROPHY_WARNING" />
      </span>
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
export function StasisLine({ snapshot, reserve = false }: LineProps) {
  // The clock's cell holds every form (`StasisClock`), so the reserve shows the first, with PAUSED.
  const clock = reserve ? STASIS_CLOCK_FORMS[0] : stasisClockOf(snapshot);
  if (clock === null) return null;
  return (
    <div className="hud-stasis-line accent-cyan" data-testid={reserve ? undefined : "hud-stasis-line"} title={reserve ? undefined : STASIS_CLOCK_TITLE}>
      <span className="hud-label">STASIS</span>{" "}
      <StasisClock clock={clock} paused={reserve || beltPauseOnly(snapshot)} />
    </div>
  );
}

/**
 * Quiet line while the HUD holds its non-urgent cards and toasts back,
 * because Windows says a presentation or full-screen app is in front. Rust
 * decides when (`presenting.holding`); the held cards show once it ends.
 */
export function PresentingLine({ snapshot, reserve = false }: LineProps) {
  if (!reserve && !snapshot.presenting.holding) return null;
  return (
    <div
      className="hud-presenting accent-cyan"
      data-testid={reserve ? undefined : "hud-presenting"}
      title={reserve ? undefined : "Cards wait until your presentation or full-screen app closes."}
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
      className={`hud-btn hud-btn-main${sub ? " hud-btn-stack wrap-item" : ""}${wait ? " hud-btn-go" : ""} accent-${program ? "yellow" : "cyan"}`}
      disabled={!snapshot.connection.connected || spinningDown(snapshot)}
      title={engageTitle(snapshot)}
      onClick={() => void send(engageCommand(snapshot))}
    >
      {/* Every word and line it can take share one cell each, so it keeps one size and DUMP never moves. */}
      <Swap shown={engageLabel(snapshot)} all={ENGAGE_WORDS} glitch />
      {sub && " "}
      {sub && <Swap glitch className="hud-btn-sub" shown={engageSub(snapshot)} all={engageSubs(snapshot)} />}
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
      className={`hud-btn hud-btn-quiet hud-btn-stack wrap-item accent-cyan${hold ? " is-on" : ""}`}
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
  // A held VEL or TILT button keeps stepping only while the belt runs (HOLD_JACK).
  const repeats = holdRepeats(snapshot);
  return (
    <div className="hud-module hud-controls">
      {/* A wrap row (lineup.css): the main button alone in its group, taking the row's spare width,
          then DUMP and QUIET as a pair. All three in one row while they fit, then the main button over
          DUMP and QUIET, then one a row. */}
      <div className="hud-transport wrap-row">
        {/* Engage keeps its slot in every state, GO included, so a press from habit never lands on DUMP. */}
        <div className="wrap-group hud-transport-main">
          <EngageButton snapshot={snapshot} send={send} sub />
        </div>
        <div className="wrap-group">
          <button
            type="button"
            className="hud-btn hud-btn-stop hud-btn-dump hud-btn-stack wrap-item"
            disabled={!connection.connected || deck.status === "Stopped" || deck.status === "Stopping"}
            title={dumpTitle(snapshot)}
            onClick={() => send({ type: "stop" })}
          >
            <DumpName />{" "}
            <Swap glitch className="hud-btn-sub" shown={dumpSub(snapshot)} all={DUMP_SUBS} />
          </button>
          <QuietButton snapshot={snapshot} send={send} />
        </div>
      </div>
      <div className="hud-steppers wrap-row">
        <div className="wrap-group">
          <Stepper
            name="VEL"
            label="VEL TARGET"
            spoken="Velocity target, km/h"
            accent="cyan"
            disabled={!connection.connected}
            value={deck.target_speed_kmh.toFixed(1)}
            hold={Math.max(deck.max_speed_kmh, deck.target_speed_kmh).toFixed(1)}
            repeats={repeats}
            onStep={(up, held) => send(held ? { type: "nudge_repeat", incline: false, up } : { type: "nudge_speed", up })}
            wheelHint="Scroll to change your target speed."
            wheel={snapshot.wheel_steps.enabled}
          />
          <Stepper
            name="TILT"
            label="TILT TARGET"
            spoken="Tilt target, %"
            accent="magenta"
            disabled={!connection.connected}
            value={deck.target_incline_pct.toFixed(1)}
            hold={Math.max(deck.max_incline_pct, deck.target_incline_pct).toFixed(1)}
            repeats={repeats}
            onStep={(up, held) => send(held ? { type: "nudge_repeat", incline: true, up } : { type: "nudge_incline", up })}
            wheelHint="Scroll to change your target incline."
            wheel={snapshot.wheel_steps.enabled}
          />
        </div>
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
 * least useful parts give way before anything is cut. The last form, if even it can't show whole on
 * one line, is marked `is-wrapped`: the readout's rows end it in an ellipsis, so they stay one line,
 * and other lines may wrap it (at a code's underscore, `Codename`). Each width
 * starts again from the longest form and steps down while the line is cut.
 */
function FitLine({ forms, className, testId, render }: { forms: string[]; className: string; testId?: string; render: (text: string) => ReactNode }) {
  const box = useRef<HTMLSpanElement>(null);
  const key = forms.join("|");
  // `round` counts each fresh start, so starting again from the longest form checks again even
  // when the longest was already the one shown.
  const [fit, setFit] = useState({ key, pick: 0, round: 0, wrap: false });
  const pick = fit.key === key ? fit.pick : 0;
  const wrap = fit.key === key && fit.wrap;
  // A cut line steps down one form; the next render checks again, until a form shows whole, or the
  // last one wraps.
  useLayoutEffect(() => {
    const el = box.current;
    const step = () => {
      if (!el || wrap || !isCut(el)) return;
      if (pick < forms.length - 1) setFit((f) => ({ key, pick: pick + 1, round: f.round, wrap: false }));
      else setFit((f) => ({ key, pick, round: f.round, wrap: true }));
    };
    step();
  }, [pick, wrap, key, forms.length, fit.round]);
  // A new width, or a font that loads late and widens the text, starts again from the longest form.
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const again = () => setFit((f) => ({ key, pick: 0, round: f.round + 1, wrap: false }));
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
    <span ref={box} className={`${className}${wrap ? " is-wrapped" : ""}`} data-testid={testId}>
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
    // A wrap row (lineup.css): HOLD / GO alone on its row, then NEXT and PASS as a pair and END,
    // all three in one row while they fit, then NEXT and PASS over END, then one a row.
    <div className="hud-auto-actions wrap-row">
      {hold && (
        <div className="wrap-group hud-hold-group">
          <SmallButton
            className={`hud-btn-hold${wait ? " hud-btn-go" : ""}`}
            disabled={offline}
            sub={paused && asleep ? WAKE_FIRST_SUB : wait ? "start belt" : paused ? "resume program" : "pause program"}
            subs={HOLD_SUBS}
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
        </div>
      )}
      <div className="wrap-group">
        <SmallButton
          disabled={offline}
          sub={nextSub(a, moving, offline)}
          subs={nextSubs(topKmh)}
          title={offline ? "Treadmill not connected." : nextTitle(a, moving)}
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
      </div>
      <div className="wrap-group">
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
function ProgressRow({ a, heldText = null }: { a: ActiveProgram | null; heldText?: string | null }) {
  const text = heldText ?? (a ? progressText(a) : null);
  const steps = heldText ? 2 : a && a.step_count > 1 ? a.step_count : 0;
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
      {/* The live count keeps the room of its widest (`progressHeld`), so "step 9 of 11" to
          "step 10 of 11" never moves the segments or puts the count on a line of its own. With
          no segments beside it ("cycle 3" alone) it starts at the row's edge, under the name. */}
      {a && !heldText && text ? (
        <span className={`hud-progress-text hud-progress-held${steps > 0 ? "" : " is-alone"}`}>
          <span>{text}</span>
          <span className="ghost" data-text={progressHeld([a]) ?? text} aria-hidden="true" />
        </span>
      ) : (
        <span className="hud-progress-text">{text ?? BLANK}</span>
      )}
    </div>
  );
}

/** A program's plan as the reserve reads it: its steps and its repeat (a saved program, or the running copy). */
type Plan = Pick<ActiveProgram, "steps" | "repeat_every_minutes">;

/** The widest digits of a count (every digit takes one room, #454): "00" for 12. */
const held = (n: number) => String(n).replace(/\d/g, "0");

/**
 * The progress words at their widest for these plans (`progressText`): the cycle where one
 * repeats, the step count where one has more than one step. Null when no plan shows any.
 */
function progressHeld(plans: readonly Plan[]): string | null {
  const cycle = plans.some((p) => p.repeat_every_minutes != null) ? `cycle${NBSP}00` : null;
  const most = Math.max(0, ...plans.map((p) => p.steps.length));
  const step = most > 1 ? `step${NBSP}${held(most)}${NBSP}of${NBSP}${held(most)}` : null;
  return [cycle, step].filter(Boolean).join(" · ") || null;
}

/**
 * Every code and reading the NOW row can show for these plans, at their widest (`nowReading`,
 * `stepParts`): each step's code (its kind counted within its kind, or STEP n/m), and each step's
 * reading (its clock, the cool-down's pulse target, or "until END" for an open-ended step), the
 * rest between cycles, and the wait for GO.
 */
function nowHeld(plans: readonly Plan[]): { codes: string[]; readings: NowReading[] } {
  const codes = new Set<string>(["waiting for GO"]);
  const readings: NowReading[] = [];
  const clock = (minutes: number): NowReading => ({ code: "", lead: null, glance: formatClock(minutes * 60).replace(/\d/g, "0"), tail: "left" });
  for (const p of plans) {
    p.steps.forEach((step, i) => {
      const code = step.kind ? stepCode(p.steps, i) : p.steps.length > 1 ? `STEP ${i + 1}/${p.steps.length}` : "STEP";
      codes.add(code.replace(/ /g, NBSP).replace(/\d/g, "0"));
      if (step.duration_minutes != null) readings.push(clock(step.duration_minutes));
      else readings.push({ code: "", lead: null, glance: null, tail: "until END" });
      if (step.pulse_end) readings.push({ code: "", lead: "pulse to", glance: "000", tail: "bpm" });
    });
    const rest = cycleRestMinutes(p.steps, p.repeat_every_minutes);
    if (p.repeat_every_minutes != null) codes.add("CYCLE_REST");
    if (rest != null) readings.push(clock(rest));
  }
  return { codes: [...codes], readings };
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
 * clock, or a cool-down's pulse target) with its words small beside it. The reading keeps the
 * room of every reading the program has (`held`, laid unseen in its cell) and its digits keep
 * one width, so it never moves as it ticks or the step changes. The number is never cut; the
 * code stays on its line and gives way to an ellipsis.
 */
function NowValue({ now, held }: { now: NowReading; held: readonly NowReading[] }) {
  const shown = !!(now.glance || now.tail);
  return (
    <span className="hud-row-value hud-run-status" data-testid="hud-run-status">
      <span className="hud-now-code">
        <Codename text={now.code} />
      </span>
      {/* A space for copying and screen readers; the layout sets the two apart. */}
      {shown && " "}
      {(shown || held.length > 0) && (
        <span className="hud-now-reading">
          {shown && (
            <span className="is-shown">
              <NowReadingText now={now} />
            </span>
          )}
          {held.map((r, i) => (
            <span key={i} aria-hidden="true">
              <NowReadingText now={r} ghost />
            </span>
          ))}
        </span>
      )}
    </span>
  );
}

/**
 * The NOW row's number with its words: "pulse to 114 bpm", "04:12 left", "until END". Digits sit
 * in cells of one width (`Figures`). A `ghost` takes its room and adds no text to the page.
 */
function NowReadingText({ now, ghost = false }: { now: NowReading; ghost?: boolean }) {
  return (
    <>
      {now.lead && (
        <span className="hud-now-words">
          <Figures text={`${now.lead} `} ghost={ghost} />
        </span>
      )}
      {now.glance && (
        <span className="hud-run-time">
          <Figures text={now.glance} ghost={ghost} />
        </span>
      )}
      {now.tail && (
        <span className="hud-now-words">
          <Figures text={`${now.glance ? " " : ""}${now.tail}`} ghost={ghost} />
        </span>
      )}
    </>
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
  const nowRoom = nowHeld([a]).readings;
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
      {/* The readout, its rows as tall as they are; the room for its tallest rows is held at the
          program block's foot (RunReserve), never between the rows and the buttons. */}
      <div className="hud-program-readout">
        <div className="hud-auto-readout" title={lines.join(" · ")}>
          {/* The name's forms share one cell (#454), with one line of a wait headline's font, so the
              cell is a headline's line high. A wait headline takes the lines it needs; the reserve
              holds their room, at the block's foot. */}
          <Swap
            glitch
            className="hud-readout-head"
            shown={head}
            all={[a.name, `${PROGRAM_LABELS[1]} · ${a.name}`, BLANK]}
            align="start"
            variantClass={(w) =>
              w === a.pass_note?.label
                ? "hud-label hud-pass-label"
                : WAIT_HEADS.includes(w) || w === BLANK
                  ? "hud-ready-headline"
                  : "hud-label hud-program-name"
            }
          />
          <ProgressRow a={a} />
          <ReadoutRow label={READOUT.now} className="hud-row-now">
            <NowValue now={now} held={nowRoom} />
          </ReadoutRow>
          {/* An open-ended step has nothing after it: the row keeps its line, blank. */}
          <ReadoutRow label={then.length > 0 ? READOUT.then : BLANK}>
            {then.length > 0 ? <FitLine forms={then} className="hud-row-value hud-then" testId="hud-then" render={(t) => <Codename text={t} />} /> : <span className="hud-row-value">{BLANK}</span>}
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
/** The space inside a code or a count, so it never breaks (`stepParts`). */
const NBSP = BLANK;

/**
 * A running program's readout, unseen, with every row at its widest for the programs that can run
 * here (`plans`: the running one and the quick ones): the heading in every wait headline's words,
 * where the program is at its widest counts, NOW with each code and each reading those programs
 * have, THEN, plus DONE only for a program that can show it (one that doesn't repeat). Laid in the
 * live readout's cell, so a row wraps here wherever it wraps there and the buttons under the
 * readout keep one place whatever the program shows.
 */
function ReadoutReserve({ plans, done = true }: { plans: readonly Plan[]; done?: boolean }) {
  const now = nowHeld(plans);
  return (
    <div className="hud-auto-readout hud-reserve" aria-hidden="true">
      <Swap className="hud-readout-head" shown={BLANK} all={WAIT_HEADS} align="start" variantClass={() => "hud-ready-headline"} />
      <ProgressRow a={null} heldText={progressHeld(plans)} />
      <ReadoutRow label={BLANK} className="hud-row-now">
        <span className="hud-row-value hud-run-status">
          <Swap className="hud-now-code" shown={now.codes[0]} all={now.codes} align="start" />
          <span className="hud-now-reading hud-now-held">
            {now.readings.map((r, i) => (
              <span key={i}>
                <NowReadingText now={r} />
              </span>
            ))}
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
function RunReserve({ hold, plans }: { hold: boolean; plans: readonly Plan[] }) {
  return (
    <div className="hud-program-run hud-reserve" aria-hidden="true" inert>
      <ReadoutReserve plans={plans} />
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
 *  `status`: the panel's status row, which also carries the panel's note; it heads the block at
 *  the panel's full width. `heldStatus`: its unseen copy at its tallest (`StatusRow`'s `held`),
 *  while the cell is reserved, so a line that comes moves the program down into the room kept
 *  at the block's foot and no control over it. */
export function ProgramsModule({
  snapshot,
  send,
  reserve,
  hold = true,
  status = null,
  heldStatus = null,
}: {
  snapshot: AppSnapshot;
  send: Send;
  reserve: boolean;
  hold?: boolean;
  status?: ReactNode;
  heldStatus?: ReactNode;
}) {
  const a = snapshot.active_program;
  // HOLD, GO and SKIP act on the walk, which needs the treadmill; END always works.
  const offline = !snapshot.connection.connected;
  const programs = quickPrograms(snapshot);
  if (!a && programs.length === 0) return null;
  const wait = a?.wait ?? null;
  // The running program and the quick ones: what the reserves hold room for.
  const plans: Plan[] = [...(a ? [a] : []), ...programs];
  return (
    <div className={`hud-module hud-program accent-yellow${wait ? " hud-ready" : ""}`} role={wait ? "alert" : undefined}>
      {/* One cell: what shows (the status row, then the program), over the same unseen at their
          tallest (every status line, a running program, the grid), so the cell keeps that room. */}
      <div className={`hud-program-stack${reserve ? " is-reserved" : ""}`}>
        <div className="hud-program-held hud-reserve" aria-hidden="true" inert>
          {heldStatus}
          <div className="hud-program-body">
            <RunReserve hold={hold} plans={plans} />
            {programs.length > 0 && <ProgramGrid programs={programs} offline={offline} send={send} reserve />}
          </div>
        </div>
        <div className="hud-program-live">
          {status}
          <div className="hud-program-body">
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
    </div>
  );
}

/** Why the belt and program buttons are off while no treadmill is linked, with
 *  the same relink the header's link label does. It only links; it never starts the belt.
 *  Only for states the header's label leaves to it (Bluetooth off, a saved treadmill not tried
 *  yet, none saved, scanning, linking, NO SIGNAL): a countdown, a failed try and a click in flight
 *  are the label's alone (`RelinkView.inChip`), so CONNECT is the button's one word here.
 *  A side row (lineup.css): the reason takes the row's spare width, CONNECT beside it while both
 *  fit, else under it at the row's full width. `reserve`: every reason at once, unseen, with
 *  CONNECT, for the status row's room (`StatusRow`). */
function OfflineLine({
  connection,
  relink,
  reserve = false,
}: {
  connection: AppSnapshot["connection"];
  relink: ReturnType<typeof useRelink>;
  reserve?: boolean;
}) {
  return (
    <div className="hud-offline side-row accent-cyan" data-testid={reserve ? undefined : "hud-offline"} title={reserve ? undefined : linkView(connection).title}>
      <span className={`hud-offline-text side-text tone-${linkDownTone(connection)}`}>
        {reserve ? <Swap shown={OFFLINE_LINES[0]} all={OFFLINE_LINES} align="start" /> : offlineText(connection)}
      </span>
      {(reserve || relink.view?.clickable) && (
        <button type="button" className="hud-btn hud-btn-connect side-controls" onClick={relink.relink}>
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
 * ABOVE STRIDE_FIT, NEURAL_FLUIDITY, SPEED DRIFT, MARK, PRESENTING, a folded ATROPHY_WARNING; hud.css
 * shows only the first), else nothing. The panel's note goes ahead of them all while it shows
 * (`NoteRow`, one line). With nothing to say the row takes no room, so the panel has no empty
 * band: a line that comes moves only what is under the controls. A panel that grows upward keeps
 * the row's room instead (`reserve`), so the controls over it never move: every line is laid
 * unseen in the row's cell at its widest, and the row is as tall as the tallest of them at any
 * width, whichever shows. In the program block (`inProgram`) the row heads the block at the
 * panel's full width.
 */
export function StatusRow({
  snapshot,
  relink,
  note = null,
  reserve = false,
  held = false,
  inProgram = false,
}: {
  snapshot: AppSnapshot;
  relink: ReturnType<typeof useRelink>;
  /** The panel's note: while it shows it is the row's line, ahead of every other (`NoteRow`). */
  note?: PanelNote | null;
  /** Keep the room of the tallest line while there is nothing to say: a panel that grows upward. */
  reserve?: boolean;
  /** The row's unseen copy alone, every line at its widest (the program block's reserve). */
  held?: boolean;
  /** At the top of the program block, spanning the panel's width. */
  inProgram?: boolean;
}) {
  // A countdown, a failed try or a click in flight: the header's link label says it and offers the
  // retry (`RelinkView.inChip`), so the row does not say it twice.
  const quiet = (!snapshot.connection.connected || linkState(snapshot.connection).state === "no_data") && !relink.view?.inChip;
  const lines = (
    <div className="hud-status-reserve">
      <OfflineLine connection={snapshot.connection} relink={relink} reserve />
      <StasisLine snapshot={snapshot} reserve />
      <EasyStopLine snapshot={snapshot} reserve />
      <QuietNowLine snapshot={snapshot} reserve />
      <StrideFitLine snapshot={snapshot} reserve />
      {/* NEURAL_FLUIDITY // 100% with its reading needs two lines at 100 % text size, where main
          cut the label; holding that room would make the panel taller than main's, so its second
          line is not held (an owner decision, see the HUD report). */}
      <SpeedDriftLine snapshot={snapshot} reserve />
      <MarkLine snapshot={snapshot} reserve />
      <PresentingLine snapshot={snapshot} reserve />
      <SeatedLine snapshot={snapshot} reserve />
    </div>
  );
  if (held) return <div className={`hud-status-row${inProgram ? " in-program" : ""}`}>{lines}</div>;
  return (
    <div className={`hud-status-row${reserve ? "" : " folds"}${inProgram ? " in-program" : ""}`} data-testid="hud-status-row">
      <div className="hud-status-line">
        <NoteRow note={note} />
        {quiet && <OfflineLine connection={snapshot.connection} relink={relink} />}
        <StasisLine snapshot={snapshot} />
        <EasyStopLine snapshot={snapshot} />
        <QuietNowLine snapshot={snapshot} />
        <StrideFitLine snapshot={snapshot} />
        <NeuralLine snapshot={snapshot} />
        <SpeedDriftLine snapshot={snapshot} />
        <MarkLine snapshot={snapshot} />
        <PresentingLine snapshot={snapshot} />
        <SeatedLine snapshot={snapshot} />
      </div>
      {reserve && (
        <div className="hud-reserve" aria-hidden="true" inert>
          {lines}
        </div>
      )}
    </div>
  );
}

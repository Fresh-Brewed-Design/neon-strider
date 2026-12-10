import { Fragment, useLayoutEffect, useRef } from "react";
import type { AppSnapshot, Command, HudWidget } from "../ipc";
import { heldRun, stepLengthS } from "../dashboard/programs/stepMap";
import { stepLineForms, stripLine } from "./programLine";
import { formatClock } from "../format";
import { statTitle, statWidget } from "../widgets/registry";
import { QuotaBar } from "../widgets/QuotaBar";
import { Sparkline } from "../widgets/Sparkline";
import { StatDetail, StatValue } from "../widgets/StatValue";
import { Swap } from "../components/Swap";
import { NotePop, type PanelNote } from "./HudNote";
import { EngageButton, MarkHead, MarkKm, SeatedMinutes, STASIS_CLOCK_TITLE, StasisClock } from "./HudPanel";
import { DumpName } from "./DumpName";
import { Codename } from "./Codename";
import { beltPauseOnly, DUMP_SUBS, dumpSub, dumpTitle, PROGRAM_LABELS, programLabel, stasisClockOf } from "./status";
import { STASIS_CLOCK_FORMS } from "../format";

type Send = (c: Command) => Promise<boolean>;

/**
 * A program's rest in the strip's stat slot: the program's name as saved, then what the
 * countdown counts to ("next walk") beside the time left, in the programs' yellow. A rest outranks
 * today's total there: it is what the still belt is doing.
 */
function RestCell({ name, left, length, held = false }: { name: string; left: number; length: number | null; held?: boolean }) {
  const clock = formatClock(left);
  return (
    <div
      className="hud-strip-total hud-strip-rest accent-yellow"
      title={held ? undefined : `${name} · rest · next walk in ${clock}`}
      data-testid={held ? undefined : "hud-strip-rest"}
    >
      <span className="hud-label hud-program-name">{name}</span>
      <span className="hud-strip-rest-line">
        <span className="hud-plain">next walk</span>
        <span className="hud-value hud-value-sm">
          <Swap shown={clock} all={[formatClock(Math.max(left, length ?? 0))]} align="start" />
        </span>
      </span>
    </div>
  );
}

/**
 * Today's total in the strip's stat slot: DAILY_TOTAL with its unit on the label's line and
 * today's walking time beside it, the km under them with its target and bar.
 */
function DailyCell({ snapshot, held = false }: { snapshot: AppSnapshot; held?: boolean }) {
  const daily = statWidget("DAILY");
  const total = daily?.read(snapshot);
  if (!daily || !total) return null;
  const time = daily.detail?.(snapshot);
  const quota = daily.quota?.(snapshot);
  return (
    <div className={`hud-strip-total accent-${daily.accent}`} title={held ? undefined : statTitle(daily)}>
      {/* The unit on the label's line, as the steppers' labels carry theirs. The time wraps under
          the label where the two don't fit side by side. */}
      <span className="hud-strip-head">
        <span className="hud-label">
          {daily.label}
          {total.unit && <span className="hud-unit"> {total.unit}</span>}
        </span>
        {time && (
          <span className="hud-sub hud-strip-time" data-testid={held ? undefined : "hud-strip-time"}>
            <StatDetail def={daily} snapshot={snapshot} text={time} />
          </span>
        )}
      </span>
      {/* The target ("/ 5.0") wraps under the km where the two don't fit side by side. */}
      <span className="hud-value hud-value-sm">
        <StatValue def={daily} snapshot={snapshot} start />
        {total.of && <span className="hud-unit hud-quota-of">{total.of}</span>}
      </span>
      {quota && !held && <QuotaBar quota={quota} className="hud-quota" />}
    </div>
  );
}

/**
 * The panel collapsed during stasis (`hud_view` "strip"): under the header
 * (whose expand button shows the whole panel until the belt next moves),
 * today's total (DAILY_TOTAL, today's walking time beside its label) and
 * Engage. A note covers the slot and the
 * logo above it, beside Engage, so Engage never moves for it. The slot shows,
 * first that applies: a program's rest and its countdown (`RestCell`), a
 * folded ATROPHY_WARNING card (`SeatedReadout`: today's total can't change
 * while the belt is still; a walk lets the card go), the STASIS clock while
 * the belt is paused (`StasisCell`), or today's total.
 *
 * A side row (lineup.css): the slot takes the spare width and ENGAGE keeps its own beside it,
 * or takes the row's full width under it once it no longer fits beside the slot's minimum
 * (hud.css), so where ENGAGE sits never depends on what the slot shows. Every shape the slot can
 * show is laid unseen in its cell at its widest, so the slot is one height in every state and
 * ENGAGE keeps its place (#436).
 */
export function StripRow({ snapshot, send, note }: { snapshot: AppSnapshot; send: Send; note: PanelNote | null }) {
  const a = snapshot.active_program;
  const rest = a?.phase === "resting" && a.seconds_remaining !== null ? { name: a.name, left: a.seconds_remaining, length: stepLengthS(a) } : null;
  const clock = stasisClockOf(snapshot);
  return (
    <div className="hud-strip">
      <div className="hud-strip-row side-row">
        <div className="hud-strip-cell side-text">
          {rest ? (
            <RestCell name={rest.name} left={rest.left} length={rest.length} />
          ) : snapshot.seated.folded ? (
            <SeatedReadout snapshot={snapshot} />
          ) : clock !== null ? (
            <StasisCell clock={clock} paused={beltPauseOnly(snapshot)} />
          ) : (
            <DailyCell snapshot={snapshot} />
          )}
          <div className="hud-strip-held hud-reserve" aria-hidden="true" inert>
            <DailyCell snapshot={snapshot} held />
            <RestCell name={"\u00a0"} left={0} length={STASIS_HELD_S} held />
            <SeatedView minutes={0} held />
            <StasisCell clock={STASIS_CLOCK_FORMS[0]} paused held />
          </div>
          <NotePop note={note} />
        </div>
        <div className="hud-strip-engage side-controls">
          <EngageButton snapshot={snapshot} send={send} sub />
        </div>
      </div>
    </div>
  );
}

/** A rest's longest clock for the slot's unseen copy: just under an hour, the clock's widest minutes form. */
const STASIS_HELD_S = 59 * 60 + 59;

/**
 * The STASIS clock in today's total's place while the belt is paused: how
 * long the pause has lasted. Same label-over-value shape as the total, so
 * Engage beside it keeps its place and RE-JACK keeps its plain line.
 */
function StasisCell({ clock, paused, held = false }: { clock: string; paused: boolean; held?: boolean }) {
  return (
    <div className="hud-strip-total hud-strip-stasis accent-cyan" data-testid={held ? undefined : "hud-strip-stasis"} title={held ? undefined : STASIS_CLOCK_TITLE}>
      <span className="hud-label">STASIS</span>{" "}
      <span className="hud-value hud-value-sm">
        <StasisClock clock={clock} paused={paused} />
      </span>
    </div>
  );
}

/**
 * ATROPHY_WARNING folded into the strip (#422): the card showed once and went
 * unanswered, so the seated time stays in today's total's place, in yellow,
 * until a walk. Rust decides when (`seated.folded`, `card_queue.rs`). Engage
 * keeps its place: the label shortens first.
 */
export function SeatedReadout({ snapshot }: { snapshot: AppSnapshot }) {
  const s = snapshot.seated;
  if (!s.folded) return null;
  return <SeatedView minutes={s.seated_minutes} />;
}

/** The folded ATROPHY_WARNING's readout: the codename over the minutes idle. */
function SeatedView({ minutes, held = false }: { minutes: number; held?: boolean }) {
  return (
    <div
      className="hud-strip-total hud-seated-readout accent-yellow"
      data-testid={held ? undefined : "hud-seated-readout"}
      title={held ? undefined : "Minutes at your PC since your last walk of 2 minutes or more."}
    >
      <span className="hud-label">
        <Codename text="ATROPHY_WARNING" />
      </span>
      <span className="hud-value hud-value-sm">
        <SeatedMinutes minutes={minutes} />
        {/* Two words, so a narrow slot wraps "idle" under "63 min" first. */}
        <span className="hud-unit">min</span>{" "}
        <span className="hud-unit">idle</span>
      </span>
    </div>
  );
}

/**
 * The running strip's stats: the stats pinned for the HUD, in pin order.
 * PULSE_RATE leaves the line for its own row (`PulseRow`).
 */
function runStats(widgets: HudWidget[]): HudWidget[] {
  return widgets.filter((w) => w !== "HEART_RATE" && statWidget(w) !== undefined);
}

/** The program line as whole segments. */
function programSegments(name: string, detail: string): string[] {
  return [name, ...detail.split(" · ")];
}

/**
 * The program line: whole segments wrap, and a segment's trailing dot is
 * hidden when the next segment sits on the line below, so no line ends in one.
 */
function ProgramLine({ name, detail, held }: { name: string; detail: string; held: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const segs = programSegments(name, detail);
  const heldSegs = programSegments(name, held);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const mark = () => {
      const items = Array.from(el.querySelectorAll<HTMLElement>(".hud-run-seg"));
      items.forEach((item, i) => {
        const next = items[i + 1];
        item.toggleAttribute("data-wrapped", !!next && next.offsetTop > item.offsetTop);
      });
    };
    mark();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(mark);
    ro.observe(el);
    return () => ro.disconnect();
  });
  return (
    <span ref={ref} className="hud-sub hud-run-segments">
      {segs.map((seg, i) => (
        <Fragment key={i}>
          {i > 0 && " "}
          <span className={i === 0 ? "hud-run-seg hud-run-seg-name" : "hud-run-seg"} title={i === 0 ? name : undefined}>
            {/* A part with a time or count keeps the room of its longest form, so the parts after it stay put. */}
            {i > 0 && /\d/.test(seg) ? <Swap shown={seg} all={heldSegs[i] === undefined ? [] : [heldSegs[i]]} align="start" /> : seg}
            {i < segs.length - 1 && <span className="hud-run-dot"> ·</span>}
          </span>
        </Fragment>
      ))}
    </span>
  );
}

/**
 * PULSE_RATE on the running strip, when it is pinned and a heart rate sensor
 * is picked: the bpm, then its spark chart in the rest of the row.
 */
function PulseRow({ snapshot }: { snapshot: AppSnapshot }) {
  const def = statWidget("HEART_RATE");
  if (!def || snapshot.heart_rate.sensor === null) return null;
  const { unit } = def.read(snapshot);
  const spark = def.spark?.(snapshot);
  return (
    <div className={`hud-run-pulse accent-${def.accent}`} title={statTitle(def)} data-testid="hud-run-pulse">
      <div className="hud-strip-total">
        <span className="hud-label">{def.label}</span>
        <span className="hud-value hud-value-sm">
          <StatValue def={def} snapshot={snapshot} start />
          {unit && <span className="hud-unit">{unit}</span>}
        </span>
      </div>
      {spark && <Sparkline data={spark} className="hud-spark hud-run-spark" />}
    </div>
  );
}

/**
 * The panel minified by the user (`hud_view` "minified"): the pinned stats
 * (`runStats`), PULSE_RATE when pinned with a sensor picked, then Engage/Stasis
 * and Dump with their plain lines, as on the whole panel. The program step (or
 * the STASIS clock) sits on the side away from the HUD's corner: over the
 * buttons when the panel grows upward, under them when it grows down, so the
 * buttons never move when it comes or goes and no empty room is kept for it.
 * Expand is in the header. A note covers the readings over the buttons, so the
 * buttons never move for it. It stays until expanded again.
 */
export function RunStripRow({
  snapshot,
  send,
  note,
  growsUp = true,
}: {
  snapshot: AppSnapshot;
  send: Send;
  note: PanelNote | null;
  /** The panel grows upward (a bottom corner), so the program line goes over the buttons. */
  growsUp?: boolean;
}) {
  const { deck, connection } = snapshot;
  const a = snapshot.active_program;
  const stopped = deck.status === "Stopped" || deck.status === "Stopping";
  const clock = stasisClockOf(snapshot);
  const stats = runStats(snapshot.hud.widgets);
  // While the belt is paused the line carries the STASIS clock: after the program's label, or alone.
  const programLine = a ? (
    <div className="hud-run-program accent-yellow" title={`${a.name} · ${stepLineForms(a)[0]}`}>
      <span className="hud-label">
        <Swap shown={programLabel(a.paused)} all={PROGRAM_LABELS} align="start" glitch />
        {clock !== null && " "}
        {clock !== null && (
          <span className="hud-run-clock" data-testid="hud-run-clock" title={STASIS_CLOCK_TITLE}>
            <Swap shown={clock} all={STASIS_CLOCK_FORMS} align="start" />
          </span>
        )}
      </span>
      <ProgramLine name={a.name} detail={stripLine(a)} held={stripLine(heldRun(a))} />
    </div>
  ) : clock !== null ? (
    <div className="hud-run-program hud-run-stasis accent-cyan" data-testid="hud-run-stasis" title={STASIS_CLOCK_TITLE}>
      <span className="hud-label">STASIS</span>{" "}
      <StasisClock clock={clock} paused={beltPauseOnly(snapshot)} />
    </div>
  ) : null;
  // MARK_STOP's line beside the program's, on the same side of the buttons: MARK, the minutes to
  // the mark while a pace is known, and the km.
  const markLine =
    snapshot.mark_stop.mark_km !== null ? (
      <div className="hud-run-program hud-run-mark accent-cyan" data-testid="hud-run-mark" title={snapshot.mark_stop.message}>
        <MarkHead snapshot={snapshot} />
        <MarkKm snapshot={snapshot} />
      </div>
    ) : null;
  return (
    <div className="hud-strip hud-run-strip">
      {stats.length > 0 && (
      <div className="hud-run-stats">
        {stats.map((id) => {
          const def = statWidget(id);
          if (!def) return null;
          const { unit } = def.read(snapshot);
          return (
            <div key={id} className={`hud-strip-total accent-${def.accent}`} title={statTitle(def)}>
              <span className="hud-label">{def.label}</span>
              <span className="hud-value hud-value-sm">
                <StatValue def={def} snapshot={snapshot} start />
                {unit && <span className="hud-unit">{unit}</span>}
              </span>
            </div>
          );
        })}
      </div>
      )}
      {snapshot.hud.widgets.includes("HEART_RATE") && <PulseRow snapshot={snapshot} />}
      {growsUp && programLine}
      {growsUp && markLine}
      {/* A wrap row (lineup.css): the main button takes the row's spare width beside DUMP, or
          the row's width over DUMP once the two don't fit side by side. */}
      <div className="hud-strip-row wrap-row">
        <NotePop note={note} />
        <div className="wrap-group hud-transport-main">
          <EngageButton snapshot={snapshot} send={send} sub />
        </div>
        <div className="wrap-group">
          <button
            type="button"
            className="hud-btn hud-btn-stop hud-btn-stack wrap-item hud-btn-dump"
            disabled={!connection.connected || stopped}
            title={dumpTitle(snapshot)}
            onClick={() => void send({ type: "stop" })}
          >
            <DumpName />{" "}
            <Swap glitch className="hud-btn-sub" shown={dumpSub(snapshot)} all={DUMP_SUBS} />
          </button>
        </div>
      </div>
      {!growsUp && markLine}
      {!growsUp && programLine}
    </div>
  );
}

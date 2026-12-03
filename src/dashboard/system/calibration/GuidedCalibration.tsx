import { useEffect, useId, useRef, useState } from "react";
import { Either } from "../../../components/Swap";
import { Check, ChevronDown, ChevronRight, Plus, Trash2, X } from "lucide-react";
import {
  dispatch,
  type CalibrationLimits,
  type CalibrationRunView,
  type CalibrationSweepView,
  type SweepMark,
} from "../../../ipc";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { useAppSnapshot } from "../../../state/useAppState";
import { useTreadmillStore } from "../../../store/treadmillStore";
import type { CalibrationPoint } from "../../../store/types";
import { useGuidedTask } from "../../guided/useGuidedTask";
import { dialogOpen } from "../../useDialog";
import { PLAIN } from "../../../names";
import { ROW_BUTTON, SIDE_CONTROLS, SIDE_TEXT, SideRow, WrapRow } from "../../lineup";
import { GhostButton, Hint, Label, NeonButton, PlainLine } from "../../ui";
import { cx, send } from "../../util";
import { INPUT_CLASS } from "../fields";
import {
  calibrationRows,
  chrono,
  deckVerdict,
  droppedLine,
  learnedLines,
  LEARNED_REPLACED,
  listedTarget,
  runRowFor,
  settingSteps,
  type CalibrationRow,
} from "./guided";
import { PointsAside, StartFresh } from "./FreshStart";
import { GuidePanel, RunRow, TopSpeedQuestion } from "./GuidePanel";
import { appliedScale } from "./math";
import { StepPanel } from "./StepPanel";
import { StrideFit } from "./StrideFit";
import { summaryParts } from "./summary";
import { shortcutLabel } from "../../../hud/shortcutLabel";

/** Beside BELT_LOOP's field while no loop is saved: why no speed lists a RUN yet. */
const BELT_FIRST = "Press SAVE to list the speeds to RUN.";

/** Secondary actions: outlined grey, never text alone. */
const OUTLINED = "border border-white/20";

/** Which way a run belongs to a walk: RUN ALL's sweep, the guided walk, or neither. */
type Walk = "sweep" | "guide" | null;

/**
 * GROUND_TRUTH, the guided calibration. The belt loop's length comes first,
 * asked once per treadmill (`snapshot.calibration.belt_cm`). Then one
 * question, the fastest the user walks: Rust plans the guided walk
 * (`snapshot.calibration.guide`) from the slowest speed to that one, with
 * midpoint checks, and each speed waits for RUN. The target list and RUN ALL
 * are the advanced way in. Each row is one speed: RUN (the user's press) sets the belt to it, and the user taps
 * as the belt mark passes (TAP, Space in the dashboard, Alt+Space anywhere).
 * Rust timestamps the taps and ends the run once they agree, with the point
 * it gives and saves it by itself, averaged into the saved point at that speed
 * if there is one. UNDO puts the points back as they were before the run, until
 * the next run starts or the panel closes. ADD RUN times a saved point again.
 * RUN ALL walks every row as a sweep (`snapshot.calibration.sweep`): a saved
 * or skipped speed leaves the belt alone, and the next waits for RUN. The run panel follows
 * `snapshot.calibration.run`, so it is back where it was when the dashboard
 * reopens mid-run. STOP is never disabled. The target list is a Rust setting
 * (`snapshot.calibration.targets`): ADD_SPEED and remove go through Rust.
 * While a run is open its card (status, TAP, counter, STOP) sits at the top,
 * above the walk and the rows, so the 760x600 window shows it without
 * scrolling, and each new phase scrolls it into view. A walk's RUN is the one
 * way on, so the rows' own RUN buttons hide while a walk is open.
 * START FRESH sets the treadmill's points aside before a new walk, and while
 * a set is aside (`snapshot.calibration.aside_count`) RESTORE and KEEP NEW
 * settle it; Rust keeps both sets. STRIDE_FIT, set by feel, is a stride and
 * program limit, not a point, so it sits under the points once the belt loop is
 * known, while no run or walk is open. Until the loop is saved only saved
 * points list (no speed can RUN), and BELT_LOOP says why beside its field.
 * While GROUND_TRUTH holds the dashboard on top (`snapshot.guided_task`), the
 * panel is outlined in cyan and scrolled into view, so the pin's reason shows.
 */
export function GuidedCalibration() {
  const snap = useAppSnapshot();
  const points = useTreadmillStore((s) => s.calibrationPoints);
  const removePoint = useTreadmillStore((s) => s.removeCalibrationPoint);
  // A measured point holds every run timed at its speed, so deleting one asks first.
  const askRemovePoint = (row: CalibrationRow) => {
    if (row.index === null || !row.point) return;
    const index = row.index;
    const kmh = row.targetKmh.toFixed(1);
    const runs = row.point.runs ?? 1;
    const what = row.point.stride_only ? "learned stride" : runs === 1 ? "1 run" : `${runs} runs`;
    useTreadmillStore.getState().confirm({
      title: `Delete the ${kmh} km/h point`,
      message: `The ${kmh} km/h point and its ${what} ${row.point.stride_only ? "is" : "are"} deleted for good.`,
      confirmLabel: "Delete",
      tone: "danger",
      onConfirm: () => removePoint(index),
    });
  };
  // Which RUN was pressed, only for its status line; the open run itself is Rust's.
  const [pressed, setPressed] = useState<number | null>(null);
  const runAction = useAction();
  // Which remove was pressed, for its status line under that row.
  const [removing, setRemoving] = useState<number | null>(null);
  const removeAction = useAction();
  // BELT_LOOP's form is open again after CHANGE.
  const [editingBelt, setEditingBelt] = useState(false);
  // TARGET_LIST is open (view state only).
  const [advanced, setAdvanced] = useState(false);
  const minKmh = useTreadmillStore((s) => s.minSpeed);
  const maxKmh = useTreadmillStore((s) => s.maxSpeed);
  const cal = snap?.calibration;
  // The full panel stays shut for a calibrated treadmill until asked for, and is always open mid-run.
  const [expanded, setExpanded] = useState(false);
  const activeRef = useRef<HTMLDivElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const phaseKey = cal?.run
    ? `${cal.run.target_kmh}:${cal.run.phase}:${cal.run.steps?.phase ?? ""}:${cal.run.saved}`
    : null;
  // Each new phase brings the open run's card into view.
  useEffect(() => {
    if (phaseKey !== null) activeRef.current?.scrollIntoView?.({ block: "start", behavior: "smooth" });
  }, [phaseKey]);
  // GROUND_TRUTH holds the dashboard on top: bring the panel into view when the pin starts or the
  // page opens with it (an open run's card scrolls itself, above).
  const held = snap?.guided_task?.tasks.includes("ground_truth") ?? false;
  const hasRun = Boolean(cal?.run);
  useEffect(() => {
    if (held && !hasRun) rootRef.current?.scrollIntoView?.({ block: "start", behavior: "smooth" });
  }, [held, hasRun]);
  // The dashboard stays open and on top while a run, sweep or walk is open (#139).
  const active = Boolean(cal?.run || cal?.sweep || cal?.guide);
  useGuidedTask("ground_truth", active);
  // A long walk outlasts the pin's half hour, so each new speed starts its clock again.
  const runKmh = cal?.run?.target_kmh ?? null;
  useEffect(() => {
    if (active && runKmh !== null) send({ type: "guided_task_start", task: "ground_truth" });
  }, [active, runKmh]);
  if (!cal) return null;

  const run = cal.run;
  // The speed the deck ran: a start at the treadmill can differ from the one RUN asked.
  const ranKmh = run ? (run.result?.point.speed ?? run.target_kmh) : null;
  // The run's speed always has a row, even if its point was deleted mid-run.
  const rows = calibrationRows(points, [...cal.targets.map((t) => t.kmh), ...(ranKmh !== null ? [ranKmh] : [])]);
  const runRow = ranKmh !== null ? runRowFor(rows, ranKmh) : null;
  // The deck's own settings for the top speed stepper: DECK_PROFILE's, else the min and max settings.
  const deckSteps = snap.deck.speed_steps.map((st) => st.hw_kmh);
  const topSteps = deckSteps.length > 1 ? deckSteps : settingSteps(minKmh, maxKmh);
  const sweep = cal.sweep;
  const guide = cal.guide;
  const walk: Walk = guide ? "guide" : sweep ? "sweep" : null;
  const beltSet = cal.belt_cm !== null;
  const running = run !== null && run.phase !== "measured";
  const collapsed = points.length > 0 && !active && cal.aside_count === null && !expanded;
  // Until the loop is saved no speed can RUN, so only rows with a saved point list.
  const listed = beltSet ? rows : rows.filter((row) => row.point);
  // The tape line shows only where a RUN does: the rows' own, or the walk's or sweep's next speed.
  const runShows =
    beltSet && !run && (walk === null || (guide !== null && guide.next_kmh !== null) || (sweep !== null && sweep.current !== null));

  const start = (row: CalibrationRow) => {
    setPressed(row.targetKmh);
    void runAction.run(() => dispatch({ type: "calibration_run_start", target_kmh: row.targetKmh }));
  };

  return (
    <div
      ref={rootRef}
      data-testid="ground-truth"
      // The pin's cyan frame is an outline 0.75rem out from the content, so it takes no room: the
      // content lines up with the other sections and the frame moves nothing.
      className={cx(
        "scroll-mt-2 space-y-3 rounded-lg py-2 outline-offset-[0.75rem]",
        held ? "outline outline-neon-cyan/60" : "outline-none",
      )}
    >
      {/* GROUND_TRUTH and its plain line, with LOCKED ON TOP (kept whole) on the codename's baseline
          beside them, or under them once it doesn't fit beside. */}
      <SideRow align="baseline" gap="0.25rem 0.75rem" data-testid="header-with-action">
        <div className={SIDE_TEXT}>
          <div className="font-digital text-xs font-bold uppercase tracking-[0.18em] text-neon-cyan">GROUND_TRUTH</div>
          <PlainLine text={PLAIN.GROUND_TRUTH} />
        </div>
        {held && (
          <span className="font-mono text-2xs font-bold uppercase whitespace-nowrap tracking-[0.14em] text-neon-cyan" title="GROUND_TRUTH keeps your dashboard open and on top.">
            LOCKED ON TOP
          </span>
        )}
      </SideRow>
      {points.length > 0 && !active && cal.aside_count === null && (
        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
          <Hint className="text-white/85">{summaryParts(points, rows.length).join(" · ")}</Hint>
          <button
            type="button"
            aria-expanded={!collapsed}
            onClick={() => setExpanded((v) => !v)}
            className="flex items-center gap-1 font-mono text-xs font-bold uppercase tracking-[0.15em] text-white/60 transition-colors hover:text-neon-cyan"
          >
            {collapsed ? <ChevronRight size={14} /> : <ChevronDown size={14} />}
            GROUND_TRUTH details
          </button>
        </div>
      )}
      {!collapsed && <>
      {run && (
        <div ref={activeRef} className="hacker-panel scroll-mt-2 rounded-lg border-neon-cyan/30 bg-white/[0.02] p-3">
          <Readout label="SPEED" value={`${(ranKmh ?? run.target_kmh).toFixed(1)} km/h`} className="text-neon-cyan" />
          <RunPanel
            run={run}
            limits={cal.limits}
            rawKmh={snap.deck.raw_speed_kmh}
            deckCounts={cal.deck_counts}
            walk={walk}
            onClosed={() => {
              setPressed(null);
              runAction.reset();
            }}
          />
        </div>
      )}
      {!run &&
        (!beltSet || editingBelt ? (
          <BeltLoopStep
            limits={cal.limits}
            current={cal.belt_cm}
            treadmillKnown={cal.belt_treadmill}
            onSaved={() => setEditingBelt(false)}
          />
        ) : (
          <div className="flex items-center justify-between gap-3">
            <Readout label="BELT_LOOP" value={`${(cal.belt_cm ?? 0).toFixed(0)} cm`} className="text-white" />
            <GhostButton className={OUTLINED} onClick={() => setEditingBelt(true)}>CHANGE</GhostButton>
          </div>
        ))}
      {runShows && (
        <div className="space-y-0.5" data-testid="tape-hint">
          <Hint>Stick a strip of tape across your belt as a mark.</Hint>
          <Hint>Press RUN, then tap each time the mark passes.</Hint>
        </div>
      )}
      {beltSet && guide && <GuidePanel guide={guide} running={running} stop={<StopButton inRow />} />}
      {beltSet && sweep && <SweepPanel sweep={sweep} running={running} />}
      {cal.aside_count !== null && !run && <PointsAside count={cal.aside_count} newPoints={points.length} />}
      {listed.length > 0 && <Label>POINTS</Label>}
      <div className="space-y-2">
        {/* The points, a card each: its tiles in columns of one width (POINT_TILES), so SPEED,
            STRIDE, FACTOR and RUNS start at one x down the list, with RUN and remove beside them,
            or under them at the card's width once the four tiles would not fit one line. */}
        <div className={POINTS_GRID} data-testid="points-grid">
        {listed.map((row) => {
          const listed = listedTarget(cal.targets, row.targetKmh);
          const outOfRange = listed !== null && !listed.runnable;
          // Why RUN is off, said on the row itself.
          const rowReason = outOfRange ? `${row.targetKmh.toFixed(1)} km/h is outside your treadmill's speed range.` : null;
          const removable = listed !== null && !row.point && !(run && row === runRow);
          return (
          <div key={row.targetKmh} className={POINT_CARD} data-testid="point-card">
            {/* The tiles with RUN beside them (or under them), and the remove icon at the card's end,
                centred on them, so no line ever holds an icon alone. */}
            <div className="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-1">
            <SideRow textMin={POINT_TILES_MIN} gap="0.5rem 0.75rem">
              <div className={cx(SIDE_TEXT, POINT_TILES)}>
                <Readout label="SPEED" value={`${row.targetKmh.toFixed(1)} km/h`} className="text-neon-cyan" />
                {row.point ? (
                  <>
                    <Readout label="STRIDE" value={`${row.point.stride_length_cm.toFixed(1)} cm`} className="text-white" />
                    <Readout
                      label="FACTOR"
                      value={row.point.stride_only ? "--" : `${row.point.distance_scale.toFixed(3)}x`}
                      className="text-white"
                      hint={row.point.stride_only ? undefined : appliedHint(row.point.distance_scale, cal.limits)}
                    />
                    <Readout label="RUNS" value={String(row.point.runs ?? 1)} className="text-white" />
                  </>
                ) : (
                  // On SPEED's value line, across the columns the point's tiles would take.
                  <span className="col-[2/-1] self-baseline-last font-mono text-xs uppercase tracking-[0.15em] text-white/60">
                    Uncalibrated
                  </span>
                )}
              </div>
              {walk === null && beltSet && (
              <div className={cx(SIDE_CONTROLS, POINT_ACTIONS)}>
                  <NeonButton
                    onClick={() => start(row)}
                    disabled={runAction.pending || outOfRange}
                    title={rowReason ?? undefined}
                    className="grow px-3 py-1.5"
                  >
                    <Either on={Boolean(row.point)} yes="ADD RUN" no="RUN" glitch />
                  </NeonButton>
              </div>
              )}
            </SideRow>
            <span className="flex items-center">
                {removable && (
                  <button
                    type="button"
                    disabled={removeAction.pending}
                    onClick={() => {
                      setRemoving(row.targetKmh);
                      void removeAction.run(() => dispatch({ type: "calibration_target_remove", kmh: row.targetKmh }));
                    }}
                    aria-label={`Remove ${row.targetKmh.toFixed(1)} km/h from the target list`}
                    title={`Remove ${row.targetKmh.toFixed(1)} km/h from the target list`}
                    className="rounded p-1.5 text-neon-magenta/80 transition-colors hover:bg-neon-magenta/15 hover:text-neon-magenta"
                  >
                    <X size={14} />
                  </button>
                )}
                {row.point && row.index !== null && (
                  <button
                    type="button"
                    onClick={() => askRemovePoint(row)}
                    aria-label={`Delete the ${row.targetKmh.toFixed(1)} km/h point`}
                    title={`Delete the ${row.targetKmh.toFixed(1)} km/h point`}
                    className="rounded p-1.5 text-neon-magenta/80 transition-colors hover:bg-neon-magenta/15 hover:text-neon-magenta"
                  >
                    <Trash2 size={14} />
                  </button>
                )}
            </span>
            </div>
            {row.point && <LearnedStride point={row.point} />}
            {walk === null && rowReason && (
              <Hint className="mt-2">
                <span className="font-bold text-white/80">RUN is off.</span> {rowReason} RUN ALL skips the speed.
              </Hint>
            )}
            {pressed === row.targetKmh && (
              <ActionStatus
                pending={runAction.pending && "Setting your belt speed…"}
                error={runAction.error}
                className="mt-2"
              />
            )}
            {removing === row.targetKmh && (
              <ActionStatus pending={removeAction.pending} error={removeAction.error} className="mt-2" />
            )}
          </div>
          );
        })}
        </div>
        {rows.some((row) => row.point && learnedLines(row.point).length > 0) && <Hint>{LEARNED_REPLACED}</Hint>}
      </div>
      {/* The walk's one question and START FRESH sit under the points, the way STRIDE_FIT does. */}
      {beltSet && !guide && !sweep && !run && <TopSpeedQuestion steps={topSteps} />}
      {beltSet && cal.belt_treadmill && cal.aside_count === null && points.length > 0 && !guide && !sweep && !run && (
        <StartFresh />
      )}
      {/* A stride and program limit, not a point: under the points, out of the way of a walk. */}
      {beltSet && !run && !guide && !sweep && <StrideFit />}
      <button
        type="button"
        aria-expanded={advanced}
        onClick={() => setAdvanced((v) => !v)}
        className="flex items-start gap-1 text-left font-mono text-xs font-bold uppercase tracking-[0.15em] text-white/60 transition-colors hover:text-neon-cyan"
      >
        {advanced ? <ChevronDown size={14} className="mt-px shrink-0" /> : <ChevronRight size={14} className="mt-px shrink-0" />}
        <span>
          TARGET_LIST
          <PlainLine text={PLAIN.TARGET_LIST} />
        </span>
      </button>
      {advanced && (
        <div className="space-y-3 border-l border-white/10 pl-3">
          <Hint>TARGET_LIST picks speeds by hand. RUN ALL runs them slowest first.</Hint>
          {beltSet && !walk && !run && (
            <div>
              <NeonButton
                className="w-full py-2"
                disabled={runAction.pending}
                onClick={() => {
                  setPressed(-1);
                  void runAction.run(() => dispatch({ type: "calibration_sweep_start" }));
                }}
              >
                RUN ALL
              </NeonButton>
              {pressed === -1 && (
                <ActionStatus
                  pending={runAction.pending && "Setting your belt speed…"}
                  error={runAction.error}
                  className="mt-1"
                />
              )}
            </div>
          )}
          <AddSpeed />
        </div>
      )}
      </>}
    </div>
  );
}

/** DECK_GAIT on a point row: the stride came from the deck's step count. What replaces it shows once under the list. */
function LearnedStride({ point }: { point: CalibrationPoint }) {
  const lines = learnedLines(point);
  if (lines.length === 0) return null;
  return (
    <div className="mt-2 space-y-0.5">
      <div className="font-mono text-xs font-bold uppercase tracking-[0.15em] text-neon-cyan">DECK_GAIT</div>
      {lines.map((line) => (
        <PlainLine key={line} text={line} />
      ))}
    </div>
  );
}

/** A stored factor outside the limits is applied held inside them; say so under it. */
function appliedHint(scale: number, limits: CalibrationLimits): string | undefined {
  const applied = appliedScale(scale, limits);
  return applied === scale ? undefined : `Applied as ${applied.toFixed(2)}.`;
}

/** BELT_LOOP: asked once per treadmill, with a short guide. Rust checks and keeps it. */
function BeltLoopStep({
  limits,
  current,
  treadmillKnown,
  onSaved,
}: {
  limits: CalibrationLimits;
  current: number | null;
  treadmillKnown: boolean;
  onSaved: () => void;
}) {
  // Only a loop already measured for this treadmill fills the field; a new one starts empty.
  const [value, setValue] = useState(current === null ? "" : String(current));
  const lengthId = useId();
  const save = useAction();
  const submit = () => {
    if (value.trim() === "" || save.pending) return;
    void save.run(() => dispatch({ type: "calibration_belt_set", cm: Number(value) })).then((r) => {
      if (r !== undefined) onSaved();
    });
  };
  return (
    <div className="hacker-panel space-y-2 rounded-lg border-neon-cyan/20 bg-white/[0.02] p-3">
      <div>
        <Label className="text-neon-yellow">BELT_LOOP</Label>
        <PlainLine text={PLAIN.BELT_LOOP} />
      </div>
      <Hint>GROUND_TRUTH times your belt, so it needs your belt loop's length once for each treadmill.</Hint>
      <ol className="list-decimal space-y-1 pl-5 font-mono text-2xs text-white/70">
        <li>With your treadmill off, stick a strip of tape across your belt as a mark.</li>
        <li>Measure along the top from the mark, pushing your belt round by hand until the mark comes back.</li>
        <li>Enter the whole loop in cm, a little over twice your treadmill's length.</li>
      </ol>
      <div>
        <label htmlFor={lengthId} className="block">
          <Label>LENGTH</Label>
        </label>
        {/* The field, its unit, SAVE and the note share the field's text baseline. A number field's
            last baseline sits under its text (the spin buttons), so the label goes above the row
            rather than around the field, and the row aligns first baselines. */}
        <div className="mt-1 flex w-fit max-w-full flex-wrap items-baseline gap-2">
          <span className="flex items-baseline gap-2">
          <input
            id={lengthId}
            type="number"
            min={limits.min_belt_cm}
            max={limits.max_belt_cm}
            step={1}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && submit()}
            className={cx(INPUT_CLASS, "w-28")}
            aria-label="Belt loop length in cm"
          />
          <span className="font-mono text-xs text-white/60">cm</span>
          </span>
          {/* SAVE takes the line's width once it goes under the field. */}
          <NeonButton className="grow px-3 py-1.5" disabled={save.pending || value.trim() === ""} onClick={submit}>
            SAVE
          </NeonButton>
          {/* Why nothing lists under POINTS yet, beside the field that unlocks them. */}
          {current === null && <span className="font-mono text-2xs text-white/60">{BELT_FIRST}</span>}
        </div>
      </div>
      <ActionStatus pending={save.pending} error={save.error} />
      {!treadmillKnown && <Hint>Connect your treadmill first so your belt length is saved per treadmill.</Hint>}
    </div>
  );
}

/** ADD_SPEED: Rust checks the speed and keeps the list. */
function AddSpeed() {
  const add = useAction();
  const [value, setValue] = useState("");
  const speedId = useId();
  const submit = () => {
    if (value.trim() === "" || add.pending) return;
    void add
      .run(() => dispatch({ type: "calibration_target_add", kmh: Number(value) }), { done: "Added to the target list." })
      .then((r) => {
        if (r !== undefined) setValue("");
      });
  };
  return (
    <div>
      <label htmlFor={speedId} className="block">
        <Label>ADD_SPEED</Label>
      </label>
      {/* The field and ADD share the field's text baseline (first baselines, as BELT_LOOP's row). */}
      {/* As wide as the field and ADD while they fit one line; past that ADD takes the line's width. */}
      <div className="mt-1 flex w-fit max-w-full flex-wrap items-baseline gap-2">
        <input
          id={speedId}
          type="number"
          min={0}
          step={0.1}
          value={value}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && submit()}
          className={cx(INPUT_CLASS, "w-24")}
        />
        <GhostButton className={cx(OUTLINED, "grow")} disabled={add.pending || value.trim() === ""} onClick={submit}>
          <Plus size={14} className="mr-1 inline" />
          ADD
        </GhostButton>
      </div>
      <Hint className="mt-1">ADD_SPEED takes the km/h your treadmill shows, in 0.1 steps.</Hint>
      <ActionStatus pending={add.pending} error={add.error} done={add.done} className="mt-1" />
    </div>
  );
}

/** The points: one card each, under each other. */
const POINTS_GRID = "flex flex-col gap-2";

/** A point's card: its tiles and actions, then any notes under them. */
const POINT_CARD = "hacker-panel rounded-lg border-white/5 bg-white/[0.02] p-3";

/**
 * A point's tiles (SPEED, STRIDE, FACTOR, RUNS), each a label over its value, in columns of one
 * width packed from the left, wrapping by themselves, so every card's columns fall at the same x.
 * 4.5rem holds a tile's value in the digit face (4.5 km/h, 74.1 cm, 0.887x); a two-digit speed
 * such as 14.0 km/h reaches a little into the gap after it.
 */
const POINT_TILES = "grid grid-cols-[repeat(auto-fill,4.5rem)] items-start gap-x-2 gap-y-2";

/** Four tile columns and their gaps (4 x 4.5rem + 3 x 0.5rem): with less, RUN goes under the tiles. */
const POINT_TILES_MIN = "19.5rem";

/** RUN: beside the tiles at its own width, or under them at the card's width. */
const POINT_ACTIONS = "flex items-center justify-end gap-1 empty:hidden";

function Readout({ label, value, className, hint }: { label: string; value: string; className: string; hint?: string }) {
  return (
    <div className="space-y-0.5">
      <div className="font-mono text-xs uppercase text-white/60">{label}</div>
      {/* A value and its unit stay on one line. */}
      <div className={cx("whitespace-nowrap font-digital text-sm", className)}>{value}</div>
      {hint && <div className="font-mono text-2xs text-neon-yellow">{hint}</div>}
    </div>
  );
}

/** Space in a field types a space; anywhere else in the window it is a tap. */
function typingInto(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName);
}

/** One run: SPIN_UP, TAPPING until Rust's taps agree, then MEASURED and the point it gives. */
function RunPanel({
  run,
  limits,
  rawKmh,
  deckCounts,
  walk,
  onClosed,
}: {
  run: CalibrationRunView;
  limits: CalibrationLimits;
  rawKmh: number;
  /** The deck's step counter is live, so GAIT_SYNC counts the deck's footsteps. */
  deckCounts: boolean;
  walk: Walk;
  onClosed: () => void;
}) {
  const inSweep = walk !== null;
  const tap = useAction();
  const again = useAction();
  const undo = useAction();
  const closing = useAction();
  const listening = run.phase !== "measured";
  // GAIT_SYNC's footsteps take the same keys once the belt is measured.
  const keysListening = listening || (run.steps !== null && run.steps.phase !== "measured");
  const sendTap = tap.run;
  // The global tap shortcut (Alt+Space, ⌃⌥Space unless changed); none while switched off.
  const shortcuts = useAppSnapshot()?.shortcuts;
  const tapKey = shortcuts ? shortcutLabel(shortcuts, "calibration_tap") : null;

  // Space taps while the dashboard has focus; Alt+Space (⌃⌥Space on macOS)
  // reaches Rust's input hook from any window, so the two never count one
  // press twice.
  useEffect(() => {
    if (!keysListening) return;
    const onKey = (e: KeyboardEvent) => {
      // While a dialog is open, Space presses its focused button and is not a tap.
      if (e.key !== " " || e.altKey || e.ctrlKey || e.metaKey || typingInto(e.target) || dialogOpen()) return;
      // Also keeps a focused button from treating Space as its own click.
      e.preventDefault();
      if (e.repeat) return;
      void sendTap(() => dispatch({ type: "calibration_tap" }));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [keysListening, sendTap]);

  // In a sweep or the walk, closing a run that has no saved point skips its speed.
  const close = () => {
    const command =
      walk === "sweep"
        ? ({ type: "calibration_sweep_next", saved: false } as const)
        : walk === "guide"
          ? ({ type: "calibration_guide_skip" } as const)
          : ({ type: "calibration_run_close" } as const);
    void closing.run(() => dispatch(command)).finally(onClosed);
  };

  const phaseLabel = { settling: "SPIN_UP", tapping: "TAPPING", measured: "MEASURED" }[run.phase];
  const r = run.result;
  const dropped = droppedLine(run.dropped);
  const progress = Math.min(1, run.kept / limits.min_agreeing);

  return (
    <div className="mt-3 space-y-3 border-t border-white/10 pt-3">
      {/* The phase and STOP share one row, so the readings under them sit on one baseline. */}
      <div className="flex items-start justify-between gap-3">
        <Label className="text-neon-yellow">{phaseLabel}</Label>
        {/* STOP stays while the run or its footsteps need your belt. A saved run has nothing left to stop for. */}
        {(keysListening || !run.saved) && <StopButton />}
      </div>
      {/* While tapping, the live readings. Once measured, the result row below holds them. */}
      {listening && (
        <div className="flex flex-wrap items-start gap-x-6 gap-y-2">
          <Readout label="SHOWN" value={`${rawKmh.toFixed(1)} km/h`} className="text-white" />
          <Readout
            label="REAL"
            value={run.measured_kmh === null ? "--" : `${run.measured_kmh.toFixed(2)} km/h`}
            className="text-neon-cyan"
          />
          <Readout label="PASSES" value={String(run.passes)} className="text-white" />
          <Readout label="TIME" value={chrono(run.elapsed_s)} className="text-white" />
        </div>
      )}

      {listening && (
        <div className="space-y-2">
          <Hint>
            {run.phase === "settling"
              ? `When your belt is steady at ${run.target_kmh.toFixed(1)} km/h, tap each time the mark passes.`
              : "Keep tapping each time the mark passes. The run ends by itself once the times agree."}
          </Hint>
          <button
            type="button"
            onPointerDown={(e) => {
              // The press, not the release, is the moment the mark passed.
              if (e.button !== 0) return;
              void tap.run(() => dispatch({ type: "calibration_tap" }));
            }}
            className="w-full select-none rounded-lg border-2 border-neon-cyan/70 bg-neon-cyan/10 py-6 font-digital text-2xl font-bold tracking-[0.3em] text-neon-cyan transition-colors active:bg-neon-cyan/30"
          >
            TAP
          </button>
          <ActionStatus pending={false} error={tap.error} />
          <Hint>
            {tapKey ? `Space taps in the dashboard. ${tapKey} taps from any window.` : "Space taps in the dashboard."}
          </Hint>
          <div
            className="h-1.5 overflow-hidden rounded bg-white/10"
            role="progressbar"
            aria-label="Agreeing passes"
            aria-valuemin={0}
            aria-valuemax={limits.min_agreeing}
            aria-valuenow={Math.min(run.kept, limits.min_agreeing)}
          >
            <div className="h-full bg-neon-cyan transition-all" style={{ width: `${progress * 100}%` }} />
          </div>
          <div className="font-mono text-xs text-white/60">
            {run.kept} of {limits.min_agreeing} agreeing times between passes.
          </div>
          {run.reported_kmh !== null && run.measured_kmh !== null && (
            <div className="font-mono text-xs text-white/60">
              Your treadmill shows {run.reported_kmh.toFixed(1)} km/h. Your belt measures {run.measured_kmh.toFixed(2)} km/h.
            </div>
          )}
          {dropped && <Hint>{dropped}</Hint>}
          {run.note && <div className="font-mono text-2xs text-neon-yellow">{run.note}</div>}
          {/* STOP (above) stops your belt and the run. This one ends the run and leaves your belt going. */}
          {/* The line beside its button, or above it with the button at the whole width once narrow. */}
          <SideRow gap="0.5rem 0.75rem">
            <Hint className={cx(SIDE_TEXT, "text-right")}>
              {inSweep ? "NEXT moves on and leaves your belt going." : "END RUN leaves your belt going."}
            </Hint>
            <GhostButton className={cx(SIDE_CONTROLS, OUTLINED)} disabled={closing.pending} onClick={close}>
              <Either on={inSweep} yes="NEXT" no="END RUN" glitch />
            </GhostButton>
          </SideRow>
          <ActionStatus pending={closing.pending} error={closing.error} align="end" />
        </div>
      )}

      {r && (
        <div className="space-y-3">
          <div className="font-digital text-sm text-white">
            {deckVerdict(r.point.speed, r.real_kmh, r.reported_kmh, run.saved ? "saved" : "undone")}
          </div>
          <div className="flex flex-wrap gap-4 rounded border border-white/5 bg-white/5 p-2">
            <Readout label="REAL" value={`${r.real_kmh.toFixed(2)} km/h`} className="text-neon-cyan" />
            <Readout label="SHOWN" value={`${r.reported_kmh.toFixed(2)} km/h`} className="text-white" />
            <Readout label="FACTOR" value={`${r.point.distance_scale.toFixed(3)}x`} className="text-white" />
            <Readout label="PASSES" value={String(run.passes)} className="text-white" />
          </div>
          {dropped && <Hint>{dropped}</Hint>}
          {/* The point is already saved, so CLOSE is the way on; UNDO and TAP AGAIN are the second thoughts. */}
          {/* UNDO and TAP AGAIN at the start (a wrap row as wide as they are while they fit), CLOSE at
              the end, or under them at the whole width once it doesn't fit beside them. */}
          <SideRow gap="0.5rem">
          <div className={SIDE_TEXT}>
          <WrapRow gap="0.5rem" className="w-fit max-w-full">
            {run.saved && (
              <GhostButton
                className={OUTLINED}
                disabled={undo.pending}
                onClick={() => void undo.run(() => dispatch({ type: "calibration_undo" }))}
              >
                UNDO
              </GhostButton>
            )}
            <GhostButton
              className={OUTLINED}
              disabled={again.pending}
              onClick={() => void again.run(() => dispatch({ type: "calibration_tap_reset" }))}
            >
              TAP AGAIN
            </GhostButton>
          </WrapRow>
          </div>
            {/* In a sweep or the walk, the panel above has RUN and SKIP for the speed. */}
            {!inSweep && (
              <NeonButton className={cx(SIDE_CONTROLS, "px-5 py-2")} disabled={closing.pending} onClick={close}>
                CLOSE
              </NeonButton>
            )}
          </SideRow>
          <ActionStatus pending={closing.pending} error={closing.error} />
          <ActionStatus pending={undo.pending} error={undo.error} />
          <ActionStatus pending={again.pending} error={again.error} />
          <StepPanel run={run} limits={limits} deckCounts={deckCounts} />
        </div>
      )}
    </div>
  );
}

/**
 * STOP: the belt stops, as with the HUD's STOP. Never disabled. `inRow`: STOP is a button of a
 * `RunRow` beside RUN and NEXT, and its status line goes under the whole row, at its end.
 */
function StopButton({ inRow = false }: { inRow?: boolean }) {
  const stop = useAction();
  if (inRow)
    return (
      <>
        <NeonButton tone="magenta" className={cx(ROW_BUTTON, "px-3 py-1.5")} onClick={() => void stop.run(() => dispatch({ type: "stop" }))}>
          STOP
        </NeonButton>
        <ActionStatus pending={stop.pending && "Stopping your belt…"} error={stop.error} className="col-span-full justify-self-end" />
      </>
    );
  return (
    <div className="flex flex-col items-end">
      {/* Destructive, so a magenta outline (red is only for a lost link or a failure). */}
      <NeonButton tone="magenta" className="px-3 py-1.5" onClick={() => void stop.run(() => dispatch({ type: "stop" }))}>
        STOP
      </NeonButton>
      <ActionStatus pending={stop.pending && "Stopping your belt…"} error={stop.error} className="mt-1" />
    </div>
  );
}

const MARK_CLASS: Record<SweepMark | "current", string> = {
  saved: "border-neon-cyan/60 text-neon-cyan",
  skipped: "border-white/10 text-white/60 line-through",
  pending: "border-white/15 text-white/60",
  current: "border-neon-yellow/70 text-neon-yellow",
};

/** RUN ALL's progress: one chip per speed, then RUN on the next speed or the tally. */
function SweepPanel({ sweep, running }: { sweep: CalibrationSweepView; running: boolean }) {
  const next = useAction();
  const end = useAction();
  const done = sweep.current === null;
  const savedCount = sweep.marks.filter((m) => m === "saved").length;
  const total = sweep.targets_kmh.length;
  const position = sweep.current === null ? total : sweep.current + 1;
  const nextKmh = sweep.current === null ? null : sweep.targets_kmh[sweep.current];
  return (
    <div className="hacker-panel space-y-3 rounded-lg border-neon-yellow/20 bg-white/[0.02] p-3">
      <div className="flex items-center justify-between gap-3">
        <Label className="text-neon-yellow">
          SWEEP {position}/{total}
        </Label>
        <GhostButton className={OUTLINED}
          disabled={end.pending}
          onClick={() => void end.run(() => dispatch({ type: "calibration_sweep_end" }))}
        >
          <Either on={done} yes="Close" no="END SWEEP" glitch />
        </GhostButton>
      </div>
      <ol className="flex flex-wrap gap-1.5" aria-label="Sweep speeds">
        {sweep.targets_kmh.map((kmh, i) => {
          const mark = sweep.marks[i];
          const key = i === sweep.current ? "current" : mark;
          return (
            <li
              key={kmh}
              className={cx("flex items-center gap-1 rounded border px-2 py-1 font-digital text-xs", MARK_CLASS[key])}
            >
              {mark === "saved" && <Check size={12} aria-hidden />}
              {kmh.toFixed(1)}
              <span className="sr-only">{key}</span>
            </li>
          );
        })}
      </ol>
      <ActionStatus pending={false} error={end.error} />
      {done && (
        <Hint>
          Sweep complete: {savedCount} of {total} speeds saved.
        </Hint>
      )}
      {nextKmh !== null && !running && (
        <div>
          <Hint>RUN sets your belt to the next speed, {nextKmh.toFixed(1)} km/h.</Hint>
          <RunRow className="mt-2">
            <NeonButton
              className={cx(ROW_BUTTON, "py-2")}
              disabled={next.pending}
              onClick={() => void next.run(() => dispatch({ type: "calibration_sweep_run" }))}
            >
              RUN {nextKmh.toFixed(1)} km/h
            </NeonButton>
            <GhostButton className={cx(ROW_BUTTON, OUTLINED)}
              disabled={next.pending}
              onClick={() => void next.run(() => dispatch({ type: "calibration_sweep_next", saved: false }))}
            >
              NEXT
            </GhostButton>
            <StopButton inRow />
          </RunRow>
          <ActionStatus pending={next.pending && "Setting your belt speed…"} error={next.error} className="mt-1" />
        </div>
      )}
    </div>
  );
}

import { dispatch, type CalibrationLimits, type CalibrationRunView, type StepRunView } from "../../../ipc";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { PLAIN } from "../../../names";
import { Hint, Label, NeonButton, PlainLine } from "../../ui";
import { OutlineButton } from "../fields";
import { chrono } from "./guided";

/** The line under the deck's count about the counts it made twice, if any. */
function doubleCounts(doubles: number): string | null {
  if (doubles <= 0) return null;
  return doubles === 1 ? "1 double count dropped." : `${doubles} double counts dropped.`;
}

/** The line under the step counter about taps dropped against the median, if any. */
function droppedSteps(dropped: number): string | null {
  if (dropped <= 0) return null;
  return dropped === 1 ? "1 footstep dropped as a miss or a double." : `${dropped} footsteps dropped as misses or doubles.`;
}

/**
 * GAIT_SYNC, the footstep phase after a belt run is measured (Rust:
 * `calibration/steps.rs`). TAP STEPS (COUNT STEPS on a deck whose step counter
 * is live) starts it. On a counting deck the user just walks and Rust counts
 * the deck's footsteps until the cadence settles; otherwise TAP, Space and
 * Alt+Space time footsteps instead of the belt mark, until the steps agree. A
 * tap while the deck counts switches to tapping. Rust saves the stride by
 * itself, the same way as the belt's point, with UNDO. KEEP STRIDE leaves the stride
 * as it was. Nothing here moves the belt.
 */
export function StepPanel({
  run,
  limits,
  deckCounts,
}: {
  run: CalibrationRunView;
  limits: CalibrationLimits;
  /** The deck's step counter is live (`calibration.deck_counts`). */
  deckCounts: boolean;
}) {
  const steps = run.steps;
  const start = useAction();
  // The speed the deck ran, which a start at the treadmill can set apart from RUN's.
  const ranKmh = run.result?.point.speed ?? run.target_kmh;
  const kmh = ranKmh.toFixed(1);
  // The stride joins the point the belt run saved; once UNDO took that back, TAP AGAIN on the belt comes first.
  if (steps === null && !run.saved) return null;
  return (
    <div className="space-y-2 rounded border border-neon-cyan/20 bg-white/[0.02] p-2">
      <div>
        <Label className="text-neon-yellow">GAIT_SYNC</Label>
        <PlainLine text={PLAIN.GAIT_SYNC} />
      </div>
      {steps === null ? (
        <>
          <Hint>
            {deckCounts
              ? `Your treadmill counts your footsteps to measure your stride at ${kmh} km/h.`
              : `Tap each footstep, left and right, to measure your stride at ${kmh} km/h.`}
          </Hint>
          <NeonButton
            className="w-full py-2"
            disabled={start.pending}
            onClick={() => void start.run(() => dispatch({ type: "calibration_steps_start" }))}
          >
            {deckCounts ? "COUNT STEPS" : "TAP STEPS"}
          </NeonButton>
          <ActionStatus pending={start.pending} error={start.error} />
        </>
      ) : steps.result === null ? (
        steps.source === "deck" ? (
          <StepCounting steps={steps} limits={limits} />
        ) : (
          <StepTapping steps={steps} limits={limits} />
        )
      ) : (
        <StepResult steps={steps} kmh={ranKmh} deckCounts={deckCounts} />
      )}
    </div>
  );
}

function Readout({ label, value }: { label: string; value: string }) {
  return (
    <div className="space-y-0.5">
      <div className="font-mono text-xs uppercase text-white/60">{label}</div>
      <div className="font-digital text-sm text-white">{value}</div>
    </div>
  );
}

function StepTapping({ steps, limits }: { steps: StepRunView; limits: CalibrationLimits }) {
  const tap = useAction();
  const skip = useAction();
  const progress = Math.min(1, steps.kept / limits.min_steps);
  const dropped = droppedSteps(steps.dropped);
  return (
    <div className="space-y-2">
      <Hint>Tap each footstep, left and right. GAIT_SYNC ends by itself once the steps agree.</Hint>
      <div className="flex flex-wrap gap-4">
        <Readout label="STEPS" value={String(steps.steps)} />
        <Readout label="CADENCE" value={steps.cadence_spm === null ? "--" : `${steps.cadence_spm.toFixed(0)} /min`} />
        <Readout label="STRIDE" value={steps.stride_cm === null ? "--" : `${steps.stride_cm.toFixed(1)} cm`} />
        <Readout label="CHRONO" value={chrono(steps.elapsed_s)} />
      </div>
      <button
        type="button"
        onPointerDown={(e) => {
          // The press, not the release, is the moment the foot landed.
          if (e.button !== 0) return;
          void tap.run(() => dispatch({ type: "calibration_tap" }));
        }}
        className="w-full select-none rounded-lg border-2 border-neon-cyan/70 bg-neon-cyan/10 py-6 font-digital text-2xl font-bold tracking-[0.3em] text-neon-cyan transition-colors active:bg-neon-cyan/30"
      >
        TAP
      </button>
      <ActionStatus pending={false} error={tap.error} />
      <div
        className="h-1.5 overflow-hidden rounded bg-white/10"
        role="progressbar"
        aria-label="Agreeing footsteps"
        aria-valuemin={0}
        aria-valuemax={limits.min_steps}
        aria-valuenow={Math.min(steps.kept, limits.min_steps)}
      >
        <div className="h-full bg-neon-cyan transition-all" style={{ width: `${progress * 100}%` }} />
      </div>
      <div className="font-mono text-xs text-white/60">
        {steps.kept} of {limits.min_steps} agreeing times between footsteps.
      </div>
      {dropped && <Hint>{dropped}</Hint>}
      {steps.note && <div className="font-mono text-[11px] text-neon-yellow">{steps.note}</div>}
      <div className="flex items-center justify-end gap-2">
        <Hint>KEEP STRIDE ends GAIT_SYNC with your stride as it was.</Hint>
        <OutlineButton
          disabled={skip.pending}
          onClick={() => void skip.run(() => dispatch({ type: "calibration_steps_skip" }))}
        >
          KEEP STRIDE
        </OutlineButton>
      </div>
      <ActionStatus pending={skip.pending} error={skip.error} />
    </div>
  );
}

/** How far the deck's count has come: the span counted, then how far apart its last two windows are. */
function countLines(steps: StepRunView, limits: CalibrationLimits): string[] {
  if (steps.spread_pct === null) {
    const counted = Math.min(Math.floor(steps.elapsed_s), limits.deck_span_s);
    return [`Footsteps counted for ${counted} of ${limits.deck_span_s} s.`];
  }
  return [
    `Your last two ${limits.deck_span_s / 2} s spans differ by ${steps.spread_pct.toFixed(1)}%.`,
    `GAIT_SYNC ends at ${limits.deck_agree_pct.toFixed(0)}% or under.`,
  ];
}

/** The deck counting footsteps while the user walks: Rust ends it once the cadence settles. */
function StepCounting({ steps, limits }: { steps: StepRunView; limits: CalibrationLimits }) {
  const tap = useAction();
  const skip = useAction();
  const progress = Math.min(1, steps.elapsed_s / limits.deck_span_s);
  const doubles = doubleCounts(steps.doubles);
  return (
    <div className="space-y-2">
      <Hint>Walk at an even pace while your treadmill counts footsteps.</Hint>
      <Hint>GAIT_SYNC ends by itself once your cadence settles.</Hint>
      <div className="flex flex-wrap gap-4">
        <Readout label="STEPS" value={String(steps.steps)} />
        <Readout label="CADENCE" value={steps.cadence_spm === null ? "--" : `${steps.cadence_spm.toFixed(0)} /min`} />
        <Readout label="STRIDE" value={steps.stride_cm === null ? "--" : `${steps.stride_cm.toFixed(1)} cm`} />
        <Readout label="CHRONO" value={chrono(steps.elapsed_s)} />
      </div>
      <div
        className="h-1.5 overflow-hidden rounded bg-white/10"
        role="progressbar"
        aria-label="Seconds of footsteps counted"
        aria-valuemin={0}
        aria-valuemax={limits.deck_span_s}
        aria-valuenow={Math.min(Math.floor(steps.elapsed_s), limits.deck_span_s)}
      >
        <div className="h-full bg-neon-cyan transition-all" style={{ width: `${progress * 100}%` }} />
      </div>
      {countLines(steps, limits).map((line) => (
        <div key={line} className="font-mono text-xs text-white/60">
          {line}
        </div>
      ))}
      {doubles && <Hint>{doubles}</Hint>}
      {steps.note && <div className="font-mono text-[11px] text-neon-yellow">{steps.note}</div>}
      <Hint>TAP INSTEAD or Space switches to tapping footsteps.</Hint>
      <div className="flex items-center justify-end gap-2">
        <OutlineButton
          disabled={tap.pending}
          onClick={() => void tap.run(() => dispatch({ type: "calibration_tap" }))}
        >
          TAP INSTEAD
        </OutlineButton>
        <OutlineButton
          disabled={skip.pending}
          onClick={() => void skip.run(() => dispatch({ type: "calibration_steps_skip" }))}
        >
          KEEP STRIDE
        </OutlineButton>
      </div>
      <ActionStatus pending={tap.pending} error={tap.error} className="justify-end text-right" />
      <ActionStatus pending={skip.pending} error={skip.error} className="justify-end text-right" />
    </div>
  );
}

/** The measured stride, saved by Rust, with UNDO and TAP AGAIN (COUNT AGAIN on a counting deck). */
function StepResult({ steps, kmh, deckCounts }: { steps: StepRunView; kmh: number; deckCounts: boolean }) {
  const undo = useAction();
  const again = useAction();
  const r = steps.result;
  if (!r) return null;
  const speed = kmh.toFixed(1);
  return (
    <div className="space-y-2">
      <div className="font-digital text-sm text-white">
        {steps.undone
          ? `UNDO restored the ${speed} km/h point to your belt run's result.`
          : `Stride ${r.point.stride_length_cm.toFixed(1)} cm at ${(r.cadence_spm ?? 0).toFixed(0)} steps a minute for ${speed} km/h${steps.source === "deck" ? ", from your treadmill's count" : ""}. Saved.`}
      </div>
      <div className="flex gap-2">
        {steps.saved && (
          <NeonButton
            className="flex-1 py-2"
            disabled={undo.pending}
            onClick={() => void undo.run(() => dispatch({ type: "calibration_steps_undo" }))}
          >
            UNDO
          </NeonButton>
        )}
        <OutlineButton
          disabled={again.pending}
          onClick={() => void again.run(() => dispatch({ type: "calibration_steps_start" }))}
        >
          {deckCounts ? "COUNT AGAIN" : "TAP AGAIN"}
        </OutlineButton>
      </div>
      <ActionStatus pending={undo.pending} error={undo.error} />
      <ActionStatus pending={again.pending} error={again.error} />
    </div>
  );
}

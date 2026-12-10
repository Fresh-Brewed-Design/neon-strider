import { useEffect, useRef, type KeyboardEvent, type MouseEvent } from "react";
import { ActionStatus } from "../../components/ActionStatus";
import { Either, Swap } from "../../components/Swap";
import { PLAIN } from "../../names";
import { NeonButton, PlainLine } from "../ui";
import { cutPercent, cutReadout, indexAtX, pointReadout, stepIndex, type CutPoint } from "./cutLine";
import { TRIM_CLICK, TRIM_KEYS, TRIM_PENDING, TRIM_STRAVA, TRIM_WAITS } from "./trimTailText";
import type { TrimTailSetup, TrimTailState } from "./useTrimTail";

/**
 * The cut line over the chart while TRIM_TAIL is armed: it follows the pointer, a click picks,
 * and as a slider the arrow keys move it and Enter picks. The part a cut drops is shaded.
 */
export function TrimOverlay({ points, state }: { points: readonly CutPoint[]; state: TrimTailState }) {
  const { cut, setCut, disarm, pick } = state;
  const ref = useRef<HTMLDivElement>(null);
  const armed = cut !== null;
  // Focus on arming, so the keys work at once.
  useEffect(() => {
    if (armed) ref.current?.focus({ preventScroll: true });
  }, [armed]);
  if (cut === null) return null;

  const at = (e: MouseEvent<HTMLDivElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    // Layout px, so the Windows text size's zoom is not applied twice.
    const width = e.currentTarget.clientWidth;
    const scale = box.width > 0 ? width / box.width : 1;
    return indexAtX(points, (e.clientX - box.left) * scale, width);
  };
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      pick(cut);
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      disarm();
      return;
    }
    const next = stepIndex(points, cut, e.key, e.shiftKey);
    if (next === null) return;
    e.preventDefault();
    setCut(next);
  };
  const pct = cutPercent(points, cut);
  const seconds = (i: number) => Math.round((points[i].timestamp - points[0].timestamp) / 1000);
  return (
    <div
      ref={ref}
      role="slider"
      tabIndex={0}
      aria-label="TRIM_TAIL cut point"
      aria-valuemin={0}
      aria-valuemax={seconds(points.length - 1)}
      aria-valuenow={seconds(cut)}
      aria-valuetext={pointReadout(points, cut)}
      onPointerMove={(e) => setCut(at(e))}
      onClick={(e) => pick(at(e))}
      onKeyDown={onKey}
      className="absolute inset-0 cursor-crosshair outline-none focus-visible:ring-1 focus-visible:ring-neon-magenta/60"
    >
      <div aria-hidden className="pointer-events-none absolute inset-y-0 right-0 bg-neon-magenta/10" style={{ left: `${pct}%` }} />
      <div
        aria-hidden
        className="pointer-events-none absolute inset-y-0 w-px bg-neon-magenta shadow-[0_0_6px_var(--color-neon-magenta)]"
        style={{ left: `${pct}%` }}
      />
    </div>
  );
}

/** TRIM_TAIL under a History walk's chart: the button, its plain line, the hints and the result. */
export function TrimTailControl({
  points,
  state,
  setup,
}: {
  points: readonly CutPoint[];
  state: TrimTailState;
  setup: TrimTailSetup;
}) {
  const { cut, toggle, planAction, trimAction } = state;
  const armed = cut !== null;
  const busy = planAction.pending || trimAction.pending;
  // The readout's room is that of the walk's end, its longest time and km.
  const longest = cutReadout(
    (points[points.length - 1].timestamp - points[0].timestamp) / 1000,
    Math.max(...points.map((p) => p.distanceM)),
  );

  return (
    <section aria-label="Cut a walk's end" className="mt-2 flex flex-col items-start gap-1">
      <NeonButton
        tone="magenta"
        className="px-3 py-1.25"
        disabled={setup.live || busy}
        title={setup.live ? TRIM_WAITS : `TRIM_TAIL: ${PLAIN.TRIM_TAIL}`}
        aria-pressed={armed}
        onClick={toggle}
      >
        <Either on={armed} yes="Cancel trim" no="TRIM_TAIL" />
      </NeonButton>
      <PlainLine text={PLAIN.TRIM_TAIL} />
      {setup.live && <p className="font-mono text-2xs text-white/60">{TRIM_WAITS}</p>}
      {!setup.live && setup.onStrava && <p className="font-mono text-2xs text-white/60">{TRIM_STRAVA}</p>}
      {armed && (
        <div className="flex flex-col gap-0.5 font-mono text-2xs text-white/60">
          <p>{TRIM_CLICK}</p>
          <p>{TRIM_KEYS}</p>
          <p className="text-xs text-neon-magenta">
            <Swap shown={pointReadout(points, cut)} all={[longest]} align="start" />
          </p>
        </div>
      )}
      <ActionStatus pending={trimAction.pending && TRIM_PENDING} error={planAction.error ?? trimAction.error} done={trimAction.done} />
    </section>
  );
}

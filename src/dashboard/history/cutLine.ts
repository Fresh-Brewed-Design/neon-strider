import { km } from "../../format";
import { sectorClock } from "./sectorShares";

/** What TRIM_TAIL's cut line needs of a chart point. */
export interface CutPoint {
  timestamp: number;
  /** The session's distance so far in metres. */
  distanceM: number;
}

/**
 * Arrow keys move the cut line 10 s: fine enough to land within a few steps of where the walker
 * stepped off, while a two-hour walk still crosses in a few hundred presses.
 */
export const KEY_STEP_S = 10;
/** Page Up and Page Down (or Shift with an arrow) move it a minute, for long walks. */
export const PAGE_STEP_S = 60;

/** The index of the point nearest time `t` (the earlier one on a tie), in points ordered by time. */
export function nearestIndex(points: readonly CutPoint[], t: number): number {
  let lo = 0;
  let hi = points.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (points[mid].timestamp < t) lo = mid + 1;
    else hi = mid;
  }
  if (lo > 0 && t - points[lo - 1].timestamp <= points[lo].timestamp - t) return lo - 1;
  return lo;
}

/** The point under `x` px on a chart `width` px wide that spans the points' times. */
export function indexAtX(points: readonly CutPoint[], x: number, width: number): number {
  const t0 = points[0].timestamp;
  const span = Math.max(1, points[points.length - 1].timestamp - t0);
  const share = width > 0 ? Math.min(1, Math.max(0, x / width)) : 1;
  return nearestIndex(points, t0 + share * span);
}

/** Where point `i` sits across the chart, 0 to 100 %. */
export function cutPercent(points: readonly CutPoint[], i: number): number {
  const t0 = points[0].timestamp;
  const span = Math.max(1, points[points.length - 1].timestamp - t0);
  return ((points[i].timestamp - t0) / span) * 100;
}

/** Seconds from the walk's first point to point `i`, the chart's clock. */
export function chartSeconds(points: readonly CutPoint[], i: number): number {
  // Whole seconds, floored as Rust floors `TrimPlan::at_chart_s`, so the readout and the confirm agree.
  return Math.floor((points[i].timestamp - points[0].timestamp) / 1000);
}

/** The line under TRIM_TAIL while the cut line moves: "Cut at 42:10, keeps 2.81 km." */
export function cutReadout(chartS: number, keepM: number): string {
  return `Cut at ${sectorClock(chartS)}, keeps ${km(keepM)} km.`;
}

/** The readout for point `i`. */
export function pointReadout(points: readonly CutPoint[], i: number): string {
  return cutReadout(chartSeconds(points, i), points[i].distanceM);
}

/** Where a key moves the cut line from point `i`; null for a key that doesn't move it. */
export function stepIndex(points: readonly CutPoint[], i: number, key: string, shift: boolean): number | null {
  const last = points.length - 1;
  // At least one point each press, so a gap in the samples longer than the step never stalls it.
  const by = (s: number) => {
    const j = nearestIndex(points, points[i].timestamp + s * 1000);
    return j !== i ? j : Math.min(last, Math.max(0, i + Math.sign(s)));
  };
  switch (key) {
    case "ArrowLeft":
    case "ArrowDown":
      return by(-(shift ? PAGE_STEP_S : KEY_STEP_S));
    case "ArrowRight":
    case "ArrowUp":
      return by(shift ? PAGE_STEP_S : KEY_STEP_S);
    case "PageDown":
      return by(-PAGE_STEP_S);
    case "PageUp":
      return by(PAGE_STEP_S);
    case "Home":
      return 0;
    case "End":
      return last;
    default:
      return null;
  }
}

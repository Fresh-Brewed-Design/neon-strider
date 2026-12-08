import type { Sample } from "../../services/db/schema";

export interface ScopePoint {
  timestamp: number;
  speedKmh: number;
  inclinePercent: number;
  /** The session's distance so far in metres, from 0 at each saved session of a joined row (SECTOR_TIMES). */
  distanceM: number;
  /** Beats per minute saved with that second; null without a reading. */
  heartRate: number | null;
  /** Steps per minute saved with that second; null when the deck counted none. */
  cadence: number | null;
}

/** A reading of 0 or less is no reading. */
function reading(value: number | null): number | null {
  return value !== null && value > 0 ? value : null;
}

/** Samples of a (possibly merged) session, one per timestamp, oldest first. */
export function scopePoints(samples: Sample[]): ScopePoint[] {
  const byTime = new Map<number, Sample>();
  for (const s of samples) byTime.set(s.timestamp, s);
  return [...byTime.values()]
    .sort((a, b) => a.timestamp - b.timestamp)
    .map((s) => ({
      timestamp: s.timestamp,
      speedKmh: s.speed || 0,
      inclinePercent: s.incline || 0,
      distanceM: s.distance || 0,
      heartRate: reading(s.heart_rate),
      cadence: reading(s.cadence),
    }));
}

/** The lines drawn on their own axis, from readings that may be missing. */
export type RunKey = "heartRate" | "cadence";

export interface RunPoint {
  timestamp: number;
  value: number;
}

/**
 * One reading (heart rate or cadence) as runs of back-to-back readings. A second
 * without a reading ends a run, so the chart leaves a gap there instead of
 * joining across it. Empty when the walk has no such reading at all.
 */
export function readingRuns(points: ScopePoint[], key: RunKey): RunPoint[][] {
  const runs: RunPoint[][] = [];
  let run: RunPoint[] = [];
  for (const p of points) {
    const value = p[key];
    if (value === null) {
      if (run.length > 0) runs.push(run);
      run = [];
    } else {
      run.push({ timestamp: p.timestamp, value });
    }
  }
  if (run.length > 0) runs.push(run);
  return runs;
}

/** Space kept between a centred label and the corner labels beside it, in px. */
export const LABEL_CLEARANCE = 6;

/**
 * Whether labels set side by side (`gap` px apart) and centred on a row of `width`
 * px stay clear of the row's left and right labels, which take `leftWidth` and
 * `rightWidth` px from each edge.
 */
export function centredLabelsFit(
  width: number,
  leftWidth: number,
  rightWidth: number,
  labels: number[],
  gap: number,
): boolean {
  const total = labels.reduce((sum, l) => sum + l, 0) + gap * Math.max(0, labels.length - 1);
  const start = width / 2 - total / 2;
  return start >= leftWidth + LABEL_CLEARANCE && start + total <= width - rightWidth - LABEL_CLEARANCE;
}

/** The axis for a run line: the readings with some room, on round tens, at least 20 tall. */
export function runAxis(runs: RunPoint[][]): { min: number; max: number } | null {
  const all = runs.flat().map((p) => p.value);
  if (all.length === 0) return null;
  let min = Math.floor((Math.min(...all) - 5) / 10) * 10;
  let max = Math.ceil((Math.max(...all) + 5) / 10) * 10;
  if (max - min < 20) {
    const mid = (min + max) / 2;
    min = Math.floor((mid - 10) / 10) * 10;
    max = min + 20;
  }
  return { min: Math.max(0, min), max };
}

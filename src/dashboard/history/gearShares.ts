// GEAR_SPREAD: how a walk's moving time splits across the speeds the belt ran, from the
// samples History's chart already loaded. Pure, so the rules are tested apart from the panel.
import { formatDuration } from "../../format";

/** What GEAR_SPREAD reads from a sample: its time and the speed saved with it. */
export interface SpeedPoint {
  timestamp: number;
  speedKmh: number;
}

/** One segment of the bar: a speed and the seconds walked at it, or the folded rest. */
export interface GearShare {
  /** The speed in km/h, rounded to 0.1; null for the segment holding the smaller speeds. */
  kmh: number | null;
  seconds: number;
  /** How many speeds the segment holds: 1, or more for the folded rest. */
  speeds: number;
}

/** The engine saves one sample a second; the last sample stands for this long (as ECHO counts it). */
const SAMPLE_S = 1;
/**
 * A longer gap between samples is the app closed for an update, a lost link or the pause between
 * joined sessions, not time at that speed. The same limit as ECHO's `MAX_SAMPLE_GAP_S`.
 */
const MAX_SAMPLE_GAP_S = 5;
/**
 * Below this a speed is the belt still (Rust's `STILL_KMH`): half the deck's 0.1 km/h step, so a
 * speed that would round to 0.0 never counts as moving and the slowest real step always does.
 */
const STILL_KMH = 0.05;
/** Speeds group by the deck's own step, so every distinct speed the belt ran is its own group. */
const STEP_KMH = 0.1;
/**
 * The most entries the legend lists. Five entries of about "3.5 km/h 1h 05m" fit on one or two
 * lines across the History row at 760 px wide and 100 % text; past that, the smallest speeds fold
 * into one "other speeds" entry so the legend stays that short.
 */
export const MAX_ENTRIES = 5;

/** Speed rounded to the deck's step; `toFixed` keeps 3.4999 and 3.5 on one key. */
function roundKmh(kmh: number): number {
  return Number((Math.round(kmh / STEP_KMH) * STEP_KMH).toFixed(1));
}

/**
 * Seconds moving at each speed, slowest first, with any speeds past `MAX_ENTRIES` folded into one
 * last segment (`kmh` null). Only moving seconds count: a still or paused sample adds nothing.
 * Empty when the walk has no moving sample.
 */
export function gearSpread(points: SpeedPoint[]): GearShare[] {
  const sorted = [...points].sort((a, b) => a.timestamp - b.timestamp);
  const bySpeed = new Map<number, number>();
  sorted.forEach((p, i) => {
    if (!Number.isFinite(p.speedKmh) || p.speedKmh < STILL_KMH) return;
    const next = sorted[i + 1];
    const dt = next ? (next.timestamp - p.timestamp) / 1000 : SAMPLE_S;
    const seconds = Math.min(Math.max(dt, 0), MAX_SAMPLE_GAP_S);
    if (seconds <= 0) return;
    const kmh = roundKmh(p.speedKmh);
    bySpeed.set(kmh, (bySpeed.get(kmh) ?? 0) + seconds);
  });
  const all = [...bySpeed].map(([kmh, seconds]) => ({ kmh, seconds, speeds: 1 }));
  if (all.length <= MAX_ENTRIES) return all.sort((a, b) => a.kmh - b.kmh);
  // The longest speeds keep their own entry; one entry is kept for the rest.
  const byTime = [...all].sort((a, b) => b.seconds - a.seconds || a.kmh - b.kmh);
  const kept = byTime.slice(0, MAX_ENTRIES - 1).sort((a, b) => a.kmh - b.kmh);
  const rest = byTime.slice(MAX_ENTRIES - 1);
  const other: GearShare = { kmh: null, seconds: rest.reduce((t, s) => t + s.seconds, 0), speeds: rest.length };
  return [...kept, other];
}

/** The legend's words for a segment: "3.5 km/h 42m", or "other speeds 4m". */
export function gearLabel(share: GearShare): string {
  const name = share.kmh === null ? "other speeds" : `${share.kmh.toFixed(1)} km/h`;
  return `${name} ${formatDuration(share.seconds)}`;
}

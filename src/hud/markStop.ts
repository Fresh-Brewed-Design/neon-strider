import type { MarkStopSnapshot } from "../ipc";
import { PLAIN } from "../names";

/** The HUD's word for MARK_STOP (#585). */
export const MARK_LABEL = "MARK";

/**
 * The walk's km against MARK_STOP, as the HUD reads it: `1.2 / 2.0`. The walked km is cut to the
 * tenth below, so the reading says 2.0 only once the mark is reached; null with no mark.
 */
export function markReading(m: MarkStopSnapshot): string | null {
  if (m.mark_km === null) return null;
  const walked = Math.min(m.mark_km, Math.floor(Math.max(0, m.walked_km) * 10 + 1e-6) / 10);
  return `${walked.toFixed(1)} / ${m.mark_km.toFixed(1)}`;
}

/** The longest reading the mark can show (`mark_stop::MAX_KM`, 60 km), for the room it keeps. */
export const MARK_READING_HOLD = "60.0 / 60.0";

/**
 * TIME_LEFT (#668): Rust's minutes of walking to the mark ("12 min", "1 h 5 min"), at the belt's
 * speed or today's average; null with no mark, once reached, or with no pace known.
 */
export function markTime(m: MarkStopSnapshot): string | null {
  if (m.mark_km === null || m.reached || m.time_left === "") return null;
  return m.time_left;
}

/** The shortest-lived of the minutes' longest forms, for the room the HUD's minutes keep. */
export const MARK_TIME_HOLD = "under 1 min";

/**
 * The plain line under MARK_STOP on the Live page: the mark and the minutes to it ("2.0 km in 12
 * min"), the mark alone while no pace is known, the walk stopping at it, or the plain meaning.
 */
export function markStopLine(m: MarkStopSnapshot): string {
  if (m.mark_km === null) return PLAIN.MARK_STOP;
  const km = m.mark_km.toFixed(1);
  if (m.reached) return `stopping at ${km} km`;
  const time = markTime(m);
  return time === null ? `stop at ${km} km` : `${km} km in ${time}`;
}

/** Every plain line MARK_STOP can show, at the mark's longest (60 km), for the room it keeps. */
export const MARK_LINES = [PLAIN.MARK_STOP, "stop at 60.0 km", "stopping at 60.0 km", "60.0 km in under 1 min", "60.0 km in 99 h 59 min"];

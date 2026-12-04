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

/** The plain line under MARK_STOP on the Live page: the mark set, the walk stopping at it, or the plain meaning. */
export function markStopLine(m: MarkStopSnapshot): string {
  if (m.mark_km === null) return PLAIN.MARK_STOP;
  return m.reached ? `stopping at ${m.mark_km.toFixed(1)} km` : `stop at ${m.mark_km.toFixed(1)} km`;
}

/** Every plain line MARK_STOP can show, at the mark's longest (60 km), for the room it keeps. */
export const MARK_LINES = [PLAIN.MARK_STOP, "stop at 60.0 km", "stopping at 60.0 km"];

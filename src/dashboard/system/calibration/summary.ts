// The compact GROUND_TRUTH status: how many points and which speeds they cover.

import type { CalibrationPoint } from "../../../store/types";

/** The status line's parts: the point count, the speed range and any strides DECK_GAIT learned. */
export function summaryParts(points: readonly CalibrationPoint[]): string[] {
  const speeds = points.map((p) => p.speed);
  const lo = Math.min(...speeds).toFixed(1);
  const hi = Math.max(...speeds).toFixed(1);
  const parts = [points.length === 1 ? "1 point" : `${points.length} points`, lo === hi ? `${lo} km/h` : `${lo} to ${hi} km/h`];
  const learned = points.filter((p) => (p.learned_walks ?? 0) > 0).length;
  if (learned > 0) parts.push(learned === 1 ? "1 stride learned" : `${learned} strides learned`);
  return parts;
}

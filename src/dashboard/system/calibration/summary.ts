// The compact GROUND_TRUTH status: how many listed speeds are calibrated and which speeds the points cover.

import type { CalibrationPoint } from "../../../store/types";

/**
 * The status line's parts: how many of the listed speeds (`rows`, every row the panel lists) have
 * a point, the points' speed range, and any strides DECK_GAIT learned.
 */
export function summaryParts(points: readonly CalibrationPoint[], rows: number = points.length): string[] {
  const speeds = points.map((p) => p.speed);
  const lo = Math.min(...speeds).toFixed(1);
  const hi = Math.max(...speeds).toFixed(1);
  const parts = [
    `${points.length} of ${Math.max(rows, points.length)} calibrated`,
    lo === hi ? `${lo} km/h` : `${lo} to ${hi} km/h`,
  ];
  const learned = points.filter((p) => (p.learned_walks ?? 0) > 0).length;
  if (learned > 0) parts.push(learned === 1 ? "1 stride learned" : `${learned} strides learned`);
  return parts;
}

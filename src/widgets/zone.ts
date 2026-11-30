import type { PulseTarget, ZoneBand, ZonePosition } from "../ipc";
import type { Accent } from "./registry";

/** A heart rate zone's range for display, e.g. "133 to 152". */
export function zoneRange(z: ZoneBand): string {
  return `${z.low_bpm} to ${z.high_bpm}`;
}

/** The same range kept short for a half-width HUD cell, e.g. "133–152". */
export function zoneSpan(z: ZoneBand): string {
  return `${z.low_bpm}–${z.high_bpm}`;
}

/**
 * The colour of each position Rust sends: under and in the zone cyan (on, the live value's
 * colour), over it the warning's yellow. Green is today's colour only; the word says which.
 */
export const ZONE_ACCENT: Record<ZonePosition, Accent> = {
  under: "cyan",
  in: "cyan",
  over: "yellow",
};

/** A cool-down's pulse target for display, e.g. "to 114". */
export function targetRange(t: PulseTarget): string {
  return `to ${t.target_bpm}`;
}

/** The colour of a pulse against a cool-down target: down cyan (done), still high warm, no reading none. */
export function targetAccent(t: PulseTarget): Accent | null {
  if (t.down === null) return null;
  return t.down ? "cyan" : "yellow";
}

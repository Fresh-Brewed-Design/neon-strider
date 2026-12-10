// TRIM_TAIL's words, each line true read alone.
import { km } from "../../format";
import { sectorClock } from "./sectorShares";

export const TRIM_WAITS = "TRIM_TAIL waits for your walk to end.";
export const TRIM_STRAVA = "Strava keeps your walk at its old length.";
export const TRIM_CLICK = "Click your walk's chart where you stepped off.";
export const TRIM_KEYS = "Arrow keys move your cut line and Enter picks a point.";
export const TRIM_PENDING = "Trimming your walk…";
export const TRIM_LOST = "Cut samples can't be restored.";

/** The confirm's question: "Cut your walk at 42:10 and keep 2.81 km." */
export function trimQuestion(chartS: number, keepM: number): string {
  return `Cut your walk at ${sectorClock(chartS)} and keep ${km(keepM)} km.`;
}

/** The result under the button: "Trimmed your walk to 2.81 km and 41:55." */
export function trimDone(keepM: number, keepS: number): string {
  return `Trimmed your walk to ${km(keepM)} km and ${sectorClock(keepS)}.`;
}

// DATA_HAVEN's backup lines (#552), from `snapshot.data_haven.backup`. Rust owns the
// numbers and the error sentence; these only put them in words.
import type { DataHavenBackup } from "../../ipc";
import { dayText, timeText } from "./dates";

function walks(n: number): string {
  return n === 1 ? "1 walk" : `${n} walks`;
}

/** Where the backup stands, in one sentence. */
export function backupLine(b: DataHavenBackup, nowMs: number = Date.now()): string {
  if (b.uploading) return "Uploading a walk now.";
  if (b.waiting > 0) return `${walks(b.waiting)} waiting to upload.`;
  if (b.last_sync_ms === null) return "No walk backed up yet.";
  const sameDay = dayText(b.last_sync_ms, nowMs) === dayText(nowMs, nowMs);
  return sameDay
    ? `Last backup at ${timeText(b.last_sync_ms)}.`
    : `Last backup on ${dayText(b.last_sync_ms, nowMs)}, ${timeText(b.last_sync_ms)}.`;
}

/** BACK UP HISTORY's line: its progress while it runs, else what it would send. */
export function historyLine(b: DataHavenBackup, computer: string): string | null {
  if (b.history) return `${b.history.done} of ${b.history.total} older walks backed up.`;
  if (b.not_backed_up > 0) {
    return `${walks(b.not_backed_up)} ${b.not_backed_up === 1 ? "is" : "are"} only on your ${computer}.`;
  }
  return null;
}

/** What leaves the computer, said once under the backup's status. */
export const WHAT_LEAVES = "Each saved walk uploads with its totals and its readings for every second.";
export const WHAT_STAYS = (computer: string) => `Your settings and your Strava sign-in stay on your ${computer}.`;
/** Why older walks go up slowly. */
export const HISTORY_PACE = "Older walks upload slowly to stay inside Firebase's free plan.";

// DATA_HAVEN's backup lines (#552), from `snapshot.data_haven.backup`. Rust owns the
// numbers and the error sentence; these only put them in words.
import type { DataHavenBackup, DataHavenProject, DataHavenSync } from "../../ipc";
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
export const WHAT_STAYS = (computer: string) => `Your Strava sign-in and per-device settings stay on your ${computer}.`;
/** What else syncs (#553), and the conflict rule in one plain sentence. */
export const WHAT_SYNCS = "Programs, treadmill calibration and your personal settings sync between your devices.";
export const LAST_WRITER_WINS = "When two devices change the same item, the newer change wins.";
/** Why older walks go up slowly. */
export const HISTORY_PACE = "Older walks upload slowly to stay inside Firebase's free plan.";

/** When something happened, in one phrase: `at 14:05` today, else `on <day>, 14:05`. */
function when(ms: number, nowMs: number): string {
  return dayText(ms, nowMs) === dayText(nowMs, nowMs)
    ? `at ${timeText(ms)}`
    : `on ${dayText(ms, nowMs)}, ${timeText(ms)}`;
}

/** Where the sync with the other devices stands (#554), in one sentence. */
export function syncLine(s: DataHavenSync, nowMs: number = Date.now()): string {
  if (s.syncing) return "Syncing with your other devices now.";
  if (s.last_sync_ms === null) return "No sync with your other devices yet.";
  return `Last sync ${when(s.last_sync_ms, nowMs)}.`;
}

/** How many walks from other devices History shows; null with none. */
export function pulledLine(s: DataHavenSync): string | null {
  if (s.pulled_walks === 0) return null;
  return s.pulled_walks === 1
    ? "History shows 1 walk from your other devices."
    : `History shows ${s.pulled_walks} walks from your other devices.`;
}

// ---- USE YOUR OWN PROJECT (#568) ----

/** The second line under Google's refusal on the built-in project, a way into USE YOUR OWN PROJECT. */
export const USE_OWN_INSTEAD = "Use your own Firebase project instead.";
/** What USE YOUR OWN PROJECT is, before it opens. */
export const OWN_OFFER = "Sync through a free Firebase project of your own.";
/** The setup guide's length, beside its button. */
export const GUIDE_HINT = "The setup guide takes about 10 minutes, all on Firebase's free plan.";
/** Under SHOW QR's code. */
export const QR_HOLDS = "The QR code holds the project's config only, never a password or token.";
/** Under the email sign-in. */
export const PASSWORD_KEPT = "The password goes to Firebase once and is never stored.";
/** Under USE BUILT-IN and the paste box: switching projects signs out. */
export const SWITCH_SIGNS_OUT = "Switching projects signs DATA_HAVEN out.";

/** Which project gets the data, in plain words; null with none to send to. */
export function whereDataGoes(p: DataHavenProject): string | null {
  if (p.own) return `DATA_HAVEN sends your data to your Firebase project ${p.own.projectId} only.`;
  if (p.built_in) return "DATA_HAVEN sends your data to the built-in project, run by Fresh Brewed Design.";
  return null;
}

/** The line naming the own project in use. */
export function usingOwn(projectId: string): string {
  return `Using your project ${projectId}.`;
}

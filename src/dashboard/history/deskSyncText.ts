import type { DeskSync } from "../../ipc";

/** DESK_SYNC's one line beside its day marks: the count, said once. */
export function deskSyncText(sync: DeskSync): string {
  if (sync.desk_days === 0) {
    return sync.today_open ? "Walk today to start the desk-day count." : "No desk days recorded yet.";
  }
  if (sync.desk_days === 1) {
    return sync.walked > 0 ? "Walked on your last desk day." : "No walk on your last desk day.";
  }
  return `Walked ${sync.walked} of your last ${sync.desk_days} desk days.`;
}

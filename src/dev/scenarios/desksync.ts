// DESK_SYNC (History's card). ?desksync=open: today is a desk day not walked
// yet (left out of the count). ?desksync=new: nothing recorded yet.
// ?desksync=few: only three desk days so far. ?desksync=counted: today open,
// then three seconds after load the walk counts and today's light pulses on
// (`today_lit`, cleared by the card's `desk_sync_light_shown`).
import type { DeskSync } from "../../ipc";
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

/** Seconds after load before today counts: open History first to see it. */
const COUNT_AFTER_S = 3;

let elapsed = 0;
let counted: DeskSync | null = null;

/** The weekday before `date` (YYYY-MM-DD), as the mock's desk days skip weekends. */
function weekdayBefore(date: string): string {
  const d = new Date(`${date}T00:00:00`);
  do d.setDate(d.getDate() - 1);
  while (d.getDay() === 0 || d.getDay() === 6);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/**
 * Today leaves the window until walked, and the window reaches one desk day further back, as
 * Rust's `compute` does: still 14 days, so DESK_SYNC and WALL_CLOCK name the same count.
 */
function openToday() {
  const kept = snapshot.desk_sync.days.slice(0, -1);
  const days = kept.length > 0 ? [{ date: weekdayBefore(kept[0].date), walked: true }, ...kept] : kept;
  Object.assign(snapshot.desk_sync, { days, walked: days.filter((x) => x.walked).length, desk_days: days.length, today_open: true });
}

export const deskSync: Scenario = {
  apply() {
    const deskSyncFlag = params.get("desksync");
    if (deskSyncFlag === "open") {
      openToday();
    } else if (deskSyncFlag === "counted") {
      counted = { ...snapshot.desk_sync, today_lit: true };
      openToday();
    } else if (deskSyncFlag === "new") {
      Object.assign(snapshot.desk_sync, { days: [], walked: 0, desk_days: 0, today_open: false });
    } else if (deskSyncFlag === "few") {
      const days = snapshot.desk_sync.days.slice(-3);
      Object.assign(snapshot.desk_sync, { days, walked: days.filter((x) => x.walked).length, desk_days: days.length });
    }
  },
  commands: {
    desk_sync_light_shown: () => (snapshot.desk_sync.today_lit = false),
  },
  tick() {
    if (!counted) return false;
    elapsed += 1;
    if (elapsed < COUNT_AFTER_S) return false;
    Object.assign(snapshot.desk_sync, counted);
    counted = null;
    return true;
  },
};

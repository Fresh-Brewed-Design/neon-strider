// History's strip for a past day picked in the calendar (`desk_day_timeline`).
// ?daystrip: every past day has saved slots, 08:40 to 16:15 with two walks and a
// long sit after lunch. ?daystrip=none: no past day has saved slots.
// ?daystrip=fail: reading the slots fails. Without the flag no past day has slots.
// Pick a past day in the calendar to see it.
import type { TodayTimeline } from "../../ipc";
import { params } from "../mockState";
import { mockTimeline } from "./today";
import type { Scenario } from "./types";

const flag = params.has("daystrip") ? (params.get("daystrip") ?? "") : null;

const PAST_DAY = mockTimeline({
  stretches: [
    ["08:40", "desk"],
    ["09:30", "walked"],
    ["10:15", "desk"],
    ["11:50", "away"],
    ["12:35", "desk"],
    ["15:05", "walked"],
    ["15:45", "desk"],
  ],
  now: "16:15",
});

async function deskDayTimeline(): Promise<TodayTimeline | null> {
  // 300 ms: long enough to see the loading line.
  await new Promise((r) => setTimeout(r, 300));
  if (flag === "fail") throw "database is locked";
  return flag === "" ? PAST_DAY : null;
}

export const dayStrip: Scenario = {
  queries: { desk_day_timeline: deskDayTimeline },
};

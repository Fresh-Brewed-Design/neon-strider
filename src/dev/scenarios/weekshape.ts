// WEEK_SHAPE (History's card, `week_shape`): Monday to Friday over 8 weeks of
// desk days, Thursday the low day. ?weekshape=thin: three weeks of data with
// Monday never at the desk, so one bar is empty and the others count 1 or 2
// days. ?weekshape=new (or ?nohistory): no weekday desk days yet.
// ?weekshape=fail: reading the averages fails.
import type { WeekShape } from "../../ipc";
import { params } from "../mockState";
import type { Scenario } from "./types";

const flag = params.get("weekshape");

const shape = (days: [number, number][]): WeekShape => ({
  days: days.map(([avg_km, desk_days], i) => ({ weekday: i + 1, avg_km, desk_days })),
  desk_days: days.reduce((n, [, d]) => n + d, 0),
  weeks: 8,
});

const USUAL = shape([
  [2.4, 8],
  [1.9, 8],
  [2.8, 7],
  [1.2, 8],
  [2.1, 6],
]);
const THIN = shape([
  [0, 0],
  [3.1, 1],
  [0, 2],
  [1.4, 2],
  [2.6, 1],
]);
const NONE = shape([
  [0, 0],
  [0, 0],
  [0, 0],
  [0, 0],
  [0, 0],
]);

async function readWeekShape(): Promise<WeekShape> {
  // 200 ms: Rust reads the database for it.
  await new Promise((r) => setTimeout(r, 200));
  if (flag === "fail") throw "database is locked";
  if (flag === "new" || params.has("nohistory")) return NONE;
  return flag === "thin" ? THIN : USUAL;
}

export const weekShape: Scenario = {
  queries: { week_shape: readWeekShape },
};

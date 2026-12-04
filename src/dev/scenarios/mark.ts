// ?mark=2: MARK_STOP set to stop this walk at 2.0 km (the mock walk is at 1.72 km), so the Live
// page's MARK_STOP control shows the mark and the HUD its MARK line, on the panel and the
// running strip (`?minified`). Any km in 0.5 steps up to 60; `=reached` the mark just reached at
// 2.0 km with the walk stopping. + and − step it as Rust does.
// The steps and the sentence mirror `mark_stop.rs` in Rust; the mock never stops its belt.
import type { MarkStopSnapshot } from "../../ipc";
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

/** `mark_stop::STEP_KM`, `MIN_KM` and `MAX_KM`. */
const STEP_KM = 0.5;
const MAX_KM = 60;

const tenths = (km: number) => Math.round(km * 10) / 10;
const lowestKm = (walked: number) => tenths(Math.max(STEP_KM, (Math.floor(Math.max(0, walked) / STEP_KM) + 1) * STEP_KM));

let mark: number | null = null;
let reached = false;

const walkedKm = () => (snapshot.session.active_id === null ? 0 : Math.max(0, snapshot.session.distance_m) / 1000);

function markOf(): MarkStopSnapshot {
  const walked = walkedKm();
  const canRaise = !reached && (mark === null ? lowestKm(walked) <= MAX_KM : tenths(mark + STEP_KM) <= MAX_KM);
  if (mark === null) return { mark_km: null, walked_km: walked, left_km: 0, reached: false, can_raise: canRaise, can_lower: false, message: "" };
  const left = Math.round(Math.max(0, mark - walked) * 100) / 100;
  return {
    mark_km: mark,
    walked_km: walked,
    left_km: left,
    reached,
    can_raise: canRaise,
    can_lower: !reached,
    message: reached
      ? `MARK_STOP reached at ${mark.toFixed(1)} km. Your walk is stopping.`
      : `Your walk stops at ${mark.toFixed(1)} km, ${left.toFixed(2)} km from now.`,
  };
}

function refresh(): boolean {
  const next = markOf();
  const changed = JSON.stringify(next) !== JSON.stringify(snapshot.mark_stop);
  snapshot.mark_stop = next;
  return changed;
}

export const markStop: Scenario = {
  apply() {
    const flag = params.get("mark");
    if (flag === "reached") {
      mark = 2;
      reached = true;
      snapshot.session.distance_m = 2004;
    } else if (params.has("mark")) {
      const km = Number(flag || 2);
      if (Number.isFinite(km) && km > 0) mark = Math.min(MAX_KM, tenths(Math.round(km / STEP_KM) * STEP_KM));
    }
    refresh();
  },
  tick: refresh,
  commands: {
    mark_stop_nudge: (c) => {
      if (reached) throw new Error("Your walk is already stopping at its MARK_STOP.");
      const walked = walkedKm();
      const lowest = lowestKm(walked);
      if (c.up) {
        const next = mark === null ? lowest : tenths(Math.max(mark + STEP_KM, lowest));
        if (next > MAX_KM) throw new Error(`MARK_STOP goes up to ${MAX_KM} km.`);
        mark = next;
      } else {
        if (mark === null) throw new Error("No MARK_STOP is set.");
        const next = tenths(mark - STEP_KM);
        mark = next < lowest ? null : next;
      }
      refresh();
    },
  },
};

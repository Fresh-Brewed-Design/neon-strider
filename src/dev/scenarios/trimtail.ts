// TRIM_TAIL: an opened History walk cut at a point picked on its chart. The mock walks have a
// sample a second for their whole time, all of it moving, so Rust's plan comes down to the
// picked second: the walk keeps that many seconds and that sample's distance, with Rust's
// limits (a minute and two samples kept, a point before the end). The trim shortens the mock
// walk in place, so History, its totals and the chart read the shorter walk.
import type { TrimPlan } from "../../ipc";
import { sampleMeters, sessions } from "./history";
import type { Scenario } from "./types";

/** Rust's `trim_tail::MIN_KEEP_S`. */
const MIN_KEEP_S = 60;

function plan(args: Record<string, unknown>): TrimPlan {
  const walk = sessions.find((s) => s.id === args.id);
  if (!walk) throw "TRIM_TAIL needs a walk with saved samples.";
  const length = walk.duration_seconds;
  const k = Math.min(length - 1, Math.max(0, Math.round(((args.atMs as number) - walk.start_time) / 1000)));
  if (k >= length - 1) throw "Pick a point before your walk's end.";
  if (k < MIN_KEEP_S) throw "TRIM_TAIL keeps at least 1 minute of walking.";
  return {
    at_ms: walk.start_time + k * 1000,
    at_chart_s: k,
    keep_m: sampleMeters(walk.id, length)[k],
    keep_s: k,
    cut_s: length - k,
  };
}

async function trim(args: Record<string, unknown>): Promise<TrimPlan> {
  // 400 ms: long enough to see the line under the button.
  await new Promise((r) => setTimeout(r, 400));
  const p = plan(args);
  const walk = sessions.find((s) => s.id === args.id)!;
  const ratio = walk.distance_meters > 0 ? p.keep_m / walk.distance_meters : 1;
  Object.assign(walk, {
    end_time: p.at_ms,
    duration_seconds: p.keep_s,
    distance_meters: p.keep_m,
    raw_distance_meters: p.keep_m,
    calories: walk.calories * ratio,
    steps: walk.steps * ratio,
    climb_m: walk.climb_m * ratio,
    avg_speed: p.keep_s > 0 ? (p.keep_m / p.keep_s) * 3.6 : 0,
  });
  return p;
}

export const trimTail: Scenario = {
  queries: { trim_session_plan: plan, trim_session: trim },
};

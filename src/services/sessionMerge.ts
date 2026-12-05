import type { Session } from "./db/schema";
import { joinProgramNames } from "./programNames";
import { joinProgramRuns } from "./programRuns";

/** A run of adjacent sessions folded into one. `mergedIds` are the DB ids, oldest first. */
export type MergedSession = Session & { mergedIds: number[] };

const MINUTE_MS = 60_000;

/** The higher of two optional values; null when both are. */
function maxOf(a: number | null, b: number | null): number | null {
  if (a === null) return b;
  if (b === null) return a;
  return Math.max(a, b);
}

/**
 * An average of two joined walks (heart rate, cadence), weighted by duration.
 * A walk without one doesn't count, so joining it keeps the other's average.
 */
function mergedAvg(a: Session, b: Session, key: "avg_heart_rate" | "avg_cadence"): number | null {
  const parts = [a, b].filter((s) => s[key] !== null);
  if (parts.length === 0) return null;
  const seconds = parts.reduce((sum, s) => sum + s.duration_seconds, 0);
  if (seconds <= 0) return parts[0][key];
  return Math.round(parts.reduce((sum, s) => sum + (s[key] ?? 0) * s.duration_seconds, 0) / seconds);
}

/**
 * Fold sessions that start within `thresholdMinutes` of the previous session's
 * end into one. Rust applies the same rule when it groups walks for Strava.
 *
 * Counters are summed, averages are recomputed, and `strava_id` is kept if any
 * member has one, `backed_up` only if every member is; `program_name` and
 * `program_runs` list every member's programs, each once. Walks from different devices never
 * join (`from_device`), so each row says where it was recorded.
 * Input is not mutated. Output is oldest first.
 */
export function mergeSessions(sessions: readonly Session[], thresholdMinutes: number): MergedSession[] {
  const thresholdMs = thresholdMinutes * MINUTE_MS;
  const merged: MergedSession[] = [];

  const ordered = [...sessions].sort((a, b) => a.start_time - b.start_time);
  for (const curr of ordered) {
    const ids = curr.id === undefined ? [] : [curr.id];
    const last = merged[merged.length - 1];

    if (last && curr.start_time - last.end_time < thresholdMs && last.from_device === curr.from_device) {
      last.avg_heart_rate = mergedAvg(last, curr, "avg_heart_rate");
      last.avg_cadence = mergedAvg(last, curr, "avg_cadence");
      last.max_heart_rate = maxOf(last.max_heart_rate, curr.max_heart_rate);
      const totalSeconds = last.duration_seconds + curr.duration_seconds;
      const hours = totalSeconds / 3600;
      last.avg_incline =
        totalSeconds > 0
          ? (last.avg_incline * last.duration_seconds + curr.avg_incline * curr.duration_seconds) / totalSeconds
          : 0;
      last.end_time = curr.end_time;
      last.duration_seconds = totalSeconds;
      last.distance_meters += curr.distance_meters;
      last.raw_distance_meters += curr.raw_distance_meters;
      last.calories += curr.calories;
      last.climb_m += curr.climb_m;
      last.steps += curr.steps;
      last.raw_steps += curr.raw_steps;
      last.estimated_steps += curr.estimated_steps;
      last.neural_heat += curr.neural_heat;
      last.neural_ticks += curr.neural_ticks;
      last.strava_id = last.strava_id || curr.strava_id;
      // Backed up only when every part is.
      last.backed_up = last.backed_up && curr.backed_up;
      last.program_runs = joinProgramRuns(last, curr);
      last.program_name = joinProgramNames(last.program_name, curr.program_name);
      last.mergedIds.push(...ids);
      last.avg_speed = hours > 0 ? last.distance_meters / 1000 / hours : 0;
      last.raw_avg_speed = hours > 0 ? last.raw_distance_meters / 1000 / hours : 0;
    } else {
      merged.push({ ...curr, mergedIds: ids });
    }
  }
  return merged;
}

// History: a few weeks of fake walks and their samples (every other walk at three steady
// speeds for GEAR_SPREAD, walks past a kilometre for SECTOR_TIMES), some of them run by a
// program (one with a 40-character name, one row joining two). With ?heart=on, every
// other walk was saved with a watch linked. ?nohistory: nothing walked yet, so
// History shows its empty state (no walks, an empty week, DESK_SYNC and WALL_CLOCK).
// ?longhistory: three walks a day for 14 months, so History lists the newest
// months and offers Load older walks.
import { dayKey } from "../../format";
import type { ProgramRan } from "../../ipc";
import { programNames } from "../../services/programNames";
import { mergeSessions } from "../../services/sessionMerge";
import type { Session } from "../../services/db/schema";
import { params, snapshot } from "../mockState";
import { cadenceWalks } from "./cadence";
import type { Scenario } from "./types";

/** Mock rows always carry an id. */
type MockSession = Session & { id: number };

const heartWalks = params.get("heart") === "on";
const longHistory = params.has("longhistory");

/** A few weeks of fake walks for the History page. */
function mockSessions(): MockSession[] {
  const out: MockSession[] = [];
  const day = 24 * 3600 * 1000;
  let id = 1;
  const hours = longHistory ? [6, 10, 14] : [6];
  for (let d = longHistory ? 425 : 40; d >= 0; d -= 1) {
    if (!longHistory && d % 3 === 1) continue;
    for (const h of hours) {
      const start = Date.now() - d * day - h * 3600 * 1000;
      const dur = 900 + ((d * 437) % 2400);
      const walkId = id++;
      // The saved distance is where the walk's own samples end, so the row, the totals and SECTOR_TIMES agree.
      const dist = sampleMeters(walkId, dur)[dur - 1] ?? 0;
      out.push({
        id: walkId, start_time: start, end_time: start + dur * 1000, duration_seconds: dur,
        distance_meters: dist, raw_distance_meters: dist, calories: dist * 0.06, steps: dist * 1.4,
        raw_steps: dist * 1.5, estimated_steps: dist * 1.35, avg_speed: 3.2, raw_avg_speed: 3.6, avg_incline: 4,
        strava_id: d % 4 === 0 ? "123" : null, neural_heat: 0, neural_ticks: 0, last_hardware_time: dur,
        avg_heart_rate: heartWalks && d % 2 === 0 ? 104 + (d % 9) : null,
        // The samples' pulse tops out about 48 bpm over this walk's base (mockSamples).
        max_heart_rate: heartWalks && d % 2 === 0 ? 152 + (d % 9) : null,
        program_name: mockProgram(d),
        program_runs: mockRuns(mockProgram(d)),
        avg_cadence: cadenceWalks ? 96 + (d % 11) : null,
        // ALTITUDE_GAIN at the walk's 4 % average incline.
        climb_m: dist * 0.04,
        // ?datahaven=... marks the walks DATA_HAVEN holds.
        backed_up: false,
        // ?datahaven=pulled names the device that recorded some walks.
        from_device: null,
      });
    }
  }
  // Two days back, a short Brisk walk 5 minutes after the Workday walk, so History joins them
  // into one row that shows both programs.
  const first = out.find((s) => s.program_name === "Workday" && Date.now() - s.start_time < 3 * day);
  if (first) {
    const start = first.end_time + 5 * 60_000;
    const walkId = id++;
    const dist = sampleMeters(walkId, 600)[599] ?? 0;
    out.push({
      ...first, id: walkId, start_time: start, end_time: start + 600_000, duration_seconds: 600,
      distance_meters: dist, raw_distance_meters: dist, calories: dist * 0.06, steps: dist * 1.4,
      raw_steps: dist * 1.5, estimated_steps: dist * 1.35, climb_m: dist * 0.04,
      program_name: "Brisk", program_runs: mockRuns("Brisk"),
    });
  }
  return out.sort((a, b) => a.start_time - b.start_time);
}

/** A program the walk `d` days back ran: walks with and without one, two at once, and a 40-character name. */
function mockProgram(d: number): string | null {
  if (d === 8) return LONG_PROGRAM;
  if (d % 6 === 3) return "Brisk + VO2 max";
  if (d % 3 === 2) return "Workday";
  return null;
}

/** The mock programs' ids (`mockState`); the long name is a program deleted since, so it has none. */
const MOCK_IDS: Record<string, number> = { Workday: 2, Brisk: 5, "VO2 max": 6 };

function mockRuns(names: string | null): ProgramRan[] {
  return programNames(names).map((name) => ({ id: MOCK_IDS[name] ?? null, name }));
}

/** A program name at the 40-character limit (`SETTING_LIMITS.program_name_chars`). */
export const LONG_PROGRAM = "Lunchtime hill climb with long cooldowns";

/** The belt speed (km/h) at second `k` of walk `sessionId`; `i` counts 10 s blocks. Every other walk
 *  steps between three speeds, the rest wander on a sine. */
function speedAt(sessionId: number, k: number): number {
  const i = Math.floor(k / 10);
  const stepped = sessionId % 2 === 0;
  return stepped ? (i < 30 ? 3 : i < 75 || i >= 105 ? 3.5 : 4) : 3 + Math.sin(i / 10);
}

/** The distance (m) each of a walk's `length` samples carries: the speeds added up, one per second. */
export function sampleMeters(sessionId: number, length: number): number[] {
  let meters = 0;
  return Array.from({ length }, (_, k) => {
    const distance = meters;
    meters += speedAt(sessionId, k) / 3.6;
    return distance;
  });
}

function mockSamples(sessionId: number) {
  // Walks saved with heart rate (?heart=on) get a pulse that follows the speed and the
  // incline, so ZONE_LEDGER splits it across zones of the 190 bpm max (about 50 % at 3.0 km/h,
  // 65 % at 3.5, 80 % at 4.0 on the steeper half, dipping under 50 % on the sine walks' slow
  // stretches), with the watch dropping out for a stretch in the middle.
  const session = sessions.find((s) => s.id === sessionId);
  const avgHeart = session?.avg_heart_rate ?? null;
  const avgCadence = session?.avg_cadence ?? null;
  // One sample a second for the walk's length (20 minutes without one), as the engine saves
  // them; `i` counts 10 s blocks. Every other walk steps between three speeds (3.0, 3.5 and
  // 4.0 km/h), so GEAR_SPREAD shows a few clean segments; the rest wander on a sine, so they
  // group into 0.5 km/h bands. The distance adds up the speed, so SECTOR_TIMES shows up to
  // three kilometres that each took their own time on walks past one.
  const length = session?.duration_seconds ?? 1200;
  // From the walk's own start, so the two walks of a joined row follow each other in time.
  const start = session?.start_time ?? Date.now() - length * 1000;
  const meters = sampleMeters(sessionId, length);
  return Array.from({ length }, (_, k) => {
    const i = Math.floor(k / 10);
    const speed = speedAt(sessionId, k);
    const distance = meters[k];
    return {
      id: k, session_id: sessionId, timestamp: start + k * 1000,
      speed, raw_speed: 3.3, incline: 4 + (i > 60 ? 2 : 0),
      distance, raw_distance: distance, steps: i * 13, raw_steps: i * 14, estimated_steps: i * 12,
      heart_rate:
        avgHeart !== null && (i < 70 || i > 80)
          ? Math.round(avgHeart - 10 + (speed - 3) * 45 + (i > 60 ? 8 : 0) + 5 * Math.sin(i / 4))
          : null,
      // Cadence (?cadence) wanders on its own beat and drops out for a short stretch.
      cadence: avgCadence !== null && (i < 30 || i > 35) ? Math.round(avgCadence + 7 * Math.cos(i / 7)) : null,
    };
  });
}

const noHistory = params.has("nohistory");

export const sessions: MockSession[] = noHistory ? [] : mockSessions();

/** Rust's merge threshold default; the preview never changes it. */
const MERGE_MINUTES = 10;

/** Newest first, like Rust's range reads (without the reach back for a cut walk). */
function between(from: number, before: number | null): Session[] {
  return sessions.filter((s) => s.start_time >= from && (before === null || s.start_time < before)).reverse();
}

function stats(from: number | null, to: number | null, calendarFrom: number) {
  const walks = mergeSessions(sessions, MERGE_MINUTES);
  const inRange = walks.filter((w) => (from === null || w.start_time >= from) && (to === null || w.start_time < to));
  const byDay = new Map<string, number>();
  for (const w of walks.filter((w) => w.start_time >= calendarFrom)) {
    byDay.set(dayKey(w.start_time), (byDay.get(dayKey(w.start_time)) ?? 0) + w.distance_meters);
  }
  return {
    totals: {
      meters: inRange.reduce((t, w) => t + w.distance_meters, 0),
      seconds: inRange.reduce((t, w) => t + w.duration_seconds, 0),
      kcal: inRange.reduce((t, w) => t + w.calories, 0),
      climb_m: inRange.reduce((t, w) => t + w.climb_m, 0),
      sessions: inRange.length,
    },
    meters_by_day: [...byDay].map(([d, meters]) => ({ day: d, meters })),
    oldest_start_ms: sessions[0]?.start_time ?? null,
  };
}

function older(before: number) {
  const newest = between(-Infinity, before)[0];
  if (!newest) return { sessions: [], from_ms: null };
  const at = new Date(newest.start_time);
  const from = new Date(at.getFullYear(), at.getMonth() - 2, 1).getTime();
  return { sessions: between(from, before), from_ms: from };
}
export const lastId = sessions[sessions.length - 1]?.id ?? 0;

const EMPTY_WEEK = { distance_km: 0, duration_s: 0, active_days: 0, desk_days: 0, sessions: 0, calories: 0, longest_day_km: 0 };

export const history: Scenario = {
  apply() {
    if (!noHistory) return;
    Object.assign(snapshot.weekly, {
      this_week: EMPTY_WEEK, last_week: EMPTY_WEEK, week_before: EMPTY_WEEK,
      distance_change: { pct: null, is_new: false },
    });
    Object.assign(snapshot.desk_sync, { days: [], walked: 0, desk_days: 0, today_open: false });
    Object.assign(snapshot.wall_clock, { hours: Array<number>(24).fill(0), desk_days: 0 });
  },
  queries: {
    export_sessions_csv: () => "C:/Users/you/Downloads/neon-strider-sessions-preview.csv",
    history_sessions: (args) => between(args.fromMs as number, (args.beforeMs as number | null) ?? null),
    history_older: (args) => older(args.beforeMs as number),
    history_stats: (args) =>
      stats((args.fromMs as number | null) ?? null, (args.toMs as number | null) ?? null, args.calendarFromMs as number),
    get_samples: (args) => mockSamples(args.sessionId as number),
  },
};

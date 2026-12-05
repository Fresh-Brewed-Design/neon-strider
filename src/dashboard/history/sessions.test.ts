import { describe, expect, it } from "vitest";
import type { MergedSession } from "../../services/sessionMerge";
import { groupByDay, monthStart, programsIn, rangeBounds, totalsOf, visibleSessions, withProgram } from "./sessions";

const NOW = new Date(2026, 10, 14, 12, 0);

function walk(id: number, daysAgo: number, hour: number, meters: number): MergedSession {
  const start = new Date(2026, 10, 14 - daysAgo, hour).getTime();
  return {
    id,
    mergedIds: [id],
    start_time: start,
    end_time: start + 600_000,
    duration_seconds: 600,
    distance_meters: meters,
    raw_distance_meters: meters,
    calories: 40,
    steps: 0,
    raw_steps: 0,
    estimated_steps: 0,
    avg_speed: 3,
    raw_avg_speed: 3,
    avg_incline: 0,
    strava_id: null,
    neural_heat: 0,
    neural_ticks: 0,
    last_hardware_time: 0,
    avg_heart_rate: null,
    max_heart_rate: null,
    program_name: null,
    program_runs: [],
    avg_cadence: null,
    climb_m: 0,
    backed_up: false, from_device: null,
  };
}

// Newest first, as the page holds them.
const SESSIONS = [walk(4, 0, 9, 1000), walk(3, 0, 7, 500), walk(2, 6, 8, 2000), walk(1, 7, 8, 3000)];

describe("visibleSessions", () => {
  it("counts today as the first of the range's days", () => {
    expect(visibleSessions(SESSIONS, "7d", null, NOW).map((s) => s.id)).toEqual([4, 3, 2]);
  });

  it("shows everything for All, and only the picked day when there is one", () => {
    expect(visibleSessions(SESSIONS, "all", null, NOW)).toHaveLength(4);
    expect(visibleSessions(SESSIONS, "all", "2026-11-14", NOW).map((s) => s.id)).toEqual([4, 3]);
  });
});

describe("rangeBounds and monthStart", () => {
  it("spans one local day for a picked day", () => {
    expect(rangeBounds("7d", "2026-11-14", NOW)).toEqual({
      from: new Date(2026, 10, 14).getTime(),
      to: new Date(2026, 10, 15).getTime(),
    });
  });

  it("starts a range at midnight and leaves All open", () => {
    expect(rangeBounds("7d", null, NOW)).toEqual({ from: new Date(2026, 10, 8).getTime(), to: null });
    expect(rangeBounds("all", null, NOW)).toEqual({ from: null, to: null });
  });

  it("finds the first of a month, across a year end", () => {
    expect(monthStart(new Date(2026, 0, 20), 2)).toBe(new Date(2025, 10, 1).getTime());
  });
});

describe("groupByDay", () => {
  it("groups consecutive sessions of a day under one heading", () => {
    const groups = groupByDay(SESSIONS);
    expect(groups.map((g) => g.items.map((s) => s.id))).toEqual([[4, 3], [2], [1]]);
  });
});

describe("program filter", () => {
  // Workday is id 2 and Brisk id 5; "Old name" is a program deleted since, so its walk kept only
  // the name. Walk 1 ran Workday (id 2) under its old name, before it was renamed.
  const ran = (s: MergedSession, runs: { id: number | null; name: string }[]): MergedSession => ({
    ...s,
    program_name: runs.map((r) => r.name).join(" + ") || null,
    program_runs: runs,
  });
  const PROGRAMS = [
    { id: 2, name: "Workday" },
    { id: 5, name: "Brisk" },
    { id: 9, name: "Brisk" },
  ];
  const WALKS = [
    ran(walk(4, 0, 9, 1000), [{ id: 2, name: "Workday" }, { id: 5, name: "Brisk" }]),
    ran(walk(3, 0, 7, 500), []),
    ran(walk(2, 6, 8, 2000), [{ id: 9, name: "Brisk" }]),
    ran(walk(1, 7, 8, 3000), [{ id: 2, name: "Work day" }, { id: null, name: "Old name" }]),
  ];

  it("offers each program the walks ran once by id, named as it is now, in name order", () => {
    expect(programsIn(WALKS, PROGRAMS)).toEqual([
      { key: "id:5", label: "Brisk" },
      { key: "id:9", label: "Brisk" },
      { key: "name:Old name", label: "Old name" },
      { key: "id:2", label: "Workday" },
    ]);
    expect(programsIn([walk(9, 0, 9, 100)], PROGRAMS)).toEqual([]);
  });

  it("keeps the walks that ran the program, through a rename, and every walk with none chosen", () => {
    expect(withProgram(WALKS, "id:2").map((s) => s.id)).toEqual([4, 1]);
    expect(withProgram(WALKS, "id:5").map((s) => s.id)).toEqual([4]);
    expect(withProgram(WALKS, "id:9").map((s) => s.id)).toEqual([2]);
    expect(withProgram(WALKS, "name:Old name").map((s) => s.id)).toEqual([1]);
    expect(withProgram(WALKS, null)).toHaveLength(4);
  });

  it("combines with the day and time frame filters", () => {
    expect(withProgram(visibleSessions(WALKS, "7d", null, NOW), "id:2").map((s) => s.id)).toEqual([4]);
    expect(withProgram(visibleSessions(WALKS, "all", "2026-11-14", NOW), "id:2").map((s) => s.id)).toEqual([4]);
    expect(withProgram(visibleSessions(WALKS, "7d", null, NOW), "name:Old name")).toEqual([]);
  });

  it("totals the walks given", () => {
    const climbed = { ...WALKS[0], climb_m: 12 };
    expect(totalsOf([climbed, WALKS[2]])).toEqual({ meters: 3000, seconds: 1200, kcal: 80, sessions: 2, climb_m: 12 });
    expect(totalsOf([])).toEqual({ meters: 0, seconds: 0, kcal: 0, sessions: 0, climb_m: 0 });
  });
});

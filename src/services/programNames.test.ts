import { describe, expect, it } from "vitest";
import { joinProgramNames, programNames } from "./programNames";
import { mergeSessions } from "./sessionMerge";
import type { Session } from "./db/schema";

describe("programNames", () => {
  it("lists each program a walk ran once, in run order, as saved", () => {
    expect(programNames("Workday")).toEqual(["Workday"]);
    expect(programNames("Brisk + VO2 max")).toEqual(["Brisk", "VO2 max"]);
    expect(programNames("Brisk + VO2 max + Brisk")).toEqual(["Brisk", "VO2 max"]);
  });

  it("gives none for a walk with no program or a blank name", () => {
    expect(programNames(null)).toEqual([]);
    expect(programNames(undefined)).toEqual([]);
    expect(programNames("")).toEqual([]);
    expect(programNames(" + ")).toEqual([]);
  });
});

describe("joinProgramNames", () => {
  it("keeps every distinct name of both walks, first walk first", () => {
    expect(joinProgramNames("Workday", "Brisk")).toBe("Workday + Brisk");
    expect(joinProgramNames("Brisk + VO2 max", "VO2 max + Workday")).toBe("Brisk + VO2 max + Workday");
    expect(joinProgramNames(null, "Brisk")).toBe("Brisk");
    expect(joinProgramNames("Brisk", null)).toBe("Brisk");
    expect(joinProgramNames(null, null)).toBeNull();
  });
});

describe("mergeSessions and programs", () => {
  const MIN = 60_000;
  const walk = (id: number, startMin: number, program_name: string | null): Session => ({
    id, start_time: startMin * MIN, end_time: (startMin + 10) * MIN, duration_seconds: 600,
    distance_meters: 1000, raw_distance_meters: 1000, calories: 40, steps: 0, raw_steps: 0, estimated_steps: 0,
    avg_speed: 6, raw_avg_speed: 6, avg_incline: 0, strava_id: null, neural_heat: 0, neural_ticks: 0,
    last_hardware_time: 0, avg_heart_rate: null, max_heart_rate: null, program_name, program_runs: [], avg_cadence: null, climb_m: 0, backed_up: false, from_device: null,
  });

  it("gives a joined row every program its walks ran, each once", () => {
    const [m] = mergeSessions([walk(1, 0, "Workday"), walk(2, 12, null), walk(3, 24, "Brisk + Workday")], 10);
    expect(m.mergedIds).toEqual([1, 2, 3]);
    expect(m.program_name).toBe("Workday + Brisk");
  });

  it("leaves a joined row of walks without programs with none", () => {
    const [m] = mergeSessions([walk(1, 0, null), walk(2, 12, null)], 10);
    expect(m.program_name).toBeNull();
  });
});

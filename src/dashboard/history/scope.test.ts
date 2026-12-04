import { describe, expect, it } from "vitest";
import type { Sample } from "../../services/db/schema";
import { centredLabelsFit, readingRuns, runAxis, scopePoints } from "./scope";

function sample(timestamp: number, heart_rate: number | null, cadence: number | null = null): Sample {
  return {
    session_id: 1,
    timestamp,
    speed: 3,
    raw_speed: 3,
    incline: 2,
    distance: 0,
    raw_distance: 0,
    steps: 0,
    raw_steps: 0,
    estimated_steps: 0,
    heart_rate,
    cadence,
  };
}

describe("scopePoints", () => {
  it("keeps one point per second, oldest first, with its heart rate", () => {
    const points = scopePoints([sample(3000, 120), sample(1000, 100), sample(2000, null), sample(1000, 101)]);
    expect(points.map((p) => [p.timestamp, p.heartRate])).toEqual([
      [1000, 101],
      [2000, null],
      [3000, 120],
    ]);
  });

  it("treats a zero reading as no reading", () => {
    expect(scopePoints([sample(1000, 0)])[0].heartRate).toBeNull();
  });

  it("keeps the cadence of each second, with 0 as no reading", () => {
    const points = scopePoints([sample(1000, null, 104), sample(2000, null, 0), sample(3000, null, null)]);
    expect(points.map((p) => p.cadence)).toEqual([104, null, null]);
  });
});

describe("readingRuns", () => {
  it("splits heart rate at a second without a reading instead of joining across it", () => {
    const runs = readingRuns(scopePoints([
      sample(1000, 100), sample(2000, 102), sample(3000, null), sample(4000, null),
      sample(5000, 110), sample(6000, null), sample(7000, 115),
    ]), "heartRate");
    expect(runs.map((r) => r.map((p) => p.value))).toEqual([[100, 102], [110], [115]]);
  });

  it("splits cadence at a second with no steps or a 0", () => {
    const runs = readingRuns(scopePoints([
      sample(1000, null, 100), sample(2000, null, 102), sample(3000, null, 0),
      sample(4000, null, 98), sample(5000, null, null), sample(6000, null, 105), sample(7000, null, 106),
    ]), "cadence");
    expect(runs.map((r) => r.map((p) => p.value))).toEqual([[100, 102], [98], [105, 106]]);
  });

  it("keeps heart rate and cadence apart", () => {
    const points = scopePoints([sample(1000, 120, null), sample(2000, null, 100)]);
    expect(readingRuns(points, "heartRate").map((r) => r.map((p) => p.timestamp))).toEqual([[1000]]);
    expect(readingRuns(points, "cadence").map((r) => r.map((p) => p.timestamp))).toEqual([[2000]]);
  });

  it("is empty for a walk without heart rate", () => {
    const runs = readingRuns(scopePoints([sample(1000, null), sample(2000, null)]), "heartRate");
    expect(runs).toEqual([]);
    expect(runAxis(runs)).toBeNull();
  });

  it("draws no cadence line or axis for a walk without cadence", () => {
    const points = scopePoints([sample(1000, 110, null), sample(2000, 112, 0), sample(3000, null, null)]);
    const runs = readingRuns(points, "cadence");
    expect(runs).toEqual([]);
    expect(runAxis(runs)).toBeNull();
    // The heart rate line is the same as before cadence was drawn.
    expect(readingRuns(points, "heartRate").map((r) => r.map((p) => p.value))).toEqual([[110, 112]]);
  });
});

describe("centredLabelsFit", () => {
  // Courier New at 11 px: "4.4 km/h" 53 px, "6.6% tilt" 59 px, "120 BPM" and "110 spm" 46 px each.
  it("fits the BPM and spm pair between the corner labels on a dashboard-wide chart", () => {
    expect(centredLabelsFit(534, 55, 61, [46, 46], 8)).toBe(true);
  });

  it("does not fit the pair on a chart narrowed by a large text size", () => {
    expect(centredLabelsFit(220, 55, 61, [46, 46], 8)).toBe(false);
  });

  it("still fits one centred label on the narrow chart", () => {
    expect(centredLabelsFit(220, 55, 61, [46], 8)).toBe(true);
  });
});

describe("runAxis", () => {
  it("rounds out to tens with some room above and below", () => {
    expect(runAxis([[{ timestamp: 0, value: 98 }, { timestamp: 1, value: 131 }]])).toEqual({ min: 90, max: 140 });
  });

  it("stays at least 20 tall for a steady reading", () => {
    expect(runAxis([[{ timestamp: 0, value: 110 }, { timestamp: 1, value: 110 }]])).toEqual({ min: 100, max: 120 });
  });

  it("puts a cadence of 96 to 112 spm on 90 to 120", () => {
    expect(runAxis([[{ timestamp: 0, value: 96 }], [{ timestamp: 5, value: 112 }]])).toEqual({ min: 90, max: 120 });
  });
});

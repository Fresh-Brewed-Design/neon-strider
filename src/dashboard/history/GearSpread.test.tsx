import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { GearSpread } from "./GearSpread";
import { MAX_ENTRIES, gearLabel, gearSpread, type SpeedPoint } from "./gearShares";

/** One sample a second from `start` s, each `[speed, seconds]` run in turn. */
function walk(runs: [number, number][], start = 0): SpeedPoint[] {
  const out: SpeedPoint[] = [];
  let t = start;
  for (const [speedKmh, seconds] of runs) {
    for (let i = 0; i < seconds; i++) out.push({ timestamp: (t + i) * 1000, speedKmh });
    t += seconds;
  }
  return out;
}

describe("gearSpread", () => {
  it("sums seconds per speed, slowest first", () => {
    const shares = gearSpread(walk([[4, 600], [3.5, 1200], [4, 300]]));
    expect(shares).toEqual([
      { kmh: 3.5, seconds: 1200, speeds: 1, toKmh: null },
      { kmh: 4, seconds: 900, speeds: 1, toKmh: null },
    ]);
  });

  it("counts moving seconds only", () => {
    const shares = gearSpread(walk([[0, 60], [3, 120], [0, 300], [3, 60], [0.04, 30]]));
    expect(shares).toEqual([{ kmh: 3, seconds: 180, speeds: 1, toKmh: null }]);
  });

  it("groups by the speed rounded to 0.1 km/h", () => {
    const shares = gearSpread(walk([[3.46, 10], [3.54, 10], [3.449, 10]]));
    expect(shares).toEqual([
      { kmh: 3.4, seconds: 10, speeds: 1, toKmh: null },
      { kmh: 3.5, seconds: 20, speeds: 1, toKmh: null },
    ]);
  });

  it("caps a long gap between samples", () => {
    const shares = gearSpread([...walk([[3, 10]]), ...walk([[3, 10]], 1000)]);
    // Nine 1 s steps, the gap counted as 5 s, then ten more (the last stands for 1 s).
    expect(shares).toEqual([{ kmh: 3, seconds: 24, speeds: 1, toKmh: null }]);
  });

  it("groups a wandering walk into 0.5 km/h bands", () => {
    const runs: [number, number][] = [[3, 100], [3.2, 100], [3.4, 100], [3.5, 100], [3.7, 100], [3.9, 100], [4.2, 100], [4.4, 100]];
    const shares = gearSpread(walk(runs));
    expect(shares).toEqual([
      { kmh: 3, toKmh: 3.4, seconds: 300, speeds: 3 },
      { kmh: 3.5, toKmh: 3.9, seconds: 300, speeds: 3 },
      { kmh: 4, toKmh: 4.4, seconds: 200, speeds: 2 },
    ]);
    expect(shares.every((s) => s.kmh !== null)).toBe(true);
  });

  it("labels a band with its bottom and top", () => {
    expect(gearLabel({ kmh: 3.5, toKmh: 3.9, seconds: 12 * 60, speeds: 4 })).toBe("3.5 to 3.9 km/h 12m");
  });

  it("folds the shortest bands into one entry past the legend's limit", () => {
    const runs: [number, number][] = [[2, 600], [2.5, 500], [3, 400], [3.5, 300], [4, 20], [4.5, 10]];
    const shares = gearSpread(walk(runs));
    expect(shares).toHaveLength(MAX_ENTRIES);
    expect(shares.map((s) => s.kmh)).toEqual([2, 2.5, 3, 3.5, null]);
    expect(shares[MAX_ENTRIES - 1]).toEqual({ kmh: null, toKmh: null, seconds: 30, speeds: 2 });
  });

  it("keeps every speed while they fit", () => {
    const runs: [number, number][] = [[3, 60], [3.1, 60], [3.2, 60], [3.3, 60], [3.4, 60]];
    expect(gearSpread(walk(runs)).map((s) => s.kmh)).toEqual([3, 3.1, 3.2, 3.3, 3.4]);
  });

  it("is empty with no moving sample", () => {
    expect(gearSpread([])).toEqual([]);
    expect(gearSpread(walk([[0, 120]]))).toEqual([]);
  });

  it("labels a speed and the folded rest", () => {
    expect(gearLabel({ kmh: 3.5, seconds: 42 * 60, speeds: 1, toKmh: null })).toBe("3.5 km/h 42m");
    expect(gearLabel({ kmh: null, toKmh: null, seconds: 3900, speeds: 3 })).toBe("other speeds 1h 05m");
  });
});

describe("GearSpread", () => {
  it("shows the bar and a legend entry per speed", () => {
    render(<GearSpread points={walk([[3.5, 42 * 60], [4, 18 * 60]])} />);
    expect(screen.getByText("GEAR_SPREAD")).toBeTruthy();
    expect(screen.getByText("time at each belt speed")).toBeTruthy();
    expect(screen.getByText("3.5 km/h 42m")).toBeTruthy();
    expect(screen.getByText("4.0 km/h 18m")).toBeTruthy();
    expect(screen.getByRole("img").getAttribute("aria-label")).toBe("3.5 km/h 42m, 4.0 km/h 18m");
  });

  it("shows one full bar for one speed", () => {
    render(<GearSpread points={walk([[4, 3600]])} />);
    expect(screen.getByText("4.0 km/h 1h 00m")).toBeTruthy();
    expect(screen.getByRole("img").children).toHaveLength(1);
  });

  it("shows nothing without moving samples", () => {
    const { container } = render(<GearSpread points={walk([[0, 60]])} />);
    expect(container.innerHTML).toBe("");
  });
});

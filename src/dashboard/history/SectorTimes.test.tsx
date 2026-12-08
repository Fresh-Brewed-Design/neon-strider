import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { SectorTimes } from "./SectorTimes";
import { sectorClock, sectorName, sectorSpeed, sectorTimes, type DistancePoint } from "./sectorShares";

/**
 * One sample a second from `start` s, each `[speed, seconds]` run in turn, the distance summed
 * from the speed as the engine does (from `from` metres).
 */
function walk(runs: [number, number][], start = 0, from = 0): DistancePoint[] {
  const out: DistancePoint[] = [];
  let t = start;
  let d = from;
  for (const [speedKmh, seconds] of runs) {
    for (let i = 0; i < seconds; i++) {
      out.push({ timestamp: (t + i) * 1000, speedKmh, distanceM: d });
      d += speedKmh / 3.6;
    }
    t += seconds;
  }
  return out;
}

const total = (points: DistancePoint[]) => sectorTimes(points).reduce((t, s) => t + s.seconds, 0);

describe("sectorTimes", () => {
  it("gives each whole kilometre its moving time, then the part-kilometre", () => {
    // 3.6 km/h is 1 m a second: 2430 samples walk 2429 m.
    const sectors = sectorTimes(walk([[3.6, 2430]]));
    expect(sectors.map((s) => [s.index, Math.round(s.meters), Math.round(s.seconds), s.whole])).toEqual([
      [1, 1000, 1000, true],
      [2, 1000, 1000, true],
      // The last sample stands for 1 s with no metres after it, as GEAR_SPREAD counts it.
      [3, 429, 430, false],
    ]);
  });

  it("splits the seconds between two samples at a kilometre by distance", () => {
    // 7.2 km/h is 2 m a second: the kilometre ends halfway through the gap from sample 500.
    const points: DistancePoint[] = [
      { timestamp: 0, speedKmh: 7.2, distanceM: 0 },
      { timestamp: 499_000, speedKmh: 7.2, distanceM: 999 },
      { timestamp: 500_000, speedKmh: 7.2, distanceM: 1001 },
      { timestamp: 501_000, speedKmh: 0, distanceM: 1003 },
    ];
    const sectors = sectorTimes(points);
    // The first gap is 499 s capped to 5 s (an update or lost link), then 0.5 s of the next.
    expect(sectors[0]).toMatchObject({ index: 1, meters: 1000, whole: true });
    expect(sectors[0].seconds).toBeCloseTo(5.5);
  });

  it("leaves stopped time out", () => {
    // The belt-still samples carry the distance so far, so they add no metres and no seconds.
    const sectors = sectorTimes(walk([[3.6, 600], [0, 300], [3.6, 600]]));
    expect(Math.round(sectors[0].seconds)).toBe(1000);
  });

  it("adds the moving time GEAR_SPREAD counts, the short tail aside", () => {
    const points = walk([[3, 900], [4.5, 900], [3.6, 120]]);
    // 750 + 1125 + 120 m: 1994 m by the last sample, so the 994 m part keeps its row and nothing is left off.
    expect(total(points)).toBeCloseTo(1920);
  });

  it("carries on across the joined sessions of one row", () => {
    // Two saved sessions, each counting distance from 0: 700 m, then 700 m more.
    const points = [...walk([[3.6, 701]]), ...walk([[3.6, 701]], 1000)];
    const sectors = sectorTimes(points);
    expect(sectors.map((s) => Math.round(s.meters))).toEqual([1000, 400]);
    expect(sectors.reduce((t, s) => t + s.meters, 0)).toBeCloseTo(1400);
  });

  it("leaves off a part-kilometre under 10 m", () => {
    const sectors = sectorTimes(walk([[3.6, 1006]]));
    expect(sectors).toHaveLength(1);
    expect(sectors[0].whole).toBe(true);
  });

  it("is empty under a whole kilometre", () => {
    expect(sectorTimes([])).toEqual([]);
    expect(sectorTimes(walk([[3.6, 1000]]))).toEqual([]);
  });

  it("names, times and paces a sector", () => {
    expect(sectorName({ index: 3, meters: 1000, seconds: 600, whole: true })).toBe("KM 3");
    expect(sectorName({ index: 4, meters: 438, seconds: 300, whole: false })).toBe("0.43 km");
    expect(sectorName({ index: 4, meters: 999.9, seconds: 300, whole: false })).toBe("0.99 km");
    expect(sectorClock(725)).toBe("12:05");
    expect(sectorClock(59.6)).toBe("1:00");
    expect(sectorClock(3725)).toBe("1:02:05");
    expect(sectorSpeed({ index: 1, meters: 1000, seconds: 720, whole: true })).toBe("5.0 km/h");
    expect(sectorSpeed({ index: 1, meters: 1000, seconds: 0, whole: true })).toBeNull();
  });
});

describe("SectorTimes", () => {
  it("shows a row per kilometre and the part-kilometre", () => {
    render(<SectorTimes points={walk([[3.6, 2430]])} />);
    expect(screen.getByText("SECTOR_TIMES")).toBeTruthy();
    expect(screen.getByText("time for each kilometre")).toBeTruthy();
    const rows = screen.getAllByRole("listitem").map((li) => li.textContent);
    expect(rows).toEqual(["KM 116:403.6 km/h", "KM 216:403.6 km/h", "0.42 km7:103.6 km/h"]);
  });

  it("wraps a long walk's rows in one list", () => {
    render(<SectorTimes points={walk([[7.2, 6100]])} />);
    expect(screen.getAllByRole("listitem")).toHaveLength(13);
    expect(screen.getByRole("list").className).toContain("flex-wrap");
  });

  it("shows nothing under a kilometre", () => {
    const { container } = render(<SectorTimes points={walk([[3.6, 900]])} />);
    expect(container.innerHTML).toBe("");
  });
});

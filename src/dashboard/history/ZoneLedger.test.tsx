import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ZoneLedger } from "./ZoneLedger";
import { MIN_READING_S, zoneBpm, zoneLabel, zoneLedger, zoneName, type HeartPoint } from "./zoneShares";

/** One sample a second from `start` s, each `[bpm, seconds, speed]` run in turn (3.5 km/h unless given). */
function walk(runs: [number | null, number, number?][], start = 0): HeartPoint[] {
  const out: HeartPoint[] = [];
  let t = start;
  for (const [heartRate, seconds, speedKmh = 3.5] of runs) {
    for (let i = 0; i < seconds; i++) out.push({ timestamp: (t + i) * 1000, speedKmh, heartRate });
    t += seconds;
  }
  return out;
}

const MAX = 200;

describe("zoneLedger", () => {
  it("sums seconds per zone of the max, lowest first", () => {
    // 200 bpm max: 125 is 62.5 %, 150 is 75 %, 110 is 55 %.
    const shares = zoneLedger(walk([[150, 300], [125, 600], [110, 120], [150, 60]]), MAX);
    expect(shares).toEqual([
      { zone: 0, seconds: 120 },
      { zone: 1, seconds: 600 },
      { zone: 2, seconds: 360 },
    ]);
  });

  it("puts a zone's floor in that zone", () => {
    // 190 bpm max: 133 is 70 % on the dot, 132 just under it.
    const shares = zoneLedger(walk([[133, 60], [132, 60]]), 190);
    expect(shares).toEqual([
      { zone: 1, seconds: 60 },
      { zone: 2, seconds: 60 },
    ]);
  });

  it("keeps readings under 50 % apart and the top zone open", () => {
    const shares = zoneLedger(walk([[80, 60], [195, 60], [230, 60]]), MAX);
    expect(shares).toEqual([
      { zone: -1, seconds: 60 },
      { zone: 4, seconds: 120 },
    ]);
  });

  it("counts moving seconds with a reading only", () => {
    const shares = zoneLedger(walk([[120, 60, 0], [120, 120], [null, 300], [120, 60, 0.04], [0, 30]]), MAX);
    expect(shares).toEqual([{ zone: 1, seconds: 120 }]);
  });

  it("caps a long gap between samples", () => {
    const shares = zoneLedger([...walk([[120, 40]]), ...walk([[120, 40]], 1000)], MAX);
    // 39 one-second steps, the gap counted as 5 s, then 40 more (the last stands for 1 s).
    expect(shares).toEqual([{ zone: 1, seconds: 84 }]);
  });

  it("is empty under a minute of readings", () => {
    expect(zoneLedger(walk([[120, MIN_READING_S - 1], [null, 600]]), MAX)).toEqual([]);
    expect(zoneLedger(walk([[120, MIN_READING_S]]), MAX)).toEqual([{ zone: 1, seconds: MIN_READING_S }]);
  });

  it("is empty without heart rate", () => {
    expect(zoneLedger([], MAX)).toEqual([]);
    expect(zoneLedger(walk([[null, 1200]]), MAX)).toEqual([]);
  });

  it("is empty without a usable max heart rate", () => {
    const points = walk([[120, 600]]);
    expect(zoneLedger(points, null)).toEqual([]);
    expect(zoneLedger(points, 0)).toEqual([]);
    expect(zoneLedger(points, Number.NaN)).toEqual([]);
  });

  it("names each zone and its bpm", () => {
    expect(zoneName(-1)).toBe("under 50 %");
    expect(zoneName(1)).toBe("60 to 70 %");
    expect(zoneName(4)).toBe("90 % and up");
    expect(zoneLabel({ zone: 2, seconds: 12 * 60 })).toBe("70 to 80 % 12m");
    expect(zoneBpm(1, 190)).toBe("114 to 133 bpm");
    expect(zoneBpm(-1, 190)).toBe("under 95 bpm");
    expect(zoneBpm(4, 190)).toBe("171 bpm and up");
  });
});

describe("ZoneLedger", () => {
  it("shows the bar and a legend entry per zone", () => {
    render(<ZoneLedger points={walk([[125, 42 * 60], [150, 18 * 60]])} maxBpm={MAX} />);
    expect(screen.getByText("ZONE_LEDGER")).toBeTruthy();
    expect(screen.getByText("time in each zone of max heart rate")).toBeTruthy();
    expect(screen.getByText("60 to 70 % 42m")).toBeTruthy();
    expect(screen.getByText("70 to 80 % 18m")).toBeTruthy();
    expect(screen.getByRole("img").getAttribute("aria-label")).toBe("60 to 70 % 42m, 70 to 80 % 18m");
  });

  it("shows one full bar for one zone", () => {
    render(<ZoneLedger points={walk([[150, 3600]])} maxBpm={MAX} />);
    expect(screen.getByText("70 to 80 % 1h 00m")).toBeTruthy();
    expect(screen.getByRole("img").children).toHaveLength(1);
  });

  it("shows nothing without heart rate", () => {
    const { container } = render(<ZoneLedger points={walk([[null, 600]])} maxBpm={MAX} />);
    expect(container.innerHTML).toBe("");
  });

  it("shows nothing without a max heart rate", () => {
    const { container } = render(<ZoneLedger points={walk([[120, 600]])} maxBpm={null} />);
    expect(container.innerHTML).toBe("");
  });
});

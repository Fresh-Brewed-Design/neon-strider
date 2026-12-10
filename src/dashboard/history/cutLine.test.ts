import { describe, expect, it } from "vitest";
import { cutPercent, cutReadout, indexAtX, nearestIndex, pointReadout, stepIndex, type CutPoint } from "./cutLine";

const T0 = 1_800_000_000_000;

/** One point a second for `n` seconds at 3.6 km/h (a metre a second). */
const walk = (n: number): CutPoint[] => Array.from({ length: n }, (_, i) => ({ timestamp: T0 + i * 1000, distanceM: i }));

describe("TRIM_TAIL's cut line", () => {
  it("snaps to the nearest point, the earlier one on a tie", () => {
    const pts = walk(10);
    expect(nearestIndex(pts, T0 + 4_400)).toBe(4);
    expect(nearestIndex(pts, T0 + 4_500)).toBe(4);
    expect(nearestIndex(pts, T0 + 4_600)).toBe(5);
    expect(nearestIndex(pts, T0 - 9_000)).toBe(0);
    expect(nearestIndex(pts, T0 + 99_000)).toBe(9);
  });

  it("follows the pointer across the chart", () => {
    const pts = walk(101);
    expect(indexAtX(pts, 0, 500)).toBe(0);
    expect(indexAtX(pts, 250, 500)).toBe(50);
    expect(indexAtX(pts, 900, 500)).toBe(100);
    expect(cutPercent(pts, 25)).toBe(25);
  });

  it("reads the cut time on the chart's clock and the km kept", () => {
    expect(cutReadout(2530, 2810)).toBe("Cut at 42:10, keeps 2.81 km.");
    expect(pointReadout(walk(3700), 3690)).toBe("Cut at 1:01:30, keeps 3.69 km.");
  });

  it("moves 10 s an arrow press and a minute a page", () => {
    const pts = walk(600);
    expect(stepIndex(pts, 300, "ArrowLeft", false)).toBe(290);
    expect(stepIndex(pts, 300, "ArrowRight", false)).toBe(310);
    expect(stepIndex(pts, 300, "ArrowRight", true)).toBe(360);
    expect(stepIndex(pts, 300, "PageDown", false)).toBe(240);
    expect(stepIndex(pts, 300, "Home", false)).toBe(0);
    expect(stepIndex(pts, 300, "End", false)).toBe(599);
    expect(stepIndex(pts, 599, "ArrowRight", false)).toBe(599);
    expect(stepIndex(pts, 300, "a", false)).toBeNull();
  });

  it("still moves across a gap longer than the step", () => {
    const pts: CutPoint[] = [0, 1, 120, 121].map((s) => ({ timestamp: T0 + s * 1000, distanceM: s }));
    expect(stepIndex(pts, 1, "ArrowRight", false)).toBe(2);
    expect(stepIndex(pts, 2, "ArrowLeft", false)).toBe(1);
  });
});

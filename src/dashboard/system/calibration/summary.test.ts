import { describe, expect, it } from "vitest";
import type { CalibrationPoint } from "../../../store/types";
import { summaryParts } from "./summary";

const point = (speed: number): CalibrationPoint => ({ speed, stride_length_cm: 68, distance_scale: 0.9, runs: 1, stride_runs: 0 });

describe("calibration summary", () => {
  it("counts points and gives the speed range", () => {
    expect(summaryParts([point(2), point(5)])).toEqual(["2 points", "2.0 to 5.0 km/h"]);
    expect(summaryParts([point(3)])).toEqual(["1 point", "3.0 km/h"]);
  });

  it("counts the strides DECK_GAIT learned", () => {
    const learned = { ...point(1), stride_only: true, learned_walks: 2 };
    expect(summaryParts([learned, point(3)])).toEqual(["2 points", "1.0 to 3.0 km/h", "1 stride learned"]);
    expect(summaryParts([learned, { ...point(3), learned_walks: 2 }])[2]).toBe("2 strides learned");
  });
});

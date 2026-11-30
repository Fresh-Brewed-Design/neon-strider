import { describe, expect, it } from "vitest";
import type { CalibrationPoint } from "../../../store/types";
import { summaryParts } from "./summary";

const point = (speed: number): CalibrationPoint => ({ speed, stride_length_cm: 68, distance_scale: 0.9, runs: 1, stride_runs: 0 });

describe("calibration summary", () => {
  it("counts the calibrated speeds against the listed ones and gives the speed range", () => {
    expect(summaryParts([point(2), point(5)], 6)).toEqual(["2 of 6 calibrated", "2.0 to 5.0 km/h"]);
    expect(summaryParts([point(3)], 1)).toEqual(["1 of 1 calibrated", "3.0 km/h"]);
    // Never fewer listed than calibrated.
    expect(summaryParts([point(3), point(4)])).toEqual(["2 of 2 calibrated", "3.0 to 4.0 km/h"]);
  });

  it("counts the strides DECK_GAIT learned", () => {
    const learned = { ...point(1), stride_only: true, learned_walks: 2 };
    expect(summaryParts([learned, point(3)], 5)).toEqual(["2 of 5 calibrated", "1.0 to 3.0 km/h", "1 stride learned"]);
    expect(summaryParts([learned, { ...point(3), learned_walks: 2 }])[2]).toBe("2 strides learned");
  });
});

import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { formatDate, formatDayHeading, stasisClock } from "./format";

// Clock changes in America/New_York: 2026-03-08 (23 h day) and 2026-11-01 (25 h day).
describe("formatDayHeading across a daylight-saving change", () => {
  const prevTz = process.env.TZ;
  beforeAll(() => {
    process.env.TZ = "America/New_York";
  });
  afterAll(() => {
    if (prevTz === undefined) delete process.env.TZ;
    else process.env.TZ = prevTz;
  });

  it("uses the New York zone", () => {
    expect(new Date(2026, 10, 1, 12).getTimezoneOffset()).toBe(300);
    expect(new Date(2026, 9, 31, 12).getTimezoneOffset()).toBe(240);
  });

  it("labels yesterday in the last hour of a 25 hour day (clocks go back)", () => {
    const now = new Date(2026, 10, 1, 23, 30).getTime();
    expect(formatDayHeading(new Date(2026, 9, 31, 12).getTime(), now)).toBe("Yesterday");
    expect(formatDayHeading(new Date(2026, 10, 1, 0, 10).getTime(), now)).toBe("Today");
  });

  it("labels yesterday in the first hour after a 23 hour day (clocks go forward)", () => {
    const now = new Date(2026, 2, 9, 0, 30).getTime();
    expect(formatDayHeading(new Date(2026, 2, 8, 12).getTime(), now)).toBe("Yesterday");
    expect(formatDayHeading(new Date(2026, 2, 7, 12).getTime(), now)).not.toBe("Yesterday");
  });

  it("labels yesterday just after the clocks go back", () => {
    const now = new Date(2026, 10, 2, 0, 30).getTime();
    expect(formatDayHeading(new Date(2026, 10, 1, 12).getTime(), now)).toBe("Yesterday");
  });
});

describe("the STASIS clock", () => {
  it("reads m:ss under an hour and hours with minutes from an hour up", () => {
    expect(stasisClock(5)).toBe("0:05");
    expect(stasisClock(200.9)).toBe("3:20");
    expect(stasisClock(3600)).toBe("1h00");
    expect(stasisClock(3909)).toBe("1h05");
  });
});

describe("formatDate", () => {
  it("drops the year inside the current year and keeps it outside", () => {
    const now = new Date(2026, 10, 29, 12).getTime();
    const thisYear = formatDate(new Date(2026, 10, 27, 9).getTime(), now);
    expect(thisYear).toContain("27");
    expect(thisYear).not.toContain("2026");
    expect(formatDate(new Date(2025, 11, 29, 9).getTime(), now)).toContain("2025");
    // A day heading older than yesterday is the same date.
    expect(formatDayHeading(new Date(2026, 10, 27, 9).getTime(), now)).toBe(thisYear);
  });
});

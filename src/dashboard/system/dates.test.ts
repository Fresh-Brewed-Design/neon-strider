import { describe, expect, it } from "vitest";
import { dayText, dayTimeText, timeText } from "./dates";

const NOW = new Date(2026, 10, 29, 12, 0).getTime();

describe("System dates", () => {
  it("leave the year out within the current year", () => {
    expect(dayText(new Date(2026, 10, 27, 9, 0).getTime(), NOW)).toBe("Fri, Nov 27");
  });

  it("add the year outside it", () => {
    expect(dayText(new Date(2025, 10, 27, 9, 0).getTime(), NOW)).toBe("Thu, Nov 27, 2025");
  });

  it("show times without seconds", () => {
    expect(timeText(new Date(2026, 10, 27, 13, 15, 42).getTime())).toBe("1:15 PM");
    expect(dayTimeText(new Date(2026, 10, 27, 13, 15).getTime(), NOW)).toBe("Fri, Nov 27, 1:15 PM");
  });
});

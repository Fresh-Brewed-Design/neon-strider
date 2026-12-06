import { act, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { describe, expect, it, vi } from "vitest";
import type { WeekShape } from "../../ipc";
import { WeekShapePanel } from "./WeekShape";
import { LOCAL_DATE_CHECK_MS, localDate } from "./useLocalDate";
import { weekdayDays, weekdayHint, weekdayKm, weekShapeText } from "./weekShapeText";

function shape(days: [number, number][]): WeekShape {
  return {
    days: days.map(([avg_km, desk_days], i) => ({ weekday: i + 1, avg_km, desk_days })),
    desk_days: days.reduce((n, [, d]) => n + d, 0),
    weeks: 8,
  };
}

const USUAL = shape([
  [2.4, 8],
  [0, 3],
  [2.8, 1],
  [0, 0],
  [2.08, 6],
]);

describe("WEEK_SHAPE hints", () => {
  it("states the average and the count of desk days", () => {
    expect(weekdayHint(USUAL.days[4], 8)).toBe("Fri: 2.1 km over 6 desk days");
    expect(weekdayHint(USUAL.days[2], 8)).toBe("Wed: 2.8 km over 1 desk day");
    expect(weekdayHint(USUAL.days[1], 8)).toBe("Tue: 0.0 km over 3 desk days");
  });

  it("says when a weekday had no desk days", () => {
    expect(weekdayHint(USUAL.days[3], 8)).toBe("Thu: no desk days in 8 weeks");
    expect(weekdayKm(USUAL.days[3])).toBe("--");
  });

  it("keeps the numbers under a bar on one line with their unit", () => {
    const nbsp = String.fromCharCode(160);
    expect(weekdayKm(USUAL.days[1])).toBe(`0.0${nbsp}km`);
    expect(weekdayDays(USUAL.days[1])).toBe(`3${nbsp}days`);
  });

  it("has a plain sentence for the card", () => {
    expect(weekShapeText(USUAL)).toBe("Average km per weekday over 18 desk days in 8 weeks.");
    expect(weekShapeText(shape([[1, 1], [0, 0], [0, 0], [0, 0], [0, 0]]))).toBe(
      "Average km per weekday over 1 desk day in 8 weeks.",
    );
    expect(weekShapeText(shape([[0, 0], [0, 0], [0, 0], [0, 0], [0, 0]]))).toBe("No weekday desk days in 8 weeks.");
  });
});

describe("WEEK_SHAPE card", () => {
  it("draws Monday to Friday with each bar's hint", async () => {
    vi.mocked(invoke).mockImplementation((cmd) => (cmd === "week_shape" ? Promise.resolve(USUAL) : Promise.resolve()));
    render(<WeekShapePanel refresh="0" />);
    expect(await screen.findByLabelText("Fri: 2.1 km over 6 desk days")).toBeTruthy();
    expect(screen.getAllByRole("listitem")).toHaveLength(5);
    expect(screen.getByLabelText("Thu: no desk days in 8 weeks")).toBeTruthy();
    expect(screen.getByText("Average km per weekday over 18 desk days in 8 weeks.")).toBeTruthy();
  });

  it("stays out of an empty History", async () => {
    vi.mocked(invoke).mockImplementation((cmd) =>
      cmd === "week_shape" ? Promise.resolve(shape([[0, 0], [0, 0], [0, 0], [0, 0], [0, 0]])) : Promise.resolve(),
    );
    const { container } = render(<WeekShapePanel refresh="0" hideEmpty />);
    await vi.waitFor(() => expect(vi.mocked(invoke)).toHaveBeenCalledWith("week_shape"));
    expect(container.textContent).toBe("");
  });

  it("shows a failed read on the card", async () => {
    vi.mocked(invoke).mockImplementation((cmd) => (cmd === "week_shape" ? Promise.reject("database is locked") : Promise.resolve()));
    render(<WeekShapePanel refresh="0" />);
    expect(await screen.findByText("Could not load weekday averages: database is locked")).toBeTruthy();
  });

  it("never marks a best day", async () => {
    vi.mocked(invoke).mockImplementation((cmd) => (cmd === "week_shape" ? Promise.resolve(USUAL) : Promise.resolve()));
    const { container } = render(<WeekShapePanel refresh="0" />);
    await screen.findByLabelText("Fri: 2.1 km over 6 desk days");
    expect(container.textContent).not.toMatch(/best|record|streak|top/i);
  });
});

describe("WEEK_SHAPE at midnight (#605)", () => {
  it("reads the averages again once the local date changes, with History left open", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
    try {
      vi.setSystemTime(new Date(2026, 11, 4, 23, 59, 0));
      vi.mocked(invoke).mockClear();
      vi.mocked(invoke).mockImplementation((cmd) => (cmd === "week_shape" ? Promise.resolve(USUAL) : Promise.resolve()));
      render(<WeekShapePanel refresh="0" />);
      const reads = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "week_shape").length;
      expect(reads()).toBe(1);

      await act(async () => vi.advanceTimersByTime(LOCAL_DATE_CHECK_MS));
      expect(reads()).toBe(1);

      await act(async () => vi.advanceTimersByTime(LOCAL_DATE_CHECK_MS));
      expect(reads()).toBe(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("names the local date", () => {
    expect(localDate(new Date(2026, 0, 5, 0, 0, 1))).toBe("2026-01-05");
  });
});

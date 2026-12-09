import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { AppSnapshot, MarkStopSnapshot } from "../ipc";
import { markReading, markStopLine, markTime } from "./markStop";

const { snapshot: mock } = await import("../dev/mockBackend");
const { MarkLine } = await import("./HudPanel");
const { RunStripRow } = await import("./HudStrip");

const NONE: MarkStopSnapshot = { mark_km: null, walked_km: 1.2, left_km: 0, reached: false, minutes_left: null, time_left: "", can_raise: true, can_lower: false, message: "" };
const SET: MarkStopSnapshot = {
  mark_km: 2,
  walked_km: 1.234,
  left_km: 0.77,
  reached: false,
  minutes_left: null,
  time_left: "",
  can_raise: true,
  can_lower: true,
  message: "Your walk stops at 2.0 km, 0.77 km from now.",
};
/** TIME_LEFT (#668): Rust's minutes to the mark at the belt's speed. */
const TIMED: MarkStopSnapshot = {
  ...SET,
  minutes_left: 13,
  time_left: "13 min",
  message: "Your walk stops at 2.0 km, 0.77 km and about 13 min from now.",
};
/** The shown wording of a `Swap` inside `el` (the hidden ones keep the room). */
const shown = (el: HTMLElement) => el.querySelector(".is-shown")?.textContent ?? "";

function walking(mark: MarkStopSnapshot): AppSnapshot {
  const s = structuredClone(mock);
  s.deck = { ...s.deck, status: "Running", speed_kmh: 3.5 };
  s.mark_stop = mark;
  return s;
}

describe("MARK_STOP's HUD reading", () => {
  it("reads the walk's km over the mark, cut to the tenth below", () => {
    expect(markReading(SET)).toBe("1.2 / 2.0");
    expect(markReading({ ...SET, walked_km: 1.99 })).toBe("1.9 / 2.0");
    expect(markReading({ ...SET, walked_km: 2.004, reached: true })).toBe("2.0 / 2.0");
    expect(markReading(NONE)).toBeNull();
  });

  it("gives the Live page's plain line for each state", () => {
    expect(markStopLine(NONE)).toBe("stop at a distance");
    expect(markStopLine(SET)).toBe("stop at 2.0 km");
    expect(markStopLine({ ...SET, reached: true })).toBe("stopping at 2.0 km");
  });

  it("gives TIME_LEFT's minutes to the mark only while Rust knows a pace and the mark is ahead", () => {
    expect(markTime(TIMED)).toBe("13 min");
    expect(markTime(SET)).toBeNull();
    expect(markTime(NONE)).toBeNull();
    expect(markTime({ ...TIMED, reached: true })).toBeNull();
    expect(markStopLine(TIMED)).toBe("2.0 km in 13 min");
    expect(markStopLine({ ...TIMED, minutes_left: 0, time_left: "under 1 min" })).toBe("2.0 km in under 1 min");
    expect(markStopLine({ ...TIMED, minutes_left: 65, time_left: "1 h 5 min" })).toBe("2.0 km in 1 h 5 min");
    expect(markStopLine({ ...TIMED, reached: true })).toBe("stopping at 2.0 km");
  });

  it("puts the minutes beside MARK on the panel and the running strip, and none with no pace", () => {
    const { unmount } = render(<MarkLine snapshot={walking(SET)} />);
    expect(screen.queryByTestId("hud-mark-time")).toBeNull();
    unmount();
    const panel = render(<MarkLine snapshot={walking(TIMED)} />);
    expect(shown(screen.getByTestId("hud-mark-time"))).toBe("13 min");
    expect(screen.getByTestId("hud-mark")).toHaveAttribute("title", TIMED.message);
    panel.unmount();
    render(<RunStripRow snapshot={walking({ ...TIMED, minutes_left: 86, time_left: "1 h 26 min" })} send={async () => true} note={null} />);
    expect(shown(screen.getByTestId("hud-mark-time"))).toBe("1 h 26 min");
  });

  it("shows MARK on the panel's status row only while a mark is set, Rust's sentence its tooltip", () => {
    const { unmount } = render(<MarkLine snapshot={walking(NONE)} />);
    expect(screen.queryByTestId("hud-mark")).toBeNull();
    unmount();
    render(<MarkLine snapshot={walking(SET)} />);
    const line = screen.getByTestId("hud-mark");
    expect(line).toHaveTextContent("MARK");
    expect(line).toHaveTextContent("1.2 / 2.0");
    expect(line).toHaveTextContent("km");
    expect(line).toHaveAttribute("title", SET.message);
    expect(line).toHaveClass("accent-cyan");
  });

  it("puts MARK on the running strip beside the buttons, and nothing without a mark", () => {
    const { unmount } = render(<RunStripRow snapshot={walking(NONE)} send={async () => true} note={null} />);
    expect(screen.queryByTestId("hud-run-mark")).toBeNull();
    unmount();
    render(<RunStripRow snapshot={walking(SET)} send={async () => true} note={null} />);
    expect(screen.getByTestId("hud-run-mark")).toHaveTextContent("MARK");
    expect(screen.getByTestId("hud-run-mark")).toHaveTextContent("1.2 / 2.0");
  });
});

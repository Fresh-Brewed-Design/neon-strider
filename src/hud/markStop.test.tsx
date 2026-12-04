import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { AppSnapshot, MarkStopSnapshot } from "../ipc";
import { markReading, markStopLine } from "./markStop";

const { snapshot: mock } = await import("../dev/mockBackend");
const { MarkLine } = await import("./HudPanel");
const { RunStripRow } = await import("./HudStrip");

const NONE: MarkStopSnapshot = { mark_km: null, walked_km: 1.2, left_km: 0, reached: false, can_raise: true, can_lower: false, message: "" };
const SET: MarkStopSnapshot = {
  mark_km: 2,
  walked_km: 1.234,
  left_km: 0.77,
  reached: false,
  can_raise: true,
  can_lower: true,
  message: "Your walk stops at 2.0 km, 0.77 km from now.",
};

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

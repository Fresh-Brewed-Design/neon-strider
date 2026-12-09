import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, MarkStopSnapshot } from "../../ipc";

const { snapshot: mock } = await import("../../dev/mockBackend");
const { Transport } = await import("./Transport");

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);

function show(mark: Partial<MarkStopSnapshot>) {
  const s: AppSnapshot = structuredClone(mock);
  s.active_program = null;
  s.deck = { ...s.deck, status: "Running", speed_kmh: 3.5 };
  s.mark_stop = { ...s.mark_stop, ...mark };
  return render(<Transport s={s} />);
}

beforeEach(() => vi.mocked(invoke).mockClear());

describe("MARK_STOP on the Live page", () => {
  it("sits with ENGAGE and DUMP, grey with its plain meaning while no mark is set", () => {
    show({ mark_km: null, can_raise: true, can_lower: false });
    const box = screen.getByTestId("mark-stop");
    expect(box).toHaveTextContent("MARK_STOP");
    expect(box).toHaveTextContent("stop at a distance");
    expect(screen.getByRole("button", { name: "Lower MARK_STOP" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Raise MARK_STOP" })).toBeEnabled();
    expect(screen.getByTitle("Stop your walk at a distance you set. MARK_STOP clears when your walk ends.").className).not.toContain("text-neon-cyan");
  });

  it("reads TIME_LEFT's minutes to the mark on its plain line while Rust knows a pace", () => {
    show({ mark_km: 2, can_raise: true, can_lower: true, minutes_left: 5, time_left: "5 min", message: "Your walk stops at 2.0 km, 0.28 km and about 5 min from now." });
    const readout = screen.getByTitle("Your walk stops at 2.0 km, 0.28 km and about 5 min from now.");
    expect(readout.querySelector(".is-shown")).toHaveTextContent("2.0 km in 5 min");
  });

  it("shows the mark in cyan with Rust's sentence as its tooltip", () => {
    show({ mark_km: 2, can_raise: true, can_lower: true, message: "Your walk stops at 2.0 km, 0.28 km from now." });
    const box = screen.getByTestId("mark-stop");
    expect(box).toHaveTextContent("stop at 2.0 km");
    const readout = screen.getByTitle("Your walk stops at 2.0 km, 0.28 km from now.");
    expect(readout.className).toContain("text-neon-cyan");
    expect(screen.getByRole("button", { name: "Lower MARK_STOP" })).toBeEnabled();
  });

  it("sends Rust's nudge on + and −, and nothing else", async () => {
    show({ mark_km: 2, can_raise: true, can_lower: true });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Raise MARK_STOP" })));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Lower MARK_STOP" })));
    expect(dispatched()).toEqual([{ command: { type: "mark_stop_nudge", up: true } }, { command: { type: "mark_stop_nudge", up: false } }]);
  });

  it("locks both presses once the walk is stopping at its mark", () => {
    show({ mark_km: 2, reached: true, can_raise: false, can_lower: false });
    expect(screen.getByTestId("mark-stop")).toHaveTextContent("stopping at 2.0 km");
    expect(screen.getByRole("button", { name: "Lower MARK_STOP" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Raise MARK_STOP" })).toBeDisabled();
  });

  it("shows a refused press under the row", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "dispatch") throw "MARK_STOP goes up to 60 km.";
      return undefined;
    });
    show({ mark_km: 2, can_raise: true, can_lower: true });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Raise MARK_STOP" })));
    expect(screen.getByText("MARK_STOP goes up to 60 km.")).toBeInTheDocument();
    vi.mocked(invoke).mockReset();
  });
});

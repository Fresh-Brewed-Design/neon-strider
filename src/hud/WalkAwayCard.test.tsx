import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { snapshot: mock } = await import("../dev/mockBackend");
const { WalkAwayCard } = await import("./HudCards");

const sent = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, a]) => a);

beforeEach(() => vi.mocked(invoke).mockClear());

describe("WalkAwayCard", () => {
  it("says the belt stopped, why, and offers only OK", async () => {
    const s = structuredClone(mock);
    s.walkaway = { ...s.walkaway, card: "stopped", reason: "idle", idle_minutes: 10, belt_stopped: true };
    s.active_program = null;
    render(<WalkAwayCard snapshot={s} />);
    expect(screen.getByText("WALK-AWAY // BELT STOPPED")).toBeInTheDocument();
    expect(screen.getByText(/No keyboard or mouse input for 10 min\./)).toBeInTheDocument();
    expect(screen.getByText("Walk saved to History without the empty minutes.")).toBeInTheDocument();
    // Walking again is an ordinary new start: no RE-JACK, GO or DUMP here.
    expect(screen.getAllByRole("button")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /RE-JACK|GO|DUMP/ })).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "OK" })));
    expect(sent()).toEqual([{ command: { type: "walkaway_ok" } }]);
  });

  it("names the lock", () => {
    const s = structuredClone(mock);
    s.walkaway = { ...s.walkaway, card: "stopped", reason: "lock", idle_minutes: 10, belt_stopped: true };
    render(<WalkAwayCard snapshot={s} />);
    expect(screen.getByText(/You locked your PC\./)).toBeInTheDocument();
    expect(screen.getByText("Walk saved to History.")).toBeInTheDocument();
  });

  it("waits for the treadmill while the stop is on its way", () => {
    const s = structuredClone(mock);
    s.walkaway = { ...s.walkaway, card: "stopped", reason: "idle", idle_minutes: 10, belt_stopped: false };
    render(<WalkAwayCard snapshot={s} />);
    expect(screen.getByText("WALK-AWAY // STOPPING")).toBeInTheDocument();
    expect(screen.getByText("Waiting for your treadmill to report a still belt.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "OK" })).toBeInTheDocument();
  });

  it("names the steps when the treadmill's steps count as input (FOOTFALL)", () => {
    const s = structuredClone(mock);
    const deck_steps = { count: 2318, moves: 40, live: true, still_s: 600 };
    s.walkaway = { ...s.walkaway, card: "warning", stop_in_s: 30, reason: "idle", idle_minutes: 10, steps_input: true, deck_steps };
    const { unmount } = render(<WalkAwayCard snapshot={s} />);
    expect(screen.getByText(/No footsteps or input for 10 min\./)).toBeInTheDocument();
    unmount();
    s.walkaway = { ...s.walkaway, card: "stopped", belt_stopped: true };
    render(<WalkAwayCard snapshot={s} />);
    expect(screen.getByText(/No footsteps, keyboard or mouse input for 10 min\./)).toBeInTheDocument();
  });

  it("counts down to the stop on an idle warning, with STAY", async () => {
    const s = structuredClone(mock);
    s.walkaway = { ...s.walkaway, card: "warning", stop_in_s: 30, reason: "idle", idle_minutes: 10 };
    const { container } = render(<WalkAwayCard snapshot={s} />);
    expect(screen.getByText(/No input for 10 min\./)).toBeInTheDocument();
    // Swap puts the digits in cells of their own, so read the whole line.
    expect(container.querySelector(".hud-toast-message")?.textContent).toMatch(/^WALK-AWAY \/\/ STOPPING in 30/);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "STAY" })));
    expect(sent()).toEqual([{ command: { type: "walkaway_stay" } }]);
  });
});

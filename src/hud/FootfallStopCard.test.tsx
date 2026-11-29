import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, FootfallStopCard as Card } from "../ipc";

const { snapshot: mock } = await import("../dev/mockBackend");
const { FootfallStopCard, HudCardView } = await import("./HudCards");

const sent = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, a]) => a);

function stoppedBy(card: Card | null): AppSnapshot {
  const s = structuredClone(mock);
  s.deck = { ...s.deck, status: card?.stopped ? "Stopped" : "Running" };
  s.active_program = null;
  s.footfall_stop = { enabled: true, live: true, armed: false, silence_s: 3, card };
  return s;
}

beforeEach(() => vi.mocked(invoke).mockClear());

describe("FootfallStopCard", () => {
  it("names the stop, its plain meaning and the reason, with one OK", async () => {
    const { container } = render(<FootfallStopCard snapshot={stoppedBy({ reason: "no_steps", stopped: true, ignored: false })} />);
    expect(screen.getByText("DEADMAN_SWITCH // BELT STOPPED")).toBeInTheDocument();
    expect(screen.getByText("empty-belt stop")).toBeInTheDocument();
    expect(screen.getByText(/^No footsteps for 3\ss on a running belt\.$/)).toBeInTheDocument();
    expect(screen.getByText("Walk saved to History.")).toBeInTheDocument();
    // A warning, not a destructive control: yellow, and nothing on it starts the belt.
    expect(container.firstElementChild).toHaveClass("accent-yellow");
    expect(screen.getAllByRole("button")).toHaveLength(1);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "OK" })));
    expect(sent()).toEqual([{ command: { type: "footfall_stop_ok" } }]);
  });

  it("says the stop is not confirmed while the treadmill still reports the belt running", () => {
    render(<FootfallStopCard snapshot={stoppedBy({ reason: "no_steps", stopped: false, ignored: false })} />);
    expect(screen.getByText("DEADMAN_SWITCH // STOPPING")).toBeInTheDocument();
    expect(screen.getByText("Waiting for your treadmill to report a still belt.")).toBeInTheDocument();
    expect(screen.queryByText("Walk saved to History.")).toBeNull();
  });

  it("says the treadmill has not stopped once it ignored the stop, and how to stop it", () => {
    render(<FootfallStopCard snapshot={stoppedBy({ reason: "no_steps", stopped: false, ignored: true })} />);
    expect(screen.getByText("DEADMAN_SWITCH // BELT RUNNING")).toBeInTheDocument();
    expect(screen.getByText("Your treadmill ignores every stop command.")).toBeInTheDocument();
    expect(screen.getByText("Press stop on your treadmill's console or remote.")).toBeInTheDocument();
    expect(screen.queryByText("Waiting for your treadmill to report a still belt.")).toBeNull();
    expect(screen.getAllByRole("button")).toHaveLength(1);
  });

  it("gives the dropped link as the reason after a reconnect", () => {
    render(<FootfallStopCard snapshot={stoppedBy({ reason: "link_lost", stopped: true, ignored: false })} />);
    expect(screen.getByText("Bluetooth link dropped while your belt ran with no footsteps.")).toBeInTheDocument();
  });

  it("shows when Rust picks it and nothing without a card", () => {
    const { container, rerender } = render(<HudCardView card="footfall_stop" snapshot={stoppedBy({ reason: "no_steps", stopped: true, ignored: false })} />);
    expect(screen.getByRole("alert")).toBeInTheDocument();
    rerender(<HudCardView card="footfall_stop" snapshot={stoppedBy(null)} />);
    expect(container).toBeEmptyDOMElement();
  });
});

import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../../ipc";

let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(select: (s: AppSnapshot) => T) => (current ? select(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { FootfallStopSetting } = await import("./FootfallStopSetting");

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);
const NAME = "DEADMAN_SWITCH: Empty-belt stop";

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("System -> Treadmill DEADMAN_SWITCH", () => {
  it("shows Rust's switch, on by default, with Rust's seconds", () => {
    render(<FootfallStopSetting />);
    expect(screen.getByRole("switch", { name: NAME })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("The belt stops 3 s after the last step the treadmill counts.")).toBeInTheDocument();
  });

  it("asks Rust to switch it off", async () => {
    render(<FootfallStopSetting />);
    await act(async () => fireEvent.click(screen.getByRole("switch", { name: NAME })));
    expect(dispatched()).toEqual([{ command: { type: "footfall_stop_set", on: false } }]);
  });

  it("shows it off when Rust says so", () => {
    current!.footfall_stop.enabled = false;
    render(<FootfallStopSetting />);
    expect(screen.getByRole("switch", { name: NAME })).toHaveAttribute("aria-checked", "false");
  });

  it("says whether the connected treadmill's step counter counts", () => {
    current!.connection.connected = true;
    current!.footfall_stop.live = false;
    const { rerender } = render(<FootfallStopSetting />);
    expect(screen.getByText("The treadmill's step counter has not counted since the treadmill connected.")).toBeInTheDocument();
    current!.footfall_stop.live = true;
    rerender(<FootfallStopSetting />);
    expect(screen.getByText("The treadmill's step counter is counting.")).toBeInTheDocument();
    current!.connection.connected = false;
    rerender(<FootfallStopSetting />);
    expect(screen.queryByText(/step counter (is|has)/)).toBeNull();
  });
});

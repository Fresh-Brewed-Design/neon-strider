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
const { FootfallSetting, DeckStepsLine } = await import("./FootfallSetting");

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);
const LABEL = "FOOTFALL: Steps count as input";
const live = { count: 2318, moves: 40, live: true, still_s: 0 };

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("System -> Desk FOOTFALL", () => {
  it("is on by default", () => {
    render(<FootfallSetting />);
    expect(screen.getByRole("switch", { name: LABEL })).toHaveAttribute("aria-checked", "true");
  });

  it("asks Rust to switch it off", async () => {
    render(<FootfallSetting />);
    await act(async () => fireEvent.click(screen.getByRole("switch", { name: LABEL })));
    expect(dispatched()).toEqual([{ command: { type: "walkaway_steps_input_set", on: false } }]);
  });

  it("shows Rust's state", () => {
    current!.walkaway = { ...current!.walkaway, steps_input: false };
    render(<FootfallSetting />);
    expect(screen.getByRole("switch", { name: LABEL })).toHaveAttribute("aria-checked", "false");
  });

  it("tags a counting treadmill and leaves a quiet one to Diagnostics", () => {
    current!.connection.connected = true;
    current!.walkaway = { ...current!.walkaway, deck_steps: live };
    const { unmount } = render(<FootfallSetting />);
    expect(screen.getByTitle("Your treadmill's step counter is counting.")).toHaveTextContent("Counting");
    unmount();
    current!.walkaway = { ...current!.walkaway, deck_steps: { ...live, live: false } };
    render(<FootfallSetting />);
    expect(screen.queryByText("Counting")).toBeNull();
    expect(screen.queryByText(/step counter/)).toBeNull();
  });

  it("shows a failed switch under itself", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("database is locked");
    render(<FootfallSetting />);
    await act(async () => fireEvent.click(screen.getByRole("switch", { name: LABEL })));
    expect(screen.getByText("Could not switch FOOTFALL off: database is locked")).toBeTruthy();
  });
});

describe("System -> Diagnostics step counter line", () => {
  it("shows no count before a frame", () => {
    render(<DeckStepsLine />);
    expect(screen.getByText("No step count from your treadmill yet.")).toBeTruthy();
  });

  it("shows the deck's count with FOOTFALL off", () => {
    current!.walkaway = { ...current!.walkaway, steps_input: false, deck_steps: live };
    render(<DeckStepsLine />);
    expect(screen.getByText("Treadmill step count 2318, moving.")).toBeTruthy();
  });
});

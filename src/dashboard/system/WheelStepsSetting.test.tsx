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
const { WheelStepsSetting } = await import("./WheelStepsSetting");
const { DeskSection } = await import("./DeskSection");

const NAME = "WHEEL_JOG: Mouse wheel sets speed and incline";

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("System -> Desk WHEEL_JOG", () => {
  it("shows Rust's switch, on by default", () => {
    render(<WheelStepsSetting />);
    expect(screen.getByRole("switch", { name: NAME })).toHaveAttribute("aria-checked", "true");
    expect(
      screen.getByText("Scrolling over a speed or incline reading on the HUD or Live changes your belt's target."),
    ).toBeInTheDocument();
  });

  it("asks Rust to switch the wheel off", async () => {
    render(<WheelStepsSetting />);
    await act(async () => fireEvent.click(screen.getByRole("switch", { name: NAME })));
    expect(dispatched()).toEqual([{ command: { type: "wheel_steps_set", on: false } }]);
  });

  it("shows the wheel off when Rust says so", () => {
    current!.wheel_steps = { enabled: false };
    render(<WheelStepsSetting />);
    expect(screen.getByRole("switch", { name: NAME })).toHaveAttribute("aria-checked", "false");
  });

  it("sits in the Screens and calls group on every OS", () => {
    for (const os of ["windows", "macos"] as const) {
      current!.platform = { ...current!.platform, os };
      const { unmount } = render(<DeskSection />);
      const group = screen.getByRole("group", { name: "Screens and calls" });
      expect(group).toContainElement(screen.getByRole("switch", { name: NAME }));
      unmount();
    }
  });
});

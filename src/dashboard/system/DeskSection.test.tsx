import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../../ipc";

let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(select: (s: AppSnapshot) => T) => (current ? select(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { DeskSection } = await import("./DeskSection");

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("System -> Desk quiet speed", () => {
  it("stays editable with Slow down on calls off, since QUIET on the HUD uses it too", () => {
    current!.calls = { ...current!.calls, enabled: false };
    render(<DeskSection />);
    expect(screen.getByRole("switch", { name: "Slow down on calls" })).toHaveAttribute("aria-checked", "false");
    expect(screen.getByText(/Calls and QUIET on the HUD ease a running belt to the quiet speed/)).toBeInTheDocument();
    expect(screen.queryByText(/Microphone/)).toBeNull();
  });

  it("shows without the call switch on a computer with no microphone list", () => {
    current!.platform = { ...current!.platform, microphone: false };
    render(<DeskSection />);
    expect(screen.queryByRole("switch", { name: "Slow down on calls" })).toBeNull();
    expect(screen.getByText(/^QUIET on the HUD eases a running belt to the quiet speed/)).toBeInTheDocument();
  });
});

describe("System -> Desk status lines", () => {
  it("shows a refused program chip under the chips", async () => {
    // The pick feeds RUN PROGRAM too, so it shows with the sit-too-long reminder off.
    current!.seated = { ...current!.seated, enabled: false };
    render(<DeskSection />);
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    const chips = screen.getByRole("list", { name: "Programs on the HUD" });
    await act(async () => fireEvent.click(within(chips).getAllByRole("button")[0]));
    const status = screen.getByRole("alert");
    expect(status).toHaveTextContent("Treadmill not connected");
    expect(chips.nextElementSibling).toBe(status);
  });

  it("shows a refused ATROPHY_WARNING switch under the switch", async () => {
    render(<DeskSection />);
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    const toggle = screen.getByRole("switch", { name: "ATROPHY_WARNING: Sit-too-long reminder" });
    await act(async () => fireEvent.click(toggle));
    expect(toggle.closest("div")!.parentElement).toHaveTextContent("Treadmill not connected");
  });
});

describe("System -> Desk groups", () => {
  it("groups the settings under headings, with a divider only between groups", () => {
    render(<DeskSection />);
    const groups = screen.getAllByRole("group");
    expect(groups.map((g) => g.getAttribute("aria-label"))).toEqual([
      "Sitting less",
      "Breaks and tones",
      "Walking away",
      "Screens and calls",
    ]);
    expect(groups[0]).not.toHaveClass("border-t");
    for (const g of groups.slice(1)) expect(g).toHaveClass("border-t");
  });

  it("says LIGHTS_OUT's line in one sentence", () => {
    render(<DeskSection />);
    expect(screen.getByText("Your belt stops when your display turns off.")).toBeInTheDocument();
  });

  it("gives minutes and seconds as min and s", () => {
    current!.seated = { ...current!.seated, enabled: true };
    render(<DeskSection />);
    expect(screen.getByText(/Walking for 2 min or being away from the PC for 15 min starts the count again/)).toBeInTheDocument();
    expect(screen.getByText("min of PC use")).toBeInTheDocument();
    expect(screen.queryByText(/\bminutes of\b/)).toBeNull();
  });
});

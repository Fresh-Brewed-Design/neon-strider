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
const { PollRate } = await import("./PollRate");
const { pollChoiceLabel } = await import("./traffic");

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("Diagnostics, POLL_RATE", () => {
  it("offers Rust's intervals with the usual one marked and picked", () => {
    render(<PollRate />);
    expect(screen.getByRole("radio", { name: "600 ms · usual" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("radio", { name: "300 ms" })).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("radio", { name: "150 ms" })).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("radio", { name: "100 ms" })).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("radio", { name: "50 ms" })).toHaveAttribute("aria-checked", "false");
  });

  it("sends the picked interval in ms", async () => {
    render(<PollRate />);
    await act(async () => fireEvent.click(screen.getByRole("radio", { name: "50 ms" })));
    expect(dispatched()).toEqual([{ command: { type: "traffic_poll_rate", ms: 50 } }]);
  });

  it("shows the rate Rust reports", () => {
    current!.traffic.poll_ms = 300;
    render(<PollRate />);
    expect(screen.getByRole("radio", { name: "300 ms" })).toHaveAttribute("aria-checked", "true");
  });

  it("hides with no choices from Rust", () => {
    current!.traffic.poll_choices_ms = [];
    const { container } = render(<PollRate />);
    expect(container).toBeEmptyDOMElement();
  });

  it("labels only the usual rate", () => {
    expect(pollChoiceLabel(600, 600)).toBe("600 ms · usual");
    expect(pollChoiceLabel(150, 600)).toBe("150 ms");
  });
});

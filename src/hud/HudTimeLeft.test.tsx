import { render } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";

const NBSP = String.fromCharCode(160);

let current: AppSnapshot | null = null;
vi.mock("../state/useAppState", () => ({ useAppSnapshot: () => current }));

const { snapshot: mock } = await import("../dev/mockBackend");
const { HudApp } = await import("./HudApp");

beforeAll(() => {
  // jsdom has no ResizeObserver; the hit region only needs it to exist.
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
});

afterEach(() => {
  current = null;
});

const done = (container: HTMLElement) => container.querySelector("[data-testid='hud-done']")?.textContent ?? null;
const doneLabel = (container: HTMLElement) => container.querySelector("[data-testid='hud-done']")?.previousElementSibling?.textContent ?? null;

function withLeft(left: number | null, paused = false): AppSnapshot {
  const s = structuredClone(mock);
  s.active_program = { ...s.active_program!, repeat_every_minutes: null, paused, wait: null, program_seconds_remaining: left };
  return s;
}

describe("HUD DONE row", () => {
  it("shows when the whole program ends, then its time left as a length, under the DONE label", () => {
    current = withLeft(1390);
    const { container } = render(<HudApp />);
    expect(doneLabel(container)).toBe("DONE");
    expect(done(container)).toMatch(new RegExp(`^\\d{1,2}:\\d{2}.* · 24${NBSP}min${NBSP}left$`));
    // The step's clock is the readout's one countdown.
    expect(container.querySelectorAll(".hud-auto-readout:not(.hud-reserve) :not([aria-hidden]) > .hud-run-time")).toHaveLength(1);
    expect(container.textContent).not.toContain("T-MINUS");
  });

  it("shows only the time left while paused", () => {
    current = withLeft(1390, true);
    const { container } = render(<HudApp />);
    expect(done(container)).toBe(`24${NBSP}min${NBSP}left`);
  });

  it("shows nothing for a repeating program", () => {
    current = structuredClone(mock);
    const { container } = render(<HudApp />);
    expect(done(container)).toBeNull();
  });
});

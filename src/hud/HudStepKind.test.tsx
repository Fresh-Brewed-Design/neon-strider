import { render } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";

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

/** The mock walking Interval walk's 3rd brisk round (step 6 of 11), shown as `view`. */
function intervalRound(view: "full" | "minified", kind = true): AppSnapshot {
  const s = structuredClone(mock);
  s.active_program = {
    ...s.active_program!,
    program_id: 7,
    name: "Interval walk",
    step_index: 5,
    step_count: 11,
    seconds_remaining: 128,
    cycle: 1,
    kind: kind ? { kind: "interval", nth: 3, of: 5, label: "INTERVAL 3/5" } : undefined,
  };
  s.hud = { ...s.hud, minified: view === "minified" };
  s.hud_view = view;
  return s;
}

describe("HUD step kind", () => {
  it("leads the program line with the kind and keeps the step number", () => {
    current = intervalRound("full");
    const { container } = render(<HudApp />);
    const lines = [...container.querySelectorAll(".hud-run-status")].map((e) => e.textContent);
    expect(lines).toContain("INTERVAL\u00a03/5 02:08 left");
    // The step's place has words that say what the count counts, beside the segments.
    expect(container.querySelector(".hud-auto-readout:not(.hud-reserve) [data-testid='hud-progress']")).toHaveTextContent("step 6 of 11");
    expect(container.querySelectorAll(".hud-auto-readout:not(.hud-reserve) .hud-progress-step")).toHaveLength(11);
    expect(container.querySelectorAll(".hud-auto-readout:not(.hud-reserve) .hud-progress-step.is-done")).toHaveLength(5);
    // Beside the segments the count keeps its end, so the segments never move as it counts.
    expect(container.querySelector(".hud-auto-readout:not(.hud-reserve) .hud-progress-held")).not.toHaveClass("is-alone");
  });

  it("shows the kind and the step's clock on the running strip, without the step's place", () => {
    current = intervalRound("minified");
    const { container } = render(<HudApp />);
    // Two lines: the place ("step 6 of 11") would push the clock off the strip.
    expect(container.querySelector(".hud-run-segments")?.textContent).toMatch(/^Interval walk · INTERVAL.3.5 · 02:08 left$/);
  });

  it("shows a step with no kind as before", () => {
    current = intervalRound("full", false);
    const { container } = render(<HudApp />);
    const lines = [...container.querySelectorAll(".hud-auto-readout:not(.hud-reserve) .hud-run-status")].map((e) => e.textContent);
    // One case for every step: the step's code in capitals, the plain words in lower case.
    expect(lines).toEqual(["STEP\u00a06/11 02:08 left"]);
  });
});

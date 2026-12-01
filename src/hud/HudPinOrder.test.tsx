import { render, screen } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, HudWidget } from "../ipc";

let current: AppSnapshot | null = null;
vi.mock("../state/useAppState", () => ({ useAppSnapshot: () => current }));

const { snapshot: mock } = await import("../dev/mockBackend");
const { HudApp } = await import("./HudApp");
const { panelParts } = await import("./panelParts");

beforeAll(() => {
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
});

afterEach(() => {
  current = null;
});

function show(widgets: HudWidget[], patch: (s: AppSnapshot) => void = () => {}) {
  const s = structuredClone(mock);
  s.hud_view = "full";
  s.hud.widgets = widgets;
  patch(s);
  current = s;
  return render(<HudApp />);
}

/** The panel body's parts, top to bottom, by what they are. */
function bodyOrder(): string[] {
  const body = document.querySelector(".hud-body")!;
  return [...body.children].map((el) =>
    el.classList.contains("hud-stats")
      ? `stats:${el.children.length}`
      : el.classList.contains("hud-controls")
        ? "controls"
        : el.classList.contains("hud-program")
          ? "programs"
          : el.classList.contains("hud-status-row")
            ? "status"
            : el.className,
  );
}

describe("the HUD panel follows the pin order", () => {
  it("groups stats pinned next to each other and keeps each module in its place", () => {
    expect(panelParts(["CONTROLS", "TIMER", "STEPS", "PROGRAMS", "VELOCITY"])).toEqual([
      { module: "CONTROLS" },
      { stats: ["TIMER", "STEPS"] },
      { module: "PROGRAMS" },
      { stats: ["VELOCITY"] },
    ]);
  });

  it("draws the controls and programs above the stats when they are pinned first", () => {
    show(["CONTROLS", "PROGRAMS", "TIMER", "STEPS"]);
    expect(bodyOrder()).toEqual(["controls", "programs", "stats:2"]);
    // The status row sits in the program block, right under the controls.
    expect(document.querySelector(".hud-program")!.contains(screen.getByTestId("hud-status-row"))).toBe(true);
  });

  it("draws the stats first when they are pinned first", () => {
    show(["TIMER", "STEPS", "CONTROLS", "PROGRAMS"]);
    expect(bodyOrder()).toEqual(["stats:2", "controls", "programs"]);
  });

  it("keeps the status row under the controls when the programs are pinned above them", () => {
    show(["PROGRAMS", "TIMER", "CONTROLS", "STEPS"]);
    expect(bodyOrder()).toEqual(["programs", "stats:1", "controls", "status", "stats:1"]);
    expect(screen.getAllByTestId("hud-status-row")).toHaveLength(1);
  });

  it("puts the status row last with no controls and no program block", () => {
    show(["TIMER", "STEPS"], (s) => {
      s.active_program = null;
      s.programs = [];
    });
    expect(bodyOrder()).toEqual(["stats:2", "status"]);
  });
});

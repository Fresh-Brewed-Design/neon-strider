import { render, screen, within } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";
import { swapWordings } from "../test/swapText";

let current: AppSnapshot | null = null;
vi.mock("../state/useAppState", () => ({ useAppSnapshot: () => current }));

const { snapshot: mock } = await import("../dev/mockBackend");
const { HudApp } = await import("./HudApp");
const { ENGAGE_WORDS, firstStepLine } = await import("./status");
const { splitSegments } = await import("./segments");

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

function show(patch: (s: AppSnapshot) => void = () => {}) {
  const s = structuredClone(mock);
  s.hud_view = "full";
  patch(s);
  current = s;
  return render(<HudApp />);
}

describe("HUD notes never take a line between the controls", () => {
  it("shows the deck's reply as the status row's one line, right under the controls", () => {
    show((s) => {
      s.hud.anchor = "top_left";
      s.deck.target_note = "DECK_REFUSED // 3.5\u00a0km/h";
      s.deck.target_note_hint = "Your treadmill turned down 3.5 km/h. Pick another speed.";
    });
    const note = screen.getByTestId("hud-note");
    const whole = "DECK_REFUSED // 3.5\u00a0km/h. Your treadmill turned down 3.5 km/h. Pick another speed.";
    // One line in the row's own room: the themed line shows, the whole note is the tooltip and is read out.
    expect(note).toHaveClass("hud-note-row");
    expect(note.querySelector(".hud-note-text")).toHaveTextContent(/^DECK_REFUSED \/\/ 3\.5\skm\/h$/);
    expect(note).toHaveAttribute("title", whole);
    expect(note.querySelector(".hud-sr-only")?.textContent).toBe(whole);
    expect(note.querySelector(".hud-note-detail")).toBeNull();
    // The row's line, ahead of any quiet line; the row leads the program block right after the controls.
    const row = screen.getByTestId("hud-status-row");
    expect(note.parentElement?.firstElementChild).toBe(note);
    expect(row.contains(note)).toBe(true);
    const controls = document.querySelector(".hud-controls")!;
    expect(controls.nextElementSibling?.contains(row)).toBe(true);
    expect(row.closest(".hud-program-live")?.firstElementChild).toBe(row);
    // Nothing sits between the transport row and the steppers.
    expect(controls.querySelector(".hud-note")).toBeNull();
  });

  it("puts the note in the status row at the program block's top while the panel grows upward", () => {
    show((s) => {
      s.hud.anchor = "bottom_right";
      s.deck.target_note = "DECK_REFUSED // 3.5\u00a0km/h";
    });
    const note = screen.getByTestId("hud-note");
    const live = note.closest(".hud-program-live");
    expect(live).not.toBeNull();
    expect(live!.firstElementChild).toBe(screen.getByTestId("hud-status-row"));
    expect(screen.getByTestId("hud-status-row").contains(note)).toBe(true);
    expect(document.querySelector(".hud-program-stack")).toHaveClass("is-reserved");
  });

  it("puts the note in the status row under the controls with no program block", () => {
    show((s) => {
      s.programs = [];
      s.active_program = null;
      s.deck.target_note = "DECK_REFUSED // 3.5\u00a0km/h";
    });
    const note = screen.getByTestId("hud-note");
    const controls = document.querySelector(".hud-controls")!;
    expect(controls.nextElementSibling).toBe(screen.getByTestId("hud-status-row"));
    expect(screen.getByTestId("hud-status-row").contains(note)).toBe(true);
  });

  it("keeps the status row while nothing shows in it", () => {
    show();
    expect(screen.getByTestId("hud-status-row")).toBeInTheDocument();
    expect(screen.queryByTestId("hud-note")).toBeNull();
  });

  it("labels the steppers as targets and keeps their button names", () => {
    show();
    // No unit on the label (the VEL and TILT readings carry it); the group's name says it.
    expect(screen.getByText("VEL TARGET")).toHaveTextContent(/^VEL TARGET$/);
    expect(screen.getByText("TILT TARGET")).toHaveTextContent(/^TILT TARGET$/);
    expect(screen.getByRole("group", { name: "Velocity target, km/h" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Tilt target, %" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "VEL up" })).toBeInTheDocument();
  });
});

describe("RUN PROGRAM buttons", () => {
  it("say the speed a press sets: the first step's, with the unit once in the heading", () => {
    show((s) => (s.active_program = null));
    expect(within(document.querySelector<HTMLElement>(".hud-program-live")!).getAllByText("start speed km/h")).toHaveLength(1);
    expect(screen.queryByText(/km\/h$/, { selector: ".hud-btn-program .hud-btn-sub" })).toBeNull();
    for (const p of mock.programs.slice(0, 3)) {
      expect(screen.getByRole("button", { name: `${p.name} ${firstStepLine(p)}` })).toBeInTheDocument();
    }
  });

  it("offers the programs picked in System, Desk, in that order", () => {
    const [a, b, c, d] = mock.programs;
    show((s) => {
      s.active_program = null;
      s.seated.program_ids = [d.id, a.id];
    });
    const names = [...document.querySelectorAll(".hud-program-live .hud-btn-program-name")].map((n) => n.textContent);
    expect(names).toEqual([d.name, a.name]);
    expect(screen.queryByRole("button", { name: new RegExp(`^${b.name} `) })).toBeNull();
    expect(screen.queryByRole("button", { name: new RegExp(`^${c.name} `) })).toBeNull();
  });

  it("reads still for a program whose first step stands", () => {
    const p = structuredClone(mock.programs[0]);
    p.steps = [{ ...p.steps[0], speed_kmh: 0 }];
    expect(firstStepLine(p)).toBe("still");
    p.steps = [{ ...p.steps[0], speed_kmh: 3 }];
    expect(firstStepLine(p)).toBe("3.0");
  });
});

/** The words laid in one swap cell, shown or not. */
const swapWords = swapWordings;

describe("HUD controls keep one place in every program state", () => {
  const running = (s: AppSnapshot) => {
    s.deck.status = "Running";
    s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: false, wait: null };
  };
  const waiting = (s: AppSnapshot) => {
    s.deck.status = "Paused";
    s.active_program = { ...structuredClone(mock.active_program!), paused: true, wait: "rest_complete" };
    // The first 30 s of the wait, while the prompt holds the whole panel.
    s.hud_go_hold = true;
  };

  it("lays the RUN PROGRAM grid unseen under a running program, and a blank running program under the grid", () => {
    const { unmount } = show(running);
    const grid = document.querySelector(".hud-program-grid");
    expect(grid).toHaveClass("hud-reserve");
    expect(grid).toHaveAttribute("aria-hidden", "true");
    expect(screen.queryByRole("button", { name: new RegExp(`^${mock.programs[0].name}`, "i") })).toBeNull();
    expect(document.querySelector(".hud-program-run.hud-reserve")).not.toBeNull();
    unmount();
    show((s) => (s.active_program = null));
    expect(document.querySelector(".hud-program-live .hud-program-grid")).not.toHaveClass("hud-reserve");
    expect(document.querySelector(".hud-program-run.hud-reserve")).not.toBeNull();
  });

  it("keeps the status row's unseen copy in the cell only while it is reserved, so its room sits at the block's foot", () => {
    const held = () => document.querySelectorAll(".hud-program-held > .hud-status-row").length;
    const { unmount } = show((s) => {
      s.hud.anchor = "bottom_right";
      s.active_program = null;
    });
    expect(held()).toBe(1);
    // The live row folds away with nothing to say; the copy holds every line, unseen.
    expect(document.querySelector(".hud-program-held")).toHaveClass("hud-reserve");
    expect(document.querySelector(".hud-program-held .hud-status-reserve")?.children.length).toBeGreaterThan(1);
    unmount();
    show((s) => {
      s.hud.anchor = "top_right";
      s.active_program = null;
    });
    expect(held()).toBe(0);
  });

  it("keeps the programs module's tallest height only while the panel grows upward", () => {
    const { unmount } = show((s) => (s.hud.anchor = "bottom_right"));
    expect(document.querySelector(".hud-program-stack")).toHaveClass("is-reserved");
    unmount();
    // In a top corner the module sits under every control: only the panel's foot moves.
    show((s) => (s.hud.anchor = "top_right"));
    expect(document.querySelector(".hud-program-stack")).not.toHaveClass("is-reserved");
  });

  it("gives the main button every wording it takes, HOLD and GO included, so its size never changes", () => {
    const words = (patch: (s: AppSnapshot) => void) => {
      const { unmount } = show(patch);
      const engage = document.querySelector(".hud-transport .hud-btn-main");
      const hold = document.querySelector(".hud-program-run:not(.hud-reserve) .hud-auto-actions .hud-btn-hold");
      const out = {
        engage: swapWords(engage?.querySelector(".swap") ?? null),
        engageSub: swapWords(engage?.querySelector(".hud-btn-sub") ?? null),
        hold: swapWords(hold?.querySelector(".swap") ?? null),
        holdSub: swapWords(hold?.querySelector(".hud-btn-sub") ?? null),
      };
      unmount();
      return out;
    };
    const a = words(running);
    expect(a.engage).toEqual([...ENGAGE_WORDS]);
    expect(a.engageSub).toEqual(expect.arrayContaining(["pause belt", "pause program", "resume program", "start belt", "wake deck first"]));
    // The card leaves HOLD / GO to the main button while the panel shows it.
    expect(a.hold).toEqual([]);
    expect(words(waiting)).toEqual(a);
  });

  it("keeps the minify button's place while a program waits for GO", () => {
    show(waiting);
    expect(screen.getByRole("button", { name: "Minify the HUD" })).toBeDisabled();
  });

  it("keeps room for PULSE_RATE's zone line only while a running program has a zone or pulse step", () => {
    const withSensor = (s: AppSnapshot) => {
      s.hud.widgets = ["HEART_RATE", ...s.hud.widgets];
      s.heart_rate.sensor = { id: "watch", name: "Watch" };
      s.heart_rate.zone = null;
      s.heart_rate.cool_down = null;
    };
    const zoneRoom = () => document.querySelector(".hud-stat .hud-zone.hud-reserve");
    // A program with no heart step: no zone line can come, so no empty lines under HR.
    const plain = show((s) => {
      withSensor(s);
      s.active_program!.steps = s.active_program!.steps.map((step) => ({ ...step, zone: undefined, pulse_end: undefined }));
    });
    expect(zoneRoom()).toBeNull();
    // The chart's room stays: the chart comes with the sensor's first reading.
    expect(document.querySelector(".hud-stat.accent-cyan:first-child [data-testid='hud-spark-reserve']")).not.toBeNull();
    plain.unmount();
    const none = show((s) => {
      withSensor(s);
      s.active_program = null;
    });
    expect(zoneRoom()).toBeNull();
    none.unmount();
    show((s) => {
      withSensor(s);
      const steps = s.active_program!.steps;
      s.active_program!.steps = [{ ...steps[0], zone: { low_pct: 70, high_pct: 80 } }, ...steps.slice(1)];
    });
    expect(zoneRoom()).not.toBeNull();
  });

  it("puts the running strip's program line on the side of the buttons away from the corner, with no room kept for it", () => {
    const order = () =>
      [...document.querySelector(".hud-run-strip")!.children].map((el) =>
        el.classList.contains("hud-run-program") ? "program" : el.classList.contains("hud-strip-row") ? "buttons" : "stats",
      );
    // A bottom corner grows upward: the line goes over the buttons.
    const bottom = show((s) => {
      s.hud_view = "minified";
      s.hud.anchor = "bottom_right";
    });
    expect(order()).toEqual(["stats", "program", "buttons"]);
    bottom.unmount();
    // A top corner grows down: the line goes under them.
    const top = show((s) => {
      s.hud_view = "minified";
      s.hud.anchor = "top_right";
    });
    expect(order()).toEqual(["stats", "buttons", "program"]);
    top.unmount();
    // No program and the belt not paused: no line and no empty room.
    show((s) => {
      s.hud_view = "minified";
      s.hud.anchor = "top_right";
      s.active_program = null;
    });
    expect(document.querySelector(".hud-run-program")).toBeNull();
    expect(order()).toEqual(["stats", "buttons"]);
  });
});

describe("HUD cards and toasts", () => {
  it("gives ATROPHY_WARNING's ENGAGE the cyan ENGAGE has everywhere", () => {
    show((s) => {
      s.seated.show_card = true;
      s.hud_card = "seated";
    });
    expect(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })).toHaveClass("accent-cyan");
  });

  it("splits a toast into whole parts that keep their separators", () => {
    expect(splitSegments("CALL DETECTED // QUIET MODE")).toEqual([
      { text: "CALL DETECTED", sep: "//" },
      { text: "QUIET MODE", sep: "" },
    ]);
    expect(splitSegments("SESSION SAVED · 32:14 · 1.72 km").map((p) => p.sep)).toEqual(["·", "·", ""]);
    expect(splitSegments("WORKDAY IN 30S")).toEqual([{ text: "WORKDAY IN 30S", sep: "" }]);
  });
});

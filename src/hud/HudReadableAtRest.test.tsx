import { act, render, screen } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";
import type { ToastPayload } from "./useToasts";

let current: AppSnapshot | null = null;
vi.mock("../state/useAppState", () => ({ useAppSnapshot: () => current }));

const { snapshot: mock } = await import("../dev/mockBackend");
const { HudApp } = await import("./HudApp");
const { UpdateCard } = await import("./HudCards");
const { dumpTitle } = await import("./status");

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

/** The whole panel with the belt stopped and no program, then `patch`. */
function panel(patch: (s: AppSnapshot) => void = () => {}): AppSnapshot {
  const s = structuredClone(mock);
  s.deck = { ...s.deck, status: "Stopped", speed_kmh: 0 };
  s.active_program = null;
  s.hud_view = "full";
  s.hud = { ...s.hud, idle_mode: "full" };
  patch(s);
  return s;
}

/** Workday's rest is over on a still belt and cycle 4 waits for GO (as `?program=ready`). */
const waiting = (s: AppSnapshot) => {
  s.deck.status = "Paused";
  s.active_program = { ...structuredClone(mock.active_program!), cycle: 4, paused: true, wait: "rest_complete" };
};

// A saved treadmill not linked and not tried yet: the status row says so (a failed try or a
// countdown is the header label's, HudButtonLabels.test.tsx).
const offline = (s: AppSnapshot) => Object.assign(s.connection, { connected: false, has_saved_device: true, link: { state: "idle" } });

const show = (s: AppSnapshot) => {
  current = s;
  return render(<HudApp />);
};

const panelEl = (c: HTMLElement) => c.querySelector(".hud-panel");

describe("HUD panel at rest", () => {
  it("marks the panel resting while the linked belt is still", () => {
    const { container } = show(panel());
    expect(panelEl(container)).toHaveClass("is-resting");
  });

  it("never rests while the link is down", () => {
    const { container } = show(panel(offline));
    expect(panelEl(container)).not.toHaveClass("is-resting");
  });

  it("never rests while a program waits for GO", () => {
    const { container } = show(panel(waiting));
    expect(panelEl(container)).not.toHaveClass("is-resting");
  });

  it("does not rest while the belt runs", () => {
    const { container } = show(panel((s) => (s.deck.status = "Running")));
    expect(panelEl(container)).not.toHaveClass("is-resting");
  });
});

describe("HUD status row placement", () => {
  it("sits under the controls at the program block's top, taking no room while it has nothing to say", () => {
    show(panel((s) => (s.deck.status = "Running")));
    const row = screen.getByTestId("hud-status-row");
    expect(row).toHaveClass("grows-down", "folds", "in-program");
    expect(row.parentElement).toHaveClass("hud-program-live");
    expect(row.parentElement!.firstElementChild).toBe(row);
    const controls = document.querySelector(".hud-transport")!.closest(".hud-module")!;
    expect(controls.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("sits under the controls with no program block too, folding only while the panel grows downward", () => {
    const noPrograms = (anchor: AppSnapshot["hud"]["anchor"]) =>
      panel((s) => {
        s.hud.anchor = anchor;
        s.hud.widgets = s.hud.widgets.filter((w) => w !== "PROGRAMS");
      });
    const first = show(noPrograms("top_right"));
    let row = screen.getByTestId("hud-status-row");
    const controls = () => document.querySelector(".hud-transport")!.closest(".hud-module")!;
    expect(controls().compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(row).toHaveClass("folds");
    first.unmount();
    // In a bottom corner the row keeps its line as the panel's last, so a line that comes moves no control.
    show(noPrograms("bottom_right"));
    row = screen.getByTestId("hud-status-row");
    expect(controls().compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(row).not.toHaveClass("folds");
  });
});

describe("HUD waiting for GO", () => {
  it("keeps one prompt on the program card, with what comes next, NEXT and END", () => {
    show(panel(waiting));
    // The filled GO says to press it, so the headline never adds "// PRESS GO".
    expect(screen.getByText("REST COMPLETE")).toBeInTheDocument();
    expect(screen.queryByText(/PRESS GO/)).toBeNull();
    expect(screen.queryByText("READY")).not.toBeInTheDocument();
    expect(screen.queryByText(/GO starts the belt/)).not.toBeInTheDocument();
    // Engage is the program's GO, lit for the wait; the card shows no second one.
    const gos = screen.getAllByRole("button", { name: "GO start belt" });
    expect(gos).toHaveLength(1);
    expect(gos[0]).toHaveAttribute("title", "Start your belt and carry on with your program.");
    expect(gos[0]).toHaveClass("hud-btn-go");
    expect(screen.getByText(/cycle 4/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "NEXT skip step" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "END end program" })).toBeInTheDocument();
    // The controls keep their layout: Engage reads GO in its own slot, DUMP beside it.
    // The shown word of each button (Engage's other words wait unseen in the same cell).
    const word = (b: Element) => {
      const first = b.childNodes[0];
      return (first instanceof Element ? (first.querySelector(".is-shown") ?? first) : first).textContent?.trim();
    };
    const transport = Array.from(document.querySelectorAll(".hud-transport > button")).map(word);
    expect(transport).toEqual(["GO", "DUMP", "QUIET"]);
    expect(screen.getByRole("button", { name: "QUIET slow down" })).toBeInTheDocument();
  });

  it("keeps Engage's GO when the program card is not pinned", () => {
    show(
      panel((s) => {
        waiting(s);
        s.hud.widgets = s.hud.widgets.filter((w) => w !== "PROGRAMS");
      }),
    );
    expect(screen.getByRole("button", { name: "GO start belt" })).toBeInTheDocument();
  });

  it("drops the toast that repeats the card's prompt, and keeps other toasts", async () => {
    let handler: ((e: { payload: ToastPayload }) => void) | undefined;
    vi.mocked(listen).mockImplementation((event, cb) => {
      if (event === "hud-update") handler = cb as typeof handler;
      return Promise.resolve(() => {});
    });
    try {
      show(panel(waiting));
      await act(async () => {
        handler?.({ payload: { type: "AUTOMATION", message: "REST COMPLETE // PRESS GO", isActionable: false } });
        handler?.({ payload: { type: "STRAVA", message: "UPLOADED" } });
      });
      expect(handler).toBeDefined();
      expect(screen.getAllByText("REST COMPLETE")).toHaveLength(1);
      expect(screen.queryByText("SYS // AUTOMATION")).not.toBeInTheDocument();
      expect(screen.getByText("UPLOADED")).toBeInTheDocument();
    } finally {
      vi.mocked(listen).mockImplementation(() => Promise.resolve(() => {}));
    }
  });
});

describe("HUD controls offline", () => {
  it("says in the status row why they are off, once for the whole panel", () => {
    show(panel(offline));
    const lines = screen.getAllByTestId("hud-offline");
    expect(lines).toHaveLength(1);
    expect(lines[0]).toHaveTextContent("Treadmill offline.");
    expect(lines[0].closest(".hud-status-row")).not.toBeNull();
  });

  it("dims the readings and the program, and keeps END while offline", () => {
    show(
      panel((s) => {
        offline(s);
        s.active_program = structuredClone(mock.active_program);
      }),
    );
    expect(document.querySelector(".hud-panel")).toHaveClass("is-offline");
    expect(document.querySelector(".hud-transport .hud-btn-main")).toBeDisabled();
    expect(screen.getByRole("button", { name: "NEXT skip step" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "END end program" })).toBeEnabled();
  });

  it("keeps the line when the controls are not pinned", () => {
    show(
      panel((s) => {
        offline(s);
        s.hud.widgets = s.hud.widgets.filter((w) => w !== "CONTROLS");
      }),
    );
    expect(screen.getByTestId("hud-offline").closest(".hud-status-row")).not.toBeNull();
  });
});

describe("HUD DUMP tooltip", () => {
  it("says why DUMP is off", () => {
    expect(dumpTitle(panel())).toBe("Your belt is already stopped.");
    expect(dumpTitle(panel((s) => (s.deck.status = "Stopping")))).toBe("Your belt is already stopping.");
    expect(dumpTitle(panel(offline))).toBe("Treadmill not connected.");
    expect(dumpTitle(panel((s) => (s.deck.status = "Running")))).toBe("Stop your belt and end your session.");
  });

  it("gives the running strip's DUMP a tooltip too", () => {
    show(
      panel((s) => {
        s.deck.status = "Running";
        s.hud_view = "minified";
      }),
    );
    expect(screen.getByRole("button", { name: "DUMP end walk" })).toHaveAttribute("title", "Stop your belt and end your session.");
  });
});

describe("HUD update card", () => {
  it("names the button for opening the notes, and the line agrees", () => {
    const s = panel((x) => {
      x.update = { ...x.update, hud_card: true, offer: { version: "1.3.0", notes: "", published: null } };
    });
    render(<UpdateCard snapshot={s} />);
    expect(screen.getByRole("button", { name: "NOTES" })).toHaveAttribute("title", "Open the release notes in the dashboard.");
    // The line names the real button (NOTES) and where Install is: with the release notes.
    expect(screen.getByText("NOTES opens your release notes and INSTALL.")).toBeInTheDocument();
    expect(screen.queryByText(/press Install/)).not.toBeInTheDocument();
    // The version keeps its lower-case v inside the upper-case title.
    expect(screen.getByText("v1.3.0")).toHaveClass("hud-keep-case");
    expect(screen.queryByRole("button", { name: "INSTALL" })).not.toBeInTheDocument();
  });
});

// The HUD glance fixes: lines that keep their number whole, one state word per state, one dim
// for everything the link refuses, and cards laid out text first, actions under it.
import { act, render, screen, within } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";
import type { ToastPayload } from "./useToasts";
import { mockZone } from "../dev/scenarios/hrzone";

let current: AppSnapshot | null = null;
vi.mock("../state/useAppState", () => ({ useAppSnapshot: () => current }));

const { snapshot: mock } = await import("../dev/mockBackend");
const { HudApp } = await import("./HudApp");
const { SeatedCard, UpdateCard } = await import("./HudCards");

beforeAll(() => {
  globalThis.ResizeObserver ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
});

afterEach(() => {
  current = null;
  vi.mocked(listen).mockImplementation(() => Promise.resolve(() => {}));
});

/** The whole panel with Workday walking, then `patch`. */
function panel(patch: (s: AppSnapshot) => void = () => {}) {
  const s = structuredClone(mock);
  s.connection.connected = true;
  s.hud = { ...s.hud, idle_mode: "full", minified: false };
  s.hud_view = "full";
  patch(s);
  current = s;
  return render(<HudApp />);
}

describe("the STASIS clock's word", () => {
  it("says PAUSED for a pause of your belt alone", () => {
    panel((s) => {
      s.deck = { ...s.deck, status: "Paused", speed_kmh: 0, paused_for_s: 200 };
      s.active_program = null;
    });
    expect(screen.getByTestId("hud-stasis-line")).toHaveTextContent("STASIS 3:20 PAUSED");
  });

  it("stands alone while a program waits for GO or is held, which its card says", () => {
    const waiting = panel((s) => {
      s.deck = { ...s.deck, status: "Paused", speed_kmh: 0, paused_for_s: 200 };
      if (s.active_program) Object.assign(s.active_program, { paused: true, wait: "rest_complete" });
    });
    expect(screen.getByTestId("hud-stasis-line")).toHaveTextContent("STASIS 3:20");
    expect(screen.getByTestId("hud-stasis-line")).not.toHaveTextContent("PAUSED");
    waiting.unmount();
    panel((s) => {
      s.deck = { ...s.deck, status: "Paused", speed_kmh: 0, paused_for_s: 200 };
      if (s.active_program) Object.assign(s.active_program, { paused: true, wait: null });
    });
    expect(screen.getByTestId("hud-stasis-line")).not.toHaveTextContent("PAUSED");
  });
});

describe("the program readout", () => {
  it("sets the step's clock apart on the NOW row, the code before it and the cycle on the progress row", () => {
    panel();
    const status = screen.getAllByTestId("hud-run-status")[0];
    expect(status.previousElementSibling).toHaveTextContent("NOW");
    expect(status.querySelector(".hud-now-reading .hud-run-time")).toHaveTextContent("04:12");
    expect(status).toHaveTextContent("WALK 04:12 left");
    expect(document.querySelector(".hud-auto-readout:not(.hud-reserve) [data-testid='hud-progress']")).toHaveTextContent("cycle 3");
  });

  it("starts a lone cycle count at the row's edge, under the name", () => {
    panel();
    const row = () => document.querySelector(".hud-auto-readout:not(.hud-reserve) [data-testid='hud-progress']");
    expect(row()?.querySelector(".hud-progress-steps")).toBeNull();
    expect(row()?.querySelector(".hud-progress-held")).toHaveClass("is-alone");
  });

  it("shows the program's name as saved, and the program's end on the DONE row", () => {
    panel((s) => {
      if (s.active_program) Object.assign(s.active_program, { repeat_every_minutes: null, program_seconds_remaining: 1028 });
    });
    expect(screen.getByText("Workday", { selector: ".is-shown" })).toHaveClass("hud-program-name");
    const done = screen.getByTestId("hud-done");
    expect(done.previousElementSibling).toHaveTextContent("DONE");
    expect(done).toHaveTextContent(/· 18 min left$/);
  });

  it("labels the readout's rows with words for when, none of them a button's word", () => {
    panel((s) => {
      if (s.active_program) Object.assign(s.active_program, { repeat_every_minutes: null, program_seconds_remaining: 1028 });
    });
    const labels = [...document.querySelectorAll(".hud-auto-readout:not(.hud-reserve) .hud-row-label")].map((e) => e.textContent);
    expect(labels).toEqual(["NOW", "THEN", "DONE"]);
  });
});

describe("the link down", () => {
  it("says END ends the program, since nothing reaches your belt", () => {
    panel((s) => {
      s.connection.connected = false;
      s.connection.link = { state: "failed", message: "Treadmill not found." };
    });
    expect(screen.getByRole("button", { name: "END end program" })).toBeEnabled();
  });

  it("dims the readings for NO SIGNAL as for no link, and leaves the controls on", () => {
    const { container } = panel((s) => {
      s.connection.link = { state: "no_data", since_s: 14 };
    });
    expect(container.querySelector(".hud-panel")).toHaveClass("is-stale");
    expect(container.querySelector(".hud-panel")).not.toHaveClass("is-offline");
    expect(screen.getByRole("button", { name: /^HOLD/ })).toBeEnabled();
  });
});

describe("the heart rate zone", () => {
  it("writes the zone word whole while it fits, over the range", () => {
    panel((s) => {
      s.hud.widgets = [...s.hud.widgets, "HEART_RATE"];
      s.heart_rate = { ...s.heart_rate, sensor: { id: "x", name: "Watch" }, bpm: 140, zone: mockZone(133, 152, 140) };
    });
    const zone = screen.getByTestId("hud-zone");
    // The word whole where it fits the cell (FitLine), else its last part; never cut.
    expect(zone.querySelector(".hud-zone-label")).toHaveTextContent(/^ZONE \/\/ LOCKED$/);
    expect(zone).toHaveTextContent("133–152 BPM");
  });
});

describe("the panel's note", () => {
  it("is yellow for a deck that adjusted a target, red for one that refused", () => {
    const adjusted = panel((s) => {
      s.deck.target_note = "DECK_ADJUSTED // 0.6 KM/H -> 0.8 KM/H";
      s.deck.target_note_hint = "The treadmill took 0.8 km/h.";
    });
    expect(screen.getByTestId("hud-note")).toHaveClass("is-warn");
    adjusted.unmount();
    panel((s) => {
      s.deck.target_note = "DECK_REFUSED // 3.5 KM/H, TILT 6.3 %";
      s.deck.target_note_hint = "The treadmill turned down 3.5 km/h.";
    });
    expect(screen.getByTestId("hud-note")).not.toHaveClass("is-warn");
  });
});

describe("cards", () => {
  it("put the sit-too-long card's wake line before its buttons, and dim them while the deck sleeps", () => {
    const s = structuredClone(mock);
    s.connection.connected = true;
    s.deck = { ...s.deck, status: "Stopped", speed_kmh: 0, standby: true };
    s.active_program = null;
    s.seated = { ...s.seated, program_ids: [mock.programs[0].id, mock.programs[1].id] };
    const { container } = render(<SeatedCard snapshot={s} />);
    const card = container.firstElementChild as HTMLElement;
    expect(card).toHaveClass("is-asleep", "hud-card");
    const line = within(card).getByText("Wake your deck first from your treadmill console or remote.");
    const engage = within(card).getByRole("button", { name: "ENGAGE start 3.5 km/h" });
    expect(line.compareDocumentPosition(engage) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // The two programs share one wrap row; ENGAGE and SNOOZE share the action row.
    expect(card.querySelectorAll(".hud-seated-programs button")).toHaveLength(2);
    expect(engage.closest(".hud-card-actions")).not.toBeNull();
  });

  it("put the update card's actions on one row under its text", () => {
    const s = structuredClone(mock);
    s.update = { ...s.update, hud_card: true, offer: { version: "1.3.0", notes: "", published: null } };
    const { container } = render(<UpdateCard snapshot={s} />);
    const actions = container.querySelector(".hud-card > .hud-card-actions");
    expect(actions).not.toBeNull();
    expect(within(actions as HTMLElement).getAllByRole("button").map((b) => b.textContent)).toEqual(["NOTES", "NOT NOW"]);
  });
});

describe("toasts", () => {
  async function toasts(payloads: ToastPayload[]) {
    let handler: ((e: { payload: ToastPayload }) => void) | undefined;
    vi.mocked(listen).mockImplementation((event, cb) => {
      if (event === "hud-update") handler = cb as typeof handler;
      return Promise.resolve(() => {});
    });
    const s = structuredClone(mock);
    s.hud_view = "hidden";
    current = s;
    render(<HudApp />);
    await act(async () => {
      for (const payload of payloads) handler?.({ payload });
    });
  }

  it("keep a time unit in lower case inside an upper-case message", async () => {
    await toasts([{ type: "AUTOMATION", message: "WORKDAY IN 30 s", isActionable: true }]);
    expect(screen.getByText("s", { selector: ".hud-keep-case" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "SKIP REST" }).closest(".hud-card-actions")).not.toBeNull();
  });

  it("give LIGHTS_OUT its plain line", async () => {
    await toasts([{ type: "LIGHTS_OUT", message: "DISPLAY DARK // DECK ASLEEP" }]);
    expect(screen.getByText("SYS // LIGHTS_OUT")).toBeInTheDocument();
    // The same sentence as its setting in System.
    expect(screen.getByText("Your belt stops when your display turns off.")).toHaveClass("hud-plain");
  });

  it("say a start at your treadmill in a plain line, under one codename line", async () => {
    await toasts([{ type: "AUTOMATION", message: "POST-MEAL // GO", plain: "started at your treadmill", isActionable: false }]);
    expect(screen.getByText("started at your treadmill")).toHaveClass("hud-plain");
    expect(screen.queryByText(/DECK START/)).toBeNull();
  });

  it("keep a program's name as saved and its units in lower case", async () => {
    await toasts([
      { type: "AUTOMATION", message: "Workday in 30 s", isActionable: true },
      { type: "STATUS", message: "SESSION SAVED · 32:14 · 1.72\u00a0km · 3.2\u00a0km/h · TODAY 6.20\u00a0km" },
    ]);
    // No upper-casing in CSS either: the message is shown as Rust wrote it.
    expect(screen.getByText(/Workday in 30/)).toBeInTheDocument();
    expect(screen.getByText(/1\.72\skm/)).toBeInTheDocument();
  });
});

import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";

let current: AppSnapshot | null = null;
vi.mock("../state/useAppState", () => ({ useAppSnapshot: () => current }));

const { snapshot: mock } = await import("../dev/mockBackend");
const { HudApp } = await import("./HudApp");
const { engageLabel, engageSub, engageSubs, engageTitle } = await import("./status");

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

/** The panel with the belt stopped and no program, then `patch`. */
function panel(patch: (s: AppSnapshot) => void = () => {}): AppSnapshot {
  const s = structuredClone(mock);
  s.deck = { ...s.deck, status: "Stopped", speed_kmh: 0 };
  s.active_program = null;
  s.hud_view = "full";
  s.hud = { ...s.hud, idle_mode: "full" };
  patch(s);
  return s;
}

const show = (s: AppSnapshot) => {
  current = s;
  return render(<HudApp />);
};

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);

describe("HUD belt buttons", () => {
  it("name what each does in plain words under the codename", () => {
    const { unmount } = show(panel());
    expect(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })).toHaveAttribute("title", "Start your belt.");
    // DUMP is off on a stopped belt, and its tooltip says why.
    expect(screen.getByRole("button", { name: "DUMP end walk" })).toHaveAttribute("title", "Your belt is already stopped.");
    unmount();
    show(panel((s) => (s.deck.status = "Running")));
    expect(screen.getByRole("button", { name: "STASIS pause belt" })).toHaveAttribute("title", "Pause your belt.");
    expect(screen.getByRole("button", { name: "DUMP end walk" })).toHaveAttribute("title", "Stop your belt and end your session.");
  });

  it("covers every state of the main button's line", () => {
    expect(engageSub(panel((s) => (s.deck.status = "Paused")))).toBe("resume belt");
    expect(engageTitle(panel((s) => (s.deck.status = "Paused")))).toBe("Resume your belt.");
    expect(engageSub(panel((s) => (s.connection.start_pending = true)))).toBe("starting");
    const go = panel((s) => {
      s.deck.status = "Paused";
      s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: null };
    });
    expect(engageSub(go)).toBe("resume program");
    expect(engageTitle(go)).toBe("Resume your program.");
    const clocked = panel((s) => {
      s.deck.status = "Paused";
      s.deck.paused_for_s = 200;
    });
    // The STASIS clock has its own place: the plain line still says what a press does.
    expect(engageSub(clocked)).toBe("resume belt");
  });

  it("say the deck must be woken first while it sleeps, on ENGAGE and on GO", () => {
    const wake = "Wake your deck first from your treadmill console or remote.";
    const asleep = panel((s) => (s.deck.standby = true));
    expect(engageSub(asleep)).toBe("wake deck first");
    expect(engageTitle(asleep)).toBe(wake);
    const waiting = panel((s) => {
      s.deck.standby = true;
      s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: "rest_complete" };
    });
    expect(engageSub(waiting)).toBe("wake deck first");
    show(waiting);
    // The main button is the program's GO (the card shows none beside it); the words show once.
    expect(screen.getAllByText("wake deck first")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "GO wake deck first" })).toHaveAttribute("title", wake);
  });

  it("put the wake line on the program card's GO when the panel has no ENGAGE", () => {
    const waiting = panel((s) => {
      s.deck.standby = true;
      s.hud.widgets = s.hud.widgets.filter((w) => w !== "CONTROLS");
      s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: "rest_complete" };
    });
    show(waiting);
    expect(screen.getAllByText("wake deck first")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "GO wake deck first" })).toBeInTheDocument();
  });

  it("start the belt from GO after a wait, in the program card's words", () => {
    const waiting = panel((s) => {
      s.deck.status = "Stopped";
      s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: "rest_complete" };
    });
    expect(engageSub(waiting)).toBe("start belt");
    expect(engageTitle(waiting)).toBe("Start your belt and carry on with your program.");
  });

  it("show GO for the next cycle while a program rests on a still belt", async () => {
    const resting = panel((s) => {
      s.deck.status = "Paused";
      s.active_program = { ...structuredClone(mock.active_program!), phase: "resting", paused: false, wait: null };
    });
    expect(engageLabel(resting)).toBe("GO");
    expect(engageSub(resting)).toBe("start cycle");
    expect(engageTitle(resting)).toBe("End your rest and start your next cycle.");
    // Every line is in the button's room, so it keeps its size.
    expect(engageSubs(resting)).toContain("start cycle");
    // A sleeping deck still says to wake it first.
    const asleep = structuredClone(resting);
    asleep.deck.standby = true;
    expect(engageSub(asleep)).toBe("wake deck first");
    // A rest that carries on a walk by hand: the press pauses the belt, as before.
    const walking = structuredClone(resting);
    walking.deck.status = "Running";
    expect([engageLabel(walking), engageSub(walking)]).toEqual(["STASIS", "pause belt"]);
    // The same toggle_start as ENGAGE, in the programs' yellow.
    show(resting);
    const go = screen.getByRole("button", { name: "GO start cycle" });
    expect(go).toHaveAttribute("title", "End your rest and start your next cycle.");
    expect(go).toHaveClass("accent-yellow");
    vi.mocked(invoke).mockClear();
    await act(async () => fireEvent.click(go));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "toggle_start" } });
  });

  it("label the running program's buttons and give them tooltips", () => {
    show(
      panel((s) => {
        s.deck.status = "Running";
        s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: false, wait: null };
      }),
    );
    // The main button is the program's HOLD, the one pause on the panel.
    expect(screen.getAllByRole("button", { name: "HOLD pause program" })).toHaveLength(1);
    expect(screen.getByRole("button", { name: "HOLD pause program" })).toHaveAttribute("title", "Hold your program.");
    expect(screen.getByRole("button", { name: "NEXT skip step" })).toHaveAttribute("title", "Go to your next step.");
    // END says what your belt does: started on a still belt, it pauses.
    expect(screen.getByRole("button", { name: "END pause belt" })).toHaveAttribute("title", "End your program and pause your belt.");
  });

  it("say NEXT ends the walk on a one-step program", () => {
    show(
      panel((s) => {
        s.deck.status = "Running";
        s.active_program = {
          ...structuredClone(mock.active_program!), phase: "walking", paused: false, wait: null,
          repeat_every_minutes: null, step_index: 0, step_count: 1,
        };
      }),
    );
    expect(screen.getByRole("button", { name: "NEXT end walk" })).toHaveAttribute("title", "End your program, stop your belt and save your walk.");
  });

  it("send HOLD from the main button as the program's pause", async () => {
    show(
      panel((s) => {
        s.deck.status = "Running";
        s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: false, wait: null, end_back_kmh: 3 };
      }),
    );
    expect(screen.getByRole("button", { name: "END set 3.0" })).toHaveAttribute("title", "End your program and go back to 3.0 km/h.");
    vi.mocked(invoke).mockClear();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "HOLD pause program" })));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "program_pause" } });
  });

  it("show GO with resume program while the program is paused", () => {
    show(panel((s) => (s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: null })));
    // The readout heads with PAUSED and the program's name.
    expect(screen.getByText(`PAUSED · ${mock.active_program!.name}`, { selector: ".hud-readout-head *" })).toBeInTheDocument();
    // The main button reads GO; the program row has no second one.
    const go = screen.getAllByRole("button", { name: "GO resume program" });
    expect(go).toHaveLength(1);
    expect(go[0]).toHaveAttribute("title", "Resume your program.");
  });
});

describe("HUD at rest", () => {
  it("turns QUIET off and dims the last walk's stats while the belt is still", () => {
    const { container } = show(
      panel((s) => {
        s.deck.status = "Stopped";
        s.hud.widgets = ["TIMER", "DAILY", "CONTROLS"];
      }),
    );
    expect(screen.getByRole("button", { name: "QUIET slow down" })).toBeDisabled();
    const cells = [...container.querySelectorAll(".hud-stat")];
    expect(cells.map((c) => c.classList.contains("is-still"))).toEqual([true, false]);
    expect(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })).toBeEnabled();
  });
});

describe("HUD program list offline", () => {
  const offline = (state: object, saved = true) =>
    panel((s) => Object.assign(s.connection, { connected: false, has_saved_device: saved, link: state }));

  it("leaves a countdown and its retry to the header's label, which carries the row's sentence", async () => {
    vi.mocked(invoke).mockClear();
    show(offline({ state: "reconnecting", attempt: 1, next_retry_s: 9 }));
    expect(screen.queryByTestId("hud-offline")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "RETRY NOW" })).not.toBeInTheDocument();
    const chip = screen.getByRole("button", { name: "RELINK 9S. Link lost. RELINK in 9 s. Click to reconnect now." });
    expect(chip).toHaveAttribute("title", "Link lost. RELINK in 9 s. Click to reconnect now.");
    await act(async () => fireEvent.click(chip));
    expect(dispatched()).toEqual([{ command: { type: "connect_now" } }]);
  });

  it("leaves a failed try to the header's label, and keeps CONNECT with Bluetooth off", () => {
    const { unmount } = show(offline({ state: "failed", message: "Treadmill not found." }));
    expect(screen.queryByTestId("hud-offline")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "NO_CARRIER. Treadmill offline. Treadmill not found. Click to reconnect now." })).toBeInTheDocument();
    unmount();
    show(offline({ state: "adapter_unavailable" }));
    expect(screen.getByTestId("hud-offline")).toHaveTextContent("Bluetooth off.");
    expect(screen.getByRole("button", { name: "CONNECT" })).toBeInTheDocument();
  });

  it("shows a refused retry from the header's label as the panel's note", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    vi.spyOn(console, "error").mockImplementationOnce(() => {});
    show(offline({ state: "failed", message: "Treadmill not found." }));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /^NO_CARRIER\./ })));
    expect(screen.getByTestId("hud-note")).toHaveTextContent("TREADMILL NOT CONNECTED");
  });

  it("opens the dashboard's connect dialog when no treadmill is saved", async () => {
    vi.mocked(invoke).mockClear();
    show(offline({ state: "idle" }, false));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "CONNECT" })));
    expect(dispatched()).toEqual([{ command: { type: "open_connect_dialog" } }]);
  });

  it("offers no Connect while a link is being made, and shows nothing when linked", () => {
    const { unmount } = show(offline({ state: "connecting", attempt: 1, of: 3 }));
    expect(screen.getByTestId("hud-offline")).toHaveTextContent("Linking, try 1 of 3.");
    expect(screen.queryByRole("button", { name: "CONNECT" })).not.toBeInTheDocument();
    unmount();
    show(panel());
    expect(screen.queryByTestId("hud-offline")).not.toBeInTheDocument();
  });
});

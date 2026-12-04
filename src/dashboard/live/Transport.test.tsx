import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { describe, expect, it, vi } from "vitest";
import type { AppSnapshot, StartPress } from "../../ipc";

const { snapshot: mock } = await import("../../dev/mockBackend");
const { Transport } = await import("./Transport");

function show(patch: (s: AppSnapshot) => void) {
  const s = structuredClone(mock);
  s.active_program = null;
  patch(s);
  return render(<Transport s={s} />);
}

describe("Transport belt buttons", () => {
  it("say what each does in plain words under the codename", () => {
    const stopped = show((s) => (s.deck = { ...s.deck, status: "Stopped", speed_kmh: 0 }));
    expect(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Dump end walk" })).toBeInTheDocument();
    stopped.unmount();
    const paused = show((s) => (s.deck = { ...s.deck, status: "Paused", speed_kmh: 0 }));
    expect(screen.getByRole("button", { name: "RE-JACK resume belt" })).toBeInTheDocument();
    paused.unmount();
    show((s) => (s.deck = { ...s.deck, status: "Running", speed_kmh: 3 }));
    expect(screen.getByRole("button", { name: "STASIS pause belt" })).toBeInTheDocument();
  });

  it("keeps Re-jack's plain line while the STASIS clock counts (Velocity has the clock)", () => {
    show((s) => (s.deck = { ...s.deck, status: "Paused", speed_kmh: 0, paused_for_s: 3909 }));
    expect(screen.getByRole("button", { name: "RE-JACK resume belt" })).toBeInTheDocument();
    expect(screen.queryByText("1h05")).toBeNull();
  });

  it("reads GO with resume on a paused program", () => {
    show((s) => {
      s.deck = { ...s.deck, status: "Paused", speed_kmh: 0 };
      s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: null };
    });
    expect(screen.getByRole("button", { name: "GO resume program" })).toBeInTheDocument();
  });

  // Colour roles (#391): STASIS is cyan like ENGAGE; DUMP has its own magenta outline and stop square.
  it("keeps STASIS cyan and gives DUMP its own look", () => {
    show((s) => (s.deck = { ...s.deck, status: "Running", speed_kmh: 3 }));
    const stasis = screen.getByRole("button", { name: "STASIS pause belt" });
    expect(stasis.className).toContain("text-neon-cyan");
    expect(stasis.className).not.toContain("magenta");
    const dump = screen.getByRole("button", { name: "Dump end walk" });
    expect(dump.className).toContain("border-2");
    expect(dump.className).toContain("border-neon-magenta");
    expect(dump.querySelector(".bg-current")).not.toBeNull();
  });

  // #385: a start a program's GO (or the HUD's sit-too-long card) made shows under that control, so
  // Engage never repeats it.
  it("shows its own start failure but not one a program's GO or the HUD card made", () => {
    const failed = (s: AppSnapshot, press: StartPress) => {
      s.deck = { ...s.deck, status: "Stopped", speed_kmh: 0 };
      s.connection = {
        ...s.connection,
        start_pending: false,
        start_press: press,
        start_result: { ok: false, message: "The treadmill didn't respond.", at_ms: 1 },
      };
    };
    const own = show((s) => failed(s, "engage"));
    expect(screen.getByText("The treadmill didn't respond.")).toBeInTheDocument();
    own.unmount();
    for (const press of ["program_go", "seated_engage"] as const) {
      const other = show((s) => failed(s, press));
      expect(screen.queryByText("The treadmill didn't respond.")).toBeNull();
      other.unmount();
    }
  });

  it("leaves the waiting line to GO while GO's start is in flight", () => {
    show((s) => {
      s.deck = { ...s.deck, status: "Paused", speed_kmh: 0 };
      s.connection = { ...s.connection, start_pending: true, start_press: "program_go", start_result: null };
    });
    expect(screen.queryByText("Waiting for your treadmill to start…")).toBeNull();
    // Held and reading WAKING… as on the HUD, so a second start is never sent over GO's.
    expect(screen.getByRole("button", { name: "WAKING… starting" })).toBeDisabled();
  });

  // As on the HUD: one pause while a program walks, in the programs' yellow, sending the program's pause.
  it("is the program's HOLD while a program walks a moving belt", async () => {
    vi.mocked(invoke).mockClear();
    show((s) => {
      s.deck = { ...s.deck, status: "Running", speed_kmh: 3 };
      s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: false, wait: null };
    });
    const hold = screen.getByRole("button", { name: "HOLD pause program" });
    expect(hold.className).toContain("text-neon-yellow");
    expect(hold.className).not.toContain("text-neon-cyan");
    await act(async () => fireEvent.click(hold));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "program_pause" } });
  });

  it("stays STASIS on a program's rest, which walks no step", () => {
    show((s) => {
      s.deck = { ...s.deck, status: "Running", speed_kmh: 3 };
      s.active_program = { ...structuredClone(mock.active_program!), phase: "resting", paused: false, wait: null };
    });
    expect(screen.getByRole("button", { name: "STASIS pause belt" })).toBeInTheDocument();
  });

  it("is the one GO, lit, while a program waits for GO to start the belt", () => {
    show((s) => {
      s.deck = { ...s.deck, status: "Stopped", speed_kmh: 0 };
      s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: "rest_complete" };
    });
    const go = screen.getByRole("button", { name: "GO start belt" });
    expect(go.className).toContain("bg-neon-yellow ");
    expect(go.className).not.toContain("text-neon-cyan");
  });

  it("stacks the offline line and the belt buttons in one cell, so nothing under it jumps", () => {
    const offline = show((s) => (s.connection = { ...s.connection, connected: false }));
    const connect = screen.getByRole("button", { name: "Connect" });
    // The belt buttons hold their room unseen, hidden from screen readers and the tab order.
    expect(screen.queryByRole("button", { name: /^Dump/ })).toBeNull();
    const dump = screen.getByText("Dump").closest("[aria-hidden]");
    expect(dump).toHaveClass("invisible");
    expect(dump?.parentElement).toBe(connect.closest(".hacker-panel")?.parentElement?.parentElement);
    offline.unmount();
    show((s) => (s.deck = { ...s.deck, status: "Running", speed_kmh: 3 }));
    expect(screen.getByRole("button", { name: "Dump end walk" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Connect" })).toBeNull();
  });
});

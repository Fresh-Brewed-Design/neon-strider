import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, StartPress } from "../ipc";

const { snapshot: mock } = await import("../dev/mockBackend");
const { SeatedCard } = await import("./HudCards");

/** The mock, idle for 63 minutes with the belt still, then `patch`. */
function seated(patch: (s: AppSnapshot) => void = () => {}): AppSnapshot {
  const s = structuredClone(mock);
  s.deck = { ...s.deck, status: "Stopped", speed_kmh: 0 };
  s.active_program = null;
  s.seated = { ...s.seated, show_card: true, seated_minutes: 63, program_ids: s.programs.slice(0, 3).map((p) => p.id) };
  patch(s);
  return s;
}

const offline = (s: AppSnapshot) => (s.connection.connected = false);
const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);
const buttons = () => screen.getAllByRole("button").map((b) => b.textContent);

beforeEach(() => vi.mocked(invoke).mockClear());

describe("SeatedCard", () => {
  it("says the belt has been idle; only the plain line under ATROPHY_WARNING names sitting", () => {
    const { container } = render(<SeatedCard snapshot={seated()} />);
    expect(screen.getByText("63 min idle")).toBeInTheDocument();
    expect(screen.getByText("ATROPHY_WARNING")).toBeInTheDocument();
    // The card's name and its plain line are Fresh Brewed Design's (#392).
    screen.getByText("sit-too-long reminder").remove();
    expect(container.textContent).not.toMatch(/seat|sitting|\bsit\b|\bsat\b/i);
  });

  it("puts the programs in the configured order, then one action row: SNOOZE, then ENGAGE with its plain line", () => {
    const s = seated((x) => (x.seated.program_ids = [3, 1]));
    const { container } = render(<SeatedCard snapshot={s} />);
    const names = (id: number) => s.programs.find((p) => p.id === id)!.name;
    expect(buttons()).toEqual([names(3), names(1), "SNOOZE wait 15 min", "ENGAGE start 3.5 km/h"]);
    // The programs share one wrap row; the two actions share one row under them.
    expect(container.querySelectorAll(".hud-seated-programs button")).toHaveLength(2);
    const row = container.querySelector<HTMLElement>(".hud-card-actions")!;
    expect(within(row).getAllByRole("button").map((b) => b.textContent)).toEqual(["SNOOZE wait 15 min", "ENGAGE start 3.5 km/h"]);
    expect(screen.getByText("63 min idle")).toBeInTheDocument();
    expect(screen.queryByText(/DISMISS|LATER/)).not.toBeInTheDocument();
  });

  it("each button sends one command, ENGAGE its own", async () => {
    const s = seated();
    render(<SeatedCard snapshot={s} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: s.programs[0].name })));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "SNOOZE wait 15 min" })));
    expect(dispatched()).toEqual([
      { command: { type: "seated_engage" } },
      { command: { type: "seated_start", id: s.programs[0].id } },
      { command: { type: "seated_snooze" } },
    ]);
  });

  it("with no programs, still offers ENGAGE", () => {
    render(<SeatedCard snapshot={seated((x) => (x.seated.program_ids = []))} />);
    expect(buttons()).toEqual(["SNOOZE wait 15 min", "ENGAGE start 3.5 km/h"]);
    expect(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })).toBeEnabled();
  });

  it("with the treadmill off, ENGAGE waits and the line says why; programs can still be queued", () => {
    render(<SeatedCard snapshot={seated(offline)} />);
    expect(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })).toBeDisabled();
    expect(screen.getByText("Treadmill offline. Turn on your treadmill or queue a program.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: mock.programs[0].name })).toBeEnabled();
  });

  it("with the treadmill off and no programs, says to switch it on", () => {
    render(<SeatedCard snapshot={seated((x) => (offline(x), (x.seated.program_ids = [])))} />);
    expect(screen.getByText("Treadmill offline. Turn on your treadmill to engage.")).toBeInTheDocument();
  });

  it("says nothing extra while linked", () => {
    const { container } = render(<SeatedCard snapshot={seated()} />);
    expect(container.querySelector(".hud-sub")).toBeNull();
  });

  it("marks a queued program and says when it starts", () => {
    const s = seated((x) => (offline(x), (x.seated.pending_program_id = x.programs[1].id)));
    render(<SeatedCard snapshot={s} />);
    expect(screen.getByRole("button", { name: s.programs[1].name })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText(`${s.programs[1].name} starts when your treadmill is on.`)).toBeInTheDocument();
  });

  it("shows its own refused start (deck asleep) right under the buttons", () => {
    const message = "Wake your deck first from your treadmill console or remote.";
    render(
      <SeatedCard
        snapshot={seated((x) => {
          x.deck.standby = true;
          x.connection.start_press = "seated_engage";
          x.connection.start_result = { ok: false, message, at_ms: 1 };
        })}
      />,
    );
    const card = screen.getAllByRole("alert")[0];
    expect(within(card).getByText(message)).toBeInTheDocument();
    // The refusal is the standing hint's own sentence, shown once.
    expect(within(card).getAllByText(message)).toHaveLength(1);
  });

  it("says once that the deck must be woken first while it sleeps, before any press", async () => {
    const s = seated((x) => (x.deck.standby = true));
    render(<SeatedCard snapshot={s} />);
    const wake = "Wake your deck first from your treadmill console or remote.";
    expect(screen.getAllByText(wake)).toHaveLength(1);
    // The card's line says it for every button: none repeats it under its own name.
    expect(screen.queryByText("wake deck first")).not.toBeInTheDocument();
    const engage = screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" });
    expect(engage).toBeEnabled();
    expect(engage).toHaveAttribute("title", wake);
    for (const id of s.seated.program_ids) {
      const name = s.programs.find((p) => p.id === id)!.name;
      expect(screen.getByRole("button", { name })).toBeEnabled();
    }
    // The press sends what it always does; Rust refuses it with the same words.
    await act(async () => fireEvent.click(engage));
    expect(dispatched()).toEqual([{ command: { type: "seated_engage" } }]);
  });

  it("shows no wake line while the deck is awake", () => {
    render(<SeatedCard snapshot={seated()} />);
    expect(screen.queryByText("wake deck first")).not.toBeInTheDocument();
  });

  it("shows a rejected ENGAGE inside the card", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("The treadmill is offline");
    vi.spyOn(console, "error").mockImplementationOnce(() => {});
    render(<SeatedCard snapshot={seated()} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "ENGAGE start 3.5 km/h" })));
    expect(screen.getByText("SYS // THE TREADMILL IS OFFLINE")).toBeInTheDocument();
  });

  // #403: the card shows only a start its own ENGAGE made (`start_press`), never one from elsewhere.
  describe("a failed start", () => {
    const failed = (press: StartPress) => (s: AppSnapshot) => {
      s.connection.start_press = press;
      s.connection.start_result = { ok: false, message: "No answer from the belt", at_ms: 1 };
    };

    it("does not show a GO failure", () => {
      render(<SeatedCard snapshot={seated(failed("program_go"))} />);
      expect(screen.queryByText(/No answer/)).not.toBeInTheDocument();
    });

    it("does not show an Engage failure from the dashboard or the panel", () => {
      render(<SeatedCard snapshot={seated(failed("engage"))} />);
      expect(screen.queryByText(/No answer/)).not.toBeInTheDocument();
    });

    it("shows the failure of its own ENGAGE", () => {
      render(<SeatedCard snapshot={seated(failed("seated_engage"))} />);
      expect(screen.getByText(/No answer/)).toBeInTheDocument();
    });
  });
});

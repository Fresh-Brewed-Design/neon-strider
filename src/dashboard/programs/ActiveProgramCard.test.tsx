import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../../ipc";
import { wholeText } from "../../test/swapText";


let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(select: (s: AppSnapshot) => T) => (current ? select(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { ActiveProgramCard } = await import("./ActiveProgramCard");

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("ActiveProgramCard step line", () => {
  it("shows the speed beside the label so the step line keeps its time left", () => {
    current!.active_program = {
      ...current!.active_program!,
      phase: "walking",
      wait: null,
      paused: false,
      speed_kmh: 6,
      incline_pct: 5,
    };
    render(<ActiveProgramCard />);
    const label = screen.getByTestId("program-label-line");
    expect(label).toHaveTextContent("6.0 km/h · 5.0%");
    // It may wrap at its separator, the speed never apart from its unit.
    expect(label.lastElementChild!.textContent).toContain("6.0\u00a0km/h");
    expect(label.lastElementChild).not.toHaveClass("whitespace-nowrap");
    expect(screen.getByText(/left/)).not.toHaveTextContent("km/h");
  });
});

describe("ActiveProgramCard DONE", () => {
  it("shows the program's end and time left under the HUD's DONE label, beside the NOW line", () => {
    current!.active_program = { ...current!.active_program!, paused: false, wait: null, program_seconds_remaining: 1390 };
    render(<ActiveProgramCard />);
    const line = screen.getByTestId("program-time-left");
    // The end time stays whole; the dot between the two goes where the line wraps (`Joined`).
    expect(line.textContent).toMatch(/^DONE\d{1,2}:\d{2}.* · 24.min.left$/);
    expect(screen.getByTestId("program-now").firstElementChild).toHaveTextContent("NOW");
    expect(screen.getByText(wholeText(/cycle 3/))).toBeInTheDocument();
  });

  it("puts NOW and DONE in one label and value grid, so both values start at one edge", () => {
    current!.active_program = { ...current!.active_program!, paused: true, wait: "hold_complete", program_seconds_remaining: 420 };
    render(<ActiveProgramCard />);
    const now = screen.getByTestId("program-now");
    const done = screen.getByTestId("program-time-left");
    // Each row's label and value are the grid's own cells (display: contents), label first.
    expect(done.parentElement).toBe(now.parentElement);
    expect(now.parentElement).toHaveClass("grid", "grid-cols-[auto_minmax(0,1fr)]");
    for (const row of [now, done]) {
      expect(row).toHaveClass("contents");
      expect(row.children).toHaveLength(2);
    }
    expect(now.lastElementChild).toHaveTextContent(/cycle 3/);
  });

  it("shows only the time left while paused", () => {
    current!.active_program = { ...current!.active_program!, paused: true, wait: null, program_seconds_remaining: 1390 };
    render(<ActiveProgramCard />);
    expect(screen.getByTestId("program-time-left").textContent).toMatch(/^DONE24.min.left$/);
  });

  it("shows nothing when the program has no fixed end", () => {
    current!.active_program = { ...current!.active_program!, program_seconds_remaining: null };
    render(<ActiveProgramCard />);
    expect(screen.queryByTestId("program-time-left")).toBeNull();
  });
});

describe("ActiveProgramCard buttons", () => {
  it("show a rejected End in the card, under the buttons", async () => {
    current!.active_program = { ...current!.active_program!, paused: false, wait: null };
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    render(<ActiveProgramCard />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /^END/ })));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "program_end" } });
    expect(within(screen.getByRole("alert")).getByText("Treadmill not connected")).toBeInTheDocument();
  });

  it("show a rejected GO in the card", async () => {
    current!.active_program = { ...current!.active_program!, paused: true, wait: "rest_complete" };
    vi.mocked(invoke).mockRejectedValueOnce("No program is running");
    render(<ActiveProgramCard />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "GO start belt" })));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "program_resume" } });
    expect(screen.getAllByRole("alert").map((n) => n.textContent)).toContain("No program is running");
  });
});

describe("ActiveProgramCard view switch", () => {
  it("offers MAP and STATS as a two-way switch, apart from the program's buttons", () => {
    const onToggle = vi.fn();
    current!.active_program = { ...current!.active_program!, paused: false, wait: null };
    render(<ActiveProgramCard stepMap={{ open: true, onToggle }} />);
    const view = screen.getByRole("group", { name: "Step map or stats" });
    expect(within(view).getByRole("button", { name: /map/i })).toHaveAttribute("aria-pressed", "true");
    expect(within(view).getByRole("button", { name: /stats/i })).toHaveAttribute("aria-pressed", "false");
    // HOLD, NEXT and END share a row; the switch is not in it.
    const hold = screen.getByRole("button", { name: /hold/i });
    // Its plain words say it pauses the program, not the belt.
    expect(hold).toHaveAccessibleName("HOLD pause program");
    expect(hold.parentElement!.contains(view)).toBe(false);
    expect(hold.parentElement).toContainElement(screen.getByRole("button", { name: "NEXT skip step" }));

    fireEvent.click(within(view).getByRole("button", { name: /map/i }));
    expect(onToggle).not.toHaveBeenCalled();
    fireEvent.click(within(view).getByRole("button", { name: /stats/i }));
    expect(onToggle).toHaveBeenCalledOnce();
  });

  it("shows no switch on the Programs page", () => {
    render(<ActiveProgramCard />);
    expect(screen.queryByRole("group", { name: "Step map or stats" })).toBeNull();
  });
});

// #385: GO waits for the deck like Engage, and its failure shows under GO.
describe("ActiveProgramCard GO", () => {
  const NO_ANSWER = "The treadmill didn't respond.";
  const waiting = () => {
    current!.active_program = { ...current!.active_program!, phase: "walking", paused: true, wait: "rest_complete" };
    current!.deck = { ...current!.deck, status: "Paused", speed_kmh: 0 };
  };

  it("shows the deck's later failure under GO", async () => {
    waiting();
    const view = render(<ActiveProgramCard />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /GO/ }));
    });
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "program_resume" } });
    // Rust takes the start: GO waits for the deck.
    current = { ...current!, connection: { ...current!.connection, start_pending: true, start_press: "program_go", start_result: null } };
    view.rerender(<ActiveProgramCard />);
    expect(screen.getByText("Waiting for your treadmill to start…")).toBeInTheDocument();
    // The deck never answers.
    current = {
      ...current!,
      connection: {
        ...current!.connection,
        start_pending: false,
        start_result: { ok: false, message: NO_ANSWER, at_ms: Date.now() + 1000 },
      },
    };
    view.rerender(<ActiveProgramCard />);
    expect(screen.getByText(NO_ANSWER)).toBeInTheDocument();
  });

  it("leaves an Engage failure to Engage", () => {
    waiting();
    current!.connection = {
      ...current!.connection,
      start_pending: false,
      start_press: "engage",
      start_result: { ok: false, message: NO_ANSWER, at_ms: 1 },
    };
    render(<ActiveProgramCard />);
    expect(screen.queryByText(NO_ANSWER)).toBeNull();
  });
});

describe("ActiveProgramCard PASS (#428)", () => {
  it("offers Pass on a repeating program and sends the command", async () => {
    current!.active_program = { ...current!.active_program!, repeat_every_minutes: 30, paused: true, wait: "rest_complete" };
    render(<ActiveProgramCard />);
    const pass = screen.getByRole("button", { name: /^PASS/ });
    expect(pass).toHaveAttribute("title", "Skip one cycle and keep your schedule.");
    await act(async () => fireEvent.click(pass));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "program_pass" } });
  });

  it("leaves Pass off a program that does not repeat", () => {
    current!.active_program = { ...current!.active_program!, repeat_every_minutes: null };
    render(<ActiveProgramCard />);
    expect(screen.queryByRole("button", { name: /^PASS/ })).toBeNull();
  });

  it("shows a refused Pass under the buttons", async () => {
    current!.active_program = { ...current!.active_program!, repeat_every_minutes: 30 };
    vi.mocked(invoke).mockRejectedValueOnce("PASS needs a program that repeats.");
    render(<ActiveProgramCard />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /^PASS/ })));
    expect(within(screen.getByRole("alert")).getByText("PASS needs a program that repeats.")).toBeInTheDocument();
  });

  it("says what the press did under the buttons while the rest runs", () => {
    current!.active_program = {
      ...current!.active_program!,
      repeat_every_minutes: 30,
      phase: "resting",
      paused: false,
      wait: null,
      pass_note: { label: "CYCLE 4 PASSED", sentence: "Cycle 4 passed. Cycle 5 stays on schedule." },
    };
    render(<ActiveProgramCard />);
    expect(screen.getByTestId("program-pass-note")).toHaveTextContent("Cycle 4 passed. Cycle 5 stays on schedule.");
  });

  it("shows no note without a pass", () => {
    current!.active_program = { ...current!.active_program!, repeat_every_minutes: 30, phase: "resting", pass_note: undefined };
    render(<ActiveProgramCard />);
    expect(screen.queryByTestId("program-pass-note")).toBeNull();
  });
});

describe("ActiveProgramCard sweep (STYLE.md rules 3 and 5)", () => {
  it("draws NEXT and PASS as the programs' yellow and END as a magenta outline at the HUD's weight", () => {
    current!.active_program = { ...current!.active_program!, paused: false, wait: null, repeat_every_minutes: 30 };
    render(<ActiveProgramCard />);
    for (const name of [/^NEXT/, /^PASS/]) {
      const b = screen.getByRole("button", { name });
      expect(b.className).toContain("text-neon-yellow");
      expect(b.className).toContain("border-neon-yellow/60");
    }
    const end = screen.getByRole("button", { name: /^END/ });
    expect(end.className).toContain("border-neon-magenta/60");
    expect(end.className).toContain("bg-neon-magenta/[0.08]");
  });

  it("drops the HUD's // PRESS GO from the wait headline: the filled GO says it", () => {
    current!.active_program = { ...current!.active_program!, paused: true, wait: "rest_complete" };
    render(<ActiveProgramCard />);
    expect(screen.getByText("REST COMPLETE")).toBeInTheDocument();
    expect(screen.queryByText(/PRESS GO/)).toBeNull();
  });

  it("says the treadmill is offline in place of RUNNING, dimmed", () => {
    current!.connection.connected = false;
    current!.active_program = { ...current!.active_program!, paused: false, wait: null };
    render(<ActiveProgramCard />);
    expect(screen.getByText("Treadmill offline")).toBeInTheDocument();
    expect(screen.queryByText("Program running")).toBeNull();
    expect(screen.getByTestId("program-head")).toHaveClass("opacity-45");
  });
});

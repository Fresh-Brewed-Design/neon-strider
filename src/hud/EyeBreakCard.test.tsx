import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";
import { wholeText } from "../test/swapText";

const { snapshot: mock } = await import("../dev/mockBackend");
const { EyeBreakCard } = await import("./HudCards");

function withEye(patch: Partial<AppSnapshot["eye_break"]>): AppSnapshot {
  const s = structuredClone(mock);
  s.eye_break = { ...s.eye_break, enabled: true, ...patch };
  return s;
}

const sent = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, a]) => a);

beforeEach(() => vi.mocked(invoke).mockClear());

describe("EyeBreakCard", () => {
  it("warns ahead of a break", () => {
    render(<EyeBreakCard snapshot={withEye({ phase: "upcoming", remaining_s: 48 })} />);
    expect(screen.getByText("OCULAR_IMPLANT")).toBeInTheDocument();
    expect(screen.getByText(wholeText("COOLDOWN in 48 s"))).toBeInTheDocument();
  });

  it("says a break set for the program's rest pauses nothing", () => {
    const s = withEye({ phase: "upcoming", remaining_s: 30, at_rest: true });
    s.deck.status = "Running";
    render(<EyeBreakCard snapshot={s} />);
    expect(
      screen.getByText("Finish what you are typing, then look away. Your eye break starts at your program's rest."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/The belt will pause/)).toBeNull();
  });

  it("says a break moved earlier to fit the program's rest", () => {
    render(
      <EyeBreakCard snapshot={withEye({ phase: "upcoming", remaining_s: 52, at_rest: true, moved_to_rest: true })} />,
    );
    expect(screen.getByText(wholeText("COOLDOWN in 52 s"))).toBeInTheDocument();
    expect(
      screen.getByText("Finish what you are typing, then look away. Your eye break moved earlier to fit your program's rest."),
    ).toBeInTheDocument();
  });

  it("shows a break waiting for the walk to end, with the clock time of the pause", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 10, 29, 10, 22, 30));
    const s = withEye({ phase: "waiting", remaining_s: 492 });
    s.deck.status = "Running";
    render(<EyeBreakCard snapshot={s} />);
    vi.useRealTimers();
    const at = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" })
      .format(new Date(2026, 10, 29, 10, 30, 42))
      .replace(/ /g, String.fromCharCode(160));
    expect(screen.getByText("OCULAR_IMPLANT // DEFERRED")).toBeInTheDocument();
    // Exact text: the locale's own no-break spaces in the time stay as they are.
    expect(screen.getByText(`Your belt pauses for your eye break at ${at}.`, { normalizer: (t) => t })).toBeInTheDocument();
    expect(screen.queryByText(/once your belt stops/)).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "SKIP BREAK" })));
    expect(sent()).toEqual([{ command: { type: "eye_break_skip" } }]);
  });

  it("says no tones play while the microphone is in use", () => {
    render(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 30, blink: "close", sound: true, silent: true })} />);
    expect(screen.getByText("No tones while your microphone is on.")).toBeInTheDocument();
    expect(screen.queryByText("Two rising tones end the break.")).toBeNull();
  });

  it("counts down a break and SKIP sends one command", async () => {
    render(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 72 })} />);
    expect(screen.getByText("OCULAR_IMPLANT // COOLDOWN")).toBeInTheDocument();
    expect(screen.getByText(wholeText("72 s"))).toBeInTheDocument();
    expect(screen.getByText("Look away from your screen.")).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "SKIP BREAK" })));
    expect(sent()).toEqual([{ command: { type: "eye_break_skip" } }]);
  });

  it("shows each guided blink step as text, under the countdown in size, with no line repeating it", () => {
    const { rerender } = render(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 72, blink: "close", sound: false })} />);
    expect(screen.getByText("SHUTTER // CLOSE")).toBeInTheDocument();
    expect(screen.queryByText(/Close your eyes/)).toBeNull();
    rerender(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 70, blink: "squeeze", sound: false })} />);
    expect(screen.getByText("SHUTTER // SQUEEZE")).toBeInTheDocument();
    expect(screen.queryByText(/Squeeze your eyelids/)).toBeNull();
    rerender(
      <EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 68, blink: "open", holds_belt: true, sound: false })} />,
    );
    expect(screen.getByText("SHUTTER // OPEN")).toBeInTheDocument();
    expect(screen.getByText("Your belt is paused.")).toBeInTheDocument();
  });

  it("keeps one line under the countdown: the end tone while tones are on", () => {
    const { container, rerender } = render(
      <EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 30, blink: "close", sound: true, holds_belt: true })} />,
    );
    expect(screen.getByText("Two rising tones end the break.")).toBeInTheDocument();
    expect(container.querySelectorAll(".hud-toast-body > .hud-sub")).toHaveLength(1);
    rerender(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 30, sound: false })} />);
    expect(screen.queryByText("Two rising tones end the break.")).toBeNull();
    expect(container.querySelectorAll(".hud-toast-body > .hud-sub")).toHaveLength(1);
  });

  it("is yellow in every phase of a break that pauses your belt", () => {
    // The mock's belt walks and "Pause the belt" is on.
    const card = (c: HTMLElement) => c.querySelector(".hud-eyebreak");
    const { container, rerender } = render(<EyeBreakCard snapshot={withEye({ phase: "upcoming", remaining_s: 48 })} />);
    expect(card(container)).toHaveClass("accent-yellow");
    rerender(<EyeBreakCard snapshot={withEye({ phase: "waiting", remaining_s: 492 })} />);
    expect(card(container)).toHaveClass("accent-yellow");
    rerender(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 30, holds_belt: true })} />);
    expect(card(container)).toHaveClass("accent-yellow");
    rerender(<EyeBreakCard snapshot={withEye({ phase: "complete", holds_belt: true })} />);
    expect(card(container)).toHaveClass("accent-yellow");
    // RE-JACK and STAY STILL share one action row.
    expect(container.querySelectorAll(".hud-card-actions")).toHaveLength(1);
    expect(container.querySelectorAll(".hud-card-actions button")).toHaveLength(2);
  });

  it("is cyan in every phase of a break that leaves your belt alone", () => {
    const card = (c: HTMLElement) => c.querySelector(".hud-eyebreak");
    // Set for a program's rest, with "Pause the belt" off, or with your belt still.
    const { container, rerender } = render(<EyeBreakCard snapshot={withEye({ phase: "upcoming", remaining_s: 48, at_rest: true })} />);
    expect(card(container)).toHaveClass("accent-cyan");
    rerender(<EyeBreakCard snapshot={withEye({ phase: "upcoming", remaining_s: 48, pause_belt: false })} />);
    expect(card(container)).toHaveClass("accent-cyan");
    const still = withEye({ phase: "upcoming", remaining_s: 48 });
    Object.assign(still.deck, { status: "Stopped", speed_kmh: 0 });
    rerender(<EyeBreakCard snapshot={still} />);
    expect(card(container)).toHaveClass("accent-cyan");
    rerender(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 30, holds_belt: false })} />);
    expect(card(container)).toHaveClass("accent-cyan");
  });

  it("says to look away when there is no guided step", () => {
    render(<EyeBreakCard snapshot={withEye({ phase: "break", remaining_s: 30, holds_belt: true })} />);
    expect(screen.getByText("Look away from your screen.")).toBeInTheDocument();
  });

  it("says GO when a program is paused", () => {
    const s = withEye({ phase: "complete", holds_belt: true });
    s.active_program = { ...structuredClone(mock.active_program!), phase: "walking", paused: true, wait: null };
    render(<EyeBreakCard snapshot={s} />);
    expect(screen.getByText("Your belt stays paused until you press GO.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "GO resume program" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "RE-JACK resume belt" })).toBeNull();
  });

  it("asks before the belt moves again after a break", async () => {
    render(<EyeBreakCard snapshot={withEye({ phase: "complete", holds_belt: true })} />);
    expect(screen.getByText("OCULAR_IMPLANT // RECALIBRATED")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "SKIP BREAK" })).toBeNull();
    expect(screen.getByText("Your belt stays paused until you press RE‑JACK.")).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "RE-JACK resume belt" })));
    // STAY STILL has a plain line like RE-JACK's, so the two names share a baseline.
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "STAY STILL keep belt paused" })));
    expect(sent()).toEqual([
      { command: { type: "eye_break_resume" } },
      { command: { type: "eye_break_stay_still" } },
    ]);
  });
});

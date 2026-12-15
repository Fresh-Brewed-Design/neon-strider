import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { HOLD_DELAY_MS, HOLD_EVERY_MS, holdRepeats, useHoldRepeat } from "./useHoldRepeat";
import type { AppSnapshot } from "../ipc";

const { snapshot: mock } = await import("../dev/mockBackend");

type Step = (held: boolean) => Promise<boolean>;

function Button({ step, disabled = false, repeats = true }: { step: Step; disabled?: boolean; repeats?: boolean }) {
  const hold = useHoldRepeat({ step, disabled, repeats });
  return (
    <button type="button" disabled={disabled} {...hold}>
      +
    </button>
  );
}

/** Runs the timers and the promises they wait on. */
const advance = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

let calls: boolean[];
let answer: boolean;
const step: Step = (held) => {
  calls.push(held);
  return Promise.resolve(answer);
};

beforeEach(() => {
  vi.useFakeTimers();
  calls = [];
  answer = true;
});
afterEach(() => vi.useRealTimers());

const button = () => screen.getByRole("button");

describe("useHoldRepeat", () => {
  it("a click is one step: the press steps and its click sends nothing", async () => {
    render(<Button step={step} />);
    fireEvent.pointerDown(button());
    fireEvent.pointerUp(button());
    fireEvent.click(button(), { detail: 1 });
    await advance(2000);
    expect(calls).toEqual([false]);
  });

  it("Enter or Space (a click with detail 0) is one step per press", async () => {
    render(<Button step={step} />);
    fireEvent.click(button(), { detail: 0 });
    fireEvent.click(button(), { detail: 0 });
    await advance(2000);
    expect(calls).toEqual([false, false]);
  });

  it("a hold repeats after the delay, every interval, until release", async () => {
    render(<Button step={step} />);
    fireEvent.pointerDown(button());
    await advance(HOLD_DELAY_MS - 1);
    expect(calls).toEqual([false]);
    await advance(1);
    expect(calls).toEqual([false, true]);
    await advance(HOLD_EVERY_MS * 3);
    expect(calls).toEqual([false, true, true, true, true]);
    fireEvent.pointerUp(button());
    fireEvent.click(button(), { detail: 1 });
    await advance(2000);
    expect(calls).toHaveLength(5);
  });

  it.each([
    ["leave", (b: HTMLElement) => fireEvent.pointerLeave(b)],
    ["cancel", (b: HTMLElement) => fireEvent.pointerCancel(b)],
    ["lost capture", (b: HTMLElement) => fireEvent.lostPointerCapture(b)],
    ["window blur", () => fireEvent.blur(window)],
  ])("stops on %s", async (_, end) => {
    render(<Button step={step} />);
    fireEvent.pointerDown(button());
    await advance(HOLD_DELAY_MS);
    expect(calls).toEqual([false, true]);
    end(button());
    await advance(2000);
    expect(calls).toEqual([false, true]);
  });

  it("stops when a step is refused", async () => {
    render(<Button step={step} />);
    fireEvent.pointerDown(button());
    await advance(HOLD_DELAY_MS + HOLD_EVERY_MS);
    expect(calls).toEqual([false, true, true]);
    answer = false;
    await advance(HOLD_EVERY_MS);
    expect(calls).toEqual([false, true, true, true]);
    answer = true;
    await advance(2000);
    expect(calls).toHaveLength(4);
  });

  it("a refused press never repeats", async () => {
    answer = false;
    render(<Button step={step} />);
    fireEvent.pointerDown(button());
    await advance(2000);
    expect(calls).toEqual([false]);
  });

  it("on a belt that isn't running a hold is the one press", async () => {
    render(<Button step={step} repeats={false} />);
    fireEvent.pointerDown(button());
    await advance(2000);
    expect(calls).toEqual([false]);
  });

  it("stops when the belt stops running or the button becomes disabled, and on unmount", async () => {
    const { rerender, unmount } = render(<Button step={step} />);
    fireEvent.pointerDown(button());
    await advance(HOLD_DELAY_MS);
    rerender(<Button step={step} repeats={false} />);
    // Running again mid-hold does not start it again: the chain ended.
    rerender(<Button step={step} />);
    await advance(2000);
    expect(calls).toEqual([false, true]);

    fireEvent.pointerDown(button());
    await advance(HOLD_DELAY_MS);
    rerender(<Button step={step} disabled />);
    await advance(2000);
    expect(calls).toEqual([false, true, false, true]);

    rerender(<Button step={step} />);
    fireEvent.pointerDown(button());
    await advance(HOLD_DELAY_MS);
    unmount();
    await advance(2000);
    expect(calls).toEqual([false, true, false, true, false, true]);
  });

  it("a disabled button or another mouse button sends nothing", async () => {
    const { rerender } = render(<Button step={step} disabled />);
    fireEvent.pointerDown(button());
    fireEvent.click(button(), { detail: 0 });
    rerender(<Button step={step} />);
    fireEvent.pointerDown(button(), { button: 2 });
    await advance(2000);
    expect(calls).toEqual([]);
  });
});

describe("holdRepeats", () => {
  const snap = (change: (s: AppSnapshot) => void = () => {}) => {
    const s = structuredClone(mock);
    s.connection = { ...s.connection, connected: true };
    s.deck.status = "Running";
    s.active_program = null;
    s.easy_stop = { ...s.easy_stop, easing: false };
    change(s);
    return s;
  };

  it("holds only while the belt runs with no pause, wait or eased stop", () => {
    expect(holdRepeats(snap())).toBe(true);
    for (const status of ["Stopped", "Starting", "Paused", "Stopping"] as const) {
      expect(holdRepeats(snap((s) => (s.deck.status = status)))).toBe(false);
    }
    expect(holdRepeats(snap((s) => (s.connection.connected = false)))).toBe(false);
    expect(holdRepeats(snap((s) => (s.easy_stop.easing = true)))).toBe(false);
    const program = structuredClone(mock.active_program);
    if (!program) throw new Error("the mock runs a program");
    expect(holdRepeats(snap((s) => (s.active_program = { ...program, paused: false, wait: null })))).toBe(true);
    expect(holdRepeats(snap((s) => (s.active_program = { ...program, paused: true, wait: null })))).toBe(false);
    expect(holdRepeats(snap((s) => (s.active_program = { ...program, paused: true, wait: "rest_complete" })))).toBe(false);
  });
});

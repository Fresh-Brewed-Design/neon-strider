import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";
import { HOLD_DELAY_MS, HOLD_EVERY_MS } from "../components/useHoldRepeat";

const { snapshot: mock } = await import("../dev/mockBackend");
const { Controls } = await import("./HudPanel");
const { useHudSend } = await import("./useHudSend");
const { Axis } = await import("../dashboard/live/Axis");

function Panel({ snapshot }: { snapshot: AppSnapshot }) {
  const { send } = useHudSend();
  return <Controls snapshot={snapshot} send={send} />;
}

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => (a as { command: unknown }).command);
const advance = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

/** The mock linked, the belt running or not, with no program. */
function snap(status: AppSnapshot["deck"]["status"] = "Running"): AppSnapshot {
  const s = structuredClone(mock);
  s.connection = { ...s.connection, connected: true };
  s.deck.status = status;
  s.active_program = null;
  s.easy_stop = { ...s.easy_stop, easing: false };
  return s;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.mocked(invoke).mockClear();
});
afterEach(() => vi.useRealTimers());

describe("HOLD_JACK on the HUD", () => {
  it("a held VEL + sends the press, then repeats as nudge_repeat until release", async () => {
    render(<Panel snapshot={snap()} />);
    const up = screen.getByRole("button", { name: "VEL up" });
    fireEvent.pointerDown(up);
    await advance(HOLD_DELAY_MS + HOLD_EVERY_MS);
    fireEvent.pointerUp(up);
    fireEvent.click(up, { detail: 1 });
    await advance(2000);
    expect(dispatched()).toEqual([
      { type: "nudge_speed", up: true },
      { type: "nudge_repeat", incline: false, up: true },
      { type: "nudge_repeat", incline: false, up: true },
    ]);
  });

  it("a held TILT − repeats as an incline step and stops when the pointer leaves", async () => {
    render(<Panel snapshot={snap()} />);
    const down = screen.getByRole("button", { name: "TILT down" });
    fireEvent.pointerDown(down);
    await advance(HOLD_DELAY_MS);
    fireEvent.pointerLeave(down);
    await advance(2000);
    expect(dispatched()).toEqual([
      { type: "nudge_incline", up: false },
      { type: "nudge_repeat", incline: true, up: false },
    ]);
  });

  it("a click is one step, as before", async () => {
    render(<Panel snapshot={snap()} />);
    fireEvent.click(screen.getByRole("button", { name: "VEL down" }));
    await advance(2000);
    expect(dispatched()).toEqual([{ type: "nudge_speed", up: false }]);
  });

  it("on a still belt a hold is one press", async () => {
    render(<Panel snapshot={snap("Stopped")} />);
    fireEvent.pointerDown(screen.getByRole("button", { name: "VEL up" }));
    await advance(3000);
    expect(dispatched()).toEqual([{ type: "nudge_speed", up: true }]);
  });

  it("a refused step ends the hold", async () => {
    vi.mocked(invoke).mockImplementation((cmd) => (cmd === "dispatch" ? Promise.reject(new Error("Treadmill not connected")) : Promise.resolve(null)));
    render(<Panel snapshot={snap()} />);
    fireEvent.pointerDown(screen.getByRole("button", { name: "VEL up" }));
    await advance(3000);
    expect(dispatched()).toEqual([{ type: "nudge_speed", up: true }]);
    vi.mocked(invoke).mockReset();
  });
});

describe("HOLD_JACK on the Live page", () => {
  function tiltAxis(onNudge: (up: boolean, held: boolean) => Promise<unknown>, repeats: boolean) {
    render(
      <Axis
        title="Tilt"
        tone="magenta"
        unit="%"
        actual={5}
        target={5}
        min={0}
        max={15}
        step={1.25}
        presets={[0, 5]}
        formatPreset={(v) => `${v.toFixed(1)}%`}
        disabled={false}
        onSet={() => {}}
        onNudge={onNudge}
        repeats={repeats}
        pin={{ widget: "INCLINE", pinned: false }}
      />,
    );
  }

  it("a held + repeats with held set, and a click is one step", async () => {
    const onNudge = vi.fn((_up: boolean, _held: boolean) => Promise.resolve(null));
    tiltAxis(onNudge, true);
    const up = screen.getByRole("button", { name: "Tilt up" });
    fireEvent.pointerDown(up);
    await advance(HOLD_DELAY_MS + HOLD_EVERY_MS);
    fireEvent.pointerUp(up);
    fireEvent.click(up, { detail: 1 });
    fireEvent.click(screen.getByRole("button", { name: "Tilt down" }));
    await advance(2000);
    expect(onNudge.mock.calls).toEqual([
      [true, false],
      [true, true],
      [true, true],
      [false, false],
    ]);
  });

  it("without repeats a hold is one press", async () => {
    const onNudge = vi.fn((_up: boolean, _held: boolean) => Promise.resolve(null));
    tiltAxis(onNudge, false);
    fireEvent.pointerDown(screen.getByRole("button", { name: "Tilt up" }));
    await advance(3000);
    expect(onNudge.mock.calls).toEqual([[true, false]]);
  });

  it("a refused repeat ends the hold and its error shows under the control", async () => {
    let n = 0;
    const onNudge = vi.fn(() => (++n >= 2 ? Promise.reject(new Error("Treadmill not connected")) : Promise.resolve(null)));
    tiltAxis(onNudge, true);
    fireEvent.pointerDown(screen.getByRole("button", { name: "Tilt up" }));
    await advance(3000);
    expect(onNudge).toHaveBeenCalledTimes(2);
    expect(screen.getByText("Treadmill not connected")).toBeInTheDocument();
  });
});

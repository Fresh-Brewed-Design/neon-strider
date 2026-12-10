import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../ipc";

const { snapshot: mock } = await import("../dev/mockBackend");
const { Controls } = await import("./HudPanel");
const { useHudSend } = await import("./useHudSend");

function Panel({ snapshot }: { snapshot: AppSnapshot }) {
  const { send } = useHudSend();
  return <Controls snapshot={snapshot} send={send} />;
}

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);

/** The mock linked, with WHEEL_JOG on or off. */
function snap(wheel: boolean): AppSnapshot {
  const s = structuredClone(mock);
  s.connection = { ...s.connection, connected: true };
  s.wheel_steps = { enabled: wheel };
  return s;
}

/** The VEL and TILT target values: the spans the wheel is over. */
const values = () => [...document.querySelectorAll<HTMLElement>(".hud-stepper-value")];

beforeEach(() => vi.mocked(invoke).mockClear());

describe("HUD steppers and WHEEL_JOG", () => {
  it("step speed and incline with the wheel while WHEEL_JOG is on", async () => {
    render(<Panel snapshot={snap(true)} />);
    const [speed, tilt] = values();
    await act(async () => {
      fireEvent.wheel(speed, { deltaY: -100 });
      fireEvent.wheel(tilt, { deltaY: 100 });
    });
    expect(dispatched()).toEqual([
      { command: { type: "nudge_speed", up: true } },
      { command: { type: "nudge_incline", up: false } },
    ]);
    expect(speed).toHaveAttribute("title", "Scroll to change your target speed.");
    expect(tilt).toHaveAttribute("title", "Scroll to change your target incline.");
  });

  it("leave the wheel alone and drop the scroll tooltip while WHEEL_JOG is off", async () => {
    render(<Panel snapshot={snap(false)} />);
    const [speed, tilt] = values();
    let cancelled = false;
    await act(async () => {
      // A cancelled event returns false: the page would not scroll.
      cancelled = !fireEvent.wheel(speed, { deltaY: -100, cancelable: true });
      fireEvent.wheel(tilt, { deltaY: 100 });
    });
    expect(dispatched()).toEqual([]);
    expect(cancelled).toBe(false);
    expect(speed).not.toHaveAttribute("title");
    expect(tilt).not.toHaveAttribute("title");
  });

  it("keep the + and − buttons with WHEEL_JOG off", async () => {
    render(<Panel snapshot={snap(false)} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "VEL up" })));
    expect(dispatched()).toEqual([{ command: { type: "nudge_speed", up: true } }]);
  });

  it("follow the switch without a reload", async () => {
    const { rerender } = render(<Panel snapshot={snap(false)} />);
    rerender(<Panel snapshot={snap(true)} />);
    await act(async () => fireEvent.wheel(values()[0], { deltaY: -100 }));
    expect(dispatched()).toEqual([{ command: { type: "nudge_speed", up: true } }]);
  });
});

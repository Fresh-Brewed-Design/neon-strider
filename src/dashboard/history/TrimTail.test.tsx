import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { TrimPlan } from "../../ipc";
import { useTreadmillStore } from "../../store/treadmillStore";
import type { CutPoint } from "./cutLine";
import { TrimOverlay, TrimTailControl } from "./TrimTail";
import { TRIM_STRAVA, TRIM_WAITS } from "./trimTailText";
import { useTrimTail, type TrimTailSetup } from "./useTrimTail";

const T0 = 1_800_000_000_000;
/** Ten minutes at 3.6 km/h, a sample a second. */
const POINTS: CutPoint[] = Array.from({ length: 600 }, (_, i) => ({ timestamp: T0 + i * 1000, distanceM: i }));

function Harness({ setup }: { setup: TrimTailSetup }) {
  const state = useTrimTail(POINTS, setup);
  return (
    <div>
      <div style={{ position: "relative", height: 150 }}>
        <TrimOverlay points={POINTS} state={state} />
      </div>
      <TrimTailControl points={POINTS} state={state} setup={setup} />
    </div>
  );
}

function setupWith(over: Partial<TrimTailSetup> = {}): TrimTailSetup {
  const plan = (atMs: number): TrimPlan => ({
    at_ms: atMs,
    at_chart_s: (atMs - T0) / 1000,
    keep_m: (atMs - T0) / 1000,
    keep_s: (atMs - T0) / 1000,
    cut_s: 600 - (atMs - T0) / 1000,
  });
  return {
    live: false,
    onStrava: false,
    plan: vi.fn(async (atMs: number) => plan(atMs)),
    trim: vi.fn(async (atMs: number) => plan(atMs)),
    onTrimmed: vi.fn(),
    ...over,
  };
}

describe("TRIM_TAIL", () => {
  beforeEach(() => useTreadmillStore.getState().clearConfirmation());

  it("arms a cut line the keys move, then asks before cutting", async () => {
    const setup = setupWith();
    render(<Harness setup={setup} />);
    fireEvent.click(screen.getByRole("button", { name: /TRIM_TAIL/ }));
    const slider = screen.getByRole("slider", { name: "TRIM_TAIL cut point" });
    // Armed at the walk's end; a minute back, then 10 s back.
    fireEvent.keyDown(slider, { key: "PageDown" });
    fireEvent.keyDown(slider, { key: "ArrowLeft" });
    expect(slider).toHaveAttribute("aria-valuetext", "Cut at 8:49, keeps 0.53 km.");
    fireEvent.keyDown(slider, { key: "Enter" });
    await waitFor(() => expect(useTreadmillStore.getState().pendingConfirmation).not.toBeNull());
    expect(setup.plan).toHaveBeenCalledWith(T0 + 529_000);
    const ask = useTreadmillStore.getState().pendingConfirmation!;
    expect(ask.message).toBe("Cut your walk at 8:49 and keep 0.53 km.");
    expect(screen.queryByRole("slider")).toBeNull();
    await act(async () => ask.onConfirm());
    await waitFor(() => expect(setup.onTrimmed).toHaveBeenCalled());
    expect(setup.trim).toHaveBeenCalledWith(T0 + 529_000);
    expect(screen.getByText("Trimmed your walk to 0.53 km and 8:49.")).toBeInTheDocument();
  });

  it("shows Rust's refusal under the button and cuts nothing", async () => {
    const setup = setupWith({ plan: vi.fn(async () => Promise.reject("TRIM_TAIL keeps at least 1 minute of walking.")) });
    render(<Harness setup={setup} />);
    fireEvent.click(screen.getByRole("button", { name: /TRIM_TAIL/ }));
    fireEvent.keyDown(screen.getByRole("slider"), { key: "Home" });
    fireEvent.keyDown(screen.getByRole("slider"), { key: "Enter" });
    expect(await screen.findByText(/at least 1 minute/)).toBeInTheDocument();
    expect(useTreadmillStore.getState().pendingConfirmation).toBeNull();
    expect(setup.trim).not.toHaveBeenCalled();
  });

  it("waits for a live walk and names the Strava copy", () => {
    const { rerender } = render(<Harness setup={setupWith({ live: true })} />);
    expect(screen.getByRole("button", { name: /TRIM_TAIL/ })).toBeDisabled();
    expect(screen.getByText(TRIM_WAITS)).toBeInTheDocument();
    rerender(<Harness setup={setupWith({ onStrava: true })} />);
    expect(screen.getByText(TRIM_STRAVA)).toBeInTheDocument();
  });

  it("Escape puts the cut line away", () => {
    render(<Harness setup={setupWith()} />);
    fireEvent.click(screen.getByRole("button", { name: /TRIM_TAIL/ }));
    fireEvent.keyDown(screen.getByRole("slider"), { key: "Escape" });
    expect(screen.queryByRole("slider")).toBeNull();
  });
});

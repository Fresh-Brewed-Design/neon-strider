import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Axis } from "./Axis";
import { sliderValue, thumbCentre, trackPct } from "./sliderValue";
import { StylizedSlider } from "./StylizedSlider";

/** The Live page's speed axis with a 0.93 km/h floor (the deck's 0.6 on a calibrated belt). */
function speedAxis(onSet: (v: number) => Promise<unknown> | void, target = 3, onNudge: (up: boolean) => Promise<unknown> | void = () => {}) {
  render(
    <Axis
      title="Velocity"
      tone="cyan"
      unit="km/h"
      actual={target}
      target={target}
      min={0.93}
      max={6.2}
      step={0.1}
      presets={[1.5, 3]}
      formatPreset={(v) => v.toFixed(1)}
      disabled={false}
      onSet={onSet}
      onNudge={onNudge}
      pin={{ widget: "VELOCITY", pinned: false }}
    />,
  );
  return screen.getByRole("slider");
}

describe("speed slider", () => {
  it("has the floor as its lowest setting", () => {
    const slider = speedAxis(() => {});
    expect(slider).toHaveAttribute("min", "0.93");
  });

  it("sends the floor, never 0, at its lowest position or mid-drag below it", () => {
    const onSet = vi.fn();
    const slider = speedAxis(onSet);
    // Dragged left: every value it sends on the way stays at or above the floor.
    for (const v of ["2.5", "1.4", "0.93", "0.5", "0"]) {
      fireEvent.change(slider, { target: { value: v } });
    }
    const sent = onSet.mock.calls.map(([v]) => v as number);
    expect(sent.length).toBeGreaterThan(0);
    expect(Math.min(...sent)).toBeGreaterThanOrEqual(0.93);
    expect(sent).not.toContain(0);
    expect(sent[sent.length - 1]).toBe(0.93);
  });

  it("keeps the 0.1 rounding inside the range", () => {
    expect(sliderValue("0.93", 0.93, 6.2)).toBe(0.93);
    expect(sliderValue("0", 0.93, 6.2)).toBe(0.93);
    expect(sliderValue("1.03", 0.93, 6.2)).toBe(1);
    expect(sliderValue("9", 0.93, 6.2)).toBe(6.2);
    expect(sliderValue("x", 0.93, 6.2)).toBe(0.93);
  });
});

describe("slider access", () => {
  it("is named after its axis", () => {
    expect(speedAxis(() => {})).toHaveAccessibleName("Velocity target");
  });

  it("is really disabled when offline", () => {
    render(
      <Axis
        title="Tilt"
        tone="magenta"
        unit="%"
        actual={1}
        target={1}
        min={0}
        max={10}
        step={0.5}
        presets={[]}
        formatPreset={(v) => `${v}%`}
        disabled
        onSet={() => {}}
        onNudge={() => {}}
        pin={{ widget: "INCLINE", pinned: false }}
      />,
    );
    expect(screen.getByRole("slider", { name: "Tilt target" })).toBeDisabled();
  });

  it("shows the unit once, in lower case beside the reading", () => {
    speedAxis(() => {});
    expect(screen.getAllByText("km/h")).toHaveLength(1);
  });
});

describe("STRIDE_FIT mark on the speed slider", () => {
  const axis = (mark: { value: number; label: string; title: string } | null) =>
    render(
      <Axis
        title="Velocity"
        tone="cyan"
        unit="km/h"
        actual={3}
        target={3}
        min={0.5}
        max={6.5}
        step={0.1}
        presets={[]}
        formatPreset={(v) => v.toFixed(1)}
        disabled={false}
        onSet={() => {}}
        onNudge={() => {}}
        pin={{ widget: "VELOCITY", pinned: false }}
        mark={mark}
      />,
    );

  it("sits at the fit speed, lined up with the thumb's centre there", () => {
    axis({ value: 3.5, label: "FIT 3.5", title: "STRIDE_FIT 3.5 km/h" });
    expect(trackPct(3.5, 0.5, 6.5)).toBe(50);
    expect(screen.getByTestId("slider-mark").style.left).toBe(thumbCentre(50));
    expect(screen.getByText("FIT 3.5")).toBeInTheDocument();
  });

  // #10 of the review: the label added a row and moved STASIS, DUMP and all below.
  it("names the mark beside the pin, so the slider keeps its whole row and adds none", () => {
    axis({ value: 3.5, label: "FIT 3.5", title: "STRIDE_FIT 3.5 km/h" });
    const label = screen.getByTestId("slider-mark-label");
    expect(label).toHaveTextContent("FIT 3.5");
    expect(label).toHaveAttribute("title", "STRIDE_FIT 3.5 km/h");
    // In the title row between the name and the pin, the pin keeping the row's end.
    const title = label.closest(".grid")!;
    expect(title.lastElementChild).toContainElement(screen.getByRole("button", { name: /HUD/ }));
    expect(title.firstElementChild).toHaveTextContent("Velocity");
    // The slider's row is the slider and its target alone.
    expect(screen.getByTestId("axis-target").parentElement!.children).toHaveLength(2);
    // The slider is its track row alone.
    expect(screen.getByRole("slider").closest(".group")!.children).toHaveLength(1);
  });

  it("puts the thumb's centre 8 px in at each end", () => {
    expect(thumbCentre(0)).toBe("calc(0% + 8px)");
    expect(thumbCentre(100)).toBe("calc(100% + -8px)");
  });

  it("shows no mark while STRIDE_FIT is unset or outside the range", () => {
    const { unmount } = axis(null);
    expect(screen.queryByTestId("slider-mark")).toBeNull();
    unmount();
    axis({ value: 8, label: "FIT 8.0", title: "STRIDE_FIT 8.0 km/h" });
    expect(screen.queryByTestId("slider-mark")).toBeNull();
    expect(screen.queryByText("FIT 8.0")).toBeNull();
  });
});

describe("Axis status", () => {
  it("shows a refused preset under the presets", async () => {
    speedAxis(() => Promise.reject("Treadmill not connected"));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "1.5" })));
    expect(screen.getByRole("alert")).toHaveTextContent("Treadmill not connected");
  });

  it("shows a refused nudge, and clears it on the next press that goes through", async () => {
    let fail = true;
    speedAxis(
      () => Promise.resolve(),
      3,
      () => (fail ? Promise.reject("Treadmill not connected") : Promise.resolve()),
    );
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Velocity up" })));
    expect(screen.getByRole("alert")).toHaveTextContent("Treadmill not connected");
    fail = false;
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Velocity up" })));
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("target and presets", () => {
  it("ends the slider's row with the target the slider sets, in the axis colour", () => {
    speedAxis(() => {}, 3.5);
    const target = screen.getByTestId("axis-target");
    expect(target).toHaveTextContent("3.5");
    expect(target).toHaveAttribute("title", "Velocity target");
    expect(target).toHaveClass("text-neon-cyan");
    expect(target.parentElement!.contains(screen.getByRole("slider"))).toBe(true);
  });

  it("marks the preset the target is on as pressed, and no other", () => {
    speedAxis(() => {}, 3);
    expect(screen.getByRole("button", { name: "3.0" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "1.5" })).toHaveAttribute("aria-pressed", "false");
  });

  it("marks no preset while the target sits between them", () => {
    speedAxis(() => {}, 2.2);
    for (const name of ["1.5", "3.0"]) expect(screen.getByRole("button", { name })).toHaveAttribute("aria-pressed", "false");
  });

  it("keeps the slider's fill inside the track when the target is under the floor (belt still)", () => {
    const { container } = render(
      <StylizedSlider min={0.6} max={6} step={0.1} value={0} onChange={() => {}} color="cyan" label="Velocity target" />,
    );
    const fill = container.querySelector<HTMLElement>(".bg-neon-cyan")!;
    expect(fill.style.width).toBe("0%");
  });
});

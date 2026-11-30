import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { TotalsPanel, type Totals } from "./Summary";

const totals = (climb_m: number): Totals => ({ meters: 12_300, seconds: 7_200, kcal: 640, sessions: 4, climb_m });

describe("TotalsPanel ALTITUDE_GAIN", () => {
  it("adds the metres climbed once the range holds an uphill walk", () => {
    render(<TotalsPanel heading="Last 7 days" totals={totals(318.4)} />);
    expect(screen.getByText("Climb")).toBeTruthy();
    // CLIMB in its magenta; the other totals are plain white numbers.
    expect(screen.getByText("318")).toHaveClass("text-neon-magenta");
    expect(screen.getByText("640")).toHaveClass("text-white");
    expect(screen.getByText("Burn")).toBeTruthy();
  });

  it("leaves it out for a flat range and while the totals load", () => {
    const { container, rerender } = render(<TotalsPanel heading="Last 7 days" totals={totals(0)} />);
    expect(container.textContent).not.toMatch(/Climb/);
    rerender(<TotalsPanel heading="Last 7 days" totals={null} />);
    expect(container.textContent).not.toMatch(/Climb/);
  });
});

describe("WeeklyPanel change", () => {
  it("says what the change is against, in dim white", async () => {
    const { WeeklyPanel } = await import("./Summary");
    const week = { distance_km: 31.6, duration_s: 29_700, active_days: 5, desk_days: 5, sessions: 9, calories: 1_890, longest_day_km: 8.2 };
    render(
      <WeeklyPanel
        weekly={{ this_week: week, last_week: week, week_before: week, last_week_id: "2026-W47", distance_change: { pct: 12, is_new: false }, show_card: false }}
      />,
    );
    const chip = screen.getByText("▲ 12% vs week before");
    expect(chip).toHaveClass("text-white/60");
    expect(screen.getAllByText("31.6")[0]).toHaveClass("text-white");
  });
});

describe("TotalsPanel program filter", () => {
  it("tags the heading with the program as saved, with a note when given", () => {
    render(
      <TotalsPanel
        heading="Last 30 days"
        totals={totals(0)}
        program="Workday"
        note="Totals count the walks listed back to September 2026."
      />,
    );
    expect(screen.getByTitle("Workday").textContent).toBe("Workday");
    expect(screen.getByText("Totals count the walks listed back to September 2026.")).toBeTruthy();
  });

  it("shows no tag with no program chosen", () => {
    const { container } = render(<TotalsPanel heading="Last 30 days" totals={totals(0)} />);
    expect(container.querySelector("[title]")).toBeNull();
  });
});

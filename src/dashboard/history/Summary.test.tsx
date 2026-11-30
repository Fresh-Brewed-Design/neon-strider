import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { TotalsPanel, type Totals } from "./Summary";

const totals = (climb_m: number): Totals => ({ meters: 12_300, seconds: 7_200, kcal: 640, sessions: 4, climb_m });

describe("TotalsPanel ALTITUDE_GAIN", () => {
  it("adds the metres climbed once the range holds an uphill walk", () => {
    render(<TotalsPanel heading="Last 7 days" totals={totals(318.4)} />);
    expect(screen.getByText("Climbed")).toBeTruthy();
    expect(screen.getByText("318")).toBeTruthy();
  });

  it("leaves it out for a flat range and while the totals load", () => {
    const { container, rerender } = render(<TotalsPanel heading="Last 7 days" totals={totals(0)} />);
    expect(container.textContent).not.toMatch(/Climbed/);
    rerender(<TotalsPanel heading="Last 7 days" totals={null} />);
    expect(container.textContent).not.toMatch(/Climbed/);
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

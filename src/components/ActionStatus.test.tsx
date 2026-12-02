import { beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "@testing-library/react";
import { ActionStatus } from "./ActionStatus";

describe("ActionStatus scrolling", () => {
  const scrolled = vi.fn();
  beforeEach(() => {
    scrolled.mockClear();
    Element.prototype.scrollIntoView = scrolled;
  });

  it("scrolls to a result that appears after the control was used", () => {
    const { rerender } = render(<ActionStatus />);
    rerender(<ActionStatus error="Could not save" />);
    expect(scrolled).toHaveBeenCalledTimes(1);
  });

  it("leaves the page alone for a line that was already there", () => {
    render(<ActionStatus error="Auto-sync is paused" />);
    expect(scrolled).not.toHaveBeenCalled();
  });

  it("never scrolls for background status, however often its text changes", () => {
    const { rerender } = render(<ActionStatus ambient />);
    rerender(<ActionStatus ambient error="Retrying in 12 s" />);
    rerender(<ActionStatus ambient error="Retrying in 11 s" />);
    expect(scrolled).not.toHaveBeenCalled();
  });
});

describe("ActionStatus colours", () => {
  it("marks success with a cyan tick, never green", () => {
    const { getByRole } = render(<ActionStatus done="Saved." />);
    const line = getByRole("status").firstElementChild!;
    expect(line).toHaveClass("text-neon-cyan");
    expect(line.className).not.toMatch(/emerald|green/);
  });

  it("shows work in progress in grey, since yellow is for programs and warnings", () => {
    const { getByRole } = render(<ActionStatus pending="Sending to Strava…" />);
    const line = getByRole("status").firstElementChild!;
    expect(line).toHaveClass("text-white/70");
    expect(line.className).not.toContain("yellow");
  });
});

describe("ActionStatus align", () => {
  it("ends its line at the row's right edge with end", () => {
    const { getByRole, rerender } = render(<ActionStatus error="no" />);
    expect(getByRole("alert")).not.toHaveClass("justify-end");
    rerender(<ActionStatus error="no" align="end" />);
    expect(getByRole("alert")).toHaveClass("justify-end", "text-right");
  });
});

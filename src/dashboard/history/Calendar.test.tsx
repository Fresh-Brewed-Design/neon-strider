import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { dayKey } from "../../format";
import { Calendar } from "./Calendar";
import { fittingMonths } from "./calendarMonths";

describe("Calendar keyboard", () => {
  it("is one tab stop and arrow keys move by day and week", () => {
    const today = new Date();
    const day = (n: number) => dayKey(new Date(today.getFullYear(), today.getMonth(), today.getDate() - n).getTime());
    const onSelect = vi.fn();
    render(<Calendar metersByDay={new Map([[day(0), 3000], [day(1), 3000]])} selected={null} onSelect={onSelect} />);
    const cells = screen.getAllByRole("button");
    expect(cells.filter((c) => c.tabIndex === 0)).toHaveLength(1);
    const stop = cells.find((c) => c.tabIndex === 0)!;
    stop.focus();
    fireEvent.keyDown(stop, { key: "ArrowUp" });
    expect(document.activeElement).toBe(cells[cells.indexOf(stop) - 1]);
    fireEvent.keyDown(document.activeElement!, { key: "ArrowLeft" });
    expect(document.activeElement).toBe(cells[cells.indexOf(stop) - 8]);
    expect(cells.filter((c) => c.tabIndex === 0)).toHaveLength(1);
    fireEvent.click(stop);
    expect(onSelect).toHaveBeenCalledWith(day(0));
  });
});

describe("fittingMonths", () => {
  const months = [
    { name: "Dec", col: 0 },
    { name: "Jan", col: 4 },
    { name: "Feb", col: 8 },
  ];
  it("keeps every name when columns are wide", () => {
    expect(fittingMonths(months, 10, 20)).toEqual(months);
  });
  it("leaves out a name that would touch the one before it", () => {
    expect(fittingMonths(months, 4.6, 20).map((m) => m.name)).toEqual(["Dec", "Feb"]);
  });
  it("keeps every name before the width is known", () => {
    expect(fittingMonths(months, 0, 12)).toEqual(months);
  });
  // 12 columns of 4 px: a 3-letter name is 22.5 px wide, so it needs 6 columns.
  it("leaves out a name in the last columns that would run past the row", () => {
    const last = [{ name: "Jan", col: 0 }, { name: "Dec", col: 11 }];
    expect(fittingMonths(last, 4, 12).map((m) => m.name)).toEqual(["Jan"]);
  });
  it("keeps the same name when the columns are wide enough", () => {
    const last = [{ name: "Jan", col: 0 }, { name: "Dec", col: 11 }];
    expect(fittingMonths(last, 25, 12).map((m) => m.name)).toEqual(["Jan", "Dec"]);
  });
  it("drops the newest month on the first of the month, when it is one column wide", () => {
    // 53 columns of 11 px: a month starting in column 52 has one column, 11 px, for 22.5 px of name.
    const first = [{ name: "Nov", col: 48 }, { name: "Dec", col: 52 }];
    expect(fittingMonths(first, 11, 53).map((m) => m.name)).toEqual(["Nov"]);
    // Two weeks earlier it has three columns, 33 px, which hold the name.
    expect(fittingMonths([{ name: "Dec", col: 50 }], 11, 53).map((m) => m.name)).toEqual(["Dec"]);
  });
});

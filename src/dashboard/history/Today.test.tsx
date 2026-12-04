import { render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { afterEach, describe, expect, it, vi } from "vitest";
import { formatDate } from "../../format";
import { todayKey } from "./sessions";
import type { TodayTimeline } from "../../ipc";
import { TodayPanel } from "./Today";
import { clockLabel, hourTicks, todayText } from "./todayText";

const day: TodayTimeline = {
  start_min: 480,
  now_min: 865,
  slot_min: 5,
  runs: [
    { start_min: 480, end_min: 555, mark: "desk" },
    { start_min: 555, end_min: 590, mark: "walked" },
    { start_min: 590, end_min: 605, mark: "away" },
    { start_min: 605, end_min: 865, mark: "desk" },
  ],
};

describe("Today timeline", () => {
  it("draws one mark per run across the span", () => {
    render(<TodayPanel timeline={day} />);
    const runs = screen.getAllByRole("listitem").filter((li) => li.getAttribute("aria-label")?.includes(" to "));
    expect(runs).toHaveLength(4);
    const walked = screen.getByLabelText("09:15 to 09:50: walking");
    expect(walked.style.left).toMatch(/^19\.48/);
    expect(walked.style.width).toMatch(/^9\.09/);
    expect(screen.getByLabelText("10:05 to 14:25: at the PC")).toBeTruthy();
    expect(screen.getByText("From 08:00 to 14:25, in 5-minute slots.")).toBeTruthy();
  });

  it("labels whole hours, never more than six", () => {
    expect(hourTicks(day)).toEqual([8, 10, 12, 14]);
    expect(hourTicks({ ...day, start_min: 400, now_min: 1290 })).toEqual([9, 12, 15, 18, 21]);
    expect(hourTicks({ ...day, start_min: 480, now_min: 502 })).toEqual([8]);
    expect(hourTicks({ ...day, start_min: 485, now_min: 502 })).toEqual([]);
    expect(hourTicks({ ...day, start_min: 0, now_min: 1440 }).length).toBeLessThanOrEqual(6);
  });

  it("writes clock times", () => {
    expect(clockLabel(0)).toBe("00:00");
    expect(clockLabel(865)).toBe("14:25");
    expect(clockLabel(1440)).toBe("24:00");
    expect(todayText({ ...day, start_min: 1435, now_min: 1440 })).toBe("From 23:55 to 24:00, in 5-minute slots.");
  });

  it("never celebrates", () => {
    const { container } = render(<TodayPanel timeline={day} />);
    expect(container.textContent).not.toMatch(/best|record|streak|goal|great/i);
  });
});

describe("Strip of a picked day", () => {
  const PAST = "2025-03-04";
  const date = formatDate(new Date(`${PAST}T00:00:00`).getTime());
  const saved: TodayTimeline = {
    start_min: 520,
    now_min: 975,
    slot_min: 5,
    runs: [
      { start_min: 520, end_min: 570, mark: "desk" },
      { start_min: 570, end_min: 615, mark: "walked" },
      { start_min: 615, end_min: 975, mark: "desk" },
    ],
  };
  const answer = (result: () => Promise<unknown>) =>
    vi.mocked(invoke).mockImplementation((cmd) => (cmd === "desk_day_timeline" ? result() : Promise.resolve()));
  const asked = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "desk_day_timeline");

  afterEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(() => Promise.resolve());
  });

  it("shows today's live strip with no day picked", () => {
    answer(() => Promise.resolve(saved));
    render(<TodayPanel timeline={day} day={null} />);
    expect(screen.getByText("Today")).toBeTruthy();
    expect(screen.getByLabelText("Today's timeline")).toBeTruthy();
    expect(asked()).toHaveLength(0);
  });

  it("shows nothing with no day picked and no PC input today", () => {
    const { container } = render(<TodayPanel timeline={null} day={null} />);
    expect(container.textContent).toBe("");
  });

  it("uses the live snapshot when today is picked", () => {
    answer(() => Promise.resolve(saved));
    render(<TodayPanel timeline={day} day={todayKey()} />);
    expect(screen.getByText("Today")).toBeTruthy();
    expect(screen.getByText("From 08:00 to 14:25, in 5-minute slots.")).toBeTruthy();
    expect(asked()).toHaveLength(0);
  });

  it("shows a past day's saved strip under its date", async () => {
    answer(() => Promise.resolve(saved));
    render(<TodayPanel timeline={day} day={PAST} />);
    expect(screen.getByText(`Loading 5-minute slots for ${date}…`)).toBeTruthy();
    expect(await screen.findByLabelText(`Timeline for ${date}`)).toBeTruthy();
    expect(asked()[0][1]).toEqual({ day: PAST });
    expect(screen.getByText(date)).toBeTruthy();
    expect(screen.queryByText("Today")).toBeNull();
    // The picked day's own span, never today's.
    expect(screen.getByText("From 08:40 to 16:15, in 5-minute slots.")).toBeTruthy();
    expect(screen.getByLabelText("09:30 to 10:15: walking")).toBeTruthy();
    expect(screen.queryByText(/14:25/)).toBeNull();
  });

  it("says so when a past day has no saved slots", async () => {
    answer(() => Promise.resolve(null));
    render(<TodayPanel timeline={day} day={PAST} />);
    expect(await screen.findByText(`No 5-minute slots saved for ${date}.`)).toBeTruthy();
    expect(screen.queryByText(/From /)).toBeNull();
    expect(screen.queryByLabelText(`Timeline for ${date}`)).toBeNull();
  });

  it("shows a failed read in one line", async () => {
    answer(() => Promise.reject("database is locked"));
    render(<TodayPanel timeline={day} day={PAST} />);
    const line = await screen.findByRole("alert");
    expect(line.textContent).toBe(`Could not load 5-minute slots for ${date}: database is locked`);
  });
});

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, HistoryStats } from "../../ipc";
import type { Session } from "../../services/db/schema";
import { formatDayHeading } from "../../format";

let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(sel: (s: AppSnapshot) => T) => (current ? sel(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { HistoryPage } = await import("./HistoryPage");

const DAY = 86_400_000;

function walk(id: number, start: number): Session {
  return {
    id, start_time: start, end_time: start + 1_800_000, duration_seconds: 1800,
    distance_meters: 2000, raw_distance_meters: 2000, calories: 100, steps: 0, raw_steps: 0, estimated_steps: 0,
    avg_speed: 4, raw_avg_speed: 4, avg_incline: 0, strava_id: null, neural_heat: 0, neural_ticks: 0,
    last_hardware_time: 0, avg_heart_rate: null, max_heart_rate: null, program_name: null, program_runs: [], avg_cadence: null, climb_m: 0, backed_up: false, from_device: null,
  };
}

const now = new Date();
const RECENT = [walk(2, now.getTime() - 2 * DAY)];
// Well before the three listed months.
const OLD_START = new Date(now.getFullYear() - 1, now.getMonth(), 10, 9).getTime();
const OLD = [walk(1, OLD_START)];
const OLD_FROM = new Date(now.getFullYear() - 1, now.getMonth() - 2, 1).getTime();

function stats(oldest: number | null): HistoryStats {
  return {
    totals: { meters: 2_400_000, seconds: 2_160_000, kcal: 120_000, sessions: 1200, climb_m: 0 },
    meters_by_day: [],
    oldest_start_ms: oldest,
  };
}

function backend(older: () => unknown, oldest: number | null = OLD_START) {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === "history_sessions") return RECENT;
    if (cmd === "history_stats") return stats(oldest);
    if (cmd === "history_older") return older();
    return null;
  });
}

function show() {
  const s = structuredClone(mock);
  current = s;
  return render(<HistoryPage />);
}

beforeEach(() => vi.mocked(invoke).mockReset());

describe("History beyond the listed months", () => {
  it("shows Rust's totals over every walk, not only the listed ones", async () => {
    backend(() => ({ sessions: [], from_ms: null }));
    show();
    expect(await screen.findByText("1200")).toBeInTheDocument();
    expect(screen.getByText("2400.0")).toBeInTheDocument();
  });

  it("names the range the totals cover", async () => {
    backend(() => ({ sessions: [], from_ms: null }));
    show();
    expect(await screen.findByText("Last 7 days")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("radio", { name: "30 days" }));
    expect(await screen.findByText("Last 30 days")).toBeInTheDocument();
  });

  it("leads with one line and no zero cards when nothing was ever walked", async () => {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "history_sessions") return [];
      if (cmd === "history_stats") return { ...stats(null), totals: { meters: 0, seconds: 0, kcal: 0, sessions: 0 } };
      return null;
    });
    show();
    expect(await screen.findByTestId("history-empty")).toHaveTextContent("No walks yet.");
    expect(screen.queryByText("Last 7 days")).toBeNull();
    expect(screen.queryByText("Past year")).toBeNull();
  });

  it("lists older months on demand, with the result under the button", async () => {
    backend(() => ({ sessions: OLD, from_ms: OLD_FROM }));
    show();
    fireEvent.click(await screen.findByRole("radio", { name: "All" }));
    fireEvent.click(await screen.findByRole("button", { name: "Load older walks" }));
    const older = screen.getByTestId("history-older");
    const month = new Date(OLD_FROM).toLocaleDateString([], { month: "long", year: "numeric" });
    expect(await within(older).findByText("Loaded 1 older walk.")).toBeInTheDocument();
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("history_older", { beforeMs: expect.any(Number) as number });
    expect(within(older).getByText(`Walks listed back to ${month}.`)).toBeInTheDocument();
    // Every walk is listed now, so the button goes.
    await waitFor(() => expect(within(older).queryByRole("button", { name: "Load older walks" })).toBeNull());
    expect(screen.getByRole("heading", { name: formatDayHeading(OLD_START) })).toBeInTheDocument();
  });

  it("says so when no older walk is saved", async () => {
    backend(() => ({ sessions: [], from_ms: null }));
    show();
    fireEvent.click(await screen.findByRole("radio", { name: "All" }));
    fireEvent.click(await screen.findByRole("button", { name: "Load older walks" }));
    expect(await screen.findByText("No older walks saved.")).toBeInTheDocument();
  });

  it("offers nothing older for the last 7 days or with every walk listed", async () => {
    backend(() => ({ sessions: [], from_ms: null }));
    const { unmount } = show();
    await screen.findByText("1200");
    expect(screen.queryByTestId("history-older")).toBeNull();
    unmount();
    backend(() => ({ sessions: [], from_ms: null }), RECENT[0].start_time);
    show();
    fireEvent.click(await screen.findByRole("radio", { name: "All" }));
    await screen.findByText("1200");
    expect(screen.queryByTestId("history-older")).toBeNull();
  });
});

describe("DAILY_UPLINK on History", () => {
  // Today even just after midnight.
  const TODAY_START = Math.max(new Date().setHours(0, 0, 30, 0), Date.now() - 60_000 * 45);
  function today(connected: boolean, blocked: string | null = null) {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "history_sessions") return [walk(7, TODAY_START), ...RECENT];
      if (cmd === "history_stats") return stats(OLD_START);
      return null;
    });
    const s = structuredClone(mock);
    s.strava.connected = connected;
    s.strava.today = { walks: blocked ? 0 : 1, distance_km: blocked ? 0 : 2, on_strava: blocked ? 1 : 0, blocked, note: null };
    current = s;
    return render(<HistoryPage />);
  }

  it("sits on today's heading while Strava is linked", async () => {
    today(true);
    const uplink = await screen.findByTestId("daily-uplink");
    expect(within(uplink).getByRole("button", { name: /UPLINK TODAY/ })).toBeEnabled();
    expect(screen.getAllByTestId("daily-uplink")).toHaveLength(1);
  });

  it("shows only Rust's reason, no greyed-out button, with nothing to send", async () => {
    today(true, "Today's walks are on Strava.");
    const uplink = await screen.findByTestId("daily-uplink");
    expect(within(uplink).getByText("Today's walks are on Strava.")).toBeInTheDocument();
    expect(within(uplink).queryByRole("button", { name: /UPLINK TODAY/ })).toBeNull();
  });

  it("stays off History without a Strava account", async () => {
    today(false);
    await screen.findAllByText(formatDayHeading(TODAY_START));
    expect(screen.queryByTestId("daily-uplink")).toBeNull();
  });
});

describe("History program filter", () => {
  function programWalks(list: Session[]) {
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "history_sessions") return list;
      if (cmd === "history_stats") return stats(list[list.length - 1]?.start_time ?? null);
      return null;
    });
    return show();
  }
  // Hours apart, so History never joins them into one row.
  // The mock snapshot's programs: Workday is id 2, Brisk id 5.
  const IDS: Record<string, number> = { Workday: 2, Brisk: 5 };
  const at = (id: number, daysAgo: number, program_name: string | null): Session => ({
    ...walk(id, now.getTime() - daysAgo * DAY - id * 3_600_000),
    program_name,
    program_runs: (program_name?.split(" + ") ?? []).map((name) => ({ id: IDS[name] ?? null, name })),
  });

  it("is offered only while a walk in History ran a program", async () => {
    programWalks([at(1, 1, null)]);
    await screen.findByText("1200");
    expect(screen.queryByRole("combobox", { name: "Show walks of one program" })).toBeNull();
  });

  it("narrows the list and totals to one program, and one control clears it", async () => {
    programWalks([at(3, 1, "Workday + Brisk"), at(2, 2, "Brisk"), at(1, 3, null)]);
    const select = await screen.findByRole("combobox", { name: "Show walks of one program" });
    expect([...select.querySelectorAll("option")].map((o) => o.textContent)).toEqual(["All walks", "Brisk", "Workday"]);
    // Rust's totals until a program is chosen.
    expect(screen.getByText("1200")).toBeInTheDocument();

    fireEvent.change(select, { target: { value: "id:2" } });
    // One walk of 2.0 km in 30 min: the totals are the listed Workday walks'.
    const distance = () => screen.getByText("Distance").parentElement?.textContent;
    await waitFor(() => expect(distance()).toBe("Distance2.0km"));
    expect(screen.queryByText("1200")).toBeNull();
    expect(screen.getAllByTitle("Workday").length).toBeGreaterThan(1);
    expect(screen.queryAllByTitle("Brisk")).toHaveLength(1);

    fireEvent.change(select, { target: { value: "id:5" } });
    await waitFor(() => expect(distance()).toBe("Distance4.0km"));

    fireEvent.change(select, { target: { value: "" } });
    expect(await screen.findByText("1200")).toBeInTheDocument();
  });

  it("names the program when none of its walks fall in the time frame", async () => {
    programWalks([at(2, 1, null), at(1, 20, "Workday")]);
    fireEvent.change(await screen.findByRole("combobox", { name: "Show walks of one program" }), {
      target: { value: "id:2" },
    });
    expect(await screen.findByText("No Workday walks in the chosen time frame.")).toBeInTheDocument();
  });

  it("keeps a renamed program's walks under its name now (#603)", async () => {
    // Walk 1 ran Workday (id 2) before it was renamed from "Work day".
    programWalks([{ ...at(2, 1, "Workday"), program_runs: [{ id: 2, name: "Workday" }] }, { ...at(1, 2, null), program_name: "Work day", program_runs: [{ id: 2, name: "Work day" }] }]);
    const select = await screen.findByRole("combobox", { name: "Show walks of one program" });
    expect([...select.querySelectorAll("option")].map((o) => o.textContent)).toEqual(["All walks", "Workday"]);
    fireEvent.change(select, { target: { value: "id:2" } });
    const distance = () => screen.getByText("Distance").parentElement?.textContent;
    await waitFor(() => expect(distance()).toBe("Distance4.0km"));
    expect(screen.queryByTitle("Work day")).toBeNull();
  });
});

describe("History's Walks and Patterns tabs", () => {
  it("opens on the walks, with the cards that read across weeks on Patterns", async () => {
    backend(() => ({ sessions: [], from_ms: null }));
    show();
    expect(await screen.findByTestId("session-list")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Walks" })).toHaveAttribute("aria-checked", "true");
    expect(screen.queryByText("Past year")).toBeNull();

    fireEvent.click(screen.getByRole("radio", { name: "Patterns" }));
    expect(screen.getByText("Past year")).toBeInTheDocument();
    expect(screen.queryByTestId("session-list")).toBeNull();
    expect(screen.queryByText("Last 7 days")).toBeNull();
  });

  it("lists a day picked in the calendar on Walks", async () => {
    const day = new Date(RECENT[0].start_time);
    const key = `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}`;
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "history_sessions" || cmd === "history_day") return RECENT;
      if (cmd === "history_stats") return { ...stats(OLD_START), meters_by_day: [{ day: key, meters: 2000 }] };
      return null;
    });
    show();
    await screen.findByTestId("session-list");
    fireEvent.click(screen.getByRole("radio", { name: "Patterns" }));
    const cells = within(screen.getByRole("group", { name: "Distance by day, past year" })).getAllByRole("button");
    const cell = cells.find((c) => c.getAttribute("aria-disabled") == null);
    expect(cell).toBeDefined();
    fireEvent.click(cell!);
    expect(screen.getByRole("radio", { name: "Walks" })).toHaveAttribute("aria-checked", "true");
    expect(await screen.findByText("Clear day filter")).toBeInTheDocument();
  });
});

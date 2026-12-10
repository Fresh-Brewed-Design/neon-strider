import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../../ipc";

let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(select: (s: AppSnapshot) => T) => (current ? select(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { LivePage } = await import("./LivePage");
const { resetOfferNotNow } = await import("../system/calibration/offerNotNow");

/** The Live page's stats, in the order the page lists them. */
const statIds = () => [...document.querySelectorAll("[data-testid='live-stats'] [data-stat]")].map((e) => e.getAttribute("data-stat"));

/** A stat's row on the Live page. */
const statRow = (id: string) => document.querySelector<HTMLElement>(`[data-testid='live-stats'] [data-stat='${id}']`)!;

const speedsSent = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, a]) => (a as { command: { type: string; kmh?: number } }).command)
    .filter((c) => c.type === "set_speed")
    .map((c) => c.kmh as number);

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  resetOfferNotNow();
  current = structuredClone(mock);
  current.connection.connected = true;
  current.deck.min_speed_kmh = 0.93;
  current.deck.max_speed_kmh = 6.2;
  current.deck.speed_steps = [];
});

describe("Live page speed slider", () => {
  it("starts at the belt's floor", () => {
    render(<LivePage />);
    const [speed] = screen.getAllByRole("slider");
    expect(speed).toHaveAttribute("min", "0.93");
  });

  it("never sends 0 when dragged to its lowest position", async () => {
    render(<LivePage />);
    const [speed] = screen.getAllByRole("slider");
    for (const v of ["2", "1", "0.5", "0"]) {
      await act(async () => fireEvent.change(speed, { target: { value: v } }));
    }
    const sent = speedsSent();
    expect(sent.length).toBeGreaterThan(0);
    expect(Math.min(...sent)).toBeGreaterThanOrEqual(0.93);
  });
});

describe("Live page STEP_MAP", () => {
  beforeEach(() => localStorage.clear());

  it("shows the running program's steps in place of the stats until switched", () => {
    render(<LivePage />);
    expect(screen.getByRole("list", { name: "Program steps" })).toBeInTheDocument();
    expect(screen.queryByText("DECK_CYCLES")).not.toBeInTheDocument();

    const view = screen.getByRole("group", { name: "Step map or stats" });
    expect(within(view).getByRole("button", { name: /map/i })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(within(view).getByRole("button", { name: /stats/i }));
    expect(screen.queryByRole("list", { name: "Program steps" })).not.toBeInTheDocument();
    expect(screen.getByText("DECK_CYCLES")).toBeInTheDocument();
    expect(within(view).getByRole("button", { name: /stats/i })).toHaveAttribute("aria-pressed", "true");
    expect(localStorage.getItem("liveStepMap")).toBe("closed");
  });

  it("keeps time, distance and today's distance in view beside the map", () => {
    current!.session.duration_s = 754;
    current!.session.distance_m = 1234;
    current!.session.daily_distance_m = 4560;
    current!.session.daily_time_s = 8_040;
    render(<LivePage />);
    const readout = screen.getByRole("group", { name: "Walk stats" });
    expect(readout).toHaveTextContent("TIME 12:34");
    // Units lower case away from the HUD's stat cells.
    expect(readout).toHaveTextContent("DIST 1.23 km");
    expect(readout).toHaveTextContent("TODAY 4.56 km · 2h 14m");

    fireEvent.click(screen.getByRole("button", { name: /stats/i }));
    expect(screen.queryByRole("group", { name: "Walk stats" })).not.toBeInTheDocument();
  });

  it("keeps the stats with no program running", () => {
    current!.active_program = null;
    render(<LivePage />);
    expect(screen.queryByRole("list", { name: "Program steps" })).not.toBeInTheDocument();
    expect(screen.getByText("DECK_CYCLES")).toBeInTheDocument();
  });

  it("shows today's walking time and DESK TIME WALKED's hours under the number, on the plain line's row", () => {
    current!.active_program = null;
    current!.session.daily_distance_m = 6_200;
    current!.session.daily_time_s = 8_040;
    render(<LivePage />);
    expect(within(statRow("DAILY")).getByTestId("stat-reading")).toHaveTextContent("6.20 km");
    expect(within(statRow("DAILY")).getByTestId("stat-beside")).toHaveTextContent("2h 14m");
    const walked = statRow("PC_WALK_SHARE");
    // One place for every detail, whatever its words: the plain line keeps its place under the name.
    const plain = within(walked).getByText("PC time spent walking");
    expect(plain.parentElement).toContainElement(within(walked).getByTestId("stat-beside"));
    expect(within(walked).getByTestId("stat-beside")).toHaveTextContent(/of/);
    expect(within(walked).getByTestId("stat-reading")).not.toHaveTextContent(/of/);
    expect(walked).not.toHaveAttribute("title");
  });

  it("keeps DESK TIME WALKED's plain line under its name until desk time is measured", () => {
    current!.active_program = null;
    current!.pc_walk_share = { ...current!.pc_walk_share, active_s: 0, walked_s: 0 };
    render(<LivePage />);
    const walked = statRow("PC_WALK_SHARE");
    expect(within(walked).getByText("PC time spent walking").parentElement!.previousElementSibling).toHaveTextContent("DESK TIME WALKED");
    expect(within(walked).queryByTestId("stat-beside")).toBeNull();
  });

  it("writes a daily target under DAILY_TOTAL's km, before today's walking time", () => {
    current!.active_program = null;
    current!.session.daily_distance_m = 3_200;
    current!.session.daily_time_s = 4_740;
    current!.daily_quota = { ...current!.daily_quota, target_km: 5 };
    render(<LivePage />);
    expect(within(statRow("DAILY")).getByTestId("stat-reading")).toHaveTextContent(/^3\.20 km$/);
    expect(within(statRow("DAILY")).getByTestId("stat-beside")).toHaveTextContent(/^\/ 5\.0 km · 1h 19m$/);
    expect(within(statRow("DAILY")).getByTestId("quota-bar")).toBeInTheDocument();
  });

  it("lists every stat at once, whatever else shows: Neural flow, a heart rate chart, a program card", () => {
    localStorage.setItem("liveStepMap", "closed");
    current!.neural.enabled = true;
    current!.heart_rate.history = [100, 101, 102];
    current!.calls.quiet_now = true;
    current!.calls.quiet_now_back_kmh = 3.5;
    render(<LivePage />);
    expect(statIds()).toEqual([
      "TIMER",
      "DISTANCE",
      "ALTITUDE_GAIN",
      "STEPS",
      "CADENCE",
      "CALORIES",
      "DAILY",
      "PC_WALK_SHARE",
      "ODOMETER",
      "NEURAL",
      "HEART_RATE",
    ]);
    expect(within(statRow("HEART_RATE")).getByTestId("sparkline")).toBeInTheDocument();
  });

  it("groups the stats by the time they cover", () => {
    current!.active_program = null;
    render(<LivePage />);
    const names = (group: string) => [...screen.getByRole("region", { name: group }).querySelectorAll("[data-stat]")].map((e) => e.getAttribute("data-stat"));
    expect(names("This walk")).toEqual(["TIMER", "DISTANCE", "ALTITUDE_GAIN", "STEPS", "CADENCE", "CALORIES"]);
    expect(names("Today and all time")).toEqual(["DAILY", "PC_WALK_SHARE", "ODOMETER"]);
    expect(names("Now")).toEqual(["NEURAL", "HEART_RATE"]);
  });

  it("leaves no stat of the registry off the page", async () => {
    const { UNGROUPED } = await import("../live/statGroups");
    expect(UNGROUPED).toEqual([]);
  });

  it("drops NEURAL_FLUIDITY while Neural flow is off, and nothing else", () => {
    current!.active_program = null;
    current!.neural.enabled = false;
    render(<LivePage />);
    expect(statIds()).not.toContain("NEURAL");
    expect(statIds()).toHaveLength(10);
  });

  it("shows GAIT_TEMPO's number in white with its unit in lower case, pin and offline dimming included", () => {
    current!.active_program = null;
    current!.session.cadence_spm = 104;
    current!.hud.widgets = [...current!.hud.widgets.filter((w) => w !== "CADENCE"), "CADENCE"];
    current!.connection.connected = false;
    render(<LivePage />);
    const row = statRow("CADENCE");
    const reading = within(row).getByTestId("stat-reading");
    expect(reading).toHaveTextContent("104 spm");
    // The number and unit are cells of the column's grid, each dimmed.
    for (const cell of Array.from(reading.children)) expect(cell).toHaveClass("opacity-45");
    expect(reading.querySelector(".font-digital")).toHaveClass("text-white");
    expect(within(row).getByRole("button", { name: "Remove from HUD" })).toHaveAttribute("aria-pressed", "true");
  });

  it("keeps today's green and the climb's magenta, and every other number white", () => {
    current!.active_program = null;
    render(<LivePage />);
    const tone = (id: string) => within(statRow(id)).getByTestId("stat-reading").querySelector(".font-digital")!;
    expect(tone("DAILY")).toHaveClass("text-emerald-400");
    expect(tone("PC_WALK_SHARE")).toHaveClass("text-emerald-400");
    expect(tone("ALTITUDE_GAIN")).toHaveClass("text-neon-magenta");
    expect(tone("DISTANCE")).toHaveClass("text-white");
  });

  it("writes a percentage against its number", () => {
    current!.active_program = null;
    current!.neural.enabled = true;
    current!.neural.factor = 0.94;
    render(<LivePage />);
    expect(within(statRow("NEURAL")).getByTestId("stat-reading")).toHaveTextContent(/^94%$/);
  });

  it("lines the two columns' rows up on one set of rows, taller while no program card takes the room", () => {
    localStorage.setItem("liveStepMap", "closed");
    const first = render(<LivePage />);
    expect(statRow("TIMER")).not.toHaveClass("min-h-10");
    first.unmount();
    current!.active_program = null;
    render(<LivePage />);
    expect(statRow("TIMER")).toHaveClass("min-h-10");
    // The groups' rows are their column's, and the columns' the panel's (subgrid), not stretched.
    expect(screen.getByRole("region", { name: "This walk" })).toHaveClass("grid-rows-subgrid");
    expect(screen.getByRole("region", { name: "This walk" }).parentElement).toHaveClass("grid-rows-subgrid");
    expect(screen.getByTestId("live-stats").closest(".hacker-panel")).not.toHaveClass("flex-1");
  });

  it("shows no stat while STEP_MAP holds the stats' place", () => {
    render(<LivePage />);
    expect(screen.getByRole("list", { name: "Program steps" })).toBeInTheDocument();
    expect(statIds()).toEqual([]);
  });

  it("puts each stat's plain line under its codename", () => {
    current!.active_program = null;
    render(<LivePage />);
    for (const [codename, plain] of [
      ["DECK_CYCLES", "walk time"],
      ["DISPLACEMENT", "walk distance"],
      ["DAILY_TOTAL", "distance today"],
      ["LIFETIME_ODOMETER", "all-time distance"],
    ]) {
      const line = screen.getByText(plain);
      expect(line.parentElement!.previousElementSibling?.textContent).toBe(codename);
    }
  });
});

describe("Live page ALTITUDE_GAIN", () => {
  it("shows the metres climbed under the walk's distance", () => {
    current!.active_program = null;
    current!.session.climb_m = 42.7;
    render(<LivePage />);
    expect(statIds().indexOf("ALTITUDE_GAIN")).toBe(statIds().indexOf("DISTANCE") + 1);
    const row = statRow("ALTITUDE_GAIN");
    expect(within(row).getByText("metres climbed")).toBeInTheDocument();
    expect(within(row).getByTestId("stat-reading")).toHaveTextContent("42 m");
  });
});

describe("Live page offline", () => {
  it("dims the last readings the treadmill sent, as the HUD does", () => {
    current!.connection.connected = false;
    current!.active_program = null;
    render(<LivePage />);
    for (const title of ["Scroll to change speed.", "Scroll to change incline."]) {
      expect(screen.getByTitle(title)).toHaveClass("opacity-45");
    }
    expect(screen.getByText("DISPLACEMENT").closest(".hacker-panel")!.querySelector(".opacity-45")).not.toBeNull();
  });

  it("dims the walk stats beside STEP_MAP", () => {
    current!.connection.connected = false;
    render(<LivePage />);
    expect(screen.getByRole("group", { name: "Walk stats" })).toHaveClass("opacity-45");
  });

  it("leaves the readings bright while linked", () => {
    render(<LivePage />);
    expect(screen.getByTitle("Scroll to change speed.")).not.toHaveClass("opacity-45");
    expect(screen.getByRole("group", { name: "Walk stats" })).not.toHaveClass("opacity-45");
  });
});

describe("Live page WHEEL_JOG", () => {
  const nudges = () =>
    vi
      .mocked(invoke)
      .mock.calls.filter(([cmd]) => cmd === "dispatch")
      .map(([, a]) => (a as { command: { type: string } }).command)
      .filter((c) => c.type === "nudge_speed" || c.type === "nudge_incline");

  it("steps speed and incline with the wheel over the readings while on", async () => {
    render(<LivePage />);
    await act(async () => {
      fireEvent.wheel(screen.getByTitle("Scroll to change speed."), { deltaY: -100 });
      fireEvent.wheel(screen.getByTitle("Scroll to change incline."), { deltaY: 100 });
    });
    expect(nudges()).toEqual([
      { type: "nudge_speed", up: true },
      { type: "nudge_incline", up: false },
    ]);
  });

  it("does nothing with the wheel and drops the scroll tooltips while off", async () => {
    current!.wheel_steps = { enabled: false };
    render(<LivePage />);
    expect(screen.queryByTitle("Scroll to change speed.")).toBeNull();
    expect(screen.queryByTitle("Scroll to change incline.")).toBeNull();
    const readings = screen.getAllByTestId("axis-reading");
    expect(readings).toHaveLength(2);
    for (const reading of readings) {
      expect(reading).not.toHaveAttribute("title");
      await act(async () => fireEvent.wheel(reading, { deltaY: -100 }));
    }
    expect(nudges()).toEqual([]);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Velocity up" })));
    expect(nudges()).toEqual([{ type: "nudge_speed", up: true }]);
  });
});

describe("Live page QUIET", () => {
  it("shows the quiet speed and the speed QUIET puts back while it holds the belt", () => {
    current!.calls = { ...current!.calls, quiet_kmh: 2, quiet_now: true, quiet_now_back_kmh: 3.5 };
    render(<LivePage />);
    const line = screen.getByText(/QUIET \/\/ DAMPED/).closest("[role='status']")!;
    expect(line).toHaveTextContent("QUIET // DAMPED 2.0 km/h");
    expect(line).toHaveTextContent("QUIET again puts 3.5 km/h back.");
  });

  it("shows nothing while QUIET is off", () => {
    current!.calls = { ...current!.calls, quiet_now: false, quiet_now_back_kmh: null };
    render(<LivePage />);
    expect(screen.queryByText(/QUIET \/\/ DAMPED/)).not.toBeInTheDocument();
  });
});

describe("Live page STASIS clock", () => {
  it("shows how long the belt has been paused beside Velocity's pin, never on Re-jack", () => {
    current!.deck = { ...current!.deck, status: "Paused", speed_kmh: 0, paused_for_s: 3909 };
    current!.active_program = null;
    render(<LivePage />);
    const clock = screen.getByRole("status", { name: "STASIS 1h05" });
    expect(clock).toHaveAttribute("title", "Time since your belt paused.");
    // After Velocity's name, beside its pin (wrapping under the name when the row is short); the
    // pin keeps the title line's end.
    const title = clock.closest(".grid")!;
    expect(title.firstElementChild!.firstElementChild).toHaveTextContent(/^Velocity$/);
    expect(title.firstElementChild).toContainElement(clock);
    expect(within(title.lastElementChild as HTMLElement).getByRole("button", { name: /HUD/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "RE-JACK resume belt" })).toBeInTheDocument();
  });

  it("shows nothing while the belt moves", () => {
    current!.deck = { ...current!.deck, status: "Running", speed_kmh: 3, paused_for_s: null };
    render(<LivePage />);
    expect(screen.queryByTestId("live-stasis-clock")).toBeNull();
  });
});

describe("Live page maintenance banner", () => {
  it("sits in the header, so the page keeps its height at 760x600", () => {
    current!.maintenance.due = true;
    const { container } = render(<LivePage />);
    const banner = screen.getByText(/Belt service due/).closest("[role=status]")!;
    expect(banner.closest("header")).not.toBeNull();
    // The body is the scroll container; nothing in it is the banner.
    const body = container.querySelector("section > div.overflow-y-auto")!;
    expect(body.contains(banner)).toBe(false);
  });

  it("stacks with a header warning instead of adding body height", () => {
    current!.maintenance.due = true;
    current!.deck.standby = true;
    render(<LivePage />);
    const header = document.querySelector("header")!;
    expect(header).toHaveTextContent(/Belt service due/);
    expect(header).toHaveTextContent(/off or asleep/);
  });
});

describe("Live page calibration offer", () => {
  const order = (a: Node, b: Node) => a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING;

  it("shows under the belt controls, so its arrival and SKIP never move them", () => {
    current!.calibration.offer = true;
    render(<LivePage onCalibrate={() => {}} />);
    const offer = screen.getByRole("region", { name: "Calibrate your treadmill" });
    for (const control of [
      screen.getByRole("slider", { name: "Velocity target" }),
      screen.getByRole("slider", { name: "Tilt target" }),
      screen.getByRole("button", { name: /hold/i }),
      screen.getByRole("button", { name: /dump/i }),
    ]) {
      expect(order(control, offer)).toBeTruthy();
    }
  });

  it("stands in the stats' place, so the page keeps its height (#438)", () => {
    current!.calibration.offer = true;
    current!.active_program = null;
    render(<LivePage onCalibrate={() => {}} />);
    const offer = screen.getByRole("region", { name: "Calibrate your treadmill" });
    // The stats tiles and the offer's hint would add the height the page cannot spare.
    expect(screen.queryByText("DECK_CYCLES")).not.toBeInTheDocument();
    expect(within(offer).queryByText(/times your belt at a few speeds/)).toBeNull();
    expect(within(offer).getByText("Your treadmill has no calibration yet.")).toBeInTheDocument();
    expect(within(offer).getByRole("button", { name: "Calibrate" })).toBeInTheDocument();
    expect(within(offer).getByRole("button", { name: "Not now" })).toBeInTheDocument();
    expect(within(offer).getByRole("button", { name: "Don't ask again" })).toBeInTheDocument();
  });

  it("takes STEP_MAP's place under the program card while a program runs, so Live never scrolls", async () => {
    current!.calibration.offer = true;
    render(<LivePage onCalibrate={() => {}} />);
    const offer = screen.getByRole("region", { name: "Calibrate your treadmill" });
    expect(order(screen.getByRole("button", { name: /^END/ }), offer)).toBeTruthy();
    expect(screen.queryByRole("list", { name: "Program steps" })).not.toBeInTheDocument();
    // NOT NOW brings STEP_MAP back.
    await act(async () => fireEvent.click(within(offer).getByRole("button", { name: "Not now" })));
    expect(screen.getByRole("list", { name: "Program steps" })).toBeInTheDocument();
  });

  it("stays out of the page without a way to open calibration", () => {
    current!.calibration.offer = true;
    render(<LivePage />);
    expect(screen.queryByRole("region", { name: "Calibrate your treadmill" })).toBeNull();
  });
});

describe("Live page units (STYLE.md rules 14 and 15)", () => {
  it("writes tilt presets with one decimal and % against the number", () => {
    current!.active_program = null;
    render(<LivePage />);
    const tilt = screen.getByRole("slider", { name: "Tilt target" }).closest(".lineup-item")!;
    expect(within(tilt as HTMLElement).getByRole("button", { name: "0.0%" })).toBeInTheDocument();
    expect(within(tilt as HTMLElement).queryByRole("button", { name: "0%" })).toBeNull();
  });

  it("writes the stats' units in lower case", () => {
    current!.active_program = null;
    render(<LivePage />);
    const odo = within(statRow("ODOMETER")).getByTestId("stat-reading");
    expect(odo).toHaveTextContent(/km$/);
    expect(odo.textContent).not.toContain("KM");
  });
});

describe("Live page program controls", () => {
  it("has one pause while a program walks: the main button's HOLD", () => {
    current!.deck = { ...current!.deck, status: "Running", speed_kmh: 3 };
    current!.active_program = { ...current!.active_program!, phase: "walking", paused: false, wait: null };
    render(<LivePage />);
    expect(screen.getAllByRole("button", { name: /hold/i })).toHaveLength(1);
    expect(screen.queryByRole("button", { name: /stasis/i })).toBeNull();
  });

  it("has one GO, with one line, while a program waits for GO", () => {
    current!.deck = { ...current!.deck, status: "Stopped", speed_kmh: 0 };
    current!.active_program = { ...current!.active_program!, phase: "walking", paused: true, wait: "rest_complete" };
    render(<LivePage />);
    expect(screen.getAllByRole("button", { name: /^GO/ }).map((b) => b.textContent)).toEqual(["GO start belt"]);
    expect(screen.queryByText(/GO starts your belt/)).toBeNull();
  });

  it("dims the program offline and keeps only END, which promises nothing about your belt", () => {
    current!.connection = { ...current!.connection, connected: false };
    render(<LivePage />);
    expect(screen.getByTestId("program-head")).toHaveClass("opacity-45");
    expect(screen.getByRole("button", { name: "NEXT skip step" })).toBeDisabled();
    const end = screen.getByRole("button", { name: "END end program" });
    expect(end).toBeEnabled();
  });
});

describe("Live page header", () => {
  it("is marked to hide its title in a short window, keeping it for screen readers", () => {
    render(<LivePage />);
    const header = document.querySelector("header")!;
    expect(header).toHaveClass("dash-page-fit");
    expect(screen.getByRole("heading", { name: "Live" })).toBeInTheDocument();
  });
});

describe("Live page speed trace", () => {
  it("draws VELOCITY's trace in the speed panel only while Rust sends one", () => {
    const velocity = () => screen.getAllByRole("slider")[0].closest(".lineup-item") as HTMLElement;
    const { rerender } = render(<LivePage />);
    expect(within(velocity()).queryByTestId("sparkline")).toBeNull();
    current = { ...(current as AppSnapshot), speed_trace: [3.4, 3.5, null, 3.5] };
    rerender(<LivePage />);
    expect(within(velocity()).getByTestId("sparkline")).toBeTruthy();
  });
});

describe("Live page lineups", () => {
  it("lays VELOCITY and TILT on one lineup of four lines, each card a lineup item of four rows", () => {
    render(<LivePage />);
    const cards = Array.from(document.querySelectorAll(".lineup > .lineup-item.hacker-panel"));
    expect(cards).toHaveLength(2);
    expect(cards[0].parentElement).toBe(cards[1].parentElement);
    expect((cards[0].parentElement as HTMLElement).style.getPropertyValue("--lines")).toBe("4");
    // Each card's rows (name, reading, slider, presets with their status) are its direct children.
    for (const card of cards) expect(card.querySelectorAll(":scope > :not(:empty)")).toHaveLength(4);
    // No layout of its own for a narrow card: nothing reads a measured width.
    expect(cards[0].className).not.toMatch(/@container|axis-narrow/);
    expect(cards[0].parentElement!.parentElement!.className).not.toMatch(/@container/);
  });

  it("puts ENGAGE and DUMP in one wrap row with one text size, their padding making their height", () => {
    current!.active_program = null;
    render(<LivePage />);
    const dump = screen.getByRole("button", { name: /dump/i });
    const group = dump.parentElement!;
    expect(group).toHaveClass("wrap-group");
    expect(group.parentElement).toHaveClass("wrap-row");
    expect(group.children).toHaveLength(2);
    for (const b of Array.from(group.children)) {
      expect(b).toHaveClass("wrap-item");
      expect(b.className).not.toMatch(/(^|\s)(min-h-\S+|h-11|w-32|text-sm)(\s|$)/);
    }
  });

  it("puts each stat's number on its codename's line, in its column's grid", () => {
    current!.active_program = null;
    render(<LivePage />);
    const row = document.querySelector('[data-stat="DAILY"]')!;
    expect(row).toHaveClass("grid-cols-subgrid");
    const number = within(row as HTMLElement).getByTestId("stat-reading").firstElementChild!;
    expect(number).toHaveClass("row-start-1");
  });
});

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

/** The codenames on the Live page's stat tiles, in order. */
const tileNames = () =>
  [...document.querySelectorAll("[data-testid='live-stats'] > * > div:first-child > div:first-child > span:first-child")].map(
    (e) => e.textContent ?? "",
  );

/** The lines of stats that gave way (`MoreStats`): beside the title, then under the tiles. */
const moreLines = () => screen.queryAllByRole("group", { name: "More stats" });

/** The codenames on the first line of more stats, in order. */
const moreNames = () => {
  const [line] = moreLines();
  return line ? [...line.querySelectorAll("[title] > span:first-child")].map((e) => e.textContent ?? "") : [];
};

const speedsSent = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, a]) => (a as { command: { type: string; kmh?: number } }).command)
    .filter((c) => c.type === "set_speed")
    .map((c) => c.kmh as number);

beforeEach(() => {
  vi.mocked(invoke).mockClear();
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
    expect(readout).toHaveTextContent("DIST 1.23 KM");
    expect(readout).toHaveTextContent("TODAY 4.56 KM · 2h 14m");

    fireEvent.click(screen.getByRole("button", { name: /stats/i }));
    expect(screen.queryByRole("group", { name: "Walk stats" })).not.toBeInTheDocument();
  });

  it("keeps the stats with no program running", () => {
    current!.active_program = null;
    render(<LivePage />);
    expect(screen.queryByRole("list", { name: "Program steps" })).not.toBeInTheDocument();
    expect(screen.getByText("DECK_CYCLES")).toBeInTheDocument();
  });

  it("shows today's walking time on the DAILY_TOTAL tile", () => {
    current!.active_program = null;
    current!.session.daily_distance_m = 6_200;
    current!.session.daily_time_s = 8_040;
    render(<LivePage />);
    const tile = screen.getByText("DAILY_TOTAL").closest("[class*='@container']")!;
    expect(tile).toHaveTextContent("6.20KM");
    expect(tile).toHaveTextContent("2h 14m");
    // The time can't break, so on a narrow tile it drops under the km; DESK TIME WALKED's line breaks inside instead.
    expect(screen.getByText("2h 14m").parentElement).toHaveClass("flex-wrap");
    const walked = screen.getByText("DESK TIME WALKED").closest("[class*='@container']")!;
    expect(walked.querySelector(".flex-wrap")).toBeNull();
  });

  it("keeps three rows of tiles: ALTITUDE_GAIN, GAIT_TEMPO, then DESK TIME WALKED give way to the line of more stats", () => {
    current!.active_program = null;
    current!.neural.enabled = false;
    const first = render(<LivePage />);
    expect(tileNames()).toContain("GAIT_TEMPO");
    expect(tileNames()).toContain("DESK TIME WALKED");
    expect(moreNames()).toEqual(["ALTITUDE_GAIN"]);
    first.unmount();
    // Neural flow on: one tile too many, and GAIT_TEMPO joins ALTITUDE_GAIN on the line.
    current!.neural.enabled = true;
    const second = render(<LivePage />);
    expect(tileNames()).not.toContain("GAIT_TEMPO");
    expect(tileNames()).toContain("DESK TIME WALKED");
    expect(moreNames()).toEqual(["ALTITUDE_GAIN", "GAIT_TEMPO"]);
    second.unmount();
    // A heart rate sensor's chart (two tiles) with Neural flow off: DESK TIME WALKED keeps its tile.
    current!.neural.enabled = false;
    current!.heart_rate.history = [100, 101, 102];
    const third = render(<LivePage />);
    expect(tileNames()).toContain("DESK TIME WALKED");
    expect(tileNames()).toContain("PULSE_RATE");
    expect(moreNames()).toEqual(["ALTITUDE_GAIN", "GAIT_TEMPO"]);
    third.unmount();
    // Chart and Neural flow both: DESK TIME WALKED gives way too, and nothing is dropped.
    current!.neural.enabled = true;
    render(<LivePage />);
    expect(tileNames()).not.toContain("DESK TIME WALKED");
    expect(moreNames()).toEqual(["ALTITUDE_GAIN", "GAIT_TEMPO", "DESK TIME WALKED"]);
    expect([...tileNames(), ...moreNames()].sort()).toEqual(
      [
        "DECK_CYCLES",
        "DISPLACEMENT",
        "LOCOMOTION_INC",
        "GAIT_TEMPO",
        "METABOLIC_BURN",
        "DAILY_TOTAL",
        "NEURAL_FLUIDITY",
        "LIFETIME_ODOMETER",
        "DESK TIME WALKED",
        "PULSE_RATE",
        "ALTITUDE_GAIN",
      ].sort(),
    );
  });

  it("shows GAIT_TEMPO's value in its tone with its unit in lower case, pin and offline dimming included", () => {
    current!.active_program = null;
    current!.neural.enabled = true;
    current!.session.cadence_spm = 104;
    current!.hud.widgets = [...current!.hud.widgets.filter((w) => w !== "CADENCE"), "CADENCE"];
    current!.connection.connected = false;
    render(<LivePage />);
    const line = within(moreLines()[0]).getByText("GAIT_TEMPO").parentElement!;
    expect(line).toHaveTextContent("GAIT_TEMPO104spm");
    const value = within(line).getByText("spm").parentElement!;
    expect(value).toHaveClass("text-neon-cyan", "opacity-45");
    expect(within(line).getByRole("button", { name: "Remove from HUD" })).toHaveAttribute("aria-pressed", "true");
  });

  it("sits beside the title at 100 % text and under the tiles at a larger text size", () => {
    current!.active_program = null;
    current!.neural.enabled = true;
    render(<LivePage />);
    const [head, foot] = moreLines();
    expect(head.closest("header")).not.toBeNull();
    expect(head).toHaveClass("dash-wide-only");
    expect(foot.closest("header")).toBeNull();
    expect(foot.parentElement).toHaveClass("dash-compact-only");
  });

  it("goes under the tiles only at a larger text size while a warning holds the header over a program card", () => {
    localStorage.setItem("liveStepMap", "closed");
    current!.neural.enabled = true;
    current!.calls.quiet_now = true;
    current!.calls.quiet_now_back_kmh = 3.5;
    render(<LivePage />);
    expect(screen.getByText("DECK_CYCLES")).toBeInTheDocument();
    const lines = moreLines();
    expect(lines).toHaveLength(1);
    expect(lines[0].closest("header")).toBeNull();
    expect(lines[0].parentElement).toHaveClass("dash-compact-only");
  });

  it("goes under the tiles at every text size while a warning holds the header", () => {
    current!.active_program = null;
    current!.neural.enabled = true;
    current!.calls.quiet_now = true;
    current!.calls.quiet_now_back_kmh = 3.5;
    render(<LivePage />);
    const lines = moreLines();
    expect(lines).toHaveLength(1);
    expect(lines[0].closest("header")).toBeNull();
    expect(lines[0].parentElement).not.toHaveClass("dash-compact-only");
  });

  it("keeps the nine tiles in their places, as before the line of more stats", () => {
    current!.active_program = null;
    current!.neural.enabled = false;
    render(<LivePage />);
    expect(tileNames()).toEqual([
      "DECK_CYCLES",
      "DISPLACEMENT",
      "LOCOMOTION_INC",
      "GAIT_TEMPO",
      "METABOLIC_BURN",
      "DAILY_TOTAL",
      "LIFETIME_ODOMETER",
      "DESK TIME WALKED",
      "PULSE_RATE",
    ]);
  });

  it("adds no line while STEP_MAP holds the stats' place", () => {
    render(<LivePage />);
    expect(screen.getByRole("list", { name: "Program steps" })).toBeInTheDocument();
    expect(moreLines()).toHaveLength(0);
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
      expect(line.previousElementSibling?.textContent).toBe(codename);
    }
  });
});

describe("Live page ALTITUDE_GAIN", () => {
  beforeEach(() => {
    current!.active_program = null;
    current!.session.climb_m = 42.7;
  });

  it("never takes a tile from another stat when the tiles are full", () => {
    current!.neural.enabled = true;
    render(<LivePage />);
    expect(tileNames()).not.toContain("ALTITUDE_GAIN");
    expect(tileNames()).toContain("DESK TIME WALKED");
    expect(tileNames()).toContain("NEURAL_FLUIDITY");
    expect(moreNames()).toContain("ALTITUDE_GAIN");
  });

  it("shows on a line beside the title while GAIT_TEMPO fills the last tile", () => {
    current!.neural.enabled = false;
    render(<LivePage />);
    expect(tileNames()).toContain("GAIT_TEMPO");
    expect(tileNames()).toContain("DESK TIME WALKED");
    expect(moreNames()).toEqual(["ALTITUDE_GAIN"]);
    const line = moreLines()[0].querySelector("[title]")!;
    expect(line).toHaveAttribute("title", "ALTITUDE_GAIN: metres climbed");
    expect(line).toHaveTextContent("ALTITUDE_GAIN42m");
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
    // In Velocity's title row, beside its pin.
    const row = clock.parentElement!;
    expect(within(row).getByRole("button", { name: /HUD/ })).toBeInTheDocument();
    expect(row.parentElement).toHaveTextContent(/^Velocity/);
    expect(screen.getByRole("button", { name: "Re-jack resume belt" })).toBeInTheDocument();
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

describe("Live page tile codenames", () => {
  it("sizes a codename with its tile, never under 11 px", async () => {
    const { CODENAME_FIT } = await import("./LivePage");
    expect(CODENAME_FIT).toMatch(/clamp\(11px,[\d.]+cqw,12px\)/);
  });
});

describe("Live page calibration offer", () => {
  it("shows under the controls, so its arrival and SKIP never move them", () => {
    current!.calibration.offer = true;
    render(<LivePage onCalibrate={() => {}} />);
    const offer = screen.getByRole("region", { name: "Calibrate your treadmill" });
    const order = (a: Node, b: Node) => a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING;
    for (const control of [
      screen.getByRole("slider", { name: "Velocity target" }),
      screen.getByRole("slider", { name: "Tilt target" }),
      screen.getByRole("button", { name: /stasis/i }),
      screen.getByRole("button", { name: /dump/i }),
      screen.getByRole("button", { name: /hold/i }),
    ]) {
      expect(order(control, offer)).toBeTruthy();
    }
  });

  it("stands in the stats' place, compact, so the page keeps its height (#438)", () => {
    current!.calibration.offer = true;
    current!.active_program = null;
    render(<LivePage onCalibrate={() => {}} />);
    const offer = screen.getByRole("region", { name: "Calibrate your treadmill" });
    // The stats tiles and the offer's two hints would add the height the page cannot spare.
    expect(screen.queryByText("DECK_CYCLES")).not.toBeInTheDocument();
    expect(within(offer).queryByText(/Calibration stays in System/)).toBeNull();
    expect(within(offer).queryByText(/times the belt at a few speeds/)).toBeNull();
    expect(within(offer).getByRole("button", { name: /calibrate your treadmill/i })).toBeInTheDocument();
    expect(within(offer).getByRole("button", { name: "SKIP" })).toBeInTheDocument();
  });

  it("takes STEP_MAP's place too while a program runs, and the controls above stay", () => {
    current!.calibration.offer = true;
    render(<LivePage onCalibrate={() => {}} />);
    expect(screen.getByRole("region", { name: "Calibrate your treadmill" })).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Program steps" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /hold/i })).toBeInTheDocument();
  });

  it("stays out of the page without a way to open calibration", () => {
    current!.calibration.offer = true;
    render(<LivePage />);
    expect(screen.queryByRole("region", { name: "Calibrate your treadmill" })).toBeNull();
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
    const velocity = () => screen.getAllByRole("slider")[0].closest("[class*='@container']") as HTMLElement;
    const { rerender } = render(<LivePage />);
    expect(within(velocity()).queryByTestId("sparkline")).toBeNull();
    current = { ...(current as AppSnapshot), speed_trace: [3.4, 3.5, null, 3.5] };
    rerender(<LivePage />);
    expect(within(velocity()).getByTestId("sparkline")).toBeTruthy();
  });
});

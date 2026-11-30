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

  it("shows today's walking time on the DAILY_TOTAL tile", () => {
    current!.active_program = null;
    current!.session.daily_distance_m = 6_200;
    current!.session.daily_time_s = 8_040;
    render(<LivePage />);
    const tile = screen.getByText("DAILY_TOTAL").closest("[class*='@container']")!;
    expect(tile).toHaveTextContent("6.20km");
    expect(tile).toHaveTextContent("2h 14m");
    // The time can't break, so on a narrow tile it drops under the km; DESK TIME WALKED's line breaks inside instead.
    expect(screen.getByText("2h 14m").parentElement).toHaveClass("flex-wrap");
    const walked = screen.getByText("DESK TIME WALKED").closest("[class*='@container']")!;
    expect(walked.querySelector(".flex-wrap")).toBeNull();
  });

  it("keeps three rows of stats: GAIT_TEMPO gives way first, then DESK TIME WALKED", () => {
    current!.active_program = null;
    current!.neural.enabled = false;
    const first = render(<LivePage />);
    expect(screen.getByText("GAIT_TEMPO")).toBeInTheDocument();
    expect(screen.getByText("DESK TIME WALKED")).toBeInTheDocument();
    first.unmount();
    // Neural flow on: one tile too many, and GAIT_TEMPO is the one that goes.
    current!.neural.enabled = true;
    const second = render(<LivePage />);
    expect(screen.queryByText("GAIT_TEMPO")).not.toBeInTheDocument();
    expect(screen.getByText("DESK TIME WALKED")).toBeInTheDocument();
    second.unmount();
    // A heart rate sensor's chart (two tiles) with Neural flow off: DESK TIME WALKED keeps its tile.
    current!.neural.enabled = false;
    current!.heart_rate.history = [100, 101, 102];
    const third = render(<LivePage />);
    expect(screen.queryByText("GAIT_TEMPO")).not.toBeInTheDocument();
    expect(screen.getByText("DESK TIME WALKED")).toBeInTheDocument();
    expect(screen.getByText("PULSE_RATE")).toBeInTheDocument();
    third.unmount();
    // Chart and Neural flow both: DESK TIME WALKED gives way too, as before GAIT_TEMPO.
    current!.neural.enabled = true;
    render(<LivePage />);
    expect(screen.queryByText("GAIT_TEMPO")).not.toBeInTheDocument();
    expect(screen.queryByText("DESK TIME WALKED")).not.toBeInTheDocument();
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
    expect(screen.queryByText("ALTITUDE_GAIN")).not.toBeInTheDocument();
    expect(screen.getByText("DESK TIME WALKED")).toBeInTheDocument();
    expect(screen.getByText("NEURAL_FLUIDITY")).toBeInTheDocument();
  });

  it("stays off while GAIT_TEMPO fills the last tile", () => {
    current!.neural.enabled = false;
    render(<LivePage />);
    expect(screen.queryByText("ALTITUDE_GAIN")).not.toBeInTheDocument();
    expect(screen.getByText("GAIT_TEMPO")).toBeInTheDocument();
    expect(screen.getByText("DESK TIME WALKED")).toBeInTheDocument();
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

describe("Live page tile codenames", () => {
  it("sizes a codename with its tile, never under 11 px", async () => {
    const { CODENAME_FIT } = await import("./LivePage");
    expect(CODENAME_FIT).toMatch(/clamp\(11px,[\d.]+cqw,12px\)/);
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
    const tilt = screen.getByRole("slider", { name: "Tilt target" }).closest("[class*='@container']")!;
    expect(within(tilt as HTMLElement).getByRole("button", { name: "0.0%" })).toBeInTheDocument();
    expect(within(tilt as HTMLElement).queryByRole("button", { name: "0%" })).toBeNull();
  });

  it("writes the tiles' units in lower case", () => {
    current!.active_program = null;
    render(<LivePage />);
    const odo = screen.getByText("LIFETIME_ODOMETER").closest("[class*='@container']")!;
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
    expect(screen.getByRole("button", { name: "NEXT next step" })).toBeDisabled();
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
    const velocity = () => screen.getAllByRole("slider")[0].closest("[class*='@container']") as HTMLElement;
    const { rerender } = render(<LivePage />);
    expect(within(velocity()).queryByTestId("sparkline")).toBeNull();
    current = { ...(current as AppSnapshot), speed_trace: [3.4, 3.5, null, 3.5] };
    rerender(<LivePage />);
    expect(within(velocity()).getByTestId("sparkline")).toBeTruthy();
  });
});

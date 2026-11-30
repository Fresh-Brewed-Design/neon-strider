import { describe, expect, it } from "vitest";
import { snapshot } from "../dev/mockBackend";
import { climbM, lifetimeKm } from "../format";
import { STAT_WIDGETS, statTitle, statWidget, widgetName } from "./registry";

describe("ODOMETER widget", () => {
  it("is a stat widget with the ODO label and LIFETIME_ODOMETER codename", () => {
    const w = statWidget("ODOMETER");
    expect(w?.label).toBe("ODO");
    expect(w?.codename).toBe("LIFETIME_ODOMETER");
    expect(widgetName("ODOMETER")).toBe("LIFETIME_ODOMETER");
  });

  it("reads the lifetime distance in km from the snapshot", () => {
    const reading = statWidget("ODOMETER")?.read({
      ...snapshot,
      odometer: { distance_km: 412.64, belt_hours: 138.2, since_ms: null },
    });
    expect(reading).toEqual({ value: "412.6", unit: "KM" });
  });

  it("drops the decimal from 1000 km so the HUD cell stays narrow", () => {
    expect(lifetimeKm(0)).toBe("0.0");
    expect(lifetimeKm(999.94)).toBe("999.9");
    expect(lifetimeKm(1000)).toBe("1000");
    expect(lifetimeKm(12345.6)).toBe("12346");
  });
});

describe("HEART_RATE widget", () => {
  it("is a stat widget called PULSE_RATE", () => {
    expect(statWidget("HEART_RATE")?.label).toBe("HR");
    expect(widgetName("HEART_RATE")).toBe("PULSE_RATE");
  });

  it("shows dashes until the sensor sends, then the bpm", () => {
    const w = statWidget("HEART_RATE");
    expect(w?.read(snapshot)).toEqual({ value: "--", unit: "BPM" });
    const live = { ...snapshot, heart_rate: { ...snapshot.heart_rate, bpm: 112 } };
    expect(w?.read(live)).toEqual({ value: "112", unit: "BPM" });
  });
});

describe("ALTITUDE_GAIN widget", () => {
  const climbing = (climb_m: number) => ({ ...snapshot, session: { ...snapshot.session, climb_m } });

  it("is a stat widget with the CLIMB label beside TILT", () => {
    const w = statWidget("ALTITUDE_GAIN");
    expect(w?.label).toBe("CLIMB");
    expect(widgetName("ALTITUDE_GAIN")).toBe("ALTITUDE_GAIN");
    expect(w && statTitle(w)).toBe("ALTITUDE_GAIN: metres climbed");
    const ids = STAT_WIDGETS.map((x) => x.id);
    expect(ids.indexOf("ALTITUDE_GAIN")).toBe(ids.indexOf("INCLINE") + 1);
  });

  it("reads one decimal under 10 m, then whole metres", () => {
    const w = statWidget("ALTITUDE_GAIN");
    expect(w?.read(climbing(0))).toEqual({ value: "0.0", unit: "M" });
    expect(w?.read(climbing(4.38))).toEqual({ value: "4.3", unit: "M" });
    expect(w?.read(climbing(9.99))).toEqual({ value: "9.9", unit: "M" });
    expect(w?.read(climbing(10))).toEqual({ value: "10", unit: "M" });
    expect(w?.read(climbing(154.9))).toEqual({ value: "154", unit: "M" });
  });

  it("keeps room for four digits", () => {
    expect(statWidget("ALTITUDE_GAIN")?.hold?.(climbing(3))).toBe("1000");
    expect(statWidget("ALTITUDE_GAIN")?.hold?.(climbing(1234.5))).toBe("1234");
    expect(climbM(-2)).toBe("0.0");
  });
});

describe("DAILY widget", () => {
  const withToday = (daily_time_s: number) => ({ ...snapshot, session: { ...snapshot.session, daily_time_s } });

  it("shows today's walking time beside the km, on one line", () => {
    const w = statWidget("DAILY");
    expect(w?.detail?.(withToday(8_040))).toBe("2h 14m");
    expect(w?.detail?.(withToday(39_540))).toBe("10h 59m");
    expect(w?.detail?.(withToday(1_500))).toBe("25m");
  });

  it("shows no time before the first walk of the day", () => {
    expect(statWidget("DAILY")?.detail?.(withToday(0))).toBeNull();
  });
});

describe("PC_WALK_SHARE widget", () => {
  const withShare = (active_s: number, walked_s: number, share_pct: number | null) => ({
    ...snapshot,
    pc_walk_share: { active_s, walked_s, share_pct },
  });

  it("is a stat widget called DESK TIME WALKED, shown as WALKED", () => {
    expect(statWidget("PC_WALK_SHARE")?.label).toBe("WALKED");
    expect(widgetName("PC_WALK_SHARE")).toBe("DESK TIME WALKED");
  });

  it("shows Rust's whole percent, or dashes while there is too little PC time", () => {
    const w = statWidget("PC_WALK_SHARE");
    expect(w?.read(withShare(20_400, 7_800, 38))).toEqual({ value: "38", unit: "%" });
    expect(w?.read(withShare(360, 240, null))).toEqual({ value: "--", unit: "%" });
    expect(w?.read(withShare(3_600, 0, 0))).toEqual({ value: "0", unit: "%" });
  });

  it("says how much of the PC time was walked, and nothing before the PC is used", () => {
    const w = statWidget("PC_WALK_SHARE");
    expect(w?.detail?.(withShare(20_400, 7_800, 38))).toBe("2h\u00a010m of 5h\u00a040m");
    expect(w?.detail?.(withShare(360, 0, null))).toBe("0s of 6m");
    expect(w?.detail?.(withShare(0, 0, null))).toBeNull();
  });

  it("is not on the HUD until picked", () => {
    expect(snapshot.hud.widgets).not.toContain("PC_WALK_SHARE");
  });
});

describe("CADENCE widget (GAIT_TEMPO)", () => {
  const withCadence = (cadence_spm: number | null) => ({ ...snapshot, session: { ...snapshot.session, cadence_spm } });

  it("shows Rust's steps a minute from the deck, or dashes without a live counter", () => {
    const w = statWidget("CADENCE");
    expect([w?.codename, w?.label]).toEqual(["GAIT_TEMPO", "CADENCE"]);
    expect(w?.read(withCadence(104))).toEqual({ value: "104", unit: "SPM" });
    expect(w?.read(withCadence(null))).toEqual({ value: "--", unit: "SPM" });
    // Room for three digits from the start, so the unit never moves.
    expect(w?.hold?.(withCadence(null))).toBe("100");
  });

  it("is not on the HUD until picked", () => {
    expect(snapshot.hud.widgets).not.toContain("CADENCE");
  });
});

describe("one name per thing (#392)", () => {
  it("names speed VELOCITY and incline TILT, with the HUD's short labels kept", () => {
    expect([statWidget("VELOCITY")?.codename, statWidget("VELOCITY")?.label]).toEqual(["VELOCITY", "VEL"]);
    expect([statWidget("INCLINE")?.codename, statWidget("INCLINE")?.label]).toEqual(["TILT", "TILT"]);
  });

  it("gives every codename stat its plain line", () => {
    const plain = Object.fromEntries(STAT_WIDGETS.map((w) => [w.codename, w.plain ?? null]));
    expect(plain).toEqual({
      VELOCITY: "belt speed",
      TILT: "incline",
      ALTITUDE_GAIN: "metres climbed",
      DECK_CYCLES: "walk time",
      DISPLACEMENT: "walk distance",
      LOCOMOTION_INC: "step count",
      METABOLIC_BURN: "calories burned",
      DAILY_TOTAL: "distance today",
      NEURAL_FLUIDITY: "pace while typing",
      LIFETIME_ODOMETER: "all-time distance",
      "DESK TIME WALKED": "PC time spent walking",
      PULSE_RATE: "heart rate",
      GAIT_TEMPO: "steps per minute",
    });
    expect(statTitle(statWidget("TIMER")!)).toBe("DECK_CYCLES: walk time");
  });
});

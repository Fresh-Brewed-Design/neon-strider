import { describe, expect, it } from "vitest";
import type { ActiveProgram, Program } from "../../ipc";
import { activeParts, describeActive, describePlan, describeProgram, passDistanceKm, describeTimeLeft, finishClock, waitHeadline, endSub, endSubs, nextSub, nextSubs, nextTitle, endTitle, activeLabel, doneForms, agoText, describeTally } from "./format";

const NBSP = String.fromCharCode(160);

const workday: Program = {
  id: 2,
  name: "Workday",
  steps: [{ duration_minutes: 5, speed_kmh: 3, incline_pct: 5 }],
  repeat_every_minutes: 30,
};

const active: ActiveProgram = {
  program_id: 2,
  name: "Workday",
  phase: "walking",
  step_index: 0,
  step_count: 1,
  seconds_remaining: 300,
  cycle: 2,
  paused: false,
  wait: null,
  speed_kmh: 3,
  incline_pct: 5,
  steps: workday.steps,
  repeat_every_minutes: 30,
  program_seconds_remaining: null,
};

describe("describePlan", () => {
  it("says a repeating program waits for GO after each rest", () => {
    expect(describePlan(workday)).toContain("After each rest, your belt waits for GO before it moves.");
  });

  it("says a walk after a 0 km/h step waits for GO, and only then", () => {
    const hold: Program = {
      ...workday,
      repeat_every_minutes: null,
      steps: [
        { duration_minutes: 1, speed_kmh: 0, incline_pct: 0 },
        { duration_minutes: 2, speed_kmh: 3, incline_pct: 0 },
      ],
    };
    expect(describePlan(hold)).toContain("After a 0 km/h step, your belt waits for GO before it moves.");
    expect(describePlan({ ...workday, repeat_every_minutes: null })).not.toContain("GO");
  });
});

describe("waiting for GO", () => {
  it("has a headline for each reason", () => {
    expect(waitHeadline("rest_complete")).toBe("REST COMPLETE // PRESS GO");
    expect(waitHeadline("hold_complete")).toBe("STILL STEP DONE // PRESS GO");
    expect(waitHeadline("belt_still")).toBe("BELT STILL // PRESS GO");
  });

  it("says what END does to your belt, and nothing about your belt when it can't know", () => {
    const back = { ...active, end_back_kmh: 3.5 };
    expect(endSub(back, true)).toBe("set 3.5");
    expect(endTitle(back, true)).toBe("End your program and go back to 3.5 km/h.");
    expect(endSub({ ...active, end_back_kmh: undefined }, true)).toBe("pause belt");
    // Offline or with the belt still (paused, resting), END only ends the program.
    expect(endSub(back, false)).toBe("end program");
    expect(endTitle(back, false)).toBe("End your program.");
    expect(endSubs(12)).toEqual(["end program", "pause belt", "set 12.0"]);
  });

  it("says NEXT ends the program on its last step, and what that does to your belt", () => {
    const last = { ...active, repeat_every_minutes: null, step_index: 1, step_count: 2, end_back_kmh: undefined };
    // Started on a still belt: the belt stops and the walk saves.
    expect(nextSub(last, true)).toBe("end walk");
    expect(nextTitle(last, true)).toBe("End your program, stop your belt and save your walk.");
    // Started on a moving one: back to its speed, as END.
    expect(nextSub({ ...last, end_back_kmh: 3.5 }, true)).toBe("set 3.5");
    expect(nextTitle({ ...last, end_back_kmh: 3.5 }, true)).toBe("End your program and go back to 3.5 km/h.");
    // Paused or offline it only ends the program.
    expect(nextSub(last, false)).toBe("end program");
    expect(nextSub(last, true, true)).toBe("end program");
    // An earlier step, a repeating program and a rest still have somewhere to go.
    expect(nextSub({ ...last, step_index: 0 }, true)).toBe("skip step");
    expect(nextSub({ ...last, repeat_every_minutes: 20 }, true)).toBe("skip step");
    expect(nextSub({ ...last, repeat_every_minutes: 20, phase: "resting" }, true)).toBe("skip step");
    expect(nextTitle({ ...last, step_index: 0 }, true)).toBe("Go to your next step.");
    for (const s of ["skip step", "end walk", "end program", "set 12.0"]) expect(nextSubs(12)).toContain(s);
  });

  it("describes the walk that is waiting as the HUD does, its length a length", () => {
    expect(describeActive(active)).toBe("STEP · 05:00\u00a0left · cycle\u00a02");
    expect(activeLabel(active)).toBe("NOW");
    // A wait names the step GO starts, under THEN: never NEXT, which is a button's word.
    const waiting: ActiveProgram = { ...active, paused: true, wait: "rest_complete" };
    expect(describeActive(waiting)).toBe("STEP · 5\u00a0min · cycle\u00a02");
    expect(activeLabel(waiting)).toBe("THEN");
  });
});

describe("step kinds", () => {
  const interval: ActiveProgram = {
    ...active,
    cycle: 1,
    step_index: 5,
    step_count: 11,
    seconds_remaining: 128,
    kind: { kind: "interval", nth: 3, of: 5, label: "INTERVAL 3/5" },
  };

  it("leads with the kind and keeps the step number", () => {
    expect(describeActive(interval)).toBe("INTERVAL\u00a03/5 · step\u00a06\u00a0of\u00a011 · 02:08\u00a0left");
    expect(describeActive({ ...interval, paused: true, wait: "hold_complete" })).toBe(
      "INTERVAL\u00a03/5 · step\u00a06\u00a0of\u00a011 · 2\u00a0min 8\u00a0s",
    );
  });

  it("splits the line into the step and its reading, for the Live card's one line", () => {
    expect(activeParts(interval)).toEqual({ head: "INTERVAL\u00a03/5 · step\u00a06\u00a0of\u00a011", tail: "02:08\u00a0left" });
    expect(activeParts(active)).toEqual({ head: "STEP · cycle\u00a02", tail: "05:00\u00a0left" });
    expect(activeParts({ ...interval, paused: true, wait: "hold_complete" }).tail).toBeNull();
  });

  it("shows a one-step program by its kind alone", () => {
    expect(describeActive({ ...active, kind: { kind: "walk", nth: 1, of: 1, label: "WALK" } })).toBe("WALK · 05:00\u00a0left · cycle\u00a02");
  });

  it("shows a step with no kind as before", () => {
    expect(describeActive({ ...interval, kind: undefined })).toBe("STEP\u00a06/11 · 02:08\u00a0left");
  });

  it("names each kind in the plan", () => {
    const p: Program = { ...workday, steps: [{ duration_minutes: 5, speed_kmh: 4, incline_pct: 0, kind: "warm_up" }, { duration_minutes: 3, speed_kmh: 6, incline_pct: 5 }] };
    const plan = describePlan(p).split("\n");
    expect(plan[1]).toBe("1. WARM_UP 5 min at 4.0 km/h, 0.0% tilt");
    expect(plan[2]).toBe("2. 3 min at 6.0 km/h, 5.0% tilt");
  });

  it("names the pulse in place of the time while a cool-down waits on it (#233)", () => {
    const cooling: ActiveProgram = {
      ...active,
      cycle: 1,
      step_index: 1,
      step_count: 2,
      seconds_remaining: null,
      pulse_to_bpm: 114,
      kind: { kind: "cool_down", nth: 1, of: 1, label: "COOL_DOWN" },
    };
    expect(describeActive(cooling)).toBe("COOL_DOWN · step\u00a02\u00a0of\u00a02 · pulse to 114\u00a0bpm");
    expect(describeActive({ ...cooling, kind: undefined })).toBe("STEP\u00a02/2 · pulse to 114\u00a0bpm");
    // During its minutes the countdown shows as for any step.
    expect(describeActive({ ...cooling, pulse_to_bpm: undefined, seconds_remaining: 95 })).toBe(`COOL_DOWN · step${NBSP}2${NBSP}of${NBSP}2 · 01:35${NBSP}left`);
  });

  it("names a cool-down's pulse target in the plan", () => {
    const p: Program = { ...workday, repeat_every_minutes: null, steps: [{ duration_minutes: 5, speed_kmh: 3, incline_pct: 0, kind: "cool_down", pulse_end: { below_pct: 60 } }] };
    expect(describePlan(p).split("\n")[1]).toBe("COOL_DOWN 5 min at 3.0 km/h, 0.0% tilt, then on until heart rate is down to 60 % of max");
  });
});

describe("DONE", () => {
  const now = new Date(2026, 10, 24, 15, 17, 0);
  const NBSP = String.fromCharCode(160);
  const finite: ActiveProgram = { ...active, name: "Brisk", repeat_every_minutes: null, cycle: 1, program_seconds_remaining: 23 * 60 + 10 };

  it("shows the time left and the end on the PC clock", () => {
    // The end first, then the time left as a length: the step's clock is the one countdown.
    expect(describeTimeLeft(finite, now, "en-GB")).toBe(`15:40 · 24${NBSP}min${NBSP}left`);
    expect(doneForms(finite, now, "en-GB")).toEqual([`15:40 · 24${NBSP}min${NBSP}left`, "15:40"]);
  });

  it("writes the end in the user's time format, with no seconds", () => {
    expect(finishClock(23 * 60 + 10, now, "en-US")).toMatch(/^3:40\sPM$/);
    expect(finishClock(23 * 60 + 10, now, "de-DE")).toBe("15:40");
  });

  it("counts hours past the first", () => {
    expect(describeTimeLeft({ ...finite, program_seconds_remaining: 3600 + 125 }, now, "en-GB")).toBe(`16:19 · 63${NBSP}min${NBSP}left`);
  });

  it("drops the end while paused, since it drifts", () => {
    expect(describeTimeLeft({ ...finite, paused: true }, now, "en-GB")).toBe(`24${NBSP}min${NBSP}left`);
  });

  it("shows nothing for a program with no fixed end", () => {
    expect(describeTimeLeft(active, now, "en-GB")).toBeNull();
  });
});

describe("DONE wrapping", () => {
  it("wraps at the dot, never inside the end time or the time left", () => {
    const a: ActiveProgram = { ...active, repeat_every_minutes: null, program_seconds_remaining: 1390 };
    const line = describeTimeLeft(a, new Date(2026, 10, 24, 15, 17, 0), "en-US")!;
    expect(line.split(" ")).toHaveLength(3);
    expect(line.split(" ")[0]).toMatch(/^3:40.PM$/);
    expect(line.split(" ")[2]).toMatch(/^24.min.left$/);
  });
});

/** The line with its no-break spaces as plain ones, to read it as words. */
const spaced = (text: string) => text.replace(/\u00a0/g, " ");

describe("program distance", () => {
  const step = (speed_kmh: number, duration_minutes: number | null) => ({ duration_minutes, speed_kmh, incline_pct: 0 });
  const prog = (steps: Program["steps"], repeat_every_minutes: number | null = null): Program => ({ id: 9, name: "T", steps, repeat_every_minutes });

  it("sums speed times minutes over every step", () => {
    const p = prog([step(4, 15), step(6, 30)]);
    expect(passDistanceKm(p)).toBeCloseTo(4, 6);
    expect(spaced(describeProgram(p))).toBe("45 min · 2 steps · ≈4.0 km");
    expect(describePlan(p).split("\n").pop()).toBe("About 4.0 km a pass at the program's speeds.");
  });

  it("counts one cycle of a repeating program", () => {
    expect(spaced(describeProgram(workday))).toBe("5 min every 30 min · 3.0 km/h · 5.0% · ≈0.3 km a cycle");
    // A number and its unit are joined by a no-break space; the words between may wrap.
    expect(describeProgram(workday).split(" · ")).toEqual([
      "5\u00a0min every 30\u00a0min",
      "3.0\u00a0km/h",
      "5.0%",
      "≈0.3\u00a0km a cycle",
    ]);
    expect(describePlan(workday).split("\n").pop()).toBe("About 0.3 km each cycle at the program's speeds.");
  });

  it("shows nothing for an open-ended program", () => {
    const p = prog([step(3, 10), step(3, null)]);
    expect(passDistanceKm(p)).toBeNull();
    expect(describeProgram(p)).not.toContain("≈");
    expect(describePlan(p)).not.toContain("About");
  });

  it("adds nothing for a 0 km/h step", () => {
    expect(passDistanceKm(prog([step(0, 10), step(3, 20)]))).toBeCloseTo(1, 6);
  });

  it("skips a distance that rounds to 0.0", () => {
    const p = prog([step(1, 2)]);
    expect(passDistanceKm(p)).toBeCloseTo(0.0333, 3);
    expect(describeProgram(p)).not.toContain("≈");
    expect(passDistanceKm(prog([]))).toBeNull();
  });
});

describe("PROGRAM_TALLY", () => {
  const NOW = Date.UTC(2026, 11, 5, 12, 0);
  const MIN = 60_000;
  const plain = (text: string) => text.split(NBSP).join(" ");

  it("reads walks, km and the time since the last run", () => {
    expect(plain(describeTally({ program_id: 2, walks: 12, meters: 31_400, last_end_ms: NOW - 3 * 1440 * MIN }, NOW))).toBe(
      "12 WALKS · 31 km · LAST 3 d AGO",
    );
  });

  it("names one walk in the singular and gives a decimal under 10 km", () => {
    expect(plain(describeTally({ program_id: 5, walks: 1, meters: 2_460, last_end_ms: NOW - 90 * MIN }, NOW))).toBe(
      "1 WALK · 2.5 km · LAST 1 h AGO",
    );
  });

  it("counts minutes, then hours, then days", () => {
    expect(plain(agoText(NOW - 20_000, NOW))).toBe("1 min");
    expect(plain(agoText(NOW + 5 * MIN, NOW))).toBe("1 min");
    expect(plain(agoText(NOW - 59 * MIN, NOW))).toBe("59 min");
    expect(plain(agoText(NOW - 60 * MIN, NOW))).toBe("1 h");
    expect(plain(agoText(NOW - (24 * 60 - 1) * MIN, NOW))).toBe("23 h");
    expect(plain(agoText(NOW - 24 * 60 * MIN, NOW))).toBe("1 d");
    expect(plain(agoText(NOW - 400 * 1440 * MIN, NOW))).toBe("400 d");
  });

  it("keeps the parts whole, so the line wraps only between them", () => {
    const parts = describeTally({ program_id: 2, walks: 12, meters: 31_400, last_end_ms: NOW - 3 * 1440 * MIN }, NOW).split(" · ");
    expect(parts).toHaveLength(3);
    for (const part of parts) expect(part).not.toContain(" ");
  });
});

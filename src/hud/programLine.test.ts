import { describe, expect, it } from "vitest";
import type { ActiveProgram } from "../ipc";
import { describeActive, READOUT } from "../dashboard/programs/format";
import { lengthText, stepLineForms, thenForms } from "./programLine";

const { snapshot: mock } = await import("../dev/mockBackend");

const NBSP = "\u00a0";
const run = (patch: Partial<ActiveProgram> = {}): ActiveProgram => ({ ...structuredClone(mock.active_program!), ...patch });

describe("HUD step line", () => {
  it("drops the cycle, then the step's place, then 'left', then the code; the clock never goes", () => {
    const forms = stepLineForms(
      run({ step_index: 5, step_count: 11, kind: { kind: "interval", nth: 3, of: 5, label: "INTERVAL 3/5" }, seconds_remaining: 128 }),
    );
    expect(forms).toEqual([
      `INTERVAL${NBSP}3/5 · step${NBSP}6${NBSP}of${NBSP}11 · 02:08 left · cycle${NBSP}3`,
      `INTERVAL${NBSP}3/5 · step${NBSP}6${NBSP}of${NBSP}11 · 02:08 left`,
      `INTERVAL${NBSP}3/5 · 02:08 left`,
      `INTERVAL${NBSP}3/5 · 02:08`,
      "02:08 left",
      "02:08",
    ]);
  });

  it("names a step with no kind by its number, in capitals like STEP_MAP's NEXT line", () => {
    expect(stepLineForms(run({ kind: undefined, step_index: 1, step_count: 4, cycle: 1 }))[0]).toBe(`STEP${NBSP}2/4 · 04:12 left`);
  });

  it("names the rest between cycles as the THEN row does, then its countdown alone", () => {
    expect(stepLineForms(run({ phase: "resting", seconds_remaining: 1294 }))).toEqual(["CYCLE_REST · 21:34 left", "21:34 left", "21:34"]);
  });

  it("gives a wait for GO the step it starts and that step's length as a length, not a clock", () => {
    const forms = stepLineForms(run({ wait: "rest_complete", seconds_remaining: 300, cycle: 4 }));
    expect(forms[0]).toBe(`THEN // WALK · 5${NBSP}min · cycle${NBSP}4`);
    expect(forms).toContain(`THEN // WALK · 5${NBSP}min`);
    // NEXT is a button's word: the step to come goes by THEN.
    expect(forms.join()).not.toMatch(/05:00|Next:|NEXT/);
  });

  it("drops the cycle, the place and the code's count before the length, which every form keeps", () => {
    const forms = stepLineForms(run({ kind: undefined, wait: "hold_complete", seconds_remaining: 120, step_index: 1, step_count: 3, cycle: 2 }));
    expect(forms).toEqual([
      `THEN // STEP${NBSP}2/3 · 2${NBSP}min · cycle${NBSP}2`,
      `THEN // STEP${NBSP}2/3 · 2${NBSP}min`,
      `THEN // STEP · 2${NBSP}min`,
      `THEN · 2${NBSP}min`,
    ]);
    for (const f of forms) expect(f).toContain(`2${NBSP}min`);
  });

  it("reads a wait the same on the Live card, under its THEN label, as the strip's longest form", () => {
    const a = run({ wait: "rest_complete", seconds_remaining: 300, cycle: 4 });
    expect(`${READOUT.then} // ${describeActive(a)}`).toBe(stepLineForms(a)[0]);
  });

  it("says a length in minutes and seconds", () => {
    expect(lengthText(30)).toBe(`30${NBSP}s`);
    expect(lengthText(1500)).toBe(`25${NBSP}min`);
    expect(lengthText(90)).toBe(`1${NBSP}min 30${NBSP}s`);
  });

  it("drops the THEN row's parts from the end, never cutting its code", () => {
    expect(thenForms(run())).toEqual(["CYCLE_REST · 25 min", "CYCLE_REST"]);
  });

  it("names the step GO starts on the THEN row while the program waits, with its length and speed", () => {
    const forms = thenForms(run({ wait: "rest_complete", seconds_remaining: 300, speed_kmh: 3 }));
    expect(forms).toEqual([`WALK · 5${NBSP}min · 3.0 km/h`, `WALK · 5${NBSP}min`, "WALK"]);
  });

  it("has no THEN row for an open-ended step", () => {
    const a = run({ repeat_every_minutes: null });
    a.steps = [{ ...a.steps[0], duration_minutes: null }];
    expect(thenForms({ ...a, step_index: 0, step_count: 1 })).toEqual([]);
  });
});

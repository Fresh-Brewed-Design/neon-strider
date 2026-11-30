import { describe, expect, it } from "vitest";
import type { ActiveProgram } from "../ipc";
import { describeActive } from "../dashboard/programs/format";
import { lengthText, nextLineForms, stepLineForms } from "./programLine";

const { snapshot: mock } = await import("../dev/mockBackend");

const NBSP = "\u00a0";
const run = (patch: Partial<ActiveProgram> = {}): ActiveProgram => ({ ...structuredClone(mock.active_program!), ...patch });

describe("HUD step line", () => {
  it("drops the cycle, then the step's place, then 'left', then the code; the clock never goes", () => {
    const forms = stepLineForms(
      run({ step_index: 5, step_count: 11, kind: { kind: "interval", nth: 3, of: 5, label: "INTERVAL 3/5" }, seconds_remaining: 128 }),
    );
    expect(forms).toEqual([
      `INTERVAL${NBSP}3/5 · step${NBSP}6/11 · 02:08 left · cycle${NBSP}3`,
      `INTERVAL${NBSP}3/5 · step${NBSP}6/11 · 02:08 left`,
      `INTERVAL${NBSP}3/5 · 02:08 left`,
      `INTERVAL${NBSP}3/5 · 02:08`,
      "02:08 left",
      "02:08",
    ]);
  });

  it("names a step with no kind by its number, in capitals like STEP_MAP's NEXT line", () => {
    expect(stepLineForms(run({ kind: undefined, step_index: 1, step_count: 4, cycle: 1 }))[0]).toBe(`STEP${NBSP}2/4 · 04:12 left`);
  });

  it("names the rest between cycles as the NEXT line does, then its countdown alone", () => {
    expect(stepLineForms(run({ phase: "resting", seconds_remaining: 1294 }))).toEqual(["CYCLE_REST · next walk in 21:34", "next walk in 21:34", "21:34"]);
  });

  it("gives a wait for GO the step it starts and that step's length as a length, not a clock", () => {
    const forms = stepLineForms(run({ wait: "rest_complete", seconds_remaining: 300, cycle: 4 }));
    expect(forms[0]).toBe(`NEXT // WALK · 5${NBSP}min · cycle${NBSP}4`);
    expect(forms).toContain(`NEXT // WALK · 5${NBSP}min`);
    expect(forms.join()).not.toMatch(/05:00|Next:/);
  });

  it("drops the cycle, the place and the code's count before the length, which every form keeps", () => {
    const forms = stepLineForms(run({ kind: undefined, wait: "hold_complete", seconds_remaining: 120, step_index: 1, step_count: 3, cycle: 2 }));
    expect(forms).toEqual([
      `NEXT // STEP${NBSP}2/3 · 2${NBSP}min · cycle${NBSP}2`,
      `NEXT // STEP${NBSP}2/3 · 2${NBSP}min`,
      `NEXT // STEP · 2${NBSP}min`,
      `NEXT · 2${NBSP}min`,
    ]);
    for (const f of forms) expect(f).toContain(`2${NBSP}min`);
  });

  it("reads a wait the same on the Live card as the HUD's longest form", () => {
    const a = run({ wait: "rest_complete", seconds_remaining: 300, cycle: 4 });
    expect(describeActive(a)).toBe(stepLineForms(a)[0]);
  });

  it("says a length in minutes and seconds", () => {
    expect(lengthText(30)).toBe(`30${NBSP}s`);
    expect(lengthText(1500)).toBe(`25${NBSP}min`);
    expect(lengthText(90)).toBe(`1${NBSP}min 30${NBSP}s`);
  });

  it("drops the next step's parts from the end, never cutting its code", () => {
    expect(nextLineForms(run())).toEqual(["NEXT // CYCLE_REST · 25 min", "NEXT // CYCLE_REST"]);
  });
});

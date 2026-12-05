import { describe, expect, it } from "vitest";
import { joinProgramRuns, programPicks, ranProgram, runLabel, runsOf } from "./programRuns";

const PROGRAMS = [
  { id: 2, name: "Workday" },
  { id: 5, name: "Brisk" },
];

describe("programRuns", () => {
  it("reads the saved ids, or the names of a walk saved with none", () => {
    expect(runsOf({ program_runs: [{ id: 2, name: "Workday" }], program_name: "Workday" })).toEqual([{ id: 2, name: "Workday" }]);
    expect(runsOf({ program_runs: [], program_name: "Workday + Brisk" })).toEqual([
      { id: null, name: "Workday" },
      { id: null, name: "Brisk" },
    ]);
    expect(runsOf({ program_name: null })).toEqual([]);
  });

  it("names a program as it is now, or as the walk saved it once deleted", () => {
    expect(runLabel({ id: 2, name: "Work day" }, PROGRAMS)).toBe("Workday");
    expect(runLabel({ id: 7, name: "Gone" }, PROGRAMS)).toBe("Gone");
    expect(runLabel({ id: null, name: "Brisk" }, PROGRAMS)).toBe("Brisk");
  });

  it("joins two walks' programs by id, so a rename between them lists the program once", () => {
    const a = { program_runs: [{ id: 2, name: "Work day" }], program_name: "Work day" };
    const b = { program_runs: [{ id: 2, name: "Workday" }, { id: 5, name: "Brisk" }], program_name: "Workday + Brisk" };
    expect(joinProgramRuns(a, b)).toEqual([
      { id: 2, name: "Work day" },
      { id: 5, name: "Brisk" },
    ]);
  });

  it("offers two programs of one name apart and filters by id", () => {
    const walks = [
      { program_runs: [{ id: 5, name: "Brisk" }], program_name: "Brisk" },
      { program_runs: [{ id: 9, name: "Brisk" }], program_name: "Brisk" },
    ];
    expect(programPicks(walks, [...PROGRAMS, { id: 9, name: "Brisk" }])).toEqual([
      { key: "id:5", label: "Brisk" },
      { key: "id:9", label: "Brisk" },
    ]);
    expect(walks.map((w) => ranProgram(w, "id:9"))).toEqual([false, true]);
  });
});

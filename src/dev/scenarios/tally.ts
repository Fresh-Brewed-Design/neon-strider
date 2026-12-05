// PROGRAM_TALLY (#583), the `program_tally` query: how often each program ran.
// ?tally: Workday 12 walks (31.4 km, 2 h ago), Brisk 3 (14.2 km, 3 d ago), VO2 max one
// (2.5 km, 41 d ago); Post-meal, Focus and Interval walk never ran, so their rows show none.
// =long: big counts on every program, for the widest lines. =fail: the read fails.
// Without the flag no walk ran a program.
import type { ProgramTally } from "../../ipc";
import { params } from "../mockState";
import type { Scenario } from "./types";

const flag = params.has("tally") ? (params.get("tally") ?? "") : null;

const MIN = 60_000;
const DAY = 1440 * MIN;

function tallies(): ProgramTally[] {
  const now = Date.now();
  if (flag === "long") {
    // The mock programs' ids (`mockState`).
    return [1, 2, 3, 5, 6, 7].map((program_id, i) => ({
      program_id,
      walks: 1234 + i,
      meters: 9_876_000 + i,
      last_end_ms: now - (365 + i) * DAY,
    }));
  }
  return [
    { program_id: 2, walks: 12, meters: 31_400, last_end_ms: now - 2 * 60 * MIN },
    { program_id: 5, walks: 3, meters: 14_200, last_end_ms: now - 3 * DAY },
    { program_id: 6, walks: 1, meters: 2_460, last_end_ms: now - 41 * DAY },
  ];
}

async function programTally(): Promise<ProgramTally[]> {
  if (flag === "fail") throw "database is locked";
  return flag === null ? [] : tallies();
}

export const tally: Scenario = {
  queries: { program_tally: programTally },
};

import { useEffect, useState } from "react";
import type { ProgramTally } from "../../ipc";
import { ProgramTallyRepository } from "../../services/db/repositories/programTallyRepository";
import { useTreadmillStore } from "../../store/treadmillStore";

/** The time since a last run reads in whole minutes, so the clock it is read against moves once a minute. */
const CLOCK_MS = 60_000;

/**
 * PROGRAM_TALLY (#583): Rust's tally of the saved walks by program id (#603), read again whenever
 * History would reload (a walk starts or ends, a minute into an open walk, a pull from another
 * device), and the clock the time since each last run is read against. A failed read leaves the
 * rows without a tally line and is logged; the rows work the same without one.
 */
export function useProgramTally(): { byId: Map<number, ProgramTally>; nowMs: number } {
  const refresh = useTreadmillStore((s) => s.historyRefreshTrigger);
  const [tally, setTally] = useState<{ byId: Map<number, ProgramTally>; nowMs: number }>(() => ({ byId: new Map(), nowMs: 0 }));

  useEffect(() => {
    let live = true;
    ProgramTallyRepository.getAll()
      .then((rows) => {
        if (live) setTally({ byId: new Map(rows.map((r) => [r.program_id, r])), nowMs: Date.now() });
      })
      .catch((e: unknown) => console.warn("PROGRAM_TALLY not read:", e));
    return () => {
      live = false;
    };
  }, [refresh]);

  useEffect(() => {
    const id = setInterval(() => setTally((t) => ({ ...t, nowMs: Date.now() })), CLOCK_MS);
    return () => clearInterval(id);
  }, []);

  return tally;
}

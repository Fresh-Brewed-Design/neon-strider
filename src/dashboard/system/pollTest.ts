import type { Program } from "../../ipc";

/** The name Rust saves POLL_TEST under (`traffic::POLL_TEST_NAME`). */
export const POLL_TEST = "POLL_TEST";

/** A program named POLL_TEST is already saved, as Rust compares it (trimmed, any case). */
export function hasPollTest(programs: readonly Program[]): boolean {
  return programs.some((p) => p.name.trim().toUpperCase() === POLL_TEST);
}

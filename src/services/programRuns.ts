// The programs a walk ran by id, as Rust saves them in `sessions.program_runs` (#603): History's
// filter and its tags go by the program's id, so a renamed program keeps its walks and two programs
// of one name stay apart.

import type { Program, ProgramRan } from "../ipc";
import { programNames } from "./programNames";

/** What History needs of a walk to know its programs. */
type RanPrograms = { program_runs?: readonly ProgramRan[]; program_name: string | null };

/** One program in History's filter: `key` is what the filter keeps, `label` what it shows. */
export type ProgramPick = { key: string; label: string };

/**
 * The programs a walk ran, in run order. A walk saved with no ids (none should be left after
 * migration 28) falls back to its saved names.
 */
export function runsOf(s: RanPrograms): readonly ProgramRan[] {
  if (s.program_runs && s.program_runs.length > 0) return s.program_runs;
  return programNames(s.program_name).map((name) => ({ id: null, name }));
}

/** The filter key of one program a walk ran: its id, or its saved name for one with none. */
export function runKey(run: ProgramRan): string {
  return run.id !== null ? `id:${run.id}` : `name:${run.name}`;
}

/** A program's name now: the program of that id's, or the name the walk saved for one deleted since. */
export function runLabel(run: ProgramRan, programs: readonly Pick<Program, "id" | "name">[]): string {
  return programs.find((p) => run.id !== null && p.id === run.id)?.name.trim() ?? run.name;
}

/** The programs of two walks joined into one row, each once (by key), in run order. */
export function joinProgramRuns(a: RanPrograms, b: RanPrograms): ProgramRan[] {
  const out = [...runsOf(a)];
  for (const run of runsOf(b)) if (!out.some((r) => runKey(r) === runKey(run))) out.push(run);
  return out;
}

/**
 * Every program the walks ran, each once, in label order. A program deleted since takes the
 * name of the first walk listed (the newest, as History lists them).
 */
export function programPicks(
  sessions: readonly RanPrograms[],
  programs: readonly Pick<Program, "id" | "name">[],
): ProgramPick[] {
  const picks = new Map<string, string>();
  for (const s of sessions) {
    for (const run of runsOf(s)) {
      const key = runKey(run);
      if (!picks.has(key)) picks.set(key, runLabel(run, programs));
    }
  }
  return [...picks]
    .map(([key, label]) => ({ key, label }))
    .sort((a, b) => a.label.localeCompare(b.label) || a.key.localeCompare(b.key));
}

/** Whether a walk ran the program `key` names. */
export function ranProgram(s: RanPrograms, key: string): boolean {
  return runsOf(s).some((r) => runKey(r) === key);
}

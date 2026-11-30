// The programs a walk ran, as Rust saves them in `sessions.program_name`:
// each name once, in run order, joined by `programs::PROGRAM_NAME_JOIN`.

/** Rust's `programs::PROGRAM_NAME_JOIN`. */
export const PROGRAM_NAME_JOIN = " + ";

/** Each program a walk ran, once, in run order; none for a walk with no program. */
export function programNames(saved: string | null | undefined): string[] {
  if (!saved) return [];
  const out: string[] = [];
  for (const part of saved.split(PROGRAM_NAME_JOIN)) {
    const name = part.trim();
    if (name && !out.includes(name)) out.push(name);
  }
  return out;
}

/**
 * The programs of two walks joined into one row, each name once, in run order.
 * Rust keeps four names per saved walk; a joined row lists every distinct name
 * of its walks, so no walk's program drops out of History's filter.
 */
export function joinProgramNames(a: string | null, b: string | null): string | null {
  const names = programNames(a);
  for (const name of programNames(b)) if (!names.includes(name)) names.push(name);
  return names.length > 0 ? names.join(PROGRAM_NAME_JOIN) : null;
}

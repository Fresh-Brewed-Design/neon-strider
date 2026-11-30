import type { ActiveProgram } from "../ipc";
import { formatClock } from "../format";
import { nextStepLine } from "../dashboard/programs/stepMap";

const NBSP = "\u00a0";

/** A length, not a countdown (rule 16): "5 min", "30 s", "1 min 30 s". */
export function lengthText(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s}${NBSP}s`;
  const m = Math.floor(s / 60);
  const r = s % 60;
  return r === 0 ? `${m}${NBSP}min` : `${m}${NBSP}min ${r}${NBSP}s`;
}

/** Every subset of `parts` that keeps the ones in `keep`, longest first: what gives way first comes last in `drop`. */
function dropInTurn(parts: (string | null)[], drop: number[]): string[] {
  const forms: string[] = [];
  const gone = new Set<number>();
  const add = () => {
    const line = parts.filter((p, i): p is string => p !== null && !gone.has(i)).join(" · ");
    if (line && !forms.includes(line)) forms.push(line);
  };
  add();
  for (const i of drop) {
    gone.add(i);
    add();
  }
  return forms;
}

/**
 * The running step's line on the HUD, in every form it can take, longest first: the panel shows
 * the first that fits its width, so the least useful parts give way before anything is cut, and
 * the clock never is. One case for every step: the step's code in capitals (WALK, INTERVAL 3/5,
 * STEP 2/4, CYCLE_REST, as STEP_MAP's NEXT line names it), the plain words in lower case. A wait
 * for GO names the step it waits to start (NEXT // ...), with the step's length as a length.
 *
 * Drops, in order: the cycle, the step's place in the program, "left", then the step's code,
 * so the clock (or the pulse target) stands alone last.
 */
export function stepLineForms(a: ActiveProgram): string[] {
  const cycle = a.cycle > 1 ? `cycle${NBSP}${a.cycle}` : null;
  if (a.phase === "resting") {
    const clock = a.seconds_remaining != null ? formatClock(a.seconds_remaining) : null;
    if (!clock) return ["CYCLE_REST"];
    return [...dropInTurn(["CYCLE_REST", `next walk in ${clock}`], [0]), clock];
  }
  const position = a.step_count > 1 ? `${a.step_index + 1}/${a.step_count}` : null;
  // The step's code: Rust's kind label counted within its kind, else its number in the program.
  const code = a.kind ? a.kind.label.replace(/ /g, NBSP) : position ? `STEP${NBSP}${position}` : "STEP";
  const place = a.kind && position ? `step${NBSP}${position}` : null;
  if (a.wait) {
    const length = a.seconds_remaining != null ? lengthText(a.seconds_remaining) : null;
    return dropInTurn([`NEXT // ${code}`, place, length, cycle], [3, 1]);
  }
  if (a.pulse_to_bpm != null) {
    const pulse = `pulse${NBSP}to${NBSP}${a.pulse_to_bpm}`;
    return dropInTurn([code, place, pulse, cycle], [3, 1, 0]);
  }
  if (a.seconds_remaining == null) return dropInTurn([code, place, cycle], [2, 1]);
  const clock = formatClock(a.seconds_remaining);
  // "04:12 left" and "04:12" are one part at a time: the words go before the clock does.
  const forms = dropInTurn([code, place, `${clock} left`, cycle], [3, 1]);
  for (const f of [`${code} · ${clock}`, `${clock} left`, clock]) if (!forms.includes(f)) forms.push(f);
  return forms;
}

/** STEP_MAP's next step in every form, longest first: the tilt, then the speed, then the length give way. */
export function nextLineForms(a: ActiveProgram): string[] {
  const line = nextStepLine(a);
  if (!line) return [];
  const parts = line.split(" · ");
  const forms: string[] = [];
  for (let n = parts.length; n >= 1; n--) forms.push(parts.slice(0, n).join(" · "));
  return forms;
}

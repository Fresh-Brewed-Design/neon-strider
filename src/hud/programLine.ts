import type { ActiveProgram } from "../ipc";
import { formatClock } from "../format";
import { nextStepLine } from "../dashboard/programs/stepMap";
import { lengthText, READOUT, stepParts, waitParts } from "../dashboard/programs/format";

export { lengthText };

const NBSP = "\u00a0";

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
 * The running step's line on the HUD's running strip, in every form it can take, longest first
 * (the whole panel lays the same facts out as rows: `nowReading`, `thenForms`, `doneForms`).
 * One case for every step: the step's code in capitals (WALK, INTERVAL 3/5, STEP 2/4,
 * CYCLE_REST), the plain words in lower case. A wait for GO names the step it waits to start
 * (THEN // ...), with the step's length as a length.
 *
 * Drops, in order: the cycle, the step's place in the program, "left", then the step's code,
 * so the clock (or the pulse target, or a wait's length) stands alone last.
 */
export function stepLineForms(a: ActiveProgram): string[] {
  if (a.phase === "resting") {
    const clock = a.seconds_remaining != null ? formatClock(a.seconds_remaining) : null;
    if (!clock) return ["CYCLE_REST"];
    return [...dropInTurn(["CYCLE_REST", `${clock} left`], [0]), clock];
  }
  const { code, place, cycle } = stepParts(a);
  if (a.wait) {
    // The same parts as the Live card's line (`waitParts`), so both surfaces read one way.
    const [first, ...rest] = waitParts(a);
    const parts = [`${READOUT.then} // ${first}`, ...rest];
    const length = parts[2];
    const forms = dropInTurn(parts, [3, 1]);
    // The length is never cut: past the cycle and the place, the code's count goes
    // ("STEP 2/3" to "STEP"), then the code, so "THEN · 5 min" stands last.
    if (length) {
      const bare = code.replace(/\u00a0\d+\/\d+$/, "");
      for (const f of [`${READOUT.then} // ${bare} · ${length}`, `${READOUT.then} · ${length}`]) if (!forms.includes(f)) forms.push(f);
    }
    return forms;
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

/**
 * The THEN row in every form, longest first: the step after this one (or the step GO starts,
 * while the program waits), with the tilt, then the speed, then the length giving way. Empty
 * when nothing follows (an open-ended step).
 */
export function thenForms(a: ActiveProgram): string[] {
  let line = nextStepLine(a);
  if (a.wait) {
    const [code, , length] = waitParts(a);
    const speed = a.speed_kmh > 0 ? `${a.speed_kmh.toFixed(1)} km/h` : null;
    line = [code, length, speed].filter(Boolean).join(" · ");
  }
  if (!line) return [];
  const parts = line.split(" · ");
  const forms: string[] = [];
  for (let n = parts.length; n >= 1; n--) forms.push(parts.slice(0, n).join(" · "));
  return forms;
}

/**
 * The running strip's step line: its two lines have no room for the step's place in the program
 * ("step 6 of 11"), which pushed the clock off the strip, so the longest form without the place
 * shows. The whole panel's progress row carries the place.
 */
export function stripLine(a: ActiveProgram): string {
  const forms = stepLineForms(a);
  const place = stepParts(a).place;
  return (place ? forms.find((f) => !f.includes(place)) : undefined) ?? forms[0];
}

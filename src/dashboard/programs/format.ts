import type { ActiveProgram, Program, ProgramWait, StepKind } from "../../ipc";
import { formatClock } from "../../format";

const num = (v: number) => (Number.isInteger(v) ? v.toString() : v.toFixed(1));

/** Below this a speed holds the belt still: Rust's `engine::STILL_KMH`, half the deck's 0.1 km/h step. */
const MOVING_KMH = 0.05;

/** Each step kind's code, as Rust's `StepKind::code` writes it on the HUD, in the editor's order. */
export const STEP_KINDS: readonly { value: StepKind; code: string }[] = [
  { value: "warm_up", code: "WARM_UP" },
  { value: "walk", code: "WALK" },
  { value: "interval", code: "INTERVAL" },
  { value: "rest", code: "REST" },
  { value: "cool_down", code: "COOL_DOWN" },
];

const NBSP = "\u00a0";

/** A length, not a countdown (rule 16): "5 min", "30 s", "1 min 30 s". */
export function lengthText(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s}${NBSP}s`;
  const m = Math.floor(s / 60);
  const r = s % 60;
  return r === 0 ? `${m}${NBSP}min` : `${m}${NBSP}min ${r}${NBSP}s`;
}

/**
 * A walking step's parts for the step line on the HUD and the Live card: its code in capitals
 * (Rust's kind label counted within its kind, else its number in the program), its place in the
 * program when the code is a kind, and the cycle. No-break spaces keep each part whole.
 */
export function stepParts(a: ActiveProgram): { code: string; place: string | null; cycle: string | null } {
  const position = a.step_count > 1 ? `${a.step_index + 1}/${a.step_count}` : null;
  const code = a.kind ? a.kind.label.replace(/ /g, NBSP) : position ? `STEP${NBSP}${position}` : "STEP";
  const place = a.kind && position ? `step${NBSP}${position}` : null;
  const cycle = a.cycle > 1 ? `cycle${NBSP}${a.cycle}` : null;
  return { code, place, cycle };
}

/** A wait for GO's parts, one form on both surfaces: NEXT // the step it starts, its place, its
 *  length (a length, not a clock), the cycle. "NEXT // WALK \u00b7 5 min \u00b7 cycle 4". */
export function waitParts(a: ActiveProgram): [string, string | null, string | null, string | null] {
  const { code, place, cycle } = stepParts(a);
  const length = a.seconds_remaining != null ? lengthText(a.seconds_remaining) : null;
  return [`NEXT // ${code}`, place, length, cycle];
}

const kindCode =(k: StepKind) => STEP_KINDS.find((x) => x.value === k)?.code ?? k;

/**
 * Kilometres one pass of the program walks (one cycle, when it repeats), from the saved
 * speeds, which are already calibrated. Null with no steps or any step with no length.
 */
export function passDistanceKm(p: Program): number | null {
  if (p.steps.length === 0 || p.steps.some((s) => s.duration_minutes == null)) return null;
  return p.steps.reduce((sum, s) => sum + (s.speed_kmh * (s.duration_minutes ?? 0)) / 60, 0);
}

/** The distance as one decimal with a no-break space before km, or null when it rounds to 0.0. */
function distanceLabel(p: Program): string | null {
  const km = passDistanceKm(p);
  if (km == null) return null;
  const text = km.toFixed(1);
  return text === "0.0" ? null : `≈${text}${NBSP}km`;
}

/**
 * One-line description, e.g. "5 min every 20 min · 3.0 km/h · 5.0%". Each part's spaces are
 * no-break, so where the line wraps a part moves whole and never leaves a word of it alone.
 */
export function describeProgram(p: Program): string {
  if (p.steps.length === 0) return "No steps";
  const total = p.steps.reduce((sum, s) => sum + (s.duration_minutes ?? 0), 0);
  const openEnded = p.steps.some((s) => s.duration_minutes == null);
  const first = p.steps[0];
  const pace =
    p.steps.length === 1
      ? [`${first.speed_kmh.toFixed(1)} km/h`, `${first.incline_pct.toFixed(1)}%`]
      : [`${p.steps.length} steps`];

  const length = openEnded ? (p.steps.length === 1 ? "Continuous" : `${num(total)} min, then continuous`) : `${num(total)} min`;
  const repeat = p.repeat_every_minutes != null ? ` every ${num(p.repeat_every_minutes)} min` : "";
  const km = distanceLabel(p);
  const parts = [
    `${length}${repeat}`,
    ...pace,
    km ? `${km}${p.repeat_every_minutes != null ? " a cycle" : ""}` : null,
    p.steps.some((s) => s.zone) ? "heart zone" : null,
    p.steps.some((s) => s.pulse_end) ? "pulse end" : null,
  ];
  return parts
    .filter((part): part is string => part !== null)
    .map((part) => part.replace(/ /g, NBSP))
    .join(" · ");
}

/** A walking step follows one that holds the belt still (0 km/h). */
function walksAfterAHold(p: Program): boolean {
  return p.steps.some((st, i) => i > 0 && st.speed_kmh >= MOVING_KMH && p.steps[i - 1].speed_kmh < MOVING_KMH);
}

/**
 * The whole plan as hover text: each step, the repeat, and what happens at
 * the end. Plain text with line breaks (used in `title` tooltips).
 */
export function describePlan(p: Program): string {
  const lines = [p.name];
  p.steps.forEach((st, i) => {
    const time = st.duration_minutes == null ? "until you end it" : `${num(st.duration_minutes)} min`;
    const prefix = p.steps.length > 1 ? `${i + 1}. ` : "";
    const zone = st.zone ? `, heart zone ${num(st.zone.low_pct)} to ${num(st.zone.high_pct)} % of max` : "";
    const pulse = st.pulse_end ? `, then on until heart rate is down to ${num(st.pulse_end.below_pct)} % of max` : "";
    const kind = st.kind ? `${kindCode(st.kind)} ` : "";
    lines.push(`${prefix}${kind}${time} at ${st.speed_kmh.toFixed(1)} km/h, ${st.incline_pct.toFixed(1)}% tilt${zone}${pulse}`);
  });
  if (walksAfterAHold(p)) {
    lines.push("After a 0 km/h step, your belt waits for GO before it moves.");
  }
  if (p.repeat_every_minutes != null) {
    lines.push(`Repeats every ${num(p.repeat_every_minutes)} min; back to your previous speed in between.`);
    lines.push("After each rest, your belt waits for GO before it moves.");
  } else if (p.steps.every((st) => st.duration_minutes != null)) {
    lines.push("Then back to what your treadmill was doing before.");
  }
  const km = distanceLabel(p);
  if (km) {
    lines.push(`About ${km.slice(1)} ${p.repeat_every_minutes != null ? "each cycle" : "a pass"} at the program's speeds.`);
  }
  return lines.join("\n");
}

/** Every reason a program waits for GO. */
export const PROGRAM_WAITS: readonly ProgramWait[] = ["rest_complete", "hold_complete", "belt_still"];

/**
 * The Live card's headline while a program waits for GO, e.g. "REST COMPLETE": the filled GO
 * under it already asks for the press, so it drops the HUD's "// PRESS GO".
 */
export function waitTitle(w: ProgramWait): string {
  return waitHeadline(w).replace(/ \/\/ PRESS GO$/, "");
}

/** The HUD headline while a program waits for GO, e.g. "REST COMPLETE // PRESS GO". */
export function waitHeadline(w: ProgramWait): string {
  switch (w) {
    case "rest_complete":
      return "REST COMPLETE // PRESS GO";
    case "hold_complete":
      return "STILL STEP DONE // PRESS GO";
    case "belt_still":
      return "BELT STILL // PRESS GO";
  }
}

/** NEXT's and PASS's plain lines, the same on the HUD and the Live page. */
export const NEXT_SUB = "skip step";
export const PASS_SUB = "skip cycle";

/**
 * END's plain line, the same on the HUD and the Live page: what END does to your belt, as a verb
 * and its object like NEXT's and PASS's lines beside it. A walking program on a moving belt goes
 * back to the speed from before it, or pauses the belt when it started on a still one. Offline,
 * paused or resting, END only ends the program, so the line promises nothing about the belt.
 */
export function endSub(a: ActiveProgram | null, moving: boolean, offline = false): string {
  if (!a || a.phase !== "walking" || !moving || offline) return "end program";
  return a.end_back_kmh != null ? `set ${a.end_back_kmh.toFixed(1)} km/h` : "pause belt";
}

/** Every line END can show, so its cell keeps the room of the longest at the deck's top speed. */
export function endSubs(topKmh: number): string[] {
  return ["end program", "pause belt", `set ${topKmh.toFixed(1)} km/h`];
}

/** END's tooltip: the same outcome in a sentence. */
export function endTitle(a: ActiveProgram, moving: boolean): string {
  if (a.phase !== "walking" || !moving) return "End your program.";
  return a.end_back_kmh != null
    ? `End your program and go back to ${a.end_back_kmh.toFixed(1)} km/h.`
    : "End your program and pause your belt.";
}

/**
 * Status line for a running program, e.g. "Walk 2/3 · 04:12 left" or "Rest · next walk in 21:30".
 * A step with a kind leads with Rust's label, counted within the kind, and keeps the step
 * number after it: "INTERVAL 3/5 · step 6/11 · 02:08 left". A cool-down past its minutes,
 * waiting on the pulse, says so in place of the time: "COOL_DOWN · step 5/5 · pulse to 114".
 * A wait for GO is the HUD's line: "NEXT // WALK · 5 min · cycle 4".
 */
export function describeActive(a: ActiveProgram): string {
  const left =
    a.pulse_to_bpm != null
      ? `pulse${NBSP}to${NBSP}${a.pulse_to_bpm}`
      : a.seconds_remaining != null
        ? `${formatClock(a.seconds_remaining)} left`
        : null;
  // The plain clock, for a rest.
  const clock = a.seconds_remaining != null ? formatClock(a.seconds_remaining) : null;
  if (a.phase === "resting") return clock ? `Rest · next walk in ${clock}` : "Rest";
  // A wait for GO reads as the HUD's line does: "NEXT // WALK · 5 min · cycle 4".
  if (a.wait) return waitParts(a).filter((p): p is string => p !== null).join(" · ");
  const position = a.step_count > 1 ? `${a.step_index + 1}/${a.step_count}` : "";
  const cycle = a.cycle > 1 ? ` · cycle ${a.cycle}` : "";
  if (a.kind) {
    // No-break spaces keep "INTERVAL 3/5" and "step 6/11" whole when a narrow HUD wraps the line.
    const step = `${a.kind.label.replace(/ /g, NBSP)}${position ? ` · step${NBSP}${position}` : ""}`;
    return `${step}${left ? ` · ${left}` : ""}${cycle}`;
  }
  const step = position ? ` ${position}` : "";
  return `Walk${step}${left ? ` · ${left}` : ""}${cycle}`;
}

/** The PC clock `seconds` after `now`, in the user's time format with no seconds: "15:40" or "3:40 PM". */
export function finishClock(seconds: number, now: Date, locale?: string): string {
  const end = new Date(now.getTime() + seconds * 1000);
  return new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" }).format(end);
}

/**
 * T-MINUS, the whole program's time left and when it ends: "T-MINUS 23:10 · ENDS 15:40".
 * Paused, the end drifts, so only the time left shows. Null when Rust gives no end (a
 * repeating program, or a step to come with no fixed length).
 */
export function describeTimeLeft(a: ActiveProgram, now: Date = new Date(), locale?: string): string | null {
  const left = a.program_seconds_remaining;
  if (left == null) return null;
  // No-break spaces keep the dot on the time left and the end time whole, so a narrow HUD
  // wraps after the dot, or after T-MINUS when even the time left is too wide.
  const tMinus = `T-MINUS ${formatClock(left)}`;
  if (a.paused) return tMinus;
  const ends = finishClock(left, now, locale).replace(/ /g, NBSP);
  return `${tMinus}${NBSP}· ENDS${NBSP}${ends}`;
}

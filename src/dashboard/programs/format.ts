import type { ActiveProgram, Program, ProgramTally, ProgramWait, StepKind } from "../../ipc";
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
 * program when the code is a kind, and the cycle. No-break spaces keep each count with what it
 * counts: each part is a word or two and a number, which never needs a line of its own to fit.
 */
export function stepParts(a: ActiveProgram): { code: string; place: string | null; cycle: string | null } {
  const position = a.step_count > 1 ? `${a.step_index + 1}/${a.step_count}` : null;
  const code = a.kind ? a.kind.label.replace(/ /g, NBSP) : position ? `STEP${NBSP}${position}` : "STEP";
  const place = a.kind && a.step_count > 1 ? `step${NBSP}${a.step_index + 1}${NBSP}of${NBSP}${a.step_count}` : null;
  const cycle = a.cycle > 1 ? `cycle${NBSP}${a.cycle}` : null;
  return { code, place, cycle };
}

/** A wait for GO's parts, one form on every surface: the step GO starts, its place, its length
 *  (a length, not a clock), the cycle. "WALK \u00b7 5 min \u00b7 cycle 4", under the THEN label. */
export function waitParts(a: ActiveProgram): [string, string | null, string | null, string | null] {
  const { code, place, cycle } = stepParts(a);
  const length = a.seconds_remaining != null ? lengthText(a.seconds_remaining) : null;
  return [code, place, length, cycle];
}

/**
 * The program readout's row labels, the same on the HUD, the Live card and the strip: what the
 * belt does NOW, what comes THEN, and when the program is DONE. One shape, a word for when;
 * none is a button's word (NEXT, PASS and END are presses).
 */
export const READOUT = { now: "NOW", then: "THEN", done: "DONE" } as const;

/** The NOW row: the step's code, then the one number to glance at with the words around it. */
export interface NowReading {
  /** The step in capitals (INTERVAL 3/5, STEP 2/4, CYCLE_REST), or plain words while the program waits for GO. */
  code: string;
  /** Words before the number ("pulse to"). */
  lead: string | null;
  /** The number: the step's clock, or a cool-down's pulse target. */
  glance: string | null;
  /** Words after the number ("left", "bpm"), or the only words of a step with no number ("until END"). */
  tail: string | null;
}

/** What the belt does now, for the NOW row. Rest and walk read one way: the phase, then its time left. */
export function nowReading(a: ActiveProgram): NowReading {
  const clock = a.seconds_remaining != null ? formatClock(a.seconds_remaining) : null;
  if (a.phase === "resting") return { code: "CYCLE_REST", lead: null, glance: clock, tail: clock ? "left" : null };
  if (a.wait) return { code: "waiting for GO", lead: null, glance: null, tail: null };
  const { code } = stepParts(a);
  if (a.pulse_to_bpm != null) return { code, lead: "pulse to", glance: String(a.pulse_to_bpm), tail: "bpm" };
  if (clock) return { code, lead: null, glance: clock, tail: "left" };
  return { code, lead: null, glance: null, tail: "until END" };
}

/** Where the program is, in words that say what each count counts: "cycle 3", "step 6 of 11". */
export function progressText(a: ActiveProgram): string | null {
  const cycle = a.cycle > 1 ? `cycle${NBSP}${a.cycle}` : null;
  const step = a.phase !== "resting" && a.step_count > 1 ? `step${NBSP}${a.step_index + 1}${NBSP}of${NBSP}${a.step_count}` : null;
  return [cycle, step].filter(Boolean).join(" · ") || null;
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
 * One-line description, e.g. "5 min every 20 min · 3.0 km/h · 5.0%". A number and its unit are
 * joined by a no-break space; the words between may wrap where the line is narrow.
 */
export function describeProgram(p: Program): string {
  if (p.steps.length === 0) return "No steps";
  const total = p.steps.reduce((sum, s) => sum + (s.duration_minutes ?? 0), 0);
  const openEnded = p.steps.some((s) => s.duration_minutes == null);
  const first = p.steps[0];
  const pace =
    p.steps.length === 1
      ? [`${first.speed_kmh.toFixed(1)}${NBSP}km/h`, `${first.incline_pct.toFixed(1)}%`]
      : [`${p.steps.length}${NBSP}steps`];

  const length = openEnded
    ? p.steps.length === 1
      ? "Continuous"
      : `${num(total)}${NBSP}min, then continuous`
    : `${num(total)}${NBSP}min`;
  const repeat = p.repeat_every_minutes != null ? ` every ${num(p.repeat_every_minutes)}${NBSP}min` : "";
  const km = distanceLabel(p);
  const parts = [
    `${length}${repeat}`,
    ...pace,
    km ? `${km}${p.repeat_every_minutes != null ? " a cycle" : ""}` : null,
    p.steps.some((s) => s.zone) ? "heart zone" : null,
    p.steps.some((s) => s.pulse_end) ? "pulse end" : null,
  ];
  return parts.filter((part): part is string => part !== null).join(" · ");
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

/** PASS's plain line, the same on the HUD and the Live page. */
export const PASS_SUB = "skip cycle";

/** The program walks its last step and never repeats, so NEXT ends it: there is no step to skip to. */
function onLastStep(a: ActiveProgram | null): a is ActiveProgram {
  return a !== null && a.phase === "walking" && a.repeat_every_minutes == null && a.step_index + 1 >= a.step_count;
}

/**
 * NEXT's plain line, the same on the HUD and the Live page. On a program's last step NEXT ends the
 * program (`skip_program`): a belt it started stops and the walk saves, as DUMP's `end walk` says;
 * a belt that ran before it goes back to that speed; a still belt stays still.
 */
export function nextSub(a: ActiveProgram | null, moving: boolean, offline = false): string {
  if (!onLastStep(a)) return "skip step";
  if (!moving || offline) return "end program";
  return a.end_back_kmh != null ? `set ${a.end_back_kmh.toFixed(1)}` : "end walk";
}

/** Every line NEXT can show, so its cell keeps the room of the longest at the deck's top speed. */
export function nextSubs(topKmh: number): string[] {
  return ["skip step", "end walk", "end program", `set ${topKmh.toFixed(1)}`];
}

/** NEXT's tooltip: the same outcome in a sentence. */
export function nextTitle(a: ActiveProgram | null, moving: boolean): string {
  if (!onLastStep(a)) return "Go to your next step.";
  if (!moving) return "End your program.";
  return a.end_back_kmh != null
    ? `End your program and go back to ${a.end_back_kmh.toFixed(1)} km/h.`
    : "End your program, stop your belt and save your walk.";
}

/**
 * END's plain line, the same on the HUD and the Live page: what END does to your belt, as a verb
 * and its object like NEXT's and PASS's lines beside it. A walking program on a moving belt goes
 * back to the speed from before it, or pauses the belt when it started on a still one. Offline,
 * paused or resting, END only ends the program, so the line promises nothing about the belt.
 */
export function endSub(a: ActiveProgram | null, moving: boolean, offline = false): string {
  if (!a || a.phase !== "walking" || !moving || offline) return "end program";
  return a.end_back_kmh != null ? `set ${a.end_back_kmh.toFixed(1)}` : "pause belt";
}

/** Every line END can show, so its cell keeps the room of the longest at the deck's top speed. */
export function endSubs(topKmh: number): string[] {
  return ["end program", "pause belt", `set ${topKmh.toFixed(1)}`];
}

/** END's tooltip: the same outcome in a sentence. */
export function endTitle(a: ActiveProgram, moving: boolean): string {
  if (a.phase !== "walking" || !moving) return "End your program.";
  return a.end_back_kmh != null
    ? `End your program and go back to ${a.end_back_kmh.toFixed(1)} km/h.`
    : "End your program and pause your belt.";
}

/** The Live card's label for its step line: THEN while the program waits for GO (the line names the step GO starts), else NOW. */
export function activeLabel(a: ActiveProgram): string {
  return a.wait ? READOUT.then : READOUT.now;
}

/**
 * The Live card's step line after its label, the HUD's NOW row on one line:
 * "INTERVAL 3/5 · step 6 of 11 · 02:08 left", "CYCLE_REST · 21:30 left", a cool-down past its
 * minutes "COOL_DOWN · step 5 of 5 · pulse to 114 bpm". A wait for GO names the step GO starts:
 * "WALK · 5 min · cycle 4".
 */
export function describeActive(a: ActiveProgram): string {
  if (a.wait) return activeParts(a).head;
  const { code } = nowReading(a);
  const { place, cycle } = stepParts(a);
  const reading = activeParts(a).tail;
  return (a.phase === "resting" ? [code, reading] : [code, place, reading, cycle]).filter(Boolean).join(" · ");
}

/**
 * The Live card's step line in its two parts: what the step is (`head`: the code, its place, the
 * cycle, in the order they give way) and the reading (`tail`: "02:08 left"), so the card can keep
 * the reading whole at one place and cut the head from its end. A wait for GO is all head.
 */
export function activeParts(a: ActiveProgram): { head: string; tail: string | null } {
  if (a.wait) return { head: waitParts(a).filter((p): p is string => p !== null).join(" · "), tail: null };
  const now = nowReading(a);
  // The number stays with the word that says what it is ("114 bpm", "02:08 left").
  const reading = [now.lead, [now.glance, now.tail].filter(Boolean).join(NBSP)].filter(Boolean).join(" ") || null;
  if (a.phase === "resting") return { head: now.code, tail: reading };
  const { place, cycle } = stepParts(a);
  return { head: [now.code, place, cycle].filter(Boolean).join(" · "), tail: reading };
}

/** The PC clock `seconds` after `now`, in the user's time format with no seconds: "15:40" or "3:40 PM". */
export function finishClock(seconds: number, now: Date, locale?: string): string {
  const end = new Date(now.getTime() + seconds * 1000);
  return new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" }).format(end);
}

/** Whole minutes left, rounded up, as a length: "17 min left" ("1 min left" under a minute). */
function minutesLeft(seconds: number): string {
  return `${Math.max(1, Math.ceil(seconds / 60))}${NBSP}min${NBSP}left`;
}

/**
 * The DONE row, longest form first: when the whole program ends on the PC's clock, then its time
 * left as a length, so the step's clock is the readout's one countdown: "9:07 AM · 17 min left",
 * then "9:07 AM". Paused, the end drifts, so only the time left shows. Empty when Rust gives no
 * end (a repeating program, or a step to come with no fixed length).
 */
export function doneForms(a: ActiveProgram, now: Date = new Date(), locale?: string): string[] {
  const left = a.program_seconds_remaining;
  if (left == null) return [];
  if (a.paused) return [minutesLeft(left)];
  const ends = finishClock(left, now, locale).replace(/ /g, NBSP);
  return [`${ends} · ${minutesLeft(left)}`, ends];
}

/** The DONE row whole, for the Live card; null when the program has no end to name. */
export function describeTimeLeft(a: ActiveProgram, now: Date = new Date(), locale?: string): string | null {
  return doneForms(a, now, locale)[0] ?? null;
}

const MINUTE_MS = 60_000;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;

/**
 * How long ago `thenMs` was, in the largest whole unit: "5 min", "3 h", "12 d". Days stay days
 * however many, so the codes keep one shape. Under a minute (or a clock that runs behind a
 * walk's end) reads as 1 min.
 */
export function agoText(thenMs: number, nowMs: number): string {
  const ms = Math.max(0, nowMs - thenMs);
  if (ms < HOUR_MS) return `${Math.max(1, Math.floor(ms / MINUTE_MS))}${NBSP}min`;
  if (ms < DAY_MS) return `${Math.floor(ms / HOUR_MS)}${NBSP}h`;
  return `${Math.floor(ms / DAY_MS)}${NBSP}d`;
}

/** Kilometres for the tally: one decimal under 10 km, whole kilometres from there. */
function tallyKm(meters: number): string {
  const km = meters / 1000;
  return `${km < 10 ? km.toFixed(1) : Math.round(km).toString()}${NBSP}km`;
}

/** PROGRAM_TALLY's line on a Programs row (#583): `12 WALKS · 31 km · LAST 3 d AGO`. */
export function describeTally(t: ProgramTally, nowMs: number): string {
  const walks = `${t.walks}${NBSP}${t.walks === 1 ? "WALK" : "WALKS"}`;
  return [walks, tallyKm(t.meters), `LAST${NBSP}${agoText(t.last_end_ms, nowMs)}${NBSP}AGO`].join(" · ");
}

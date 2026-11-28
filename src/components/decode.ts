import { useEffect, useState } from "react";

/**
 * The decode: noise glyphs that settle into the real letters from the left,
 * one frame at a time. LINK UP plays it on the HUD logo (#374, HudHeader) and
 * `Swap` on text that changes in place (#459). Display only, and off while the
 * OS asks for reduced motion.
 */
export function prefersReducedMotion(): boolean {
  return typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** One frame of the decode. */
export const DECODE_FRAME_MS = 45;

/**
 * How a decode runs: `lead` frames of noise only, then the letters settle left
 * to right over `spread` frames. `digitsApart` keeps digits for digits and
 * other glyphs for the rest, for text whose digits sit in their own cells
 * (`Figures`), so the noise lines up with it.
 */
export interface DecodeTiming {
  lead: number;
  spread: number;
  digitsApart?: boolean;
}

/**
 * Glyph advance widths in Orbitron, relative to each other (11 px bold, from
 * canvas measureText in the mocked HUD preview). Only compared, never used as
 * a size: a noise glyph is clipped to the letter it covers, so it is picked
 * no wider than that letter. Letter spacing adds the same to every glyph, so
 * they compare the same at any spacing.
 */
export const ADVANCE: Readonly<Record<string, number>> = {
  N: 9.152, E: 8.426, O: 9.108, S: 9.086, T: 8.349, R: 9.075, I: 2.354, D: 9.174,
  A: 9.196, B: 9.152, C: 9.042, F: 7.953, G: 9.13, H: 9.361, J: 8.58, K: 8.767, L: 8.569,
  M: 10.208, P: 8.701, Q: 9.724, U: 9.108, V: 11.033, W: 12.969, X: 8.932, Y: 8.866, Z: 9.031,
  "0": 9.174, "1": 4.301, "2": 9.13, "3": 9.086, "4": 8.03, "5": 9.13, "6": 9.02, "7": 7.26,
  "8": 9.174, "9": 9.108, "#": 8.767, "/": 5.731, "<": 5.203, ">": 5.225, _: 9.108, "|": 2.354,
};
const GLYPHS = Object.keys(ADVANCE);
/** A character with no width above stands for a mid-width letter (lowercase, punctuation). */
const UNKNOWN = ADVANCE.E;
const pools = new Map<string, string>();
const isDigit = (c: string) => c >= "0" && c <= "9";
/**
 * Every glyph no wider than `ch`. With `digitsApart` a digit takes any digit
 * (each sits in a cell as wide as the widest) and the rest no digits.
 */
export function noiseFor(ch: string, digitsApart = false): string {
  const key = `${digitsApart ? 1 : 0}${ch}`;
  let pool = pools.get(key);
  if (pool === undefined) {
    const w = ADVANCE[ch.toUpperCase()] ?? UNKNOWN;
    pool =
      digitsApart && isDigit(ch)
        ? "0123456789"
        : GLYPHS.filter((g) => ADVANCE[g] <= w && !(digitsApart && isDigit(g))).join("") || ch;
    pools.set(key, pool);
  }
  return pool;
}

/** A swap's decode (#459, `Swap`'s `glitch`): two frames of noise, then the letters settle over four, about 0.27 s. */
export const SWAP_DECODE: DecodeTiming = { lead: 2, spread: 4, digitsApart: true };

/** A small integer hash, so a frame's noise is a pure function of its inputs. */
function hash(a: number, b: number, c: number): number {
  let h = (a * 374761393 + b * 668265263 + c * 2246822519) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177) >>> 0;
  return (h ^ (h >>> 16)) >>> 0;
}

/** Frames in a whole decode. */
export const decodeFrames = (t: DecodeTiming) => t.lead + t.spread;

/**
 * `text` at `frame` of a decode: settled letters left of the edge, noise to
 * its right, one glyph per character; spaces stay spaces. `seed` picks the
 * noise, so each run looks different.
 */
export function decodeFrame(text: string, frame: number, t: DecodeTiming, seed = 0): string {
  const chars = Array.from(text);
  return chars
    .map((ch, i) => {
      if (/\s/.test(ch) || frame >= t.lead + Math.floor((i * t.spread) / chars.length)) return ch;
      const pool = noiseFor(ch, t.digitsApart);
      return pool[hash(seed, frame, i) % pool.length];
    })
    .join("");
}

interface Run {
  trigger: unknown;
  seed: number;
  frame: number;
}

/**
 * Plays a decode of `text` each time `trigger` changes; the value it starts
 * with never plays, so mounting or reopening a view shows the text as it is.
 * Returns the frame's noise (as long as `text`), or null while none plays.
 * Never under reduced motion.
 */
export function useDecode(text: string, trigger: unknown, t: DecodeTiming): string | null {
  const total = decodeFrames(t);
  const [run, setRun] = useState<Run>({ trigger, seed: 0, frame: total });
  if (trigger !== run.trigger) {
    // Adjusting state while rendering: the first frame of noise paints with the new text.
    setRun({ trigger, seed: run.seed + 1, frame: prefersReducedMotion() ? total : 0 });
  }
  const playing = run.frame < total;
  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => setRun((r) => (r.frame < total ? { ...r, frame: r.frame + 1 } : r)), DECODE_FRAME_MS);
    return () => window.clearInterval(id);
  }, [playing, run.seed, total]);
  return playing ? decodeFrame(text, run.frame, t, run.seed) : null;
}

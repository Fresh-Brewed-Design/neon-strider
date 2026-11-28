import { ADVANCE, decodeFrame, type DecodeTiming } from "../components/decode";

export { ADVANCE };
export const TITLE = "NEON STRIDER";
/** Frames before the first letter settles; each later letter settles one frame after the one before. */
export const SCRAMBLE_LEAD = 4;
/** LINK UP's timing on the shared decode (`components/decode.ts`): one letter a frame, about 0.7 s. */
export const TITLE_TIMING: DecodeTiming = { lead: SCRAMBLE_LEAD, spread: TITLE.length };

/** The title at `frame`: settled letters left of the edge, noise no wider than each letter to its right; spaces stay spaces. */
export function scrambled(frame: number, seed = 0): string {
  return decodeFrame(TITLE, frame, TITLE_TIMING, seed);
}

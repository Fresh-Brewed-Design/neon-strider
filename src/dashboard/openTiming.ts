// The dashboard's side of the open-time log (#523): Rust times each open from
// the request to the window shown, and this reports the first frame the page
// draws after it, so the log has both numbers.

import { dispatch } from "../ipc";

/** Calls `cb` once the frame after the next one starts: by then the next frame has been drawn. */
export function afterPaint(cb: () => void): void {
  requestAnimationFrame(() => requestAnimationFrame(cb));
}

/** Tell Rust the page has painted since it showed. Rust logs it once per open and ignores the rest. */
export function reportPainted(): void {
  afterPaint(() => {
    dispatch({ type: "dashboard_painted" }).catch((e) => console.warn("[dashboard] paint not reported", e));
  });
}

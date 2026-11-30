import type { HeartRateSnapshot } from "../../ipc/bindings/HeartRateSnapshot";
import type { StatusTone } from "../../state/linkStatus";

/** The pill tone for HEART_LINK's status: cyan linked, yellow busy or waiting for a watch to broadcast, red fault. */
export function heartRateTone(h: HeartRateSnapshot): StatusTone {
  switch (h.status) {
    case "connected":
      return "ok";
    case "searching":
    case "waiting":
      return "working";
    case "error":
      return "problem";
    default:
      return "idle";
  }
}

/**
 * `HEART_LINK // LINKED`, from Rust's deck-voice label. With no sensor picked
 * the feature is off, so it reads OFF: NO_CARRIER is only the treadmill's.
 */
export function heartRatePill(h: HeartRateSnapshot): string {
  return `HEART_LINK // ${h.status === "off" ? "OFF" : h.label}`;
}

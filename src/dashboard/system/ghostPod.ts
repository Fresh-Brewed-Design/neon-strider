import type { GhostPodSnapshot } from "../../ipc/bindings/GhostPodSnapshot";
import type { StatusTone } from "../../state/linkStatus";

/** The pill tone for GHOST_POD's status: cyan linked, yellow busy, red fault. */
export function ghostPodTone(p: GhostPodSnapshot): StatusTone {
  switch (p.status) {
    case "connected":
      return "ok";
    case "starting":
    case "advertising":
      return "working";
    case "error":
      return "problem";
    default:
      return "idle";
  }
}

/**
 * `GHOST_POD // LINKED`, from Rust's deck-voice label. Switched off it reads
 * OFF: NO_CARRIER is only the treadmill's.
 */
export function ghostPodPill(p: GhostPodSnapshot): string {
  return `GHOST_POD // ${!p.enabled || p.status === "off" ? "OFF" : p.label}`;
}

/** What the pod sends now, while a watch reads it. */
export function ghostPodReading(p: GhostPodSnapshot): string | null {
  if (p.status !== "connected") return null;
  return `Sending ${p.speed_kmh.toFixed(1)} km/h`;
}

/** What the power switch reports: a watch reading the watts, or waiting for one. */
export function ghostPodPowerReading(p: GhostPodSnapshot): string | null {
  if (!p.enabled || !p.power_enabled || p.status === "error") return null;
  if (p.power_watches > 0) return `A watch reads power. GHOST_POD sends ${p.power_w} W.`;
  return "No watch reads power yet. Add a power sensor on your watch.";
}

// ?walkaway=warning: the idle warning counting down (STAY cancels it, reaching 0
// stops the belt). ?walkaway=stopped (or =lock): the belt was stopped and the
// walk ended because the PC was locked; ?walkaway=idle: stopped after no input;
// ?walkaway=stopping: the idle stop on its way, the treadmill not yet still.
// The stopped card has OK only. With ?footfall the idle cards name the deck's
// steps too.
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

/** Walk-away's stop (Rust's `safety_stop`): the belt stops and any program ends. */
function stop(reason: "lock" | "idle", stopped: boolean) {
  Object.assign(snapshot.walkaway, { card: "stopped", reason, stop_in_s: 0, belt_stopped: stopped });
  snapshot.deck.status = stopped ? "Stopped" : "Stopping";
  snapshot.active_program = null;
}

export const walkaway: Scenario = {
  apply() {
    const walkawayFlag = params.get("walkaway");
    if (walkawayFlag === "warning") {
      Object.assign(snapshot.walkaway, { card: "warning", stop_in_s: 30, reason: "idle" });
    } else if (walkawayFlag === "stopped" || walkawayFlag === "paused" || walkawayFlag === "lock") {
      stop("lock", true);
    } else if (walkawayFlag === "idle") {
      stop("idle", true);
    } else if (walkawayFlag === "stopping") {
      stop("idle", false);
    }
  },
  /** One second of the walk-away warning (Rust recomputes `stop_in_s` each snapshot). */
  tick() {
    const w = snapshot.walkaway;
    if (w.card !== "warning") return false;
    if (w.stop_in_s > 1) {
      w.stop_in_s -= 1;
    } else {
      stop(w.reason ?? "idle", true);
    }
    return true;
  },
  commands: {
    walkaway_set_config: (c) => {
      if (c.idle_minutes < 2 || c.idle_minutes > 30) throw "Idle time must be between 2 and 30 minutes";
      Object.assign(snapshot.walkaway, { lock_enabled: c.lock_enabled, idle_enabled: c.idle_enabled, idle_minutes: c.idle_minutes });
      if (!c.idle_enabled && snapshot.walkaway.card === "warning") snapshot.walkaway.card = "none";
    },
    walkaway_stay: () => Object.assign(snapshot.walkaway, { card: "none", stop_in_s: 0 }),
    walkaway_ok: () => {
      if (snapshot.walkaway.card === "stopped") Object.assign(snapshot.walkaway, { card: "none", reason: null, belt_stopped: false });
    },
  },
};

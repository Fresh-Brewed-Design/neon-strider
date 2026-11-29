// DEADMAN_SWITCH, the footfall safety stop (System -> Treadmill, on by default).
// ?deadman (or =stopped): the HUD card after 3 s with no steps stopped the belt;
// =stopping the card while the treadmill has not confirmed the stop yet;
// =link the card after a reconnect found the belt running empty;
// =armed a walk with the step counter counting and the stop armed, no card;
// =off the switch off.
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

export const deadman: Scenario = {
  apply() {
    const flag = params.get("deadman");
    if (flag === null) return;
    const f = snapshot.footfall_stop;
    if (flag === "off") {
      f.enabled = false;
      return;
    }
    f.live = true;
    if (flag === "armed") {
      f.armed = true;
      return;
    }
    const stopped = flag !== "stopping";
    f.card = { reason: flag === "link" ? "link_lost" : "no_steps", stopped };
    // The stop ended any program and cleared the speed, as END does.
    snapshot.active_program = null;
    Object.assign(snapshot.deck, stopped ? { status: "Stopped", speed_kmh: 0, target_speed_kmh: 0 } : { status: "Running" });
  },
  commands: {
    footfall_stop_set: (c) => {
      snapshot.footfall_stop.enabled = c.on;
      if (!c.on) snapshot.footfall_stop.armed = false;
    },
    footfall_stop_ok: () => {
      snapshot.footfall_stop.card = null;
    },
  },
};

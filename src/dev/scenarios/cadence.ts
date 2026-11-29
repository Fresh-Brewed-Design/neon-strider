// GAIT_TEMPO, cadence from the deck's steps (#472). ?cadence pins it on the HUD
// after STEPS at 104 steps a minute, and in History every walk has an average
// cadence and its samples a cadence; ?cadence=none pins it with no live counter
// (--) and leaves History without cadence.
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

const flag = params.get("cadence");

/** History's walks carry cadence (`history.ts`). */
export const cadenceWalks = flag !== null && flag !== "none";

export const cadence: Scenario = {
  apply() {
    if (flag === null) return;
    const w = snapshot.hud.widgets;
    if (!w.includes("CADENCE")) w.splice(w.indexOf("STEPS") + 1, 0, "CADENCE");
    snapshot.session.cadence_spm = cadenceWalks ? 104 : null;
  },
};

// ALTITUDE_GAIN (metres climbed). ?climb pins CLIMB on the HUD after TILT, at
// 61 m on this walk, with Neural flow off (unless ?neural is given). The
// Live page's nine tiles stay full, so it shows on the line beside the title.
// ?climb=short is 4.3 m (one decimal under 10 m); ?climb=long is 1234 m, the
// widest reading. History's mock walks climb at their 4 % average incline.
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

const READINGS: Record<string, number> = { short: 4.3, long: 1234.6 };

export const climb: Scenario = {
  apply() {
    if (!params.has("climb")) return;
    const w = snapshot.hud.widgets;
    if (!w.includes("ALTITUDE_GAIN")) w.splice(w.indexOf("INCLINE") + 1, 0, "ALTITUDE_GAIN");
    snapshot.session.climb_m = READINGS[params.get("climb") ?? ""] ?? 61.4;
    // ?neural=... keeps Neural flow as that scenario set it.
    if (!params.has("neural")) snapshot.neural.enabled = false;
  },
};

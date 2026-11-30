// ?stepmap=closed: the Live page shows the stats under a running program's card, as after a
// press on STATS; ?stepmap=open shows STEP_MAP again. Either one is kept like that press, in the
// preview's own storage, so a later load without the flag stays as it was left.
import { writePref } from "../../dashboard/localPrefs";
import { params } from "../mockState";
import type { Scenario } from "./types";

/** The Live page's preference key (`STEP_MAP_PREF` in LivePage.tsx). */
const STEP_MAP_PREF = "liveStepMap";

export const stepMap: Scenario = {
  install() {
    const flag = params.get("stepmap");
    if (flag === "closed" || flag === "open") writePref(STEP_MAP_PREF, flag);
  },
};

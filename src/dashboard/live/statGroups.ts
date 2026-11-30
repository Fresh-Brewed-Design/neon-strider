import type { HudWidget } from "../../ipc";
import { STAT_WIDGETS } from "../../widgets/registry";

/** A group of stats under one plain heading. */
export interface StatGroup {
  title: string;
  ids: HudWidget[];
}

/**
 * The Live page's stats by the time they cover. THIS WALK is every stat of the walk on the belt
 * (the registry's `walk` flag), in pairs: time, distance with its climb, steps with their tempo,
 * then calories. PULSE_RATE ends its column, so a zone line coming or going moves no other stat.
 */
export const WALK_GROUP: StatGroup = {
  title: "This walk",
  ids: ["TIMER", "DISTANCE", "ALTITUDE_GAIN", "STEPS", "CADENCE", "CALORIES"],
};
export const OTHER_GROUPS: StatGroup[] = [
  { title: "Today and all time", ids: ["DAILY", "PC_WALK_SHARE", "ODOMETER"] },
  { title: "Now", ids: ["NEURAL", "HEART_RATE"] },
];

/** VELOCITY and TILT are the control cards above the stats. */
const ON_CONTROLS: HudWidget[] = ["VELOCITY", "INCLINE"];

/** Every stat the Live page lists, in its order on the page. */
export const LIVE_STAT_IDS: HudWidget[] = [WALK_GROUP, ...OTHER_GROUPS].flatMap((g) => g.ids);

/** Stats in the registry that no group lists; a test keeps it empty, so a new stat cannot go missing from Live. */
export const UNGROUPED = STAT_WIDGETS.filter((w) => !ON_CONTROLS.includes(w.id) && !LIVE_STAT_IDS.includes(w.id)).map((w) => w.id);

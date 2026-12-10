// ?wheel=off: WHEEL_JOG switched off in System -> Desk, so the mouse wheel over
// the speed and incline readings on the HUD and Live does nothing.
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

export const wheelSteps: Scenario = {
  apply() {
    if (params.get("wheel") === "off") snapshot.wheel_steps.enabled = false;
  },
  commands: {
    wheel_steps_set: (c) => (snapshot.wheel_steps.enabled = c.on),
  },
};

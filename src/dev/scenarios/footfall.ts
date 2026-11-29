// FOOTFALL (System -> Desk, under the idle pause; on by default): the deck's
// steps count as input for walk-away's idle timer. System -> Diagnostics shows
// the step counter line. ?footfall: the count moving about once a second;
// =frozen the count still for 38 s with the belt running; =none the deck
// sending 0 the whole walk (not live, so steps change nothing); =off the switch
// off with the count moving. With ?walkaway=warning|idle the card names the steps.
import { params, snapshot } from "../mockState";
import type { Scenario } from "./types";

export const footfall: Scenario = {
  apply() {
    const flag = params.get("footfall");
    if (flag === null) return;
    const w = snapshot.walkaway;
    w.steps_input = flag !== "off";
    if (flag === "none") {
      w.deck_steps = { count: 0, moves: 0, live: false, still_s: 212 };
    } else if (flag === "frozen") {
      w.deck_steps = { count: 2318, moves: 2318, live: true, still_s: 38 };
    } else {
      w.deck_steps = { count: 2318, moves: 2318, live: true, still_s: 0 };
    }
  },
  /** One second of the walk: a moving count moves, a frozen one ages. */
  tick() {
    const flag = params.get("footfall");
    const r = snapshot.walkaway.deck_steps;
    if (flag === null || r.count === null || r.still_s === null) return false;
    if (flag === "frozen" || flag === "none") {
      r.still_s += 1;
    } else {
      r.count += 1;
      r.moves += 1;
    }
    return true;
  },
  commands: {
    walkaway_steps_input_set: (c) => {
      snapshot.walkaway.steps_input = c.on;
    },
  },
};

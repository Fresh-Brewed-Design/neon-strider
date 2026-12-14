// HOLD_JACK (#676): VEL and TILT's + and − step the mock's targets as Rust does (one speed byte,
// one incline level, held to the deck's range), so a held button can be seen stepping in the
// previews. A held press's repeat (`nudge_repeat`) is taken only while the belt runs, as
// `held_press_may_repeat` does. No URL flag: a held button repeats with the mock belt running.
import type { Command } from "../../ipc";
import { snapshot } from "../mockState";
import type { Scenario } from "./types";

const tenth = (v: number) => Math.round(v * 10) / 10;

function step(incline: boolean, up: boolean) {
  const d = snapshot.deck;
  if (incline) {
    const per = Math.abs(d.incline_pct_per_level) || 1;
    d.target_incline_pct = tenth(Math.min(d.max_incline_pct, Math.max(d.incline_offset_pct, d.target_incline_pct + (up ? per : -per))));
  } else {
    d.target_speed_kmh = tenth(Math.min(d.max_speed_kmh, Math.max(d.min_speed_kmh, d.target_speed_kmh + (up ? 0.1 : -0.1))));
  }
}

function repeat(c: Extract<Command, { type: "nudge_repeat" }>) {
  const p = snapshot.active_program;
  if (snapshot.deck.status !== "Running" || snapshot.easy_stop.easing || (p && (p.paused || p.wait !== null))) return;
  step(c.incline, c.up);
}

export const holdJack: Scenario = {
  commands: {
    nudge_speed: (c) => step(false, c.up),
    nudge_incline: (c) => step(true, c.up),
    nudge_repeat: repeat,
  },
};

import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch } from "../../ipc";
import { systemLabel } from "../../names";
import { useAppSnapshot, useAppState } from "../../state/useAppState";
import { Hint, Label } from "../ui";
import { deckStepsText } from "./deckSteps";
import { Toggle } from "./fields";

/**
 * System -> Desk, under the idle pause: FOOTFALL (Rust's `walkaway.rs`, on by
 * default). The treadmill's counted steps are input for walk-away's idle
 * timer, so a hands-free walk never sets off the warning. It sits with the
 * idle settings because it only changes when the idle pause comes; stepping
 * off is DEADMAN_SWITCH's job, in System -> Treadmill.
 */
export function FootfallSetting() {
  const s = useAppSnapshot();
  const toggle = useAction();
  if (!s) return null;
  const w = s.walkaway;
  const label = systemLabel("FOOTFALL");
  // Whether steps count on the connected treadmill, shown without opening More.
  const counter = !s.connection.connected
    ? null
    : w.deck_steps.live
      ? "The treadmill's step counter is counting."
      : "The treadmill's step counter has not counted since the treadmill connected.";
  return (
    <div>
      <Toggle
        label={label}
        description="Steps the treadmill counts hold off the idle pause."
        hint={[
          "A walk with no keyboard or mouse input carries on while you keep stepping.",
          "The idle minutes count from the last step.",
          "A treadmill with no step counter changes nothing.",
        ]}
        checked={w.steps_input}
        onChange={(on) => void toggle.run(() => dispatch({ type: "walkaway_steps_input_set", on }))}
      />
      {w.steps_input && counter && <Hint className="mt-1">{counter}</Hint>}
      <ActionStatus
        pending={toggle.pending}
        error={toggle.error && `Could not switch FOOTFALL ${w.steps_input ? "off" : "on"}: ${toggle.error}`}
        className="mt-1"
      />
    </div>
  );
}

/**
 * System -> Diagnostics: the treadmill's own step counter as walk-away reads
 * it (`walkaway.deck_steps`), for checking the counter on the treadmill.
 */
export function DeckStepsLine() {
  const r = useAppState((s) => s.walkaway.deck_steps);
  if (!r) return null;
  return (
    <div>
      <Label className="mb-1 block">STEP COUNTER</Label>
      <span className="font-mono text-[11px] text-white/70">{deckStepsText(r)}</span>
      <Hint className="mt-0.5">Walk, then step off the belt: a step sensor stops counting.</Hint>
    </div>
  );
}

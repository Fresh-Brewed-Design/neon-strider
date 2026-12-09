import { dispatch } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { systemLabel } from "../../names";
import { Toggle } from "./fields";

/**
 * WHEEL_JOG (#669): whether the mouse wheel over the speed and incline readings on the HUD and
 * Live steps their targets. On by default; off keeps a scroll meant for a window under the HUD
 * from changing the belt.
 */
export function WheelStepsSetting() {
  const s = useAppSnapshot();
  const action = useAction();
  if (!s) return null;
  return (
    <div>
      <Toggle
        label={systemLabel("WHEEL_JOG")}
        checked={s.wheel_steps.enabled}
        onChange={(on) => void action.run(() => dispatch({ type: "wheel_steps_set", on }))}
        description="Scrolling over a speed or incline reading on the HUD or Live changes your belt's target."
        hint="Buttons and shortcuts change speed and incline with WHEEL_JOG off."
      />
      <ActionStatus pending={action.pending} error={action.error} className="mt-1" />
    </div>
  );
}

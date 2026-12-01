import { dispatch } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { systemLabel } from "../../names";
import { Toggle } from "./fields";

/** Lights out: stop the treadmill (ending a walking program) when the PC's display turns off; a program at rest carries on. */
export function LightsOutSetting() {
  const s = useAppSnapshot();
  const action = useAction();
  if (!s) return null;
  return (
    <div>
      <Toggle
        label={systemLabel("LIGHTS_OUT")}
        checked={s.lights_out.enabled}
        onChange={(enabled) => void action.run(() => dispatch({ type: "lights_out_set_config", enabled }))}
        description="Your belt stops when your display turns off."
        hint={["A walking program ends.", "A program at rest carries on."]}
      />
      <ActionStatus pending={action.pending} error={action.error} className="mt-1" />
    </div>
  );
}

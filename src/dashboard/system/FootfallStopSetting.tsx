import { dispatch } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { systemLabel } from "../../names";
import { useAppSnapshot } from "../../state/useAppState";
import { Hint } from "../ui";
import { Toggle } from "./fields";

/**
 * DEADMAN_SWITCH, the footfall safety stop (Rust's `footfall_stop.rs`): the
 * belt stops soon after the treadmill's step counter stops counting. On by
 * default; a treadmill whose counter never counts never arms it.
 */
export function FootfallStopSetting() {
  const s = useAppSnapshot();
  const action = useAction();
  if (!s) return null;
  const f = s.footfall_stop;
  // Whether the stop can arm on the connected treadmill, shown without opening More.
  const counter = !s.connection.connected
    ? null
    : f.live
      ? "The treadmill's step counter is counting."
      : "The treadmill's step counter has not counted since the treadmill connected.";
  return (
    <div>
      <Toggle
        label={systemLabel("DEADMAN_SWITCH")}
        checked={f.enabled}
        onChange={(on) => void action.run(() => dispatch({ type: "footfall_stop_set", on }))}
        description={`The belt stops ${f.silence_s} s after the last step the treadmill counts.`}
        hint={[
          "The stop arms at the first step after each belt start.",
          "A treadmill with no step counter never arms the stop.",
        ]}
      />
      {f.enabled && counter && <Hint className="mt-1">{counter}</Hint>}
      <ActionStatus pending={action.pending} error={action.error} className="mt-1" />
    </div>
  );
}

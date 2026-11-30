import { dispatch } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { systemLabel } from "../../names";
import { useAppSnapshot } from "../../state/useAppState";
import { CountingTag } from "./FootfallSetting";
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
  // A live counter shows as a tag; a quiet one is said once, in Diagnostics' STEP COUNTER.
  const counting = f.enabled && s.connection.connected && f.live;
  return (
    <div>
      <Toggle
        label={systemLabel("DEADMAN_SWITCH")}
        checked={f.enabled}
        tag={counting && <CountingTag />}
        onChange={(on) => void action.run(() => dispatch({ type: "footfall_stop_set", on }))}
        description={`Your belt stops ${f.silence_s} s after the last footstep your treadmill counts.`}
        hint={[
          "DEADMAN_SWITCH arms at your first footstep after each belt start.",
          "DEADMAN_SWITCH never arms on a treadmill with no step counter.",
        ]}
      />
      <ActionStatus pending={action.pending} error={action.error} className="mt-1" />
    </div>
  );
}

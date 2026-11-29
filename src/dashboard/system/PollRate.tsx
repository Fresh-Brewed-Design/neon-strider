import { dispatch } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { Hint } from "../ui";
import { ChoiceGroup, More } from "./fields";
import { pollChoiceLabel } from "./traffic";

const LABEL = "POLL_RATE: Status poll interval";

/**
 * Diagnostics: how often the app asks the treadmill for a status frame
 * (`snapshot.traffic.poll_ms`, Rust's `engine::POLL_CHOICES_MS`), for a
 * TRAFFIC_TAP recording that shows how often the deck updates its readings.
 * Not saved: Rust starts at the usual rate every launch.
 */
export function PollRate() {
  const t = useAppSnapshot()?.traffic;
  const change = useAction();
  if (!t || t.poll_choices_ms.length === 0) return null;

  const usual = t.poll_choices_ms[0];
  const options = t.poll_choices_ms.map((ms) => ({ value: String(ms), label: pollChoiceLabel(ms, usual) }));
  const pick = (value: string) =>
    void change.run(() => dispatch({ type: "traffic_poll_rate", ms: Number(value) }));

  return (
    <div>
      <div className="font-mono text-xs font-bold uppercase tracking-[0.12em] text-white/85">{LABEL}</div>
      <Hint>How often the app asks the treadmill for its readings while the belt moves.</Hint>
      <More
        label={LABEL}
        lines={[
          "A faster rate shows in a TRAFFIC_TAP recording how often the treadmill updates a reading, such as its step count.",
          `A still belt is asked every ${usual} ms whatever is picked.`,
          "It only sends more status requests, never a command, and a command never waits for one. If the treadmill drops the link or stops answering, go back to the usual rate.",
          "A recording at 50 ms reaches its 20 MB limit after about an hour and a half of walking.",
          `Back to ${usual} ms at every launch.`,
        ]}
      />
      <div className="mt-2">
        <ChoiceGroup label={LABEL} options={options} value={String(t.poll_ms)} onChange={pick} />
      </div>
      <ActionStatus
        pending={change.pending}
        error={change.error && `Could not change the poll rate: ${change.error}`}
        className="mt-1"
      />
    </div>
  );
}

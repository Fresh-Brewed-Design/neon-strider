import { dispatch } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { Hint, NeonButton } from "../ui";
import { ChoiceGroup, CodenameLabel, More } from "./fields";
import { hasPollTest, POLL_TEST } from "./pollTest";
import { pollChoiceLabel } from "./traffic";

/** A POLL_RATE choice: the unit stays lower case inside the upper-case button. */
function PollChoice({ ms, usual }: { ms: number; usual: number }) {
  return (
    <span aria-label={pollChoiceLabel(ms, usual)}>
      {ms} <span className="normal-case">ms</span>
      {ms === usual && " · usual"}
    </span>
  );
}

const LABEL = "POLL_RATE: Status poll interval";

/**
 * Diagnostics: how often the app asks the treadmill for a status frame
 * (`snapshot.traffic.poll_ms`, Rust's `engine::POLL_CHOICES_MS`), for a
 * TRAFFIC_TAP recording that shows how often the deck updates its readings.
 * Not saved: Rust starts at the usual rate every launch.
 */
export function PollRate() {
  const snapshot = useAppSnapshot();
  const change = useAction();
  const add = useAction();
  const t = snapshot?.traffic;
  if (!snapshot || !t || t.poll_choices_ms.length === 0) return null;
  const added = hasPollTest(snapshot.programs);

  const usual = t.poll_choices_ms[0];
  const options = t.poll_choices_ms.map((ms) => ({ value: String(ms), label: <PollChoice ms={ms} usual={usual} /> }));
  const pick = (value: string) =>
    void change.run(() => dispatch({ type: "traffic_poll_rate", ms: Number(value) }));

  return (
    <div>
      <CodenameLabel label={LABEL} />
      <Hint>How often Neon Strider asks your treadmill for its readings while your belt moves.</Hint>
      <More
        label={LABEL}
        lines={[
          "The usual rate keeps up with your treadmill.",
          "A faster rate shows in a TRAFFIC_TAP recording how often your treadmill updates a reading, such as its step count.",
          "A still belt is asked every 600 ms whatever is picked.",
          "A faster rate only sends more status requests, never a command, and a command never waits for one.",
          "If your treadmill drops the link or stops answering, go back to the usual rate.",
          "At 50 ms your treadmill drops a quarter to half of its replies.",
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
      <div className="mt-3">
        <NeonButton
          disabled={added || add.pending}
          onClick={() =>
            void add.run(() => dispatch({ type: "traffic_poll_test_add" }), {
              done: `${POLL_TEST} is in Programs. It never starts by itself.`,
            })
          }
          className="px-3 py-1.5"
        >
          Add {POLL_TEST}
        </NeonButton>
        <Hint className="mt-1">{POLL_TEST} is a five-minute program for a TRAFFIC_TAP recording.</Hint>
        <More
          label={POLL_TEST}
          lines={[
            "A minute each at 2, 3 and 4 km/h, held to your treadmill and STRIDE_FIT.",
            "Then a minute paused.",
            "Then 3 km/h once you press GO.",
            `Press DUMP when ${POLL_TEST} ends.`,
          ]}
        />
        <ActionStatus
          pending={add.pending}
          done={add.done ?? (added ? `${POLL_TEST} is in Programs.` : null)}
          error={add.error && `Could not add ${POLL_TEST}: ${add.error}`}
          className="mt-1"
        />
      </div>
    </div>
  );
}

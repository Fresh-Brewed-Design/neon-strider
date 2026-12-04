import { dispatch } from "../../../ipc";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { useTreadmillStore } from "../../../store/treadmillStore";
import { PLAIN } from "../../../names";
import { GhostButton, Hint, Label, NeonButton, PlainLine } from "../../ui";
import { cx } from "../../util";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow, WrapRow } from "../../lineup";

const plural = (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${many}`);

/**
 * START FRESH (`calibration_start_fresh`): Rust sets the treadmill's points
 * aside, so the guided walk starts from none instead of averaging into them.
 * Shown with the top speed question while the treadmill has points and no set
 * is aside. Never moves the belt.
 */
export function StartFresh() {
  const action = useAction();
  return (
    <div className="space-y-1">
      {/* The two lines with START FRESH beside them on the first line's baseline, or under them at
          the full width once they would get less than the side row's text minimum. */}
      <SideRow align="baseline" gap="0.25rem 0.75rem" data-testid="header-with-action">
        {/* Says the points are kept, so START FRESH never reads as a delete. */}
        <div className={cx(SIDE_TEXT, "flex flex-col gap-0.5")}>
          <Hint>START FRESH sets your saved points aside for a new walk.</Hint>
          <Hint>Nothing is deleted. You can bring your points back later.</Hint>
        </div>
        <GhostButton
          className={cx(SIDE_CONTROLS, "border border-white/15")}
          disabled={action.pending}
          onClick={() => void action.run(() => dispatch({ type: "calibration_start_fresh" }))}
        >
          START FRESH
        </GhostButton>
      </SideRow>
      <ActionStatus pending={action.pending} error={action.error} />
    </div>
  );
}

/**
 * The set START FRESH put aside (`snapshot.calibration.aside_count`): RESTORE
 * brings it back and drops the new points (ending any walk), KEEP NEW deletes
 * it. Each asks first when it would drop points. Neither moves the belt.
 */
export function PointsAside({ count, newPoints }: { count: number; newPoints: number }) {
  const action = useAction();
  const confirm = useTreadmillStore((s) => s.confirm);
  const restore = () => void action.run(() => dispatch({ type: "calibration_restore" }));
  const keepNew = () => void action.run(() => dispatch({ type: "calibration_keep_new" }));
  const askRestore = () =>
    newPoints === 0
      ? restore()
      : confirm({
          title: "Restore the old points",
          message: `RESTORE drops the ${plural(newPoints, "new point", "new points")}.`,
          confirmLabel: "Restore",
          tone: "danger",
          onConfirm: restore,
        });
  const askKeepNew = () =>
    confirm({
      title: "Delete the old points",
      message: `KEEP NEW deletes the ${plural(count, "old point", "old points")} for good.`,
      confirmLabel: "Delete",
      tone: "danger",
      onConfirm: keepNew,
    });
  return (
    <div className="hacker-panel space-y-2 rounded-lg border-neon-yellow/30 bg-white/[0.02] p-3">
      <div>
        <Label className="text-neon-yellow">POINTS_ASIDE</Label>
        <PlainLine text={PLAIN.POINTS_ASIDE} />
      </div>
      <div className="font-digital text-sm text-white">
        {count === 1 ? "1 old point is set aside." : `${count} old points are set aside.`}
      </div>
      <Hint>RESTORE brings the old points back. KEEP NEW deletes them.</Hint>
      {/* KEEP NEW deletes the old set, so it is the magenta one. RESTORE keeps everything it can. */}
      {/* As wide as its buttons while they fit one line; past that one under the other at the whole width. */}
      <WrapRow gap="0.5rem" className="ml-auto w-fit max-w-full">
        <NeonButton className="px-3 py-1.5" tone="magenta" disabled={action.pending} onClick={askKeepNew}>
          KEEP NEW
        </NeonButton>
        <NeonButton className="px-3 py-1.5" disabled={action.pending} onClick={askRestore}>
          RESTORE
        </NeonButton>
      </WrapRow>
      <ActionStatus pending={action.pending} error={action.error} align="end" />
    </div>
  );
}

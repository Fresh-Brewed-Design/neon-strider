import { dispatch } from "../../../ipc";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { useAppState } from "../../../state/useAppState";
import { PLAIN } from "../../../names";
import { GhostButton, Hint, NeonButton, PlainLine } from "../../ui";
import { cx } from "../../util";

/**
 * The first-connect offer: Rust sets `calibration.offer` while a connected
 * treadmill has no belt length and no points, until SKIP for that treadmill
 * (`calibration_offer_skip`, kept per treadmill). "Calibrate this treadmill"
 * only opens System, Calibration; nothing here moves the belt. `compact` (the Live page) drops
 * the plain lines and hints so the card takes no more height than the stats it stands in for.
 */
export function CalibrateOffer({
  onCalibrate,
  className,
  compact = false,
}: {
  onCalibrate: () => void;
  className?: string;
  compact?: boolean;
}) {
  const offer = useAppState((s) => s.calibration.offer) ?? false;
  const skip = useAction();
  if (!offer) return null;
  return (
    <div
      role="region"
      aria-label="Calibrate your treadmill"
      className={cx("hacker-panel space-y-2 rounded-lg border-neon-yellow/40 bg-neon-yellow/5 p-3", className)}
    >
      <div>
        <div className="font-digital text-xs font-bold uppercase tracking-[0.18em] text-neon-yellow">
          NEON STRIDER // GROUND_TRUTH
        </div>
        {!compact && <PlainLine text={PLAIN.GROUND_TRUTH} />}
      </div>
      <div className="font-digital text-sm text-white">The connected treadmill has no calibration yet.</div>
      {!compact && <Hint>GROUND_TRUTH times your belt at a few speeds, so distance matches what you walk.</Hint>}
      <div className="flex gap-2">
        <NeonButton className="flex-1 py-2" onClick={onCalibrate}>
          Calibrate your treadmill
        </NeonButton>
        <GhostButton
          disabled={skip.pending}
          onClick={() => void skip.run(() => dispatch({ type: "calibration_offer_skip" }))}
        >
          SKIP
        </GhostButton>
      </div>
      <ActionStatus pending={skip.pending} error={skip.error} />
      {!compact && <Hint>Calibration stays in System, DECK, Calibration.</Hint>}
    </div>
  );
}

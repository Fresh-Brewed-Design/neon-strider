import { dispatch } from "../../../ipc";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { PLAIN } from "../../../names";
import { Hint, NeonButton, PlainLine, SecondaryButton } from "../../ui";
import { ButtonRow, ROW_BUTTON } from "../../lineup";
import { cx } from "../../util";

import { hideOfferForNow, useCalibrateOfferShown } from "./offerNotNow";

/**
 * The first-connect offer: Rust sets `calibration.offer` while a connected treadmill has no belt
 * length and no points. An information card (cyan): GROUND_TRUTH with its plain line, one
 * sentence, then the actions underneath (rule 7): CALIBRATE opens System, Calibration; NOT NOW
 * hides the card until Neon Strider starts again; DON'T ASK AGAIN, outlined in grey like NOT NOW,
 * is `calibration_offer_skip`, kept per treadmill. Nothing here moves the belt. `compact` (the Live
 * page) drops the hint line.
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
  const shown = useCalibrateOfferShown();
  const skip = useAction();
  if (!shown) return null;
  return (
    <div
      role="region"
      aria-label="Calibrate your treadmill"
      className={cx("hacker-panel @container flex flex-col gap-2 rounded-lg border-l-4 border-neon-cyan/60 bg-neon-cyan/5 px-3 py-2", className)}
    >
      <div className="min-w-0">
        <div className="font-digital text-xs font-bold uppercase tracking-[0.18em] text-neon-cyan">GROUND_TRUTH</div>
        <PlainLine text={PLAIN.GROUND_TRUTH} />
      </div>
      <p className="font-mono text-xs text-white/85">Your treadmill has no calibration yet.</p>
      {!compact && <Hint>GROUND_TRUTH times your belt at a few speeds, so distance matches what you walk.</Hint>}
      {/* One line of buttons: they take its height and their names its first baseline, so a name
          that wraps at a large text size keeps the others on its first line. Where the three
          can't fit side by side (225 % text), they wrap, each on a line of its own. */}
      <ButtonRow lines={1} className="justify-end gap-x-2 @max-[20rem]:flex @max-[20rem]:flex-wrap @max-[20rem]:gap-2">
        <SecondaryButton
          className={ROW_BUTTON}
          disabled={skip.pending}
          title="Never offer calibration for your treadmill again. GROUND_TRUTH stays in System, DECK."
          onClick={() => void skip.run(() => dispatch({ type: "calibration_offer_skip" }))}
        >
          Don't ask again
        </SecondaryButton>
        <SecondaryButton className={ROW_BUTTON} title="Hide until Neon Strider starts again." onClick={hideOfferForNow}>
          Not now
        </SecondaryButton>
        <NeonButton className={cx(ROW_BUTTON, "px-3 py-1.5")} onClick={onCalibrate}>
          Calibrate
        </NeonButton>
      </ButtonRow>
      <ActionStatus pending={skip.pending} error={skip.error} className="justify-end text-right" />
    </div>
  );
}

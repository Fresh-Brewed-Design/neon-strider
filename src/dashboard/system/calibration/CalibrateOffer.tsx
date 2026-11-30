import { dispatch } from "../../../ipc";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { useAppState } from "../../../state/useAppState";
import { PLAIN } from "../../../names";
import { Hint, NeonButton, PlainLine } from "../../ui";
import { cx } from "../../util";

/**
 * The first-connect offer: Rust sets `calibration.offer` while a connected
 * treadmill has no belt length and no points, until SKIP for that treadmill
 * (`calibration_offer_skip`, kept per treadmill, so SKIP never asks again).
 * "Calibrate your treadmill" only opens System, Calibration; nothing here moves
 * the belt. `compact` (the Live page) drops the plain line and hints so the card
 * is one row: the sentence beside its two buttons.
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
      className={cx(
        "hacker-panel rounded-lg border-l-4 border-neon-yellow/60 bg-neon-yellow/5",
        compact ? "space-y-1 px-3 py-2" : "space-y-2 p-3",
        className,
      )}
    >
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="min-w-0 flex-1 basis-48">
          <div className="font-digital text-xs font-bold uppercase tracking-[0.18em] text-neon-yellow">
            NEON STRIDER // GROUND_TRUTH
          </div>
          {!compact && <PlainLine text={PLAIN.GROUND_TRUTH} />}
          <p className="font-mono text-xs text-white/85">Your treadmill has no calibration yet.</p>
        </div>
        {compact && <OfferButtons short onCalibrate={onCalibrate} skip={skip} />}
      </div>
      {!compact && (
        <>
          <Hint>GROUND_TRUTH times your belt at a few speeds, so distance matches what you walk.</Hint>
          <Hint>After SKIP, calibration is never offered again for your treadmill. GROUND_TRUTH stays in System, DECK.</Hint>
          <div className="flex justify-end">
            <OfferButtons onCalibrate={onCalibrate} skip={skip} />
          </div>
        </>
      )}
      <ActionStatus pending={skip.pending} error={skip.error} className="justify-end text-right" />
    </div>
  );
}

/** Calibrate (primary; `short` on the one-row card) and SKIP (secondary, with what it does under it). */
function OfferButtons({ onCalibrate, skip, short = false }: { onCalibrate: () => void; skip: ReturnType<typeof useAction>; short?: boolean }) {
  return (
    <div className="flex shrink-0 items-stretch gap-2">
      <NeonButton className="px-3 py-1.5" onClick={onCalibrate}>
        {short ? "Calibrate" : "Calibrate your treadmill"}
      </NeonButton>
      <button
        type="button"
        disabled={skip.pending}
        title="Never offer calibration for your treadmill again. GROUND_TRUTH stays in System, DECK."
        onClick={() => void skip.run(() => dispatch({ type: "calibration_offer_skip" }))}
        className="flex flex-col items-center justify-center rounded border border-white/20 px-2.5 py-0.5 font-digital text-xs font-bold uppercase leading-tight tracking-[0.15em] text-white/85 transition-colors hover:border-white/40 hover:bg-white/5 disabled:opacity-30"
      >
        SKIP <span className="font-mono text-[11px] font-normal normal-case tracking-normal opacity-80">never ask</span>
      </button>
    </div>
  );
}

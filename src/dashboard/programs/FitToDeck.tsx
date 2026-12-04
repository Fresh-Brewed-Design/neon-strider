import type { ButtonHTMLAttributes } from "react";
import type { FitToDeckOffer } from "../../ipc";
import { WRAP_ITEM } from "../lineup";
import { cx } from "../util";

/** FIT_TO_DECK's plain line, under the codename on its button. */
const FIT_TO_DECK_PLAIN = "fit your stride";

/**
 * FIT_TO_DECK's button, with the card's other actions: the programs' yellow, outlined, the
 * codename over its plain line (rule 1), both centred in it (a wrap row item). `useFitToDeck` wires it to the confirm and the save.
 */
export function FitToDeckButton({ className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      className={cx(
        WRAP_ITEM,
        // text-2xs: the smallest UI text there is (11 px at 100 %).
        "rounded border border-neon-yellow/60 bg-neon-yellow/[0.08] px-1.5 font-mono text-2xs font-bold uppercase leading-tight tracking-[0.06em] text-neon-yellow transition-colors enabled:hover:bg-neon-yellow/20 disabled:opacity-30",
        className,
      )}
      {...rest}
    >
      <span>FIT_TO_DECK</span> <span className="font-normal normal-case tracking-normal opacity-80">{FIT_TO_DECK_PLAIN}</span>
    </button>
  );
}

/** Rust's line for the offer ("1 program step is faster than STRIDE_FIT 4.5 km/h."), in the card's text. */
export function FitToDeckSummary({ offer }: { offer: FitToDeckOffer | null }) {
  if (!offer) return null;
  // "STRIDE_FIT 4.5 km/h." stays whole, so a narrow card never leaves its unit alone on a line.
  const summary = offer.summary.replace(/STRIDE_FIT (\S+) km\/h/g, "STRIDE_FIT $1 km/h");
  return <div className="text-pretty font-mono text-2xs text-neon-yellow/80">{summary}</div>;
}

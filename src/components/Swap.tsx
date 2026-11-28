import { Fragment, useState } from "react";

/**
 * Text that changes in place without moving anything beside it (#454).
 *
 * Every wording in `all` is laid out in the same grid cell and only `shown` is
 * visible, so the cell is the size of the biggest wording in every state, at
 * any text size and in any font. Digits sit in cells as wide as the font's
 * widest digit (see swap.css), so a number keeps its width as its digits
 * change. `keep` also holds the room of the longest text shown so far, for a
 * countdown or a line whose longest form is the one it starts with. The hidden
 * wordings are hidden from screen readers too.
 */
export function Swap({
  shown,
  all = [],
  keep = false,
  align = "center",
  className,
  tight = [],
  variantClass,
}: {
  shown: string;
  /** Every other wording the cell can show, from the same formatter or lookup as `shown`. */
  all?: readonly string[];
  /**
   * Also hold the longest text shown: since mount (`true`), or since the key
   * last changed (a step's index, so a new step starts from its own length).
   */
  keep?: boolean | string | number;
  /** Where a shorter wording sits in the cell. */
  align?: "start" | "center" | "end";
  className?: string;
  /** Wordings set a size smaller (never under 11px), so a longer one fits the cell the others make. */
  tight?: readonly string[];
  /** A class for each wording, where wordings take different styles (a label and a headline in one place). */
  variantClass?: (wording: string) => string | undefined;
}) {
  const [held, setHeld] = useState({ key: keep, longest: shown });
  if (keep !== false && keep !== held.key) setHeld({ key: keep, longest: shown });
  else if (keep !== false && shown.length > held.longest.length) setHeld({ key: keep, longest: shown });
  const words = [...all, shown, ...(keep !== false && held.key === keep ? [held.longest] : [])].filter((w, i, a) => a.indexOf(w) === i);
  const cls = ["swap", align !== "center" && `swap-${align}`, className].filter(Boolean).join(" ");
  return (
    <span className={cls}>
      {words.map((w) => (
        <span
          key={w}
          className={[variantClass?.(w), w === shown ? "is-shown" : "", tight.includes(w) ? "is-tight" : ""].filter(Boolean).join(" ") || undefined}
          aria-hidden={w === shown ? undefined : true}
        >
          {w === shown ? <Figures text={w} /> : <Figures text={w} ghost />}
        </span>
      ))}
    </span>
  );
}

const NUMBER = /(\d[\d.:,/]*\d|\d)/;

/**
 * Text with each digit in a cell sized by the font's widest digit, for fonts
 * with no tabular figures (Orbitron). A number never breaks across lines.
 * A `ghost` is a hidden wording: drawn by CSS from `data-text`, it takes its
 * room but adds no text to the page, so copying, find and tests see only the
 * wording shown.
 */
export function Figures({ text, ghost = false }: { text: string; ghost?: boolean }) {
  const plain = (t: string, key: number) => (ghost ? <span key={key} className="ghost" data-text={t} /> : <Fragment key={key}>{t}</Fragment>);
  if (!/\d/.test(text)) return plain(text, 0);
  return (
    <>
      {text.split(NUMBER).map((part, i) =>
        i % 2 === 0 ? (
          part && plain(part, i)
        ) : (
          <span key={i} className="figs">
            {Array.from(part).map((c, j) =>
              /\d/.test(c) ? (
                <span key={j} className="fig">
                  {ghost ? null : c}
                </span>
              ) : (
                plain(c, j)
              ),
            )}
          </span>
        ),
      )}
    </>
  );
}

/** One of two wordings in one cell, e.g. a button's "Copy" and "Copied": the cell keeps the room of the longer. */
export function Either({ on, yes, no, className }: { on: boolean; yes: string; no: string; className?: string }) {
  return <Swap shown={on ? yes : no} all={[no, yes]} className={className} />;
}

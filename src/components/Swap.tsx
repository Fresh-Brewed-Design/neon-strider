import { Fragment, useState } from "react";
import { SWAP_DECODE, useDecode } from "./decode";

/** What a change has to touch to decode: the wording with each run of digits as one mark, so a ticking count never does. */
const wordingOf = (text: string) => text.replace(/\d+/g, "#");

/**
 * Text that changes in place without moving anything beside it (#454).
 *
 * Every wording in `all` is laid out in the same grid cell and only `shown` is
 * visible, so the cell is the size of the biggest wording in every state, at
 * any text size and in any font. Digits sit in cells as wide as the font's
 * widest digit (see swap.css), so a number keeps its width as its digits
 * change. `keep` also holds the room of the longest text shown so far, for a
 * countdown whose longest form is its first tick. The hidden
 * wordings are hidden from screen readers too.
 *
 * `glitch` decodes the new wording from noise when the words change (#459),
 * for state words and labels that change now and then; a change of digits
 * alone never plays it, so a countdown in the text ticks plainly. The noise is
 * drawn over the real text and clipped to it, takes no clicks and is hidden
 * from screen readers, and the real text keeps its place, so the cell keeps
 * its size and a press works the moment the wording changes. Off under
 * reduced motion.
 */
export function Swap({
  shown,
  all = [],
  keep = false,
  align = "center",
  className,
  tight = [],
  variantClass,
  glitch = false,
}: {
  shown: string;
  /** Every other wording the cell can show, from the same formatter or lookup as `shown`. */
  all?: readonly string[];
  /** Also hold the longest text shown since mount, for a countdown whose longest form is its first tick. */
  keep?: boolean;
  /** Where a shorter wording sits in the cell. */
  align?: "start" | "center" | "end";
  className?: string;
  /** Wordings set a size smaller (never under 11px), so a longer one fits the cell the others make. */
  tight?: readonly string[];
  /** A class for each wording, where wordings take different styles (a label and a headline in one place). */
  variantClass?: (wording: string) => string | undefined;
  /** Decode the new wording when the words change (not for digits that tick). */
  glitch?: boolean;
}) {
  const [longest, setLongest] = useState(shown);
  const noise = useDecode(shown, glitch ? wordingOf(shown) : null, SWAP_DECODE);
  if (keep && shown.length > longest.length) setLongest(shown);
  const words = [...all, shown, ...(keep ? [longest] : [])].filter((w, i, a) => a.indexOf(w) === i);
  const cls = ["swap", align !== "center" && `swap-${align}`, className].filter(Boolean).join(" ");
  return (
    <span className={cls}>
      {words.map((w) => (
        <span
          key={w}
          className={[variantClass?.(w), w === shown ? "is-shown" : "", tight.includes(w) ? "is-tight" : ""].filter(Boolean).join(" ") || undefined}
          aria-hidden={w === shown ? undefined : true}
          data-testid={w === shown && noise ? "swap-decoding" : undefined}
        >
          {w !== shown ? <Figures text={w} ghost /> : noise ? <Decoding text={w} noise={noise} /> : <Figures text={w} />}
        </span>
      ))}
    </span>
  );
}

const NUMBER = /(\d[\d.:,/]*\d|\d)/;

/**
 * The shown wording while it decodes: the real text stays in place as it is,
 * see-through, so screen readers, copy and find get only the new wording, and
 * the frame's noise is laid over it from its start, hidden from screen
 * readers and clipped to its box. The noise is the text's settled letters
 * then glyphs no wider than the letters they stand for, digits for digits
 * (`decode.ts`), so the settled part lines up with the real letters.
 */
function Decoding({ text, noise }: { text: string; noise: string }) {
  return (
    <span className="decode-host">
      <span className="decode-real">
        <Figures text={text} />
      </span>
      <span className="decode-noise" aria-hidden="true">
        <Figures text={noise} />
      </span>
    </span>
  );
}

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
export function Either({ on, yes, no, className, glitch }: { on: boolean; yes: string; no: string; className?: string; glitch?: boolean }) {
  return <Swap shown={on ? yes : no} all={[no, yes]} className={className} glitch={glitch} />;
}

import type { ComponentProps, CSSProperties, HTMLAttributes, ReactNode } from "react";
import { cx } from "./util";

/**
 * The dashboard's rows of siblings (src/components/lineup.css): a `Lineup` is one grid, and each
 * child given `LINEUP_ITEM` spans its `lines` with `grid-template-rows: subgrid`, so a sibling's
 * first child sits on the row's first line, its second on the second, and a line that wraps in one
 * sibling grows for all of them. The caller places the siblings (columns, wrapping); the lineup
 * owns the lines. An item can't be a size container: put `@container` on a child or the parent.
 */
export const LINEUP_ITEM = "lineup-item";

export function Lineup({
  lines = 2,
  gap,
  lineGap,
  className,
  style,
  children,
  ...rest
}: HTMLAttributes<HTMLDivElement> & {
  /** How many lines each sibling spans. */
  lines?: number;
  /** The gap between rows of siblings when the row wraps, in CSS (`--lineup-gap`). */
  gap?: string;
  /** The gap between a sibling's own lines (`--line-gap`). */
  lineGap?: string;
  children: ReactNode;
}) {
  const vars = {
    "--lines": lines,
    ...(gap === undefined ? {} : { "--lineup-gap": gap }),
    ...(lineGap === undefined ? {} : { "--line-gap": lineGap }),
    ...style,
  } as CSSProperties;
  return (
    <div className={cx("lineup", className)} style={vars} {...rest}>
      {children}
    </div>
  );
}

/**
 * A row of buttons that each carry a name over a plain line (ENGAGE / DUMP, NEXT / PASS / END):
 * one grid row of auto-width columns (`even` for equal ones), each button a lineup item whose
 * name and plain line sit on the row's two lines.
 */
export function ButtonRow({ even = false, className, children, ...rest }: ComponentProps<typeof Lineup> & { even?: boolean }) {
  return (
    <Lineup className={cx("grid-flow-col", even ? "auto-cols-fr" : "auto-cols-auto", className)} {...rest}>
      {children}
    </Lineup>
  );
}

/**
 * The classes a button in a `ButtonRow` takes: a lineup item with its lines centred across it.
 * Its padding, not a set height, makes its size, so the lines are the row's own.
 */
export const ROW_BUTTON = cx(LINEUP_ITEM, "justify-items-center");

/**
 * A row of a list grid that takes the list's columns through subgrid (the nav rail's items, a
 * list's rows), so a column's contents start at one x down the list whatever each row holds.
 */
export const SUBGRID_ROW = "col-span-full grid grid-cols-subgrid";

/**
 * For a `ButtonRow` inside a card that is a size container (`@container`): under 24rem of card
 * width (a large Windows text size) the buttons take two columns and wrap into rows of their own,
 * each row with its own pair of lines, so no button runs past the card. 24rem: a card is about
 * 27rem wide at 200 % text and 46rem at 100 %, so four two-line buttons stay on one row until 200 %.
 */
export const BUTTONS_WRAP_NARROW = "@max-[24rem]:grid-flow-row @max-[24rem]:grid-cols-[repeat(2,auto)]";

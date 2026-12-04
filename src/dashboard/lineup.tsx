import { Children, type ComponentProps, type CSSProperties, type HTMLAttributes, type ReactNode } from "react";
import { cx } from "./util";

/**
 * The dashboard's wrappers for the shared layout primitives in src/components/lineup.css (read its
 * header for the rules every row keeps: structural layout, no measured breakpoints, rem not px,
 * labels centred in their buttons, flush edges once wrapped).
 *
 * - `Lineup` / `LINEUP_ITEM`: siblings sharing a row's lines through subgrid. `ButtonRow` is a
 *   lineup of buttons in one row that never wraps, for a pair that belongs together (ENGAGE and
 *   DUMP).
 * - `WrapRow` / `WRAP_ITEM`: a row of buttons that wraps by itself, in groups of two (4, then 2
 *   and 2, then 1 a row), every row filled edge to edge.
 * - `SideRow` / `SIDE_TEXT` / `SIDE_CONTROLS`: text with its controls beside it, wrapping under it
 *   at the full width once they don't fit.
 * - `SUBGRID_ROW`: a list row that takes the list's columns.
 */
export const LINEUP_ITEM = "lineup-item";

/**
 * One grid whose children given `LINEUP_ITEM` span its `lines` with `grid-template-rows: subgrid`:
 * a sibling's first child sits on the row's first line, its second on the second, and a line that
 * wraps in one sibling grows for all of them. The caller places the siblings (columns); the lineup
 * owns the lines. An item can't be a size container: put `@container` on a child or the parent.
 */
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
 * A row of buttons that each carry a name over a plain line, in one grid row that never wraps:
 * auto-width columns (`even` for equal ones), each button a lineup item whose name and plain line
 * sit on the row's two lines. For a pair that stays side by side at every size (ENGAGE / DUMP);
 * a row that may need to wrap is a `WrapRow`.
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
 * The class a button in a `WrapRow` takes: its lines (a name, or a name over its plain line)
 * centred across it and up and down, so a label stays centred however tall the row makes it. Its
 * padding, not a set height, makes its size.
 */
export const WRAP_ITEM = "wrap-item";

/** Splits a row's buttons into groups of two, the last alone when they are odd (lineup.css, 2). */
function pairUp<T>(items: readonly T[]): T[][] {
  const groups: T[][] = [];
  for (let i = 0; i < items.length; i += 2) groups.push(items.slice(i, i + 2));
  return groups;
}

/**
 * A row of buttons that wraps by itself (lineup.css, 2): its buttons, each given `WRAP_ITEM`, go
 * in groups of two, so four sit in one row while they fit, then two and two, then one a row, and
 * three go one row, then two over one. Every row is filled edge to edge, the buttons of a row one
 * height and, where their labels allow, one width. Children that render nothing (`false`, `null`)
 * are left out before the pairing. Keep the buttons of one row the same kind: all a name over a
 * plain line, or all one line.
 */
export function WrapRow({
  gap,
  rowGap,
  lineGap,
  className,
  style,
  children,
  ...rest
}: HTMLAttributes<HTMLDivElement> & {
  /** The gap between buttons and between rows, in CSS (`--wrap-gap`). */
  gap?: string;
  /** The gap between rows where it differs from `gap` (`--wrap-row-gap`). */
  rowGap?: string;
  /** The gap between a button's own lines (`--line-gap`). */
  lineGap?: string;
  children: ReactNode;
}) {
  const vars = {
    ...(gap === undefined ? {} : { "--wrap-gap": gap }),
    ...(rowGap === undefined ? {} : { "--wrap-row-gap": rowGap }),
    ...(lineGap === undefined ? {} : { "--line-gap": lineGap }),
    ...style,
  } as CSSProperties;
  return (
    <div className={cx("wrap-row", className)} style={vars} {...rest}>
      {pairUp(Children.toArray(children)).map((group, i) => (
        <div key={i} className="wrap-group">
          {group}
        </div>
      ))}
    </div>
  );
}

/**
 * A card's text with its controls beside it (lineup.css, 3): `SideRow` (or `SIDE_ROW`) on the row,
 * `SIDE_TEXT` on the text and `SIDE_CONTROLS` on the block of controls. While both fit on one row
 * the text takes the spare width and the controls keep their own; once the controls don't fit
 * beside `textMin` of text they wrap under it and take the row's full width, flush with the text
 * on the left and the card's edge on the right. `SIDE_CONTROLS` only sizes the block: give it its
 * own display (a column of rows, a `WrapRow`, a list).
 */
export const SIDE_ROW = "side-row";
export const SIDE_TEXT = "side-text";
export const SIDE_CONTROLS = "side-controls";

export function SideRow({
  textMin,
  gap,
  align,
  className,
  style,
  children,
  ...rest
}: HTMLAttributes<HTMLDivElement> & {
  /**
   * The narrowest the text gets beside the controls before they wrap under it
   * (`--side-text-min`, 12rem by default). A design minimum for the kind of text, with its reason
   * at the call site; never a label's measured width.
   */
  textMin?: string;
  /** The gap between the text and the controls, and between them once wrapped (`--side-gap`). */
  gap?: string;
  /** How the text and controls sit against each other on one row (`--side-align`, centre by default). */
  align?: "center" | "baseline" | "start";
  children: ReactNode;
}) {
  const vars = {
    ...(textMin === undefined ? {} : { "--side-text-min": textMin }),
    ...(gap === undefined ? {} : { "--side-gap": gap }),
    ...(align === undefined ? {} : { "--side-align": align }),
    ...style,
  } as CSSProperties;
  return (
    <div className={cx(SIDE_ROW, className)} style={vars} {...rest}>
      {children}
    </div>
  );
}

/**
 * A row of a list grid that takes the list's columns through subgrid (the nav rail's items, a
 * list's rows), so a column's contents start at one x down the list whatever each row holds.
 */
export const SUBGRID_ROW = "col-span-full grid grid-cols-subgrid";

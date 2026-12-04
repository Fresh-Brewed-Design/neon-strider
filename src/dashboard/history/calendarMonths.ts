/** Width of a 12 px monospace character, in px, to size a month name. */
const MONTH_CHAR_PX = 7.5;
/** The least gap kept between two month names, so neighbours never touch. */
const MONTH_GAP_PX = 4;

/**
 * The month names that fit: with a gap between them, and whole inside the row. Names are laid out
 * from their column rightwards, so the newest month (one week wide right after a month starts)
 * would run past the last column's edge and be cut off; its name is left out instead.
 * `colPx` is the width of one week's column and `columns` is how many the row has.
 */
export function fittingMonths<T extends { name: string; col: number }>(months: T[], colPx: number, columns: number): T[] {
  if (colPx <= 0) return months;
  const rowEnd = columns * colPx;
  let freeFrom = -Infinity;
  return months.filter((m) => {
    const from = m.col * colPx;
    const to = from + m.name.length * MONTH_CHAR_PX;
    if (from < freeFrom || to > rowEnd) return false;
    freeFrom = to + MONTH_GAP_PX;
    return true;
  });
}

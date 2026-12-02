import { memo, useId } from "react";

// Lit segments a to g, clockwise from the top, then the middle bar.
const SEGMENTS: Record<string, boolean[]> = {
  "0": [true, true, true, true, true, true, false],
  "1": [false, true, true, false, false, false, false],
  "2": [true, true, false, true, true, false, true],
  "3": [true, true, true, true, false, false, true],
  "4": [false, true, true, false, false, true, true],
  "5": [true, false, true, true, false, true, true],
  "6": [true, false, true, true, true, true, true],
  "7": [true, true, true, false, false, false, false],
  "8": [true, true, true, true, true, true, true],
  "9": [true, true, true, true, false, true, true],
  "-": [false, false, false, false, false, false, true],
};
const BLANK = [false, false, false, false, false, false, false];

// A digit's segments, drawn in a 50 x 90 cell.
const PATHS = [
  "M10 5 L40 5 L45 10 L40 15 L10 15 L5 10 Z",
  "M42 10 L47 15 L47 38 L42 43 L37 38 L37 15 Z",
  "M42 45 L47 50 L47 73 L42 78 L37 73 L37 50 Z",
  "M10 73 L40 73 L45 78 L40 83 L10 83 L5 78 Z",
  "M8 45 L13 50 L13 73 L8 78 L3 73 L3 50 Z",
  "M8 10 L13 15 L13 38 L8 43 L3 38 L3 15 Z",
  "M10 39 L40 39 L45 44 L40 49 L10 49 L5 44 Z",
];

// The drawing's own units (one digit cell is 50 x 90): the gap between cells, and the decimal
// point's dot, its centre just above the foot of the middle bar.
const DIGIT_W = 50;
const HEIGHT = 90;
const GAP = 18;
const DOT_R = 7;
const DOT_Y = 47;

const INACTIVE = "rgba(255, 255, 255, 0.02)";

/**
 * A number drawn as seven-segment digits, right-aligned to `length` characters (the longest form's,
 * point included). One drawing: give it a height (its row's) and its width follows the digits; in a
 * box narrower than that it scales down whole, its foot on the box's foot, so a reading with more
 * digits needs no size of its own.
 */
export const SegmentedDisplay = memo(function SegmentedDisplay({
  value,
  length = 0,
  color = "#00f3ff",
  className = "",
  precision = 1,
}: {
  value: number;
  length?: number;
  color?: string;
  className?: string;
  precision?: number;
}) {
  const glow = useId();
  const chars = value.toFixed(precision).padStart(length, " ").split("");
  let x = 0;
  const cells = chars.map((char, i) => {
    const at = i === 0 ? 0 : x + GAP;
    if (char === ".") {
      x = at + 2 * DOT_R;
      return <circle key={i} cx={at + DOT_R} cy={DOT_Y} r={DOT_R} fill={color} filter={`url(#${glow})`} />;
    }
    x = at + DIGIT_W;
    const segments = SEGMENTS[char] ?? BLANK;
    return (
      <g key={i} transform={`translate(${at} 0)`} filter={segments.some(Boolean) ? `url(#${glow})` : undefined}>
        {PATHS.map((d, j) => (
          <path key={j} d={d} fill={segments[j] ? color : INACTIVE} />
        ))}
      </g>
    );
  });
  return (
    <svg viewBox={`0 0 ${x} ${HEIGHT}`} preserveAspectRatio="xMidYMax meet" className={`overflow-visible ${className}`} aria-hidden>
      <defs>
        {/* The digits' glow, in the drawing's units: about the 4 px the readings glow at 2.5rem. */}
        <filter id={glow} x="-50%" y="-50%" width="200%" height="200%">
          <feDropShadow dx="0" dy="0" stdDeviation="4.5" floodColor={color} />
        </filter>
      </defs>
      {cells}
    </svg>
  );
});

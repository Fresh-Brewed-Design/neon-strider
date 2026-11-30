// History's program filter over the session list.

import { cx } from "../util";

/**
 * Narrows the session list to one program, picked from the names the walks saved. A compact
 * select, so any number of programs keeps it one row high.
 */
export function ProgramFilter({
  names,
  value,
  onChange,
}: {
  names: readonly string[];
  /** The chosen program, or null for every walk. */
  value: string | null;
  onChange: (next: string | null) => void;
}) {
  return (
    <select
      aria-label="Show walks of one program"
      title={value ?? "Show walks of one program"}
      value={value ?? ""}
      onChange={(e) => onChange(e.target.value === "" ? null : e.target.value)}
      className={cx(
        // 12rem: a 40-character name is cut short in the closed select, so the Sessions line
        // keeps its label and the day filter's clear button beside it at 760 px. 1.625rem: the
        // height of that bordered button, so the two controls line up.
        "h-[1.625rem] min-w-0 max-w-[12rem] truncate rounded border px-1.5 font-mono text-xs [color-scheme:dark] focus:outline-none focus-visible:border-neon-cyan",
        value === null
          ? "border-white/15 bg-black/40 text-white/80"
          : "border-neon-yellow/60 bg-neon-yellow/10 text-neon-yellow",
      )}
    >
      <option value="" className="bg-neutral-900 text-white">
        All walks
      </option>
      {names.map((name) => (
        <option key={name} value={name} className="bg-neutral-900 text-white">
          {name}
        </option>
      ))}
    </select>
  );
}

// History's program filter over the session list.

import type { ProgramPick } from "../../services/programRuns";
import { cx } from "../util";

/**
 * Narrows the session list to one program, picked by id from the programs the walks ran. A compact
 * select, so any number of programs keeps it one row high.
 */
export function ProgramFilter({
  picks,
  value,
  onChange,
}: {
  /** The programs to offer: each one's key (its id) and its name now. */
  picks: readonly ProgramPick[];
  /** The chosen program's key, or null for every walk. */
  value: string | null;
  onChange: (next: string | null) => void;
}) {
  return (
    <select
      aria-label="Show walks of one program"
      title={picks.find((p) => p.key === value)?.label ?? "Show walks of one program"}
      value={value ?? ""}
      onChange={(e) => onChange(e.target.value === "" ? null : e.target.value)}
      className={cx(
        // As wide as its longest name up to 12rem (a 40-character name is cut short in the closed
        // select, so the Sessions line keeps its label beside it), narrowing with its line; its
        // padding makes it the clear button's height.
        "min-w-0 max-w-48 rounded border px-1.5 py-1 font-mono text-xs [color-scheme:dark] focus:outline-none focus-visible:border-neon-cyan",
        value === null
          ? "border-white/15 bg-black/40 text-white/80"
          : "border-neon-yellow/60 bg-neon-yellow/10 text-neon-yellow",
      )}
    >
      <option value="" className="bg-neutral-900 text-white">
        All walks
      </option>
      {picks.map((p) => (
        <option key={p.key} value={p.key} className="bg-neutral-900 text-white">
          {p.label}
        </option>
      ))}
    </select>
  );
}

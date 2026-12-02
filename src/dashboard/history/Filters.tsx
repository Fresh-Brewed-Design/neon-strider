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
        // As wide as its longest name, narrowing with its line; the line stretches it to the
        // clear button's height.
        "min-w-0 max-w-full rounded border px-1.5 font-mono text-xs [color-scheme:dark] focus:outline-none focus-visible:border-neon-cyan",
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

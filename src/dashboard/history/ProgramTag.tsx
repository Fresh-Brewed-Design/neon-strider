import { cx } from "../util";

/**
 * A program's name as saved, in the programs' yellow, outlined like the LAST_RUN tag. A name
 * longer than its line wraps inside the tag.
 */
export function ProgramTag({ name, className }: { name: string; className?: string }) {
  return (
    <span
      title={name}
      className={cx(
        "inline-block min-w-0 max-w-full break-words rounded border border-neon-yellow/60 px-1",
        "font-mono text-2xs font-bold leading-tight text-neon-yellow",
        className,
      )}
    >
      {name}
    </span>
  );
}

import { cx } from "../util";

/**
 * A program's name as saved, in the programs' yellow, outlined like the LAST_RUN tag.
 * A long name ends in an ellipsis, with the whole name in its tooltip.
 */
export function ProgramTag({ name, className }: { name: string; className?: string }) {
  return (
    <span
      title={name}
      className={cx(
        // 12rem: a 40-character name (the longest a program may have) is cut to about half
        // a History row at 760 px, so the walk's stats keep their room.
        "inline-block min-w-0 max-w-[min(12rem,100%)] truncate rounded border border-neon-yellow/60 px-1",
        "font-mono text-[11px] font-bold leading-tight text-neon-yellow",
        className,
      )}
    >
      {name}
    </span>
  );
}

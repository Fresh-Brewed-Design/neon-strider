// The dashboard's shared building blocks: page frame, panel, label, buttons and the option picker.

import { Fragment, useRef, type ButtonHTMLAttributes, type HTMLAttributes, type KeyboardEvent, type ReactNode, type Ref } from "react";
import { Swap } from "../components/Swap";
import { cx, type Tone } from "./util";

/**
 * A NeonButton's colours: an outline at 60 % over a 5 % fill in the tone's colour, or `go`, filled
 * yellow with dark words and the digits' glow, for the press a program waits for (GO on the Live
 * page's main button, as on the HUD). Yellow is the programs' colour: HOLD and GO take it.
 */
export type ButtonTone = Tone | "go";

const DIM_HOVER = "disabled:hover:bg-transparent";
const TONE_BUTTON: Record<ButtonTone, string> = {
  cyan: cx("border-neon-cyan/60 text-neon-cyan bg-neon-cyan/5 hover:bg-neon-cyan/15", DIM_HOVER),
  magenta: cx("border-neon-magenta/60 text-neon-magenta bg-neon-magenta/5 hover:bg-neon-magenta/15", DIM_HOVER),
  yellow: cx("border-neon-yellow/60 text-neon-yellow bg-neon-yellow/5 hover:bg-neon-yellow/15", DIM_HOVER),
  green: cx("border-emerald-400/60 text-emerald-400 bg-emerald-400/5 hover:bg-emerald-400/15", DIM_HOVER),
  // The glow is a drawn effect, in px like the HUD's: 14px at rest, 20px on hover.
  go: "border-neon-yellow bg-neon-yellow text-black shadow-[0_0_14px_rgba(255,243,0,0.6)] hover:shadow-[0_0_20px_rgba(255,243,0,0.9)]",
};

/** Page frame: a small themed codename over a plain title, then content. */
export function Page({
  codename,
  title,
  actions,
  fitHeader = false,
  stickyFoot = false,
  children,
}: {
  codename: string;
  title: string;
  actions?: ReactNode;
  /** In a short window (index.css, `.dash-page-fit`) the codename and title are hidden but still read out; the actions stay. */
  fitHeader?: boolean;
  /**
   * The page holds something stuck to the bottom of the scrolling area (the program editor's
   * Save bar): the space after the content goes inside it rather than on the scroller, whose
   * padding would hold a sticky bar that far above the bottom edge.
   */
  stickyFoot?: boolean;
  children: ReactNode;
}) {
  return (
    <section className="dash-page flex h-full min-h-0 flex-col">
      {/* The actions wrap under the title when both don't fit (a large Windows text size). */}
      <header
        className={cx("flex shrink-0 flex-wrap items-end justify-between gap-3 px-5 pb-2 pt-3", fitHeader && "dash-page-fit")}
        data-tauri-drag-region
      >
        <div className="dash-page-heading" data-tauri-drag-region>
          <div className="font-mono text-xs tracking-[0.25em] text-white/60" data-tauri-drag-region>
            {codename}
          </div>
          <h1 className="font-digital text-lg font-bold tracking-[0.12em] text-white" data-tauri-drag-region>
            {title}
          </h1>
        </div>
        {actions && <div className="flex min-w-0 flex-wrap items-center gap-2">{actions}</div>}
      </header>
      <div className={cx("dash-page-body min-h-0 flex-1 overflow-y-auto px-5", !stickyFoot && "pb-5")}>
        {stickyFoot ? <div className="pb-5">{children}</div> : children}
      </div>
    </section>
  );
}

export function Panel({ className, children }: { className?: string; children: ReactNode }) {
  return <div className={cx("hacker-panel rounded-lg border-white/10", className)}>{children}</div>;
}

/**
 * A small upper-case grey label. `tight` spaces its letters 0.12em in place of 0.2em, for a label
 * that leads a line of values (NOW, DONE, PROGRAM RUNNING), as the HUD's do.
 */
export function Label({ children, className, tight = false }: { children: ReactNode; className?: string; tight?: boolean }) {
  return (
    <span className={cx("font-mono text-xs font-bold uppercase text-white/60", tight ? "tracking-[0.12em]" : "tracking-[0.2em]", className)}>
      {children}
    </span>
  );
}

/** A codename that may break after its underscores when its row is narrow (a large Windows text size). */
export function Codename({ text }: { text: string }) {
  const parts = text.split("_");
  return parts.map((part, i) => (
    <Fragment key={i}>
      {part}
      {i < parts.length - 1 && (
        <>
          _<wbr />
        </>
      )}
    </Fragment>
  ));
}

/** Splits a line at its separators: " · " or " // ", with a plain or no-break space either side. */
const SEPARATOR = { "·": /\s·\s/, "//": /\s\/\/\s/ } as const;

/**
 * A monospace line of parts joined by " · " (or " // "), such as a program's step line. Each part
 * stays whole while it fits a line, and where the line wraps the separator that would start the
 * new line is not seen, so no line starts or ends with a lone separator. A part longer than a whole
 * line wraps inside itself rather than running out of the box. The separator is three (or four)
 * characters wide, so this is for monospace text with no letter spacing.
 */
export function Joined({
  text,
  sep = "·",
  className,
  hold = null,
}: {
  text: string;
  sep?: keyof typeof SEPARATOR;
  className?: string;
  /** The text at its longest, split the same way: each part keeps the room of its longest form, so the parts after it stay put (#454). */
  hold?: string | null;
}) {
  const parts = text.split(SEPARATOR[sep]);
  const held = hold ? hold.split(SEPARATOR[sep]) : [];
  const width = `${sep.length + 2}ch`;
  return (
    // The parts wrap with a separator's width between them, and each part's separator hangs in that
    // gap, out of the part's own box. The one before a part that opens a line hangs past the line's
    // start, outside the box, which clips across only (a part never runs out of it: it wraps).
    <span data-joined className={cx("block overflow-x-clip", className)}>
      <span className="flex flex-wrap" style={{ columnGap: width }}>
        {parts.map((part, i) => (
          <span key={i} className="relative min-w-0 [overflow-wrap:anywhere]">
            {i > 0 && (
              <span data-joined-sep className="absolute right-full whitespace-pre">
                {` ${sep} `}
              </span>
            )}
            {held[i] !== undefined && /\d/.test(part) ? <Swap shown={part} all={[held[i]]} align="start" /> : part}
          </span>
        ))}
      </span>
    </span>
  );
}

/** A codename's plain meaning: the small grey line under it (`PLAIN` in src/names.ts). */
export function PlainLine({ text, className }: { text: ReactNode; className?: string }) {
  return <span className={cx("block font-mono text-2xs font-normal normal-case leading-tight tracking-normal text-white/60", className)}>{text}</span>;
}

/** Small grey explanation under or beside a control. */
export function Hint({ className, ...rest }: HTMLAttributes<HTMLParagraphElement>) {
  return <p className={cx("font-mono text-xs leading-relaxed text-white/60", className)} {...rest} />;
}

/** A link inside a line of text that opens another page or section. */
export function TextLink({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="font-bold text-neon-cyan underline decoration-neon-cyan/50 underline-offset-2 hover:decoration-neon-cyan"
    >
      {children}
    </button>
  );
}

export function NeonButton({
  tone = "cyan",
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { tone?: ButtonTone; ref?: Ref<HTMLButtonElement> }) {
  return (
    <button
      type="button"
      className={cx(
        "rounded border font-digital text-xs font-bold uppercase tracking-[0.18em] transition-colors",
        "disabled:cursor-default disabled:opacity-30",
        TONE_BUTTON[tone],
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

/**
 * A card's secondary action beside a NeonButton: the same display face and size, outlined in
 * grey (style rules 5 and 18), so NOT NOW and DON'T ASK AGAIN look the same everywhere.
 */
export function SecondaryButton({ className, children, ...rest }: ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      className={cx(
        "rounded border border-white/20 px-3 py-1.5 font-digital text-xs font-bold uppercase tracking-[0.15em] text-white/85",
        "transition-colors hover:border-white/40 hover:bg-white/5 disabled:cursor-default disabled:opacity-30",
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

/**
 * Small borderless control for secondary actions. `icon`: an icon alone, centred in a box at least
 * 1.5rem square (a comfortable press). `danger`: magenta, for an action that can't be undone
 * (a walk's delete). `active`: cyan, for an action whose state is on (a walk saved for Strava).
 * `narrow`: 0.25rem each side in place of 0.5rem, for an icon alone on a line of text in a
 * crowded row (the HUD page's move and remove buttons), the icon centred on the text's letters.
 */
export function GhostButton({
  icon = false,
  danger = false,
  active = false,
  narrow = false,
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { icon?: boolean; danger?: boolean; active?: boolean; narrow?: boolean }) {
  return (
    <button
      type="button"
      className={cx(
        "rounded py-1 font-mono text-xs font-bold uppercase tracking-[0.15em] transition-colors disabled:opacity-30",
        narrow ? "px-1" : "px-2",
        danger
          ? "text-neon-magenta/80 hover:bg-neon-magenta/15 hover:text-neon-magenta"
          : active
            ? "text-neon-cyan hover:bg-white/5"
            : "text-white/60 hover:bg-white/5 hover:text-white",
        icon && "flex min-h-6 min-w-6 items-center justify-center",
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

/** Shown on pages that need live data before the first snapshot arrives. */
export function Waiting() {
  return <div className="p-6 font-mono text-xs uppercase tracking-[0.2em] text-white/60">Waiting for core link…</div>;
}

export type PickerOption<T extends string> = { value: T; label: ReactNode };

/**
 * Pick one of a few options: a WAI-ARIA radio group. Tab lands on the chosen
 * option (or the first when none is), the arrow keys move to the next or
 * previous one and choose it, and Home and End jump to the ends. Each caller
 * keeps its own look through `className` and `optionClassName`.
 *
 * With `activation="manual"` the keys only move focus, and Space, Enter or a
 * click chooses: for options whose choice does something visible at once,
 * such as moving the HUD to another display.
 *
 * `disabled` marks the options aria-disabled and ignores presses instead of
 * disabling the buttons, so focus stays put while a choice is being saved.
 */
export function OptionPicker<T extends string>({
  label,
  options,
  value,
  onChange,
  disabled = false,
  activation = "auto",
  className,
  optionClassName,
}: {
  /** The group's accessible name. */
  label: string;
  options: readonly PickerOption<T>[];
  /** The chosen option, or null when none is. */
  value: T | null;
  onChange: (next: T) => void;
  disabled?: boolean;
  /** "auto": moving with the keys chooses. "manual": only Space, Enter or a click does. */
  activation?: "auto" | "manual";
  className?: string;
  optionClassName: (active: boolean) => string;
}) {
  const buttons = useRef<(HTMLButtonElement | null)[]>([]);
  const chosen = options.findIndex((o) => o.value === value);
  const tabStop = chosen >= 0 ? chosen : 0;

  // A click on the chosen option still reports it (the HUD display picker
  // uses that to forget a display that is gone); the keys only report a move.
  const pick = (i: number) => {
    if (!disabled) onChange(options[i].value);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLButtonElement>, i: number) => {
    const last = options.length - 1;
    let next: number;
    switch (e.key) {
      case "ArrowDown":
      case "ArrowRight":
        next = i === last ? 0 : i + 1;
        break;
      case "ArrowUp":
      case "ArrowLeft":
        next = i === 0 ? last : i - 1;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = last;
        break;
      case " ":
      case "Enter":
        if (activation === "auto") return;
        e.preventDefault();
        pick(i);
        return;
      default:
        return;
    }
    e.preventDefault();
    buttons.current[next]?.focus();
    if (activation === "auto" && next !== i) pick(next);
  };

  return (
    <div role="radiogroup" aria-label={label} aria-disabled={disabled || undefined} className={className}>
      {options.map((o, i) => {
        const active = i === chosen;
        return (
          <button
            key={o.value}
            ref={(el) => {
              buttons.current[i] = el;
            }}
            type="button"
            role="radio"
            aria-checked={active}
            aria-disabled={disabled || undefined}
            tabIndex={i === tabStop ? 0 : -1}
            onClick={() => pick(i)}
            onKeyDown={(e) => onKeyDown(e, i)}
            className={optionClassName(active)}
          >
            {o.label}
          </button>
        );
      })}
    </div>
  );
}

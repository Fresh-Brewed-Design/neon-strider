// Form controls for the System page sections.

import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { GhostButton, Hint, Label, OptionPicker, Panel, PlainLine } from "../ui";
import { LINEUP_ITEM } from "../lineup";
import { cx, type Tone } from "../util";
import { splitCodename } from "./splitCodename";

const ACCENT: Record<Tone, string> = {
  cyan: "accent-neon-cyan",
  magenta: "accent-neon-magenta",
  yellow: "accent-neon-yellow",
  green: "accent-emerald-400",
};

export const INPUT_CLASS =
  "rounded border border-white/15 bg-black/40 px-2.5 py-1.5 font-mono text-xs text-white outline-none focus:border-neon-cyan";

/** A titled block on the System page. `id` is where links from elsewhere scroll to (`systemTabs.ts`). */
export function Section({
  id,
  title,
  description,
  status,
  statusText,
  children,
}: {
  id: string;
  title: string;
  description?: string;
  /** A status pill shown at the end of the title row, its words on the title's baseline. */
  status?: ReactNode;
  /** A plain-text status at the end of the title row (Updates' BUILD), on the title's baseline. */
  statusText?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className="scroll-mt-3">
      <Panel className="p-4">
        {/* The title and its status share the title's baseline; a pill's border grows the line around its words. */}
        <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
          <h2 id={`${id}-title`} tabIndex={-1} className="font-digital text-sm font-bold uppercase tracking-[0.18em] text-white outline-none focus-visible:text-neon-cyan">
            {title}
          </h2>
          {status ?? statusText}
        </div>
        {description && <p className="mt-1 font-mono text-xs leading-relaxed text-white/60">{description}</p>}
        <div className="mt-4 flex flex-col gap-4">{children}</div>
      </Panel>
    </section>
  );
}

/**
 * A codename header with a trailing action (DECK_PROFILE's Forget all, GROUND_TRUTH's LOCKED ON
 * TOP, START FRESH beside its two lines): one grid whose first column holds the header's lines, a
 * row each, and whose second holds the action on the first line, baseline to baseline. Give every
 * line after the first `col-start-1` and the action `HEADER_ACTION`.
 */
// The first column never narrows past its longest word, so at a large text size the action's words
// wrap instead of running into the codename.
export const HEADER_GRID = "grid grid-cols-[minmax(min-content,1fr)_auto] items-baseline gap-x-3";

/**
 * The trailing action's place: the first line, second column, its words on the line's baseline. A
 * button's padding makes that line as tall as the button, and the lines under it start below it.
 */
export const HEADER_ACTION = "col-start-2 row-start-1";

/** A setting's title: the codename line, any tag after it, and its plain line under it. */
export function CodenameLabel({
  label,
  tag,
  className,
  lineClassName,
}: {
  label: string;
  tag?: ReactNode;
  className?: string;
  /** Classes for each of its lines: their place in a grid the label's box joins (`contents`). */
  lineClassName?: string;
}) {
  const { code, plain } = splitCodename(label);
  return (
    <div className={className}>
      <div className={cx("font-mono text-xs font-bold uppercase tracking-[0.12em] text-white/85", lineClassName)}>
        {code}
        {tag && <span className="ml-2 text-2xs tracking-[0.15em] text-neon-cyan">{tag}</span>}
      </div>
      {plain && <PlainLine text={plain} className={cx("mt-0.5", lineClassName)} />}
    </div>
  );
}

/**
 * A secondary action, outlined in grey, or a destructive one, outlined in
 * magenta (style rule 5: no text-only actions).
 */
export function OutlineButton({
  danger = false,
  className,
  ...rest
}: Parameters<typeof GhostButton>[0] & { danger?: boolean }) {
  return (
    <GhostButton
      className={cx(
        "border",
        danger
          ? "border-neon-magenta/60 text-neon-magenta hover:bg-neon-magenta/10 hover:text-neon-magenta"
          : "border-white/20",
        className,
      )}
      {...rest}
    />
  );
}

/**
 * A collapsed "More" under a switch: the facts past its one sentence. A
 * single fact shows as it is: an expander that hides one line saves nothing.
 */
export function More({ lines, label, className }: { lines: string[]; label: string; className?: string }) {
  const [open, setOpen] = useState(false);
  const panel = useId();
  if (lines.length === 1) {
    return (
      <div className={cx("mt-1", className)}>
        <Hint>{lines[0]}</Hint>
      </div>
    );
  }
  return (
    <div className={cx("mt-1", className)}>
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? panel : undefined}
        aria-label={`More about ${label}`}
        onClick={() => setOpen((v) => !v)}
        className="flex items-center gap-1 font-mono text-2xs font-bold uppercase tracking-[0.15em] text-white/60 transition-colors hover:text-neon-cyan"
      >
        {open ? <ChevronDown size={12} aria-hidden /> : <ChevronRight size={12} aria-hidden />}
        More
      </button>
      {open && (
        <div id={panel} className="mt-1 flex flex-col gap-1">
          {lines.map((line) => (
            <Hint key={line}>{line}</Hint>
          ))}
        </div>
      )}
    </div>
  );
}

/** A toggle's label lines: the first column, and narrow enough to wrap beside the switch. */
const LABEL_COLUMN = "col-start-1 min-w-0";

/** An on/off switch. Every switch turns on cyan (the colour for on), whatever its section's colour. */
export function Toggle({
  label,
  description,
  hint,
  tag,
  checked,
  paused = false,
  onChange,
}: {
  label: string;
  /** On, but not working right now (auto-sync paused by Strava): the switch dims and keeps its place. */
  paused?: boolean;
  /** A short status word after the label (COUNTING). */
  tag?: ReactNode;
  /** One short sentence under the label. */
  description?: string;
  /** Further facts, one line per item, behind a "More" expander that starts collapsed. */
  hint?: string | string[];
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  const more = [hint ?? []].flat();
  return (
    // One grid: the label's lines (codename, plain line, description, More) down the first column,
    // each a row of its own, and the switch on the codename's line. Opening More adds rows below,
    // so the switch never moves.
    <div data-testid="toggle" className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-4">
      <CodenameLabel label={label} tag={tag} className="contents" lineClassName={LABEL_COLUMN} />
      {description && <Hint className={LABEL_COLUMN}>{description}</Hint>}
      {more.length > 0 && <More lines={more} label={label} className={LABEL_COLUMN} />}
      {/* The switch's place: one line of the codename's text-xs face tall (its 1rem line height),
          the switch centred on it. The switch is taller than the line and spills over it evenly,
          so the codename's line keeps its own height and the plain line sits right under it. */}
      <span style={{ gridColumn: 2, gridRow: 1 }} className="flex h-4 items-center">
        <button
          type="button"
          role="switch"
          aria-checked={checked}
          aria-label={label}
          onClick={() => onChange(!checked)}
          className={cx(
            "relative h-5 w-10 shrink-0 rounded-full transition-colors",
            checked ? (paused ? "bg-neon-cyan/20 ring-1 ring-inset ring-neon-cyan/60" : "bg-neon-cyan") : "bg-white/15",
          )}
        >
          <span
            className={cx(
              "absolute top-0.5 h-4 w-4 rounded-full transition-all",
              // On, the knob sits as far in from the right (0.125rem) as it does from the left off.
              checked ? cx("left-5.5", paused ? "bg-neon-cyan/60" : "bg-black") : "left-0.5 bg-white/70",
            )}
          />
        </button>
      </span>
    </div>
  );
}

const CHOICE_ON = "border-neon-cyan bg-neon-cyan/15 text-neon-cyan";
const CHOICE_OFF = "border-white/15 bg-black/40 text-white/60 hover:border-neon-cyan/50";

/** A row of radio buttons for picking one of a few named options. The chosen one is cyan (selected). */
export function ChoiceGroup<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  /** The group's accessible name. */
  label: string;
  options: readonly { value: T; label: ReactNode }[];
  value: T;
  onChange: (next: T) => void;
}) {
  return (
    <OptionPicker
      label={label}
      options={options}
      value={value}
      onChange={onChange}
      // A wrap row of the options (lineup.css, 2), as wide as they are while they fit one line;
      // past that every row of options fills the whole width.
      className="wrap-row w-fit max-w-full [--wrap-gap:0.5rem]"
      optionClassName={(active) =>
        cx(
          "rounded border px-3 py-1.5 font-mono text-2xs font-bold uppercase tracking-[0.12em] transition-colors",
          active ? CHOICE_ON : CHOICE_OFF,
        )
      }
    />
  );
}

/**
 * Slider that applies shortly after the user stops moving it, so dragging does
 * not push a config update to Rust for every step.
 */
export function SliderField({
  label,
  hint,
  value,
  min,
  max,
  step,
  format,
  tone = "cyan",
  onCommit,
}: {
  label: string;
  hint?: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
  tone?: Tone;
  onCommit: (v: number) => void;
}) {
  const [draft, setDraft] = useState<number | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const pending = useRef<number | null>(null);
  const commit = useRef(onCommit);
  useEffect(() => {
    commit.current = onCommit;
  });

  const flush = () => {
    clearTimeout(timer.current);
    if (pending.current !== null) {
      const v = pending.current;
      pending.current = null;
      commit.current(v);
    }
    setDraft(null);
  };

  useEffect(
    () => () => {
      clearTimeout(timer.current);
      if (pending.current !== null) commit.current(pending.current);
    },
    [],
  );

  const shown = draft ?? value;
  return (
    <div>
      <div className="mb-1 flex items-baseline justify-between gap-3">
        <Label>{label}</Label>
        <span className="font-digital text-sm text-white">{format(shown)}</span>
      </div>
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        step={step}
        value={shown}
        onChange={(e) => {
          const v = Number(e.target.value);
          setDraft(v);
          pending.current = v;
          clearTimeout(timer.current);
          timer.current = setTimeout(flush, 250); // one snapshot tick: a drag sends a few values, not one per pixel
        }}
        onPointerUp={flush}
        onKeyUp={flush}
        className={cx("h-2 w-full cursor-pointer", ACCENT[tone])}
      />
      {hint && <Hint className="mt-1">{hint}</Hint>}
    </div>
  );
}

/** Number input that applies on blur or Enter, clamped to its range. Bad text reverts. */
export function NumberField({
  label,
  hint,
  value,
  min,
  max,
  step = 1,
  unit,
  snap,
  blank = false,
  placeholder,
  decimals,
  onCommit,
}: {
  label: string;
  hint?: string | string[];
  value: number;
  /** Shows the value with this many decimals (a speed shows one: "12.0"). */
  decimals?: number;
  /** Not set yet: the field shows empty, with `placeholder`, and any value typed is saved. */
  blank?: boolean;
  placeholder?: string;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  /** Moves a committed value to an allowed one (a speed the deck runs); the field then shows it. */
  snap?: (v: number) => number;
  /** May return the command's promise: a rejection shows under the field. */
  onCommit: (v: number) => Promise<unknown> | void;
}) {
  const [text, setText] = useState<string | null>(null);
  const action = useAction();
  const inputId = useId();
  const unitSuffix = unit ? ` ${unit}` : "";
  const show = (v: number) => (decimals === undefined ? String(v) : v.toFixed(decimals));

  const apply = () => {
    if (text === null) return;
    const n = Number(text);
    setText(null);
    if (text.trim() === "" || !Number.isFinite(n)) return;
    const clamped = Math.min(max, Math.max(min, n));
    const next = snap ? Math.min(max, Math.max(min, snap(clamped))) : clamped;
    if (!blank && next === value && clamped === n) return;
    const held = n > max ? `Kept to ${show(max)}${unitSuffix}, the most allowed.` : n < min ? `Kept to ${show(min)}${unitSuffix}, the least allowed.` : null;
    if (!blank && next === value) {
      // Held to a limit and already there: nothing to save, but the field shows the held value.
      action.reset();
      void action.run(async () => undefined, { done: held ?? "Saved." });
      return;
    }
    void action.run(async () => onCommit(next), { done: held ?? "Saved." });
  };

  return (
    // Three lines, each its own child, so in a `Lineup lines={3}` (TreadmillSection's limits) the
    // fields of a row share them: label, input with its status under it, hint. A "Saved." under one
    // field grows the input line, so every hint in the row moves down together.
    <div className={LINEUP_ITEM}>
      <label htmlFor={inputId}>
        <Label>{label}</Label>
      </label>
      <div>
        <div className="mt-1 flex items-center gap-2">
          <input
            id={inputId}
            type="number"
            min={min}
            max={max}
            step={step}
            value={text ?? (blank ? "" : show(value))}
            placeholder={placeholder}
            onChange={(e) => setText(e.target.value)}
            onBlur={apply}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") setText(null);
            }}
            className={cx(INPUT_CLASS, "w-24")}
          />
          {unit && <span className="font-mono text-xs text-white/60">{unit}</span>}
        </div>
        <ActionStatus pending={action.pending} error={action.error} done={action.done} className="mt-1" />
      </div>
      <div>
        {[hint ?? []].flat().map((line) => (
          <Hint key={line} className="mt-1">
            {line}
          </Hint>
        ))}
      </div>
    </div>
  );
}

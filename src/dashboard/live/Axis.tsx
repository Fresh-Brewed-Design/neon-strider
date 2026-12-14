import { useEffect, useRef, useState, type ReactNode } from "react";
import { Minus, Plus } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useHoldRepeat } from "../../components/useHoldRepeat";
import type { HudWidget } from "../../ipc";
import { LINEUP_ITEM, Lineup, WRAP_ITEM, WrapRow } from "../lineup";
import { Label, Panel } from "../ui";
import { cx, TONE_TEXT } from "../util";
import { useWheelSteps } from "../../hud/useWheelSteps";
import type { SparkData } from "../../widgets/spark";
import { Sparkline } from "../../widgets/Sparkline";
import { PinToggle } from "./PinToggle";
import { SegmentedDisplay } from "./SegmentedDisplay";
import { Swap } from "../../components/Swap";
import type { SliderMark } from "./sliderValue";
import { StylizedSlider } from "./StylizedSlider";

/**
 * While the user drags a slider, show their value rather than the engine's
 * target, which lags by a snapshot tick and would make the thumb jump back.
 */
function useDraft(live: number) {
  const [draft, setDraft] = useState<number | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const set = (v: number) => {
    setDraft(v);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setDraft(null), 1500); // a few snapshots after the last change, so Rust's value has arrived
  };
  return [draft ?? live, set] as const;
}

/** A − or + beside the reading: a click steps once, a hold keeps stepping (HOLD_JACK). */
function Nudge({ label, icon, disabled, repeats, onStep }: { label: string; icon: ReactNode; disabled: boolean; repeats: boolean; onStep: (held: boolean) => Promise<boolean> }) {
  const hold = useHoldRepeat({ step: onStep, disabled, repeats });
  return (
    <button
      type="button"
      aria-label={label}
      disabled={disabled}
      {...hold}
      className="flex h-full w-9 shrink-0 items-center justify-center rounded border border-white/10 text-white/60 transition-colors hover:border-white/30 hover:text-white disabled:opacity-30"
    >
      {icon}
    </button>
  );
}

/** A unit as the reading writes it: one space before it, and "%" against its number. */
const unitText = (u: string) => (u === "%" ? u : ` ${u}`);

/** One controlled value (speed or tilt): the live reading, nudge buttons, a slider and presets. */
export function Axis({
  title,
  tone,
  actual,
  unit,
  target,
  min,
  max,
  step,
  presets,
  formatPreset,
  disabled,
  onSet,
  onNudge,
  snap = (v) => v,
  note,
  pin,
  mark = null,
  spark = null,
  wheelHint,
  wheel = true,
  status = null,
  units = [unit],
  repeats = false,
}: {
  pin: { widget: HudWidget; pinned: boolean };
  /** Tooltip on the readout, where the mouse wheel nudges the value; shown only while `wheel` is on. */
  wheelHint?: string;
  /** The mouse wheel over the readout nudges the value (WHEEL_JOG, `snapshot.wheel_steps`). */
  wheel?: boolean;
  title: string;
  tone: "cyan" | "magenta";
  actual: number;
  unit: string;
  target: number;
  min: number;
  max: number;
  step: number;
  presets: number[];
  formatPreset: (v: number) => string;
  disabled: boolean;
  /** Sends the value; a rejection shows under the control. */
  onSet: (v: number) => Promise<unknown> | void;
  /** One step; `held` for a held button's repeat (HOLD_JACK). */
  onNudge: (up: boolean, held: boolean) => Promise<unknown> | void;
  /** A held − or + keeps stepping (`holdRepeats`: only while the belt runs). */
  repeats?: boolean;
  /** Moves a chosen value to one the deck runs, so the slider lands where the belt will. */
  snap?: (v: number) => number;
  /** What the deck said about the target this control sent (DECK_ADJUSTED / DECK_REFUSED). */
  note?: string | null;
  /** A labelled mark on the slider (STRIDE_FIT on speed). */
  mark?: SliderMark | null;
  /** A short reading beside the pin in the title row (the STASIS clock on Velocity); the row keeps its height. */
  status?: ReactNode;
  /** The reading's spark chart in the title row (VELOCITY's speed trace); null shows none. */
  spark?: SparkData | null;
  /** Every unit the pair of cards shows, so this card's unit keeps the room of the longest. */
  units?: readonly string[];
}) {
  const [value, setDraft] = useDraft(target);
  /** The reading's longest form: the deck's top, one decimal. */
  const hold = Math.max(max, actual, value).toFixed(1);
  // The last press, drag or scroll: its refusal shows under the presets.
  const sent = useAction();
  // Resolves false when the step was refused (its error shows under the presets), which ends a hold.
  const nudge = (up: boolean, held = false) =>
    sent
      .run(async () => {
        await onNudge(up, held);
        return true;
      })
      .then((ok) => ok === true);
  const wheelRef = useWheelSteps<HTMLDivElement>((up) => void nudge(up), disabled || !wheel);
  const hex = tone === "cyan" ? "#00f3ff" : "#ff00ff";
  const set = (v: number) => {
    const snapped = snap(v);
    setDraft(snapped);
    void sent.run(async () => onSet(snapped));
  };

  const markLabel = mark && mark.value >= min - 1e-6 && mark.value <= max + 1e-6 && (
    <span data-testid="slider-mark-label" title={mark.title} className="whitespace-nowrap font-mono text-2xs text-neon-yellow">
      {mark.label}
    </span>
  );

  // A preset the deck skips is left out.
  const shown = presets.filter((p) => p >= min - 1e-6 && p <= max + 1e-6 && Math.abs(snap(p) - p) < 1e-6);

  return (
    // A lineup item (lineup.css) of `AxisPair`: its four rows, name, reading, target slider and
    // presets, are the pair's four lines, so each row sits level with the other card's whatever
    // wraps in either. The slider's target sits at the slider's end, so the card needs no caption
    // row and the stats keep the page's height. Its one column is the card's width, never its
    // content's: the digits and presets give way inside it instead.
    <Panel className={cx(LINEUP_ITEM, "grid-cols-[minmax(0,1fr)] px-2.5 py-2")}>
        {/* The name, the chart and the status (with a mark's label), then the pin at the row's end.
            The name, the chart and the pin keep the title line; the chart takes what width is left
            between them, and the status goes under the name once it no longer fits beside it. The
            title line is the pin's 1.5rem, which the name and the status are centred in. With no
            chart, a status on the title line still ends by the pin (the line's items spread). */}
        <div className="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-x-2">
          <div className="flex min-w-0 flex-wrap items-center justify-between gap-x-2">
            <Label className="flex min-h-6 items-center">{title}</Label>
            {/* Same height and stroke as PULSE_RATE's chart, in a line the pin already makes
                1.5rem tall, so the chart costs the panel no height. No width of its own, so it
                never pushes the status off the line. */}
            {spark && <Sparkline data={spark} className={cx("block h-5 w-0 min-w-0 flex-1", TONE_TEXT[tone])} />}
            {status && <span className="flex min-h-6 items-center">{status}</span>}
            {/* A mark's label (fit 4.5 km/h), in the mark's yellow, wrapping by itself: a mark set
                or cleared adds no row to the slider, which keeps its whole row. */}
            {markLabel && <span className="flex min-h-6 items-center">{markLabel}</span>}
          </div>
          <PinToggle widget={pin.widget} pinned={pin.pinned} />
        </div>

        {/* 2.5rem tall: the steppers' comfortable press, and the height the digits fill. */}
        <div className="flex h-10 items-center gap-2">
          <Nudge label={`${title} down`} disabled={disabled} repeats={repeats} onStep={(held) => nudge(false, held)} icon={<Minus size={16} />} />
          {/* Disabled means no treadmill is linked: the reading is the last one it sent, so it
              recedes as the HUD's readings do. */}
          <div
            ref={wheelRef}
            data-testid="axis-reading"
            title={wheel ? wheelHint : undefined}
            // The row's whole height, its words at the foot: the digits are 2rem tall, the steppers'
            // height less their frame, and draw smaller only where the card is short of width,
            // their foot staying on the row's foot with the unit.
            className={cx("flex min-w-0 flex-1 items-end justify-center gap-0.5 self-stretch", disabled && "opacity-45")}
          >
            {/* Digits for the deck's top value, so a reading going to 10.0 adds no digit and moves nothing. */}
            <SegmentedDisplay value={actual} length={hold.length} color={hex} className="h-8 min-w-0" />
            {/* One space before the unit, as the stats write it; "%" sits against the number, as
                "5.0%" reads everywhere else. The unit keeps the room of the pair's longest, so both
                cards' digits get the same width and draw at the same size. */}
            <Swap
              className="whitespace-pre pb-0.5 font-mono text-xs text-white/60"
              shown={unitText(unit)}
              all={units.map(unitText)}
              align="start"
            />
          </div>
          <Nudge label={`${title} up`} disabled={disabled} repeats={repeats} onStep={(held) => nudge(true, held)} icon={<Plus size={16} />} />
        </div>

        {/* The slider sets the target, which the big reading only follows; the target's number ends its row. */}
        <div className={cx("flex items-start gap-2", disabled && "opacity-30")}>
          <StylizedSlider
            min={min}
            max={max}
            step={step}
            value={value}
            onChange={set}
            color={tone}
            mark={mark}
            label={`${title} target`}
            disabled={disabled}
          />
          <span
            data-testid="axis-target"
            title={`${title} target`}
            className={cx("shrink-0 font-digital text-xs leading-5 tracking-wider", TONE_TEXT[tone])}
          >
            <Swap shown={value.toFixed(1)} all={[hold]} align="end" />
          </span>
        </div>

        <div>
        {/* The presets wrap by themselves (lineup.css, wrap row): all in one row while they fit,
            then in pairs, every row filled edge to edge. */}
        <WrapRow gap="0.25rem">
          {shown.map((p) => {
            // The preset the target is on shows as pressed: filled, with a bar along its foot.
            const current = Math.abs(value - p) < step / 2 + 1e-6;
            return (
              <button
                key={p}
                type="button"
                disabled={disabled}
                aria-pressed={current}
                onClick={() => set(p)}
                className={cx(
                  // At least 1.75rem tall: a comfortable mouse target that keeps the card short.
                  WRAP_ITEM,
                  "min-h-7 rounded border px-1 py-0.5 font-mono text-xs font-bold transition-colors disabled:opacity-30",
                  current
                    ? tone === "cyan"
                      ? "border-neon-cyan bg-neon-cyan/20 text-neon-cyan shadow-[inset_0_-3px_0_var(--color-neon-cyan)]"
                      : "border-neon-magenta bg-neon-magenta/20 text-neon-magenta shadow-[inset_0_-3px_0_var(--color-neon-magenta)]"
                    : "border-white/10 text-white/60 hover:border-white/25 hover:text-white",
                )}
              >
                {formatPreset(p)}
              </button>
            );
          })}
        </WrapRow>
        <ActionStatus error={sent.error ?? note} />
        </div>
    </Panel>
  );
}

/**
 * VELOCITY and TILT side by side: one grid whose cards share its four lines (lineup.css). Two
 * columns while each gets 12rem, else stacked; between, the digits draw smaller.
 */
export function AxisPair({ children }: { children: ReactNode }) {
  return (
    <Lineup lines={4} gap="0.75rem" lineGap="0.375rem" className="grid-cols-[repeat(auto-fit,minmax(min(100%,12rem),1fr))] gap-x-3">
      {children}
    </Lineup>
  );
}

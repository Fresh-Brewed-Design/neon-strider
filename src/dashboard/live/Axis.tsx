import { useEffect, useRef, useState, type ReactNode } from "react";
import { Minus, Plus } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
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

function Nudge({ label, icon, disabled, onClick }: { label: string; icon: ReactNode; disabled: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-label={label}
      disabled={disabled}
      onClick={onClick}
      className="flex h-full w-9 shrink-0 items-center justify-center rounded border border-white/10 text-white/60 transition-colors hover:border-white/30 hover:text-white disabled:opacity-30"
    >
      {icon}
    </button>
  );
}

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
  status = null,
}: {
  pin: { widget: HudWidget; pinned: boolean };
  /** Tooltip on the readout, where the mouse wheel nudges the value. */
  wheelHint?: string;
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
  onNudge: (up: boolean) => Promise<unknown> | void;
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
}) {
  const [value, setDraft] = useDraft(target);
  /** The reading's longest form: the deck's top, one decimal. */
  const hold = Math.max(max, actual, value).toFixed(1);
  // The last press, drag or scroll: its refusal shows under the presets.
  const sent = useAction();
  const nudge = (up: boolean) => void sent.run(async () => onNudge(up));
  const wheel = useWheelSteps<HTMLDivElement>(nudge, disabled);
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
        {/* The name, the chart, then the status, a mark's label and the pin at the row's end. The
            chart takes what width is left and shrinks first; once the end's pieces don't fit
            beside the name they wrap under it, still at the row's end, and the row grows. */}
        <div className="flex flex-wrap items-center gap-x-2">
          <Label>{title}</Label>
          {/* In the title row, a row the pin already makes 1.5rem tall, so the chart costs the panel
              no height. Same height and stroke as PULSE_RATE's chart. */}
          {spark && <Sparkline data={spark} className={cx("block h-5 min-w-0 flex-1", TONE_TEXT[tone])} />}
          <div className="ml-auto flex flex-wrap items-center justify-end gap-x-2">
            {status}
            {/* A mark's label (fit 4.5 km/h) sits beside the pin, in the mark's yellow, so a mark set or
                cleared adds no row and the slider keeps its whole row. */}
            {markLabel}
            <PinToggle widget={pin.widget} pinned={pin.pinned} />
          </div>
        </div>

        {/* 2.5rem tall: the steppers' comfortable press, and the height the digits fill. */}
        <div className="flex h-10 items-center gap-2">
          <Nudge label={`${title} down`} disabled={disabled} onClick={() => nudge(false)} icon={<Minus size={16} />} />
          {/* Disabled means no treadmill is linked: the reading is the last one it sent, so it
              recedes as the HUD's readings do. */}
          <div
            ref={wheel}
            title={wheelHint}
            // The row's whole height, its words at the foot: the digits take the row's height (the
            // steppers') and their width from it, and draw smaller where the row is short of width
            // (more digits, a narrow card), their foot staying on the row's foot with the unit.
            className={cx("flex min-w-0 flex-1 items-end justify-center self-stretch", disabled && "opacity-45")}
          >
            {/* Digits for the deck's top value, so a reading going to 10.0 adds no digit and moves nothing. */}
            <SegmentedDisplay value={actual} length={hold.length} color={hex} className="h-full min-w-0" />
            {/* One space before the unit, as the stats write it; "%" sits against the number, as
                "5.0%" reads everywhere else. */}
            <span className="whitespace-pre font-mono text-xs text-white/60">{unit === "%" ? unit : ` ${unit}`}</span>
          </div>
          <Nudge label={`${title} up`} disabled={disabled} onClick={() => nudge(true)} icon={<Plus size={16} />} />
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
 * columns while each gets 12rem (room for the steppers either side of a reading and a few presets a
 * row), else stacked.
 */
export function AxisPair({ children }: { children: ReactNode }) {
  return (
    <Lineup lines={4} gap="0.75rem" lineGap="0.375rem" className="grid-cols-[repeat(auto-fit,minmax(12rem,1fr))] gap-x-3">
      {children}
    </Lineup>
  );
}

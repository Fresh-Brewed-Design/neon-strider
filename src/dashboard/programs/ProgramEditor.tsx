import { useEffect, useId, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { AlertCircle, HeartPulse, Plus, X } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { errorText, useAction } from "../../components/useAction";
import { dispatch, SETTING_LIMITS, type StepKind, type ZoneTrim } from "../../ipc";
import { roundSpeed, snapToDeck, snapToLevel } from "../../state/deckSpeeds";
import { useAppState } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { WRAP_ITEM } from "../lineup";
import { GhostButton, Hint, Label, NeonButton, OptionPicker, Panel } from "../ui";
import { ChoiceGroup } from "../system/fields";
import { cx } from "../util";
import {
  draftChanged,
  draftErrors,
  errorPlaces,
  fromDraft,
  kindPatch,
  rustStepError,
  pulseSummary,
  aboveStrideFit,
  strideFitLine,
  withZoneUnit,
  zoneSummary,
  type Draft,
  type StepDraft,
  type StepErrors,
  type ZoneUnit,
} from "./draft";
import { STEP_KINDS } from "./format";

/** Until Rust's snapshot arrives: the estimate Rust starts from (220 minus age at 30). */
const FALLBACK_MAX_BPM = SETTING_LIMITS.default_max_heart_rate_bpm;

const ZONE_UNITS: readonly { value: ZoneUnit; label: string }[] = [
  { value: "pct", label: "% max" },
  { value: "bpm", label: "bpm" },
];

/** A trim choice, as System's ChoiceGroup draws its options: the chosen one cyan (selected). */
const TRIM_CHOICE = "rounded border px-3 py-1.5 font-mono text-2xs font-bold uppercase tracking-[0.12em] transition-colors";
const TRIM_ON = "border-neon-cyan bg-neon-cyan/15 text-neon-cyan";
const TRIM_OFF = "border-white/15 bg-black/40 text-white/60 hover:border-neon-cyan/50";

/** What a zone step trims, offered while System -> Labs ZONE_TILT is on. */
const ZONE_TRIMS: readonly { value: ZoneTrim; label: string }[] = [
  { value: "speed", label: "Speed" },
  { value: "incline", label: "Incline" },
  { value: "both", label: "Both" },
];

/** A field's box, without its text colour (white, or yellow above STRIDE_FIT). */
const fieldBox =
  "rounded border border-white/15 bg-black/50 px-2 py-1.5 font-mono text-xs outline-none focus:border-neon-cyan/60 disabled:opacity-30 aria-invalid:border-red-400/70";
const field = `${fieldBox} text-white`;
// Width is separate so a narrow field doesn't fight w-full in Tailwind's cascade.
const input = `${field} w-full`;

function Field({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
  return (
    <label className={cx("flex flex-col gap-1", className)}>
      <Label>{label}</Label>
      {children}
    </label>
  );
}

/**
 * The step number's cell, 2 characters of its own digits wide (step 10 is the most two digits
 * hold), in every step line and in the column names' line, so the cells after it start at one x.
 */
const NUMBER_CELL = "w-[2ch] flex-none font-digital text-xs";

/** Lines under a step's line (its errors, zone, pulse target), indented past its number to its kind. */
function UnderStep({ children }: { children: ReactNode }) {
  return (
    <div className="flex gap-2">
      <span aria-hidden className={NUMBER_CELL} />
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  );
}

/** A field's error lines, right under the field; `id` is what the field's aria-describedby points at. */
function FieldErrors({ id, lines, indent = true }: { id: string; lines: (string | undefined)[]; indent?: boolean }) {
  const shown = lines.filter((l): l is string => !!l);
  if (shown.length === 0) return null;
  const errors = (
    <div id={id} className="flex flex-col gap-0.5 font-mono text-2xs leading-relaxed text-red-400">
      {shown.map((l) => (
        <span key={l} className="flex items-start gap-1.5">
          <AlertCircle size={12} className="mt-0.5 shrink-0" />
          <span className="min-w-0 break-words">{l}</span>
        </span>
      ))}
    </div>
  );
  return indent ? <UnderStep>{errors}</UnderStep> : errors;
}

/** aria-invalid and aria-describedby for a field with an error. */
const invalid = (error: string | undefined, id: string) =>
  error ? { "aria-invalid": true as const, "aria-describedby": id } : {};

/** A column's name, with its unit in lower case after it ("SPEED km/h"): units are never capitals off the HUD. */
type ColumnName = { name: string; unit?: string };

/**
 * A column's name as text, or as a ghost (swap.css): drawn from CSS, it takes the name's room but
 * adds no text to the page.
 */
function ColumnLabel({ col, ghost }: { col: ColumnName; ghost: boolean }) {
  const text = (t: string, className?: string) => (ghost ? <span className={cx("ghost", className)} data-text={t} /> : <span className={className}>{t}</span>);
  return (
    <Label>
      {text(col.name)}
      {col.unit && <> {text(col.unit, "normal-case tracking-normal")}</>}
    </Label>
  );
}

/**
 * One cell of a step's line, or of the column names' line over the steps (`head`). Both kinds of
 * line are built from the same cells, each holding its column's name and its control in one grid
 * cell, one of them unseen and of no height: so a cell is as wide as the wider of its name and its
 * control in every line, every line is the same row of widths, and the lines wrap alike where
 * the editor is narrow (a large Windows text size), the names over the fields they name.
 */
function StepCell({ col, head, className, children }: { col?: ColumnName; head: boolean; className?: string; children: ReactNode }) {
  const unseen = "invisible h-0 overflow-hidden";
  return (
    <div className={cx("grid items-end", className)}>
      {col && (
        <span className={cx("col-start-1 row-start-1", !head && unseen)} aria-hidden={head ? undefined : true}>
          <ColumnLabel col={col} ghost={!head} />
        </span>
      )}
      <div className={cx("col-start-1 row-start-1 min-w-0", head && unseen)} aria-hidden={head || undefined} inert={head}>
        {children}
      </div>
    </div>
  );
}

/**
 * A number field's cell: at least 12 characters of the field's text wide (a few digits with room
 * to spare), the three sharing what the line has spare.
 */
const NUMBER_FIELD = "min-w-0 flex-[1_1_12ch]";

/** An icon toggle on a step's line (its heart zone): grey, or cyan while on. */
function IconToggle({ on, className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { on: boolean }) {
  return (
    <button
      type="button"
      className={cx(
        "flex min-h-6 min-w-6 items-center justify-center rounded px-2 py-1 transition-colors hover:bg-white/5 disabled:opacity-30",
        on ? "text-neon-cyan" : "text-white/60 hover:text-white",
        className,
      )}
      {...rest}
    />
  );
}

const COLUMNS = {
  kind: { name: "Kind" },
  minutes: { name: "Minutes" },
  speed: { name: "Speed", unit: "km/h" },
  tilt: { name: "Tilt", unit: "%" },
  zone: { name: "Zone" },
} satisfies Record<string, ColumnName>;

/** The kind picker's options, the same in every step's line and in the column names' line. */
function KindOptions() {
  return (
    <>
      <option value="">None</option>
      {STEP_KINDS.map((k) => (
        <option key={k.value} value={k.value}>
          {k.code}
        </option>
      ))}
    </>
  );
}

/** The line of column names over the steps: a step's line with its names shown and its controls unseen. */
function StepHead() {
  return (
    <div className="flex flex-wrap items-end gap-x-2 gap-y-1.5 font-mono text-xs">
      <span className={NUMBER_CELL} />
      <StepCell head col={COLUMNS.kind}>
        <select className={cx(input, "px-1")} tabIndex={-1}>
          <KindOptions />
        </select>
      </StepCell>
      <StepCell head col={COLUMNS.minutes} className={NUMBER_FIELD}>
        <input className={input} tabIndex={-1} />
      </StepCell>
      <StepCell head col={COLUMNS.speed} className={NUMBER_FIELD}>
        <input className={input} tabIndex={-1} />
      </StepCell>
      <StepCell head col={COLUMNS.tilt} className={NUMBER_FIELD}>
        <input className={input} tabIndex={-1} />
      </StepCell>
      <StepCell head col={COLUMNS.zone}>
        <IconToggle on={false} tabIndex={-1}>
          <HeartPulse size={14} />
        </IconToggle>
      </StepCell>
      <StepCell head>
        <GhostButton icon danger tabIndex={-1}>
          <X size={14} />
        </GhostButton>
      </StepCell>
    </div>
  );
}

/**
 * Create or edit a program. Each field shows what is wrong with it as it is typed; Rust checks
 * everything again when it saves. Leaving with unsaved edits (X, Cancel, Escape or another
 * page) asks first.
 */
export function ProgramEditor({ initial, onDone }: { initial: Draft; onDone: () => void }) {
  const [opened] = useState(initial);
  const [d, setDraft] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  // Save was pressed: empty fields count as errors from now on.
  const [tried, setTried] = useState(false);
  // Rust refused the save for one step: its sentence shows under that step until the next edit.
  const [rustStep, setRustStep] = useState<{ step: number; text: string } | null>(null);
  const save = useAction();
  const confirm = useTreadmillStore((st) => st.confirm);
  const setLeaveGuard = useTreadmillStore((st) => st.setLeaveGuard);
  const ids = useId();
  const deck = useAppState((snap) => snap.deck);
  const maxBpm = useAppState((snap) => snap.heart_rate.max_bpm) || FALLBACK_MAX_BPM;
  const inclineTrim = useAppState((snap) => snap.heart_rate.incline_trim) ?? false;
  // STRIDE_FIT (System, Calibration): steps above it get a yellow speed and one line under the list, nothing more.
  const strideFit = useAppState((snap) => snap.deck.stride_fit_kmh) ?? null;
  const aboveFit = d.steps.flatMap((s, i) => (aboveStrideFit(s.speed, strideFit) ? [i + 1] : []));
  const fitLine = strideFitLine(aboveFit, strideFit);
  const range = deck ? { min: deck.min_speed_kmh, max: deck.max_speed_kmh } : null;
  const errors = draftErrors(d, range, maxBpm, tried);
  const places = tried ? errorPlaces(errors) : null;
  const changed = draftChanged(opened, d, maxBpm);
  const anyZone = d.steps.some((s) => s.zone);
  const anyPulse = d.steps.some((s) => s.pulse && s.kind === "cool_down");
  // A typed speed moves to one the deck runs (DECK_PROFILE) when the field is left.
  const snapSpeedText = (text: string) => {
    const v = Number(text);
    if (text.trim() === "" || !Number.isFinite(v)) return text;
    const snapped = roundSpeed(snapToDeck(v, deck));
    return snapped === v ? text : String(snapped);
  };

  // A typed incline moves to the grade of a level the deck runs.
  const snapInclineText = (text: string) => {
    const pct = Number(text);
    if (!deck) return text;
    const per = deck.incline_pct_per_level;
    if (text.trim() === "" || !Number.isFinite(pct) || Math.abs(per) < 1e-6) return text;
    const level = Math.round((pct - deck.incline_offset_pct) / per);
    const snapped = snapToLevel(level, deck);
    if (snapped === level) return text;
    return String(Math.round((deck.incline_offset_pct + snapped * per) * 100) / 100);
  };

  // Any edit clears what the last Save said, Rust's step sentence included.
  const setD = (next: Draft | ((prev: Draft) => Draft)) => {
    setError(null);
    setRustStep(null);
    if (save.error) save.reset();
    setDraft(next);
  };

  const patchStep = (i: number, patch: Partial<StepDraft>) =>
    setD((prev) => ({ ...prev, steps: prev.steps.map((s, j) => (j === i ? { ...s, ...patch } : s)) }));

  const discardText = opened.id === 0 ? "Discard the new program?" : `Discard the unsaved edits to "${opened.name}"?`;
  const askDiscard = (then: () => void) => confirm({ title: "Discard edits", message: discardText, onConfirm: then });
  // X, Cancel and Escape: close at once with nothing to lose, else ask.
  const leave = () => (changed ? askDiscard(onDone) : onDone());

  // The latest of each for the listeners below, which are set up once.
  const latest = useRef({ leave, askDiscard, onDone });
  useEffect(() => {
    latest.current = { leave, askDiscard, onDone };
  });

  // Another page while the draft has unsaved edits: ask, then close the editor and go.
  useEffect(() => {
    if (!changed) return;
    setLeaveGuard((go) =>
      latest.current.askDiscard(() => {
        latest.current.onDone();
        go();
      }),
    );
    return () => setLeaveGuard(null);
  }, [changed, setLeaveGuard]);

  // Escape works like Cancel, unless a dialog (or a field of its own) takes it.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || useTreadmillStore.getState().pendingConfirmation) return;
      e.preventDefault();
      latest.current.leave();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const submit = async () => {
    setTried(true);
    // Errors show at their fields; Save's line says where they are.
    if (errorPlaces(draftErrors(d, range, maxBpm, true)) !== null) return;
    const program = fromDraft(d, maxBpm);
    if (typeof program === "string") {
      setError(program);
      return;
    }
    setError(null);
    const saved = await save.run(async () => {
      try {
        await dispatch({ type: "program_save", program });
      } catch (e) {
        // Rust names the step it refused: its sentence goes under the step, Save's line says which.
        const step = rustStepError(errorText(e));
        if (!step) throw e;
        setRustStep(step);
        throw new Error(`Fix step ${step.step} to save.`);
      }
      return true;
    });
    if (saved) onDone();
  };

  const last = d.steps.length - 1;

  return (
    // Visible overflow lets the Save footer stick to the bottom of the scrolling page.
    <Panel className="flex flex-col overflow-visible">
      <div className="flex flex-col gap-4 p-4">
      <div className="flex items-center justify-between">
        <Label className="text-neon-cyan">{d.id === 0 ? "New program" : "Edit program"}</Label>
        <GhostButton aria-label="Cancel" onClick={leave}>
          <X size={14} />
        </GhostButton>
      </div>

      <div className="flex flex-col gap-1">
        <Field label="Name">
          <input
            className={cx(input, "placeholder:text-white/35")}
            value={d.name}
            maxLength={SETTING_LIMITS.program_name_chars}
            placeholder="Name your program"
            autoFocus
            {...invalid(errors.name, `${ids}-name`)}
            onChange={(e) => setD({ ...d, name: e.target.value })}
          />
        </Field>
        <FieldErrors id={`${ids}-name`} lines={[errors.name]} indent={false} />
      </div>

      {/* The column names' line, then each step's line, all built from the same cells, so each
          field sits under its name by construction, at one height whatever wraps, and where the
          editor is narrow (a large Windows text size) every line wraps at the same cell. */}
      <div className="flex flex-col gap-2">
        <StepHead />
        {d.steps.map((s, i) => {
          const e: StepErrors = errors.steps[i] ?? {};
          const rowId = `${ids}-step${i}`;
          const rust = rustStep?.step === i + 1 ? rustStep.text : undefined;
          const above = aboveFit.includes(i + 1);
          return (
          <div key={i} className="flex flex-col gap-1.5">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5 font-mono text-xs">
            <span className={cx(NUMBER_CELL, "text-white/60")}>{i + 1}</span>
            <StepCell head={false} col={COLUMNS.kind}>
              <select
                className={cx(input, "px-1")}
                aria-label={`Step ${i + 1} kind`}
                value={s.kind ?? ""}
                onChange={(e) => patchStep(i, kindPatch(s, e.target.value === "" ? null : (e.target.value as StepKind), d.zoneUnit, maxBpm))}
              >
                <KindOptions />
              </select>
            </StepCell>
            <StepCell head={false} col={COLUMNS.minutes} className={NUMBER_FIELD}>
              <input
                className={input}
                inputMode="decimal"
                aria-label={`Step ${i + 1} minutes`}
                value={s.open ? "" : s.minutes}
                placeholder={s.open ? "until ended" : ""}
                disabled={s.open}
                {...invalid(e.minutes, rowId)}
                onChange={(ev) => patchStep(i, { minutes: ev.target.value })}
              />
            </StepCell>
            <StepCell head={false} col={COLUMNS.speed} className={NUMBER_FIELD}>
              <input
                className={cx(fieldBox, "w-full", above ? "text-neon-yellow" : "text-white")}
                title={above && strideFit !== null ? `Above STRIDE_FIT ${strideFit.toFixed(1)} km/h` : undefined}
                inputMode="decimal"
                aria-label={`Step ${i + 1} speed in km/h`}
                value={s.speed}
                {...invalid(e.speed, rowId)}
                onChange={(ev) => patchStep(i, { speed: ev.target.value })}
                onBlur={() => patchStep(i, { speed: snapSpeedText(s.speed) })}
              />
            </StepCell>
            <StepCell head={false} col={COLUMNS.tilt} className={NUMBER_FIELD}>
              <input
                className={input}
                inputMode="decimal"
                aria-label={`Step ${i + 1} incline in %`}
                value={s.incline}
                {...invalid(e.incline, rowId)}
                onChange={(ev) => patchStep(i, { incline: ev.target.value })}
                onBlur={() => patchStep(i, { incline: snapInclineText(s.incline) })}
              />
            </StepCell>
            <StepCell head={false} col={COLUMNS.zone}>
              <IconToggle
                on={s.zone}
                aria-label={`Heart zone on step ${i + 1}`}
                aria-pressed={s.zone}
                title={s.zone ? `Heart zone on for step ${i + 1}` : `Hold a heart zone on step ${i + 1}`}
                onClick={() => patchStep(i, { zone: !s.zone })}
              >
                <HeartPulse size={14} />
              </IconToggle>
            </StepCell>
            <StepCell head={false}>
              <GhostButton
                icon
                danger
                aria-label={`Remove step ${i + 1}`}
                title={d.steps.length === 1 ? "A program needs one step" : `Remove step ${i + 1}`}
                disabled={d.steps.length === 1}
                onClick={() => setD({ ...d, steps: d.steps.filter((_, j) => j !== i) })}
              >
                <X size={14} />
              </GhostButton>
            </StepCell>
          </div>
          <FieldErrors id={rowId} lines={[e.minutes, e.speed, e.incline, rust]} />
          {s.kind === "cool_down" && (
            <PulseRow
              step={s}
              n={i + 1}
              unit={d.zoneUnit}
              maxBpm={maxBpm}
              error={e.pulse}
              errorId={`${rowId}-pulse`}
              onChange={(patch) => patchStep(i, patch)}
            />
          )}
          {s.zone && (
            <ZoneRow
              step={s}
              n={i + 1}
              unit={d.zoneUnit}
              maxBpm={maxBpm}
              inclineTrim={inclineTrim}
              error={e.zone}
              errorId={`${rowId}-zone`}
              onChange={(patch) => patchStep(i, patch)}
            />
          )}
          </div>
          );
        })}
        {fitLine && <span className="font-mono text-2xs text-neon-yellow">{fitLine}</span>}
        <GhostButton
          className="flex items-center gap-1.5 self-start border border-white/20"
          disabled={d.steps.length >= SETTING_LIMITS.program_steps}
          onClick={() =>
            setD({
              ...d,
              // A new step follows a timed one, so the previous last step can't stay open-ended.
              steps: [...d.steps.map((s) => ({ ...s, open: false })), { ...d.steps[last], open: false }],
            })
          }
        >
          <Plus size={14} /> Add step
        </GhostButton>
      </div>

      <Hint>A step&apos;s kind names the step on the HUD, the Live page and the tray menu.</Hint>

      {(anyZone || anyPulse) && (
        <div className="flex flex-col gap-1.5">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <Label>{anyZone ? "Heart zones in" : "Pulse target in"}</Label>
            <ChoiceGroup
              label="Heart zone unit"
              options={ZONE_UNITS}
              value={d.zoneUnit}
              onChange={(unit) => setD(withZoneUnit(d, unit, maxBpm))}
            />
          </div>
          {anyZone && (
            <Hint>
              A heart zone trims a moving step&apos;s speed by up to 1 km/h and never starts the belt. Each zone step
              waits 2 minutes for the pulse to settle before trimming. Zones are a share of the {maxBpm} bpm max heart
              rate in System, LINKS, Heart rate.
            </Hint>
          )}
          {anyPulse && (
            <>
              <Hint>A pulse target keeps a cool-down step walking past its minutes until heart rate holds at the target for 30 s.</Hint>
              <Hint>With no heart rate reading, the cool-down step ends on its minutes.</Hint>
            </>
          )}
          {inclineTrim && <Hint>Incline trims move at most one deck level a minute, up to 2 % from the step&apos;s incline.</Hint>}
        </div>
      )}

      <div className="flex flex-col gap-2">
        <label className="flex items-center gap-2 font-mono text-xs text-white/70">
          <input
            type="checkbox"
            checked={d.steps[last].open}
            disabled={d.repeat}
            onChange={(e) => patchStep(last, { open: e.target.checked })}
          />
          <span className={cx(d.repeat && "opacity-40")}>Keep the last step going until I end it</span>
        </label>
        <div className="flex flex-wrap items-center gap-2 font-mono text-xs text-white/70">
          <label className="flex items-center gap-2 whitespace-nowrap">
            <input
              type="checkbox"
              checked={d.repeat}
              onChange={(e) =>
                setD({ ...d, repeat: e.target.checked, steps: d.steps.map((st) => ({ ...st, open: e.target.checked ? false : st.open })) })
              }
            />
            Repeat every
          </label>
          <input
            className={cx(field, "w-16 shrink-0")}
            inputMode="decimal"
            aria-label="Repeat interval in minutes"
            disabled={!d.repeat}
            value={d.repeatMinutes}
            {...invalid(errors.repeat, `${ids}-repeat`)}
            onChange={(e) => setD({ ...d, repeatMinutes: e.target.value })}
          />
          <span className={cx(!d.repeat && "opacity-40")}>minutes</span>
        </div>
        <FieldErrors id={`${ids}-repeat`} lines={[errors.repeat]} indent={false} />
      </div>

      {/* What happens between and after, said once for the whole program. */}
      <div className="flex flex-col gap-0.5" data-testid="program-end-hint">
        <Hint>Between cycles and at the end, your belt goes back to its speed from before the program.</Hint>
        <Hint>After a rest or a 0 km/h step, the next walk waits for GO.</Hint>
      </div>

      </div>

      {/* Stays at the bottom of the window while the steps scroll, so Save never needs a scroll.
          Out of the body's padding, so its rule and fill meet the card's edges. */}
      <div className="sticky bottom-0 z-10 flex flex-col gap-2 border-t border-white/10 bg-[#0a0a0a] px-4 py-3">
        <ActionStatus error={error ?? (places ? `Fix ${places} to save.` : save.error)} />
        <div className="flex justify-end gap-2">
          <GhostButton className="border border-white/20" onClick={leave}>Cancel</GhostButton>
          <NeonButton className="h-9 px-5" disabled={save.pending} onClick={() => void submit()}>
            Save
          </NeonButton>
        </div>
      </div>
    </Panel>
  );
}

/** A COOL_DOWN step's pulse target: off, or the heart rate the step walks on until, with the other unit beside it. */
function PulseRow({
  step,
  n,
  unit,
  maxBpm,
  error,
  errorId,
  onChange,
}: {
  step: StepDraft;
  n: number;
  unit: ZoneUnit;
  maxBpm: number;
  error: string | undefined;
  errorId: string;
  onChange: (patch: Partial<StepDraft>) => void;
}) {
  const summary = pulseSummary(step, unit, maxBpm);
  const other = summary && (unit === "pct" ? `${summary.bpm} bpm` : `${summary.pct} % of max`);
  return (
    <>
    <UnderStep>
      <div className="flex flex-wrap items-center gap-2 font-mono text-xs text-white/70">
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={step.pulse}
            aria-label={`Step ${n} ends on heart rate`}
            onChange={(e) => onChange({ pulse: e.target.checked })}
          />
          <span className="font-bold uppercase tracking-[0.12em] text-neon-yellow">Pulse target</span>
        </label>
        <span className={cx(!step.pulse && "opacity-40")}>down to</span>
        <input
          className={cx(field, "w-16")}
          inputMode="decimal"
          aria-label={`Step ${n} pulse target`}
          disabled={!step.pulse}
          value={step.pulseTarget}
          {...invalid(error, errorId)}
          onChange={(e) => onChange({ pulseTarget: e.target.value })}
        />
        <span className={cx(!step.pulse && "opacity-40")}>{unit === "pct" ? "% of max" : "bpm"}</span>
        {step.pulse && other && <span className="text-white/60">{other}</span>}
      </div>
    </UnderStep>
    <FieldErrors id={errorId} lines={[error]} />
    </>
  );
}

/** The low and high bounds of a step's heart zone, with the other unit beside them. */
function ZoneRow({
  step,
  n,
  unit,
  maxBpm,
  inclineTrim,
  error,
  errorId,
  onChange,
}: {
  step: StepDraft;
  n: number;
  unit: ZoneUnit;
  maxBpm: number;
  /** ZONE_TILT is on: offer what the zone trims. Off, it trims speed whatever was saved. */
  inclineTrim: boolean;
  error: string | undefined;
  errorId: string;
  onChange: (patch: Partial<StepDraft>) => void;
}) {
  const summary = zoneSummary(step, unit, maxBpm);
  const other =
    summary && (unit === "pct" ? `${summary.bpm[0]} to ${summary.bpm[1]} bpm` : `${summary.pct[0]} to ${summary.pct[1]} % of max`);
  const unitText = unit === "pct" ? "% of max" : "bpm";
  return (
    <>
    <UnderStep>
      <div className="flex flex-wrap items-center gap-2 font-mono text-xs text-white/70">
        <span className="font-bold uppercase tracking-[0.12em] text-neon-yellow">Heart zone</span>
        <input
          className={cx(field, "w-16")}
          inputMode="decimal"
          aria-label={`Step ${n} heart zone low`}
          value={step.zoneLow}
          {...invalid(error, errorId)}
          onChange={(e) => onChange({ zoneLow: e.target.value })}
        />
        <span>to</span>
        <input
          className={cx(field, "w-16")}
          inputMode="decimal"
          aria-label={`Step ${n} heart zone high`}
          value={step.zoneHigh}
          {...invalid(error, errorId)}
          onChange={(e) => onChange({ zoneHigh: e.target.value })}
        />
        <span>{unitText}</span>
        {other && <span className="text-white/60">{other}</span>}
        {/* "trims" and its choices together. Where they don't fit beside it the choices go under
            it as a wrap row (lineup.css), filling the line edge to edge. */}
        {inclineTrim && (
          <span className="flex flex-wrap items-center gap-2">
            <span>trims</span>
            <OptionPicker
              label={`Step ${n} heart zone trims`}
              options={ZONE_TRIMS}
              value={step.zoneTrim}
              onChange={(zoneTrim) => onChange({ zoneTrim })}
              className="wrap-row flex-auto"
              optionClassName={(active) => cx(WRAP_ITEM, TRIM_CHOICE, active ? TRIM_ON : TRIM_OFF)}
            />
          </span>
        )}
      </div>
    </UnderStep>
    <FieldErrors id={errorId} lines={[error]} />
    </>
  );
}

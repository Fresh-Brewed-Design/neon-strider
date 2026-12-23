import { useEffect, useId, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { AlertCircle, HeartPulse, Plus, X } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { errorText, useAction } from "../../components/useAction";
import { dispatch, SETTING_LIMITS, type StepKind, type ZoneReach, type ZoneTrim } from "../../ipc";
import { roundSpeed, snapToDeck, snapToLevel } from "../../state/deckSpeeds";
import { useAppState } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { GhostButton, Hint, Label, NeonButton, Panel } from "../ui";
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

/** What a zone step trims (ZONE_TILT). */
const ZONE_TRIMS: readonly { value: ZoneTrim; label: string }[] = [
  { value: "speed", label: "Speed" },
  { value: "incline", label: "Incline" },
  { value: "both", label: "Both" },
];

/** How far from the step a zone may trim. */
const ZONE_REACHES: readonly { value: ZoneReach; label: string }[] = [
  { value: "near", label: "Near step" },
  { value: "full", label: "Full range" },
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
 * The step number's cell, 2rem wide (room for step 10), in every step's line and in the lines under
 * it, so what follows it starts at one x.
 */
const NUMBER_CELL = "w-8 flex-none font-digital text-xs";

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
 * One cell of a step's line: its field's name over its control, on every step, so a field keeps
 * its name wherever the line wraps (a large Windows text size). The cells of a line are one
 * height (the line stretches them), the name at the top and the control at the foot, so names
 * share a line and controls share a line whatever a name wraps to.
 */
function StepCell({ col, className, children }: { col?: ColumnName; className?: string; children: ReactNode }) {
  return (
    <div className={cx("flex flex-col justify-end gap-1", className)}>
      {col && (
        <Label className="mb-auto">
          {col.name}
          {col.unit && (
            <>
              {" "}
              <span className="normal-case tracking-normal">{col.unit}</span>
            </>
          )}
        </Label>
      )}
      {children}
    </div>
  );
}

/**
 * The kind's cell, at least 7rem: room for the longest kind (COOL_DOWN) with the picker's arrow. It
 * takes the head's spare width once the numbers are on a line of their own.
 */
const KIND_CELL = "min-w-28 flex-[1_0_7rem]";

/**
 * A step's three numbers (minutes, speed, tilt): three equal cells. They share the head's line
 * while they get 13rem between them, so the step is one line in an editor 28rem wide or more, as
 * it always was; beside the head they take nearly all the line's spare width, and the head grows
 * only on a line of its own.
 */
const FIELDS = "grid min-w-0 flex-[999_1_13rem] grid-cols-[repeat(3,minmax(0,1fr))] gap-x-2";

/** The zone and remove buttons' cells, 2rem each: ZONE, the one name, runs on over the remove cell. */
const ICON_CELL = "w-8 flex-none whitespace-nowrap";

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

/** The kind picker's options. */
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

      {/* Each step's line: its head, then its three numbers, each field with its name over it and
          the controls on the line's foot. Every line is the same row of widths, so the fields line
          up down the list and every line wraps the same way where the editor is narrow. */}
      <div className="flex flex-col gap-2">
        {d.steps.map((s, i) => {
          const e: StepErrors = errors.steps[i] ?? {};
          const rowId = `${ids}-step${i}`;
          const rust = rustStep?.step === i + 1 ? rustStep.text : undefined;
          const above = aboveFit.includes(i + 1);
          return (
          <div key={i} className="flex flex-col gap-1.5">
          <div className="flex flex-wrap items-stretch gap-x-2 gap-y-1.5 font-mono text-xs">
            {/* Two groups that share the line while both fit: the step's head (number, kind, zone
                and remove), then its three numbers. Where they don't, the numbers go under the head
                together and share the whole width in thirds, so no field is ever on a line apart
                from the other two. */}
            <div className="flex flex-[1_0_auto] items-stretch gap-x-2">
              {/* On the controls' line, in a field's own box (its border and padding, unseen), so the
                  number sits level with the fields' text. */}
              <span className={cx(NUMBER_CELL, "self-end border border-transparent py-1.5 text-white/60")}>{i + 1}</span>
              <StepCell col={COLUMNS.kind} className={KIND_CELL}>
                <select
                  className={cx(input, "px-1")}
                  aria-label={`Step ${i + 1} kind`}
                  value={s.kind ?? ""}
                  onChange={(e) => patchStep(i, kindPatch(s, e.target.value === "" ? null : (e.target.value as StepKind), d.zoneUnit, maxBpm))}
                >
                  <KindOptions />
                </select>
              </StepCell>
              <StepCell col={COLUMNS.zone} className={ICON_CELL}>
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
              <StepCell className={ICON_CELL}>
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
            <div className={FIELDS}>
              <StepCell col={COLUMNS.minutes} className="min-w-0">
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
              <StepCell col={COLUMNS.speed} className="min-w-0">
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
              <StepCell col={COLUMNS.tilt} className="min-w-0">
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
            </div>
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
            <>
              <Hint>
                A heart zone trims a moving step and never starts the belt. Each zone step waits for the pulse to settle
                before trimming. Zones are a share of the {maxBpm} bpm max heart rate in System, LINKS, Heart rate.
              </Hint>
              <Hint>
                Near step stays within 1 km/h and 2 % of the step. Full range uses every incline and speed your treadmill
                has, up to STRIDE_FIT once you set it in System, Calibration.
              </Hint>
              <Hint>Incline trims move one deck level at a time, at most every 30 s.</Hint>
            </>
          )}
          {anyPulse && (
            <>
              <Hint>A pulse target keeps a cool-down step walking past its minutes until heart rate holds at the target for 30 s.</Hint>
              <Hint>With no heart rate reading, the cool-down step ends on its minutes.</Hint>
            </>
          )}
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
          {/* The number and its unit stay together where the line wraps. */}
          <span className="flex items-center gap-2">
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
          </span>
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
        {/* "trims" and its choices on a line of their own under the zone. */}
        <span className="flex basis-full flex-wrap items-center gap-2">
          <span>trims</span>
          <ChoiceGroup
            label={`Step ${n} heart zone trims`}
            options={ZONE_TRIMS}
            value={step.zoneTrim}
            onChange={(zoneTrim) => onChange({ zoneTrim })}
          />
          <span>within</span>
          <ChoiceGroup
            label={`Step ${n} heart zone range`}
            options={ZONE_REACHES}
            value={step.zoneReach}
            onChange={(zoneReach) => onChange({ zoneReach })}
          />
        </span>
      </div>
    </UnderStep>
    <FieldErrors id={errorId} lines={[error]} />
    </>
  );
}

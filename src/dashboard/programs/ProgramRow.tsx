import { useState, type ButtonHTMLAttributes } from "react";
import { Copy, Pencil, Play, Trash2 } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch, type Command, type FitToDeckOffer, type FitToTimeOption, type Program } from "../../ipc";
import { ButtonRow, LEAD_ROW_NARROW, LINEUP_ITEM, REST_BUTTON_NARROW } from "../lineup";
import { Joined, NeonButton, Panel } from "../ui";
import { cx, post } from "../util";
import { FitToDeckSummary } from "./FitToDeck";
import { useFitToDeck } from "./useFitToDeck";
import { describePlan, describeProgram } from "./format";

/**
 * A program's own action, named beside its icon: outlined grey, or magenta for Delete, which
 * can't be undone. An item of the actions' lineup: its words sit on the row's name line, so beside
 * FIT_TO_DECK they read level with its codename. Its padding makes its 24 px.
 */
function RowAction({ destructive = false, className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { destructive?: boolean }) {
  return (
    <button
      type="button"
      className={cx(
        LINEUP_ITEM,
        "min-h-6 rounded border px-1.5 py-1 font-mono text-[11px] font-bold uppercase leading-tight tracking-[0.12em] transition-colors disabled:opacity-30",
        destructive
          ? "border-neon-magenta/50 text-neon-magenta hover:bg-neon-magenta/15"
          : "border-white/15 text-white/70 hover:border-white/35 hover:text-white",
        className,
      )}
      {...rest}
    />
  );
}

/** An action's icon and word, on one line: the icon centred on the word, off its baseline. */
const ACTION_LINE = "flex items-baseline gap-1 [&>svg]:self-center";

/** The `program_run` a press sends: the picked length, or none to run the program as saved. */
function runCommand(id: number, minutes: number | null): Command {
  return minutes === null ? { type: "program_run", id } : { type: "program_run", id, minutes };
}

/**
 * One program on the Programs page. FIT_TO_TIME (#258) sits beside Run: Rust
 * lists the lengths the program may run at once (`snapshot.fit_to_time`),
 * the first choice runs it as saved, and the pick goes with the Run press.
 * The belt only starts on that press; the saved program never changes.
 */
export function ProgramRow({
  program: p,
  running,
  lastRun,
  connected,
  fitToDeck,
  fitToTime,
  onEdit,
  onClone,
  onDelete,
}: {
  program: Program;
  running: boolean;
  /** Rust's `snapshot.program_last_run_id` names this program (#336). */
  lastRun: boolean;
  connected: boolean;
  fitToDeck: FitToDeckOffer | null;
  fitToTime: FitToTimeOption | null;
  onEdit: () => void;
  /** Opens the editor with a copy as a new program; nothing is saved until SAVE. */
  onClone: () => void;
  /** Asks before deleting; `onConfirm` sends the delete. */
  onDelete: (onConfirm: () => void) => void;
}) {
  const [picked, setPicked] = useState<number | null>(null);
  const run = useAction();
  const remove = useAction();
  // A pick Rust no longer offers (the program was edited) falls back to the saved length.
  const minutes = picked !== null && fitToTime?.lengths.includes(picked) ? picked : null;
  const note = minutes !== null ? (fitToTime?.note.split("\n") ?? []) : [];
  const fit = useFitToDeck(fitToDeck);
  const rest = fit.button ? REST_BUTTON_NARROW : undefined;
  return (
    <Panel className={cx("@container flex flex-col gap-1.5 px-4 py-3", running && "border-neon-yellow/40")}>
      {/* The text keeps at least 12rem beside the buttons; with less room (a large Windows text
          size) the buttons wrap under it, so the name never breaks one letter per line. */}
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1 basis-48" title={describePlan(p)}>
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
            <div className="min-w-0 break-words font-digital text-sm font-bold leading-tight tracking-wider text-white">{p.name}</div>
            {/* The running row already reads Running, so the tag only marks a program at rest. */}
            {lastRun && !running && (
              <span
                className="shrink-0 rounded border border-neon-cyan/60 px-1 font-mono text-[11px] font-bold leading-tight tracking-[0.12em] text-neon-cyan"
                title="Program run last"
              >
                LAST_RUN
              </span>
            )}
          </div>
          <Joined className="font-mono text-xs text-white/60" text={describeProgram(p)} />
          {p.note && <div className="text-pretty text-xs leading-snug text-white/60">{p.note}</div>}
          <FitToDeckSummary offer={fitToDeck} />
        </div>
        {/* Run and its length on top; the program's own actions, each named, in a row under them,
            so they take no room from the text beside them. */}
        <div className="ml-auto flex max-w-full flex-col items-end gap-1.5">
          <div className="flex flex-wrap items-center justify-end gap-3">
          {fitToTime && (
            <select
              aria-label={`Length of ${p.name}`}
              title={`How long ${p.name} runs`}
              className="h-9 w-24 shrink-0 rounded border border-white/15 bg-black/40 px-1.5 font-mono text-xs text-white focus:border-neon-cyan focus:outline-none disabled:opacity-40"
              value={minutes ?? ""}
              disabled={running || run.pending}
              onChange={(e) => {
                setPicked(e.target.value === "" ? null : Number(e.target.value));
                run.reset();
              }}
            >
              <option value="">{fitToTime.saved_label}</option>
              {fitToTime.lengths.map((m) => (
                <option key={m} value={m}>
                  {m} min
                </option>
              ))}
            </select>
          )}
          <NeonButton
            tone="yellow"
            className="flex h-9 w-24 shrink-0 items-center justify-center gap-1.5"
            disabled={!connected || running || run.pending}
            title={connected ? describePlan(p) : "Connect your treadmill first"}
            onClick={() => void run.run(() => dispatch(runCommand(p.id, minutes)))}
          >
            {running ? "Running" : (
              <>
                <Play size={14} /> Run
              </>
            )}
          </NeonButton>
          </div>
          {/* A lineup (lineup.css): FIT_TO_DECK's codename and the others' words share the first line
              and its plain line the second, so every action is as tall and reads level. Without
              FIT_TO_DECK there is one line. In a narrow card (a large Windows text size) FIT_TO_DECK
              takes a row of its own and the three actions sit under it, one line tall. */}
          <ButtonRow className={cx("gap-x-1", fit.button && LEAD_ROW_NARROW)} lines={fit.button ? 2 : 1} lineGap="0px">
            {fit.button}
            <RowAction className={rest} aria-label={`Edit ${p.name}`} title={`Edit ${p.name}.`} onClick={onEdit}>
              <span className={ACTION_LINE}>
                <Pencil size={12} aria-hidden /> Edit
              </span>
            </RowAction>
            <RowAction className={rest} aria-label={`Clone ${p.name}`} title="Copy the program into the editor as a new one." onClick={onClone}>
              <span className={ACTION_LINE}>
                <Copy size={12} aria-hidden /> Copy
              </span>
            </RowAction>
            <RowAction
              destructive
              className={rest}
              aria-label={`Delete ${p.name}`}
              title={`Delete ${p.name}.`}
              disabled={remove.pending}
              onClick={() => onDelete(() => void remove.run(post({ type: "program_delete", id: p.id })))}
            >
              <span className={ACTION_LINE}>
                <Trash2 size={12} aria-hidden /> Delete
              </span>
            </RowAction>
          </ButtonRow>
        </div>
      </div>
      {note.length > 0 && !running && (
        <div className="font-mono text-xs leading-snug text-white/60" data-testid="fit-to-time-note">
          {note.map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
      )}
      {fit.status}
      <ActionStatus pending={remove.pending} error={remove.error} className="justify-end text-right" />
      <ActionStatus pending={run.pending} error={run.error} className="justify-end text-right" />
    </Panel>
  );
}

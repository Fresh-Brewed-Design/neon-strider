import { useState, type ButtonHTMLAttributes } from "react";
import { Copy, Pencil, Play, Trash2 } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch, type Command, type FitToDeckOffer, type FitToTimeOption, type Program, type ProgramTally } from "../../ipc";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow, WRAP_ITEM, WrapRow } from "../lineup";
import { Joined, NeonButton, Panel } from "../ui";
import { cx, post } from "../util";
import { FitToDeckSummary } from "./FitToDeck";
import { useFitToDeck } from "./useFitToDeck";
import { describePlan, describeProgram, describeTally } from "./format";

/**
 * A program's own action, named beside its icon: outlined grey, or magenta for Delete, which
 * can't be undone. An item of the actions' wrap row, its icon and word centred in it. Its padding
 * makes its height; 1.5rem is the least, a comfortable press.
 */
function RowAction({ destructive = false, className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { destructive?: boolean }) {
  return (
    <button
      type="button"
      className={cx(
        WRAP_ITEM,
        // text-2xs: the smallest UI text there is (11 px at 100 %).
        "min-h-6 rounded border px-1.5 py-1 font-mono text-2xs font-bold uppercase leading-tight tracking-[0.12em] transition-colors disabled:opacity-30",
        destructive
          ? "border-neon-magenta/50 text-neon-magenta hover:bg-neon-magenta/15"
          : "border-white/15 text-white/70 hover:border-white/35 hover:text-white",
        className,
      )}
      {...rest}
    />
  );
}

/** An action's icon and word, on one line: the icon (`ACTION_ICON`) centred on the word, off its baseline. */
const ACTION_LINE = "flex items-baseline gap-1";
const ACTION_ICON = "self-center";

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
  tally,
  nowMs,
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
  /** PROGRAM_TALLY (#583): the saved walks that ran the program; null for one never run. */
  tally: ProgramTally | null;
  /** The clock the tally's time since the last run is read against. */
  nowMs: number;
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
  return (
    <Panel className={cx("flex flex-col gap-1.5 px-4 py-3", running && "border-neon-yellow/40")}>
      {/* The text keeps at least 12rem beside the buttons (the side row's default); with less room
          (a large Windows text size) the buttons wrap under it and take the card's width. */}
      <SideRow>
        <div className={SIDE_TEXT} title={describePlan(p)}>
          <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
            <div className="min-w-0 break-words font-digital text-sm font-bold leading-tight tracking-wider text-white">{p.name}</div>
            {/* The running row already reads Running, so the tag only marks a program at rest. */}
            {lastRun && !running && (
              <span
                className="shrink-0 rounded border border-neon-cyan/60 px-1 font-mono text-2xs font-bold leading-tight tracking-[0.12em] text-neon-cyan"
                title="Program run last"
              >
                LAST_RUN
              </span>
            )}
          </div>
          <Joined className="font-mono text-xs text-white/60" text={describeProgram(p)} />
          {tally && (
            <div data-testid="program-tally" title={`PROGRAM_TALLY: how often ${p.name} ran, its km and how long since its last walk.`}>
              <Joined className="font-mono text-xs text-white/60" text={describeTally(tally, nowMs)} />
            </div>
          )}
          {p.note && <div className="text-pretty text-xs leading-snug text-white/60">{p.note}</div>}
          <FitToDeckSummary offer={fitToDeck} />
        </div>
        {/* Run and its length on top, FIT_TO_DECK when Rust offers it, then the program's own
            actions, each named, in a row: one block as wide as its widest row. */}
        <div className={cx(SIDE_CONTROLS, "flex flex-col gap-1.5")}>
          {/* Run and its length share the block's width in equal halves (a wrap row's items start
              from no width), one under the other once they don't fit side by side; Run's padding
              is light so its label never needs more than its half. 2.25rem tall: the card's main
              action, a larger press than the actions. */}
          <WrapRow gap="0.75rem">
          {fitToTime && (
            <select
              aria-label={`Length of ${p.name}`}
              title={`How long ${p.name} runs`}
              className="min-h-9 rounded border border-white/15 bg-black/40 px-1.5 font-mono text-xs text-white focus:border-neon-cyan focus:outline-none disabled:opacity-40"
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
            className="flex min-h-9 items-center justify-center gap-1.5 px-1.5"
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
          </WrapRow>
          {/* FIT_TO_DECK has a row of its own at every text size: a name over its plain line never
              shares a row with the one-line actions under it. */}
          {fit.button && <WrapRow>{fit.button}</WrapRow>}
          {/* Edit and Copy, then Delete, once the three don't fit one row. */}
          <WrapRow gap="0.25rem">
            <RowAction aria-label={`Edit ${p.name}`} title={`Edit ${p.name}.`} onClick={onEdit}>
              <span className={ACTION_LINE}>
                <Pencil size={12} className={ACTION_ICON} aria-hidden /> Edit
              </span>
            </RowAction>
            <RowAction aria-label={`Clone ${p.name}`} title="Copy the program into the editor as a new one." onClick={onClone}>
              <span className={ACTION_LINE}>
                <Copy size={12} className={ACTION_ICON} aria-hidden /> Copy
              </span>
            </RowAction>
            <RowAction
              destructive
              aria-label={`Delete ${p.name}`}
              title={`Delete ${p.name}.`}
              disabled={remove.pending}
              onClick={() => onDelete(() => void remove.run(post({ type: "program_delete", id: p.id })))}
            >
              <span className={ACTION_LINE}>
                <Trash2 size={12} className={ACTION_ICON} aria-hidden /> Delete
              </span>
            </RowAction>
          </WrapRow>
        </div>
      </SideRow>
      {note.length > 0 && !running && (
        <div className="font-mono text-xs leading-snug text-white/60" data-testid="fit-to-time-note">
          {note.map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
      )}
      {fit.status}
      <ActionStatus pending={remove.pending} error={remove.error} align="end" />
      <ActionStatus pending={run.pending} error={run.error} align="end" />
    </Panel>
  );
}

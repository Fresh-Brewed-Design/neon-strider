import { useState, type ReactNode } from "react";
import { Swap } from "../../components/Swap";
import {
  AlertCircle,
  ChevronDown,
  ChevronRight,
  CheckCheck,
  CheckCircle2,
  CloudUpload,
  FileDown,
  FileSearch,
  FolderOpen,
  Loader2,
  Mountain,
  Repeat,
  Trash2,
} from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import type { EchoProgram, SavedFile } from "../../ipc";
import type { MergedSession } from "../../services/sessionMerge";
import { GhostButton, Panel } from "../ui";
import { cx, TONE_TEXT } from "../util";
import { climbM, formatDuration, formatTimeOfDay, km } from "../../format";
import { programNames } from "../../services/programNames";
import { ProgramTag } from "./ProgramTag";
import { SessionScope } from "./SessionScope";


/**
 * The Strava state beside the upload icon, only where it adds something: on Strava, recording,
 * uploading, failed, or saved for a manual upload. A walk not uploaded yet shows the upload icon
 * alone, so the list doesn't repeat "not uploaded" on every row. One cell keeps the room of the
 * longest, so the delete icon beside it never moves (#454).
 */
const UPLOAD_WORDS = { uploaded: "Uploaded", live: "Recording", uploading: "Uploading", error: "Failed", saved: "Saved", none: "" };
export type UploadState = "idle" | "uploading" | "success" | "error";

function Stat({ value, unit, tone, title }: { value: ReactNode; unit: string; tone?: string; title?: string }) {
  return (
    <span className="flex items-baseline gap-1 whitespace-nowrap" title={title}>
      <span className={cx("font-digital text-sm", tone ?? "text-white")}>{value}</span>
      {unit && <span className="font-mono text-xs text-white/60">{unit}</span>}
    </span>
  );
}

/** A row's small outlined action, in the dashboard's primary cyan: never a bare text link (rule 5). */
function SmallAction({ pending = false, icon, children, ...rest }: { pending?: boolean; icon: ReactNode; children: ReactNode; onClick: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      {...rest}
      disabled={rest.disabled || pending}
      className="flex min-h-6 w-fit items-center gap-1 rounded border border-neon-cyan/60 bg-neon-cyan/5 px-1.5 font-mono text-[11px] font-bold uppercase tracking-[0.12em] text-neon-cyan transition-colors hover:bg-neon-cyan/15 disabled:opacity-30"
    >
      {pending ? <Loader2 size={12} className="animate-spin" /> : icon}
      {children}
    </button>
  );
}

function MarkUploaded({ pending, onClick }: { pending: boolean; onClick: () => void }) {
  return (
    <SmallAction pending={pending} onClick={onClick} icon={<CheckCheck size={12} />}>
      Mark as on Strava
    </SmallAction>
  );
}

function TextAction({
  icon,
  label,
  pending = false,
  disabled = false,
  active = false,
  onClick,
}: {
  icon: ReactNode;
  label: string;
  pending?: boolean;
  disabled?: boolean;
  active?: boolean;
  onClick: () => void;
}) {
  return (
    <GhostButton
      aria-label={label}
      title={label}
      disabled={disabled || pending}
      onClick={onClick}
      className={cx("flex items-center gap-1.5 border border-white/10", active && "text-neon-cyan!")}
    >
      {pending ? <Loader2 size={13} className="animate-spin" /> : icon}
      {label}
    </GhostButton>
  );
}

/**
 * One (possibly merged) session: its totals, Strava upload and delete icons,
 * and when expanded, the speed and incline chart, details, and the save, preview and ECHO buttons.
 */
export function SessionRow({
  session: s,
  expanded,
  stravaLinked,
  uploadState,
  live = false,
  error = null,
  step = null,
  note = null,
  saved = false,
  onToggle,
  onUpload,
  onSave,
  onOpenFolder,
  onMarkUploaded,
  onInspect,
  onDelete,
  onEcho,
  onOpenProgram,
}: {
  session: MergedSession;
  expanded: boolean;
  stravaLinked: boolean;
  uploadState: UploadState;
  /** The session is still being recorded, so it can't be uploaded yet. */
  live?: boolean;
  /** Why the last upload failed, in plain words. */
  error?: string | null;
  /** What the running upload is doing, for the spinner's tooltip. */
  step?: string | null;
  /** A short result for this row (upload finished, preview failed). */
  note?: { ok: boolean; text: string } | null;
  /** Saved as a file for a manual Strava upload, not yet marked as on Strava. */
  saved?: boolean;
  onToggle: () => void;
  onUpload: () => void;
  onSave: () => Promise<SavedFile>;
  onOpenFolder: () => Promise<unknown>;
  onMarkUploaded: () => Promise<unknown>;
  onInspect: () => void;
  onDelete: () => void;
  /** ECHO: save the walk as a new program (never started). */
  onEcho: () => Promise<EchoProgram>;
  /** Opens a program in the Programs editor. */
  onOpenProgram: (id: number) => void;
}) {
  const uploaded = !!s.strava_id || uploadState === "success";
  const save = useAction();
  const mark = useAction();
  const folder = useAction();
  const echo = useAction();
  const [echoId, setEchoId] = useState<number | null>(null);
  const runEcho = async () => {
    setEchoId(null);
    const p = await echo.run(onEcho, { done: (r) => `Saved ${r.name} to Programs.` });
    if (p) setEchoId(p.id);
  };
  const showSavedLine = saved && !uploaded;
  const uploadLabel = uploaded
    ? "Uploaded to Strava"
    : live
      ? "Still recording. Upload once your walk has ended."
      : uploadState === "uploading"
        ? (step ?? "Uploading to Strava…")
        : uploadState === "error"
          ? `${error ?? "Upload failed."} Click to try again.`
          : "Upload to Strava";
  // The words beside the icon, so the state reads without hovering.
  const uploadWord =
    UPLOAD_WORDS[
      uploaded
        ? "uploaded"
        : live
          ? "live"
          : uploadState === "uploading"
            ? "uploading"
            : uploadState === "error"
              ? "error"
              : showSavedLine
                ? "saved"
                : "none"
    ];
  const deleteLabel = live ? "Still recording. Delete once your walk has ended." : "Delete session";
  const markHere = expanded && save.done && showSavedLine;
  const programs = programNames(s.program_name);
  const time = formatTimeOfDay(s.start_time);
  const wpm = s.neural_ticks > 0 ? Math.round((s.neural_heat / s.neural_ticks) * 2.4) : 0;
  const rawDelta =
    s.raw_distance_meters > 0 && s.distance_meters > 0
      ? Math.round((s.raw_distance_meters / s.distance_meters - 1) * 100)
      : 0;

  return (
    <Panel className={cx("overflow-hidden", expanded && "border-neon-cyan/40")}>
      {/* The Strava and delete controls drop under the totals when the row is narrow, never over them. */}
      <div className="flex flex-wrap items-center gap-x-1 gap-y-0.5 pb-0.5 pr-2">
        <button
          type="button"
          aria-expanded={expanded}
          onClick={onToggle}
          className="flex min-w-0 flex-[1_1_16rem] items-center gap-3 px-3 py-1.5 text-left transition-colors hover:bg-white/[0.03]"
        >
          {expanded ? (
            <ChevronDown size={14} className="shrink-0 text-neon-cyan" />
          ) : (
            <ChevronRight size={14} className="shrink-0 text-white/60" />
          )}
          <span className="shrink-0 whitespace-nowrap font-mono text-xs text-white/60">{time}</span>
          {/* Wraps to a second line rather than overlapping when the row is narrow. */}
          {/* One stat line, white numbers (plain numbers away from the HUD), CLIMB in its magenta. */}
          <span className="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-3 gap-y-0.5">
            <Stat value={km(s.distance_meters)} unit="km" />
            <Stat value={formatDuration(s.duration_seconds)} unit="" />
            <Stat value={Math.round(s.calories)} unit="kcal" />
            <Stat value={s.avg_speed > 0 ? s.avg_speed.toFixed(1) : "-"} unit="km/h" />
            {/* ALTITUDE_GAIN, only for a walk that went uphill. */}
            {/* The mountain says "climbed" in the room of one glyph, so the line stays one line. */}
            {s.climb_m > 0 && (
              <Stat
                value={
                  <>
                    <Mountain size={12} aria-hidden className="mr-0.5 inline align-[-1px]" />
                    {climbM(s.climb_m)}
                  </>
                }
                unit="m"
                tone={TONE_TEXT.magenta}
                title="ALTITUDE_GAIN: metres climbed"
              />
            )}
            {/* The programs the walk ran, last, in the room the stats leave; a tag wraps under the
                one before it, and only a name longer than the room is cut short. 4rem: room for a
                short name like "Brisk" before the tags go under the stats. */}
            {programs.length > 0 && (
              <span className="flex min-w-[4rem] flex-[1_1_0] flex-wrap gap-1 self-center">
                {programs.map((name) => (
                  <ProgramTag key={name} name={name} />
                ))}
              </span>
            )}
          </span>
          {s.mergedIds.length > 1 && (
            <span
              title={`${s.mergedIds.length} sessions joined into one walk`}
              className="shrink-0 rounded border border-white/15 px-1.5 font-mono text-xs text-white/60"
            >
              ×{s.mergedIds.length}
            </span>
          )}
        </button>

        <div className="ml-auto flex shrink-0 items-center pl-3">
          {stravaLinked && (
            <GhostButton
              aria-label={uploadLabel}
              title={uploadLabel}
              disabled={uploaded || live || uploadState === "uploading"}
              onClick={onUpload}
              className={cx(
                "flex min-h-6 min-w-6 items-center gap-1.5 px-2!",
                uploaded && "text-neon-cyan! opacity-100!",
                uploadState === "error" && "text-red-400!",
              )}
            >
              {uploadState === "uploading" ? (
                <Loader2 size={15} className="animate-spin" />
              ) : uploaded ? (
                <CheckCircle2 size={15} />
              ) : uploadState === "error" ? (
                <AlertCircle size={15} />
              ) : (
                <CloudUpload size={15} />
              )}
              <Swap className="text-[11px] normal-case tracking-normal" shown={uploadWord} all={Object.values(UPLOAD_WORDS)} glitch />
            </GhostButton>
          )}
          <GhostButton
            aria-label={deleteLabel}
            title={deleteLabel}
            disabled={live}
            onClick={onDelete}
            className="ml-1 min-h-6 min-w-6 px-2! text-neon-magenta/80! hover:bg-neon-magenta/15! hover:text-neon-magenta!"
          >
            <Trash2 size={15} />
          </GhostButton>
        </div>
      </div>

      {(error || note || (showSavedLine && !markHere && !save.pending) || (mark.error && !markHere)) && (
        <div className="flex flex-col gap-1 border-t border-white/5 px-3 py-1.5">
          {uploadState !== "uploading" && error && (
            <ActionStatus error={error}>
              {stravaLinked && !live && (
                <SmallAction icon={<CloudUpload size={12} />} onClick={onUpload}>
                  Try again
                </SmallAction>
              )}
            </ActionStatus>
          )}
          {!error && note && (
            <ActionStatus error={note.ok ? null : note.text} done={note.ok ? note.text : null} />
          )}
          {/* Saved for a manual upload: the row's state says Saved; this line says what is left. */}
          {showSavedLine && !markHere && !save.pending && (
            <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 font-mono text-[11px] text-white/60">
              <span>Upload your TCX file to Strava, then press MARK AS ON STRAVA.</span>
              <span className="flex flex-wrap items-center gap-1">
                <SmallAction pending={folder.pending} icon={<FolderOpen size={12} />} onClick={() => void folder.run(onOpenFolder)}>
                  Open folder
                </SmallAction>
                <MarkUploaded pending={mark.pending} onClick={() => void mark.run(onMarkUploaded)} />
              </span>
            </div>
          )}
          {!markHere && <ActionStatus error={mark.error ?? folder.error} />}
        </div>
      )}

      {expanded && (
        <div className="border-t border-white/10 px-3 pb-3 pt-3">
          <SessionScope session={s} />
          <dl className="mt-2 flex flex-wrap gap-x-5 gap-y-1 font-mono text-xs text-white/60">
            {s.steps > 0 && <div>Steps <span className="text-white/80">{Math.floor(s.steps)}</span></div>}
            {s.avg_incline > 0 && <div>Avg incline <span className="text-white/80">{s.avg_incline.toFixed(1)}%</span></div>}
            {s.avg_heart_rate !== null && (
              <div>
                Avg heart rate <span className="text-white/80">{s.avg_heart_rate} bpm</span>
              </div>
            )}
            {s.max_heart_rate !== null && (
              <div>
                Max heart rate <span className="text-white/80">{s.max_heart_rate} bpm</span>
              </div>
            )}
            {s.avg_cadence !== null && (
              <div>
                Avg cadence <span className="text-white/80">{s.avg_cadence} spm</span>
              </div>
            )}
            {rawDelta !== 0 && (
              <div>
                Deck reported <span className="text-white/80">{km(s.raw_distance_meters)} km</span> ({rawDelta > 0 ? "+" : ""}
                {rawDelta}% before calibration)
              </div>
            )}
            {wpm > 0 && <div>Typing <span className="text-white/80">{wpm} WPM</span></div>}
            {uploaded && (
              <div className="flex items-center gap-1 text-neon-cyan">
                <CheckCircle2 size={12} aria-hidden /> On Strava
              </div>
            )}
          </dl>
          <div className="mt-3 flex flex-wrap items-start gap-x-4 gap-y-2 border-t border-white/5 pt-3">
            {!uploaded && (
              <div className="flex max-w-full flex-col items-start gap-1">
                <TextAction
                  icon={<FileDown size={13} />}
                  label="Save for Strava"
                  pending={save.pending}
                  disabled={live}
                  active={saved}
                  onClick={() =>
                    void save.run(onSave, {
                      done: (f) => `Saved ${f.file_name}. Drop your TCX file on the Strava page that opened.`,
                    })
                  }
                />
                <ActionStatus pending={save.pending && "Writing your TCX file…"} error={save.error} done={save.done} />
                {save.done && (
                  <span className="flex flex-wrap items-center gap-1">
                    <SmallAction pending={folder.pending} icon={<FolderOpen size={12} />} onClick={() => void folder.run(onOpenFolder)}>
                      Open folder
                    </SmallAction>
                    {markHere && <MarkUploaded pending={mark.pending} onClick={() => void mark.run(onMarkUploaded)} />}
                  </span>
                )}
                <ActionStatus error={folder.error ?? (markHere ? mark.error : null)} />
              </div>
            )}
            <TextAction icon={<FileSearch size={13} />} label="Preview TCX" onClick={onInspect} />
            <div className="flex max-w-full flex-col items-start gap-1">
              <TextAction
                icon={<Repeat size={13} />}
                label="ECHO"
                pending={echo.pending}
                disabled={live}
                onClick={() => void runEcho()}
              />
              <ActionStatus pending={echo.pending && "Building the ECHO program…"} error={echo.error} done={echo.done} />
              {echo.done && echoId !== null && (
                <SmallAction icon={<Repeat size={12} />} onClick={() => onOpenProgram(echoId)}>
                  Open in Programs
                </SmallAction>
              )}
            </div>
          </div>
          {live && (
            <p className="mt-1 font-mono text-[11px] text-white/55">Save for Strava and ECHO wait for your walk to end.</p>
          )}
        </div>
      )}
    </Panel>
  );
}

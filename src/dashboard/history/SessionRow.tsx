import { useState, type ReactNode } from "react";
import {
  AlertCircle,
  ChevronDown,
  ChevronRight,
  CheckCheck,
  CheckCircle2,
  CloudUpload,
  DatabaseBackup,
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
import type { EchoProgram, Program, SavedFile } from "../../ipc";
import type { MergedSession } from "../../services/sessionMerge";
import { GhostButton, Panel } from "../ui";
import { cx, TONE_TEXT } from "../util";
import { climbM, formatDuration, formatTimeOfDay, km } from "../../format";
import { runKey, runLabel, runsOf } from "../../services/programRuns";
import { useAppState } from "../../state/useAppState";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow, WrapRow } from "../lineup";
import { ProgramTag } from "./ProgramTag";
import { SessionScope } from "./SessionScope";
import type { TrimTailSetup } from "./useTrimTail";
import { fromDeviceLine } from "./sessions";


/** The backed-up marker's tooltip and accessible name. */
export const BACKED_UP = "Backed up to DATA_HAVEN.";


/*
 * The upload control shows its state as an icon alone (a tick, a spinner, an alert or the cloud),
 * with the state's word leading its tooltip and accessible name, so the stats and ALTITUDE_GAIN
 * fit one line at 100 % text; the icon's fixed size keeps the delete icon beside it in place (#454).
 */
export type UploadState = "idle" | "uploading" | "success" | "error";

/** One stat in its column of the list (session-list.css): the number, then its unit. */
function Stat({ value, unit, tone, title, className }: { value: ReactNode; unit: string; tone?: string; title?: string; className: string }) {
  return (
    <span className={cx("sr-stat flex items-baseline gap-1 whitespace-nowrap", className)} title={title}>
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
      className="flex min-h-6 w-fit items-center justify-center gap-1 rounded border border-neon-cyan/60 bg-neon-cyan/5 px-1.5 font-mono text-2xs font-bold uppercase tracking-[0.12em] text-neon-cyan transition-colors hover:bg-neon-cyan/15 disabled:opacity-30"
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
      active={active}
      className="flex items-center justify-center gap-1.5 border border-white/10"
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
const NO_PROGRAMS: Program[] = [];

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
  haven = false,
  onToggle,
  onUpload,
  onSave,
  onOpenFolder,
  onMarkUploaded,
  onInspect,
  onDelete,
  onEcho,
  onOpenProgram,
  trim,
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
  /** DATA_HAVEN backs up walks (switch on, signed in): rows show whether it holds this one. */
  haven?: boolean;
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
  /** TRIM_TAIL under the chart: offered on a row of one walk recorded here. */
  trim?: TrimTailSetup;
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
  // The icon shows the state; its word leads the tooltip and the accessible name.
  // A walk from another device goes to Strava from that device (#582); its Strava id syncs here.
  const elsewhere = s.from_device !== null;
  const uploadLabel = uploaded
    ? "Uploaded to Strava."
    : elsewhere
      ? "The device that recorded the walk sends it to Strava."
      : live
        ? "Recording. Upload once your walk has ended."
        : uploadState === "uploading"
          ? `Uploading. ${step ?? "Sending your walk to Strava…"}`
          : uploadState === "error"
            ? `Upload failed. ${error ? `${error} ` : ""}Click to try again.`
            : showSavedLine
              ? "Saved for Strava, not uploaded. Click to upload."
              : "Not uploaded. Click to upload to Strava.";
  const deleteLabel = live ? "Still recording. Delete once your walk has ended." : "Delete session";
  const markHere = expanded && save.done && showSavedLine;
  // Each program by id, named as it is now (#603), so a renamed program's walks carry its new name.
  const savedPrograms = useAppState((st) => st.programs) ?? NO_PROGRAMS;
  const programs = runsOf(s).map((run) => ({ key: runKey(run), name: runLabel(run, savedPrograms) }));
  const time = formatTimeOfDay(s.start_time);
  const wpm = s.neural_ticks > 0 ? Math.round((s.neural_heat / s.neural_ticks) * 2.4) : 0;
  const rawDelta =
    s.raw_distance_meters > 0 && s.distance_meters > 0
      ? Math.round((s.raw_distance_meters / s.distance_meters - 1) * 100)
      : 0;

  return (
    // One row of the list (session-list.css): the header's time and stats cells take the same x in
    // every row, since every row is the list's width.
    <Panel
      className={cx(
        "session-row overflow-hidden",
        s.climb_m > 0 && "has-climb",
        haven && "sr-haven",
        expanded && "border-neon-cyan/40",
      )}
    >
      <button
        type="button"
        aria-expanded={expanded}
        onClick={onToggle}
        className="session-head transition-colors hover:bg-white/[0.03]"
      >
        {/* A line of the words' text, so the chevron centres on their letters. */}
        <span className="sr-chev font-mono text-xs">
          {expanded ? (
            <ChevronDown size={14} className="inline align-middle text-neon-cyan" />
          ) : (
            <ChevronRight size={14} className="inline align-middle text-white/60" />
          )}
        </span>
        {/* One block of text lines: the actions' room and ×N at the first line's end, the time,
            then the stats as one inline grid that stays on the time's line while all five cells
            fit there, else takes the lines under it; the tags take a line of their own. */}
        <span className="sr-main">
          <span className="sr-act-room">
            {s.mergedIds.length > 1 && (
              <span
                title={`${s.mergedIds.length} sessions joined into one walk`}
                className="sr-n rounded border border-white/15 px-1.5 font-mono text-xs text-white/60"
              >
                ×{s.mergedIds.length}
              </span>
            )}
          </span>
          <span className="sr-time whitespace-nowrap font-mono text-xs text-white/60">{time}</span>
          <span className="sr-stats">
            {/* White numbers (plain numbers away from the HUD), CLIMB in its magenta. */}
            <Stat className="sr-km" value={km(s.distance_meters)} unit="km" />
            <Stat className="sr-dur" value={formatDuration(s.duration_seconds)} unit="" />
            <Stat className="sr-kcal" value={Math.round(s.calories)} unit="kcal" />
            <Stat className="sr-kmh" value={s.avg_speed > 0 ? s.avg_speed.toFixed(1) : "-"} unit="km/h" />
            {/* ALTITUDE_GAIN, only for a walk that went uphill. The mountain says "climbed" in the
                room of one glyph, centred on the digits' letters. */}
            {s.climb_m > 0 && (
              <Stat
                className="sr-climb"
                value={
                  <>
                    <Mountain size={12} aria-hidden className="mr-0.5 inline align-middle" />
                    {climbM(s.climb_m)}
                  </>
                }
                unit="m"
                tone={TONE_TEXT.magenta}
                title="ALTITUDE_GAIN: metres climbed"
              />
            )}
          </span>
          {/* The programs the walk ran, on a line of their own under the stats; a tag wraps under the
              one before it, and a long name wraps in its tag. */}
          {programs.length > 0 && (
            <span className="sr-tags flex min-w-0 flex-wrap items-baseline gap-1">
              {programs.map((p) => (
                <ProgramTag key={p.key} name={p.name} />
              ))}
            </span>
          )}
          {/* A walk DATA_HAVEN pulled from another device says where it was recorded, on a line of
              its own under the tags. */}
          {s.from_device !== null && (
            <span className="sr-device block font-mono text-xs text-white/60">{fromDeviceLine(s.from_device)}</span>
          )}
        </span>
      </button>

      {/* At the row's end on the header's first baseline, over the room the header keeps for them;
          each icon on a line of text, so it centres on the words' letters. */}
      <div className="sr-act flex items-baseline">
          {/* DATA_HAVEN's quiet marker, a database (not a cloud, so it never reads as Strava's
              upload beside it). Every row keeps its room, so the buttons after it line up. The
              button after it brings its own 0.5rem padding, so the marker sits outside the
              buttons' gap and its room is the icon alone: the stats still fit beside the time
              at 760 px. */}
          {haven && (
            <span
              role="img"
              aria-label={s.backed_up ? BACKED_UP : undefined}
              aria-hidden={s.backed_up ? undefined : true}
              title={s.backed_up ? BACKED_UP : undefined}
              className={cx("sr-mark font-mono text-xs text-neon-cyan/60", !s.backed_up && "invisible")}
            >
              <DatabaseBackup size={12} className="inline align-middle" />
            </span>
          )}
          <span className="flex items-baseline gap-1">
            {stravaLinked && (
              <button
                type="button"
                aria-label={uploadLabel}
                title={uploadLabel}
                disabled={uploaded || elsewhere || live || uploadState === "uploading"}
                onClick={onUpload}
                className={cx(
                  "rounded px-2 py-1 font-mono text-xs transition-colors",
                  uploaded
                    ? "text-neon-cyan"
                    : uploadState === "error"
                      ? "text-red-400 hover:bg-white/5"
                      : "text-white/60 hover:bg-white/5 hover:text-white disabled:opacity-30",
                )}
              >
                {uploadState === "uploading" ? (
                  <Loader2 size={15} className="inline animate-spin align-middle" />
                ) : uploaded ? (
                  <CheckCircle2 size={15} className="inline align-middle" />
                ) : uploadState === "error" ? (
                  <AlertCircle size={15} className="inline align-middle" />
                ) : (
                  <CloudUpload size={15} className="inline align-middle" />
                )}
              </button>
            )}
            <GhostButton danger aria-label={deleteLabel} title={deleteLabel} disabled={live} onClick={onDelete}>
              <Trash2 size={15} className="inline align-middle" />
            </GhostButton>
          </span>
        </div>

      {(error || note || (showSavedLine && !markHere && !save.pending) || (mark.error && !markHere)) && (
        <div className="sr-full flex flex-col gap-1 border-t border-white/5 px-3 py-1.5">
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
            // The line with its two buttons beside it, or under it as a wrap row at the full width.
            <SideRow gap="0.25rem 0.75rem" className="font-mono text-2xs text-white/60">
              <span className={SIDE_TEXT}>Upload your TCX file to Strava, then press MARK AS ON STRAVA.</span>
              <WrapRow gap="0.25rem" className={SIDE_CONTROLS}>
                <SmallAction pending={folder.pending} icon={<FolderOpen size={12} />} onClick={() => void folder.run(onOpenFolder)}>
                  Open folder
                </SmallAction>
                <MarkUploaded pending={mark.pending} onClick={() => void mark.run(onMarkUploaded)} />
              </WrapRow>
            </SideRow>
          )}
          {!markHere && <ActionStatus error={mark.error ?? folder.error} />}
        </div>
      )}

      {expanded && (
        <div className="sr-full min-w-0 border-t border-white/10 px-3 pb-3 pt-3">
          <SessionScope session={s} trim={trim} />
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
          {/* The walk's actions, each a button over its status, as wide as they are while they fit one
              line; past that they fill each line they take, every button at its action's width. */}
          <div className="mt-3 border-t border-white/5 pt-3">
          <div className="flex w-fit max-w-full flex-wrap items-start gap-x-4 gap-y-2">
            {!uploaded && (
              <div className="flex max-w-full grow flex-col gap-1">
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
                  <WrapRow gap="0.25rem">
                    <SmallAction pending={folder.pending} icon={<FolderOpen size={12} />} onClick={() => void folder.run(onOpenFolder)}>
                      Open folder
                    </SmallAction>
                    {markHere && <MarkUploaded pending={mark.pending} onClick={() => void mark.run(onMarkUploaded)} />}
                  </WrapRow>
                )}
                <ActionStatus error={folder.error ?? (markHere ? mark.error : null)} />
              </div>
            )}
            <div className="flex max-w-full grow flex-col">
              <TextAction icon={<FileSearch size={13} />} label="Preview TCX" onClick={onInspect} />
            </div>
            <div className="flex max-w-full grow flex-col gap-1">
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
          </div>
          {live && (
            <p className="mt-1 font-mono text-2xs text-white/55">Save for Strava and ECHO wait for your walk to end.</p>
          )}
        </div>
      )}
    </Panel>
  );
}

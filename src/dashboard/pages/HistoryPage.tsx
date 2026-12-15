import { useCallback, useMemo, useRef, useState } from "react";
import { Either } from "../../components/Swap";
import { invoke } from "@tauri-apps/api/core";
import { ActionStatus } from "../../components/ActionStatus";
import { errorText, useAction } from "../../components/useAction";
import { dispatch, type EchoProgram, type Program, type SavedFile } from "../../ipc";
import { SessionRepository } from "../../services/db/repositories/sessionRepository";
import { mergeSessions, type MergedSession } from "../../services/sessionMerge";
import { useAppState } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { DailyUplink } from "../DailyUplink";
import { useDailyUplink } from "../dailyUplinkText";
import { Calendar } from "../history/Calendar";
import { DeskSyncPanel } from "../history/DeskSync";
import { ProgramFilter } from "../history/Filters";
import { groupByDay, programsIn, RANGES, todayKey, totalsOf, visibleSessions, withProgram, type Range } from "../history/sessions";
import { SessionRow } from "../history/SessionRow";
import { TotalsPanel, WeeklyPanel } from "../history/Summary";
import { TcxModal } from "../history/TcxModal";
import { TodayPanel } from "../history/Today";
import { monthName, useHistoryWalks } from "../history/useHistoryWalks";
import { useSessionUploads } from "../history/useSessionUploads";
import { WallClockPanel } from "../history/WallClock";
import { WeekShapePanel } from "../history/WeekShape";
import { SIDE_TEXT, SideRow } from "../lineup";
import { GhostButton, Label, NeonButton, OptionPicker, Page, Panel } from "../ui";
import { cx } from "../util";
import { formatDate } from "../../format";

/** What each time frame's totals are called. */
const TOTALS_HEADING: Record<Range, string> = {
  "7d": "Last 7 days",
  "30d": "Last 30 days",
  "1y": "Past year",
  all: "All time",
};

/**
 * History's two tabs. WALKS is the page most visits want (the walk just done), so it opens on
 * WALKS every time; PATTERNS holds the cards that read across weeks, and the calendar, whose
 * pick lists that day's walks on WALKS.
 */
export type HistoryTab = "walks" | "patterns";
const HISTORY_TABS: readonly { id: HistoryTab; label: string }[] = [
  { id: "walks", label: "Walks" },
  { id: "patterns", label: "Patterns" },
];

/** Until the first snapshot: one constant, so it never reads as a change. */
const NO_IDS: number[] = [];
const NO_PROGRAMS: Program[] = [];

export function HistoryPage() {
  const refreshTrigger = useTreadmillStore((s) => s.historyRefreshTrigger);
  const thresholdMinutes = useTreadmillStore((s) => s.sessionMergeThresholdMinutes);
  const confirm = useTreadmillStore((s) => s.confirm);
  const openProgram = useTreadmillStore((s) => s.openProgram);
  const activeSessionId = useAppState((s) => s.session.active_id);
  const haven = useAppState((s) => s.data_haven?.backup != null) ?? false;
  const weekly = useAppState((s) => s.weekly);
  const deskSync = useAppState((s) => s.desk_sync);
  const wallClock = useAppState((s) => s.wall_clock);
  const todayTimeline = useAppState((s) => s.today_timeline);
  const savedIds = useAppState((s) => s.strava.saved_session_ids) ?? NO_IDS;
  const savedPrograms = useAppState((s) => s.programs) ?? NO_PROGRAMS;
  const strava = useAppState((s) => s.strava);
  const uplink = useDailyUplink(strava);

  const [reloads, setReloads] = useState(0);
  const [range, setRange] = useState<Range>("7d");
  const [day, setDay] = useState<string | null>(null);
  // The program the list is narrowed to: view state, like the open page or the chosen day.
  const [pickedProgram, setProgram] = useState<string | null>(null);
  const [tab, setTab] = useState<HistoryTab>("walks");
  const body = useRef<HTMLDivElement>(null);
  const [openId, setOpenId] = useState<number | null>(null);
  const [tcx, setTcx] = useState<{ session: MergedSession; text: string } | null>(null);
  const exportAction = useAction();
  const reload = useCallback(() => setReloads((n) => n + 1), []);
  const uploads = useSessionUploads(reload);

  const walks = useHistoryWalks(range, day, `${refreshTrigger}:${reloads}:${thresholdMinutes}`);
  const { raw, stats, loadError, older } = walks;

  // Newest first.
  const sessions = useMemo(() => (raw ? mergeSessions(raw, thresholdMinutes).reverse() : null), [raw, thresholdMinutes]);
  const byDay = useMemo(() => new Map((stats?.meters_by_day ?? []).map((d) => [d.day, d.meters])), [stats]);
  // The programs the listed walks ran, by id and named as they are now (#603); one stays offered
  // while any walk still holds it.
  const programs = useMemo(() => programsIn(sessions ?? [], savedPrograms), [sessions, savedPrograms]);
  const picked = programs.find((p) => p.key === pickedProgram) ?? null;
  const program = picked?.key ?? null;
  const visible = useMemo(
    () => withProgram(visibleSessions(sessions ?? [], range, day), program),
    [sessions, range, day, program],
  );
  // Rust sums every walk of a time frame; narrowed to a program, the totals are the listed walks'.
  const totals = program ? totalsOf(visible) : (stats?.totals ?? null);
  const totalsNote =
    program && walks.olderToLoad ? `Totals count the walks listed back to ${monthName(walks.loadedFrom)}.` : null;
  const groups = useMemo(() => groupByDay(visible), [visible]);

  const inspect = async (session: MergedSession, row: number) => {
    try {
      const text = await invoke<string>("strava_tcx_preview", { sessionIds: session.mergedIds });
      setTcx({ session, text });
    } catch (e) {
      uploads.setNote(row, { ok: false, text: `Preview failed: ${errorText(e)}` });
    }
  };

  const remove = (session: MergedSession, row: number) => {
    const n = session.mergedIds.length;
    confirm({
      title: "Delete session",
      confirmLabel: "Delete",
      tone: "danger",
      message: `Delete ${n > 1 ? `${n} joined records` : "your session"} from the local archive? Deleted sessions can't be restored.`,
      onConfirm: async () => {
        try {
          for (const id of session.mergedIds) await SessionRepository.deleteSession(id);
        } catch (e) {
          uploads.setNote(row, { ok: false, text: `Delete failed: ${errorText(e)}` });
        }
        if (openId === session.id) setOpenId(null);
        reload();
      },
    });
  };

  // Always every saved session, whatever time frame is showing.
  const exportCsv = () =>
    void exportAction.run(() => invoke<string>("export_sessions_csv"), {
      done: (path) => `Exported sessions to ${path}`,
    });

  // Nothing was ever recorded: the page leads with that, and the cards of zeros stay out.
  const nothingYet = sessions !== null && sessions.length === 0 && stats !== null && stats.oldest_start_ms == null && !loadError;
  // The totals' heading names the time frame or day; the session list under it says it once there.
  const totalsHeading = day ? formatDate(new Date(`${day}T00:00:00`).getTime()) : (TOTALS_HEADING[range] ?? "");

  const choose = (next: HistoryTab) => {
    setTab(next);
    // A new tab starts at its top, not where the last one was scrolled to.
    const scroller = body.current?.closest(".dash-page-body");
    if (scroller) scroller.scrollTop = 0;
  };
  // A day picked in the calendar lists its walks, so the pick opens WALKS.
  const pickDay = (next: string | null) => {
    setDay(next);
    if (next) choose("walks");
  };
  // With nothing ever walked there is one short page, so no tabs: the line, and any desk-day cards.
  const showWalks = nothingYet || tab === "walks";
  const showPatterns = nothingYet || tab === "patterns";

  const tabs = (
    <OptionPicker
      label="History views"
      className="flex flex-wrap overflow-hidden rounded border border-white/10"
      options={HISTORY_TABS.map((t) => ({ value: t.id, label: t.label }))}
      value={tab}
      onChange={choose}
      optionClassName={(active) =>
        cx(
          "px-2.5 py-1 font-mono text-2xs font-bold uppercase tracking-[0.12em] transition-colors",
          active ? "bg-neon-cyan/15 text-neon-cyan" : "text-white/60 hover:bg-white/5 hover:text-white",
        )
      }
    />
  );

  // The time frame tabs change the totals and the session list, so they sit on the totals, right
  // over the list; the weeks, DESK_SYNC, WALL_CLOCK, WEEK_SHAPE and the calendar never change with them.
  const picker = (
    <OptionPicker
      label="Time frame"
      className="flex flex-wrap overflow-hidden rounded border border-white/10"
      options={RANGES.map((r) => ({ value: r.id, label: r.label }))}
      value={day ? null : range}
      onChange={(next) => {
        setRange(next);
        setDay(null);
      }}
      optionClassName={(active) =>
        cx(
          "px-2.5 py-1 font-mono text-2xs font-bold uppercase tracking-[0.12em] transition-colors",
          active ? "bg-neon-cyan/15 text-neon-cyan" : "text-white/60 hover:bg-white/5 hover:text-white",
        )
      }
    />
  );

  return (
    <Page
      codename="SESSION_ARCHIVE"
      title="History"
      actions={
        <div className="flex flex-wrap items-center justify-end gap-2">
        {!nothingYet && tabs}
        <NeonButton
          // The xs line, 0.3125rem padding and the border: 1.75rem tall, the height it always had.
          className="px-3 py-1.25"
          onClick={exportCsv}
          // With no walks saved there is nothing to export.
          disabled={exportAction.pending || nothingYet}
          title={nothingYet ? "No walks to export yet." : "Saves every session to a CSV file in Downloads, whatever time frame shows"}
        >
          <Either on={exportAction.pending} yes="Exporting…" no="Export CSV" glitch />
        </NeonButton>
        </div>
      }
    >
      <div ref={body} className="flex flex-col gap-3">
        <ActionStatus
          pending={exportAction.pending && "Exporting every session…"}
          error={exportAction.error && `Could not export sessions: ${exportAction.error}`}
          done={exportAction.done}
        />
        {nothingYet && (
          <Panel className="p-4 text-center" >
            <p className="font-mono text-xs text-white/80" data-testid="history-empty">
              No walks yet. ENGAGE on Live or run a program to record one.
            </p>
          </Panel>
        )}
        {showWalks && weekly && !nothingYet && <WeeklyPanel weekly={weekly} />}
        {/* Today's strip from the snapshot, or the strip of the day picked in the calendar. */}
        {showWalks && <TodayPanel timeline={todayTimeline} day={day} />}
        {showPatterns && deskSync && (!nothingYet || deskSync.desk_days > 0) && <DeskSyncPanel sync={deskSync} />}
        {showPatterns && wallClock && (!nothingYet || wallClock.desk_days > 0) && <WallClockPanel clock={wallClock} />}
        {/* Beside WALL_CLOCK's hours: the usual km by weekday, read again when a walk is saved or deleted. */}
        {showPatterns && <WeekShapePanel refresh={String(refreshTrigger)} hideEmpty={nothingYet} />}

        {showPatterns && !nothingYet && (
          <Panel className="p-3">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-x-3">
              <Label>Past year</Label>
              <span className="font-mono text-xs text-white/60">Click a day to list its walks</span>
            </div>
            <Calendar metersByDay={byDay} selected={day} onSelect={pickDay} />
          </Panel>
        )}

        {showWalks && !nothingYet && (
          <TotalsPanel heading={totalsHeading} totals={totals} picker={picker} program={picked?.label ?? null} note={totalsNote} />
        )}

        {showWalks && !nothingYet && (
        <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
          <Label>Sessions</Label>
          {/* The clear button and the program select, one height on their line; a large text size
              wraps the select under the clear button. */}
          {(day || programs.length > 0) && (
            <div className="flex min-w-0 flex-wrap items-stretch gap-x-2 gap-y-1">
              {day && (
                <GhostButton onClick={() => setDay(null)} className="border border-white/15">
                  Clear day filter
                </GhostButton>
              )}
              {/* "All walks", the select's first option, clears the program filter. */}
              {programs.length > 0 && <ProgramFilter picks={programs} value={program} onChange={setProgram} />}
            </div>
          )}
        </div>
        )}

        {!showWalks ? null : loadError ? (
          <p className="py-6 text-center font-mono text-xs text-red-400">Could not load sessions: {loadError}</p>
        ) : !sessions || walks.dayLoading ? (
          <p className="py-6 text-center font-mono text-xs text-white/60">Loading sessions…</p>
        ) : nothingYet ? null : groups.length === 0 ? (
          <p className="py-6 text-center font-mono text-xs text-white/60">
            {picked ? `No ${picked.label} walks in the chosen time frame.` : "No sessions in the chosen time frame."}
          </p>
        ) : (
          // One grid for every day's rows (history/session-list.css): their columns are shared.
          <div className="session-list-box">
          <div data-testid="session-list" className="session-list gap-y-3">
          {groups.map((g) => (
            <section key={g.key} className="session-list grid-cols-subgrid gap-y-1.5">
              {/* Today's heading carries DAILY_UPLINK while a Strava account is linked, like the rows' upload buttons. */}
              {strava?.connected && g.key === todayKey() ? (
                // The heading sits on UPLINK TODAY's words' baseline; the button and its line end at
                // the list's edge, or go under the heading at the full width once they don't fit.
                <SideRow align="baseline" gap="0.25rem 0.75rem" className="px-1">
                  <h2 className={cx(SIDE_TEXT, "font-mono text-xs font-bold tracking-[0.08em] text-white/60")}>{g.heading}</h2>
                  <DailyUplink strava={strava} action={uplink} compact onDone={reload} />
                </SideRow>
              ) : (
                <h2 className="px-1 font-mono text-xs font-bold tracking-[0.08em] text-white/60">{g.heading}</h2>
              )}
              {g.items.map((s) => {
                const row = s.id ?? 0;
                const up = uploads.rowUpload(s, row);
                return (
                  <SessionRow
                    key={row}
                    session={s}
                    expanded={openId === s.id}
                    stravaLinked={uploads.stravaConnected}
                    uploadState={up.state}
                    error={up.error}
                    step={up.step}
                    note={uploads.noteFor(row)}
                    saved={s.mergedIds.some((id) => savedIds.includes(id))}
                    haven={haven}
                    live={activeSessionId != null && s.mergedIds.includes(activeSessionId)}
                    onToggle={() => setOpenId(openId === s.id ? null : (s.id ?? null))}
                    onUpload={() => uploads.upload(s, row)}
                    onSave={() => invoke<SavedFile>("strava_save_for_strava", { sessionIds: s.mergedIds })}
                    onOpenFolder={() => dispatch({ type: "strava_open_save_folder" })}
                    onMarkUploaded={async () => {
                      await dispatch({ type: "strava_mark_uploaded", session_ids: s.mergedIds });
                      reload();
                    }}
                    onInspect={() => void inspect(s, row)}
                    onDelete={() => remove(s, row)}
                    onEcho={() => invoke<EchoProgram>("program_from_session", { sessionIds: s.mergedIds })}
                    onOpenProgram={openProgram}
                  />
                );
              })}
            </section>
          ))}
          </div>
          </div>
        )}

        {showWalks && sessions && (walks.olderToLoad || older.pending || older.done || older.error) && (
          <div data-testid="history-older" className="flex flex-col items-start gap-1.5 pt-1">
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
              {walks.olderToLoad && (
                <GhostButton onClick={walks.loadOlder} disabled={older.pending} className="border border-white/15">
                  Load older walks
                </GhostButton>
              )}
              <span className="font-mono text-xs text-white/60">
                Walks listed back to {monthName(walks.loadedFrom)}.
              </span>
            </div>
            <ActionStatus
              pending={older.pending && "Loading older walks…"}
              error={older.error && `Could not load older walks: ${older.error}`}
              done={older.done}
            />
          </div>
        )}
      </div>

      {tcx && <TcxModal session={tcx.session} tcx={tcx.text} onClose={() => setTcx(null)} />}
    </Page>
  );
}

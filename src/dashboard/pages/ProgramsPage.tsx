import { useState } from "react";
import { Plus } from "lucide-react";
import type { Program } from "../../ipc";
import { useAppSnapshot } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { ActiveProgramCard } from "../programs/ActiveProgramCard";
import { NEW_PROGRAM, toClone, toDraft, type Draft } from "../programs/draft";
import { ProgramEditor } from "../programs/ProgramEditor";
import { ProgramRow } from "../programs/ProgramRow";
import { NeonButton, Page, Panel, Waiting } from "../ui";
import { linkState, linkView, linkViews } from "../../state/linkStatus";
import type { AppSnapshot } from "../../ipc";
import { StatusPill } from "../StatusPill";
import { openLinkDialog } from "../util";

/**
 * Why Run is off while no treadmill is linked: the link's pill and line as Live shows them
 * (NO_CARRIER, "Treadmill offline."), with the dashboard's own CONNECT. It only links; it never
 * starts the belt.
 */
function OfflineLine({ s, linking }: { s: AppSnapshot; linking: boolean }) {
  const view = linkView(s.connection, s.platform.settings);
  return (
    <div className="flex min-h-8 flex-wrap items-center gap-x-3 gap-y-1 px-1" data-testid="programs-offline">
      <StatusPill tone={view.tone} label={view.label} labels={linkViews(s.connection).map((v) => v.label)} title={view.title} className="shrink-0" />
      <span className="min-w-0 flex-1 basis-32 font-mono text-xs text-white/60">{view.headline}</span>
      {!linking && (
        <NeonButton className="h-8 shrink-0 px-4" onClick={openLinkDialog}>
          Connect
        </NeonButton>
      )}
    </div>
  );
}

export function ProgramsPage() {
  const s = useAppSnapshot();
  const confirm = useTreadmillStore((st) => st.confirm);
  const programRequest = useTreadmillStore((st) => st.programRequest);
  const clearProgramRequest = useTreadmillStore((st) => st.clearProgramRequest);
  const [picked, setPicked] = useState<Draft | null>(null);

  if (!s) return <Waiting />;
  // A program asked for from History (ECHO) opens in the editor once the snapshot has it.
  const requested = picked === null && programRequest !== null ? s.programs.find((p) => p.id === programRequest) : undefined;
  const editing = picked ?? (requested ? toDraft(requested) : null);
  const closeEditor = () => {
    setPicked(null);
    clearProgramRequest();
  };
  const runningId = s.active_program?.program_id;
  const state = linkState(s.connection).state;
  const linking = state === "connecting" || state === "scanning";

  // The row deletes on Confirm, so a refusal shows under its own Delete button.
  const remove = (p: Program, onConfirm: () => void) =>
    confirm({
      title: "Delete program",
      confirmLabel: "Delete",
      tone: "danger",
      message: `Delete "${p.name}"? A deleted program can't be restored.`,
      onConfirm,
    });

  return (
    <Page
      codename="ROUTINE_LIBRARY"
      title="Programs"
      actions={
        !editing && (
          <NeonButton className="flex h-8 items-center gap-1.5 px-3" onClick={() => setPicked(NEW_PROGRAM)}>
            <Plus size={14} /> New
          </NeonButton>
        )
      }
    >
      <div className="flex flex-col gap-3">
        <ActiveProgramCard />

        {editing ? (
          <ProgramEditor key={`${editing.id}:${editing.from ?? 0}`} initial={editing} onDone={closeEditor} />
        ) : s.programs.length === 0 ? (
          <Panel className="flex flex-col items-center gap-3 p-6 text-center">
            <div className="flex flex-col gap-1 font-mono text-xs text-white/55" data-testid="programs-empty">
              <p>No programs yet.</p>
              <p>Use New to build a program or ECHO on History to turn a walk into a program.</p>
            </div>
            <NeonButton className="flex h-8 items-center gap-1.5 px-3" onClick={() => setPicked(NEW_PROGRAM)}>
              <Plus size={14} /> New
            </NeonButton>
          </Panel>
        ) : (
          <ul className="flex flex-col gap-2">
            {!s.connection.connected && (
              <li>
                <OfflineLine s={s} linking={linking} />
              </li>
            )}
            {s.programs.map((p) => {
              const running = p.id === runningId;
              return (
                <li key={p.id}>
                  <ProgramRow
                    program={p}
                    running={running}
                    lastRun={p.id === s.program_last_run_id}
                    connected={s.connection.connected}
                    fitToDeck={s.fit_to_deck.find((o) => o.program_id === p.id) ?? null}
                    fitToTime={s.fit_to_time.find((o) => o.program_id === p.id) ?? null}
                    onEdit={() => setPicked(toDraft(p))}
                    onClone={() => setPicked(toClone(p))}
                    onDelete={(onConfirm) => remove(p, onConfirm)}
                  />
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </Page>
  );
}

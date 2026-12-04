import { Check, Clipboard, FileText } from "lucide-react";
import { Either } from "../../components/Swap";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import type { MergedSession } from "../../services/sessionMerge";
import { GhostButton, Label } from "../ui";
import { DialogFrame } from "../DialogFrame";
import { useDialog } from "../useDialog";
import { cx } from "../util";
import { formatDate, formatTimeOfDay } from "../../format";

/** Read-only look at the TCX that would be uploaded, for checking distances before a Strava upload. */
export function TcxModal({ session, tcx, onClose }: { session: MergedSession; tcx: string; onClose: () => void }) {
  const copyAction = useAction();
  const boxRef = useDialog(true, onClose);

  const copy = () =>
    copyAction.run(
      async () => {
        try {
          await navigator.clipboard.writeText(tcx);
        } catch (e) {
          console.error("[history] copy failed", e);
          throw new Error("The clipboard refused the TCX.");
        }
      },
      { done: "TCX copied to the clipboard." },
    );

  const start = new Date(session.start_time);
  const stats: [string, string][] = [
    ["Trackpoints", String(tcx.split("<Trackpoint>").length - 1)],
    ["Duration", `${Math.floor(session.duration_seconds / 60)} min`],
    ["Distance", `${session.distance_meters.toFixed(1)} m`],
    ["Payload", `${(tcx.length / 1024).toFixed(1)} KB`],
  ];

  return (
    <DialogFrame
      boxRef={boxRef}
      titleId="tcx-title"
      icon={FileText}
      title="TCX preview"
      subline={
        <>
          {formatDate(start.getTime())} <span className="whitespace-nowrap">{formatTimeOfDay(start.getTime())}</span>
        </>
      }
      size="xl"
      tall
      z="z-[200]"
      onClose={onClose}
      headerActions={
        <div className="flex min-w-0 flex-col items-end gap-1">
          <GhostButton
            onClick={copy}
            disabled={copyAction.pending}
            className={cx("flex items-center gap-1.5 border border-white/15", copyAction.done && "text-neon-cyan")}
          >
            {copyAction.done ? <Check size={14} /> : <Clipboard size={14} />}
            <Either on={Boolean(copyAction.done)} yes="Copied" no="Copy" glitch />
          </GhostButton>
          <ActionStatus error={copyAction.error} done={copyAction.done} align="end" className="max-w-[16rem]" />
        </div>
      }
      bodyClassName="flex flex-col"
    >
      {/* The four stats share two lines (name, value), so a wrapped name keeps every value level;
          one row while each gets 6rem (its label and a value like 12h 30m, as History's totals),
          else two by two or one a row. */}
      <dl className="lineup shrink-0 grid-cols-[repeat(auto-fit,minmax(min(100%,6rem),1fr))] gap-x-3 border-b border-white/10 px-4 py-3 [--line-gap:0]">
        {stats.map(([k, v]) => (
          <div key={k} className="lineup-item">
            <dt><Label>{k}</Label></dt>
            <dd className="font-digital text-sm text-white">{v}</dd>
          </div>
        ))}
      </dl>
      {/* At least 10rem (a dozen lines of the file) at any text size: past that the whole body scrolls. */}
      <pre className="min-h-40 flex-1 select-text overflow-auto whitespace-pre-wrap break-all p-4 font-mono text-xs leading-relaxed text-white/60">
        {tcx}
      </pre>
    </DialogFrame>
  );
}

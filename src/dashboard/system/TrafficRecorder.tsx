import { Circle } from "lucide-react";
import { dispatch } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { Hint } from "../ui";
import { OutlineButton, Toggle } from "./fields";
import { trafficSummary } from "./traffic";

/**
 * Diagnostics: record every packet to and from the treadmill to a file
 * (`snapshot.traffic`, Rust's `traffic.rs`). It only listens, so it sits
 * outside Developer tools.
 */
export function TrafficRecorder() {
  const t = useAppSnapshot()?.traffic;
  const record = useAction();
  const folder = useAction();
  if (!t) return null;

  const openFolder = () => void folder.run(() => dispatch({ type: "traffic_open_folder" }));
  const saved = !t.recording && t.file_path !== null;

  return (
    <div>
      <Toggle
        label="TRAFFIC_TAP: Record treadmill traffic"
        description="Saves every packet to and from your treadmill in the log folder."
        hint={["Each packet is saved with a timestamp.", "TRAFFIC_TAP only listens and starts off at every launch.", "A recording stops by itself after 4 hours or 20 MB."]}
        checked={t.recording}
        onChange={(on) => void record.run(() => dispatch({ type: "traffic_record", on }))}
      />
      {record.pending || record.error ? (
        <ActionStatus
          pending={record.pending}
          error={record.error && `Could not ${t.recording ? "stop" : "start"} the recording: ${record.error}`}
          className="mt-1"
        />
      ) : t.recording ? (
        <p role="status" className="mt-1 flex min-w-0 flex-wrap items-center gap-x-3 font-mono text-[11px] leading-relaxed">
          <span className="flex items-center gap-1.5 text-neon-cyan">
            <Circle size={8} aria-hidden className="shrink-0 animate-pulse fill-current" />
            Recording · {trafficSummary(t)}
          </span>
          <span className="min-w-0 break-all text-white/60">{t.file_name}</span>
        </p>
      ) : (
        saved && (
          <ActionStatus done={`Saved · ${trafficSummary(t)}`} className="mt-1">
            <OutlineButton onClick={openFolder}>Open folder</OutlineButton>
          </ActionStatus>
        )
      )}
      {saved && (
        <>
          <Hint className="mt-0.5 break-all">{t.file_path}</Hint>
          {t.stop_reason && <p className="mt-0.5 font-mono text-[11px] leading-relaxed text-neon-yellow">{t.stop_reason}</p>}
        </>
      )}
      <ActionStatus pending={folder.pending} error={folder.error && `Could not open the folder: ${folder.error}`} className="mt-1" />
    </div>
  );
}

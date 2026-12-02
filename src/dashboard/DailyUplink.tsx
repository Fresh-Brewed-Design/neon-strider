import { useEffect } from "react";
import { CloudUpload, Loader2 } from "lucide-react";
import { ActionStatus } from "../components/ActionStatus";
import type { BackendAction } from "../components/useAction";
import type { StravaSnapshot } from "../ipc";
import { dailyUplinkLine } from "./dailyUplinkText";
import { activityText } from "./stravaStatus";
import { SIDE_CONTROLS } from "./lineup";
import { Hint, NeonButton } from "./ui";
import { cx, post } from "./util";

/** The button's tooltip: what a press does, in plain words. */
export const DAILY_UPLINK_TITLE = "Uploads today's walks not on Strava yet as one activity.";

/**
 * One of the Strava actions (SYNC NOW, SAVE FOR STRAVA, UPLINK TODAY): its button over its line.
 * The actions wrap by themselves and fill their row; 12rem is the narrowest an action's line gets
 * beside another (the side row's text minimum: a few words a line), never a label's width.
 */
export const STRAVA_ACTION = "flex min-w-0 flex-[1_1_12rem] flex-col items-start gap-1.5";

/**
 * UPLINK TODAY: today's walks not on Strava yet, uploaded now as one activity
 * (the daily rollup on demand). DAILY_UPLINK is the rollup's own switch, so the
 * button has its own name. Rust owns what goes up and why the button is
 * off; progress and the result show under the button. `onDone` runs after a
 * good result (History reloads its rows).
 */
export function DailyUplink({
  strava,
  action,
  compact = false,
  onDone,
}: {
  strava: StravaSnapshot;
  action: BackendAction;
  /** History's smaller button beside the day heading. */
  compact?: boolean;
  onDone?: () => void;
}) {
  const today = strava.today;
  const working = action.pending;
  const ready = today.blocked === null && !strava.syncing && !working;

  useEffect(() => {
    if (action.done) onDone?.();
  }, [action.done, onDone]);

  return (
    // Compact, it is the controls of History's day heading (a side row): beside the heading at its
    // own width, its lines ending at the card's edge, or under it at the full width.
    // Otherwise it is one of System's Strava actions (STRAVA_ACTION).
    <div className={cx(compact ? cx("flex flex-col gap-1.5", SIDE_CONTROLS, "text-right") : STRAVA_ACTION)} data-testid="daily-uplink">
      <NeonButton
        disabled={!ready}
        title={DAILY_UPLINK_TITLE}
        aria-label={`UPLINK TODAY: ${DAILY_UPLINK_TITLE}`}
        onClick={() => void action.run(post({ type: "strava_upload_today" }))}
        // The words on the button's baseline (the icon centred on them), so a heading beside it
        // sits on its words' line. Compact, the 0.3125rem padding, the xs line and the border make
        // it 1.75rem tall, the height it always had.
        className={cx("flex shrink-0 items-baseline justify-center gap-2", compact ? "px-2.5 py-1.25" : "px-3 py-2")}
      >
        {working ? <Loader2 size={14} className="animate-spin self-center" /> : <CloudUpload size={14} className="self-center" />}
        {working ? "Uploading…" : "UPLINK TODAY"}
      </NeonButton>
      {!working && <Hint data-testid="daily-uplink-line">{dailyUplinkLine(today)}</Hint>}
      {!working && today.blocked === null && today.note && <Hint>{today.note}</Hint>}
      <ActionStatus
        pending={working && (activityText(strava.activity) ?? "Uploading today…")}
        error={action.error}
        done={action.done}
      />
    </div>
  );
}

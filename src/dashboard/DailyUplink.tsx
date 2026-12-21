import { useEffect } from "react";
import "./system/strava/strava-actions.css";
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

/** One of System's Strava actions (strava-actions.css): a button over its line. */
export const STRAVA_ACTION = "strava-action";

/**
 * UPLINK TODAY: today's walks not on Strava yet, uploaded now as one activity
 * (the daily rollup on demand). DAILY_UPLINK is the rollup's own switch, so the
 * button has its own name. Rust owns what goes up and why the button is
 * off; progress and the result show under the button. `onDone` runs after a
 * good result (History reloads its rows).
 *
 * Compact (History's Today heading), the button only shows while it can do something, or while
 * a press's progress or result shows under it. With nothing to send (today's walks already on
 * Strava, a walk running), Rust's reason stands alone beside the heading, so a greyed-out button
 * doesn't push the walks down the page.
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
  const shown = !compact || today.blocked === null || working || Boolean(action.done) || Boolean(action.error);

  useEffect(() => {
    if (action.done) onDone?.();
  }, [action.done, onDone]);

  return (
    // Compact, it is the controls of History's day heading (a side row): beside the heading at its
    // own width, its lines ending at the card's edge, or under it at the full width.
    // Otherwise it is one of System's Strava actions (STRAVA_ACTION).
    <div className={cx(compact ? cx("flex flex-col gap-1.5", SIDE_CONTROLS, "text-right") : STRAVA_ACTION)} data-testid="daily-uplink">
      {shown && (
        <NeonButton
          disabled={!ready}
          title={DAILY_UPLINK_TITLE}
          aria-label={`UPLINK TODAY: ${DAILY_UPLINK_TITLE}`}
          onClick={() => void action.run(post({ type: "strava_upload_today" }))}
          // The words on the button's baseline (the icon centred on them), so a heading beside it
          // sits on its words' line. Compact, the 0.3125rem padding, the xs line and the border make
          // it 1.75rem tall, the height it always had.
          className={cx("flex shrink-0 items-baseline justify-center gap-2", compact ? "px-2.5 py-1.25" : "strava-action-button px-3 py-2")}
        >
          {working ? <Loader2 size={14} className="animate-spin self-center" /> : <CloudUpload size={14} className="self-center" />}
          {working ? "Uploading…" : "UPLINK TODAY"}
        </NeonButton>
      )}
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

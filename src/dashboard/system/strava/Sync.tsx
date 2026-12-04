import { useState } from "react";
import { Either } from "../../../components/Swap";
import { invoke } from "@tauri-apps/api/core";
import { AlertCircle, FileDown, FolderOpen, Loader2, RefreshCw } from "lucide-react";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction, useBackendAction, type BackendAction } from "../../../components/useAction";
import type { SavedFile, StravaSnapshot } from "../../../ipc";
import { systemLabel } from "../../../names";
import { DailyUplink, STRAVA_ACTION } from "../../DailyUplink";
import { activityText as describeActivity } from "../../stravaStatus";
import { useDailyUplink } from "../../dailyUplinkText";
import { WrapRow } from "../../lineup";
import { Hint, Label, NeonButton } from "../../ui";
import { cx, post } from "../../util";
import { dayTimeText } from "../dates";
import { INPUT_CLASS, OutlineButton, Toggle } from "../fields";

const HH_MM = /^([01]\d|2[0-3]):[0-5]\d$/;


/** Rust's reason, one sentence per line ("strava.com/settings/api." keeps its dots). */
function sentences(text: string): string[] {
  return text.split(/(?<=[.!?])\s+/).filter(Boolean);
}

/**
 * Auto-sync and the daily rollup, with the time the rollup goes up. A paused or
 * backing-off auto-sync says why right under its switch, with RETRY NOW
 * (`retry`, shared with the sync block so its result shows only here).
 */
export function AutoSyncOptions({
  strava,
  retry,
  busy,
}: {
  strava: StravaSnapshot;
  retry: BackendAction;
  /** Rust is syncing or waiting for the browser login. */
  busy: boolean;
}) {
  const [timeDraft, setTimeDraft] = useState<string | null>(null);
  const toggles = useAction();
  const { activity } = strava;
  const stalled = activity.state === "backing_off" || activity.state === "paused";
  const stallText = describeActivity(activity);

  const changeShiftEnd = (value: string) => {
    setTimeDraft(value);
    // The time input reports "" while it is being cleared; only complete times are sent.
    if (HH_MM.test(value)) {
      void toggles.run(post({ type: "strava_set_daily_rollup", enabled: strava.daily_rollup, shift_end: value }));
    }
  };

  return (
    <div className="flex flex-col gap-4 border-t border-white/10 pt-4">
      {/* The switch and why it is stalled, closer together than the switches are to each other. */}
      <div className="flex flex-col gap-2">
        <Toggle
          label="Auto-sync"
          tag={activity.state === "paused" ? <span className="text-red-400">Paused</span> : undefined}
          paused={activity.state === "paused"}
          description="Uploads finished walks in the background, even with the dashboard closed."
          hint="Walks that ended before auto-sync was on stay manual, in History."
          checked={strava.auto_sync}
          onChange={(v) => void toggles.run(post({ type: "strava_set_auto_sync", enabled: v }))}
        />
        {(stalled || retry.pending || retry.error || retry.done) && (
          <div className="flex flex-col gap-1">
            {stalled && !retry.pending ? (
              <>
                <div role="alert" className="flex min-w-0 items-start gap-1.5 font-mono text-2xs leading-relaxed text-red-400">
                  <AlertCircle size={12} className="mt-0.5 shrink-0" />
                  <span className="min-w-0 break-words">
                    {sentences(stallText ?? "").map((line) => (
                      <span key={line} className="block">
                        {line}
                      </span>
                    ))}
                  </span>
                </div>
                {/* As wide as its buttons while they fit one line; past that one under the other at
                    the whole width. */}
                <WrapRow gap="0.5rem" className="w-fit max-w-full font-mono text-2xs">
                  <OutlineButton onClick={() => void retry.run(post({ type: "strava_retry_now" }))} disabled={busy}>
                    Retry now
                  </OutlineButton>
                  {activity.state === "paused" && <ApiSettingsLink />}
                </WrapRow>
              </>
            ) : (
              <ActionStatus
                pending={retry.pending && (describeActivity(activity) ?? "Retrying…")}
                error={retry.error}
                done={retry.done}
              />
            )}
          </div>
        )}
      </div>
      <Toggle
        label={systemLabel("DAILY_UPLINK")}
        description="Uploads each day's walks as one Strava activity after the upload time."
        hint="A day missed while Neon Strider was closed uploads on the next start."
        checked={strava.daily_rollup}
        onChange={(v) =>
          void toggles.run(post({ type: "strava_set_daily_rollup", enabled: v, shift_end: strava.shift_end }))
        }
      />
      {/* The time only matters to the rollup: while it is off the field is greyed out and can't be
          changed, and it keeps the saved time for when it is switched back on. */}
      <label
        className={cx("flex items-center justify-between gap-4", !strava.daily_rollup && "opacity-40")}
        title={strava.daily_rollup ? undefined : "Switch on DAILY_UPLINK to set its time."}
      >
        <Label>Upload time</Label>
        <input
          type="time"
          value={timeDraft ?? strava.shift_end}
          disabled={!strava.daily_rollup}
          onChange={(e) => changeShiftEnd(e.target.value)}
          onBlur={() => setTimeDraft(null)}
          className={cx(INPUT_CLASS, "disabled:cursor-not-allowed")}
        />
      </label>
      <ActionStatus error={toggles.error} />
    </div>
  );
}

/**
 * The Strava actions, right under the account row: Sync now, Save for Strava
 * and UPLINK TODAY, then how the last attempt went. Save for Strava needs no
 * account, so it is the only one shown while none is linked. Each result is
 * shown once: under the button that caused it, under AUTO-SYNC for a retry,
 * or as the last-known result.
 */
export function SyncActions({
  strava,
  connect,
  retry,
  busy,
  activityText,
}: {
  strava: StravaSnapshot;
  connect: BackendAction;
  /** RETRY NOW under AUTO-SYNC: its result shows there, not here. */
  retry: BackendAction;
  /** Rust is syncing or waiting for the browser login. */
  busy: boolean;
  activityText: string | null;
}) {
  const result = strava.last_result;
  const sync = useBackendAction(result, busy);
  const uplink = useDailyUplink(strava);
  const save = useAction();
  const folder = useAction();
  const { connected, activity } = strava;
  const authorizing = activity.state === "authorizing";
  const stalled = activity.state === "backing_off" || activity.state === "paused";

  const saveForStrava = () =>
    void save.run(() => invoke<SavedFile>("strava_save_for_strava", { sessionIds: null }), {
      done: (f) => `Saved ${f.file_name}. Drop the file on the open Strava page.`,
    });

  const shownElsewhere = [
    connect.error,
    connect.done,
    sync.error,
    sync.done,
    save.error,
    save.done,
    uplink.error,
    uplink.done,
    retry.error,
    retry.done,
  ];
  const showResult =
    connected && result !== null && !shownElsewhere.includes(result.message) && !busy && !stalled && !retry.pending;
  const needsSettings = !stalled && result !== null && !result.ok && result.hint === "open_api_settings";

  return (
    <div className="flex flex-col gap-2">
      {/* The actions, each a button over its line: 14rem each beside one another, or one under the
          other at the whole width once two don't fit (strava-actions.css). */}
      <div className="strava-actions">
        {connected && (
          <div className={STRAVA_ACTION}>
            <NeonButton
              disabled={!strava.auto_sync || busy || sync.pending}
              onClick={() => void sync.run(post({ type: "strava_sync_now" }))}
              className="strava-action-button flex shrink-0 items-center justify-center gap-2 px-3 py-2"
            >
              {busy || sync.pending ? <Loader2 size={14} className="animate-spin" /> : <RefreshCw size={14} />}
              <Either on={busy || sync.pending} yes="Syncing…" no="Sync now" glitch />
            </NeonButton>
            <Hint>
              {strava.auto_sync
                ? "Uploads new walks to the linked Strava account."
                : "Switch on AUTO-SYNC below to use SYNC NOW."}
            </Hint>
          </div>
        )}
        <div className={STRAVA_ACTION}>
          <NeonButton
            tone="cyan"
            disabled={save.pending}
            onClick={saveForStrava}
            className="strava-action-button flex shrink-0 items-center justify-center gap-2 px-3 py-2"
          >
            {save.pending ? <Loader2 size={14} className="animate-spin" /> : <FileDown size={14} />}
            <Either on={save.pending} yes="Saving…" no="Save for Strava" glitch />
          </NeonButton>
          <Hint>Writes the latest walk to a file for Strava&apos;s upload page.</Hint>
        </div>
        {connected && <DailyUplink strava={strava} action={uplink} />}
      </div>

      <ActionStatus pending={save.pending && "Writing the file…"} error={save.error} done={save.done}>
        {save.done && (
          <OutlineButton onClick={() => void folder.run(post({ type: "strava_open_save_folder" }))}>
            <span className="inline-flex items-center gap-1">
              <FolderOpen size={12} /> Open folder
            </span>
          </OutlineButton>
        )}
      </ActionStatus>
      <ActionStatus error={folder.error} />

      {connected && (
        <ActionStatus
          pending={
            (busy || sync.pending) && !authorizing && !uplink.pending && !retry.pending && !stalled && (activityText ?? "Working…")
          }
          error={sync.error}
          done={sync.done}
        >
          {needsSettings && !busy && <ApiSettingsLink />}
        </ActionStatus>
      )}
      {showResult && <LastResult result={result} />}
      {connected && result === null && !busy && <Hint>Nothing uploaded yet.</Hint>}
    </div>
  );
}

/** OPEN STRAVA API SETTINGS, for a login Strava turned off; its own failure shows beside it. */
function ApiSettingsLink() {
  const open = useAction();
  return (
    <>
      <OutlineButton onClick={() => void open.run(post({ type: "strava_open_api_settings" }))}>
        Open Strava API settings
      </OutlineButton>
      {open.error && <span className="basis-full text-red-400">{open.error}</span>}
    </>
  );
}

function LastResult({ result }: { result: NonNullable<StravaSnapshot["last_result"]> }) {
  return (
    <Hint className="min-w-0 break-words" role="status">
      Last result: <span className={result.ok ? "text-neon-cyan/80" : "text-red-400/80"}>{result.message}</span>
      <span className="text-white/60"> · {dayTimeText(result.at_ms)}</span>
    </Hint>
  );
}

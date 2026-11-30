import { useBackendAction } from "../../../components/useAction";
import { useAppState } from "../../../state/useAppState";
import { StatusPill } from "../../StatusPill";
import { activityText, stravaPill } from "../../stravaStatus";
import { Section } from "../fields";
import { Account, Credentials } from "./Account";
import { useStravaOnScreen } from "./onScreen";
import { AutoSyncOptions, SyncActions } from "./Sync";
import { UploadOptions } from "./UploadOptions";

/**
 * Strava settings. Rust owns all of it (credentials, login, auto-sync,
 * uploads); this shows `snapshot.strava` and dispatches commands. Every button
 * shows its own working state and puts its result directly under it. The
 * actions sit right under the account row; what needs a linked account is
 * left out until one is linked. While this section shows, a background
 * failure gets no toast: its line is under AUTO-SYNC.
 */
export function StravaSection() {
  useStravaOnScreen();
  const strava = useAppState((s) => s.strava);
  const result = strava?.last_result ?? null;
  const busy = (strava?.syncing ?? false) || strava?.activity.state === "authorizing";
  const connect = useBackendAction(result, busy);
  const retry = useBackendAction(result, busy);
  const pill = strava ? stravaPill(strava) : null;

  return (
    <Section
      id="sys-strava"
      title="Strava"
      description="Upload finished sessions to your Strava account."
      status={pill && <StatusPill tone={pill.tone} label={pill.label} title={pill.title} />}
    >
      {strava ? (
        <div className="flex flex-col gap-4">
          <Credentials strava={strava} />
          <Account strava={strava} connect={connect} activityText={activityText(strava.activity)} />
          <SyncActions
            strava={strava}
            connect={connect}
            retry={retry}
            busy={busy}
            activityText={activityText(strava.activity)}
          />
          {strava.connected && <AutoSyncOptions strava={strava} retry={retry} busy={busy} />}
          <UploadOptions strava={strava} />
        </div>
      ) : (
        <p className="font-mono text-xs text-white/60">Waiting for core link…</p>
      )}
    </Section>
  );
}

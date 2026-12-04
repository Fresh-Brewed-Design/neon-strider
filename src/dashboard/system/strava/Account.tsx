import { useState } from "react";
import { Either, Swap } from "../../../components/Swap";
import { ExternalLink, Loader2, ShieldCheck } from "lucide-react";
import { ActionStatus, InlineAction } from "../../../components/ActionStatus";
import { useAction, type BackendAction } from "../../../components/useAction";
import { dispatch, type StravaSnapshot } from "../../../ipc";
import { useTreadmillStore } from "../../../store/treadmillStore";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow } from "../../lineup";
import { Label, NeonButton } from "../../ui";
import { cx, post } from "../../util";
import { INPUT_CLASS, OutlineButton } from "../fields";

/** The Strava API app's client ID and secret. The secret is write-only: Rust never sends it back. */

/** Connect account, then while the browser opens, then while Strava waits for the grant. */
const CONNECT_WORDS = ["Connect account", "Opening browser…", "Waiting for Strava…"];
export function Credentials({ strava }: { strava: StravaSnapshot }) {
  const [editing, setEditing] = useState(false);
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");
  const credentials = useAction();
  const canSave = clientId.trim() !== "" && clientSecret.trim() !== "";

  const save = async () => {
    const ok = await credentials.run(
      async () => {
        await dispatch({ type: "strava_set_credentials", client_id: clientId.trim(), client_secret: clientSecret.trim() });
        return true;
      },
      { done: "Credentials saved." },
    );
    if (ok) {
      setClientId("");
      setClientSecret("");
      setEditing(false);
    }
  };

  if (strava.has_credentials && !editing) {
    return (
      <div className="flex flex-col gap-1">
        <div className="flex items-center justify-between gap-3">
          <span className="font-mono text-xs text-white/60">Client ID and secret saved.</span>
          <OutlineButton onClick={() => setEditing(true)}>Replace</OutlineButton>
        </div>
        <ActionStatus done={credentials.done} />
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      {/* Side by side while each field gets 12rem (its placeholder whole), else one under the other. */}
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,12rem),1fr))] gap-3">
        <label className="block">
          <Label>Client ID</Label>
          <input
            type="text"
            autoComplete="off"
            placeholder="From your Strava API app"
            value={clientId}
            onChange={(e) => setClientId(e.target.value)}
            className={`${INPUT_CLASS} mt-1 w-full`}
          />
        </label>
        <label className="block">
          <Label>Client secret</Label>
          <input
            type="password"
            autoComplete="off"
            placeholder="From your Strava API app"
            value={clientSecret}
            onChange={(e) => setClientSecret(e.target.value)}
            className={`${INPUT_CLASS} mt-1 w-full`}
          />
        </label>
      </div>
      <div className="flex items-center gap-2">
        <NeonButton
          disabled={!canSave || credentials.pending}
          onClick={() => void save()}
          className="flex items-center gap-2 px-4 py-2"
        >
          <Loader2 size={14} className={cx("animate-spin", !credentials.pending && "invisible")} />
          <Either on={credentials.pending} yes="Saving…" no="Save credentials" glitch />
        </NeonButton>
        {strava.has_credentials && <OutlineButton onClick={() => setEditing(false)}>Cancel</OutlineButton>}
      </div>
      <ActionStatus error={credentials.error} />
    </div>
  );
}

/**
 * Linking the Strava account: Connect opens the browser and waits for the
 * approval; once linked, Disconnect. `connect` is shared with the sync block,
 * which shows the latest result without repeating this line. Under both sits
 * Rust's note while the login is kept outside Credential Manager.
 */
export function Account({
  strava,
  connect,
  activityText,
}: {
  strava: StravaSnapshot;
  connect: BackendAction;
  /** What Strava is doing right now, if anything. */
  activityText: string | null;
}) {
  const cancel = useAction();
  const disconnect = useAction();
  const authorizing = strava.activity.state === "authorizing";
  const result = strava.last_result;
  const startConnect = () => void connect.run(post({ type: "strava_connect" }));
  const working = activityText ?? "Opening the browser…";

  if (strava.connected) {
    const needsReconnect = result !== null && !result.ok && result.hint === "reconnect";
    return (
      <div className="flex flex-col gap-1">
        {/* The account's name with DISCONNECT beside it, or under it at the bar's full width. */}
        <SideRow gap="0.375rem 0.75rem" className="rounded border border-neon-cyan/30 bg-neon-cyan/5 px-3 py-2">
          <span className={cx(SIDE_TEXT, "flex items-center gap-2 font-mono text-xs font-bold uppercase tracking-[0.12em] text-neon-cyan")}>
            <ShieldCheck size={14} className="shrink-0" />
            {/* The section's LINKED chip says the account is linked, so the bar only names it. */}
            <span className="min-w-0 [overflow-wrap:anywhere]">{strava.athlete_name ?? "Strava account"}</span>
          </span>
          <OutlineButton
            danger
            className={SIDE_CONTROLS}
            disabled={disconnect.pending}
            onClick={() =>
              useTreadmillStore.getState().confirm({
                title: "Disconnect Strava",
                message: "Walks stop uploading to Strava until you connect again.",
                confirmLabel: "Disconnect",
                tone: "danger",
                onConfirm: () => void disconnect.run(post({ type: "strava_disconnect" })),
              })
            }
          >
            <Either on={disconnect.pending} yes="Disconnecting…" no="Disconnect" glitch />
          </OutlineButton>
        </SideRow>
        <ActionStatus error={disconnect.error}>
          {needsReconnect && (
            <InlineAction onClick={startConnect} disabled={connect.pending}>
              Reconnect Strava
            </InlineAction>
          )}
        </ActionStatus>
        <ActionStatus pending={connect.pending && working} error={connect.error} done={connect.done} />
        <ActionStatus ambient error={strava.login_storage} />
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-1.5">
      {/* CONNECT ACCOUNT with its line beside it, or the line under it once it gets less than the
          side row's text minimum (the button then takes the full width). */}
      <SideRow gap="0.375rem 0.75rem">
        <NeonButton
          disabled={!strava.has_credentials || connect.pending || authorizing}
          onClick={startConnect}
          className={cx(SIDE_CONTROLS, "flex items-center justify-center gap-2 px-4 py-2")}
        >
          {connect.pending || authorizing ? <Loader2 size={14} className="animate-spin" /> : <ExternalLink size={14} />}
          <Swap shown={CONNECT_WORDS[authorizing ? 2 : connect.pending ? 1 : 0]} all={CONNECT_WORDS} glitch />
        </NeonButton>
        {authorizing && (
          <OutlineButton
            className={SIDE_CONTROLS}
            disabled={cancel.pending}
            onClick={() => void cancel.run(post({ type: "strava_cancel_connect" }))}
          >
            Cancel
          </OutlineButton>
        )}
        {!authorizing && !connect.pending && (
          <span className={cx(SIDE_TEXT, "font-mono text-xs text-white/60")}>
            {strava.has_credentials ? "Uploads to Strava need a linked account." : "Save your credentials first."}
          </span>
        )}
      </SideRow>
      <ActionStatus
        pending={(connect.pending || authorizing) && working}
        error={cancel.error ?? connect.error}
        done={connect.done}
      />
      <ActionStatus ambient error={strava.login_storage} />
    </div>
  );
}

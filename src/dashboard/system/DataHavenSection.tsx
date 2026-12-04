import { useRef, useState } from "react";
import { ExternalLink, Loader2, ShieldCheck } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { Either, Swap } from "../../components/Swap";
import { useAction, useBackendAction } from "../../components/useAction";
import type { DataHavenAccount, DataHavenBackup, DataHavenSnapshot, DataHavenSync } from "../../ipc";
import { SETTING_LIMITS } from "../../ipc/bindings/SETTING_LIMITS";
import { useAppState } from "../../state/useAppState";
import { Hint, Label, NeonButton } from "../ui";
import { cx, post } from "../util";
import {
  backupLine,
  HISTORY_PACE,
  historyLine,
  LAST_WRITER_WINS,
  pulledLine,
  syncLine,
  USE_OWN_INSTEAD,
  WHAT_LEAVES,
  WHAT_STAYS,
  WHAT_SYNCS,
  whereDataGoes,
} from "./dataHavenText";
import { INPUT_CLASS, OutlineButton, Section } from "./fields";
import { EmailSignIn, OwnProject } from "./OwnProject";

/** The sign-in button: at rest, while the browser opens, then while Google waits. */
const SIGN_IN_WORDS = ["Sign in with Google", "Opening browser…", "Waiting for Google…"];

/** Said when the build carries no built-in project (Rust's `NOT_CONFIGURED`). */
export const NOT_CONFIGURED = "Neon Strider was built without the built-in cloud project.";

/**
 * System -> DATA_HAVEN, the cloud account (#551), shown while its Labs switch
 * is on. Rust owns all of it (`snapshot.data_haven`, `data_haven.rs`): the
 * browser sign-in, the Firebase exchange and the stored token. This shows the
 * state and sends commands; no token ever reaches the window. Signed in, it
 * shows the walk backup (#552, `data_haven.backup`) and BACK UP HISTORY, and
 * the sync with other devices (#554, #553). USE YOUR OWN PROJECT (#568) swaps
 * the built-in project for one of the user's own, signed in to with email.
 */
export function DataHavenSection() {
  const haven = useAppState((s) => s.data_haven);
  const [ownOpen, setOwnOpen] = useState(false);
  const pasteRef = useRef<HTMLTextAreaElement>(null);
  if (!haven?.enabled) return null;
  const openOwn = () => {
    setOwnOpen(true);
    requestAnimationFrame(() => {
      pasteRef.current?.scrollIntoView?.({ block: "nearest" });
      pasteRef.current?.focus();
    });
  };
  const where = whereDataGoes(haven.project);
  return (
    <Section id="sys-datahaven" title="DATA_HAVEN" description="Your cloud account. Every saved walk backs up while you are signed in.">
      <div className="flex flex-col gap-4">
        <Account haven={haven} onUseOwn={openOwn} />
        <OwnProject
          project={haven.project}
          open={ownOpen || haven.account.state === "not_configured"}
          onOpen={openOwn}
          pasteRef={pasteRef}
        />
        {where && <Hint>{where}</Hint>}
      </div>
    </Section>
  );
}

function Account({ haven, onUseOwn }: { haven: DataHavenSnapshot; onUseOwn: () => void }) {
  const account = haven.account;
  if (account.state === "not_configured") return <Hint>{NOT_CONFIGURED}</Hint>;
  if (account.state === "signed_in") {
    return (
      <SignedIn email={account.email} deviceName={account.device_name} backup={haven.backup} sync={haven.sync} />
    );
  }
  if (haven.project.own) return <EmailSignIn />;
  return <SignIn haven={haven} account={account} onUseOwn={onUseOwn} />;
}

function SignIn({
  haven,
  account,
  onUseOwn,
}: {
  haven: DataHavenSnapshot;
  account: DataHavenAccount;
  onUseOwn: () => void;
}) {
  const signingIn = account.state === "signing_in";
  const signIn = useBackendAction(haven.last_result, signingIn);
  const cancel = useAction();
  const failed = account.state === "error" ? account.message : null;
  const busy = signIn.pending || signingIn;

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex flex-wrap items-center gap-3">
        <NeonButton
          disabled={busy}
          onClick={() => void signIn.run(post({ type: "data_haven_sign_in" }))}
          className="flex items-center gap-2 px-4 py-2"
        >
          {busy ? <Loader2 size={14} className="animate-spin" /> : <ExternalLink size={14} />}
          <Swap shown={SIGN_IN_WORDS[signingIn ? 2 : signIn.pending ? 1 : 0]} all={SIGN_IN_WORDS} glitch />
        </NeonButton>
        {signingIn && (
          <OutlineButton disabled={cancel.pending} onClick={() => void cancel.run(post({ type: "data_haven_cancel_sign_in" }))}>
            Cancel
          </OutlineButton>
        )}
        {!busy && <span className="font-mono text-xs text-white/60">Opens Google in your browser.</span>}
      </div>
      <ActionStatus
        pending={busy && "Finish the sign-in in your browser."}
        error={cancel.error ?? signIn.error ?? (busy ? null : failed)}
        done={signIn.done}
      />
      {/* Google refused the account on the built-in project: a way into USE YOUR OWN PROJECT. */}
      {!busy && account.state === "error" && account.not_allowed && (
        <button
          type="button"
          onClick={onUseOwn}
          className="self-start text-left font-mono text-xs text-neon-cyan underline underline-offset-2 hover:text-white"
        >
          {USE_OWN_INSTEAD}
        </button>
      )}
    </div>
  );
}

function SignedIn({
  email,
  deviceName,
  backup,
  sync,
}: {
  email: string;
  deviceName: string;
  backup: DataHavenBackup | null;
  sync: DataHavenSync | null;
}) {
  const computer = useAppState((s) => s.platform.computer) ?? "PC";
  const signOut = useAction();
  const save = useAction();
  const [draft, setDraft] = useState<string | null>(null);
  const value = draft ?? deviceName;
  const changed = draft !== null && draft.trim() !== "" && draft.trim() !== deviceName;

  const saveName = async () => {
    const ok = await save.run(
      async () => {
        await post({ type: "data_haven_set_device_name", name: value })();
        return true;
      },
      { done: "Device name saved." },
    );
    if (ok) setDraft(null);
  };

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 rounded border border-neon-cyan/30 bg-neon-cyan/5 px-3 py-2">
          <span className="flex min-w-0 items-center gap-2 font-mono text-xs font-bold text-neon-cyan">
            <ShieldCheck size={14} className="shrink-0" />
            <span className="min-w-0 [overflow-wrap:anywhere]">{email}</span>
          </span>
          <OutlineButton danger disabled={signOut.pending} onClick={() => void signOut.run(post({ type: "data_haven_sign_out" }))}>
            <Either on={signOut.pending} yes="Signing out…" no="Sign out" glitch />
          </OutlineButton>
        </div>
        <ActionStatus pending={signOut.pending} error={signOut.error} />
      </div>
      {backup && <Backup backup={backup} computer={computer} />}
      {sync && <Sync sync={sync} />}
      <div className="flex flex-col gap-1">
        <label htmlFor="datahaven-device" className="block">
          <Label>Device name</Label>
        </label>
        <div className="flex flex-wrap items-center gap-2">
          <input
            id="datahaven-device"
            type="text"
            autoComplete="off"
            maxLength={SETTING_LIMITS.device_name_chars}
            value={value}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && changed) void saveName();
            }}
            className={cx(INPUT_CLASS, "min-w-0 flex-1")}
          />
          <OutlineButton disabled={!changed || save.pending} onClick={() => void saveName()}>
            <Either on={save.pending} yes="Saving…" no="Save" glitch />
          </OutlineButton>
        </div>
        <ActionStatus pending={save.pending} error={save.error} done={save.done} />
        <Hint>Names your {computer} in DATA_HAVEN.</Hint>
      </div>
    </div>
  );
}

/** The walk backup: where it stands, what leaves the computer, and BACK UP HISTORY. */
function Backup({ backup, computer }: { backup: DataHavenBackup; computer: string }) {
  const history = useAction();
  const offer = historyLine(backup, computer);
  const running = backup.history !== null;
  return (
    <div className="flex flex-col gap-1">
      <Label>Walk backup</Label>
      <p role="status" className="flex items-center gap-2 font-mono text-xs text-neon-cyan">
        {backup.uploading && <Loader2 size={12} className="shrink-0 animate-spin" />}
        <span>{backupLine(backup)}</span>
      </p>
      <ActionStatus error={backup.last_error} />
      <Hint>{WHAT_LEAVES}</Hint>
      <Hint>{WHAT_STAYS(computer)}</Hint>
      {offer && (
        <div className="mt-2 flex flex-col gap-1">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <OutlineButton
              disabled={history.pending || running}
              onClick={() => void history.run(post({ type: "data_haven_back_up_history" }))}
            >
              <Either on={history.pending || running} yes="Backing up history…" no="Back up history" glitch />
            </OutlineButton>
          </div>
          <ActionStatus pending={history.pending} error={history.error} />
          <p className="font-mono text-xs text-white/80">{offer}</p>
          <Hint>{HISTORY_PACE}</Hint>
        </div>
      )}
    </div>
  );
}

/**
 * Sync with the other devices: where it stands, the walks it brought (#554), what else syncs and
 * the last-writer-wins rule, with Rust's note when the newer copy from another device won (#553).
 */
function Sync({ sync }: { sync: DataHavenSync }) {
  const pulled = pulledLine(sync);
  return (
    <div className="flex flex-col gap-1">
      <Label>Sync</Label>
      <p role="status" className="flex items-center gap-2 font-mono text-xs text-neon-cyan">
        {sync.syncing && <Loader2 size={12} className="shrink-0 animate-spin" />}
        <span>{syncLine(sync)}</span>
      </p>
      <ActionStatus error={sync.last_error} />
      {sync.conflict && <p className="font-mono text-xs text-neon-yellow">{sync.conflict}</p>}
      {pulled && <Hint>{pulled}</Hint>}
      <Hint>{WHAT_SYNCS}</Hint>
      <Hint>{LAST_WRITER_WINS}</Hint>
    </div>
  );
}

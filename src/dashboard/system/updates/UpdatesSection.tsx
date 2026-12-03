import { ActionStatus } from "../../../components/ActionStatus";
import { useAction, useBackendAction } from "../../../components/useAction";
import { dispatch } from "../../../ipc";
import { useAppSnapshot } from "../../../state/useAppState";
import { useTreadmillStore } from "../../../store/treadmillStore";
import { WrapRow } from "../../lineup";
import { Hint, Label, NeonButton, SecondaryButton } from "../../ui";
import { dayTimeText } from "../dates";
import { Section, Toggle } from "../fields";
import { Markdown } from "./Markdown";
import { autoInstallTag, formatPublished, installConfirmText, installProgress, updateBusy } from "./updates";

function formatChecked(ms: number | null): string {
  return ms === null ? "not yet" : dayTimeText(ms);
}

/**
 * System -> Updates: the running version, Check now, and any update on offer
 * with its notes, Install and Not now. Background check failures show here
 * only; they never interrupt.
 */
export function UpdatesSection() {
  const s = useAppSnapshot();
  const u = s?.update;
  const status = u?.status.state;
  const check = useBackendAction(u?.last_result ?? null, status === "checking");
  const install = useBackendAction(
    u?.last_result ?? null,
    status === "downloading" || status === "installing",
  );
  const notNow = useAction();
  const autoToggle = useAction();
  if (!s || !u) return null;

  const busy = updateBusy(u);
  const offer = u.offer;
  const progress = installProgress(u);
  const autoTag = autoInstallTag(u);
  const published = formatPublished(offer?.published ?? null);
  // A background check's failure: shown here, quietly, when no button owns it.
  const backgroundFailure = u.status.state === "failed" && !check.error && !install.error ? u.status.message : null;

  const startInstall = () => {
    if (!offer) return;
    useTreadmillStore.getState().confirm({
      title: `Install v${offer.version}`,
      ...installConfirmText(s, offer.version),
      confirmLabel: "Install",
      onConfirm: () => void install.run(() => dispatch({ type: "update_install" })),
    });
  };

  return (
    <Section
      id="sys-updates"
      title="Updates"
      description="Neon Strider checks GitHub for a signed new version at start and every hour."
      statusText={
        <span className="shrink-0 font-mono text-xs font-bold uppercase tracking-[0.18em] text-white/60">
          BUILD // <span className="normal-case">v{u.current_version}</span>
        </span>
      }
    >
      <div className="flex flex-col gap-1.5">
        {/* As wide as its contents while they fit one line; past that CHECK NOW takes the line's width. */}
        <div className="flex w-fit max-w-full flex-wrap items-center gap-x-4 gap-y-2">
          <NeonButton
            className="grow px-4 py-2"
            disabled={busy || check.pending}
            onClick={() => void check.run(() => dispatch({ type: "update_check" }))}
          >
            Check now
          </NeonButton>
          <Hint>Last checked {formatChecked(u.last_checked_ms)}</Hint>
        </div>
        <ActionStatus pending={check.pending && "Checking GitHub…"} error={check.error} done={check.done} />
        {backgroundFailure && <ActionStatus ambient error={`Last automatic check: ${backgroundFailure}`} />}
      </div>

      <div>
        <Toggle
          label="Install automatically"
          description={`Installs once your belt is still for 10 min and your ${s.platform.computer} idle for 5 min.`}
          hint={["At most once a day.", "Never on a call or while presenting."]}
          checked={u.auto_install}
          onChange={(on) => void autoToggle.run(() => dispatch({ type: "update_auto_install", on }))}
        />
        <ActionStatus error={autoToggle.error} className="mt-1" />
      </div>

      {offer && (
        <div className="flex flex-col gap-2 rounded border border-neon-cyan/30 bg-neon-cyan/5 p-3">
          <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
            <span className="font-digital text-xs font-bold tracking-[0.15em] text-neon-cyan">
              UPDATE READY // v{offer.version}
            </span>
            {published && <Label className="tracking-[0.12em]">Released {published}</Label>}
          </div>
          {u.notes_warning && <Hint>{u.notes_warning}</Hint>}
          <div aria-label={`Release notes for v${offer.version}`}>
            <Markdown text={offer.notes} shownVersion={offer.version} />
          </div>
          {/* One action row, right-aligned (style rule 7): its notes, then NOT NOW, then INSTALL, as
              wide as they are while they fit one line; past that the buttons go under the notes as
              a wrap row at the whole width. */}
          <div className="ml-auto flex w-fit max-w-full flex-wrap items-center justify-end gap-2 pt-1">
            {u.dismissed && <Hint>Update put off for a day.</Hint>}
            {autoTag && <Hint role="status">{autoTag}</Hint>}
            <WrapRow gap="0.5rem" className="grow">
              {!u.dismissed && (
                <SecondaryButton disabled={busy} onClick={() => void notNow.run(() => dispatch({ type: "update_dismiss" }))}>
                  Not now
                </SecondaryButton>
              )}
              <NeonButton className="px-3 py-1.5" disabled={busy} onClick={startInstall}>
                Install
              </NeonButton>
            </WrapRow>
          </div>
          <ActionStatus
            pending={progress ?? (install.pending && "Starting…")}
            error={install.error ?? notNow.error}
            align="end"
          />
        </div>
      )}
    </Section>
  );
}

import { Loader2 } from "lucide-react";
import type { HTMLAttributes } from "react";
import { ActionStatus } from "../../components/ActionStatus";
import { Swap } from "../../components/Swap";
import { useAction } from "../../components/useAction";
import { dispatch, type AppSnapshot } from "../../ipc";
import { linkState, linkView, linkViews } from "../../state/linkStatus";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow } from "../lineup";
import { StatusPill } from "../StatusPill";
import { NeonButton } from "../ui";
import { cx, openLinkDialog } from "../util";

const RETRY_WORDS = ["Retry now", "Retrying…"];

/**
 * Why the belt controls are off while no treadmill is linked, the one line Live and Programs both
 * show: the link's pill (NO_CARRIER) and its headline ("Treadmill offline."), with CONNECT, which
 * opens the link dialog, or nothing while a link is being made. With `retry` (Live), a treadmill
 * that is reconnecting offers RETRY NOW in CONNECT's place, its progress and error under the line.
 * Nothing here starts the belt. A side row: CONNECT sits at the line's end while the headline
 * keeps 12rem beside it, else under it at the full width.
 */
export function LinkLine({ s, retry = false, className, ...rest }: HTMLAttributes<HTMLDivElement> & { s: AppSnapshot; retry?: boolean }) {
  const view = linkView(s.connection, s.platform.settings);
  const state = linkState(s.connection).state;
  const linking = state === "connecting" || state === "scanning";
  const again = useAction();
  const retrying = retry && view.canRetry && state === "reconnecting";
  return (
    <div className={cx("flex flex-col gap-1", className)} {...rest}>
      {/* The buttons' 0.3125rem padding, the xs line and the border make them 1.75rem tall, the
          height CONNECT always had on Live. */}
      <SideRow gap="0.25rem 0.75rem">
        {/* The headline keeps 8rem beside the pill (a short sentence, "Treadmill offline."); with
            less room it goes under it. */}
        <div className={cx(SIDE_TEXT, "flex flex-wrap items-center gap-x-3 gap-y-1")}>
          <StatusPill tone={view.tone} label={view.label} labels={linkViews(s.connection).map((v) => v.label)} title={view.title} className="shrink-0" />
          <span className="min-w-0 flex-1 basis-32 break-words font-mono text-xs leading-snug text-white/60">{view.headline}</span>
        </div>
        {retrying ? (
          <NeonButton
            className={cx(SIDE_CONTROLS, "flex items-center justify-center gap-1.5 px-3 py-1.25")}
            disabled={again.pending}
            onClick={() => void again.run(() => dispatch({ type: "connect_now" }), { done: "Trying your treadmill now…" })}
          >
            <Loader2 size={12} className={cx("animate-spin", !again.pending && "invisible")} />
            <Swap shown={again.pending ? RETRY_WORDS[1] : RETRY_WORDS[0]} all={RETRY_WORDS} glitch />
          </NeonButton>
        ) : (
          !linking && (
            <NeonButton className={cx(SIDE_CONTROLS, "px-4 py-1.25")} onClick={openLinkDialog}>
              Connect
            </NeonButton>
          )
        )}
      </SideRow>
      {retry && <ActionStatus pending={again.pending && "Asking your treadmill to link…"} error={again.error} done={again.done} />}
    </div>
  );
}

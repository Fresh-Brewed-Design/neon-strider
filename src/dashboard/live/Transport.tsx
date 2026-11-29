import { Loader2 } from "lucide-react";
import { Swap } from "../../components/Swap";
import { DUMP_SUBS, dumpSub } from "../../hud/status";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction, useBackendAction } from "../../components/useAction";
import { dispatch, type AppSnapshot } from "../../ipc";
import { isMoving, linkState, linkView, linkViews, startOf } from "../../state/linkStatus";
import { StatusPill } from "../StatusPill";
import { NeonButton, Panel } from "../ui";
import { cx, openLinkDialog } from "../util";

/**
 * DUMP ends the walk, so it never looks like STASIS (the HUD's DUMP matches): a 2px magenta outline
 * on the dark fill with a stop square, a quarter fill and the digits' glow on hover, solid magenta
 * with a dark label while pressed. Disabled, it dims like every button with a 1px outline.
 */
const DUMP_BUTTON = cx(
  "rounded border-2 border-neon-magenta bg-transparent font-digital text-xs font-bold uppercase tracking-[0.18em] text-neon-magenta transition-colors",
  "enabled:hover:bg-neon-magenta/25 enabled:hover:shadow-[0_0_12px_rgba(255,0,255,0.45)] enabled:hover:[text-shadow:0_0_10px_rgba(255,0,255,0.55)]",
  "enabled:active:bg-neon-magenta enabled:active:text-black enabled:active:[text-shadow:none]",
  "disabled:cursor-default disabled:border disabled:opacity-30",
);

/** What Engage says for each state, word and plain line. Both keep the room of the longest (#454). */
const ENGAGE = {
  moving: { word: "Stasis", sub: "pause belt" },
  go: { word: "GO", sub: "resume program" },
  paused: { word: "Re-jack", sub: "resume belt" },
  still: { word: "Engage", sub: "start" },
} as const;
type EngagePress = keyof typeof ENGAGE;
const ENGAGE_WORDS = Object.values(ENGAGE).map((e) => e.word);
const ENGAGE_SUBS = Object.values(ENGAGE).map((e) => e.sub);
const RETRY_WORDS = ["Retry now", "Retrying…"];

/** Engage / Stasis and Dump, or, while offline, the link state with Connect or Retry. */
export function Transport({ s }: { s: AppSnapshot }) {
  const { deck, connection } = s;
  const moving = isMoving(deck);
  const view = linkView(connection, s.platform.settings);
  const state = linkState(connection).state;
  const retry = useAction();
  const control = useAction();
  // Engage waits for the deck to answer (Rust gives up after 8 s and says why). A start a
  // program's GO made shows under that GO instead (`start_press`).
  const own = startOf(s, "engage");
  const engage = useBackendAction(own.result, own.pending);
  const failed = own.failure;
  const waiting = engage.pending || (own.pending && !moving);
  // Any start in flight holds Engage, whichever control sent it.
  const starting = waiting || (connection.start_pending && !moving);
  // On a paused program this button is its GO (Rust resumes the program).
  const programGo = !moving && s.active_program?.phase === "walking" && s.active_program.paused;
  const paused = deck.status === "Paused";
  const press: EngagePress = moving ? "moving" : programGo ? "go" : paused ? "paused" : "still";

  if (!connection.connected) {
    const linking = state === "connecting" || state === "scanning";
    return (
      // At least as tall as the ENGAGE / DUMP row (h-12), so the panels under it stay put when the
      // treadmill links or drops.
      <Panel className="flex min-h-12 flex-col justify-center gap-1 px-4 py-1.5">
        {/* The headline keeps 8rem beside the pill; with less room (a large Windows text size) it
            and the button wrap onto lines of their own. */}
        <div className="flex min-h-7 flex-wrap items-center gap-x-3 gap-y-1">
          <StatusPill tone={view.tone} label={view.label} labels={linkViews(connection).map((v) => v.label)} title={view.title} className="shrink-0" />
          <span className="min-w-0 flex-1 basis-32 break-words font-mono text-xs leading-snug text-white/60">
            {view.headline}
          </span>
          {view.canRetry && state === "reconnecting" ? (
            <NeonButton
              className="flex h-7 shrink-0 items-center gap-1.5 px-3"
              disabled={retry.pending}
              onClick={() => void retry.run(() => dispatch({ type: "connect_now" }), { done: "Trying your treadmill now…" })}
            >
              <Loader2 size={12} className={cx("animate-spin", !retry.pending && "invisible")} />
              <Swap shown={retry.pending ? RETRY_WORDS[1] : RETRY_WORDS[0]} all={RETRY_WORDS} glitch />
            </NeonButton>
          ) : (
            !linking && (
              <NeonButton className="h-7 shrink-0 px-4" onClick={openLinkDialog}>
                Connect
              </NeonButton>
            )
          )}
        </div>
        <ActionStatus pending={retry.pending && "Asking your treadmill to link…"} error={retry.error} done={retry.done} />
      </Panel>
    );
  }
  return (
    <div className="flex flex-col gap-2">
      <div className="flex gap-3">
        <NeonButton
          className="flex h-12 flex-1 flex-col items-center justify-center text-sm"
          disabled={control.pending || starting}
          onClick={() => void engage.run(() => dispatch({ type: "toggle_start" }))}
        >
          <span className="flex items-center gap-2">
            {waiting && <Loader2 size={14} className="animate-spin" />}
            <Swap shown={ENGAGE[press].word} all={ENGAGE_WORDS} glitch />
          </span>{" "}
          <Swap
            glitch
            className="font-mono text-[11px] font-normal normal-case leading-tight tracking-normal opacity-90"
            shown={ENGAGE[press].sub}
            all={ENGAGE_SUBS}
          />
        </NeonButton>
        <button
          type="button"
          className={cx(DUMP_BUTTON, "flex h-12 w-32 flex-col items-center justify-center")}
          disabled={deck.status === "Stopped" || deck.status === "Stopping" || control.pending}
          onClick={() => void control.run(() => dispatch({ type: "stop" }))}
          title={s.easy_stop.easing ? "Stop your belt at once" : "Stop your belt and end your session"}
        >
          <span className="flex items-center gap-1.5">
            <span aria-hidden className="h-2 w-2 shrink-0 bg-current" />
            Dump
          </span>{" "}
          <Swap className="font-mono text-[11px] font-normal normal-case leading-tight tracking-normal" shown={dumpSub(s)} all={DUMP_SUBS} glitch />
        </button>
      </div>
      <ActionStatus
        pending={(waiting && !moving && "Waiting for your treadmill to start…") || s.easy_stop.message}
        error={engage.error ?? failed ?? control.error}
      />
    </div>
  );
}

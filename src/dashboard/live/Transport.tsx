import { Loader2 } from "lucide-react";
import { Swap } from "../../components/Swap";
import {
  DUMP_SUBS,
  dumpSub,
  engageCommand,
  engageLabel,
  engageSub,
  engageSubs,
  engageTitle,
  ENGAGE_WORDS,
  holdsProgram,
  WAKE_FIRST_SUB,
} from "../../hud/status";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction, useBackendAction } from "../../components/useAction";
import { dispatch, type AppSnapshot } from "../../ipc";
import { isMoving, linkState, linkView, linkViews, startOf } from "../../state/linkStatus";
import { StatusPill } from "../StatusPill";
import { ButtonRow, ROW_BUTTON } from "../lineup";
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

/**
 * The programs' yellow on the main button while it is the program's HOLD or GO, as on the HUD.
 * A wait for GO fills it: the press the program is waiting for.
 */
const PROGRAM_PRESS = "border-neon-yellow/60! bg-neon-yellow/5! text-neon-yellow! hover:bg-neon-yellow/15!";
const WAIT_PRESS =
  "border-neon-yellow! bg-neon-yellow! text-black! shadow-[0_0_14px_rgba(255,243,0,0.6)] hover:shadow-[0_0_20px_rgba(255,243,0,0.9)]";
const RETRY_WORDS = ["Retry now", "Retrying…"];

/**
 * The main button and DUMP, or, while offline, the link state with Connect or Retry. The main
 * button takes the HUD's words, lines and press (`engageLabel`, `engageSub`, `engageCommand`):
 * ENGAGE, STASIS or RE-JACK for the belt; HOLD while a program walks a moving belt, the one pause
 * on the page (the program card drops its own HOLD / GO on Live); GO on a paused program.
 */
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
  const word = engageLabel(s);
  // The program's own press: HOLD while it walks a moving belt, GO while it is paused.
  const programPress = holdsProgram(s) || word === "GO";
  const wait = word === "GO" && s.active_program?.wait != null;

  if (!connection.connected) {
    const linking = state === "connecting" || state === "scanning";
    return (
      // At least as tall as the ENGAGE / DUMP row (h-11), so the panels under it stay put when the
      // treadmill links or drops.
      <Panel className="flex min-h-11 flex-col justify-center gap-1 px-4 py-1.5">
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
      {/* One row of two buttons sharing a name line and a plain line (lineup.css), so a plain line
          that wraps in one grows that line for both and the names stay level. The lines (18 and
          14 px), the padding and the borders make the 44 px; min-h-11 only holds it. */}
      <ButtonRow className="grid-cols-[minmax(0,1fr)_auto] gap-x-3" lineGap="0px">
        <NeonButton
          className={cx(ROW_BUTTON, "min-h-11 px-2 py-[5px]", wait ? WAIT_PRESS : programPress && PROGRAM_PRESS)}
          disabled={control.pending || starting}
          title={engageTitle(s)}
          onClick={() => void engage.run(() => dispatch(engageCommand(s)))}
        >
          {/* The spinner is centred on the word and left out of its baseline. */}
          <span className="flex items-baseline gap-2 leading-[18px]">
            {waiting && <Loader2 size={14} className="animate-spin self-center" />}
            <Swap shown={word} all={ENGAGE_WORDS} glitch />
          </span>{" "}
          <Swap
            glitch
            className="font-mono text-[11px] font-normal normal-case leading-[14px] tracking-normal opacity-90"
            shown={engageSub(s)}
            all={engageSubs(s)}
            tight={[WAKE_FIRST_SUB]}
          />
        </NeonButton>
        <button
          type="button"
          className={cx(DUMP_BUTTON, ROW_BUTTON, "min-h-11 w-32 px-2 py-1")}
          disabled={deck.status === "Stopped" || deck.status === "Stopping" || control.pending}
          onClick={() => void control.run(() => dispatch({ type: "stop" }))}
          title={s.easy_stop.easing ? "Stop your belt at once" : "Stop your belt and end your session"}
        >
          <span className="flex items-baseline gap-1.5 leading-[18px]">
            <span aria-hidden className="h-2 w-2 shrink-0 self-center bg-current" />
            Dump
          </span>{" "}
          <Swap className="font-mono text-[11px] font-normal normal-case leading-[14px] tracking-normal" shown={dumpSub(s)} all={DUMP_SUBS} glitch />
        </button>
      </ButtonRow>
      <ActionStatus
        pending={(waiting && !moving && "Waiting for your treadmill to start…") || s.easy_stop.message}
        error={engage.error ?? failed ?? control.error}
      />
    </div>
  );
}

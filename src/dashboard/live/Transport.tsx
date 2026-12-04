import { Loader2 } from "lucide-react";
import type { CSSProperties, ReactNode } from "react";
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
import { isMoving, startOf } from "../../state/linkStatus";
import { LinkLine } from "../link/LinkLine";
import { MarkStopControl } from "./MarkStopControl";
import { WRAP_ITEM, WrapRow } from "../lineup";
import { NeonButton, Panel } from "../ui";
import { cx } from "../util";

/**
 * DUMP ends the walk, so it never looks like STASIS (the HUD's DUMP matches): a 2px magenta outline
 * on the dark fill with a stop square, a quarter fill and the digits' glow on hover, solid magenta
 * with a dark label while pressed. Disabled, it dims like every button with a 1px outline.
 */
const DUMP_BUTTON = cx(
  "rounded border-2 border-neon-magenta bg-transparent font-digital text-xs font-bold uppercase tracking-[0.18em] text-neon-magenta transition-colors",
  "enabled:hover:bg-neon-magenta/25 enabled:hover:shadow-[0_0_12px_rgba(255,0,255,0.45)] enabled:hover:text-shadow-[0_0_10px_rgba(255,0,255,0.55)]",
  "enabled:active:bg-neon-magenta enabled:active:text-black enabled:active:text-shadow-none",
  "disabled:cursor-default disabled:border disabled:opacity-30",
);


/**
 * The main button, DUMP and MARK_STOP, or, while offline, the link state with Connect or Retry. The main
 * button takes the HUD's words, lines and press (`engageLabel`, `engageSub`, `engageCommand`):
 * ENGAGE, STASIS or RE-JACK for the belt; HOLD while a program walks a moving belt, the one pause
 * on the page (the program card drops its own HOLD / GO on Live); GO on a paused program.
 */
export function Transport({ s }: { s: AppSnapshot }) {
  const { deck, connection } = s;
  const moving = isMoving(deck);
  const control = useAction();
  const mark = useAction();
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

  const online = connection.connected;
  return (
    <div className="flex flex-col gap-2">
      {/* The link line (offline) and the belt buttons (online) share one grid cell, the one not in
          use laid out unseen, so the cell is the taller of the two in both states and the panels
          under it stay put when the treadmill links or drops. */}
      <div className="grid">
        <Layer shown={!online}>
          <Panel className="flex h-full flex-col justify-center px-4 py-1.5">
            <LinkLine s={s} retry />
          </Panel>
        </Layer>
        {/* Two buttons, each with its name over its plain line, centred in the button
            (lineup.css, wrap row): side by side while both labels fit on one line, DUMP under
            ENGAGE once they don't. Each plain line keeps the room of its longest wording, and a
            wrap-row button is never narrower than its label on one line, so that room is one
            line and every label sits centred. ENGAGE takes the row's spare width (`--grow`),
            DUMP keeps its own. The programs' yellow while the main button is the program's HOLD
            or GO, as on the HUD; a wait for GO fills it, the press the program is waiting for. */}
        <Layer shown={online}>
          <WrapRow gap="0.75rem" className="h-full">
            <NeonButton
              tone={wait ? "go" : programPress ? "yellow" : "cyan"}
              className={cx(WRAP_ITEM, "px-2 py-1.25")}
              style={ENGAGE_GROWS}
              disabled={control.pending || starting}
              title={engageTitle(s)}
              onClick={() => void engage.run(() => dispatch(engageCommand(s)))}
            >
              {/* The spinner is centred on the word and left out of its baseline. */}
              <span className="flex items-baseline gap-2">
                {waiting && <Loader2 size={14} className="animate-spin self-center" />}
                <Swap shown={word} all={ENGAGE_WORDS} glitch />
              </span>{" "}
              <Swap
                glitch
                className="font-mono text-2xs font-normal normal-case tracking-normal opacity-90"
                shown={engageSub(s)}
                all={engageSubs(s)}
                tight={[WAKE_FIRST_SUB]}
              />
            </NeonButton>
            {/* Its padding, not a set width, sizes DUMP: room either side of its words, so the stop
                press stands apart from ENGAGE. Its 2px outline takes the 1px more each side that
                its padding gives up, so both buttons' boxes come out one height. */}
            <button
              type="button"
              className={cx(DUMP_BUTTON, WRAP_ITEM, "px-6 py-1")}
              disabled={deck.status === "Stopped" || deck.status === "Stopping" || control.pending}
              onClick={() => void control.run(() => dispatch({ type: "stop" }))}
              title={s.easy_stop.easing ? "Stop your belt at once" : "Stop your belt and end your session"}
            >
              <span className="flex items-baseline gap-1.5">
                <span aria-hidden className="h-2 w-2 shrink-0 self-center bg-current" />
                Dump
              </span>{" "}
              <Swap className="font-mono text-2xs font-normal normal-case tracking-normal" shown={dumpSub(s)} all={DUMP_SUBS} glitch />
            </button>
            {/* MARK_STOP: the walk's distance mark, the row's second group, so it sits beside DUMP
                while all three fit and takes its own row under ENGAGE and DUMP once they don't. */}
            <MarkStopControl
              m={s.mark_stop}
              pending={mark.pending}
              onNudge={(up) => void mark.run(() => dispatch({ type: "mark_stop_nudge", up }))}
            />
          </WrapRow>
        </Layer>
      </div>
      {online && (
        <ActionStatus
          pending={(waiting && !moving && "Waiting for your treadmill to start…") || s.easy_stop.message}
          error={engage.error ?? failed ?? control.error ?? mark.error}
        />
      )}
    </div>
  );
}

/** ENGAGE takes all of the row's spare width, as the HUD's STASIS does beside DUMP (lineup.css, 2). */
const ENGAGE_GROWS = { "--grow": 9999 } as CSSProperties;

/**
 * One state of the transport's shared cell: the state in use shows; the other is laid out unseen,
 * out of the tab order and hidden from screen readers, so it only holds its room.
 */
function Layer({ shown, children }: { shown: boolean; children: ReactNode }) {
  return (
    <div className={cx("col-start-1 row-start-1", !shown && "invisible")} aria-hidden={shown ? undefined : true} inert={!shown}>
      {children}
    </div>
  );
}

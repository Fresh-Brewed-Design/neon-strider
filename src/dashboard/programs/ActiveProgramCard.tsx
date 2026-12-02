import { ChartNoAxesColumn } from "lucide-react";
import type { ButtonHTMLAttributes } from "react";
import { Swap } from "../../components/Swap";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction, useBackendAction } from "../../components/useAction";
import { isMoving, startOf } from "../../state/linkStatus";
import { useAppSnapshot } from "../../state/useAppState";
import { BUTTONS_WRAP_NARROW, ButtonRow, ROW_BUTTON } from "../lineup";
import { Joined, Label, Panel } from "../ui";
import { cx, post } from "../util";
import { activeLabel, describeActive, describeTimeLeft, endSub, endSubs, endTitle, NEXT_SUB, PASS_SUB, READOUT, waitTitle } from "./format";
import { heldRun } from "./stepMap";

/** The Live page's STEP_MAP switch: whether the step map shows in place of the stats. */
export interface StepMapToggle {
  open: boolean;
  onToggle: () => void;
}

/**
 * The Live page's choice of STEP_MAP or the stats under the program: a two-way switch, drawn
 * apart from HOLD, NEXT and END because it changes the view, not the program.
 */
function ViewSwitch({ open, onToggle }: StepMapToggle) {
  const option = (on: boolean) =>
    cx(
      "flex items-center gap-1 px-2 uppercase leading-[14px] transition-colors",
      on ? "bg-neon-yellow/15 text-neon-yellow" : "text-white/60 hover:bg-white/5 hover:text-white",
    );
  return (
    <div
      role="group"
      aria-label="Step map or stats"
      className="flex shrink-0 overflow-hidden rounded border border-white/15 font-mono text-[11px] font-bold tracking-[0.12em]"
    >
      <button
        type="button"
        aria-pressed={open}
        onClick={open ? undefined : onToggle}
        className={option(open)}
        title="Show every step of the program in place of the stats."
      >
        <ChartNoAxesColumn size={12} aria-hidden /> Map
      </button>
      <button
        type="button"
        aria-pressed={!open}
        onClick={open ? onToggle : undefined}
        className={cx(option(!open), "border-l border-white/15")}
        title="Show the stats in place of the step map."
      >
        Stats
      </button>
    </div>
  );
}

/** HOLD or GO, with what it does in plain words under the codename (as on the HUD). */
const PRESS = {
  wait: { word: "GO", sub: "start belt" },
  paused: { word: "GO", sub: "resume program" },
  walking: { word: "HOLD", sub: "pause program" },
} as const;
const PRESS_WORDS = ["GO", "HOLD"];
const PRESS_SUBS = Object.values(PRESS).map((p) => p.sub);
const PROGRAM_LABELS = ["Program running", "Program paused"];
const OFFLINE_TITLE = "Treadmill not connected.";

/**
 * The card's buttons, as the HUD draws them: a 1px outline at 60 % over an 8 % fill, a codename
 * over its plain line. The programs' yellow for HOLD, GO, NEXT and PASS, which act on the program
 * (GO filled while the program waits for it), and magenta for END, which discards the program.
 */
const CARD_TONE = {
  yellow: "border-neon-yellow/60 bg-neon-yellow/[0.08] text-neon-yellow enabled:hover:bg-neon-yellow/20",
  go: "border-neon-yellow bg-neon-yellow text-black shadow-[0_0_14px_rgba(255,243,0,0.6)] enabled:hover:shadow-[0_0_20px_rgba(255,243,0,0.9)]",
  magenta: "border-neon-magenta/60 bg-neon-magenta/[0.08] text-neon-magenta enabled:hover:bg-neon-magenta/20",
} as const;

function CardButton({
  tone,
  word,
  words,
  sub,
  subs,
  className,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  tone: keyof typeof CARD_TONE;
  word: string;
  words?: readonly string[];
  sub: string;
  subs?: readonly string[];
}) {
  return (
    <button
      type="button"
      className={cx(
        ROW_BUTTON,
        "rounded border px-2 py-0.5 font-digital text-xs font-bold uppercase leading-tight tracking-[0.15em] transition-colors",
        "disabled:cursor-default disabled:opacity-30",
        CARD_TONE[tone],
        className,
      )}
      {...rest}
    >
      {/* Each keeps the room of its longest form, so the buttons beside it stay put (#454). */}
      {/* The space reads the name and its line apart; a grid draws no blank text. */}
      <Swap shown={word} all={words} glitch />{" "}
      <Swap className="font-mono text-[11px] font-normal normal-case tracking-normal opacity-80" shown={sub} all={subs} glitch />
    </button>
  );
}

/**
 * The running program, with HOLD / GO, NEXT, PASS and END. Renders nothing when idle. With
 * `stepMap` (the Live page) it also offers the STEP_MAP switch. `mainHold` (the Live page): the
 * page's main button is the program's HOLD and GO, so the card drops its own, as the HUD does.
 * Offline, the card dims and every button that needs your treadmill is off; END still ends the
 * program, and its line promises nothing about your belt.
 */
export function ActiveProgramCard({ stepMap, mainHold = false }: { stepMap?: StepMapToggle; mainHold?: boolean }) {
  const s = useAppSnapshot();
  // GO, HOLD, NEXT, PASS and END share one status line under the buttons. GO waits for the deck
  // to answer like Engage: a start it made, and its failure, show here and not under Engage.
  const control = useAction();
  const own = s ? startOf(s, "program_go") : null;
  const go = useBackendAction(own?.result ?? null, own?.pending ?? false);
  const a = s?.active_program;
  if (!s || !a) return null;
  const offline = !s.connection.connected;
  const moving = !offline && isMoving(s.deck);
  const goWaiting = (go.pending || (own?.pending ?? false)) && !isMoving(s.deck);
  const busy = control.pending || goWaiting;
  const pressGo = () => void go.run(() => post({ type: "program_resume" })());
  // Waiting for GO: the next step would start a still belt, so nothing moves until GO.
  const wait = a.wait;
  const timeLeft = describeTimeLeft(a);
  const press = wait ? "wait" : a.paused ? "paused" : "walking";
  const topKmh = Math.max(s.deck.max_speed_kmh, a.end_back_kmh ?? 0);

  return (
    <Panel
      className={cx(
        // The status lines sit in a row of their own under the buttons, so the buttons never squeeze them onto two lines.
        // The name keeps at least 8rem beside the buttons; with less room (a large Windows text
        // size, or HOLD on the Programs page) the buttons wrap under it instead of crushing it.
        // 4 px between the rows, so STEP_MAP's switch stands clear of the buttons above it.
        "@container flex flex-wrap items-center gap-x-2 gap-y-1 px-3 py-2",
        wait ? "border-l-4 border-neon-yellow bg-neon-yellow/10" : "border-neon-yellow/30",
        offline && "border-white/10 bg-transparent",
      )}
    >
      {/* Offline, the program's state is the last your treadmill sent: it recedes as the stats do,
          and its label says so in place of RUNNING. */}
      <div className={cx("min-w-0 flex-1 basis-32", offline && "opacity-45")} data-testid="program-head">
        {wait && !offline ? (
          <div role="alert" className="break-words font-digital text-xs font-bold tracking-wider text-neon-yellow">{waitTitle(wait)}</div>
        ) : (
          <div className="flex min-w-0 flex-wrap items-baseline gap-x-2" data-testid="program-label-line">
            {offline ? (
              <Label className="shrink-0 whitespace-nowrap !tracking-[0.12em]">Treadmill offline</Label>
            ) : (
              <Label className="shrink-0 whitespace-nowrap !tracking-[0.12em] text-neon-yellow/70">
                <Swap shown={a.paused ? PROGRAM_LABELS[1] : PROGRAM_LABELS[0]} all={PROGRAM_LABELS} align="start" glitch />
              </Label>
            )}
            {a.phase === "walking" && !offline && (
              <span className="shrink-0 whitespace-nowrap font-mono text-xs text-white/60">
                {a.speed_kmh.toFixed(1)}{" "}km/h · {a.incline_pct.toFixed(1)}%
              </span>
            )}
          </div>
        )}
        <div className="line-clamp-2 break-words font-digital text-base font-bold leading-tight tracking-wider text-neon-yellow">{a.name}</div>
      </div>
      {/* The buttons share a name line and a plain line (lineup.css): a plain line that wraps grows
          that line for all of them, so no button re-centres on its own. */}
      <ButtonRow className={cx("gap-x-1", BUTTONS_WRAP_NARROW)} lineGap="0px">
        {!mainHold && (
          <CardButton
            tone={wait ? "go" : "yellow"}
            word={PRESS[press].word}
            words={PRESS_WORDS}
            sub={PRESS[press].sub}
            subs={PRESS_SUBS}
            disabled={offline || (press === "walking" ? control.pending : busy)}
            onClick={press === "walking" ? () => void control.run(post({ type: "program_pause" })) : pressGo}
            title={
              offline
                ? OFFLINE_TITLE
                : wait
                  ? "Start your belt and carry on with your program."
                  : a.paused
                    ? "Resume your program."
                    : "Hold your program."
            }
          />
        )}
        <CardButton
          tone="yellow"
          word="NEXT"
          sub={NEXT_SUB}
          disabled={offline || control.pending}
          onClick={() => void control.run(post({ type: "program_skip" }))}
          title={offline ? OFFLINE_TITLE : "Go to your next step."}
        />
        {/* PASS: only a repeating program has a cycle to sit out. */}
        {a.repeat_every_minutes != null && (
          <CardButton
            tone="yellow"
            word="PASS"
            sub={PASS_SUB}
            disabled={offline || control.pending}
            onClick={() => void control.run(post({ type: "program_pass" }))}
            title={offline ? OFFLINE_TITLE : "Skip one cycle and keep your schedule."}
          />
        )}
        {/* END works offline: Rust ends the program whether or not your treadmill answers. */}
        <CardButton
          tone="magenta"
          word="END"
          sub={endSub(a, moving)}
          subs={endSubs(topKmh)}
          disabled={control.pending}
          onClick={() => void control.run(post({ type: "program_end" }))}
          title={endTitle(a, moving)}
        />
      </ButtonRow>
      <ActionStatus
        pending={goWaiting && "Waiting for your treadmill to start…"}
        error={control.error ?? go.error ?? own?.failure}
        className="basis-full justify-end text-right"
      />
      {/* The step lines, with the Live page's view switch at their end, a row apart from the program's buttons. */}
      <div className="flex min-w-0 basis-full flex-wrap items-end justify-between gap-x-3 gap-y-1">
        <div className={cx("min-w-0 flex-1 basis-48", offline && "opacity-45")}>
          {/* The HUD's rows: NOW (THEN while the program waits for GO), then DONE, each value after
              the HUD's label in one label column, so both values start at one edge. */}
          <div className="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-2">
            <div className="contents" data-testid="program-now">
              <Label className="!tracking-[0.12em]">{activeLabel(a)}</Label>
              <Joined className="min-w-0 font-mono text-xs text-white/80" text={describeActive(a)} hold={describeActive(heldRun(a))} />
            </div>
            {timeLeft && (
              <div className="contents" data-testid="program-time-left">
                <Label className="!tracking-[0.12em]">{READOUT.done}</Label>
                <Joined className="min-w-0 font-mono text-xs text-neon-yellow/70" text={timeLeft} hold={describeTimeLeft(heldRun(a))} />
              </div>
            )}
          </div>
          {/* What PASS did, in Rust's words, under the buttons until the next cycle begins. */}
          {!wait && a.pass_note && (
            <div role="status" data-testid="program-pass-note" className="font-mono text-xs text-neon-cyan">
              {a.pass_note.sentence}
            </div>
          )}
        </div>
        {stepMap && <ViewSwitch {...stepMap} />}
      </div>
    </Panel>
  );
}

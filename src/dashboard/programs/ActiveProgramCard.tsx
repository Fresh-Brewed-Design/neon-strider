import { ChartNoAxesColumn } from "lucide-react";
import type { ButtonHTMLAttributes, CSSProperties } from "react";
import { Swap } from "../../components/Swap";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction, useBackendAction } from "../../components/useAction";
import { isMoving, startOf } from "../../state/linkStatus";
import { useAppSnapshot } from "../../state/useAppState";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow, WRAP_ITEM, WrapRow } from "../lineup";
import { Joined, Label, Panel } from "../ui";
import type { ActiveProgram } from "../../ipc";
import { cx, post } from "../util";
import { activeLabel, activeParts, describeActive, describeTimeLeft, endSub, endSubs, endTitle, nextSub, nextSubs, nextTitle, PASS_SUB, READOUT, waitTitle } from "./format";
import { heldRun, stepCode } from "./stepMap";

/**
 * Every head the NOW line can show for this run (`activeParts`): each step's code, place and
 * cycle, and the rest between cycles when it repeats.
 */
function heldHeads(a: ActiveProgram): string[] {
  // A long desk day's cycle count, so cycle 9 to 10 never grows the part.
  const run = heldRun(a);
  const heads = a.steps.map(
    (s, i) =>
      activeParts({ ...run, wait: null, phase: "walking", step_index: i, kind: s.kind ? { kind: s.kind, nth: 0, of: 0, label: stepCode(a.steps, i) } : undefined }).head,
  );
  if (a.repeat_every_minutes != null) heads.push(activeParts({ ...run, wait: null, phase: "resting" }).head);
  return heads;
}

/**
 * The NOW line on one line, never two: what the step is (its code, place and cycle), then its
 * reading. The step's part keeps the room of the widest any step of the run has and the reading
 * the room of its longest form (`heldRun`), so a tick or a new step never moves anything; where
 * the line is narrower, the step's part gives way to an ellipsis from its end (the cycle first),
 * whole in the tooltip. A wait for GO is one part, cut the same way.
 */
function NowLine({ a }: { a: ActiveProgram }) {
  const { head, tail } = activeParts(a);
  const heads = a.wait ? [] : heldHeads(a);
  const held = activeParts(heldRun(a)).tail;
  return (
    <span className="flex min-w-0 items-baseline gap-x-2 whitespace-nowrap font-mono text-xs text-white/80" title={describeActive(a)}>
      <span className="grid min-w-0 grid-cols-[minmax(0,max-content)] *:col-start-1 *:row-start-1 *:truncate">
        <span>{head}</span>
        {heads.map((h) => (
          <span key={h} className="ghost invisible" data-text={h} aria-hidden="true" />
        ))}
      </span>
      {tail && (
        <span className="shrink-0">
          <Swap shown={tail} all={held && held !== tail ? [held] : []} align="end" />
        </span>
      )}
    </span>
  );
}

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
  // The two halves share the switch's width, so it can take a line's width once it wraps under
  // the step lines.
  const option = (on: boolean) =>
    cx(
      "flex flex-1 items-center justify-center gap-1 px-2 uppercase leading-tight transition-colors",
      on ? "bg-neon-yellow/15 text-neon-yellow" : "text-white/60 hover:bg-white/5 hover:text-white",
    );
  return (
    <div
      role="group"
      aria-label="Step map or stats"
      className={cx(SIDE_CONTROLS, "flex overflow-hidden rounded border border-white/15 font-mono text-2xs font-bold tracking-[0.12em]")}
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

/** Keeps a number with its unit where a line wraps. */
const NBSP = "\u00a0";

/** The STEP_MAP switch sits level with the foot of the step lines beside it (`--side-align`). */
const SWITCH_AT_FOOT = { "--side-align": "end" } as CSSProperties;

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
        WRAP_ITEM,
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
      <Swap className="font-mono text-2xs font-normal normal-case tracking-normal opacity-80" shown={sub} all={subs} glitch />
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
        // The head with the buttons beside it, then the status lines and the step lines each in a
        // row of their own, so the buttons never squeeze them. 0.25rem between the rows, so
        // STEP_MAP's switch stands clear of the buttons above it.
        "flex flex-col gap-1 px-3 py-2",
        wait ? "border-l-4 border-neon-yellow bg-neon-yellow/10" : "border-neon-yellow/30",
        offline && "border-white/10 bg-transparent",
      )}
    >
      {/* The name keeps at least 8rem beside the buttons (a label and a program's name, a word or
          two a line, not a sentence); with less room the buttons wrap under it and take the
          card's width (lineup.css, side row and wrap row). */}
      <SideRow textMin="8rem" gap="0.5rem">
      {/* Offline, the program's state is the last your treadmill sent: it recedes as the stats do,
          and its label says so in place of RUNNING. */}
      <div className={cx(SIDE_TEXT, offline && "opacity-45")} data-testid="program-head">
        {wait && !offline ? (
          <div role="alert" className="break-words font-digital text-xs font-bold tracking-wider text-neon-yellow">{waitTitle(wait)}</div>
        ) : (
          <div className="flex min-w-0 flex-wrap items-baseline gap-x-2" data-testid="program-label-line">
            {offline ? (
              <Label tight className="min-w-0">Treadmill offline</Label>
            ) : (
              <Label tight className="min-w-0 text-neon-yellow/70">
                <Swap shown={a.paused ? PROGRAM_LABELS[1] : PROGRAM_LABELS[0]} all={PROGRAM_LABELS} align="start" glitch />
              </Label>
            )}
            {/* Wraps at its separator where it must, a speed never apart from its unit. */}
            {a.phase === "walking" && !offline && (
              <span className="font-mono text-xs text-white/60">
                {a.speed_kmh.toFixed(1)}
                {NBSP}km/h · {a.incline_pct.toFixed(1)}%
              </span>
            )}
          </div>
        )}
        <div className="break-words font-digital text-base font-bold leading-tight tracking-wider text-neon-yellow">{a.name}</div>
      </div>
      {/* Up to four buttons, in twos once they don't fit one row: HOLD and NEXT, then PASS and END. */}
      <WrapRow className={SIDE_CONTROLS} gap="0.25rem">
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
          sub={nextSub(a, moving)}
          subs={nextSubs(topKmh)}
          disabled={offline || control.pending}
          onClick={() => void control.run(post({ type: "program_skip" }))}
          title={offline ? OFFLINE_TITLE : nextTitle(a, moving)}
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
      </WrapRow>
      </SideRow>
      <ActionStatus
        pending={goWaiting && "Waiting for your treadmill to start…"}
        error={control.error ?? go.error ?? own?.failure}
        align="end"
      />
      {/* The step lines, with the Live page's view switch at their end, a row apart from the
          program's buttons: a side row, the switch beside the lines' foot while the lines keep
          12rem (a NOW line's few parts), else under them at the card's width. */}
      <SideRow gap="0.25rem 0.75rem" style={SWITCH_AT_FOOT}>
        <div className={cx(SIDE_TEXT, offline && "opacity-45")}>
          {/* The HUD's rows: NOW (THEN while the program waits for GO), then DONE, each value after
              the HUD's label in one label column, so both values start at one edge. */}
          <div className="grid grid-cols-[auto_minmax(0,1fr)] items-baseline gap-x-2">
            <div className="contents" data-testid="program-now">
              <Label tight>{activeLabel(a)}</Label>
              <NowLine a={a} />
            </div>
            {timeLeft && (
              <div className="contents" data-testid="program-time-left">
                <Label tight>{READOUT.done}</Label>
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
      </SideRow>
    </Panel>
  );
}

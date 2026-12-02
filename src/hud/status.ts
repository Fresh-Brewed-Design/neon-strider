import type { AppSnapshot, ConnectionSnapshot, MachineStatus } from "../ipc";
import { stasisClock } from "../format";
import { PLAIN } from "../names";
import { isMoving, linkState, linkView } from "../state/linkStatus";

/** live: cyan; idle: quiet cyan; busy: cyan link work (scanning, linking); down: red (link lost or failed); warn: yellow. */
export type LinkTone = "live" | "idle" | "busy" | "down" | "warn";

/** The header's word for each belt state while the link is up. */
const DECK_WORDS: Record<MachineStatus, { text: string; tone: LinkTone }> = {
  Running: { text: "RUNNING", tone: "live" },
  Starting: { text: "SPIN-UP", tone: "live" },
  Paused: { text: "STASIS", tone: "idle" },
  Stopping: { text: "SPIN-DOWN", tone: "idle" },
  Stopped: { text: "STANDBY", tone: "idle" },
};
const DECK_OFF = "DECK OFF";
const unknownStatus = (code: number) => `STATE ?${code}`;
/** The word while a relink click waits for the link to move. */
export const RELINK_PENDING = "LINKING…";

/**
 * The colour of the link's words while it is down or quiet, the header chip's and the status
 * row's alike. Red only for a link lost or failed (RELINK counts down after a drop). Scanning and
 * linking are work under way, in cyan. NO SIGNAL is a warning: linked, but quiet.
 */
export function linkDownTone(c: ConnectionSnapshot): LinkTone {
  const state = linkState(c).state;
  return state === "scanning" || state === "connecting" ? "busy" : state === "no_data" ? "warn" : "down";
}

/** The HUD header's status word and LED colour. */
export function linkLabel(s: AppSnapshot): { text: string; tone: LinkTone } {
  const state = linkState(s.connection).state;
  if (!s.connection.connected || state === "no_data") {
    const v = linkView(s.connection, s.platform.settings);
    return { text: v.hudLabel, tone: linkDownTone(s.connection) };
  }
  if (s.deck.unknown_status_code !== null) {
    // A status byte we don't know (screen off?): don't claim STANDBY.
    return { text: unknownStatus(s.deck.unknown_status_code), tone: "warn" };
  }
  // Standby: off or asleep, and it refuses starts.
  if (s.deck.standby) return { text: DECK_OFF, tone: "warn" };
  return DECK_WORDS[s.deck.status] ?? DECK_WORDS.Stopped;
}


/** A running program's label on the HUD: PAUSED while the program is paused. */
export const PROGRAM_LABELS = ["PROGRAM", "PAUSED"] as const;
export const programLabel = (paused: boolean) => (paused ? PROGRAM_LABELS[1] : PROGRAM_LABELS[0]);

/** DUMP's plain line: "stop now" while easy stop eases the belt down, else "end walk". */
export const DUMP_SUBS = ["end walk", "stop now"] as const;
export const dumpSub = (s: AppSnapshot) => (s.easy_stop.easing ? DUMP_SUBS[1] : DUMP_SUBS[0]);

/**
 * The STASIS clock while the belt is paused ("3:20", "1h05"): Rust's count of
 * the pause (`deck.paused_for_s`). Null while the belt isn't paused. Only
 * shown, in a place of its own: the panel's status row, the strip's stat slot
 * and the running strip's program line, never on a button.
 */
export function stasisClockOf(s: AppSnapshot): string | null {
  const p = s.deck.paused_for_s;
  return s.connection.connected && s.deck.status === "Paused" && p !== null ? stasisClock(p) : null;
}

/**
 * The belt's pause is the whole story: no program holds or waits for GO. Only then does the
 * STASIS clock add PAUSED; a held or waiting program says so on its own card.
 */
export function beltPauseOnly(s: AppSnapshot): boolean {
  return !s.active_program?.paused && !s.active_program?.wait;
}

/** What the header's link label does when clicked. */
export interface RelinkView {
  /** A click does something: wakes the watchdog (`connect_now`), or opens the dashboard's connect dialog. */
  clickable: boolean;
  /** No treadmill is saved: a click opens the dashboard's connect dialog (`open_connect_dialog`). */
  opensConnectDialog: boolean;
  /** The label while a click is being answered; otherwise `linkLabel`'s text. */
  text: string | null;
  /** Tooltip, when there is something to say. */
  title: string | null;
  /**
   * The label is the panel's one link control: a countdown to the next try, a failed try to
   * retry, or a click in flight. The status row says nothing then (`StatusRow`), and the row's
   * sentence is the label's tooltip and accessible name instead.
   */
  inChip: boolean;
}

/** Link states where "try the saved treadmill now" is the useful thing to do. */
const RELINKABLE = new Set(["reconnecting", "adapter_unavailable", "failed", "idle"]);
/** Link states whose label alone says what happens and offers the retry (see `RelinkView.inChip`). */
const IN_CHIP = new Set(["reconnecting", "failed"]);

const INERT: RelinkView = { clickable: false, opensConnectDialog: false, text: null, title: null, inChip: false };

/**
 * The HUD's link label as a button while the link is down and nothing is
 * already scanning or linking: "Retry now" for the saved treadmill, or, with
 * none saved yet (nothing to retry), "open the dashboard's connect dialog".
 * `pending` is a retry click still waiting for the link state to move.
 */
export function relinkView(c: ConnectionSnapshot, pending: boolean): RelinkView {
  const state = linkState(c).state;
  const down = !c.connected && RELINKABLE.has(state);
  if (!down) return INERT;
  if (!c.has_saved_device) {
    return { clickable: true, opensConnectDialog: true, text: null, title: "No treadmill saved yet. Click to pick one.", inChip: false };
  }
  if (pending) return { ...INERT, text: RELINK_PENDING, title: "Trying the saved treadmill now…", inChip: true };
  if (IN_CHIP.has(state)) {
    // The status row's sentence first, then why (the error), as the row and its tooltip said it.
    const why = state === "failed" ? linkView(c).headline : c.last_error?.message;
    return { clickable: true, opensConnectDialog: false, text: null, title: `${offlineText(c)}${why ? ` ${why}` : ""} Click to reconnect now.`, inChip: true };
  }
  // The dashboard's tooltip may end in its own "Click to …" hint.
  const title = linkView(c).title.replace(/\s*Click to [^.]*\.$/, "");
  const why = /[.?!]$/.test(title) ? title : `${title}.`;
  return { clickable: true, opensConnectDialog: false, text: null, title: `${why} Click to reconnect now.`, inChip: false };
}

/** Which link state a pending click is waiting to leave (the countdown ticking doesn't count). */
export const relinkKey = (c: ConnectionSnapshot) => `${c.connected}:${linkState(c).state}`;

/** The word a resume press goes by: GO on a paused program (Rust resumes it), RE-JACK on the belt. */
/** The two words a resume press can have, for a cell that keeps the room of both. */
export const RESUME_WORDS = ["GO", "RE-JACK"] as const;
export function resumeWord(snapshot: AppSnapshot): "GO" | "RE-JACK" {
  const a = snapshot.active_program;
  return a?.phase === "walking" && a.paused ? "GO" : "RE-JACK";
}

/** The plain line under the panel's start button (ENGAGE, GO) while the deck is asleep. Cards say WAKE_FIRST once instead. */
export const WAKE_FIRST_SUB = "wake deck first";

/**
 * The one sentence for a deck that is asleep or off: the start buttons' tooltip before a press, the
 * sit-too-long card's line, and Rust's refusal after one (`link::START_STANDBY`, the same words).
 */
export const WAKE_FIRST = "Wake your deck first from your treadmill console or remote.";

/**
 * ENGAGE's reason while the belt winds down after a stop: your treadmill refuses a start until the
 * belt is still (Rust's `link::START_SPINNING_DOWN`, the same words), so ENGAGE is off meanwhile.
 */
export const SPINNING_DOWN = "Your belt is still stopping. Press ENGAGE once it stops.";

/** The belt winds down after a stop: your treadmill refuses a start until it is still. */
export const spinningDown = (snapshot: AppSnapshot) => snapshot.connection.connected && snapshot.deck.status === "Stopping";

/**
 * The deck is linked but asleep or off (standby): it refuses every start and the app can't wake it,
 * so a start button says so before the press. A press still sends what it always does.
 */
export function deckAsleep(snapshot: AppSnapshot): boolean {
  return snapshot.connection.connected && snapshot.deck.standby && !isMoving(snapshot.deck);
}

/** Every word the main button takes (`engageLabel`), so it keeps one size in every state. */
export const ENGAGE_WORDS = ["ENGAGE", "STASIS", "HOLD", "RE-JACK", "GO", "WAKING…"] as const;

/**
 * A program walks a moving belt: the main button is the program's HOLD, the one pause on the
 * panel (the program card drops its own while the panel shows the main button). Resting, or
 * with no program, it pauses the belt (STASIS).
 */
export function holdsProgram(snapshot: AppSnapshot): boolean {
  const a = snapshot.active_program;
  return isMoving(snapshot.deck) && a?.phase === "walking" && !a.paused;
}

/**
 * A program rests on a still belt: the main button is GO, which ends the rest and starts the next
 * cycle at its first step's speed (Rust's `toggle_start` is SKIP REST here).
 */
export function endsRest(snapshot: AppSnapshot): boolean {
  return !isMoving(snapshot.deck) && snapshot.active_program?.phase === "resting";
}

/** The main button's plain line while it ends a rest (`endsRest`). */
const NEXT_CYCLE = "start cycle";

/** ENGAGE's plain line on a still belt: the speed a press starts it at. */
export const startLine = (kmh: number) => `start ${kmh.toFixed(1)} km/h`;

/** Every plain line under the main button (`engageSub`), so it keeps one size in every state. */
export function engageSubs(snapshot: AppSnapshot): string[] {
  const top = Math.max(snapshot.deck.max_speed_kmh, snapshot.deck.engage_speed_kmh);
  return [startLine(top), "pause belt", "pause program", "resume belt", "resume program", "start belt", NEXT_CYCLE, "starting", WAKE_FIRST_SUB];
}

/** What the main button sends: the program's pause while it holds one (`holdsProgram`), else Engage/Stasis. */
export function engageCommand(snapshot: AppSnapshot): { type: "program_pause" } | { type: "toggle_start" } {
  return holdsProgram(snapshot) ? { type: "program_pause" } : { type: "toggle_start" };
}

/** The main button's word, the same on the panel and the strip. */
export function engageLabel(snapshot: AppSnapshot): string {
  const { deck, connection } = snapshot;
  const moving = isMoving(deck);
  if (moving) return holdsProgram(snapshot) ? "HOLD" : "STASIS";
  if (connection.start_pending) return "WAKING…";
  // On a paused program the main button is its GO (Rust resumes the program).
  // During a rest it ends the rest: GO for the next cycle.
  if (resumeWord(snapshot) === "GO" || endsRest(snapshot)) return "GO";
  return deck.status === "Paused" ? "RE-JACK" : "ENGAGE";
}

/** What the main button does, in plain words: the small line under its codename. */
export function engageSub(snapshot: AppSnapshot): string {
  const { deck, connection } = snapshot;
  if (isMoving(deck)) return holdsProgram(snapshot) ? "pause program" : "pause belt";
  if (connection.start_pending) return "starting";
  if (deckAsleep(snapshot)) return WAKE_FIRST_SUB;
  // On a paused program the main button is its GO: it resumes the program, and
  // after a wait for GO it starts the belt (the program card's GO says the same).
  if (resumeWord(snapshot) === "GO") return snapshot.active_program?.wait ? "start belt" : "resume program";
  if (endsRest(snapshot)) return NEXT_CYCLE;
  return deck.status === "Paused" ? "resume belt" : startLine(deck.engage_speed_kmh);
}

/** The main button's tooltip, the same words as `engageSub` in a sentence. */
export function engageTitle(snapshot: AppSnapshot): string {
  const { deck, connection } = snapshot;
  if (isMoving(deck)) return holdsProgram(snapshot) ? "Hold your program." : "Pause your belt.";
  if (connection.start_pending) return "Waiting for your treadmill to start.";
  if (spinningDown(snapshot)) return SPINNING_DOWN;
  if (deckAsleep(snapshot)) return WAKE_FIRST;
  const a = snapshot.active_program;
  if (a?.phase === "walking" && a.paused) return a.wait ? "Start your belt and carry on with your program." : "Resume your program.";
  if (endsRest(snapshot)) return "End your rest and start your next cycle.";
  return deck.status === "Paused" ? "Resume your belt." : "Start your belt.";
}

/** DUMP's tooltip on the panel and the running strip: what it does, or why it is off. */
export function dumpTitle(snapshot: AppSnapshot): string {
  const { deck, connection } = snapshot;
  if (!connection.connected) return "Treadmill not connected.";
  if (deck.status === "Stopped") return "Your belt is already stopped.";
  if (deck.status === "Stopping") return "Your belt is already stopping.";
  return snapshot.easy_stop.easing ? "Stop your belt at once." : "Stop your belt and end your session.";
}

/**
 * What a press on a saved program's button sets: its first step's speed, as a bare number.
 * RUN PROGRAM's heading names the unit once (`FIRST_STEP_HEAD`), so no button repeats it.
 */
export function firstStepLine(p: AppSnapshot["programs"][number]): string {
  const kmh = p.steps[0]?.speed_kmh ?? 0;
  return kmh > 0 ? kmh.toFixed(1) : "still";
}

/** RUN PROGRAM's plain line beside its heading: what the number on each button is. */
export const FIRST_STEP_HEAD = "start speed km/h";

/** A plain line as a sentence: "treadmill offline" reads "Treadmill offline.". */
const sentence = (plain: string) => `${plain.charAt(0).toUpperCase()}${plain.slice(1)}.`;
/** NO_CARRIER's plain line as a sentence: "Treadmill offline." */
const OFFLINE = sentence(PLAIN.NO_CARRIER);
/** NO SIGNAL's plain line as a sentence: linked, but your treadmill sends nothing. */
export const NO_SIGNAL_LINE = sentence(PLAIN["NO SIGNAL"]);

/** The status row's words while no treadmill is linked (or NO SIGNAL): the link state in a few words, in the header chip's names. */
export function offlineText(connection: AppSnapshot["connection"]): string {
  const l = linkState(connection);
  switch (l.state) {
    case "scanning":
      return "Scanning for your treadmill.";
    case "connecting":
      return `Linking, try ${l.attempt} of ${l.of}.`;
    case "reconnecting":
      return `Link lost. RELINK in ${l.next_retry_s} s.`;
    case "no_data":
      return NO_SIGNAL_LINE;
    case "adapter_unavailable":
      return "Bluetooth off.";
    case "failed":
      return OFFLINE;
    default:
      return connection.has_saved_device ? OFFLINE : "No treadmill saved yet.";
  }
}

/** A connection in `link` state with no last error, for `OFFLINE_LINES`. */
const linkedAs = (link: NonNullable<ConnectionSnapshot["link"]>, saved: boolean) =>
  ({ connected: false, has_saved_device: saved, link }) as ConnectionSnapshot;

/**
 * Every line `offlineText` gives, counts at zero (every digit takes one room, #454), so the status
 * row can keep the room of the longest in every state (`StatusRow`'s reserve).
 */
export const OFFLINE_LINES: readonly string[] = [
  ...(
    [
      { state: "scanning" },
      { state: "connecting", attempt: 0, of: 0 },
      { state: "reconnecting", attempt: 0, next_retry_s: 0 },
      { state: "no_data", since_s: 0 },
      { state: "adapter_unavailable" },
      { state: "failed", message: "" },
    ] as const
  ).map((link) => offlineText(linkedAs(link, true))),
  offlineText(linkedAs({ state: "idle" }, false)),
].filter((line, i, all) => all.indexOf(line) === i);

/**
 * Who holds the belt at the quiet speed, and the speed that comes back after:
 * Quiet now (pressed on the HUD or in the tray, `calls.quiet_now`), or a call
 * (`calls.quiet_active`). Null while neither does.
 */
export function quietHold(snapshot: AppSnapshot): { by: "press" | "call"; back: number } | null {
  const c = snapshot.calls;
  if (c.quiet_now && c.quiet_now_back_kmh !== null) return { by: "press", back: c.quiet_now_back_kmh };
  if (c.quiet_active && c.call_back_kmh !== null) return { by: "call", back: c.call_back_kmh };
  return null;
}

/**
 * The widest words the link chip takes, laid unseen in the chip's cell so the
 * cell is one width whatever it reads (#420): a header that wrapped by the
 * status word moved every control under it. Deck words (RUNNING, SPIN-DOWN)
 * at their own spacing; link words as the relink button, at the link-down
 * spacing. The countdown's widest is RELINK 120S (`link.rs` RETRY_MAX).
 */
export const CHIP_SIZERS: readonly { text: string; kind: "deck" | "link" }[] = [
  { text: "SPIN-DOWN", kind: "deck" },
  { text: "NO_CARRIER", kind: "link" },
  { text: "RELINK 120S", kind: "link" },
  { text: "LINKING 3/3", kind: "link" },
  { text: "STATE ?255", kind: "link" },
];

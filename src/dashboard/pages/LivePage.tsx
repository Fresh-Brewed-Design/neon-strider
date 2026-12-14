import { useState, type ReactNode } from "react";
import { stasisClock } from "../../format";
import { dispatch, type AppSnapshot, type DeckSnapshot, type HudWidget } from "../../ipc";
import { linkView } from "../../state/linkStatus";
import { holdRepeats } from "../../components/useHoldRepeat";
import { snapToDeck, snapToLevel } from "../../state/deckSpeeds";
import { useAppSnapshot } from "../../state/useAppState";
import { statWidget } from "../../widgets/registry";
import { Axis, AxisPair } from "../live/Axis";
import { LiveStats } from "../live/LiveStats";
import { Transport } from "../live/Transport";
import { StepMap } from "../live/StepMap";
import { WalkReadout } from "../live/WalkReadout";
import { ActiveProgramCard } from "../programs/ActiveProgramCard";
import { readPref, writePref } from "../localPrefs";
import { StatusPill } from "../StatusPill";
import { MaintenanceBanner } from "../system/MaintenanceBanner";
import { CalibrateOffer } from "../system/calibration/CalibrateOffer";
import { useCalibrateOfferShown } from "../system/calibration/offerNotNow";
import { Page, Waiting } from "../ui";

const SPEED_PRESETS = [1.5, 2.5, 3, 4, 5, 6];

/** The units the VELOCITY and TILT cards show, so each card's unit keeps the room of the longer. */
const AXIS_UNITS = ["km/h", "%"];

/** Keeps a number with its unit where a line wraps. */
const NBSP = "\u00a0";

/**
 * Tilt presets from this treadmill's own range: its lowest step, a third,
 * two thirds and the top, so none falls outside what it can do.
 */
function tiltPresets(deck: DeckSnapshot): number[] {
  const top = deck.max_incline_level;
  // A level the deck skips is left out of the presets.
  const levels = [
    ...new Set([0, Math.round(top / 3), Math.round((2 * top) / 3), top].map((l) => snapToLevel(l, deck))),
  ];
  return levels.map((l) => deck.incline_offset_pct + l * deck.incline_pct_per_level);
}

/** The incline level nearest to a grade in percent. */
function levelForPct(deck: DeckSnapshot, pct: number): number {
  const per = deck.incline_pct_per_level;
  const raw = Math.abs(per) < 1e-6 ? 0 : Math.round((pct - deck.incline_offset_pct) / per);
  return snapToLevel(Math.max(0, Math.min(deck.max_incline_level, raw)), deck);
}

/** A warning in the page header, where it costs no height: this page is sized to fit 760x600. */
function headerNotice(s: AppSnapshot): ReactNode {
  let notice: { label: string; title: string; text: string };
  if (s.connection.link?.state === "no_data") {
    const view = linkView(s.connection, s.platform.settings);
    notice = { label: view.label, title: view.title, text: view.headline };
  } else if (s.connection.connected && s.deck.unknown_status_code !== null) {
    notice = {
      label: "STATE ?",
      title: "The log records each unknown treadmill status code.",
      text: `Treadmill state unknown (code ${s.deck.unknown_status_code})`,
    };
  } else if (s.connection.connected && s.deck.standby) {
    notice = { label: "DECK OFF", title: "Neon Strider can't wake a treadmill that is off or asleep.", text: "Treadmill is off or asleep" };
  } else {
    return null;
  }
  return (
    // At most 48ch wide (a readable line of the warning, two or three lines beside the title).
    <div role="status" className="flex max-w-[48ch] items-center gap-2 font-mono text-2xs leading-snug text-neon-yellow">
      <StatusPill bare tone="working" label={notice.label} title={notice.title} className="shrink-0" />
      <span className="min-w-0">{notice.text}</span>
    </div>
  );
}

/** The quiet speed QUIET eases to: the quiet setting, never under the deck's slowest (as on the HUD). */
function quietKmh(s: AppSnapshot): number {
  return Math.max(s.calls.quiet_kmh, s.deck.min_speed_kmh);
}

/**
 * QUIET // DAMPED while Quiet now (the HUD's QUIET or the tray's) holds the belt at the quiet speed,
 * with the speed a second press puts back: the HUD's QUIET line, in the header so it costs no height.
 */
function quietNotice(s: AppSnapshot): ReactNode {
  const { quiet_now, quiet_now_back_kmh: back } = s.calls;
  if (!quiet_now || back === null) return null;
  return (
    // The headline, then the sentence beside it or under it; each wraps at its spaces where it
    // must, a speed never apart from its unit.
    <div
      role="status"
      title="QUIET is on the HUD and in the tray menu."
      className="flex flex-wrap items-baseline justify-end gap-x-2 font-mono text-2xs leading-snug text-neon-yellow"
    >
      <span className="font-bold tracking-[0.08em]">QUIET // DAMPED {quietKmh(s).toFixed(1)}{NBSP}km/h</span>
      <span>QUIET again puts {back.toFixed(1)}{NBSP}km/h back.</span>
    </div>
  );
}

/** The header's right side: the maintenance banner, then QUIET's hold and a warning under it. */
function headerActions(s: AppSnapshot): ReactNode {
  const quiet = quietNotice(s);
  const notice = headerNotice(s);
  if (!s.maintenance?.due && !(quiet && notice)) return quiet ?? notice;
  return (
    <div className="flex flex-col items-end gap-0.5">
      {s.maintenance?.due && <MaintenanceBanner />}
      {quiet}
      {notice}
    </div>
  );
}

/**
 * The STASIS clock while the belt is paused: how long the pause has lasted (Rust's
 * `deck.paused_for_s`, the HUD's STASIS line). It sits in Velocity's title row beside the pin, a
 * row the pin already makes tall enough, so nothing moves and Re-jack keeps its plain line. Where
 * the row is short of room the title row wraps it under the name, and the time stays.
 */
function stasisClockStatus(s: AppSnapshot): ReactNode {
  const p = s.deck.paused_for_s;
  if (!s.connection.connected || s.deck.status !== "Paused" || p === null) return null;
  return (
    <span
      role="status"
      data-testid="live-stasis-clock"
      title="Time since your belt paused."
      aria-label={`STASIS ${stasisClock(p)}`}
      className="flex flex-wrap items-baseline gap-x-1.5 whitespace-nowrap font-mono text-2xs font-bold text-neon-cyan"
    >
      <span className="tracking-[0.15em]">STASIS</span>
      <span className="tabular-nums tracking-[0.04em]">{stasisClock(p)}</span>
    </span>
  );
}

/** STRIDE_FIT's mark on the speed slider, or none while it is unset. Only a mark: the slider still goes to the top. */
function strideFitMark(deck: DeckSnapshot) {
  const fit = deck.stride_fit_kmh;
  if (fit === null || fit === undefined) return null;
  return {
    value: fit,
    // Lower case with its unit, as the HUD's STRIDE_FIT line says it.
    label: `fit ${fit.toFixed(1)} km/h`,
    title: `Your stride fits your treadmill up to ${fit.toFixed(1)} km/h.`,
  };
}

/** Which of STEP_MAP or the stats shows while a program runs; STEP_MAP until switched. */
const STEP_MAP_PREF = "liveStepMap";

/** The Live page control a target came from. */
type NoteFrom = "speed" | "tilt";

/**
 * The Live page. `onCalibrate` opens System, Calibration from the first-connect offer, which
 * shows here in the place of the stats or STEP_MAP, under the controls and the program card, so
 * its arrival and NOT NOW never move them and the page still fits 760x600 without scrolling.
 */
export function LivePage({ onCalibrate }: { onCalibrate?: () => void } = {}) {
  const s = useAppSnapshot();
  // Which control sent last, and the deck's note showing at that press: that
  // note is about an older target (a program step, the HUD), so it stays off
  // the control. A press on the control that already shows a note keeps it.
  const [sent, setSent] = useState<{ from: NoteFrom; before: string | null } | null>(null);
  const [mapOpen, setMapOpen] = useState(() => readPref(STEP_MAP_PREF) !== "closed");
  const offerShown = useCalibrateOfferShown();
  const toggleMap = () => {
    writePref(STEP_MAP_PREF, mapOpen ? "closed" : "open");
    setMapOpen(!mapOpen);
  };
  if (s && !s.deck.target_note && sent) setSent(null);
  const sentFrom = (from: NoteFrom) => {
    if (sent?.from !== from) setSent({ from, before: s?.deck.target_note ?? null });
  };
  const noteFor = (from: NoteFrom) =>
    sent?.from === from && s?.deck.target_note !== sent.before ? (s?.deck.target_note ?? null) : null;
  if (!s) return <Waiting />;
  const { deck } = s;
  const offline = !s.connection.connected;
  // A held − or + keeps stepping only while the belt runs (HOLD_JACK).
  const repeats = holdRepeats(s);
  const pinned = new Set<HudWidget>(s.hud.widgets);
  const calOffer = Boolean(onCalibrate && offerShown);
  const showMap = !calOffer && Boolean(s.active_program && mapOpen);
  return (
    // `fitHeader`: in a short window (a large Windows text size) the title gives its height to the
    // controls; the rail already marks Live, and a warning in the header still shows.
    <Page
      codename="LOCOMOTION_DECK"
      title="Live"
      actions={headerActions(s)}
      fitHeader
    >
      {/* In order: what the belt does and the controls that change it, the program while one runs,
          then the numbers. Warnings sit in the header, and the calibration offer and the stats come
          after the controls, so nothing that arrives moves a control. */}
      <div className="flex min-h-full flex-col gap-1.5">
        <AxisPair>
          <Axis
            title="Velocity"
            wheelHint="Scroll to change speed."
            wheel={s.wheel_steps.enabled}
            tone="cyan"
            unit="km/h"
            units={AXIS_UNITS}
            actual={deck.speed_kmh}
            target={deck.target_speed_kmh}
            // The lowest setting is the belt's floor: only Pause or Stop take it to 0.
            min={deck.min_speed_kmh}
            max={Math.max(deck.max_speed_kmh, deck.min_speed_kmh + 0.1)}
            step={0.1}
            presets={SPEED_PRESETS}
            formatPreset={(v) => v.toFixed(1)}
            disabled={offline}
            onSet={(kmh) => {
              sentFrom("speed");
              return dispatch({ type: "set_speed", kmh });
            }}
            repeats={repeats}
            onNudge={(up, held) => {
              sentFrom("speed");
              return dispatch(held ? { type: "nudge_repeat", incline: false, up } : { type: "nudge_speed", up });
            }}
            note={noteFor("speed")}
            snap={(kmh) => snapToDeck(kmh, deck)}
            mark={strideFitMark(deck)}
            pin={{ widget: "VELOCITY", pinned: pinned.has("VELOCITY") }}
            status={stasisClockStatus(s)}
            spark={statWidget("VELOCITY")?.spark?.(s) ?? null}
          />
          <Axis
            title="Tilt"
            wheelHint="Scroll to change incline."
            wheel={s.wheel_steps.enabled}
            tone="magenta"
            unit="%"
            units={AXIS_UNITS}
            actual={deck.incline_pct}
            target={deck.target_incline_pct}
            min={deck.incline_offset_pct}
            max={Math.max(deck.max_incline_pct, deck.incline_offset_pct + 0.1)}
            step={Math.max(Math.abs(deck.incline_pct_per_level), 0.1)}
            presets={tiltPresets(deck)}
            formatPreset={(v) => `${v.toFixed(1)}%`}
            disabled={offline}
            onSet={(pct) => {
              sentFrom("tilt");
              return dispatch({ type: "set_incline_level", level: levelForPct(deck, pct) });
            }}
            repeats={repeats}
            onNudge={(up, held) => {
              sentFrom("tilt");
              return dispatch(held ? { type: "nudge_repeat", incline: true, up } : { type: "nudge_incline", up });
            }}
            note={noteFor("tilt")}
            pin={{ widget: "INCLINE", pinned: pinned.has("INCLINE") }}
          />
        </AxisPair>

        <Transport s={s} />

        <ActiveProgramCard mainHold stepMap={{ open: mapOpen, onToggle: toggleMap }} />

        {/* The offer stands in the place of the stats or STEP_MAP (no taller than them), so its
            arrival and NOT NOW move nothing above it; they come back once it goes. Above the
            program card it would push the page past 600 px. */}
        {calOffer && onCalibrate ? (
          <CalibrateOffer compact onCalibrate={onCalibrate} />
        ) : showMap && s.active_program ? (
          <StepMap a={s.active_program} readout={<WalkReadout s={s} />} offline={offline} />
        ) : (
          <LiveStats s={s} roomy={!s.active_program} />
        )}
      </div>
    </Page>
  );
}

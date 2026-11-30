import { climbM, formatClock, formatDuration, km, lifetimeKm } from "../format";
import type { AppSnapshot, DailyQuotaSnapshot, HudWidget, PulseTarget, ZoneBand } from "../ipc";
import { PLAIN } from "../names";
import { MIN_SPAN_BPM, MIN_SPAN_KMH, type SparkData } from "./spark";

export type Accent = "cyan" | "magenta" | "yellow" | "green";

export interface StatReading {
  value: string;
  /** The target the value counts towards, shown between value and unit: "/ 5.0" (DAILY_QUOTA). */
  of?: string;
  unit?: string;
}

export interface StatWidget {
  id: HudWidget;
  /** Short label shown on the HUD. */
  label: string;
  /** The stat's one name: the Live tile's title and the HUD page's row. */
  codename: string;
  /** The plain meaning, the small grey line under the codename; none where the codename is already plain. */
  plain?: string;
  accent: Accent;
  read: (s: AppSnapshot) => StatReading;
  /**
   * The value's longest form, from the same formatter as `read` (#454): the
   * value keeps its room, so the unit beside it stays put as digits come and go.
   */
  hold?: (s: AppSnapshot) => string;
  /** A spark chart under the value, drawn from the snapshot; null shows none. */
  spark?: (s: AppSnapshot) => SparkData | null;
  /** A heart rate zone beside the value, with Rust's under/in/over; null shows none. */
  zone?: (s: AppSnapshot) => ZoneBand | null;
  /** A cool-down step's pulse target beside the value, with Rust's word for where the pulse is; null shows none. */
  target?: (s: AppSnapshot) => PulseTarget | null;
  /** DAILY_QUOTA's bar at the foot of the cell, with Rust's share; null shows none. */
  quota?: (s: AppSnapshot) => DailyQuotaSnapshot | null;
  /** A short line under the value; null shows none. */
  detail?: (s: AppSnapshot) => string | null;
  /** The detail's longest form, from the same formatter, so the line keeps its room (#454). */
  detailHold?: (s: AppSnapshot) => string;
  /** False keeps `detail` off the HUD panel's stat cell, where its line would make every panel taller. */
  panelDetail?: boolean;
  /** A stat of the walk on the belt (time, distance, steps): the HUD dims it while the belt is still. */
  walk?: boolean;
  /** The HUD keeps a zone line's room under the value while true, so a zone step coming or going moves nothing. */
  reserveZone?: (s: AppSnapshot) => boolean;
  /** The HUD keeps the spark chart's room under the value while it has none, so a chart coming or going moves nothing. */
  reserveSpark?: boolean | ((s: AppSnapshot) => boolean);
}

/** Speed and incline: one decimal. */
const tenths = (v: number) => v.toFixed(1);
/** A walk or a day reaches 10 km: two whole digits. */
const TWO_DIGIT_KM = 10_000;
/** Heart rate reaches three digits. */
const THREE_DIGITS = 100;
/** A long desk day's walk reaches four digits of kcal and five of steps. */
const LONG_DAY_KCAL = 1000;
const LONG_DAY_STEPS = 10_000;
const LONGEST_ODOMETER_KM = 999.9;
/** A long walk on incline reaches four digits of metres climbed (10 km at 10 % is 1000 m). */
const LONG_CLIMB_M = 1000;
const HOUR_S = 3600;
/** A day's walking or PC time reaches two-digit hours. */
const LONG_DAY_S = 10 * HOUR_S;

/**
 * Every stat the app can show, defined once. The dashboard cards and the HUD
 * both render from this list, so a stat can't drift between the two.
 * CONTROLS and PROGRAMS are interactive modules, not stats, and are rendered
 * by their own components.
 */
export const STAT_WIDGETS: StatWidget[] = [
  {
    id: "VELOCITY",
    label: "VEL",
    codename: "VELOCITY",
    plain: PLAIN.VELOCITY,
    accent: "cyan",
    read: (s) => ({ value: tenths(s.deck.speed_kmh), unit: "KM/H" }),
    hold: (s) => tenths(Math.max(s.deck.max_speed_kmh, s.deck.speed_kmh)),
    // The belt's speed over the last 10 minutes; Rust sends none while that
    // window holds no walk, so there is no chart.
    spark: (s) => (s.speed_trace.length > 0 ? { points: s.speed_trace, minSpan: MIN_SPAN_KMH, zone: null } : null),
    // The chart comes with the first walk and goes 10 minutes after the last,
    // so the HUD cell keeps its room and the controls under it never move.
    reserveSpark: true,
  },
  {
    id: "INCLINE",
    label: "TILT",
    codename: "TILT",
    plain: PLAIN.TILT,
    accent: "magenta",
    read: (s) => ({ value: tenths(s.deck.incline_pct), unit: "%" }),
    hold: (s) => tenths(Math.max(s.deck.max_incline_pct, s.deck.incline_pct)),
  },
  {
    id: "ALTITUDE_GAIN",
    walk: true,
    label: "CLIMB",
    codename: "ALTITUDE_GAIN",
    plain: PLAIN.ALTITUDE_GAIN,
    accent: "magenta",
    read: (s) => ({ value: climbM(s.session.climb_m), unit: "M" }),
    hold: (s) => climbM(Math.max(LONG_CLIMB_M, s.session.climb_m)),
  },
  {
    id: "TIMER",
    walk: true,
    label: "TIME",
    codename: "DECK_CYCLES",
    plain: PLAIN.DECK_CYCLES,
    accent: "cyan",
    read: (s) => ({ value: formatClock(s.session.duration_s) }),
    // Room for the hours from the start, so the hour adds nothing beside it.
    hold: (s) => formatClock(Math.max(HOUR_S, s.session.duration_s)),
  },
  {
    id: "DISTANCE",
    walk: true,
    label: "DIST",
    codename: "DISPLACEMENT",
    plain: PLAIN.DISPLACEMENT,
    accent: "cyan",
    read: (s) => ({ value: km(s.session.distance_m), unit: "KM" }),
    hold: (s) => km(Math.max(TWO_DIGIT_KM, s.session.distance_m)),
  },
  {
    id: "STEPS",
    walk: true,
    label: "STEPS",
    codename: "LOCOMOTION_INC",
    plain: PLAIN.LOCOMOTION_INC,
    accent: "cyan",
    read: (s) => ({ value: s.session.steps.toString() }),
    hold: (s) => Math.max(LONG_DAY_STEPS, s.session.steps).toString(),
  },
  {
    id: "CADENCE",
    walk: true,
    label: "CADENCE",
    codename: "GAIT_TEMPO",
    plain: PLAIN.GAIT_TEMPO,
    accent: "cyan",
    // The deck's own steps over the last 20 s; "--" while its counter isn't
    // live or the belt isn't running (Rust sends none, never speed over stride).
    read: (s) => ({ value: s.session.cadence_spm === null ? "--" : s.session.cadence_spm.toString(), unit: "SPM" }),
    hold: (s) => Math.max(THREE_DIGITS, s.session.cadence_spm ?? 0).toString(),
  },
  {
    id: "CALORIES",
    walk: true,
    label: "BURN",
    codename: "METABOLIC_BURN",
    plain: PLAIN.METABOLIC_BURN,
    accent: "cyan",
    read: (s) => ({ value: Math.round(s.session.calories).toString(), unit: "KCAL" }),
    hold: (s) => Math.round(Math.max(LONG_DAY_KCAL, s.session.calories)).toString(),
  },
  {
    id: "DAILY",
    label: "TODAY",
    codename: "DAILY_TOTAL",
    plain: PLAIN.DAILY_TOTAL,
    accent: "green",
    read: (s) => ({ value: km(s.session.daily_distance_m), of: dailyOf(s), unit: "KM" }),
    hold: (s) => km(Math.max(TWO_DIGIT_KM, s.session.daily_distance_m)),
    // DAILY_QUOTA's bar, only while a daily target is set.
    quota: (s) => (s.daily_quota.target_km === null ? null : s.daily_quota),
    // On the Live tile, the HUD strip and STEP_MAP's readout; the HUD panel keeps its height.
    detail: (s) => todayTimeDetail(s),
    detailHold: (s) => unbroken(Math.max(LONG_DAY_S, s.session.daily_time_s)),
    panelDetail: false,
  },
  {
    id: "NEURAL",
    label: "FLOW",
    codename: "NEURAL_FLUIDITY",
    plain: PLAIN.NEURAL_FLUIDITY,
    accent: "yellow",
    read: (s) => ({ value: Math.round(s.neural.factor * 100).toString(), unit: "%" }),
    hold: () => "100",
  },
  {
    id: "ODOMETER",
    label: "ODO",
    codename: "LIFETIME_ODOMETER",
    plain: PLAIN.LIFETIME_ODOMETER,
    accent: "yellow",
    // Whole km at 1000 and up, so the HUD cell never outgrows its column.
    read: (s) => ({ value: lifetimeKm(s.odometer.distance_km), unit: "KM" }),
    // 999.9 is the widest it gets: from 1000 it drops the decimal.
    hold: () => lifetimeKm(LONGEST_ODOMETER_KM),
  },
  {
    id: "PC_WALK_SHARE",
    label: "WALKED",
    // Desk time, like DESK_SYNC's desk days: the computer in use, on any OS.
    codename: "DESK TIME WALKED",
    plain: PLAIN["DESK TIME WALKED"],
    accent: "green",
    read: (s) => pcWalkShareReading(s),
    hold: () => "100",
    detail: (s) => pcWalkShareDetail(s),
    detailHold: (s) => `${unbroken(Math.max(LONG_DAY_S, s.pc_walk_share.walked_s))} of ${unbroken(Math.max(LONG_DAY_S, s.pc_walk_share.active_s))}`,
  },
  {
    id: "HEART_RATE",
    label: "HR",
    codename: "PULSE_RATE",
    plain: PLAIN.PULSE_RATE,
    accent: "cyan",
    // "--" until a sensor is picked and sending.
    read: (s) => ({ value: s.heart_rate.bpm === null ? "--" : s.heart_rate.bpm.toString(), unit: "BPM" }),
    hold: (s) => Math.max(THREE_DIGITS, s.heart_rate.bpm ?? 0).toString(),
    // Rust sends no history while no sensor is picked: no chart.
    spark: (s) =>
      s.heart_rate.history.length > 0
        ? {
            points: s.heart_rate.history,
            minSpan: MIN_SPAN_BPM,
            zone: s.heart_rate.zone,
            target: s.heart_rate.cool_down?.target_bpm ?? null,
          }
        : null,
    // Rust sends a zone only while a zone step runs with a sensor picked.
    zone: (s) => s.heart_rate.zone,
    // And a pulse target only while a cool-down step that ends on heart rate runs.
    target: (s) => s.heart_rate.cool_down,
    // A zone or target line comes and goes only with the steps of a running program that has
    // one (a heart zone, or a cool-down that ends on the pulse), with a sensor picked. Only then
    // does the HUD keep the two lines' room; any other walk leaves no empty space under HR.
    reserveZone: (s) => s.heart_rate.sensor !== null && (s.active_program?.steps.some((step) => step.zone != null || step.pulse_end != null) ?? false),
    // The chart comes with the sensor's first reading, so a picked sensor keeps its room.
    reserveSpark: (s) => s.heart_rate.sensor !== null,
  },
];

/** A length of time that stays on one line: a non-breaking space inside it. */
const unbroken = (seconds: number) => formatDuration(seconds).replace(" ", " ");

/** DAILY_QUOTA's target after DAILY_TOTAL's km, "/ 5.0", kept on one line; none while no target is set. */
export function dailyOf(s: AppSnapshot): string | undefined {
  const target = s.daily_quota.target_km;
  return target === null ? undefined : `/\u00a0${target.toFixed(1)}`;
}

/** Today's walking time beside DAILY_TOTAL's km, e.g. "2h 14m"; none before the first walk of the day. */
export function todayTimeDetail(s: AppSnapshot): string | null {
  return s.session.daily_time_s > 0 ? unbroken(s.session.daily_time_s) : null;
}

/** Today's walked share of active PC time; "--" until Rust has enough PC time to give one. */
export function pcWalkShareReading(s: AppSnapshot): StatReading {
  const pct = s.pc_walk_share.share_pct;
  return { value: pct === null ? "--" : pct.toString(), unit: "%" };
}

/** Walked time of today's PC time, e.g. "2h 10m of 5h 40m"; none before the PC is used today. */
export function pcWalkShareDetail(s: AppSnapshot): string | null {
  const { active_s, walked_s } = s.pc_walk_share;
  if (active_s <= 0) return null;
  // Each duration stays on one line, with a plain space around "of".
  return `${unbroken(walked_s)} of ${unbroken(active_s)}`;
}

/** A stat's tooltip where only its short label shows: "DECK_CYCLES: walk time". */
export function statTitle(w: StatWidget): string {
  return w.plain ? `${w.codename}: ${w.plain}` : w.codename;
}

const BY_ID = new Map(STAT_WIDGETS.map((w) => [w.id, w]));

export function statWidget(id: HudWidget): StatWidget | undefined {
  return BY_ID.get(id);
}

export interface ModuleWidget {
  id: HudWidget;
  label: string;
  description: string;
}

/** Interactive HUD modules (not single values). */
export const MODULE_WIDGETS: ModuleWidget[] = [
  { id: "CONTROLS", label: "Controls", description: "belt buttons" },
  { id: "PROGRAMS", label: "Programs", description: "program buttons" },
];

export function widgetName(id: HudWidget): string {
  return statWidget(id)?.codename ?? MODULE_WIDGETS.find((m) => m.id === id)?.label ?? id;
}

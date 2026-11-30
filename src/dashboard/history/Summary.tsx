import type { ReactNode } from "react";
import type { Change, WeeklySummary, WeekStats } from "../../ipc";
import { Joined, Label, Panel } from "../ui";
import { cx, TONE_TEXT } from "../util";
import { climbM, formatDuration } from "../../format";
import { ProgramTag } from "./ProgramTag";
import { formatChange, formatDeskDays } from "./weekly";

/**
 * A week: its km in white (a plain number away from the HUD), and for last week the change
 * against the week before, in dim white with what it is measured against. A change is a fact,
 * not a success or a warning, so it takes no colour.
 */
function WeekCell({ title, week, change }: { title: string; week: WeekStats; change?: Change }) {
  const chip = change ? formatChange(change) : null;
  return (
    <div className="min-w-0">
      <Label>{title}</Label>
      <div className="flex flex-wrap items-baseline gap-x-2">
        <span className="font-digital text-xl text-white">{week.distance_km.toFixed(1)}</span>
        <span className="font-mono text-xs text-white/60">km</span>
        {chip && (
          <span className="font-mono text-xs text-white/60" title="Km per desk day, against the week before.">
            {chip.tone === "new" ? "new" : `${chip.text} vs week before`}
          </span>
        )}
      </div>
      <Joined
        className="font-mono text-xs text-white/60"
        text={`${formatDeskDays(week)} · ${formatDuration(week.duration_s)} · ${week.sessions} ${week.sessions === 1 ? "session" : "sessions"}`}
      />
    </div>
  );
}

/** This week and last week, from Rust's weekly summary. */
export function WeeklyPanel({ weekly }: { weekly: WeeklySummary }) {
  return (
    // Side by side while each week gets 10rem; a large Windows text size stacks them.
    <Panel className="grid grid-cols-[repeat(auto-fit,minmax(10rem,1fr))] gap-3 p-3">
      <WeekCell title="This week" week={weekly.this_week} />
      <div className="border-l border-white/10 pl-3">
        <WeekCell title="Last week" week={weekly.last_week} change={weekly.distance_change} />
      </div>
    </Panel>
  );
}

/** One total: white like every plain number off the HUD, or the stat's own colour (CLIMB's magenta). */
function SummaryStat({ label, value, unit, tone = "text-white" }: { label: string; value: string; unit?: string; tone?: string }) {
  return (
    <div className="min-w-0">
      <Label>{label}</Label>
      <div className="flex items-baseline gap-1">
        <span className={cx("font-digital text-xl", tone)}>{value}</span>
        {unit && <span className="font-mono text-xs text-white/60">{unit}</span>}
      </div>
    </div>
  );
}

/** Rust's totals for a time frame or day. */
export interface Totals {
  meters: number;
  seconds: number;
  kcal: number;
  sessions: number;
  /** ALTITUDE_GAIN over the range. */
  climb_m: number;
}

/**
 * Totals of every saved walk in the time frame or day, summed by Rust, under the name of that range;
 * narrowed to one program, the page sums the listed walks of that program instead.
 * `picker` (the time frame tabs) sits in its heading row, on the block it changes; until Rust's
 * totals arrive (`null`) the values read `--` and the tabs stay where they are.
 */
export function TotalsPanel({
  totals,
  heading,
  picker,
  program = null,
  note = null,
}: {
  /** The range the totals cover, as the page names it ("Last 7 days"). */
  heading: string;
  picker?: ReactNode;
  totals: Totals | null;
  /** The program History is narrowed to, tagged beside the heading. */
  program?: string | null;
  /** A plain line under the heading, such as which walks the totals count. */
  note?: string | null;
}) {
  const t = totals;
  return (
    // One row of four while each total gets 6rem (its label and a value like 12h 30m); a large
    // Windows text size wraps them onto more rows.
    <Panel className="grid grid-cols-[repeat(auto-fit,minmax(6rem,1fr))] gap-3 p-3">
      <div className="col-span-full flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
        <span className="flex min-w-0 items-center gap-2">
          <Label className="shrink-0 text-neon-cyan">{heading}</Label>
          {program && <ProgramTag name={program} />}
        </span>
        {picker}
        {note && <p className="basis-full font-mono text-[11px] text-white/60">{note}</p>}
      </div>
      <SummaryStat label="Distance" value={t ? (t.meters / 1000).toFixed(1) : "--"} unit="km" />
      <SummaryStat label="Time" value={t ? formatDuration(t.seconds) : "--"} />
      <SummaryStat label="Sessions" value={t ? String(t.sessions) : "--"} />
      <SummaryStat label="Burn" value={t ? String(Math.round(t.kcal)) : "--"} unit="kcal" />
      {/* ALTITUDE_GAIN once the range holds a walk that went uphill: CLIMB, in climb's magenta. */}
      {t && t.climb_m > 0 && <SummaryStat label="Climb" value={climbM(t.climb_m)} unit="m" tone={TONE_TEXT.magenta} />}
    </Panel>
  );
}

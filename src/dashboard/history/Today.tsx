import { useEffect, useState } from "react";
import type { TimelineMark, TodayTimeline } from "../../ipc";
import { errorText } from "../../components/useAction";
import { formatDate } from "../../format";
import { DeskDayRepository } from "../../services/db/repositories/deskDayRepository";
import { cx } from "../util";
import { Label, Panel } from "../ui";
import { todayKey } from "./sessions";
import { hourTicks, MARK_WORDS, runTitle, todayText } from "./todayText";

const MARK_CLASS: Record<TimelineMark, string> = {
  walked: "bg-neon-cyan shadow-[0_0_6px_rgba(0,243,255,0.6)]",
  desk: "bg-white/35",
  away: "bg-white/5",
};

/** Legend order: the two marks that mean PC use first. */
const LEGEND: TimelineMark[] = ["walked", "desk", "away"];

/** Where a minute sits along the strip, in percent. */
function at(t: TodayTimeline, minute: number): number {
  const span = Math.max(1, t.now_min - t.start_min);
  return ((minute - t.start_min) / span) * 100;
}

type Fetched = { day: string; timeline: TodayTimeline | null; error: string | null };

/** A past day's strip from its saved slots, fetched each time `day` changes. */
function useDayTimeline(day: string | null) {
  const [got, setGot] = useState<Fetched | null>(null);
  useEffect(() => {
    if (!day) return;
    let alive = true;
    DeskDayRepository.getTimeline(day).then(
      (timeline) => {
        if (alive) setGot({ day, timeline, error: null });
      },
      (e: unknown) => {
        if (alive) setGot({ day, timeline: null, error: errorText(e) });
      },
    );
    return () => {
      alive = false;
    };
  }, [day]);
  // A result for another day is stale: the new day is still loading.
  const current = got && got.day === day ? got : null;
  return { loading: day !== null && current === null, timeline: current?.timeline ?? null, error: current?.error ?? null };
}

/**
 * The day's runs of away, at the PC and walking. With no day picked (or today picked) it is
 * today from the first PC input to now, from Rust's live snapshot; a past day picked in the
 * calendar shows that day's saved slots under its date.
 */
export function TodayPanel({ timeline, day = null }: { timeline: TodayTimeline | null; day?: string | null }) {
  const past = day !== null && day !== todayKey() ? day : null;
  const fetched = useDayTimeline(past);
  if (!past) return timeline ? <StripPanel heading="Today" name="Today's timeline" timeline={timeline} /> : null;

  const date = formatDate(new Date(`${past}T00:00:00`).getTime());
  const note = fetched.loading
    ? { text: `Loading 5-minute slots for ${date}…`, error: false }
    : fetched.error
      ? { text: `Could not load 5-minute slots for ${date}: ${fetched.error}`, error: true }
      : fetched.timeline
        ? null
        : { text: `No 5-minute slots saved for ${date}.`, error: false };
  return <StripPanel heading={date} name={`Timeline for ${date}`} timeline={fetched.timeline} note={note} />;
}

function StripPanel({
  heading,
  name,
  timeline,
  note = null,
}: {
  heading: string;
  name: string;
  timeline: TodayTimeline | null;
  /** One line in the strip's place while it loads, fails or has nothing saved. */
  note?: { text: string; error: boolean } | null;
}) {
  return (
    <Panel className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <Label>{heading}</Label>
        {/* Sized to its text, so a row too narrow for all three moves the legend down before it wraps the sentence. */}
        <p className="min-w-0 flex-auto font-mono text-xs leading-snug text-white/60">
          {timeline && !note ? todayText(timeline) : ""}
        </p>
        <ul aria-label="Legend" className="flex flex-wrap gap-x-3 gap-y-1">
          {LEGEND.map((m) => (
            <li key={m} className="flex items-center gap-1.5 font-mono text-xs text-white/60">
              <span aria-hidden className={cx("h-2.5 w-2.5 rounded-sm", MARK_CLASS[m], m === "away" && "ring-1 ring-inset ring-white/25")} />
              {MARK_WORDS[m]}
            </li>
          ))}
        </ul>
      </div>
      {/* The note and the strip share one grid cell, so the panel keeps its height while a day loads. */}
      <div data-testid="day-strip" className="grid">
        <div className={cx("[grid-area:1/1]", note && "invisible")} aria-hidden={note ? true : undefined}>
          {timeline && !note ? <Strip name={name} timeline={timeline} /> : <StripRoom />}
        </div>
        {note && (
          <p
            role={note.error ? "alert" : "status"}
            className={cx("self-center font-mono text-xs leading-snug [grid-area:1/1]", note.error ? "text-red-400" : "text-white/60")}
          >
            {note.text}
          </p>
        )}
      </div>
    </Panel>
  );
}

/** The room the strip and its hour labels take, empty. */
function StripRoom() {
  return (
    <div>
      <div className="h-3.5" />
      <div className="mt-1 h-[1.1em] font-mono text-xs leading-none" />
    </div>
  );
}

function Strip({ name, timeline }: { name: string; timeline: TodayTimeline }) {
  const ticks = hourTicks(timeline);
  return (
    <div>
      <ul aria-label={name} className="relative h-3.5 overflow-hidden rounded-sm bg-white/5">
        {timeline.runs.map((run) => {
          const title = runTitle(run);
          const left = at(timeline, run.start_min);
          return (
            <li
              key={run.start_min}
              title={title}
              aria-label={title}
              className={cx("absolute inset-y-0", MARK_CLASS[run.mark])}
              style={{ left: `${left}%`, width: `${at(timeline, run.end_min) - left}%` }}
            />
          );
        })}
      </ul>
      <div aria-hidden className="relative mt-1 h-[1.1em] font-mono text-xs leading-none text-white/60">
        {ticks.map((h) => {
          const pct = at(timeline, h * 60);
          // Labels at the ends stay inside the panel.
          const shift = pct < 6 ? "0%" : pct > 94 ? "-100%" : "-50%";
          return (
            <span
              key={h}
              className="absolute top-0 whitespace-nowrap"
              style={{ left: `${pct}%`, transform: `translateX(${shift})` }}
            >
              {String(h).padStart(2, "0")}
            </span>
          );
        })}
      </div>
    </div>
  );
}

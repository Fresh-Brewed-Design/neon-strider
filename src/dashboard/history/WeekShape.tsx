import { useEffect, useState } from "react";
import type { WeekShape } from "../../ipc";
import { errorText } from "../../components/useAction";
import { PLAIN } from "../../names";
import { DeskDayRepository } from "../../services/db/repositories/deskDayRepository";
import { LINEUP_ITEM, Lineup } from "../lineup";
import { Label, Panel, PlainLine } from "../ui";
import { cx } from "../util";
import { useLocalDate } from "./useLocalDate";
import { weekdayDays, weekdayHint, weekdayKm, weekdayName, weekShapeText } from "./weekShapeText";

type Fetched = { shape: WeekShape | null; error: string | null };

/**
 * WEEK_SHAPE from Rust, fetched again each time `refresh` changes (a walk saved or deleted) and
 * when the local date does, since Rust leaves today out of the averages (#605).
 */
function useWeekShape(refresh: string): Fetched | null {
  const [got, setGot] = useState<Fetched | null>(null);
  const today = useLocalDate();
  useEffect(() => {
    let alive = true;
    DeskDayRepository.getWeekShape().then(
      (shape) => {
        if (alive) setGot({ shape, error: null });
      },
      (e: unknown) => {
        if (alive) setGot((old) => ({ shape: old?.shape ?? null, error: errorText(e) }));
      },
    );
    return () => {
      alive = false;
    };
  }, [refresh, today]);
  return got;
}

/**
 * The usual km on each weekday, Monday to Friday, over recent desk days, from Rust's
 * `week_shape`. Each bar is the weekday's average; the line under it counts its desk days, so a
 * thin sample shows. `hideEmpty` leaves the card out while it has nothing to show.
 */
export function WeekShapePanel({ refresh, hideEmpty = false }: { refresh: string; hideEmpty?: boolean }) {
  const got = useWeekShape(refresh);
  const shape = got?.shape ?? null;
  if (!got || (hideEmpty && !got.error && (shape?.desk_days ?? 0) === 0)) return null;
  // The tallest average fills the bar's height; the others are its share of it.
  const top = Math.max(0, ...(shape?.days ?? []).map((d) => d.avg_km));
  return (
    <Panel className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-baseline gap-x-3">
        <div className="shrink-0">
          <Label>WEEK_SHAPE</Label>
          <PlainLine text={PLAIN.WEEK_SHAPE} />
        </div>
        {shape && <p className="min-w-0 flex-1 font-mono text-xs leading-snug text-white/60">{weekShapeText(shape)}</p>}
      </div>
      {got.error && <p className="font-mono text-xs text-red-400">Could not load weekday averages: {got.error}</p>}
      {shape && shape.desk_days > 0 && (
        <Lineup role="list" aria-label="Average km by weekday" lines={4} className="grid-cols-5 gap-x-1.5" lineGap="0.25rem">
          {shape.days.map((d) => {
            const hint = weekdayHint(d, shape.weeks);
            const share = top > 0 ? d.avg_km / top : 0;
            return (
              <div key={d.weekday} role="listitem" title={hint} aria-label={hint} className={cx(LINEUP_ITEM, "min-w-0")}>
                {/* 3rem: tall enough to tell the bars apart, short enough to sit with WALL_CLOCK. */}
                <div aria-hidden className="relative h-12 overflow-hidden rounded-sm bg-white/5">
                  {share > 0 && (
                    <div
                      className="absolute inset-x-0 bottom-0 rounded-sm bg-neon-cyan shadow-[0_0_6px_rgba(0,243,255,0.6)]"
                      style={{ height: `${share * 100}%` }}
                    />
                  )}
                </div>
                <span aria-hidden className="font-mono text-xs font-bold uppercase tracking-[0.12em] text-white/80">
                  {weekdayName(d.weekday)}
                </span>
                <span aria-hidden className="font-mono text-xs leading-tight text-white/85">
                  {weekdayKm(d)}
                </span>
                <span aria-hidden className="font-mono text-xs leading-tight text-white/60">
                  {weekdayDays(d)}
                </span>
              </div>
            );
          })}
        </Lineup>
      )}
    </Panel>
  );
}

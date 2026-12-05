import type { WeekdayShape, WeekShape } from "../../ipc";

/** Keeps a number on one line with its unit. */
const NBSP = "00a0";

/** Short weekday names, ISO order: index 1 is Monday. */
const WEEKDAY = ["", "Mon", "Tue", "Wed", "Thu", "Fri"];

/** `Mon` for ISO weekday 1. */
export function weekdayName(weekday: number): string {
  return WEEKDAY[weekday] ?? "";
}

function deskDays(n: number): string {
  return `${n} desk ${n === 1 ? "day" : "days"}`;
}

/** The km under a bar: `2.1 km`, or `--` for a weekday with no desk days. */
export function weekdayKm(day: WeekdayShape): string {
  return day.desk_days === 0 ? "--" : `${day.avg_km.toFixed(1)}${NBSP}km`;
}

/** The count under a bar: `6 days`, so a thin sample shows. */
export function weekdayDays(day: WeekdayShape): string {
  return `${day.desk_days}${NBSP}${day.desk_days === 1 ? "day" : "days"}`;
}

/** A bar's hint: `Fri: 2.1 km over 6 desk days`. */
export function weekdayHint(day: WeekdayShape, weeks: number): string {
  const name = weekdayName(day.weekday);
  if (day.desk_days === 0) return `${name}: no desk days in ${weeks} weeks`;
  return `${name}: ${day.avg_km.toFixed(1)} km over ${deskDays(day.desk_days)}`;
}

/** The plain sentence beside WEEK_SHAPE. */
export function weekShapeText(shape: WeekShape): string {
  if (shape.desk_days === 0) return `No weekday desk days in ${shape.weeks} weeks.`;
  return `Average km per weekday over ${deskDays(shape.desk_days)} in ${shape.weeks} weeks.`;
}

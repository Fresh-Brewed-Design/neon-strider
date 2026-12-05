import { invoke } from "@tauri-apps/api/core";
import type { TodayTimeline, WeekShape } from "../../../ipc";
import { DayTimelineSchema, WeekShapeSchema } from "../schema";

/** Saved desk days (`desk_days`), read from Rust's database and checked against the schema. */
export const DeskDayRepository = {
  /** The strip of a local day (`YYYY-MM-DD`) from its saved slots; null when none were saved. */
  async getTimeline(day: string): Promise<TodayTimeline | null> {
    const raw = await invoke<unknown>("desk_day_timeline", { day });
    return raw == null ? null : DayTimelineSchema.parse(raw);
  },
  /** WEEK_SHAPE: the average km on each weekday's recent desk days, Monday to Friday. */
  async getWeekShape(): Promise<WeekShape> {
    return WeekShapeSchema.parse(await invoke<unknown>("week_shape"));
  },
};

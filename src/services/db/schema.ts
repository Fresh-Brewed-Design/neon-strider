// Shapes of the session rows Rust reads from SQLite. Rows are parsed on the way
// in, so a schema change in Rust fails loudly here instead of rendering nonsense.

import { z } from "zod";

export const SessionSchema = z.object({
  id: z.number().optional(),
  start_time: z.number(),
  end_time: z.number(),
  duration_seconds: z.number().default(0),
  distance_meters: z.number().default(0),
  raw_distance_meters: z.number().default(0),
  calories: z.number().default(0),
  /** The recorded steps: the deck's count with double steps dropped, or the estimate. */
  steps: z.number().default(0),
  /** The deck's own step count, doubles kept; 0 when the deck counted nothing. */
  raw_steps: z.number().default(0),
  /** Distance over stride from the calibration. */
  estimated_steps: z.number().default(0),
  avg_speed: z.number().default(0),
  raw_avg_speed: z.number().default(0),
  avg_incline: z.number().default(0),
  strava_id: z.string().nullable().default(null),
  neural_heat: z.number().default(0),
  neural_ticks: z.number().default(0),
  last_hardware_time: z.number().default(0),
  /** Beats per minute over the walk; null for a walk without a heart rate sensor. */
  avg_heart_rate: z.number().nullable().default(null),
  max_heart_rate: z.number().nullable().default(null),
  /** The programs the walk ran, joined with " + "; null for a walk without one. */
  program_name: z.string().nullable().default(null),
  /** The programs the walk ran by id (#603), in run order; History's filter and tags go by these. */
  program_runs: z.array(z.object({ id: z.number().nullable(), name: z.string() })).default([]),
  /** Steps a minute from the deck's footfall sensor over the walk; null on a deck that counts nothing. */
  avg_cadence: z.number().nullable().default(null),
  /** ALTITUDE_GAIN: metres climbed on the walk; 0 for a flat one. */
  climb_m: z.number().default(0),
  /** DATA_HAVEN holds a copy of the walk (History's backed-up marker). */
  backed_up: z.boolean().default(false),
  /** The device that recorded a walk DATA_HAVEN pulled (#554); "" while its name is unknown; null for a walk recorded here. */
  from_device: z.string().nullable().default(null),
});

export const SampleSchema = z.object({
  id: z.number().optional(),
  session_id: z.number(),
  timestamp: z.number(),
  speed: z.number(),
  raw_speed: z.number().default(0),
  incline: z.number(),
  distance: z.number().default(0),
  raw_distance: z.number().default(0),
  steps: z.number().default(0),
  raw_steps: z.number().default(0),
  estimated_steps: z.number().default(0),
  /** Beats per minute from HEART_LINK in that second; null without a reading. */
  heart_rate: z.number().nullable().default(null),
  /** Steps a minute from the deck's footfall sensor in that second; null without one. */
  cadence: z.number().nullable().default(null),
});

/** A desk day's strip (Rust's `TodayTimeline`), as `desk_day_timeline` returns it. */
export const DayTimelineSchema = z.object({
  start_min: z.number(),
  now_min: z.number(),
  slot_min: z.number(),
  runs: z.array(
    z.object({
      start_min: z.number(),
      end_min: z.number(),
      mark: z.enum(["away", "desk", "walked"]),
    }),
  ),
});

/** WEEK_SHAPE (Rust's `WeekShape`), as `week_shape` returns it: Monday to Friday. */
export const WeekShapeSchema = z.object({
  days: z.array(
    z.object({
      weekday: z.number(),
      avg_km: z.number(),
      desk_days: z.number(),
    }),
  ),
  desk_days: z.number(),
  weeks: z.number(),
});

/** PROGRAM_TALLY (Rust's `ProgramTally`), one row of what `program_tally` returns. */
export const ProgramTallySchema = z.object({
  program_id: z.number(),
  walks: z.number(),
  meters: z.number(),
  last_end_ms: z.number(),
});

export type Session = z.infer<typeof SessionSchema>;
export type Sample = z.infer<typeof SampleSchema>;

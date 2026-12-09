// TIME_LEFT (#668) for the mocked DAILY_QUOTA and MARK_STOP: the minutes of walking a distance
// left takes. Mirrors `time_left.rs` in Rust: the belt's speed while it runs, else today's average
// walking speed, else none; whole minutes, "under 1 min", hours as h and min.
import { snapshot } from "../mockState";

/** `time_left::MIN_PACE_KMH` and `MIN_AVERAGE_S`. */
const MIN_PACE_KMH = 0.5;
const MIN_AVERAGE_S = 60;

/** `time_left::pace_kmh` over the mock snapshot. */
export function pace(): number | null {
  const { deck, session } = snapshot;
  if (deck.status === "Running" && deck.speed_kmh >= MIN_PACE_KMH) return deck.speed_kmh;
  if (session.daily_time_s < MIN_AVERAGE_S || session.daily_distance_m <= 0) return null;
  const average = session.daily_distance_m / 1000 / (session.daily_time_s / 3600);
  return Number.isFinite(average) && average >= MIN_PACE_KMH ? average : null;
}

/** `time_left::minutes`. */
export function minutesLeft(leftKm: number, kmh: number | null): number | null {
  if (kmh === null || !Number.isFinite(kmh) || kmh < MIN_PACE_KMH) return null;
  if (!Number.isFinite(leftKm) || leftKm <= 0) return null;
  const raw = (leftKm / kmh) * 60;
  return raw < 1 ? 0 : Math.round(raw);
}

/** `time_left::text`. */
export function timeLeftText(minutes: number | null): string {
  if (minutes === null) return "";
  if (minutes === 0) return "under 1 min";
  if (minutes < 60) return `${minutes} min`;
  return minutes % 60 === 0 ? `${Math.floor(minutes / 60)} h` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

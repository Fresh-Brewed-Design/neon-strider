// ZONE_LEDGER: how a walk's moving time with a heart rate reading splits across heart zones,
// each a share of the max heart rate (MAX_HR), from the samples History's chart already loaded.
// GEAR_SPREAD's twin: the same sample timing and moving-only rule. Pure, so the rules are
// tested apart from the panel.
import { formatDuration } from "../../format";
import { STILL_KMH, sampleSeconds, type SpeedPoint } from "./gearShares";

/** What ZONE_LEDGER reads from a sample: GEAR_SPREAD's time and speed plus the heart rate. */
export interface HeartPoint extends SpeedPoint {
  /** Beats per minute saved with that second; null without a reading. */
  heartRate: number | null;
}

/**
 * The zones, as % of MAX_HR: five 10 % bands from 50 %, the common five-zone scale. The app has
 * no banded scale of its own (program zones are a range per step), so these are the bands.
 * Each band holds its bottom and runs up to the next one's bottom; the last has no top.
 */
export const ZONE_FLOORS_PCT = [50, 60, 70, 80, 90] as const;

/**
 * Seconds with readings a walk needs before ZONE_LEDGER shows. The pulse takes about a minute to
 * follow a change in effort (the zone trim's 58 s time constant), so under a minute of readings
 * the split says more about the sensor linking than about the walk.
 */
export const MIN_READING_S = 60;

/** One segment of the bar: a zone (its index in `ZONE_FLOORS_PCT`, or -1 under 50 %) and its seconds. */
export interface ZoneShare {
  /**
   * The band's index in `ZONE_FLOORS_PCT`; -1 for readings under 50 %. Those keep their own
   * entry instead of folding into 50 to 60 %: a warm-up or a slow stretch at 40 % would
   * otherwise read as time in the first zone.
   */
  zone: number;
  seconds: number;
}

/** The zone a reading falls in: -1 under 50 % of `maxBpm`, else its band. */
function zoneOf(bpm: number, maxBpm: number): number {
  let zone = -1;
  // Compared multiplied out, so 133 of 190 is 70 % on the dot, never 69.999 by rounding.
  ZONE_FLOORS_PCT.forEach((floor, i) => {
    if (bpm * 100 >= floor * maxBpm) zone = i;
  });
  return zone;
}

/**
 * Seconds in each zone, lowest first, only zones with time. A sample counts while the belt moves
 * and it has a reading, for the gap to the next sample capped as GEAR_SPREAD caps it. Empty with
 * no usable MAX_HR or under `MIN_READING_S` of readings.
 */
export function zoneLedger(points: HeartPoint[], maxBpm: number | null): ZoneShare[] {
  if (maxBpm === null || !Number.isFinite(maxBpm) || maxBpm <= 0) return [];
  const sorted = [...points].sort((a, b) => a.timestamp - b.timestamp);
  const byZone = new Map<number, number>();
  let total = 0;
  sorted.forEach((p, i) => {
    if (!Number.isFinite(p.speedKmh) || p.speedKmh < STILL_KMH) return;
    if (p.heartRate === null || !Number.isFinite(p.heartRate) || p.heartRate <= 0) return;
    const seconds = sampleSeconds(p.timestamp, sorted[i + 1]?.timestamp);
    if (seconds <= 0) return;
    const zone = zoneOf(p.heartRate, maxBpm);
    byZone.set(zone, (byZone.get(zone) ?? 0) + seconds);
    total += seconds;
  });
  if (total < MIN_READING_S) return [];
  return [...byZone].map(([zone, seconds]) => ({ zone, seconds })).sort((a, b) => a.zone - b.zone);
}

/** The zone's range: "60 to 70 %", "90 % and up", or "under 50 %". */
export function zoneName(zone: number): string {
  if (zone < 0) return `under ${ZONE_FLOORS_PCT[0]} %`;
  const top = ZONE_FLOORS_PCT[zone + 1];
  return top === undefined ? `${ZONE_FLOORS_PCT[zone]} % and up` : `${ZONE_FLOORS_PCT[zone]} to ${top} %`;
}

/** The legend's words for a segment: "60 to 70 % 12m". */
export function zoneLabel(share: ZoneShare): string {
  return `${zoneName(share.zone)} ${formatDuration(share.seconds)}`;
}

/** The zone's range in bpm for `maxBpm`, for the segment's tooltip: "114 to 133 bpm". */
export function zoneBpm(zone: number, maxBpm: number): string {
  const bpm = (pct: number) => Math.round((pct / 100) * maxBpm);
  if (zone < 0) return `under ${bpm(ZONE_FLOORS_PCT[0])} bpm`;
  const top = ZONE_FLOORS_PCT[zone + 1];
  return top === undefined ? `${bpm(ZONE_FLOORS_PCT[zone])} bpm and up` : `${bpm(ZONE_FLOORS_PCT[zone])} to ${bpm(top)} bpm`;
}

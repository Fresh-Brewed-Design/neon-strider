// SECTOR_TIMES: the moving time each whole kilometre of a walk took, and the part-kilometre
// after the last one, from the samples History's chart already loaded. GEAR_SPREAD's sibling:
// the same sample timing and moving-only rule. Pure, so the rules are tested apart from the panel.
import { STILL_KMH, sampleSeconds, type SpeedPoint } from "./gearShares";

/** What SECTOR_TIMES reads from a sample: GEAR_SPREAD's time and speed plus the distance saved with it. */
export interface DistancePoint extends SpeedPoint {
  /** The session's distance so far in metres (`samples.distance`), counted from 0 for each saved session. */
  distanceM: number;
}

/** One row: a whole kilometre, or the part-kilometre the walk ended on. */
export interface Sector {
  /** 1 for the first kilometre; the part-kilometre takes the number after the last whole one. */
  index: number;
  /** 1000 for a whole kilometre, less for the part-kilometre. */
  meters: number;
  /** Moving seconds spent on those metres. */
  seconds: number;
  whole: boolean;
}

const KM_M = 1000;
/**
 * The shortest part-kilometre that gets its own row: 10 m is 0.01 km, the smallest the row's
 * label shows. A shorter tail (the walk ended a few steps past a kilometre) is left off, with
 * its few seconds.
 */
const MIN_PART_M = 10;
/** Float slack when a kilometre fills from many sample-sized gains. */
const EPS_M = 1e-6;

/**
 * Each whole kilometre's moving seconds, then the part-kilometre after them; empty when the walk
 * has no whole kilometre.
 *
 * Distance comes from the saved samples, not from speed: each sample carries the session's
 * distance so far (the same calibrated metres the walk's own distance is saved from), so the
 * metres between two samples are the difference of their distances. A joined row (History merges
 * walks a few minutes apart) starts again from 0 at each saved session; a distance that falls
 * marks that start, and the next sample's distance is the new session's metres so far. Summed,
 * the rows come to the sum of each session's last sample distance, the walk's own distance up to
 * the last save.
 *
 * Time follows GEAR_SPREAD: a sample stands for the gap to the next one (capped the same way),
 * and counts only while the belt moves. The seconds between two samples spread over the metres
 * between them, so a kilometre that ends between two samples splits that gap's time by distance.
 */
export function sectorTimes(points: DistancePoint[]): Sector[] {
  const sorted = [...points].sort((a, b) => a.timestamp - b.timestamp);
  const sectors: Sector[] = [];
  let cur: Sector = { index: 1, meters: 0, seconds: 0, whole: false };

  const add = (gain: number, seconds: number) => {
    if (gain <= 0) {
      cur.seconds += seconds;
      return;
    }
    let left = gain;
    while (left > EPS_M) {
      const take = Math.min(left, KM_M - cur.meters);
      cur.meters += take;
      cur.seconds += (seconds * take) / gain;
      left -= take;
      if (cur.meters >= KM_M - EPS_M) {
        sectors.push({ ...cur, meters: KM_M, whole: true });
        cur = { index: cur.index + 1, meters: 0, seconds: 0, whole: false };
      }
    }
  };

  sorted.forEach((p, i) => {
    const next = sorted[i + 1];
    const moving = Number.isFinite(p.speedKmh) && p.speedKmh >= STILL_KMH;
    const seconds = moving ? sampleSeconds(p.timestamp, next?.timestamp) : 0;
    let gain = 0;
    if (next && Number.isFinite(next.distanceM) && Number.isFinite(p.distanceM)) {
      const step = next.distanceM - p.distanceM;
      gain = step >= 0 ? step : Math.max(next.distanceM, 0);
    }
    add(gain, seconds);
  });

  if (sectors.length === 0) return [];
  if (cur.meters >= MIN_PART_M) sectors.push(cur);
  return sectors;
}

/** The row's name: "KM 3" for a whole kilometre, "0.43 km" for the part-kilometre (floored, so it never reads 1.00). */
export function sectorName(sector: Sector): string {
  return sector.whole ? `KM ${sector.index}` : `${(Math.floor(sector.meters / 10) / 100).toFixed(2)} km`;
}

/** A sector's time: m:ss, or h:mm:ss from an hour up. */
export function sectorClock(seconds: number): string {
  const t = Math.max(0, Math.round(seconds));
  const h = Math.floor(t / 3600);
  const m = Math.floor((t % 3600) / 60);
  const ss = String(t % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** The sector's average moving speed, "5.2 km/h"; null with no moving time to divide by. */
export function sectorSpeed(sector: Sector): string | null {
  if (sector.seconds <= 0) return null;
  return `${(sector.meters / 1000 / (sector.seconds / 3600)).toFixed(1)} km/h`;
}

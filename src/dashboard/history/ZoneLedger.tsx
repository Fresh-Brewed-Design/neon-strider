import { useMemo } from "react";
import { PLAIN } from "../../names";
import { Label, PlainLine } from "../ui";
import { ZONE_FLOORS_PCT, zoneBpm, zoneLabel, zoneLedger, type HeartPoint } from "./zoneShares";

/** The faintest a zone's yellow gets, so the lowest zone still reads as yellow on the dark row (GEAR_SPREAD's cyan floor). */
const FAINTEST = 0.35;

/**
 * Each zone's yellow, the heart rate line's colour on the chart above: the lowest zone faintest,
 * the top zone full, fixed per zone so a shade means the same zone on every walk. Readings under
 * 50 % are grey (null), apart from the zones.
 */
function shade(zone: number): number | null {
  if (zone < 0) return null;
  return FAINTEST + ((1 - FAINTEST) * zone) / (ZONE_FLOORS_PCT.length - 1);
}

function Swatch({ shade, className }: { shade: number | null; className: string }) {
  return shade === null ? (
    <span aria-hidden className={`${className} bg-white/25`} />
  ) : (
    <span aria-hidden className={`${className} bg-neon-yellow`} style={{ opacity: shade }} />
  );
}

/**
 * ZONE_LEDGER under GEAR_SPREAD: one bar split by the moving time the heart rate spent in each
 * zone of `maxBpm`, and a legend with each zone's time. Nothing for a walk without enough heart
 * rate readings (`MIN_READING_S`).
 */
export function ZoneLedger({ points, maxBpm }: { points: HeartPoint[]; maxBpm: number | null }) {
  const shares = useMemo(() => zoneLedger(points, maxBpm), [points, maxBpm]);
  if (shares.length === 0 || maxBpm === null) return null;
  const labels = shares.map(zoneLabel);
  return (
    <section aria-label="Time in each heart zone" className="mt-3 flex flex-col gap-1.5">
      <div>
        <Label>ZONE_LEDGER</Label>
        <PlainLine text={PLAIN.ZONE_LEDGER} />
      </div>
      <div role="img" aria-label={labels.join(", ")} className="flex h-2 gap-px overflow-hidden rounded-sm bg-white/5">
        {shares.map((s, i) => {
          const tone = shade(s.zone);
          return (
            <span
              key={s.zone}
              title={`${labels[i]}, ${zoneBpm(s.zone, maxBpm)}`}
              className={`min-w-0 ${tone === null ? "bg-white/25" : "bg-neon-yellow"}`}
              style={{ flex: `${s.seconds} 1 0`, ...(tone === null ? {} : { opacity: tone }) }}
            />
          );
        })}
      </div>
      <ul aria-hidden className="flex flex-wrap gap-x-4 gap-y-0.5 font-mono text-xs text-white/60">
        {shares.map((s, i) => (
          <li key={s.zone} className="flex items-center gap-1.5" title={zoneBpm(s.zone, maxBpm)}>
            <Swatch shade={shade(s.zone)} className="inline-block size-2.5 shrink-0 rounded-sm" />
            <span className="text-white/85">{labels[i]}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

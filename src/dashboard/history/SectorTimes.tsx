import { useMemo } from "react";
import { PLAIN } from "../../names";
import { Label, PlainLine } from "../ui";
import { sectorClock, sectorName, sectorSpeed, sectorTimes, type DistancePoint } from "./sectorShares";

/**
 * SECTOR_TIMES under ZONE_LEDGER: one entry per whole kilometre with its moving time and average
 * speed, then the part-kilometre the walk ended on. The entries wrap like GEAR_SPREAD's legend,
 * so a long walk adds lines instead of one tall column. Nothing for a walk under a kilometre.
 */
export function SectorTimes({ points }: { points: DistancePoint[] }) {
  const sectors = useMemo(() => sectorTimes(points), [points]);
  if (sectors.length === 0) return null;
  return (
    <section aria-label="Time for each kilometre" className="mt-3 flex flex-col gap-1.5">
      <div>
        <Label>SECTOR_TIMES</Label>
        <PlainLine text={PLAIN.SECTOR_TIMES} />
      </div>
      <ol className="flex flex-wrap gap-x-4 gap-y-0.5 font-mono text-xs text-white/60">
        {sectors.map((s) => {
          const speed = sectorSpeed(s);
          return (
            <li key={s.index} className="flex items-baseline gap-1.5">
              <span>{sectorName(s)}</span>
              <span className="text-white/85">{sectorClock(s.seconds)}</span>
              {speed !== null && <span>{speed}</span>}
            </li>
          );
        })}
      </ol>
    </section>
  );
}

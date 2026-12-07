import { useMemo } from "react";
import { PLAIN } from "../../names";
import { Label, PlainLine } from "../ui";
import { gearLabel, gearSpread, type GearShare, type SpeedPoint } from "./gearShares";

/** The faintest a speed's cyan gets, so the slowest segment still reads as cyan on the dark row. */
const FAINTEST = 0.35;

/**
 * Each speed's cyan: the slowest faintest, the fastest full, so the bar reads slow to fast.
 * The folded rest is grey (null), apart from every named speed.
 */
function shades(shares: GearShare[]): (number | null)[] {
  const named = shares.filter((s) => s.kmh !== null).length;
  let rank = 0;
  return shares.map((s) => {
    if (s.kmh === null) return null;
    const share = named > 1 ? rank / (named - 1) : 1;
    rank += 1;
    return FAINTEST + (1 - FAINTEST) * share;
  });
}

function Swatch({ shade, className }: { shade: number | null; className: string }) {
  return shade === null ? (
    <span aria-hidden className={`${className} bg-white/25`} />
  ) : (
    <span aria-hidden className={`${className} bg-neon-cyan`} style={{ opacity: shade }} />
  );
}

/**
 * GEAR_SPREAD under a History walk's chart: one bar split by the time the belt ran at each
 * speed, and a legend with each speed's time. Nothing when the walk has no moving sample.
 */
export function GearSpread({ points }: { points: SpeedPoint[] }) {
  const shares = useMemo(() => gearSpread(points), [points]);
  if (shares.length === 0) return null;
  const tones = shades(shares);
  const labels = shares.map(gearLabel);
  return (
    <section aria-label="Time at each belt speed" className="mt-3 flex flex-col gap-1.5">
      <div>
        <Label>GEAR_SPREAD</Label>
        <PlainLine text={PLAIN.GEAR_SPREAD} />
      </div>
      <div role="img" aria-label={labels.join(", ")} className="flex h-2 gap-px overflow-hidden rounded-sm bg-white/5">
        {shares.map((s, i) => (
          <span
            key={s.kmh ?? "other"}
            title={labels[i]}
            className={`min-w-0 ${tones[i] === null ? "bg-white/25" : "bg-neon-cyan"}`}
            style={{ flex: `${s.seconds} 1 0`, ...(tones[i] === null ? {} : { opacity: tones[i] }) }}
          />
        ))}
      </div>
      <ul aria-hidden className="flex flex-wrap gap-x-4 gap-y-0.5 font-mono text-xs text-white/60">
        {shares.map((s, i) => (
          <li key={s.kmh ?? "other"} className="flex items-center gap-1.5">
            <Swatch shade={tones[i]} className="inline-block size-2.5 shrink-0 rounded-sm" />
            <span className="text-white/85">{labels[i]}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

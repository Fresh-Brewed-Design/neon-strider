import type { AppSnapshot, HudWidget } from "../../ipc";
import { STAT_WIDGETS, statTitle } from "../../widgets/registry";
import { cx, TONE_TEXT } from "../util";
import { StatValue } from "../../widgets/StatValue";

/** The walk's stats STEP_MAP keeps in view: time, distance and today's distance and walking time. */
const READOUT_IDS: HudWidget[] = ["TIMER", "DISTANCE", "DAILY"];
const READOUT = READOUT_IDS.map((id) => STAT_WIDGETS.find((w) => w.id === id)!);

/**
 * One line of the walk's stats for STEP_MAP's header, read from the same
 * widgets as the stat tiles, so the map can stay open without hiding them.
 */
export function WalkReadout({ s }: { s: AppSnapshot }) {
  return (
    // With no treadmill linked the stats are the last ones it sent, dimmed as on the HUD.
    <span
      role="group"
      aria-label="Walk stats"
      className={cx("flex flex-wrap items-baseline gap-x-3 font-mono text-[11px]", !s.connection.connected && "opacity-45")}
    >
      {READOUT.map((w) => {
        const { unit } = w.read(s);
        const detail = w.detail?.(s);
        return (
          <span key={w.id} className="whitespace-nowrap" title={statTitle(w)}>
            <span className="text-white/60">{w.label}</span>{" "}
            <span className={cx("font-digital tracking-wider", TONE_TEXT[w.accent])}>
              <StatValue def={w} snapshot={s} />
            </span>
            {unit && <span className="text-white/60"> {unit}</span>}
            {/* Today's walking time ends the line, so nothing after it moves as it grows. */}
            {detail && <span className="text-white/60"> · {detail}</span>}
          </span>
        );
      })}
    </span>
  );
}

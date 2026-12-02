import type { AppSnapshot, HudWidget } from "../../ipc";
import { QuotaBar } from "../../widgets/QuotaBar";
import { Sparkline } from "../../widgets/Sparkline";
import { StatValue } from "../../widgets/StatValue";
import { statWidget, type StatWidget } from "../../widgets/registry";
import { Codename, Label, Panel, PlainLine } from "../ui";
import { cx, TONE_TEXT } from "../util";
import { PinToggle } from "./PinToggle";
import { OTHER_GROUPS, WALK_GROUP, type StatGroup } from "./statGroups";
import { TargetReadout } from "./TargetReadout";
import { ZoneReadout } from "./ZoneReadout";

/**
 * The line height of the small lines under a codename (its plain line, the line under its number):
 * 1.2 of the 11 px text, a line close enough to read as one with the codename above it.
 */
const SMALL_LINE = "leading-[1.2]";

/** A unit as the dashboard writes it: lower case after a space, and "%" against its number. */
const unitText = (unit: string) => (unit === "%" ? unit : ` ${unit.toLowerCase()}`);

/**
 * A number's colour away from the HUD: white, except today's green and climb's magenta. Cyan is for
 * live values on the HUD and yellow for programs and warnings only.
 */
const valueTone = (accent: StatWidget["accent"]) => (accent === "green" || accent === "magenta" ? TONE_TEXT[accent] : "text-white");

/** The stats of a column's groups that show: NEURAL_FLUIDITY only while Neural flow is switched on. */
function shownStats(group: StatGroup, s: AppSnapshot): StatWidget[] {
  return group.ids
    .map((id) => statWidget(id))
    .filter((w): w is StatWidget => Boolean(w))
    .filter((w) => w.id !== "NEURAL" || s.neural.enabled);
}

/**
 * One stat on one row of its column's grid (`Column`): its codename over its plain line, the
 * number on the codename's line, its unit, then the HUD pin. The row takes the column's tracks
 * (subgrid), so every number ends at one edge and every unit starts there, and a column of stats
 * reads down like a ledger. Off the HUD a plain number is white; today's stats keep their green
 * and the climb its magenta.
 */
function StatRow({ w, s, pinned }: { w: StatWidget; s: AppSnapshot; pinned: boolean }) {
  const { of, unit } = w.read(s);
  const spark = w.spark?.(s);
  const zone = w.zone?.(s);
  const target = w.target?.(s);
  const detail = w.detail?.(s) ?? null;
  const quota = w.quota?.(s);
  const offline = !s.connection.connected;
  // Under the number: a daily target ("/ 5.0 km") and then the detail (today's walking time,
  // DESK TIME WALKED's "2h 10m of 5h 40m").
  const beside = [of && unit ? `${of}${unitText(unit)}` : null, detail].filter(Boolean).join(" · ");
  // Offline, the reading is the treadmill's last one, dimmed as on the HUD.
  const dim = offline && "opacity-45";
  return (
    // Lines: the codename with the number and unit on its baseline, the plain line with the line
    // under the number, then a zone or cool-down target. The row's content sizes it; spare height
    // in the column (no program card above) is shared out between the rows, and each row centres
    // its lines in its share.
    <div data-stat={w.id} className="group relative col-span-full grid grid-cols-subgrid content-center items-baseline">
      <Label tight className="col-start-1 row-start-1 block min-w-0 text-2xs leading-tight text-white/75 [overflow-wrap:anywhere]">
        <Codename text={w.codename} />
      </Label>
      {/* The plain line, PULSE_RATE's chart and the line under the number share the row under the
          name and the number: the chart takes the width between, and the line under the number
          wraps under the plain line once both don't fit. */}
      {(w.plain || spark || beside) && (
        <div className="col-span-3 col-start-1 row-start-2 flex min-w-0 flex-wrap items-center justify-between gap-x-2">
          {w.plain && <PlainLine className={cx("min-w-0", SMALL_LINE)} text={w.plain} />}
          {spark && <Sparkline data={spark} className="block h-3.5 min-w-6 flex-1 text-white/70" />}
          {beside && (
            <span data-testid="stat-beside" className={cx("ml-auto whitespace-nowrap font-mono text-2xs text-white/60", SMALL_LINE, dim)}>
              {beside}
            </span>
          )}
        </div>
      )}
      <div data-testid="stat-reading" className="contents">
        <span className={cx("col-start-2 row-start-1 ml-2 justify-self-end whitespace-nowrap font-digital text-base leading-4 tracking-wider", valueTone(w.accent), dim)}>
          <StatValue def={w} snapshot={s} end />
        </span>
        {/* "%" takes the space the other units write, as padding, so every unit starts one space
            after the number edge and the reading still reads "94%". */}
        <span className={cx("col-start-3 row-start-1 whitespace-pre font-mono text-xs leading-4 text-white/60", unit === "%" && "pl-[1ch]", dim)}>
          {unit ? unitText(unit) : ""}
        </span>
      </div>
      {/* The pin's column, its box centred across the name's line and the plain line's, so the
          rows take their height from their text, not from the pin. Its box's own padding around
          the icon is the space before it. */}
      <span className="col-start-4 row-span-2 row-start-1 flex self-center">
        <PinToggle widget={w.id} pinned={pinned} quiet />
      </span>
      {/* A zone or cool-down target has a line of its own under PULSE_RATE, ending under the unit. */}
      {(zone || target) && (
        <div className="col-span-3 col-start-1 row-start-3 flex">
          {zone && <ZoneReadout zone={zone} />}
          {target && <TargetReadout target={target} />}
        </div>
      )}
      {/* Out of the flow at the row's foot, so a target set or cleared moves nothing. */}
      {quota && (
        <QuotaBar quota={quota} className={cx("absolute inset-x-0 -bottom-px h-0.5 overflow-hidden rounded-full", TONE_TEXT[w.accent], offline && "opacity-45")} />
      )}
    </div>
  );
}

function Group({ group, s, pinned }: { group: StatGroup; s: AppSnapshot; pinned: Set<HudWidget> }) {
  const stats = shownStats(group, s);
  if (stats.length === 0) return null;
  return (
    // The group's heading and rows are rows of the column's grid (subgrid), so the column shares
    // its spare height out between all of them.
    <section
      aria-label={group.title}
      className="col-span-full grid grid-cols-subgrid grid-rows-subgrid"
      style={{ gridRow: `span ${stats.length + 1}` }}
    >
      {/* The heading and the rule that runs on from it, at the foot of its share, on top of the
          group it heads. */}
      <h2 className="col-span-full flex h-4 items-center gap-2 self-end font-mono text-2xs font-normal uppercase leading-none tracking-[0.25em] text-white/55">
        {group.title}
        <span aria-hidden className="h-px flex-1 bg-white/10" />
      </h2>
      {stats.map((w) => (
        <StatRow key={w.id} w={w} s={s} pinned={pinned.has(w.id)} />
      ))}
    </section>
  );
}

/**
 * One column of groups: one grid (name and chart, number, unit, pin) whose rows take its columns, so
 * every number ends at one edge and every unit starts at the next, whatever the units' lengths. Its
 * rows stretch to share out any height the column has spare.
 */
function Column({ groups, s, pinned }: { groups: StatGroup[]; s: AppSnapshot; pinned: Set<HudWidget> }) {
  return (
    // 0.125rem between rows: the room a quota bar at the foot of a row takes, so the number under
    // DAILY_TOTAL clears its bar as every number clears the row above it.
    <div className="grid grid-cols-[minmax(0,1fr)_auto_auto_auto] gap-y-0.5">
      {groups.map((g) => (
        <Group key={g.title} group={g} s={s} pinned={pinned} />
      ))}
    </div>
  );
}

/**
 * Every stat on one panel, grouped by the time it covers: THIS WALK in the first column, TODAY AND
 * ALL TIME and NOW in the second; the columns stack once one would get under 14rem (room for a
 * codename beside its reading). The panel takes the page's spare height, which its rows share.
 */
export function LiveStats({ s }: { s: AppSnapshot }) {
  const pinned = new Set<HudWidget>(s.hud.widgets);
  return (
    <Panel className="flex flex-1 flex-col px-3 py-1.5">
      <div data-testid="live-stats" className="grid flex-1 grid-cols-[repeat(auto-fit,minmax(min(100%,14rem),1fr))] gap-x-5">
        <Column groups={[WALK_GROUP]} s={s} pinned={pinned} />
        <Column groups={OTHER_GROUPS} s={s} pinned={pinned} />
      </div>
    </Panel>
  );
}

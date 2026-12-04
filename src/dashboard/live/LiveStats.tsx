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
 * number on the codename's line, its unit, then the HUD pin on the number's line. The row takes the
 * column's tracks (subgrid), so every number ends at one edge and every unit starts there, and a
 * column of stats reads down like a ledger. Off the HUD a plain number is white; today's stats keep
 * their green and the climb its magenta.
 */
function StatRow({ w, s, pinned, roomy }: { w: StatWidget; s: AppSnapshot; pinned: boolean; roomy: boolean }) {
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
    // Lines: the codename with the number, unit and pin on its baseline, the plain line with the
    // line under the number, then a zone or cool-down target. The row's content sizes it; with no
    // program card above, rows are at least 2.5rem, the room that page has for them. 0.125rem on
    // top: the room a quota bar at the foot of the row above takes, so the number under
    // DAILY_TOTAL clears its bar as every number clears the row above it.
    <div
      data-stat={w.id}
      className={cx("group relative col-span-full grid grid-cols-subgrid content-center items-baseline pt-0.5", roomy && "min-h-10")}
    >
      <Label tight className="col-start-1 row-start-1 block min-w-0 text-2xs leading-tight text-white/75">
        <Codename text={w.codename} />
      </Label>
      {/* The plain line, PULSE_RATE's chart and the line under the number share the row under the
          name, the number and the pin: the chart takes the width between, and the line under the
          number wraps under the plain line once both don't fit. */}
      {(w.plain || spark || beside) && (
        <div className="col-span-full col-start-1 row-start-2 flex min-w-0 flex-wrap items-center justify-between gap-x-2">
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
        <span className={cx("col-start-2 row-start-1 ml-2 min-w-0 justify-self-end whitespace-nowrap font-digital text-base leading-4 tracking-wider", valueTone(w.accent), dim)}>
          <StatValue def={w} snapshot={s} end />
        </span>
        {/* "%" takes the space the other units write, as padding, so every unit starts one space
            after the number edge and the reading still reads "94%". */}
        <span className={cx("col-start-3 row-start-1 whitespace-pre font-mono text-xs leading-4 text-white/60", unit === "%" && "pl-[1ch]", dim)}>
          {unit ? unitText(unit) : ""}
        </span>
      </div>
      {/* On the number's line, one reading line tall, so it adds no height to the row. */}
      <span className="col-start-4 row-start-1 flex">
        <PinToggle widget={w.id} pinned={pinned} quiet onLine />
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

/** How many rows of the panel's grid a column's groups take: each group's heading and its stats. */
function rowCount(groups: StatGroup[], s: AppSnapshot): number {
  return groups
    .map((g) => shownStats(g, s).length)
    .filter((n) => n > 0)
    .reduce((sum, n) => sum + n + 1, 0);
}

function Group({ group, s, pinned, roomy }: { group: StatGroup; s: AppSnapshot; pinned: Set<HudWidget>; roomy: boolean }) {
  const stats = shownStats(group, s);
  if (stats.length === 0) return null;
  return (
    // The group's heading and rows are rows of the panel's grid (subgrid through its column), so a
    // row lines up with the other column's row beside it.
    <section
      aria-label={group.title}
      className="col-span-full grid grid-cols-subgrid grid-rows-subgrid"
      style={{ gridRow: `span ${stats.length + 1}` }}
    >
      {/* The heading and the rule that runs on from it, at the top of its row, right after what is
          above it. 0.375rem above it (the panel has no top padding of its own), so every heading
          stands as clear of what is above it: the panel's edge, or the row before. */}
      <h2 className="col-span-full flex items-center gap-2 self-start pt-1.5 font-mono text-2xs font-normal uppercase leading-4 tracking-[0.25em] text-white/55">
        {group.title}
        <span aria-hidden className="h-px flex-1 bg-white/10" />
      </h2>
      {stats.map((w) => (
        <StatRow key={w.id} w={w} s={s} pinned={pinned.has(w.id)} roomy={roomy} />
      ))}
    </section>
  );
}

/**
 * One column of groups, with the name and chart, number, unit and pin tracks of its own, so every
 * number ends at one edge and every unit starts at the next, whatever the units' lengths. Its rows
 * are the panel's (subgrid), shared with the column beside it. The name track is never narrower
 * than a codename's longest part, so a codename breaks only after an underscore; the number track
 * keeps the room of the longest reading while there is room and gives it up first where there
 * isn't (its reading still shows whole, at the track's end).
 */
function Column({ groups, s, pinned, roomy }: { groups: StatGroup[]; s: AppSnapshot; pinned: Set<HudWidget>; roomy: boolean }) {
  return (
    <div className="grid grid-cols-[minmax(min-content,1fr)_minmax(0,max-content)_auto_auto] grid-rows-subgrid" style={{ gridRow: `span ${rowCount(groups, s)}` }}>
      {groups.map((g) => (
        <Group key={g.title} group={g} s={s} pinned={pinned} roomy={roomy} />
      ))}
    </div>
  );
}

/**
 * Every stat on one panel, grouped by the time it covers: THIS WALK in the first column, TODAY AND
 * ALL TIME and NOW in the second. The two columns share one set of rows, so a stat lines up with
 * the one beside it; they stack once one would get under 14rem (room for a codename beside its
 * reading), the second column's rows then following the first's.
 */
export function LiveStats({ s, roomy = false }: { s: AppSnapshot; /** Taller rows, for the room a page with no program card has. */ roomy?: boolean }) {
  const pinned = new Set<HudWidget>(s.hud.widgets);
  return (
    // No top padding: each heading's own stands it clear of the panel's edge.
    <Panel className="px-3 pb-1.5">
      <div data-testid="live-stats" className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,14rem),1fr))] gap-x-5">
        <Column groups={[WALK_GROUP]} s={s} pinned={pinned} roomy={roomy} />
        <Column groups={OTHER_GROUPS} s={s} pinned={pinned} roomy={roomy} />
      </div>
    </Panel>
  );
}

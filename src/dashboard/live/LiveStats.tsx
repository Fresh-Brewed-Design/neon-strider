import type { AppSnapshot, HudWidget } from "../../ipc";
import { QuotaBar } from "../../widgets/QuotaBar";
import { Sparkline } from "../../widgets/Sparkline";
import { StatValue } from "../../widgets/StatValue";
import { statTitle, statWidget, type StatWidget } from "../../widgets/registry";
import { Codename, Label, Panel, PlainLine } from "../ui";
import { cx, TONE_TEXT } from "../util";
import { PinToggle } from "./PinToggle";
import { OTHER_GROUPS, WALK_GROUP, type StatGroup } from "./statGroups";
import { TargetReadout } from "./TargetReadout";
import { ZoneReadout } from "./ZoneReadout";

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
function StatRow({ w, s, pinned, roomy }: { w: StatWidget; s: AppSnapshot; pinned: boolean; roomy: boolean }) {
  const { of, unit } = w.read(s);
  const spark = w.spark?.(s);
  const zone = w.zone?.(s);
  const target = w.target?.(s);
  const detail = w.detail?.(s) ?? null;
  const quota = w.quota?.(s);
  const offline = !s.connection.connected;
  // A detail that can break (DESK TIME WALKED's "2h 10m of 5h 40m", about 97 px) takes the line under
  // the name, and the plain line moves to the row's tooltip: beside a reading and the pin, the plain
  // line (about 139 px) and that detail need more than a column's 257 px at 760 px, so the plain line
  // wrapped and the row grew. A detail that cannot break (today's walking time, about 40 px) fits
  // under the number. With no detail yet, the plain line stays.
  const detailUnder = detail !== null && detail.includes(" ");
  const under = detailUnder || !w.plain ? detail : w.plain;
  // Under the number: a daily target ("/ 5.0 km") and then an unbreakable detail.
  const beside = [of && unit ? `${of}${unitText(unit)}` : null, w.plain && !detailUnder ? detail : null].filter(Boolean).join(" · ");
  // Offline, the reading is the treadmill's last one, dimmed as on the HUD.
  const dim = offline && "opacity-45";
  return (
    // 31 px: the codename and plain line (27 px) with 4 px between rows, which fits every stat under
    // a program card at 760x600. With no program card the rows take 40 px of the room it leaves.
    // Lines: the codename with the number and unit on its baseline, the plain line with the line
    // under the number, then a zone or cool-down target.
    <div
      data-stat={w.id}
      title={detailUnder && w.plain ? `${statTitle(w)} · ${detail}` : undefined}
      // 2 px on top of every row: the room a quota bar at the foot of the row above takes, so a
      // number under DAILY_TOTAL clears its bar as every number clears the row above it.
      className={cx("group relative col-span-full grid grid-cols-subgrid content-center items-baseline pt-0.5", roomy ? "min-h-10" : "min-h-[31px]")}
    >
      <Label className="col-start-1 row-start-1 block min-w-0 text-[11px] leading-[14px] tracking-[0.12em] text-white/75 [overflow-wrap:anywhere]">
        <Codename text={w.codename} />
      </Label>
      {/* The plain line, and PULSE_RATE's chart after it, running to the number's right edge: the
          free width under the name, not what the name leaves beside the number. */}
      {spark ? (
        <div className="col-span-2 col-start-1 row-start-2 flex min-w-0 items-center gap-2">
          {under && <PlainLine className="leading-[13px]" text={under} />}
          <Sparkline data={spark} className="block h-[13px] min-w-6 flex-1 text-white/70" />
        </div>
      ) : (
        under && <PlainLine className="col-start-1 row-start-2 min-w-0 leading-[13px]" text={under} />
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
        {beside && (
          <span className={cx("col-span-2 col-start-2 row-start-2 justify-self-end whitespace-nowrap font-mono text-[11px] leading-[13px] text-white/60", dim)}>{beside}</span>
        )}
      </div>
      {/* Pulled 4 px towards the reading and 6 px into the panel's padding (the 14 px icon sits in a
          24 px button), so LIFETIME_ODOMETER keeps one line beside its reading at 760 px. On the
          codename's line with its number: centred there, its 24 px box overhangs the line by 4 px
          each way (-my-1) rather than growing it. */}
      <span className="col-start-4 row-start-1 -my-1 -mr-1.5 ml-1 flex self-center">
        <PinToggle widget={w.id} pinned={pinned} quiet />
      </span>
      {/* A zone or cool-down target has a line of its own under PULSE_RATE, ending under the unit. */}
      {(zone || target) && (
        <div className="col-span-3 col-start-1 row-start-3 flex [&>*]:leading-[13px]">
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

function Group({ group, s, pinned, roomy }: { group: StatGroup; s: AppSnapshot; pinned: Set<HudWidget>; roomy: boolean }) {
  const stats = shownStats(group, s);
  if (stats.length === 0) return null;
  return (
    <section aria-label={group.title} className="col-span-full grid grid-cols-subgrid">
      {/* 16 px: the heading and the rule that runs on from it. */}
      <h2 className="col-span-full flex h-4 items-center gap-2 font-mono text-[11px] font-normal uppercase leading-none tracking-[0.25em] text-white/55">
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
 * One column of groups: one grid (name and chart, number, unit, pin) whose rows take its columns, so
 * every number ends at one edge and every unit starts at the next, whatever the units' lengths.
 */
function Column({ groups, s, pinned, roomy }: { groups: StatGroup[]; s: AppSnapshot; pinned: Set<HudWidget>; roomy: boolean }) {
  return (
    // 2 px between groups, so a heading stands clear of the row above.
    <div className="grid grid-cols-[minmax(0,1fr)_auto_auto_auto] content-start gap-y-0.5">
      {groups.map((g) => (
        <Group key={g.title} group={g} s={s} pinned={pinned} roomy={roomy} />
      ))}
    </div>
  );
}

/**
 * Every stat on one panel, grouped by the time it covers: THIS WALK in the first column, TODAY AND
 * ALL TIME and NOW in the second. Under 14rem a column (a large Windows text size) the columns stack.
 */
export function LiveStats({ s, roomy = false }: { s: AppSnapshot; /** Taller rows, for the room a page with no program card has. */ roomy?: boolean }) {
  const pinned = new Set<HudWidget>(s.hud.widgets);
  return (
    <Panel className="px-3 py-1.5">
      <div data-testid="live-stats" className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,14rem),1fr))] gap-x-5">
        <Column groups={[WALK_GROUP]} s={s} pinned={pinned} roomy={roomy} />
        <Column groups={OTHER_GROUPS} s={s} pinned={pinned} roomy={roomy} />
      </div>
    </Panel>
  );
}

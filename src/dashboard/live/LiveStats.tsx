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
 * One stat on one row: its codename over its plain line, the number, its unit, then the HUD pin.
 * Every number ends at the same edge and every unit starts there, so a column of stats reads down
 * like a ledger. Off the HUD a plain number is white; today's stats keep their green and the climb its magenta.
 */
function StatRow({ w, s, pinned, roomy, unitCh }: { w: StatWidget; s: AppSnapshot; pinned: boolean; roomy: boolean; /** The column's longest unit, in characters. */ unitCh: number }) {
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
  return (
    // 31 px: the codename and plain line (27 px) with 4 px between rows, which fits every stat under
    // a program card at 760x600. With no program card the rows take 40 px of the room it leaves.
    <div
      data-stat={w.id}
      title={detailUnder && w.plain ? `${statTitle(w)} · ${detail}` : undefined}
      className={cx("group relative flex flex-col justify-center", roomy ? "min-h-10" : "min-h-[31px]")}
    >
      <div className="flex items-center gap-x-2">
        <div className="min-w-0">
          <Label className="block text-[11px] leading-[14px] tracking-[0.12em] text-white/75 [overflow-wrap:anywhere]">
            <Codename text={w.codename} />
          </Label>
          {under && <PlainLine className="leading-[13px]" text={under} />}
        </div>
        {/* PULSE_RATE's chart runs from its name to its reading. */}
        {spark ? <Sparkline data={spark} className="block h-5 min-w-6 flex-1 text-white/70" /> : <span className="flex-1" />}
        {/* Offline, the reading is the treadmill's last one, dimmed as on the HUD. */}
        <div data-testid="stat-reading" className={cx("shrink-0 text-right", offline && "opacity-45")}>
          <span className="flex items-baseline justify-end whitespace-nowrap">
            <span className={cx("font-digital text-base leading-4 tracking-wider", valueTone(w.accent))}>
              <StatValue def={w} snapshot={s} end />
            </span>
            {/* As wide as the column's longest unit after its space, so every number ends at one edge. */}
            <span style={{ width: `${unitCh + 1}ch` }} className="shrink-0 whitespace-pre text-left font-mono text-xs leading-4 text-white/60">
              {unit ? unitText(unit) : ""}
            </span>
          </span>
          {beside && <span className="block whitespace-nowrap font-mono text-[11px] leading-[13px] text-white/60">{beside}</span>}
        </div>
        {/* Pulled 4 px towards the reading and 6 px into the panel's padding (the 14 px icon sits in a
            24 px button), so LIFETIME_ODOMETER keeps one line beside its reading at 760 px. */}
        <span className="-ml-1 -mr-1.5 flex">
          <PinToggle widget={w.id} pinned={pinned} quiet />
        </span>
      </div>
      {/* A zone or cool-down target has a line of its own under PULSE_RATE, ending under the reading. */}
      {(zone || target) && (
        <div className="flex pr-[22px] [&>*]:leading-[13px]">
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

function Group({ group, s, pinned, roomy, unitCh }: { group: StatGroup; s: AppSnapshot; pinned: Set<HudWidget>; roomy: boolean; unitCh: number }) {
  const stats = shownStats(group, s);
  if (stats.length === 0) return null;
  return (
    <section aria-label={group.title} className="flex flex-col">
      {/* 16 px: the heading and the rule that runs on from it. */}
      <h2 className="flex h-4 items-center gap-2 font-mono text-[11px] font-normal uppercase leading-none tracking-[0.25em] text-white/55">
        {group.title}
        <span aria-hidden className="h-px flex-1 bg-white/10" />
      </h2>
      {stats.map((w) => (
        <StatRow key={w.id} w={w} s={s} pinned={pinned.has(w.id)} roomy={roomy} unitCh={unitCh} />
      ))}
    </section>
  );
}

/** One column of groups; its numbers share an edge, set by the longest unit in the column. */
function Column({ groups, s, pinned, roomy }: { groups: StatGroup[]; s: AppSnapshot; pinned: Set<HudWidget>; roomy: boolean }) {
  const unitCh = Math.max(0, ...groups.flatMap((g) => shownStats(g, s)).map((w) => w.read(s).unit?.length ?? 0));
  return (
    // 2 px between groups, so a heading stands clear of the row above.
    <div className="flex flex-col gap-y-0.5">
      {groups.map((g) => (
        <Group key={g.title} group={g} s={s} pinned={pinned} roomy={roomy} unitCh={unitCh} />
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

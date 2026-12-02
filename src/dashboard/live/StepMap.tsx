import type { ReactNode } from "react";
import type { ActiveProgram } from "../../ipc";
import { planRows, rowTime, stepChart, zoneText, type PlanRow, type StepChart } from "../programs/stepMap";
import { Swap } from "../../components/Swap";
import { Joined, Label, Panel } from "../ui";
import { cx } from "../util";

// The chart's own units; the SVG stretches to the panel's width.
const W = 600;
const H = 52;

const num = (v: number) => (Number.isInteger(v) ? v.toString() : v.toFixed(1));

function Chart({ c }: { c: StepChart }) {
  return (
    <div className="shrink-0">
      <svg
        viewBox={`0 0 ${W} ${H}`}
        preserveAspectRatio="none"
        // 3.25rem tall: the drawing's height (H), stretched to the panel's width.
        className="block h-13 w-full overflow-visible"
        role="img"
        aria-label="Program speed and incline, with a yellow line at the current point"
      >
        <defs>
          <pattern id="step-map-rest" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
            <line x1="0" y1="0" x2="0" y2="8" stroke="rgba(255,255,255,0.12)" strokeWidth="3" />
          </pattern>
        </defs>
        {c.blocks.map((b) =>
          b.rest ? (
            <rect key={b.key} x={b.x0} y={0} width={b.x1 - b.x0} height={H} fill="url(#step-map-rest)" />
          ) : (
            <rect
              key={b.key}
              x={b.x0}
              y={b.speedY ?? H}
              width={b.x1 - b.x0}
              height={H - (b.speedY ?? H)}
              fill={b.state === "current" ? "rgba(0,243,255,0.22)" : "rgba(0,243,255,0.1)"}
              strokeDasharray={b.open ? "4 3" : undefined}
            />
          ),
        )}
        <path d={c.speedPath} fill="none" stroke="#00f3ff" strokeWidth="2" vectorEffect="non-scaling-stroke" />
        <path d={c.inclinePath} fill="none" stroke="#ff00ff" strokeWidth="2" vectorEffect="non-scaling-stroke" />
        {/* What has run is dimmed up to the line. */}
        <rect x={0} y={0} width={c.hereX} height={H} fill="rgba(5,8,12,0.55)" />
        <line x1={c.hereX} y1={0} x2={c.hereX} y2={H} stroke="#fff300" strokeWidth="2" vectorEffect="non-scaling-stroke" />
      </svg>
    </div>
  );
}

/** A rest row's words, in the place of a step's speed and incline. */
const REST_PACE = "speed before program";

/** Each row's cells as text: the marker, the code, the time, the speed, the incline and the zone. */
function cellTexts(row: PlanRow) {
  const current = row.state === "current";
  return {
    marker: current ? "▶" : row.number != null ? String(row.number).padStart(2, "0") : "",
    code: row.code,
    time: rowTime(row.minutes),
    speed: row.speedKmh != null ? `${row.speedKmh.toFixed(1)}${NBSP}km/h` : "",
    incline: row.speedKmh != null && row.inclinePct != null ? `${row.inclinePct.toFixed(1)}%` : "",
    zone: row.zone ? zoneText(row.zone) : "",
  };
}
type Cells = ReturnType<typeof cellTexts>;

/** Every value a column takes in the list, so each row's cell keeps the room of the longest. */
type Columns = { [K in keyof Cells]: string[] };

function columnsOf(rows: PlanRow[]): Columns {
  const texts = rows.map(cellTexts);
  const column = (k: keyof Cells) => [...new Set([...texts.map((t) => t[k]), ...(k === "marker" ? ["▶"] : [])])];
  return { marker: column("marker"), code: column("code"), time: column("time"), speed: column("speed"), incline: column("incline"), zone: column("zone") };
}

/** Keeps a number with its unit where a row wraps. */
const NBSP = "\u00a0";

/**
 * One step: its marker in a column of its own, then its cells. Each cell keeps the room of its
 * column's longest value in any row (`Swap`) and the cells sit a set gap apart, so they line up
 * down the list; since every row's cells are the same widths, every row wraps at the same place,
 * and a wrapped line starts under the step's code (a large Windows text size).
 */
function Row({ row, columns, offline }: { row: PlanRow; columns: Columns; offline: boolean }) {
  // Offline, no step is running for sure: the current row loses its yellow with the rest.
  const current = row.state === "current";
  const t = cellTexts(row);
  const rest = row.speedKmh == null;
  return (
    <li
      data-state={row.state}
      aria-current={current ? "step" : undefined}
      className={cx(
        // The marker's 1.5rem column, 0.5rem before the code: the list's columns as they were.
        "grid grid-cols-[1.5rem_minmax(0,1fr)] items-baseline gap-x-2 rounded px-1.5",
        current && !offline ? "bg-neon-yellow/10 text-neon-yellow" : current ? "bg-white/5 text-white/70" : row.state === "done" ? "text-white/50" : "text-white/70",
      )}
    >
      <Swap shown={t.marker} all={columns.marker} align="start" />
      {/* 3rem between columns: room to read each value as its own column. */}
      <span className="flex flex-wrap items-baseline gap-x-12">
        <Swap className="font-bold tracking-[0.08em]" shown={t.code} all={columns.code} align="start" />
        <Swap shown={t.time} all={columns.time} align="start" />
        {/* A rest row has no speed or incline of its own: its words take both their places. Both
            forms share one cell in every row, so the cell is the wider of the two everywhere. */}
        <span className="inline-grid">
          <span className="col-start-1 row-start-1 flex gap-x-12">
            <Swap shown={t.speed} all={columns.speed} align="start" />
            <Swap shown={t.incline} all={columns.incline} align="start" />
          </span>
          <span className="col-start-1 row-start-1">
            <Swap shown={rest ? REST_PACE : ""} all={[REST_PACE]} align="start" />
          </span>
        </span>
        {columns.zone.some(Boolean) && <Swap shown={t.zone} all={columns.zone} align="start" />}
      </span>
    </li>
  );
}

/**
 * STEP_MAP on the Live page: the running program's steps and a stepped speed
 * and incline chart with a "you are here" line. It takes the stats' place and at least the height
 * left on the page, more where its steps need it (the page then scrolls). `readout` sits in its header (the Live
 * page's time and distances), so those stay in view while the map is open. `offline`: no treadmill
 * is linked, so the map is the last state it sent: it dims and its heading says OFFLINE.
 */
export function StepMap({ a, readout, offline = false }: { a: ActiveProgram; readout?: ReactNode; offline?: boolean }) {
  const rows = planRows(a);
  const columns = columnsOf(rows);
  const repeat = a.repeat_every_minutes;
  const chart = stepChart(a, W, H);
  return (
    <Panel className="flex flex-auto flex-col gap-1.5 px-3 py-2">
      <div className="flex shrink-0 flex-wrap items-baseline gap-x-3 font-mono text-2xs">
        <Label className={offline ? "text-white/60" : "text-neon-yellow/80"}>{offline ? "STEP_MAP // OFFLINE" : "STEP_MAP"}</Label>
        {repeat != null && <Joined className={cx("text-white/60", offline && "opacity-45")} text={`Cycle ${a.cycle} · repeats every ${num(repeat)} min`} />}
        {readout}
      </div>
      <div className={cx("relative shrink-0", offline && "opacity-45")}>
        <Chart c={chart} />
        {/* The chart's legend: each line's colour with the program's highest step, on the chart
            itself. The axes keep headroom above it, so their tops are not the program's. */}
        <div className="pointer-events-none absolute right-1 top-1 flex gap-2 rounded bg-black/60 px-1 font-mono text-2xs leading-4">
          <span className="flex items-center gap-1.5 text-neon-cyan">
            <span aria-hidden className="h-0.5 w-3 bg-neon-cyan" />
            Max {chart.topSpeed.toFixed(1)} km/h
          </span>
          <span className="flex items-center gap-1.5 text-neon-magenta">
            <span aria-hidden className="h-0.5 w-3 bg-neon-magenta" />
            Max {chart.topIncline.toFixed(1)}%
          </span>
        </div>
      </div>
      {/* Every step in full: the list is as tall as its rows, and the page scrolls if they don't fit. */}
      <ol aria-label="Program steps" className={cx("font-mono text-2xs leading-4", offline && "opacity-45")}>
        {rows.map((r) => (
          <Row key={r.key} row={r} columns={columns} offline={offline} />
        ))}
      </ol>
    </Panel>
  );
}

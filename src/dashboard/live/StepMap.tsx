import { useEffect, useRef, type ReactNode } from "react";
import type { ActiveProgram } from "../../ipc";
import { planRows, rowTime, stepChart, zoneText, type PlanRow, type StepChart } from "../programs/stepMap";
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
        className="block h-[52px] w-full overflow-visible"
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

function Row({ row, offline }: { row: PlanRow; offline: boolean }) {
  // Offline, no step is running for sure: the current row loses its yellow with the rest.
  const current = row.state === "current";
  return (
    <li
      data-state={row.state}
      aria-current={current ? "step" : undefined}
      className={cx(
        "step-map-row grid grid-cols-[1.5rem_minmax(0,1fr)_5.5rem_6.5rem_3.5rem_6rem] items-center gap-2 rounded px-1.5 font-mono text-[11px] leading-4",
        current && !offline ? "bg-neon-yellow/10 text-neon-yellow" : current ? "bg-white/5 text-white/70" : row.state === "done" ? "text-white/50" : "text-white/70",
      )}
    >
      <span>{current ? "▶" : row.number != null ? String(row.number).padStart(2, "0") : ""}</span>
      <span className="truncate font-bold tracking-[0.08em]">{row.code}</span>
      <span>{rowTime(row.minutes)}</span>
      {row.speedKmh != null ? (
        <>
          <span>{`${row.speedKmh.toFixed(1)} km/h`}</span>
          <span>{row.inclinePct != null ? `${row.inclinePct.toFixed(1)}%` : ""}</span>
        </>
      ) : (
        // A rest row has no speed or incline of its own: its words take both columns on one line.
        <span className="col-span-2 truncate">speed before program</span>
      )}
      <span className="truncate">{row.zone ? zoneText(row.zone) : ""}</span>
    </li>
  );
}

/**
 * STEP_MAP on the Live page: the running program's steps and a stepped speed
 * and incline chart with a "you are here" line. It takes the stats' place and
 * the height left on the page (at least three list rows: the step before, the current one and
 * the next), so the page still fits 760x600; the list scrolls inside it. `readout` sits in its header (the Live
 * page's time and distances), so those stay in view while the map is open. `offline`: no treadmill
 * is linked, so the map is the last state it sent: it dims and its heading says OFFLINE.
 */
export function StepMap({ a, readout, offline = false }: { a: ActiveProgram; readout?: ReactNode; offline?: boolean }) {
  const rows = planRows(a);
  const listRef = useRef<HTMLOListElement>(null);
  const currentKey = rows.find((r) => r.state === "current")?.key;

  // Keep the current step in view inside the list as the program moves on.
  useEffect(() => {
    const list = listRef.current;
    const row = list?.querySelector<HTMLElement>("[aria-current='step']");
    if (!list || !row) return;
    // The row above the current one stays in sight, so done steps show too.
    list.scrollTop = Math.max(0, row.offsetTop - row.offsetHeight);
  }, [currentKey]);

  const repeat = a.repeat_every_minutes;
  const chart = stepChart(a, W, H);
  return (
    <Panel className="flex min-h-min flex-1 basis-0 flex-col gap-1.5 px-3 py-2">
      <div className="flex shrink-0 flex-wrap items-baseline gap-x-3 font-mono text-[11px]">
        <Label className={offline ? "text-white/60" : "text-neon-yellow/80"}>{offline ? "STEP_MAP // OFFLINE" : "STEP_MAP"}</Label>
        {repeat != null && <Joined className={cx("text-white/60", offline && "opacity-45")} text={`Cycle ${a.cycle} · repeats every ${num(repeat)} min`} />}
        {readout}
      </div>
      <div className={cx("relative shrink-0", offline && "opacity-45")}>
        <Chart c={chart} />
        {/* The chart's legend: each line's colour with the program's highest step, on the chart
            itself. The axes keep headroom above it, so their tops are not the program's. */}
        <div className="pointer-events-none absolute right-1 top-1 flex gap-2 rounded bg-black/60 px-1 font-mono text-[11px] leading-4">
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
      {/* The list's box keeps three rows of height however short the page is; the list scrolls
          inside it, so its length never adds to the panel's own minimum. */}
      <div className={cx("relative min-h-12 flex-1", offline && "opacity-45")}>
        <ol ref={listRef} aria-label="Program steps" className="step-map-list absolute inset-0 overflow-y-auto">
          {rows.map((r) => (
            <Row key={r.key} row={r} offline={offline} />
          ))}
        </ol>
      </div>
    </Panel>
  );
}

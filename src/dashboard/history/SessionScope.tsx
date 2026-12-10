import { useEffect, useMemo, useRef, useState } from "react";
import { SessionRepository } from "../../services/db/repositories/sessionRepository";
import type { Sample } from "../../services/db/schema";
import type { MergedSession } from "../../services/sessionMerge";
import { formatDuration } from "../../format";
import { useAppState } from "../../state/useAppState";
import { GearSpread } from "./GearSpread";
import { SectorTimes } from "./SectorTimes";
import { TrimOverlay, TrimTailControl } from "./TrimTail";
import { useTrimTail, type TrimTailSetup } from "./useTrimTail";
import { ZoneLedger } from "./ZoneLedger";
import { centredLabelsFit, readingRuns, runAxis, scopePoints, type RunPoint, type ScopePoint } from "./scope";

const HEIGHT = 150;
const SPEED = "#00f3ff";
const INCLINE = "#ff00ff";
const HEART = "#fff300";
/** Cadence is secondary: thin dashed white, no glow. */
const CADENCE = "rgba(255,255,255,0.55)";
/** Gap between the BPM and spm labels when both share the top and bottom centre. */
const PAIR_GAP = 8;

interface Lines {
  heart: RunPoint[][];
  cadence: RunPoint[][];
}

/** Draws the chart; true when the cadence range labels fit on it. */
function draw(canvas: HTMLCanvasElement, width: number, points: ScopePoint[], lines: Lines): boolean {
  const ctx = canvas.getContext("2d");
  if (!ctx) return false;
  const dpr = window.devicePixelRatio || 1;
  canvas.width = width * dpr;
  canvas.height = HEIGHT * dpr;
  canvas.style.width = `${width}px`;
  canvas.style.height = `${HEIGHT}px`;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, HEIGHT);

  const padTop = 18;
  const padBottom = 20;
  const plotH = HEIGHT - padTop - padBottom;

  ctx.strokeStyle = "rgba(255,255,255,0.06)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let i = 0; i <= 4; i++) {
    const y = padTop + (plotH * i) / 4;
    ctx.moveTo(0, y);
    ctx.lineTo(width, y);
  }
  ctx.stroke();

  const t0 = points[0].timestamp;
  const span = Math.max(1, points[points.length - 1].timestamp - t0);
  const maxSpeed = Math.max(4, ...points.map((p) => p.speedKmh)) * 1.1;
  const maxIncline = Math.max(5, ...points.map((p) => p.inclinePercent)) * 1.1;
  const x = (t: number) => ((t - t0) / span) * width;
  const y = (v: number, max: number) => padTop + plotH - (v / max) * plotH;

  const trace = (value: (p: ScopePoint) => number, max: number, color: string, fill: boolean) => {
    ctx.beginPath();
    points.forEach((p, i) => {
      if (i === 0) ctx.moveTo(x(p.timestamp), y(value(p), max));
      else ctx.lineTo(x(p.timestamp), y(value(p), max));
    });
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.shadowColor = color;
    ctx.shadowBlur = 6;
    ctx.stroke();
    ctx.shadowBlur = 0;
    if (fill) {
      ctx.lineTo(x(points[points.length - 1].timestamp), padTop + plotH);
      ctx.lineTo(x(t0), padTop + plotH);
      ctx.closePath();
      ctx.fillStyle = "rgba(0,243,255,0.08)";
      ctx.fill();
    }
  };
  trace((p) => p.speedKmh, maxSpeed, SPEED, true);
  trace((p) => p.inclinePercent, maxIncline, INCLINE, false);

  // A reading on its own axis; each run is drawn apart, so a gap stays a gap.
  const runLine = (runs: RunPoint[][], style: { color: string; width: number; glow: boolean; dash: number[] }) => {
    const axis = runAxis(runs);
    if (!axis) return null;
    const yOf = (v: number) => padTop + plotH - ((v - axis.min) / (axis.max - axis.min)) * plotH;
    ctx.strokeStyle = style.color;
    ctx.fillStyle = style.color;
    ctx.lineWidth = style.width;
    ctx.setLineDash(style.dash);
    if (style.glow) {
      ctx.shadowColor = style.color;
      ctx.shadowBlur = 6;
    }
    for (const run of runs) {
      if (run.length === 1) {
        ctx.beginPath();
        ctx.arc(x(run[0].timestamp), yOf(run[0].value), 1.5, 0, Math.PI * 2);
        ctx.fill();
        continue;
      }
      ctx.beginPath();
      run.forEach((p, i) => {
        if (i === 0) ctx.moveTo(x(p.timestamp), yOf(p.value));
        else ctx.lineTo(x(p.timestamp), yOf(p.value));
      });
      ctx.stroke();
    }
    ctx.shadowBlur = 0;
    ctx.setLineDash([]);
    return axis;
  };
  const cadenceAxis = runLine(lines.cadence, { color: CADENCE, width: 1.5, glow: false, dash: [4, 3] });
  const heartAxis = runLine(lines.heart, { color: HEART, width: 2, glow: true, dash: [] });

  ctx.font = "11px 'Courier New', monospace";
  ctx.textBaseline = "alphabetic";
  const speedText = `${maxSpeed.toFixed(1)} km/h`;
  const tiltText = `${maxIncline.toFixed(1)}% tilt`;
  const durationText = formatDuration(span / 1000);
  ctx.fillStyle = "rgba(0,243,255,0.8)";
  ctx.textAlign = "left";
  ctx.fillText(speedText, 2, 12);
  ctx.fillStyle = "rgba(255,0,255,0.8)";
  ctx.textAlign = "right";
  ctx.fillText(tiltText, width - 2, 12);
  ctx.fillStyle = "rgba(255,255,255,0.45)";
  ctx.textAlign = "left";
  ctx.fillText("0:00", 2, HEIGHT - 4);
  ctx.textAlign = "right";
  ctx.fillText(durationText, width - 2, HEIGHT - 4);

  // Axis ranges at the top and bottom centre: BPM alone, spm alone, or BPM left of spm.
  // When the spm labels would run into the others (a narrow chart), they go to the legend.
  const w = (text: string) => ctx.measureText(text).width;
  const centre = (max: number, min: number, unit: string) => [w(`${max} ${unit}`), w(`${min} ${unit}`)];
  let cadenceOnCanvas = false;
  if (cadenceAxis) {
    const [cadTop, cadBottom] = centre(cadenceAxis.max, cadenceAxis.min, "spm");
    const [heartTop, heartBottom] = heartAxis ? centre(heartAxis.max, heartAxis.min, "BPM") : [0, 0];
    const row = (left: string, right: string, labels: number[]) =>
      centredLabelsFit(width, w(left) + 2, w(right) + 2, labels, PAIR_GAP);
    cadenceOnCanvas =
      row(speedText, tiltText, heartAxis ? [heartTop, cadTop] : [cadTop]) &&
      row("0:00", durationText, heartAxis ? [heartBottom, cadBottom] : [cadBottom]);
  }
  const both = heartAxis !== null && cadenceAxis !== null && cadenceOnCanvas;
  if (heartAxis) {
    ctx.fillStyle = "rgba(255,243,0,0.8)";
    ctx.textAlign = both ? "right" : "center";
    const hx = both ? width / 2 - PAIR_GAP / 2 : width / 2;
    ctx.fillText(`${heartAxis.max} BPM`, hx, 12);
    ctx.fillText(`${heartAxis.min} BPM`, hx, HEIGHT - 4);
  }
  if (cadenceAxis && cadenceOnCanvas) {
    ctx.fillStyle = "rgba(255,255,255,0.7)";
    ctx.textAlign = both ? "left" : "center";
    const cx = both ? width / 2 + PAIR_GAP / 2 : width / 2;
    ctx.fillText(`${cadenceAxis.max} spm`, cx, 12);
    ctx.fillText(`${cadenceAxis.min} spm`, cx, HEIGHT - 4);
  }
  return cadenceOnCanvas;
}

function ariaLabel(lines: Lines): string {
  const names = ["Speed", "incline"];
  if (lines.heart.length > 0) names.push("heart rate");
  if (lines.cadence.length > 0) names.push("cadence");
  const last = names.pop();
  return `${names.join(", ")} and ${last} over the session`;
}

/**
 * Speed, incline and (when saved) heart rate and cadence of one (possibly merged) session, drawn
 * from its stored samples. With `trim`, TRIM_TAIL sits under the legend and draws its cut line here.
 */
export function SessionScope({ session, trim }: { session: MergedSession; trim?: TrimTailSetup }) {
  const boxRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [points, setPoints] = useState<ScopePoint[] | null>(null);
  const lines = useMemo<Lines>(
    () => ({
      heart: points ? readingRuns(points, "heartRate") : [],
      cadence: points ? readingRuns(points, "cadence") : [],
    }),
    [points],
  );
  const cadenceRange = useMemo(() => runAxis(lines.cadence), [lines]);
  const [cadenceOnCanvas, setCadenceOnCanvas] = useState(true);
  const [failed, setFailed] = useState(false);
  // MAX_HR is Rust's setting (its estimate until set), the same max program heart zones use.
  const maxBpm = useAppState((snap) => snap.heart_rate.max_bpm) || null;
  const trimState = useTrimTail(points, trim);

  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const all: Sample[] = [];
        for (const id of session.mergedIds) all.push(...(await SessionRepository.getSamples(id)));
        if (alive) setPoints(scopePoints(all));
      } catch (e) {
        console.error("[history] could not load samples", e);
        if (alive) setFailed(true);
      }
    })();
    return () => {
      alive = false;
    };
  }, [session]);

  useEffect(() => {
    const box = boxRef.current;
    const canvas = canvasRef.current;
    if (!box || !canvas || !points || points.length < 2) return;
    const paint = () => {
      // Layout width, so a zoom (the Windows text size) is not applied twice.
      const w = box.clientWidth;
      if (w > 0) setCadenceOnCanvas(draw(canvas, w, points, lines));
    };
    paint();
    const observer = new ResizeObserver(paint);
    observer.observe(box);
    return () => observer.disconnect();
  }, [points, lines]);

  if (failed) return <p className="py-4 text-center font-mono text-xs text-red-400">Could not load session samples.</p>;
  if (!points) return <p className="py-4 text-center font-mono text-xs text-white/60">Loading samples…</p>;
  if (points.length < 2) {
    return <p className="py-4 text-center font-mono text-xs text-white/60">Too few samples to plot a graph.</p>;
  }

  return (
    <div>
      <div ref={boxRef} className="relative w-full" style={{ height: HEIGHT }}>
        <canvas ref={canvasRef} role="img" aria-label={ariaLabel(lines)} />
        {trim && <TrimOverlay points={points} state={trimState} />}
      </div>
      <div className="mt-1 flex flex-wrap gap-x-4 font-mono text-xs text-white/60">
        <span><span className="text-neon-cyan">Cyan</span> speed</span>
        <span><span className="text-neon-magenta">Magenta</span> incline</span>
        {lines.heart.length > 0 && <span><span className="text-neon-yellow">Yellow</span> heart rate</span>}
        {cadenceRange && (
          <span>
            <span className="text-white">Dashed white</span> cadence
            {!cadenceOnCanvas && ` ${cadenceRange.min} to ${cadenceRange.max} spm`}
          </span>
        )}
      </div>
      {trim && <TrimTailControl points={points} state={trimState} setup={trim} />}
      <GearSpread points={points} />
      <ZoneLedger points={points} maxBpm={maxBpm} />
      <SectorTimes points={points} />
    </div>
  );
}

import { useLayoutEffect, useRef, useState } from "react";
import { DECODE_FRAME_MS, decodeFrames, useDecode } from "../components/decode";
import { Swap } from "../components/Swap";
import { CHIP_SIZERS, type LinkTone, type RelinkView } from "./status";
import type { useLogoDrag } from "./useHudDrag";
import { TITLE, TITLE_TIMING } from "./titleScramble";

/** The header's size button: minify on the whole panel, expand on either strip. */
export interface HeaderToggle {
  kind: "minify" | "expand";
  onClick: () => void;
  title: string;
  /** Shown but off: a program waiting for GO keeps the whole panel. */
  disabled?: boolean;
}

/**
 * The fold's leg in CSS px: the panel's top-right cut (`--hud-cut-tr` in hud.css, keep them equal).
 * 22 px is the smallest fold that still holds a diagonal arrow you can read at 100 % text size.
 */
export const FOLD = 22;
const R2 = Math.SQRT2;
/** Inset of the focus ring's centre line, so its 1.5 px stroke stays inside the fold and the clip never cuts it. */
const RING_INSET = 1.25;
const RING = [
  [RING_INSET, RING_INSET * (1 + R2)],
  [FOLD - RING_INSET * (1 + R2), FOLD - RING_INSET],
  [RING_INSET, FOLD - RING_INSET],
]
  .map((p) => p.join(","))
  .join(" ");
// The arrow sits on the fold's incentre, along the line square to the cut. Half its length is 85 %
// of the inscribed radius, so its tip clears the edge; its head arms are 85 % of that half (about
// 4.7 px), long enough to read as a head at 1 device px per CSS px.
const IN_R = (FOLD * (2 - R2)) / 2;
const HALF = IN_R * 0.85;
const HEAD = HALF * 0.85;
const r1 = (v: number) => Math.round(v * 100) / 100;
function arrowPath(kind: HeaderToggle["kind"]) {
  // Minify points up and right, into the panel's corner; expand points out of it.
  const dir = kind === "minify" ? 1 : -1;
  const step = (HALF / R2) * dir;
  const [cx, cy] = [IN_R, FOLD - IN_R];
  const [tx, ty] = [r1(cx + step), r1(cy - step)];
  const [sx, sy] = [r1(cx - step), r1(cy + step)];
  const h = r1(HEAD * dir);
  return `M${sx} ${sy}L${tx} ${ty}M${r1(tx - h)} ${ty}L${tx} ${ty}L${tx} ${r1(ty + h)}`;
}

/**
 * The panel's top-right corner turned down like a page, with an arrow into the corner (minify) or
 * out of it (expand). Drawn at the button's top right, which is the panel's outer corner.
 */
function CornerFold({ kind }: { kind: HeaderToggle["kind"] }) {
  return (
    <svg className="hud-fold" viewBox={`0 0 ${FOLD} ${FOLD}`} width={FOLD} height={FOLD} aria-hidden="true" data-kind={kind}>
      <polygon className="hud-fold-face" points={`0,0 ${FOLD},${FOLD} 0,${FOLD}`} />
      <line className="hud-fold-edge" x1="0" y1="0" x2={FOLD} y2={FOLD} />
      <polygon className="hud-fold-ring" points={RING} />
      <path className="hud-fold-arrow" d={arrowPath(kind)} />
    </svg>
  );
}

/** One frame of the LINK UP scramble. */
export const SCRAMBLE_FRAME_MS = DECODE_FRAME_MS;
/** Frames in the whole scramble: the last letter settles, then it ends (about 0.7 s). */
export const SCRAMBLE_FRAMES = decodeFrames(TITLE_TIMING);

/**
 * NEON STRIDER, which decodes once each time `linkUp` moves (LINK UP, #374),
 * on the decode `Swap` shares (`components/decode.ts`).
 * The real letters stay in place, only see-through, so the header never moves
 * and a screen reader always reads NEON STRIDER. Each noise glyph is drawn
 * over the letter it replaces and clipped to it, hidden from screen readers,
 * so the noise wraps with the logo when a large text size breaks it in two
 * and never leaves it. A connect from before the panel showed (a hidden HUD)
 * is old news: the count it mounts with never plays.
 */
function HudTitle({ linkUp }: { linkUp: number }) {
  const glyphs = useDecode(TITLE, linkUp, TITLE_TIMING);
  if (!glyphs) return <span className="hud-title-text">{TITLE}</span>;
  return (
    <span className="hud-title-text is-decoding" data-testid="hud-title-scramble">
      {Array.from(TITLE, (ch, i) =>
        ch === " " ? (
          " "
        ) : (
          <span key={i} className="hud-title-letter">
            {ch}
            <span className="hud-title-scramble" aria-hidden="true">
              {glyphs[i]}
            </span>
          </span>
        ),
      )}
    </span>
  );
}

/**
 * Whether the status has wrapped to its own line under the logo (`main` is the logo and status
 * row). Measured on layout changes, so the word can sit under the logo's letters when stacked
 * and at the row's right, beside the corner fold, when not.
 */
function useStacked() {
  const main = useRef<HTMLDivElement>(null);
  const [stacked, setStacked] = useState(false);
  useLayoutEffect(() => {
    const el = main.current;
    if (!el) return;
    const check = () => {
      const [brand, status] = [el.firstElementChild, el.lastElementChild] as (HTMLElement | null)[];
      setStacked(!!brand && !!status && brand !== status && status.offsetTop > brand.offsetTop);
    };
    check();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return { main, stacked };
}

/**
 * The panel's top row, also the strips': the link LED, the draggable logo and
 * the link status, which is a relink button while the link is down. The size
 * button (`toggle`) is the panel's turned-down top-right corner in every view:
 * minify on the whole panel, expand on the strips. A SIM tag marks the dev builds'
 * simulated treadmill. The logo decodes once per connect (`linkUp`, from
 * `useLinkUp`).
 */
export function HudHeader({
  link,
  relink,
  onRelink,
  logo,
  dragging,
  toggle,
  simulated = false,
  linkUp = 0,
}: {
  link: { text: string; tone: LinkTone };
  relink: RelinkView | null;
  onRelink: () => void;
  logo: ReturnType<typeof useLogoDrag>;
  dragging: boolean;
  /** Minify or expand; omitted while the panel has no size to change to (hidden). */
  toggle?: HeaderToggle;
  /** The linked deck is the dev builds' simulated treadmill. */
  simulated?: boolean;
  /** Moves by one on each connect; 0 before the first. */
  linkUp?: number;
}) {
  const { main, stacked } = useStacked();
  return (
    <header className="hud-header">
      {/* The logo and the status, with room kept at the right for the size button, which is laid
          over the panel's top-right corner (hud.css). Where both fit, the status sits at the row's
          right beside the corner; where they don't (a larger text
          size), the status takes a second line under the logo, lined up with its letters, as a
          codename's plain line sits under it. Every piece keeps one size in every state, so where
          it wraps depends on the header's width alone (#420). */}
      <div className="hud-header-row">
        <div ref={main} className={`hud-header-main${stacked ? " is-stacked" : ""}`}>
          {/* The LED and the logo stay together: the logo wraps its words beside the LED rather than leave it alone on a line. */}
          <span className="hud-header-brand">
            <span className={`hud-led tone-${link.tone}`} />
            <span
              className={`hud-title is-draggable${dragging ? " is-dragging" : ""}`}
              title="Drag to move the HUD. Double-click to put the HUD back in its corner."
              {...logo}
            >
              <HudTitle linkUp={linkUp} />
            </span>
          </span>
          <span className="hud-header-status">
            {simulated && (
              <span className="hud-sim-tag" title="Simulated treadmill (dev build)">
                SIM
              </span>
            )}
            <span className="hud-status-slot">
              {relink?.clickable ? (
                <button
                  type="button"
                  className={`hud-status hud-relink tone-${link.tone}`}
                  title={relink.title ?? undefined}
                  // The panel's one link control: its name carries the sentence the status row gave.
                  aria-label={relink.inChip && relink.title ? `${link.text}. ${relink.title}` : undefined}
                  onClick={onRelink}
                >
                  <Swap shown={link.text} glitch align={stacked ? "start" : "end"} />
                </button>
              ) : (
                <span className={`hud-status tone-${link.tone}`} title={relink?.title ?? undefined}>
                  <Swap shown={link.text} glitch align={stacked ? "start" : "end"} />
                </span>
              )}
              {CHIP_SIZERS.map((w) => (
                <span key={w.text} className={`hud-status hud-status-sizer is-${w.kind}${w.kind === "link" ? " hud-relink" : ""}`} aria-hidden="true">
                  {w.text}
                </span>
              ))}
            </span>
          </span>
        </div>
        {toggle && (
          <button
            type="button"
            className="hud-btn hud-btn-minify"
            aria-label={toggle.kind === "minify" ? "Minify the HUD" : "Show the whole HUD"}
            title={toggle.title}
            disabled={toggle.disabled}
            onClick={toggle.onClick}
          >
            <CornerFold kind={toggle.kind} />
          </button>
        )}
      </div>
    </header>
  );
}

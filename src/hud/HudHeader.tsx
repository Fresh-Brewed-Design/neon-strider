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

/** Four corners pointing in (minify) or out (expand). */
function ToggleIcon({ kind }: { kind: HeaderToggle["kind"] }) {
  const d = kind === "minify" ? "M6 2v4H2M14 6h-4V2M10 14v-4h4M2 10h4v4" : "M2 6V2h4M10 2h4v4M14 10v4h-4M6 14H2v-4";
  return (
    <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
      <path d={d} fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="square" />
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
 * and right beside minify when not.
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
 * the link status, which is a relink button while the link is down. It ends
 * with the size button (`toggle`), in the same corner in every view: minify on
 * the whole panel, expand on the strips. A SIM tag marks the dev builds'
 * simulated treadmill. The logo decodes once per connect (`linkUp`, from
 * `useLinkUp`).
 */
export function HudHeader({
  link,
  linkForms = [],
  relink,
  onRelink,
  logo,
  dragging,
  toggle,
  simulated = false,
  linkUp = 0,
}: {
  link: { text: string; tone: LinkTone };
  /** Every word the status can show (`linkLabelForms`), so it keeps the room of the longest. */
  linkForms?: readonly string[];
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
      {/* Two columns: the logo and the status on the left, minify pinned top right. Where both
          fit, the status sits at the row's right beside minify; where they don't (a larger text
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
                  <Swap shown={link.text} all={linkForms} keep glitch align={stacked ? "start" : "end"} />
                </button>
              ) : (
                <span className={`hud-status tone-${link.tone}`} title={relink?.title ?? undefined}>
                  <Swap shown={link.text} all={linkForms} keep glitch align={stacked ? "start" : "end"} />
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
            <ToggleIcon kind={toggle.kind} />
          </button>
        )}
      </div>
    </header>
  );
}

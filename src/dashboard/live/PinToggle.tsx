import { useEffect } from "react";
import { Pin } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import type { HudWidget } from "../../ipc";
import { cx, post } from "../util";

/** How long a refused pin's note stays over the tile before it clears. */
const NOTE_MS = 8000;

/**
 * Show/hide a stat on the HUD, right where the stat is. A refusal shows in a
 * small note just under the pin, over the tile, so the page keeps its height.
 */
export function PinToggle({
  widget,
  pinned,
  quiet = false,
  onLine = false,
}: {
  widget: HudWidget;
  pinned: boolean;
  /** In a list of stats: an unpinned pin stays faint until its row (a `group`) is hovered or the pin has focus, so eleven pins don't compete with the numbers. */
  quiet?: boolean;
  /**
   * On a stat's line: the button is one line of the stat's reading tall (its font and line
   * height) with the icon centred in it, and it has that line's baseline, so it sits on the
   * number's line at any text size and adds no height to the row.
   */
  onLine?: boolean;
}) {
  const toggle = useAction();
  const { error, reset } = toggle;
  useEffect(() => {
    if (!error) return;
    const t = setTimeout(reset, NOTE_MS);
    return () => clearTimeout(t);
  }, [error, reset]);

  return (
    <span className="relative inline-flex shrink-0">
      <button
        type="button"
        aria-pressed={pinned}
        title={pinned ? "Remove from HUD" : "Show on HUD"}
        aria-label={pinned ? "Remove from HUD" : "Show on HUD"}
        disabled={toggle.pending}
        onClick={() => void toggle.run(post({ type: "hud_toggle_widget", widget }))}
        className={cx(
          "flex w-6 shrink-0 items-center justify-center rounded transition-colors hover:bg-white/10",
          onLine ? "font-digital text-base leading-4" : "h-6",
          pinned
            ? "text-neon-cyan"
            : quiet
              ? "text-white/30 hover:text-white focus-visible:text-white group-hover:text-white/70"
              : "text-white/60 hover:text-white",
        )}
      >
        {/* A zero-width character in the reading's font gives the button that line's baseline. */}
        {onLine && <span aria-hidden>{"\u200b"}</span>}
        <Pin size={14} fill={pinned ? "currentColor" : "none"} />
      </button>
      {error && (
        <span className="absolute right-0 top-full z-10 block w-max max-w-40" onClick={reset}>
          {/* Ambient: the note sits right by the pin just pressed, and scrolling it into view
              would scroll the tile's clipped content instead of the page. */}
          <ActionStatus
            ambient
            error={error}
            className="rounded border border-red-400/40 bg-black px-1.5 text-left normal-case tracking-normal"
          />
        </span>
      )}
    </span>
  );
}

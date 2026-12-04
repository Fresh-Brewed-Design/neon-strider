import type { ComponentType } from "react";
import { AlertTriangle, Bluetooth, Check, CircleSlash, Loader2 } from "lucide-react";
import type { StatusTone } from "../state/linkStatus";
import { cx } from "./util";
import { Swap } from "../components/Swap";

const TONE: Record<StatusTone, { text: string; border: string; Icon: ComponentType<{ size?: number; className?: string }> }> = {
  ok: { text: "text-neon-cyan", border: "border-neon-cyan/40", Icon: Check },
  // Busy is not a warning, so cyan with a spinner (yellow is for programs and warnings only).
  working: { text: "text-neon-cyan", border: "border-neon-cyan/40", Icon: Loader2 },
  problem: { text: "text-red-400", border: "border-red-400/40", Icon: AlertTriangle },
  idle: { text: "text-white/60", border: "border-white/15", Icon: CircleSlash },
};

/**
 * The shared status chip: colour and icon by tone (cyan ok, cyan with a
 * spinner working, red problem), a short upper-case label, and the long explanation in the
 * tooltip. Used by the rail link control, the Live page and the Strava header.
 */
export function StatusPill({
  tone,
  label,
  title,
  icon,
  bare = false,
  parts = false,
  className,
  labelClassName,
  labels = [],
  toneIconClassName,
}: {
  tone: StatusTone;
  label: string;
  title?: string;
  /** Replaces the tone's icon (the rail uses the Bluetooth glyph). */
  icon?: "bluetooth";
  /** No border: for use inside a button that already has its own frame. */
  bare?: boolean;
  /** The pill's own box steps aside (`display: contents`), so its glyph and label sit in the
   *  parent's grid columns (the nav rail's icon and label columns), at the rail's letter spacing. */
  parts?: boolean;
  className?: string;
  /** Extra classes for the label text (the rail hides it when it shows icons only). */
  labelClassName?: string;
  /** Every label the pill can show in its place, so it keeps the room of the longest (#454). */
  labels?: readonly string[];
  /**
   * With `icon`, the tone's own icon also follows the label, with these classes: the icon-only
   * rail shows it so the link state reads by shape as well as colour.
   */
  toneIconClassName?: string;
}) {
  const t = TONE[tone];
  const Icon = icon === "bluetooth" ? Bluetooth : t.Icon;
  return (
    <span
      title={title}
      className={cx(
        "font-mono text-2xs font-bold uppercase",
        parts ? "contents tracking-[0.12em]" : "inline-flex max-w-full items-center gap-1.5 tracking-[0.14em]",
        t.text,
        !bare && cx("rounded border px-2 py-0.5", t.border),
        className,
      )}
    >
      <Icon size={12} className={cx("shrink-0", tone === "working" && "animate-spin")} />
      <span className={cx("min-w-0 break-words", labelClassName)}>
        <Swap shown={label} all={labels} keep={labels.length > 0} align="start" glitch />
      </span>
      {icon && toneIconClassName !== undefined && (
        <t.Icon size={12} aria-hidden className={cx("shrink-0", tone === "working" && "animate-spin", toneIconClassName)} />
      )}
    </span>
  );
}

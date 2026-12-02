import type { ReactNode } from "react";
import { Swap } from "../components/Swap";

/**
 * The HUD's small text button on cards, toasts and the program row. A wrap item (lineup.css): its
 * name, or its name over its plain line, centred across it and up and down, so it stays centred
 * however tall the row makes it.
 */
export function SmallButton({
  onClick,
  children,
  className,
  sub,
  subs,
  title,
  tight,
  disabled = false,
}: {
  onClick: () => void;
  children: ReactNode;
  /** Extra classes, e.g. `hud-btn-go` for the emphasised GO. */
  className?: string;
  /** A plain lowercase line under the name, for a button whose codename needs explaining. */
  sub?: string;
  /** Every line `sub` takes in turn: they share one cell, so the button keeps one size. */
  subs?: readonly string[];
  /** Lines of `subs` set a size smaller, so a longer one keeps the button's size (`Swap`). */
  tight?: readonly string[];
  title?: string;
  disabled?: boolean;
}) {
  const cls = `hud-btn hud-btn-sm wrap-item${sub ? " hud-btn-stack" : ""}${className ? ` ${className}` : ""}`;
  return (
    <button type="button" className={cls} title={title} disabled={disabled} onClick={onClick}>
      {children}
      {sub && " "}
      {sub && (subs ? <Swap glitch className="hud-btn-sub" shown={sub} all={subs} tight={tight} /> : <span className="hud-btn-sub">{sub}</span>)}
    </button>
  );
}

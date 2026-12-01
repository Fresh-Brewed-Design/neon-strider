import type { ReactNode } from "react";
import { Swap } from "../components/Swap";

/** The HUD's small text button on cards, toasts and the program row. */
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
  const cls = `hud-btn hud-btn-sm${sub ? " hud-btn-stack hud-lineup-item" : ""}${className ? ` ${className}` : ""}`;
  return (
    <button type="button" className={cls} title={title} disabled={disabled} onClick={onClick}>
      {children}
      {sub && " "}
      {sub && (subs ? <Swap glitch className="hud-btn-sub" shown={sub} all={subs} tight={tight} /> : <span className="hud-btn-sub">{sub}</span>)}
    </button>
  );
}

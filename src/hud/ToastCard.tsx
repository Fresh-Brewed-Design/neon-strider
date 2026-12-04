import type { AppSnapshot } from "../ipc";
import { HudNote } from "./HudNote";
import { Swap } from "../components/Swap";
import { SegmentText } from "./SegmentText";
import { SmallButton } from "./SmallButton";
import { WrapRow } from "../dashboard/lineup";
import { useHudSend } from "./useHudSend";
import { deckAsleep, WAKE_FIRST, WAKE_FIRST_SUB } from "./status";
import type { Toast } from "./useToasts";

/**
 * LIGHTS_OUT's plain line under its codename on the toast: what happens, in the same words as its setting in System.
 */
export const LIGHTS_OUT_LINE = "Your belt stops when your display turns off.";

/**
 * One transient notification: a speed or tilt readout with a bar, or a message. `wakeLine`: no
 * start button on the panel says "wake deck first", so a program toast may say it (default on).
 */
export function ToastCard({ toast, snapshot, wakeLine = true }: { toast: Toast; snapshot: AppSnapshot | null; wakeLine?: boolean }) {
  const { send, error } = useHudSend();
  if (toast.type === "VELOCITY" || toast.type === "ELEVATION") {
    const isSpeed = toast.type === "VELOCITY";
    const deck = snapshot?.deck;
    // The event carries raw values; the snapshot has the calibrated ones.
    const value = isSpeed ? (toast.value ?? deck?.speed_kmh ?? 0) : (deck?.incline_pct ?? toast.value ?? 0);
    const max = isSpeed ? (deck?.max_speed_kmh ?? 12) : (deck?.max_incline_pct ?? 15);
    const fill = Math.max(0, Math.min(1, max > 0 ? value / max : 0));
    return (
      <div className={`hud-toast hud-toast-adjust accent-${isSpeed ? "cyan" : "magenta"}`}>
        <span className="hud-label">{isSpeed ? "VELOCITY" : "TILT"}</span>
        <span className="hud-value">
          <Swap shown={value.toFixed(1)} all={[Math.max(max, value).toFixed(1)]} align="end" />
          <span className="hud-unit">{isSpeed ? "KM/H" : "%"}</span>
        </span>
        <div className="hud-bar">
          <div className="hud-bar-fill" style={{ width: `${fill * 100}%` }} />
        </div>
      </div>
    );
  }

  const accent = toast.type === "AUTOMATION" ? "yellow" : "cyan";
  // A program toast (the next walk in 30 s, a wait for GO) while the deck is asleep: the walk
  // can't start until the deck wakes, so the toast says so in the start buttons' words.
  const wake = wakeLine && toast.type === "AUTOMATION" && snapshot !== null && deckAsleep(snapshot);
  const action = toast.type === "AUTOMATION" && toast.isActionable;
  return (
    // A toast with a button lays out like a card: the words at full width, the button under them across the card.
    <div className={`hud-toast${action ? " hud-card hud-toast-action" : ""} accent-${accent}`}>
      <div className="hud-toast-body">
        <span className="hud-label">SYS // {toast.type}</span>
        {toast.type === "LIGHTS_OUT" && <span className="hud-plain">{LIGHTS_OUT_LINE}</span>}
        <SegmentText className="hud-toast-message" text={toast.message ?? ""} />
        {toast.plain && <span className="hud-plain">{toast.plain}</span>}
        {wake && (
          <span className="hud-plain" title={WAKE_FIRST} data-testid="hud-toast-wake">
            {WAKE_FIRST_SUB}
          </span>
        )}
      </div>
      {action && (
        <WrapRow className="hud-card-actions">
          <SmallButton onClick={() => send({ type: "program_skip" })}>SKIP REST</SmallButton>
        </WrapRow>
      )}
      <HudNote error={error} />
    </div>
  );
}

import { Minus, Plus } from "lucide-react";
import type { ReactNode } from "react";
import { Swap } from "../../components/Swap";
import type { MarkStopSnapshot } from "../../ipc";
import { MARK_LINES, markStopLine } from "../../hud/markStop";
import { cx } from "../util";

/** The tooltip on the control's name: Rust's sentence while a mark is set. */
const MARK_TITLE = "Stop your walk at a distance you set. MARK_STOP clears when your walk ends.";

/**
 * One of the control's − and + presses: an outlined square of the icon, its padding (not a set
 * width) making its size, as tall as the row makes it.
 */
function Step({ label, title, icon, disabled, onClick }: { label: string; title: string; icon: ReactNode; disabled: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={title}
      disabled={disabled}
      onClick={onClick}
      className="flex shrink-0 items-center justify-center rounded border border-neon-cyan/40 px-2 text-neon-cyan transition-colors hover:bg-neon-cyan/15 disabled:cursor-default disabled:opacity-30 disabled:hover:bg-transparent"
    >
      {icon}
    </button>
  );
}

/**
 * MARK_STOP on the Live page (#585): − and + either side of the name over its plain line, in the
 * Transport's wrap row beside ENGAGE and DUMP. + sets the mark at the first half-kilometre past
 * the walk, then raises it; − lowers it, and clears it from its lowest. Rust owns the mark and its
 * limits (`snapshot.mark_stop`, `Command::MarkStopNudge`); a press sends nothing to the treadmill.
 * Cyan while a mark is set (the colour of what is on), grey while none is. Reaching the mark stops
 * the belt as DUMP does.
 */
export function MarkStopControl({
  m,
  pending,
  onNudge,
}: {
  m: MarkStopSnapshot;
  /** A press is in flight (the Transport's shared action). */
  pending: boolean;
  onNudge: (up: boolean) => void;
}) {
  const set = m.mark_km !== null;
  return (
    <div className="flex items-stretch gap-1" data-testid="mark-stop">
      <Step
        label="Lower MARK_STOP"
        title="Lower MARK_STOP by 0.5 km, or clear MARK_STOP at its lowest."
        icon={<Minus size={14} />}
        disabled={pending || !m.can_lower}
        onClick={() => onNudge(false)}
      />
      <div
        role="status"
        title={set ? m.message : MARK_TITLE}
        className={cx(
          "grid min-w-0 flex-1 content-center justify-items-center rounded border px-2 py-1 text-center",
          set ? "border-neon-cyan/60 bg-neon-cyan/5 text-neon-cyan" : "border-white/15 text-white/70",
        )}
      >
        <span className="font-digital text-xs font-bold uppercase tracking-[0.18em]">MARK_STOP</span>
        <Swap className="font-mono text-2xs font-normal normal-case tracking-normal opacity-90" shown={markStopLine(m)} all={MARK_LINES} keep />
      </div>
      <Step
        label="Raise MARK_STOP"
        title="Raise MARK_STOP by 0.5 km."
        icon={<Plus size={14} />}
        disabled={pending || !m.can_raise}
        onClick={() => onNudge(true)}
      />
    </div>
  );
}

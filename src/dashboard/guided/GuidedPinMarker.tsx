import { Pin } from "lucide-react";
import type { GuidedTask } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppState } from "../../state/useAppState";
import { post } from "../util";

/** The codename each guided task shows on the pin marker. */
const TASK_NAME: Record<GuidedTask, string> = {
  ground_truth: "GROUND_TRUTH",
};

/**
 * Shown while a guided task holds the dashboard open and on top
 * (`snapshot.guided_task`). The task's name opens it (`onOpen`: System,
 * Calibration for GROUND_TRUTH), and UNLOCK lets the dashboard hide on blur
 * again. UNLOCK pairs with LOCKED ON TOP, so it never reads as the rail's own
 * PIN OPEN under it.
 */
export function GuidedPinMarker({ onOpen }: { onOpen?: () => void }) {
  const pin = useAppState((s) => s.guided_task);
  const unpin = useAction();
  if (!pin?.pinned) return null;
  const name = pin.tasks.map((t) => TASK_NAME[t]).join(" + ");
  const task = onOpen ? (
    <button
      type="button"
      onClick={onOpen}
      title={`Open ${name}.`}
      className="font-bold text-neon-yellow underline decoration-neon-yellow/50 underline-offset-2 hover:decoration-neon-yellow"
    >
      {name}
    </button>
  ) : (
    name
  );
  const minutes = pin.unpin_in_s === null ? null : Math.max(1, Math.ceil(pin.unpin_in_s / 60));
  return (
    <div
      role="status"
      className="rounded border border-neon-yellow/40 bg-neon-yellow/10 px-2.5 py-2 shadow-[0_0_10px_rgba(255,243,0,0.2)]"
    >
      <div className="flex items-center gap-1.5 text-neon-yellow">
        <Pin size={12} className="shrink-0" />
        <span className="font-mono text-[11px] font-bold uppercase tracking-[0.14em]">LOCKED ON TOP</span>
      </div>
      <p
        className="mt-1 font-mono text-[11px] leading-snug text-white/70"
        title={minutes === null ? undefined : `Your dashboard unpins itself in ${minutes} min.`}
      >
        Your dashboard stays open for {task}.
      </p>
      <button
        type="button"
        onClick={() => void unpin.run(post({ type: "guided_task_cancel" }))}
        disabled={unpin.pending}
        title="Let your dashboard hide when you click away."
        className="mt-1.5 w-full rounded border border-neon-yellow/50 px-2 py-1 font-mono text-[11px] font-bold uppercase tracking-[0.18em] text-neon-yellow transition-colors hover:bg-neon-yellow/15 disabled:opacity-50"
      >
        UNLOCK
      </button>
      <ActionStatus pending={unpin.pending} error={unpin.error} className="mt-1" />
    </div>
  );
}

import { Wrench } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow } from "../lineup";
import { post } from "../util";
import { confirmServiced } from "./maintenance";

/** Keeps a number with its unit, and each separator with the words before it, where the line wraps. */
const NBSP = "\u00a0";

/**
 * The "belt service due" notice with a Mark serviced action. It sits in the Live page header, where
 * it costs no height while it fits beside the title; a refused Mark serviced shows on a line under
 * it. Renders nothing otherwise. A side row: Mark serviced at the line's end while the words keep
 * 8rem beside it (a few words a line), else under them at the notice's full width.
 */
export function MaintenanceBanner() {
  const m = useAppSnapshot()?.maintenance;
  const serviced = useAction();
  if (!m?.due) return null;

  return (
    <div className="flex flex-col gap-0.5">
      <SideRow
        role="status"
        textMin="8rem"
        gap="0.25rem 0.5rem"
        className="rounded border border-neon-yellow/50 bg-neon-yellow/10 px-3 py-0.5"
      >
        <span className={`${SIDE_TEXT} flex items-baseline gap-2 font-mono text-2xs font-bold uppercase tracking-[0.04em] text-neon-yellow`}>
          <Wrench size={14} className="shrink-0 self-center" aria-hidden />
          <span>
            Belt service due{NBSP}· {Math.round(m.distance_since_km)}
            {NBSP}km{NBSP}· {m.days_since}
            {NBSP}days
          </span>
        </span>
        {/* A small outlined chip, not a GhostButton: its text is the notice's size and spacing. */}
        <button
          type="button"
          className={`${SIDE_CONTROLS} rounded border border-neon-yellow/60 px-2 font-mono text-xs font-bold uppercase tracking-[0.06em] text-neon-yellow transition-colors hover:bg-white/5 hover:text-white disabled:opacity-30`}
          disabled={serviced.pending}
          onClick={() => confirmServiced(() => void serviced.run(post({ type: "maintenance_mark_serviced" })))}
        >
          Mark serviced
        </button>
      </SideRow>
      <ActionStatus error={serviced.error} align="end" />
    </div>
  );
}

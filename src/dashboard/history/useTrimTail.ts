import { useCallback, useState } from "react";
import { useAction } from "../../components/useAction";
import type { TrimPlan } from "../../ipc";
import { useTreadmillStore } from "../../store/treadmillStore";
import type { CutPoint } from "./cutLine";
import { TRIM_LOST, trimDone, trimQuestion } from "./trimTailText";

/** What a History row hands its chart for TRIM_TAIL. */
export interface TrimTailSetup {
  /** The walk is still being recorded: TRIM_TAIL waits for its end. */
  live: boolean;
  /** The walk is on Strava, whose copy a trim leaves as uploaded. */
  onStrava: boolean;
  /** Rust's plan for a cut at this time (snapped to a sample), or its refusal. Changes nothing. */
  plan: (atMs: number) => Promise<TrimPlan>;
  /** Cut the walk at this time (a sample's). */
  trim: (atMs: number) => Promise<TrimPlan>;
  /** The walk changed: History reads it again. */
  onTrimmed: () => void;
}

/**
 * TRIM_TAIL's state: `cut` is the point under the cut line while armed (null otherwise). A pick
 * asks Rust for the plan (the cut snapped to a sample, the km it keeps, or why not); the confirm
 * then cuts the walk.
 */
export function useTrimTail(points: readonly CutPoint[] | null, setup: TrimTailSetup | undefined) {
  const [armedAt, setCut] = useState<number | null>(null);
  const planAction = useAction();
  const trimAction = useAction();
  const cut = points && armedAt !== null ? Math.min(armedAt, points.length - 1) : null;
  const disarm = useCallback(() => setCut(null), []);

  const toggle = () => {
    planAction.reset();
    trimAction.reset();
    setCut(cut !== null || !points ? null : points.length - 1);
  };

  const pick = (i: number) => {
    if (!points || !setup) return;
    const atMs = points[i].timestamp;
    void (async () => {
      const plan = await planAction.run(() => setup.plan(atMs));
      if (!plan) return;
      disarm();
      useTreadmillStore.getState().confirm({
        title: "TRIM_TAIL",
        confirmLabel: "Trim",
        tone: "danger",
        message: trimQuestion(plan.at_chart_s, plan.keep_m),
        hint: TRIM_LOST,
        onConfirm: () =>
          void trimAction
            .run(() => setup.trim(plan.at_ms), { done: (p) => trimDone(p.keep_m, p.keep_s) })
            .then((done) => {
              if (done) setup.onTrimmed();
            }),
      });
    })();
  };

  return { cut, setCut, disarm, toggle, pick, planAction, trimAction };
}

export type TrimTailState = ReturnType<typeof useTrimTail>;

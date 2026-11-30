import { useSyncExternalStore } from "react";
import { useAppState } from "../../../state/useAppState";

/**
 * The calibration offer's NOT NOW: the offer stays out of sight until Neon Strider starts again.
 * Kept in memory only, so every page that shows the offer hides it together and a restart asks
 * again (DON'T ASK AGAIN is the one Rust keeps, per treadmill).
 */
let notNow = false;
const listeners = new Set<() => void>();

function subscribe(fn: () => void) {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

/** NOT NOW: hide the offer on every page until the app starts again. */
export function hideOfferForNow() {
  notNow = true;
  listeners.forEach((fn) => fn());
}

/** Tests only: the offer shows again, as after a restart. */
export function resetOfferNotNow() {
  notNow = false;
  listeners.forEach((fn) => fn());
}

/** Whether the offer shows: Rust offers it, and NOT NOW has not hidden it since the app started. */
export function useCalibrateOfferShown(): boolean {
  const offer = useAppState((s) => s.calibration.offer) ?? false;
  const hidden = useSyncExternalStore(subscribe, () => notNow);
  return offer && !hidden;
}

// Whether System -> Strava is on screen, so the dashboard's background toast
// for a failed auto-sync stays quiet there: the section says it under AUTO-SYNC.
import { useEffect } from "react";

let shown = 0;

/** Marks the Strava section as on screen while the calling component is mounted. */
export function useStravaOnScreen(): void {
  useEffect(() => {
    shown += 1;
    return () => {
      shown -= 1;
    };
  }, []);
}

/** The Strava section is on screen. */
export function stravaOnScreen(): boolean {
  return shown > 0;
}

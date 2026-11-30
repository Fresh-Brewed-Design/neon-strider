// Whether System -> Strava is on screen, so the dashboard's background toast
// for a failed auto-sync stays quiet there: the section says it under AUTO-SYNC.
import { useEffect } from "react";
import { toast } from "sonner";

/** The id of the background toast for a failed auto-sync (`DashboardApp`). */
export const STRAVA_TOAST_ID = "strava-result";

let shown = 0;

/**
 * Marks the Strava section as on screen while the calling component is mounted.
 * A toast raised before the section opened goes: its line is under AUTO-SYNC (style rule 19).
 */
export function useStravaOnScreen(): void {
  useEffect(() => {
    shown += 1;
    toast.dismiss(STRAVA_TOAST_ID);
    return () => {
      shown -= 1;
    };
  }, []);
}

/** The Strava section is on screen. */
export function stravaOnScreen(): boolean {
  return shown > 0;
}

import { dispatch, type AppSnapshot } from "../../ipc";

/** The quick programs' part of the HUD page, the target of System, Desk's link. */
export const QUICK_PROGRAMS_ID = "hud-quick-programs";

type SeatedPatch = { enabled?: boolean; minutes?: number; program_ids?: number[] | null };

/**
 * The sit-too-long settings and the quick programs share one command. Sending `null` for
 * `program_ids` goes back to the default (the first three saved programs); while the picks
 * are the default they stay `null`, so a later save keeps following the first three.
 */
export function saveSeated(seated: AppSnapshot["seated"], patch: SeatedPatch) {
  return dispatch({
    type: "seated_set_config",
    enabled: seated.enabled,
    minutes: seated.minutes,
    program_ids: seated.custom_programs ? seated.program_ids : null,
    ...patch,
  });
}

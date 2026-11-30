import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch } from "../../ipc";
import { inclineSummary, profileSummary } from "../../state/deckSpeeds";
import { isMoving } from "../../state/linkStatus";
import { useAppState } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { Hint, Label } from "../ui";
import { OutlineButton, Toggle } from "./fields";

/** System -> Diagnostics: what DECK_PROFILE learned from the deck's replies, and FORGET. */
export function DeckProfile() {
  const profile = useAppState((s) => s.deck.profile);
  const forget = useAction();
  const sweep = useAction();
  const toggle = useAction();
  const running = useAppState((st) => isMoving(st.deck));
  if (!profile) return null;

  const ask = () =>
    useTreadmillStore.getState().confirm({
      title: "Forget DECK_PROFILE",
      confirmLabel: "Forget",
      tone: "danger",
      message: "The controls offer every speed and incline level again until your treadmill answers new targets.",
      onConfirm: () => void forget.run(() => dispatch({ type: "deck_profile_forget" })),
    });

  return (
    <div>
      <div className="mb-1 flex items-center justify-between gap-3">
        <Label>DECK_PROFILE</Label>
        {(profile.learned > 0 || profile.learned_levels > 0) && (
          <OutlineButton danger onClick={ask} disabled={forget.pending} aria-label="Forget DECK_PROFILE speeds and incline levels">
            Forget all
          </OutlineButton>
        )}
      </div>
      <Hint>DECK_PROFILE learns your treadmill's speeds and incline levels from its replies while you walk.</Hint>
      <div className="mt-2 flex flex-col gap-1">
        <span className="font-mono text-[11px] text-white/70">{profileSummary(profile)}</span>
        <span className="font-mono text-[11px] text-white/70">{inclineSummary(profile)}</span>
      </div>
      <ActionStatus pending={forget.pending} error={forget.error && `Could not forget: ${forget.error}`} className="mt-1" />
      <div className="mt-3">
        <Toggle
          label="DECK_SWEEP: Sweep your deck's speeds and incline levels"
          description="A moving belt steps through each speed and incline level not yet learned."
          hint="The sweep goes up to Top speed and Highest incline level, then back."
          checked={profile.sweep_enabled}
          onChange={(on) => void toggle.run(() => dispatch({ type: "deck_profile_sweep_set", on }))}
        />
        <ActionStatus
          pending={toggle.pending}
          error={toggle.error && `Could not switch DECK_SWEEP ${profile.sweep_enabled ? "off" : "on"}: ${toggle.error}`}
          className="mt-1"
        />
        {profile.sweep_enabled && (
          <>
            <Hint className="mt-1">DECK_SWEEP ends at once when your belt stops or a speed, incline or program changes.</Hint>
            <div className="mt-2 flex flex-wrap items-center gap-3">
              {profile.sweep ? (
                <>
                  <span className="font-mono text-[11px] text-white/70">
                    {profile.sweep.level == null
                      ? `${profile.sweep.done} / ${profile.sweep.total} speeds, now ${profile.sweep.kmh.toFixed(1)} km/h`
                      : `${profile.sweep.done} / ${profile.sweep.total} incline levels, now level ${profile.sweep.level}`}
                  </span>
                  <OutlineButton
                    onClick={() => void sweep.run(() => dispatch({ type: "deck_profile_sweep_stop" }))}
                    disabled={sweep.pending}
                  >
                    Stop sweep
                  </OutlineButton>
                </>
              ) : (
                <>
                  <OutlineButton
                    onClick={() => void sweep.run(() => dispatch({ type: "deck_profile_sweep_start" }))}
                    disabled={sweep.pending || !running}
                  >
                    Sweep speeds
                  </OutlineButton>
                  <OutlineButton
                    onClick={() => void sweep.run(() => dispatch({ type: "deck_profile_sweep_incline_start" }))}
                    disabled={sweep.pending || !running}
                  >
                    Sweep incline levels
                  </OutlineButton>
                </>
              )}
              {!profile.sweep && !running && (
                <span className="text-xs text-white/60">Start your belt to sweep its speeds or incline levels.</span>
              )}
            </div>
            <ActionStatus pending={sweep.pending} error={sweep.error && `Could not sweep: ${sweep.error}`} className="mt-1" />
          </>
        )}
      </div>
    </div>
  );
}

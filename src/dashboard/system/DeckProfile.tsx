import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch } from "../../ipc";
import { inclineSummary, profileSummary } from "../../state/deckSpeeds";
import { isMoving } from "../../state/linkStatus";
import { useAppState } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { PLAIN } from "../../names";
import { Hint, Label, PlainLine } from "../ui";
import { cx } from "../util";
import { HEADER_ACTION, HEADER_GRID, OutlineButton } from "./fields";

/** System -> Diagnostics: what DECK_PROFILE learned from the deck's replies, and FORGET. */
export function DeckProfile() {
  const profile = useAppState((s) => s.deck.profile);
  const forget = useAction();
  const sweep = useAction();
  const running = useAppState((st) => isMoving(st.deck));
  if (!profile) return null;

  const ask = () =>
    useTreadmillStore.getState().confirm({
      title: "Forget DECK_PROFILE",
      confirmLabel: "Forget",
      tone: "danger",
      message: "The controls offer every speed and tilt level again until your treadmill answers new targets.",
      onConfirm: () => void forget.run(() => dispatch({ type: "deck_profile_forget" })),
    });

  return (
    <div>
      {/* The codename and its plain line down the first column; Forget all on the codename's line. */}
      <div className={cx(HEADER_GRID, "mb-1")} data-testid="header-with-action">
        <Label>DECK_PROFILE</Label>
        <PlainLine text={PLAIN.DECK_PROFILE} className="col-start-1" />
        {(profile.learned > 0 || profile.learned_levels > 0) && (
          <OutlineButton danger onClick={ask} disabled={forget.pending} aria-label="Forget DECK_PROFILE speeds and tilt levels" className={HEADER_ACTION}>
            Forget all
          </OutlineButton>
        )}
      </div>
      <Hint>DECK_PROFILE learns your treadmill's speeds and tilt levels from its replies while you walk.</Hint>
      <div className="mt-2 flex flex-col gap-1">
        <span className="font-mono text-2xs text-white/70">{profileSummary(profile)}</span>
        <span className="font-mono text-2xs text-white/70">{inclineSummary(profile)}</span>
      </div>
      <ActionStatus pending={forget.pending} error={forget.error && `Could not forget: ${forget.error}`} className="mt-1" />
      <div className="mt-3">
        <Label>DECK_SWEEP</Label>
        <Hint>
          A moving belt steps through each speed or tilt level not yet learned, up to Top speed or Highest tilt level, then back.
          Stopping the belt, a new speed or tilt, or a program ends it.
        </Hint>
        {/* As wide as its contents while they fit one line; past that its buttons take the line's width. */}
        <div className="mt-2 flex w-fit max-w-full flex-wrap items-center gap-3">
          {profile.sweep ? (
            <>
              <span className="font-mono text-2xs text-white/70">
                {profile.sweep.level == null
                  ? `${profile.sweep.done} / ${profile.sweep.total} speeds, now ${profile.sweep.kmh.toFixed(1)} km/h`
                  : `${profile.sweep.done} / ${profile.sweep.total} tilt levels, now level ${profile.sweep.level}`}
              </span>
              <OutlineButton
                className="grow"
                onClick={() => void sweep.run(() => dispatch({ type: "deck_profile_sweep_stop" }))}
                disabled={sweep.pending}
              >
                Stop sweep
              </OutlineButton>
            </>
          ) : (
            <>
              <OutlineButton
                className="grow"
                onClick={() => void sweep.run(() => dispatch({ type: "deck_profile_sweep_start" }))}
                disabled={sweep.pending || !running}
              >
                Sweep speeds
              </OutlineButton>
              <OutlineButton
                className="grow"
                onClick={() => void sweep.run(() => dispatch({ type: "deck_profile_sweep_incline_start" }))}
                disabled={sweep.pending || !running}
              >
                Sweep tilt levels
              </OutlineButton>
            </>
          )}
          {!profile.sweep && !running && (
            <span className="font-mono text-xs text-white/60">Press ENGAGE to sweep your treadmill's speeds or tilt levels.</span>
          )}
        </div>
        <ActionStatus pending={sweep.pending} error={sweep.error && `Could not sweep: ${sweep.error}`} className="mt-1" />
      </div>
    </div>
  );
}

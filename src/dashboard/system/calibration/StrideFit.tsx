import { useId, useState } from "react";
import { dispatch } from "../../../ipc";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { useAppState } from "../../../state/useAppState";
import { PLAIN } from "../../../names";
import { WrapRow } from "../../lineup";
import { Hint, Label, NeonButton, PlainLine } from "../../ui";
import { cx } from "../../util";
import { INPUT_CLASS, OutlineButton } from "../fields";

/** Below this the belt is still, so there is no current speed to take. Rust's `STILL_KMH`. */
const STILL_KMH = 0.1;

/**
 * STRIDE_FIT: the fastest speed (calibrated km/h) the user's walking stride
 * still fits the deck, set by feel and kept by Rust for each treadmill
 * (`snapshot.deck.stride_fit_kmh`). No sourced rule ties deck length to
 * stride (#223), so nothing here works a speed out from the belt loop.
 * The program editor flags steps above it.
 */
export function StrideFit() {
  const fit = useAppState((s) => s.deck.stride_fit_kmh) ?? null;
  const save = useAction();
  // Keyed by the saved speed, so the field shows Rust's value (held to the range) after a save.
  return (
    <div className="hacker-panel space-y-2 rounded-lg border-neon-cyan/20 bg-white/[0.02] p-3">
      <div>
        <Label className="text-neon-yellow">STRIDE_FIT</Label>
        <PlainLine text={PLAIN.STRIDE_FIT} />
      </div>
      <Hint>Fastest speed your walking stride still fits your treadmill, set by feel.</Hint>
      <Hint>Program steps faster than STRIDE_FIT get a flag in the editor.</Hint>
      <StrideFitForm key={fit ?? "off"} fit={fit} save={save} />
      <ActionStatus pending={save.pending} error={save.error} done={save.done} />
    </div>
  );
}

function StrideFitForm({ fit, save }: { fit: number | null; save: ReturnType<typeof useAction> }) {
  const [value, setValue] = useState(fit === null ? "" : fit.toFixed(1));
  const speed = useAppState((s) => s.deck.speed_kmh) ?? 0;
  const moving = speed >= STILL_KMH;
  const fieldId = useId();
  const submit = () => {
    if (value.trim() === "" || save.pending) return;
    void save.run(() => dispatch({ type: "stride_fit_set", kmh: Number(value) }), { done: "STRIDE_FIT saved." });
  };
  return (
    <div>
      <label htmlFor={fieldId} className="block">
        <Label>Speed</Label>
      </label>
      {/* The field, its unit and the buttons share the field's text baseline: the label goes above
          the row and the row aligns first baselines (a number field's last baseline sits low). */}
      {/* As wide as its contents while they fit one line; past that the buttons go under the
          field as a wrap row at the whole width. */}
      <div className="mt-1 flex w-fit max-w-full flex-wrap items-baseline gap-2">
        <span className="flex items-baseline gap-2">
        <input
          id={fieldId}
          type="number"
          min={0}
          step={0.1}
          value={value}
          placeholder="off"
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && submit()}
          className={cx(INPUT_CLASS, "w-24")}
          aria-label="STRIDE_FIT speed in km/h"
        />
        <span className="font-mono text-xs text-white/60">km/h</span>
        </span>
        <WrapRow gap="0.5rem" className="grow">
        <NeonButton className="px-3 py-1.5" disabled={save.pending || value.trim() === ""} onClick={submit}>
          SAVE
        </NeonButton>
        {moving && (
          <OutlineButton title="Fill in your belt's speed now" onClick={() => setValue(speed.toFixed(1))}>
            USE CURRENT
          </OutlineButton>
        )}
        {fit !== null && (
          <OutlineButton
            disabled={save.pending}
            onClick={() =>
              void save.run(() => dispatch({ type: "stride_fit_set", kmh: null }), { done: "STRIDE_FIT cleared." })
            }
          >
            CLEAR
          </OutlineButton>
        )}
        </WrapRow>
      </div>
    </div>
  );
}

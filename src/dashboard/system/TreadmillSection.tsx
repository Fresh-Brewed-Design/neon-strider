import { SETTING_LIMITS as L } from "../../ipc";
import { deckLimitOffer, limitsText, snapToDeck, snapToLevel } from "../../state/deckSpeeds";
import { useAppState } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { Lineup } from "../lineup";
import { Hint } from "../ui";
import { EasyStartSetting } from "./EasyStartSetting";
import { FootfallStopSetting } from "./FootfallStopSetting";
import { EasyStopSetting } from "./EasyStopSetting";
import { NumberField, OutlineButton, Section, SliderField } from "./fields";

/**
 * A row of two limit fields, side by side while each gets 12rem (a field's input and unit with a
 * few words of its hint a line), else one under the other, each keeping its three lines.
 */
const LIMITS_ROW = "grid-cols-[repeat(auto-fit,minmax(min(100%,12rem),1fr))] gap-x-4";

/** Speed and tilt limits, tilt scaling and body weight. Labels say TILT; the setting keys keep their names. Saved by Rust as part of its config. */
export function TreadmillSection() {
  const minSpeed = useTreadmillStore((s) => s.minSpeed);
  const maxSpeed = useTreadmillStore((s) => s.maxSpeed);
  const deck = useAppState((s) => s.deck);
  const maxIncline = useTreadmillStore((s) => s.maxIncline);
  const tiltMultiplier = useTreadmillStore((s) => s.tiltMultiplier);
  const inclineOffset = useTreadmillStore((s) => s.inclineOffset);
  const bodyMassKg = useTreadmillStore((s) => s.bodyMassKg);
  const { updateSettings } = useTreadmillStore.getState();
  const offer = deck ? deckLimitOffer(deck.profile, minSpeed, maxSpeed) : null;

  return (
    <Section
      id="sys-treadmill"
      title="Treadmill"
      description="Limits and scaling for your treadmill, applied as soon as they change."
    >
      {deck && offer && (
        <div className="flex flex-wrap items-center gap-3">
          <Hint>DECK_PROFILE saw your treadmill run {limitsText(deck.profile)}, inside your speed limits.</Hint>
          <OutlineButton onClick={() => updateSettings(offer)}>Use treadmill limits</OutlineButton>
        </div>
      )}
      <div className="flex flex-col gap-4">
        {/* Each row of two fields shares its lines (label, input and status, hint), so a wrapped label
            or a "Saved." under one field moves its neighbour's lines with it. One lineup per row: a
            lineup's gap between rows would also open between a field's own lines. Stacked, the
            fields of a row keep the rows' 1rem apart (the lineup's gap). */}
        <Lineup lines={3} gap="1rem" lineGap="0rem" className={LIMITS_ROW} data-testid="treadmill-limits">
          {/* Ranges from Rust (persistence.rs), which holds stored values to them too. */}
          <NumberField
            label="Slowest speed"
            unit="km/h"
            min={L.min_speed_kmh.min}
            max={L.min_speed_kmh.max}
            step={0.1}
            decimals={1}
            value={minSpeed}
            hint="Never below your treadmill's floor."
            onCommit={(v) => updateSettings({ minSpeed: Math.min(v, maxSpeed) })}
          />
          <NumberField
            label="Top speed"
            unit="km/h"
            min={L.max_speed_kmh.min}
            max={L.max_speed_kmh.max}
            step={0.5}
            decimals={1}
            value={maxSpeed}
            hint="Never above your treadmill's top speed."
            snap={(v) => snapToDeck(v, deck, "hw_kmh")}
            onCommit={(v) => updateSettings({ maxSpeed: v })}
          />
        </Lineup>
        <Lineup lines={3} gap="1rem" lineGap="0rem" className={LIMITS_ROW} data-testid="treadmill-limits">
          <NumberField
            label="Highest tilt level"
            unit="levels"
            min={L.max_incline_level.min}
            max={L.max_incline_level.max}
            value={maxIncline}
            hint="Never above your treadmill's top level."
            snap={(v) => snapToLevel(v, deck)}
            onCommit={(v) => updateSettings({ maxIncline: v })}
          />
          <NumberField
            label="Body weight"
            unit="kg"
            min={L.body_mass_kg.min}
            max={L.body_mass_kg.max}
            step={0.5}
            value={bodyMassKg}
            hint="Used for calories burned and kept on your computer."
            onCommit={(v) => updateSettings({ bodyMassKg: v })}
          />
        </Lineup>
      </div>
      <SliderField
        label="Tilt per level"
        tone="magenta"
        min={L.tilt_multiplier.min}
        max={L.tilt_multiplier.max}
        step={0.1}
        value={tiltMultiplier}
        format={(v) => `1 level = ${v.toFixed(1)}%`}
        hint="Percent of grade for each whole level your treadmill reports."
        onCommit={(v) => updateSettings({ tiltMultiplier: v })}
      />
      <SliderField
        label="Tilt offset"
        tone="magenta"
        min={L.incline_offset_pct.min}
        max={L.incline_offset_pct.max}
        step={0.5}
        value={inclineOffset}
        format={(v) => `${v > 0 ? "+" : ""}${v.toFixed(1)}%`}
        hint="Corrects tilt readings for adjustable feet or a sloping floor. The motor's zero point stays put."
        onCommit={(v) => updateSettings({ inclineOffset: v })}
      />
      <EasyStartSetting />
      <EasyStopSetting />
      <FootfallStopSetting />
    </Section>
  );
}

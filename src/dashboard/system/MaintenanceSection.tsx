import { useState } from "react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch, SETTING_LIMITS, type MaintenanceBasis } from "../../ipc";
import { useAppSnapshot } from "../../state/useAppState";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow } from "../lineup";
import { Hint, Label, NeonButton } from "../ui";
import { cx, post } from "../util";
import { INPUT_CLASS, NumberField, Section } from "./fields";
import { dayText } from "./dates";
import { confirmServiced, fromDateInput, toDateInput } from "./maintenance";

const BASES: { id: MaintenanceBasis; label: string }[] = [
  { id: "distance", label: "Distance + days" },
  { id: "hours", label: "Belt hours + days" },
];

/** One figure, against its service interval when there is one. */
function Reading({ label, value, limit }: { label: string; value: string; limit?: string }) {
  return (
    <div className="min-w-0">
      <Label className="block">{label}</Label>
      <div className="mt-0.5 font-digital text-sm text-white">
        {value}
        {limit && <> <span className="font-mono text-xs text-white/60">/ {limit}</span></>}
      </div>
    </div>
  );
}

/** "Wed, Mar 11", with the year outside the current one. */
function formatSince(ms: number | null): string {
  return ms === null ? "no walks yet" : dayText(ms);
}

/** Belt service reminder: progress against the distance (or belt hours) and time intervals. */
export function MaintenanceSection() {
  const s = useAppSnapshot();
  const [today] = useState(() => toDateInput(Date.now()));
  const lastService = useAction();
  const basis = useAction();
  const serviced = useAction();
  if (!s) return null;
  const m = s.maintenance;
  const odo = s.odometer;
  const hoursBasis = m.basis === "hours";

  const pct = Math.min(100, Math.max(0, m.progress * 100));
  const lastDate = toDateInput(m.last_service_ms);
  const daysLimit = m.interval_days > 0 ? `${m.interval_days} days` : "no limit";

  return (
    <Section
      id="sys-maintenance"
      title="Maintenance"
      description="Lubricate your deck with 100% silicone oil every 200 km or 3 months, whichever comes first."
    >
      <div className="flex flex-col gap-3">
        {/* The readings and the status share the readings' last line, baseline to baseline. */}
        <div className="flex flex-wrap items-baseline-last justify-between gap-x-6 gap-y-2">
          {hoursBasis ? (
            <Reading
              label="Belt time"
              value={`${m.hours_since.toFixed(1)} h`}
              limit={`${Math.round(m.interval_hours * 10) / 10} h`}
            />
          ) : (
            <Reading
              label="Distance"
              value={`${m.distance_since_km.toFixed(1)} km`}
              limit={`${Math.round(m.interval_km)} km`}
            />
          )}
          <Reading label="Time" value={`${m.days_since} days`} limit={daysLimit} />
          <span
            className={cx(
              "font-mono text-2xs font-bold uppercase tracking-[0.2em]",
              m.due ? "text-neon-yellow" : "text-white/60",
            )}
          >
            {m.due ? "Service due" : `${Math.round(m.progress * 100)}% of interval`}
          </span>
        </div>
        <div
          role="progressbar"
          aria-label="Time to belt service"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(pct)}
          className="h-2 w-full overflow-hidden rounded-full bg-white/10"
        >
          <div
            className={cx(
              "h-full rounded-full transition-all",
              m.due ? "bg-neon-yellow shadow-[0_0_8px_var(--color-neon-yellow)]" : "bg-neon-cyan",
            )}
            style={{ width: `${pct}%` }}
          />
        </div>
        {/* MARK SERVICED with the note beside it; once the note would get narrower than the side
            row's 12rem the note goes under the button, which takes the section's width. */}
        <SideRow align="start" gap="0.5rem 1rem">
          <div className={cx(SIDE_CONTROLS, "flex flex-col gap-1")}>
            <NeonButton
              tone={m.due ? "yellow" : "cyan"}
              className="px-4 py-2"
              disabled={serviced.pending}
              onClick={() => confirmServiced(() => void serviced.run(post({ type: "maintenance_mark_serviced" })))}
            >
              Mark serviced
            </NeonButton>
            <ActionStatus pending={serviced.pending} error={serviced.error} />
          </div>
          <div className={SIDE_TEXT}>
            <Hint>To check, unplug, lift your belt edge and touch your deck.</Hint>
            <Hint>A slightly oily deck is fine. A dry deck needs oil.</Hint>
          </div>
        </SideRow>
      </div>

      <div>
        <Label>Count service by</Label>
        <div role="group" aria-label="Count service by" className="wrap-row mt-1.5 w-fit max-w-full [--wrap-gap:0.375rem]">
          {BASES.map((b) => (
            <button
              key={b.id}
              type="button"
              aria-pressed={m.basis === b.id}
              disabled={basis.pending}
              onClick={() =>
                m.basis !== b.id &&
                void basis.run(post({ type: "maintenance_set_basis", basis: b.id, hours: m.interval_hours }))
              }
              className={cx(
                "rounded border px-2.5 py-1.5 font-mono text-2xs transition-colors",
                m.basis === b.id
                  ? "border-neon-cyan bg-neon-cyan/15 text-neon-cyan"
                  : "border-white/15 text-white/70 hover:border-neon-cyan/50",
              )}
            >
              {b.label}
            </button>
          ))}
        </div>
        <ActionStatus pending={basis.pending} error={basis.error} className="mt-1.5" />
        <Hint className="mt-1.5">
          {hoursBasis
            ? "Hours your belt has run, from your treadmill's own timer."
            : "Deck sticker: 200 km (125 miles). Jogwell's manual: 100 miles."}
        </Hint>
      </div>

      <div className="flex flex-wrap items-start gap-x-6 gap-y-3">
        <label className="block">
          <Label>Last service</Label>
          <div className="mt-1">
            <input
              type="date"
              aria-label="Last service date"
              value={lastDate}
              min="2020-01-01"
              max={today}
              onChange={(e) => {
                const at = fromDateInput(e.target.value);
                if (at === null || at > Date.now() || at === m.last_service_ms) return;
                void lastService.run(() => dispatch({ type: "maintenance_set_last_service", at_ms: at }));
              }}
              className={cx(INPUT_CLASS, "[color-scheme:dark]")}
            />
          </div>
          {/* The browser's date field shows the OS format, so the app's own date sits right under it. */}
          <Hint className="mt-1" data-testid="last-service-day">
            {dayText(m.last_service_ms)}
          </Hint>
          <ActionStatus error={lastService.error} className="mt-1" />
        </label>
        {hoursBasis ? (
          <NumberField
            label="Every"
            value={Math.round(m.interval_hours * 10) / 10}
            min={SETTING_LIMITS.maintenance_hours.min}
            max={SETTING_LIMITS.maintenance_hours.max}
            step={5}
            unit="belt hours"
            onCommit={(hours) => dispatch({ type: "maintenance_set_basis", basis: m.basis, hours })}
          />
        ) : (
          <NumberField
            label="Every"
            value={Math.round(m.interval_km * 10) / 10}
            min={SETTING_LIMITS.maintenance_km.min}
            max={SETTING_LIMITS.maintenance_km.max}
            step={10}
            unit="km"
            onCommit={(km) => dispatch({ type: "maintenance_set_intervals", km, days: m.interval_days })}
          />
        )}
        <NumberField
          label="Or every"
          value={m.interval_days}
          min={SETTING_LIMITS.maintenance_days.min}
          max={SETTING_LIMITS.maintenance_days.max}
          unit="days (0 = no limit)"
          onCommit={(days) => dispatch({ type: "maintenance_set_intervals", km: m.interval_km, days })}
        />
      </div>

      <div role="group" aria-label="Odometer" className="border-t border-white/10 pt-3">
        <Label>Odometer</Label>
        <div className="mt-1.5 flex flex-wrap gap-x-8 gap-y-2">
          <Reading label="Distance" value={`${odo.distance_km.toFixed(1)} km`} />
          <Reading label="Belt time" value={`${odo.belt_hours.toFixed(1)} h`} />
          <Reading label="Since" value={formatSince(odo.since_ms)} />
        </div>
        <Hint className="mt-1.5">
          Every saved session plus the one running now. Pin ODO on the HUD page to see your odometer on your HUD.
        </Hint>
      </div>

    </Section>
  );
}

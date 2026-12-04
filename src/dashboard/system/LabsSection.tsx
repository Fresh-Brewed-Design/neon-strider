import { StatusPill } from "../StatusPill";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch } from "../../ipc";
import { useAppSnapshot } from "../../state/useAppState";
import { Hint } from "../ui";
import { Section, Toggle } from "./fields";
import { ghostPodPill, ghostPodPowerReading, ghostPodReading, ghostPodTone } from "./ghostPod";
import { InputMonitoringNote } from "./PermissionsSection";
import { TypingSpeedTable } from "./TypingSpeedTable";

/**
 * System -> Labs: experiments that are off until switched on. GHOST_POD makes
 * the PC a Bluetooth foot pod for a watch (`snapshot.ghost_pod`, Rust's
 * `ghost_pod.rs`). Its power switch, shown while GHOST_POD is on, adds running
 * power for the watch. It only reports the belt; nothing from the watch moves it.
 * ZONE_TILT lets program heart zones trim incline (`heart_rate.incline_trim`,
 * Rust's `programs::ZoneTrim`); off, every zone trims speed only.
 * Typing by speed saves key presses per minute (a count only) with each walk
 * and shows the median per speed band (`typing_speed`, Rust's `typing_speed.rs`).
 * DATA_HAVEN shows the cloud account's section on the LINKS tab (`data_haven`).
 */
export function LabsSection() {
  const snap = useAppSnapshot();
  const pod = snap?.ghost_pod;
  const heart = snap?.heart_rate;
  const change = useAction();
  const power = useAction();
  const tiltChange = useAction();
  const typingChange = useAction();
  const havenChange = useAction();
  const typing = snap?.typing_speed;
  const haven = snap?.data_haven;
  if (!pod || !heart || !typing || !haven) return null;

  const tone = ghostPodTone(pod);
  const reading = ghostPodReading(pod);
  const powerReading = ghostPodPowerReading(pod);

  return (
    <Section
      id="sys-labs"
      title="Labs"
      description="Labs features stay off until you switch them on."
    >
      <div>
        <Toggle
          label="GHOST_POD: Be a foot pod for my watch"
          description="Your watch reads belt speed, cadence and distance from your PC."
          checked={pod.enabled}
          onChange={(on) => void change.run(() => dispatch({ type: "ghost_pod_set", on }))}
        />
        <div className="mt-1.5">
          <StatusPill tone={tone} label={ghostPodPill(pod)} title={pod.message} />
        </div>
        {change.pending || change.error ? (
          <ActionStatus
            pending={change.pending}
            error={change.error && `Could not switch GHOST_POD ${pod.enabled ? "off" : "on"}: ${change.error}`}
            className="mt-1"
          />
        ) : (
          pod.enabled && (
            <ActionStatus
              ambient
              pending={tone === "working" ? pod.message : null}
              done={tone === "ok" ? [pod.message, reading].filter(Boolean).join(" · ") : null}
              error={tone === "problem" ? pod.message : null}
              className="mt-1"
            />
          )
        )}
        {/* Only worth saying while GHOST_POD is on. */}
        {pod.enabled && (
          <Hint className="mt-0.5">
            Pausing on your watch can't pause your belt yet. A foot pod has no way to hear your watch's pause.
          </Hint>
        )}
        {pod.enabled && (
          <div className="mt-3 border-l border-white/10 pl-3">
            <Toggle
              label="GHOST_POD power: Send running power to my watch"
              description="Your watch reads running power from your PC."
              hint="Power rises with your tilt."
              checked={pod.power_enabled}
              onChange={(on) => void power.run(() => dispatch({ type: "ghost_pod_power_set", on }))}
            />
            {power.pending || power.error ? (
              <ActionStatus
                pending={power.pending}
                error={
                  power.error &&
                  `Could not switch GHOST_POD power ${pod.power_enabled ? "off" : "on"}: ${power.error}`
                }
                className="mt-1"
              />
            ) : (
              powerReading && (
                <ActionStatus
                  ambient
                  pending={pod.power_watches > 0 ? null : powerReading}
                  done={pod.power_watches > 0 ? powerReading : null}
                  className="mt-1"
                />
              )
            )}
            <Hint className="mt-0.5">Watts come from the METABOLIC_BURN estimate and your weight.</Hint>
            <Hint className="mt-0.5">Switching power leaves your watch's foot pod link up.</Hint>
          </div>
        )}
      </div>
      <div>
        <Toggle
          label="ZONE_TILT: Let heart zones trim your tilt"
          description="Zone steps in the program editor can trim speed, tilt or both."
          hint="Switched off, every heart zone trims the speed only."
          checked={heart.incline_trim}
          onChange={(on) => void tiltChange.run(() => dispatch({ type: "heart_rate_incline_trim_set", on }))}
        />
        {(tiltChange.pending || tiltChange.error) && (
          <ActionStatus
            pending={tiltChange.pending}
            error={tiltChange.error && `Could not switch ZONE_TILT ${heart.incline_trim ? "off" : "on"}: ${tiltChange.error}`}
            className="mt-1"
          />
        )}
      </div>
      <div>
        <Toggle
          label="Count key presses by walking speed"
          description="Saves how many keys you press in each minute of a walk."
          hint="Only counts are saved, never which keys."
          checked={typing.enabled}
          onChange={(on) => void typingChange.run(() => dispatch({ type: "typing_speed_set", on }))}
        />
        {(typingChange.pending || typingChange.error) && (
          <ActionStatus
            pending={typingChange.pending}
            error={
              typingChange.error && `Could not switch typing by speed ${typing.enabled ? "off" : "on"}: ${typingChange.error}`
            }
            className="mt-1"
          />
        )}
        {typing.enabled && <InputMonitoringNote />}
        {typing.enabled && <TypingSpeedTable data={typing} />}
      </div>
      <div>
        <Toggle
          label="DATA_HAVEN: Sign in to a cloud account"
          description="Shows DATA_HAVEN in System, on the LINKS tab."
          hint="Switching DATA_HAVEN off keeps your sign-in."
          checked={haven.enabled}
          onChange={(on) => void havenChange.run(() => dispatch({ type: "data_haven_set", on }))}
        />
        {(havenChange.pending || havenChange.error) && (
          <ActionStatus
            pending={havenChange.pending}
            error={havenChange.error && `Could not switch DATA_HAVEN ${haven.enabled ? "off" : "on"}: ${havenChange.error}`}
            className="mt-1"
          />
        )}
      </div>
    </Section>
  );
}

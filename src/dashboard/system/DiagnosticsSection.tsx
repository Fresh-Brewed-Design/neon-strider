import { useCallback, useRef, useState } from "react";
import { Either } from "../../components/Swap";
import { invoke } from "@tauri-apps/api/core";
import { ChevronDown, ChevronRight } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useTreadmillStore } from "../../store/treadmillStore";
import { readPref, writePref } from "../localPrefs";
import { Label, NeonButton } from "../ui";
import { CommandCycler } from "./CommandCycler";
import { DeckProfile } from "./DeckProfile";
import { Section, Toggle } from "./fields";
import { DeckStepsLine } from "./FootfallSetting";
import { PollRate } from "./PollRate";
import { TrafficRecorder } from "./TrafficRecorder";

const DEV_TOOLS_KEY = "system.devTools";
/** One confirm arms raw sending for this long, so auto-step isn't a dialog per byte. */
const RAW_ARMED_MS = 5 * 60 * 1000;

/**
 * The log folder, the traffic recorder, and behind an opt-in, a tool that
 * sends raw protocol bytes.
 */
export function DiagnosticsSection() {
  const [open, setOpen] = useState(false);
  // Raw commands can move the belt, so they sit behind an explicit opt-in that
  // is remembered per machine, plus a confirm before sending.
  const [devTools, setDevTools] = useState(() => readPref(DEV_TOOLS_KEY) === "on");
  const armedUntil = useRef(0);
  const logs = useAction();
  const raw = useAction();

  const toggleDevTools = (on: boolean) => {
    setDevTools(on);
    writePref(DEV_TOOLS_KEY, on ? "on" : "off");
  };

  const runRaw = raw.run;
  const sendRaw = useCallback(
    (body: number[]): Promise<boolean> => {
      const fire = () => {
        void runRaw(() => invoke("send_bluetooth_command", { body }));
        return true;
      };
      if (Date.now() <= armedUntil.current) return Promise.resolve(fire());
      // Only one confirm at a time; a send asked for while it is open is dropped.
      const store = useTreadmillStore.getState();
      if (store.pendingConfirmation) return Promise.resolve(false);
      return new Promise((resolve) =>
        store.confirm({
          title: "Send raw commands",
          confirmLabel: "Send",
          message: "Raw commands can start your belt. Step off first. Armed for 5 min.",
          onConfirm: () => {
            armedUntil.current = Date.now() + RAW_ARMED_MS;
            resolve(fire());
          },
          onCancel: () => resolve(false),
        }),
      );
    },
    [runRaw],
  );

  return (
    <Section
      id="sys-diagnostics"
      title="Diagnostics"
      description="Neon Strider's log for troubleshooting, plus protocol tools that are rarely needed."
    >
      <div>
        <NeonButton onClick={() => void logs.run(() => invoke("open_log_folder"))} className="px-3 py-1.5">
          Open log folder
        </NeonButton>
        <ActionStatus error={logs.error && `Could not open the log folder: ${logs.error}`} className="mt-1" />
      </div>
      {/* What your treadmill reports first (its step count), then what DECK_PROFILE learned from it. */}
      <DeckStepsLine />
      <DeckProfile />
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex w-fit items-center gap-2 rounded px-1 py-1 font-mono text-xs font-bold uppercase tracking-[0.12em] text-white/60 transition-colors hover:text-neon-cyan"
      >
        {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        <Either on={open} yes="Hide details" no="Show details" glitch />
      </button>
      {open && (
        <>
          <TrafficRecorder />
          <PollRate />
          <Toggle
            label="Developer tools"
            description="Show tools that send raw commands to your treadmill."
            checked={devTools}
            onChange={toggleDevTools}
          />
          {devTools && (
            <div>
              <Label className="mb-1 block">Command cycler</Label>
              <p className="mb-3 font-mono text-xs leading-relaxed text-white/60">
                Raw commands can start your belt, so step off your treadmill first.
              </p>
              <CommandCycler onSend={sendRaw} />
              <ActionStatus error={raw.error && `Could not send: ${raw.error}`} className="mt-2" />
            </div>
          )}
        </>
      )}
    </Section>
  );
}

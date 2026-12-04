import { AnimatePresence } from "framer-motion";
import { Bluetooth, BluetoothOff, Link2, Loader2, RefreshCw, SearchX } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { PLAIN } from "../../names";
import { useAppSnapshot } from "../../state/useAppState";
import { DialogButtons, DialogConfirmButton, DialogFrame } from "../DialogFrame";
import { useDialog } from "../useDialog";
import { cx } from "../util";

export interface BleDevice {
  id: string;
  name: string;
}

export interface ConnectFailure {
  id: string;
  message: string;
}

/**
 * Rust's link messages end "Try again." for every surface. Here the way to try
 * again is SCAN AGAIN, which the next line names, so the generic ending goes.
 */
function withoutTryAgain(message: string): string {
  return message.replace(/(?:\.\s*| and )try again\.$/i, ".");
}

/** An empty state's headline, in its colour, and its lines. */
const HEAD = "font-mono text-2xs font-bold uppercase tracking-widest";
const HEAD_RED = cx(HEAD, "text-red-400");
const BODY = "font-mono text-xs text-white/60 break-words";

/**
 * One of the empty state's wordings, all laid in one grid cell: the one in use as text, the
 * others as ghosts (swap.css) that hold their room unseen and add no text to the page.
 */
function Wording({ shown, lines }: { shown: boolean; lines: { text: string; className: string }[] }) {
  return (
    <div className="col-start-1 row-start-1 flex flex-col gap-1" aria-hidden={shown ? undefined : true}>
      {lines.map((l, i) =>
        shown ? (
          <p key={i} className={l.className}>
            {l.text}
          </p>
        ) : (
          <p key={i} className={cx(l.className, "ghost invisible")} data-text={l.text} />
        ),
      )}
    </div>
  );
}

interface BleDiscoveryModalProps {
  show: boolean;
  onClose: () => void;
  devices: BleDevice[];
  isScanning: boolean;
  /** At least one scan has finished since the dialog opened. */
  scanned: boolean;
  /** The scan failed; `message` is already plain English. */
  scanError: string | null;
  /** Bluetooth is off or missing: nothing can be found until it is on. */
  adapterOff: boolean;
  /** The device being linked right now. */
  connectingId: string | null;
  connectError: ConnectFailure | null;
  onScan: () => void;
  onConnect: (id: string) => void;
}

/**
 * The scan-and-connect dialog: found treadmills, each with its own linking
 * state and error. Escape closes it, like the X and a click outside. Its text
 * is the dashboard's mono; scanning is cyan (working, not a warning).
 */
export function BleDiscoveryModal({
  show,
  onClose,
  devices,
  isScanning,
  scanned,
  scanError,
  adapterOff,
  connectingId,
  connectError,
  onScan,
  onConnect,
}: BleDiscoveryModalProps) {
  const busy = isScanning || connectingId !== null;
  const listed = devices.length > 0;
  const platform = useAppSnapshot()?.platform;
  const settings = platform?.settings ?? "Windows settings";
  const computer = platform?.computer ?? "PC";
  const boxRef = useDialog(show, onClose);
  return (
    <AnimatePresence>
      {show && (
        <DialogFrame
          key="ble-discovery"
          boxRef={boxRef}
          titleId="ble-discovery-title"
          icon={Bluetooth}
          title="HARDWARE_LINK"
          subline={PLAIN.HARDWARE_LINK}
          onClose={onClose}
          onBackdrop={onClose}
          bodyClassName="p-4"
          scrollWhole
          footer={
            <DialogButtons>
              <DialogConfirmButton onClick={onScan} disabled={busy}>
                <RefreshCw size={14} className={isScanning ? "animate-spin" : ""} />
                Scan again
              </DialogConfirmButton>
            </DialogButtons>
          }
        >
              {/* The empty state and the list of found treadmills share one grid cell, and the
                  empty state's wordings share one inside it (each unseen but the one in use), so
                  the body is the tallest of them in every state and the dialog never jumps as a
                  scan starts, ends or finds a treadmill. */}
              <div className="grid">
              <div
                // 3rem above and below: the empty state's breathing room in the dialog.
                className={cx("col-start-1 row-start-1 flex flex-col items-center justify-center gap-3 py-12 text-center", listed && "invisible")}
                role={listed ? undefined : "status"}
                aria-hidden={listed || undefined}
              >
                  {/* The state's words first, so they show without scrolling in a short window;
                      its icon under them. */}
                  <div className="grid">
                    <Wording shown={!listed && adapterOff} lines={[
                      { text: "Bluetooth is off", className: HEAD_RED },
                      { text: scanError ?? `Turn Bluetooth on in ${settings}. Then press SCAN AGAIN.`, className: BODY },
                    ]} />
                    <Wording shown={!listed && !adapterOff && isScanning} lines={[
                      { text: "Scanning for treadmills…", className: cx(HEAD, "text-neon-cyan") },
                      { text: "Scanning takes about 5 s.", className: BODY },
                    ]} />
                    {/* The reason asks nothing of you, so the action stands as its own sentence. */}
                    <Wording shown={!listed && !adapterOff && !isScanning && scanError !== null} lines={[
                      { text: "Scan failed", className: HEAD_RED },
                      { text: scanError ? withoutTryAgain(scanError) : "", className: BODY },
                      { text: "Press SCAN AGAIN.", className: BODY },
                    ]} />
                    <Wording shown={!listed && !adapterOff && !isScanning && scanError === null && scanned} lines={[
                      { text: "No treadmills found", className: cx("font-mono text-xs font-bold uppercase tracking-widest text-white/60") },
                      { text: `Switch your treadmill on and keep your ${computer} in Bluetooth range.`, className: BODY },
                      { text: "Then press SCAN AGAIN.", className: BODY },
                    ]} />
                  </div>
                  <div className="w-12 h-12 rounded-full border border-dashed border-white/10 flex items-center justify-center">
                    {adapterOff ? (
                      <BluetoothOff className="text-red-400" size={24} />
                    ) : isScanning ? (
                      <RefreshCw className="text-neon-cyan animate-spin" size={24} />
                    ) : scanError ? (
                      <BluetoothOff className="text-red-400" size={24} />
                    ) : (
                      <SearchX className="text-white/60" size={24} />
                    )}
                  </div>
              </div>
              {listed && (
              <div className="col-start-1 row-start-1 flex flex-col gap-2">
              {devices.map((device) => {
                  const linking = connectingId === device.id;
                  const failure = connectError?.id === device.id ? connectError.message : null;
                  return (
                    <div key={device.id} className="flex flex-col gap-1.5">
                      <button
                        onClick={() => onConnect(device.id)}
                        disabled={connectingId !== null}
                        className="w-full p-4 bg-white/5 border border-white/5 rounded-xl hover:bg-neon-cyan/10 hover:border-neon-cyan/30 transition-all flex justify-between items-center group disabled:cursor-default disabled:hover:bg-white/5 disabled:hover:border-white/5"
                      >
                        {/* The id wraps anywhere where the row is narrow: it has no spaces. */}
                        <div className="flex flex-col items-start gap-1 min-w-0 text-left">
                          <span className="font-digital text-xs font-bold uppercase tracking-[0.12em]">{device.name || 'Unknown Device'}</span>
                          <span className="text-xs font-mono text-white/60 [overflow-wrap:anywhere]">{device.id}</span>
                        </div>
                        {linking ? (
                          <span className="flex shrink-0 items-center gap-1.5 font-mono text-2xs font-bold uppercase tracking-wider text-neon-cyan">
                            <Loader2 size={14} className="animate-spin" /> Linking…
                          </span>
                        ) : (
                          <Link2 className="text-white/60 group-hover:text-neon-cyan transition-colors" size={16} />
                        )}
                      </button>
                      <ActionStatus
                        pending={linking ? "Linking to your treadmill takes up to 20 s." : null}
                        error={failure}
                        className="px-1"
                      >
                        {failure && !busy && (
                          <button
                            type="button"
                            onClick={() => onConnect(device.id)}
                            className="rounded border border-neon-cyan/60 px-2 py-0.5 font-bold uppercase tracking-wider text-neon-cyan hover:bg-neon-cyan/10"
                          >
                            Retry
                          </button>
                        )}
                      </ActionStatus>
                    </div>
                  );
                })}
              {scanError && <ActionStatus error={scanError} className="px-1" />}
              </div>
              )}
              </div>
        </DialogFrame>
      )}
    </AnimatePresence>
  );
}

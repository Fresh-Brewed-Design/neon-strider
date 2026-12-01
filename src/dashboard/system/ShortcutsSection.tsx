import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { dispatch, type KeyCombo, type Shortcut, type ShortcutView } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { useTreadmillStore } from "../../store/treadmillStore";
import { Hint } from "../ui";
import { cx } from "../util";
import { OutlineButton, Section } from "./fields";

/** Each shortcut's name and what it does, in the order Rust lists them. */
const SHORTCUT_TEXT: Record<Shortcut, { name: string; does: string }> = {
  speed_up: { name: "Speed up", does: "Raises your belt speed one step." },
  speed_down: { name: "Speed down", does: "Lowers your belt speed one step." },
  incline_up: { name: "Tilt up", does: "Raises your tilt one level." },
  incline_down: { name: "Tilt down", does: "Lowers your tilt one level." },
  toggle_start: { name: "Start or pause", does: "Pauses a moving belt, starts a stopped one and sends GO to a paused program." },
  toggle_program: { name: "Run or end a program", does: "Ends the running program or runs the last one again." },
  toggle_minified: { name: "Minify the HUD", does: "Shrinks the HUD to a strip or brings the whole panel back." },
  calibration_tap: {
    name: "GROUND_TRUTH tap",
    does: "Counts only during a tap run and leaves the keys to the app in front otherwise.",
  },
};

/** A row of the shortcut list: it takes the list's columns. */
const SHORTCUT_ROW = "col-span-full grid grid-cols-subgrid";

/** The most keys one shortcut can have (Rust's `shortcuts::MAX_KEYS`). */
const MAX_KEYS = 2;

/** Keys that only modify another: a recording waits past them for the real key. */
const MODIFIER_CODES = new Set([
  "ShiftLeft",
  "ShiftRight",
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
  "CapsLock",
  "Fn",
  "FnLock",
]);

/** The key pressed, as Rust stores it, or null while only modifiers are down. */
function comboFrom(e: KeyboardEvent): KeyCombo | null {
  if (MODIFIER_CODES.has(e.code) || e.code === "") return null;
  return { code: e.code, ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, meta: e.metaKey };
}

/**
 * Listen for the next key combination, with the shortcuts paused meanwhile
 * (so one already in use reaches the dashboard). Esc cancels. Calls `done`
 * with the combination, or null when cancelled.
 */
function useRecorder(active: boolean, done: (combo: KeyCombo | null) => void) {
  // The latest callback, so re-renders (every snapshot tick) don't restart it.
  const doneRef = useRef(done);
  useEffect(() => {
    doneRef.current = done;
  });
  useEffect(() => {
    if (!active) return;
    const finish = (combo: KeyCombo | null) => doneRef.current(combo);
    void dispatch({ type: "shortcuts_recording", on: true }).catch(() => {});
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape" && !(e.ctrlKey || e.altKey || e.metaKey || e.shiftKey)) {
        finish(null);
        return;
      }
      const combo = comboFrom(e);
      if (combo) finish(combo);
    };
    const onBlur = () => finish(null);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", onBlur);
      void dispatch({ type: "shortcuts_recording", on: false }).catch(() => {});
    };
  }, [active]);
}

function ShortcutRow({
  view,
  recording,
  onRecord,
  onRecorded,
}: {
  view: ShortcutView;
  recording: boolean;
  onRecord: () => void;
  onRecorded: () => void;
}) {
  const change = useAction();
  const text = SHORTCUT_TEXT[view.shortcut];
  const combos = view.keys.map((k) => k.combo);
  const save = (keys: KeyCombo[]) =>
    void change.run(() => dispatch({ type: "shortcuts_set", shortcut: view.shortcut, keys }));

  // A recorded key joins the keys the row shows now.
  useRecorder(recording, (combo) => {
    onRecorded();
    if (combo) save([...combos, combo]);
  });

  return (
    // A row of the list's grid (ShortcutsSection): the name on the first line with its keys and ADD
    // in their own columns, on the name's baseline; what it does on the second line, under the name.
    <div className={cx(SHORTCUT_ROW, "items-baseline gap-y-0.5")} data-testid="shortcut-row">
      <span className="min-w-0 font-mono text-xs font-bold uppercase tracking-[0.15em] text-white">{text.name}</span>
      {/* The keys' and ADD's padding overhangs the name's line (-my-2) rather than growing it. Where
          the list is narrow (150 % text and up) the keys take a line of their own under what the
          shortcut does, and ADD stays on the name's line. */}
      <div className="col-start-1 row-start-3 mt-1 flex flex-wrap items-baseline justify-start gap-1.5 @min-[28rem]:col-start-2 @min-[28rem]:row-start-1 @min-[28rem]:-my-2 @min-[28rem]:justify-end">
        {view.keys.length === 0 && !recording && (
          <span className="font-mono text-xs uppercase tracking-[0.15em] text-white/60">Off</span>
        )}
        {view.keys.map((k, i) => (
          <span
            key={k.label}
            title={k.taken ? "Another app holds the key combination, so the shortcut does nothing." : undefined}
            className={cx(
              "flex items-center gap-1 rounded border px-2 py-1 font-mono text-xs",
              k.taken ? "border-red-400/50 text-red-300 line-through" : "border-neon-cyan/40 text-neon-cyan",
            )}
          >
            {k.label}
            <button
              type="button"
              aria-label={`Remove ${k.label} from ${text.name}`}
              disabled={change.pending || recording}
              onClick={() => save(combos.filter((_, j) => j !== i))}
              className="rounded text-neon-magenta/80 hover:text-neon-magenta disabled:opacity-30"
            >
              <X size={12} />
            </button>
          </span>
        ))}
        {recording && (
          <span
            role="status"
            className="rounded border border-neon-cyan/60 bg-neon-cyan/10 px-2 py-1 font-mono text-xs text-neon-cyan"
          >
            Press the keys. Esc cancels.
          </span>
        )}
      </div>
      {/* ADD has the list's last column, so the chips and ADD line up down the list. */}
      {!recording && view.keys.length < MAX_KEYS && (
        <OutlineButton
          disabled={change.pending}
          onClick={onRecord}
          aria-label={`Add a shortcut for ${text.name}`}
          className="col-start-2 row-start-1 -my-2 justify-self-end @min-[28rem]:col-start-3"
        >
          Add
        </OutlineButton>
      )}
      <Hint className="col-start-1 row-start-2">{text.does}</Hint>
      {view.keys.some((k) => k.taken) && (
        <Hint className="col-span-full mt-0.5 text-red-300/90">Another app already uses the crossed-out key. Pick another.</Hint>
      )}
      <ActionStatus pending={change.pending} error={change.error} className="col-span-full mt-0.5" />
    </div>
  );
}

/** System -> Shortcuts: each global shortcut's keys, recorded from the keyboard. */
export function ShortcutsSection() {
  const s = useAppSnapshot();
  const [recording, setRecording] = useState<Shortcut | null>(null);
  const reset = useAction();
  if (!s) return null;
  const mac = s.platform.os === "macos";
  return (
    <Section
      id="sys-shortcuts"
      title="Shortcuts"
      description={
        mac
          ? "Shortcuts work from any app and need ⌃ or ⌘, with ⌥ and ⇧ optional."
          : "Shortcuts work from any app and need Ctrl, Alt or the Windows key, with Shift optional."
      }
    >
      {/* One grid for the list: name and what it does | keys | ADD, each row a subgrid; narrow,
          name and what it does | ADD, with the keys on a line under them. */}
      <div className="@container">
        <div className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-2 gap-y-4 @min-[28rem]:grid-cols-[minmax(0,1fr)_auto_auto]" data-testid="shortcut-list">
          {s.shortcuts.list.map((view) => (
            <ShortcutRow
              key={view.shortcut}
              view={view}
              recording={recording === view.shortcut}
              onRecord={() => setRecording(view.shortcut)}
              onRecorded={() => setRecording(null)}
            />
          ))}
        </div>
      </div>
      {s.shortcuts.changed && (
        <div className="flex flex-col items-start gap-1">
          <OutlineButton
            danger
            disabled={reset.pending || recording !== null}
            onClick={() =>
              useTreadmillStore.getState().confirm({
                title: "Reset shortcuts",
                message: "Every shortcut you changed goes back to its default keys.",
                confirmLabel: "Reset",
                tone: "danger",
                onConfirm: () => void reset.run(() => dispatch({ type: "shortcuts_reset" })),
              })
            }
          >
            Reset to defaults
          </OutlineButton>
          <ActionStatus pending={reset.pending} error={reset.error} />
        </div>
      )}
    </Section>
  );
}

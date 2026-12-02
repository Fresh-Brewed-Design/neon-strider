import { dispatch, type Permission, type PermissionKind, type PermissionState } from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import type { StatusTone } from "../../state/linkStatus";
import { useAppSnapshot } from "../../state/useAppState";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow } from "../lineup";
import { StatusPill } from "../StatusPill";
import { Hint } from "../ui";
import { cx } from "../util";
import { OutlineButton, Section } from "./fields";

/** What each permission is for, as the OS's settings name it. */
const PERMISSION_TEXT: Record<PermissionKind, { name: string; why: string }> = {
  bluetooth: { name: "Bluetooth", why: "Connects to your treadmill and a heart rate sensor." },
  input_monitoring: {
    name: "Input Monitoring",
    why: "Counts key presses for Neural flow and typing by speed. Never which keys.",
  },
};

const STATE: Record<PermissionState, { label: string; tone: StatusTone; title: string }> = {
  allowed: { label: "ALLOWED", tone: "ok", title: "Allowed in System Settings." },
  denied: { label: "NOT ALLOWED", tone: "problem", title: "Turned off in System Settings." },
  not_asked: {
    label: "NOT ASKED YET",
    tone: "idle",
    title: "macOS asks the first time Neon Strider needs it.",
  },
};

/** OPEN SETTINGS for one permission, with its result under it. */
function OpenSettingsButton({ kind, className }: { kind: PermissionKind; className?: string }) {
  const open = useAction();
  return (
    <div className={cx("flex flex-col gap-1", className)}>
      <OutlineButton
        disabled={open.pending}
        onClick={() => void open.run(() => dispatch({ type: "open_permission_settings", permission: kind }))}
      >
        Open settings
      </OutlineButton>
      <ActionStatus pending={open.pending} error={open.error} align="end" />
    </div>
  );
}

function PermissionRow({ permission }: { permission: Permission }) {
  const text = PERMISSION_TEXT[permission.kind];
  const state = STATE[permission.state];
  return (
    // A row of the list's grid: the name and its pill on the first line, why under them, and OPEN
    // SETTINGS (with its status under it) on the name's baseline in the second column.
    <div className="col-span-full grid grid-cols-subgrid items-baseline gap-y-0.5" data-testid="permission-row">
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span className="font-mono text-xs font-bold uppercase tracking-[0.15em] text-white">{text.name}</span>
        <StatusPill tone={state.tone} label={state.label} title={state.title} />
      </div>
      <Hint className="col-start-1">{text.why}</Hint>
      {/* On the name's baseline: the button's padding makes that line as tall as the button. */}
      <OpenSettingsButton kind={permission.kind} className="col-start-2 row-span-2 row-start-1" />
    </div>
  );
}

/**
 * System -> Permissions (macOS): what the OS lets the app use, and a way to
 * the setting for each. Hidden where the OS asks for none (Windows).
 */
export function PermissionsSection() {
  const s = useAppSnapshot();
  const permissions = s?.platform.permissions ?? [];
  if (permissions.length === 0) return null;
  return (
    <Section
      id="sys-permissions"
      title="Permissions"
      description="macOS asks for each permission the first time Neon Strider needs it."
    >
      {/* One grid for the list: name, pill and why | OPEN SETTINGS, each row a subgrid. */}
      <div className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-2 gap-y-4" data-testid="permission-list">
        {permissions.map((p) => (
          <PermissionRow key={p.kind} permission={p} />
        ))}
      </div>
    </Section>
  );
}

/**
 * Under a feature that needs Input Monitoring: what to do while macOS hasn't
 * allowed it. Nothing where it is allowed or the OS asks for none.
 */
export function InputMonitoringNote() {
  const permissions = useAppSnapshot()?.platform.permissions ?? [];
  const state = permissions.find((p) => p.kind === "input_monitoring")?.state;
  if (state === undefined || state === "allowed") return null;
  return (
    // The note with OPEN SETTINGS beside it, or under it at the note's full width.
    <SideRow align="start" gap="0.5rem" className="rounded border border-neon-yellow/30 bg-neon-yellow/5 px-3 py-2">
      <Hint className={cx(SIDE_TEXT, "text-neon-yellow/90")}>
        {state === "denied"
          ? "macOS blocks key press counting until Neon Strider is allowed in Input Monitoring."
          : "Key presses are not counted until Input Monitoring is allowed in the macOS prompt."}
      </Hint>
      <OpenSettingsButton kind="input_monitoring" className={SIDE_CONTROLS} />
    </SideRow>
  );
}

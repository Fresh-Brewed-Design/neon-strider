// The store holds settings edited in the dashboard and a little UI state.
// Live machine state (speed, status, session totals...) comes from the Rust
// snapshot; see src/state/useAppState.ts.

import type { NeuralSensitivity } from "../ipc";

export interface CalibrationPoint {
  speed: number;
  stride_length_cm: number;
  distance_scale: number;
  /** Timed runs this point averages; absent on points saved before runs were counted (one). */
  runs?: number;
  /** Footstep runs (GAIT_SYNC) the stride averages; absent or 0 when the stride was never measured. */
  stride_runs?: number;
  /** DECK_GAIT: a stride-only point, with no belt run behind its factor; absent on every other point. */
  stride_only?: boolean;
  /** DECK_GAIT: walks the stride was learned from with the deck's step count; absent or 0 when tapped or borrowed. */
  learned_walks?: number;
}

/** What Rust keeps in its config file. Every change is pushed back to Rust as a whole. */
export interface Settings {
  lastDeviceId: string | null;
  calibrationPoints: CalibrationPoint[];
  minSpeed: number;
  maxSpeed: number;
  maxIncline: number;
  tiltMultiplier: number;
  inclineOffset: number;
  /** Neural flow on or off. */
  focusStabilityEnabled: boolean;
  /** Body weight in kg, used for the calorie estimate. */
  bodyMassKg: number;
  /** Neural flow's "Slowest speed": % of the base speed, 50 to 95. */
  neuralFloorPct: number;
  neuralSensitivity: NeuralSensitivity;
}

export interface SettingsSlice extends Settings {
  /** False until the settings have been loaded from Rust; nothing is pushed back before that. */
  isHydrated: boolean;

  hydrateSettings: (settings: Settings) => void;
  updateSettings: (patch: Partial<Settings>) => void;
  removeCalibrationPoint: (index: number) => void;
}

export interface HistorySlice {
  /** Bumped whenever the History list should reload. */
  historyRefreshTrigger: number;
  sessionMergeThresholdMinutes: number;

  triggerHistoryRefresh: () => void;
  setSessionMergeThreshold: (minutes: number) => void;
}

export interface ConfirmState {
  title: string;
  message: string;
  /** Optional detail line under the message, in small type. */
  hint?: string;
  /** The confirm button's own verb, such as "Delete" or "Disconnect"; "Confirm" when unset. */
  confirmLabel?: string;
  /** "danger" for an action that loses something: the dialog and its button turn magenta. */
  tone?: "default" | "danger";
  onConfirm: () => void;
  onCancel?: () => void;
}

export interface UISlice {
  pendingConfirmation: ConfirmState | null;

  /** Opens the shared confirm dialog. */
  confirm: (config: ConfirmState) => void;
  clearConfirmation: () => void;

  /** A program to open in the Programs editor (ECHO's "Open in Programs"), until the editor closes. */
  programRequest: number | null;
  /** Shows the Programs page with this program open in the editor. */
  openProgram: (id: number) => void;
  clearProgramRequest: () => void;

  /**
   * Run before the dashboard shows another page: an editor with unsaved edits asks first and
   * calls `go` only if the user discards them. Null when nothing needs asking.
   */
  leaveGuard: ((go: () => void) => void) | null;
  setLeaveGuard: (guard: ((go: () => void) => void) | null) => void;
}

export type TreadmillStore = SettingsSlice & HistorySlice & UISlice;

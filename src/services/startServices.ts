import { getCurrentWindow } from "@tauri-apps/api/window";
import { startWindowLife } from "../dashboard/windowLife";
import { refreshAppSnapshot } from "../state/useAppState";
import { useTreadmillStore } from "../store/treadmillStore";
import { loadSettings, startSettingsSync } from "./controlOrchestrator";
import { startHistoryRefresh } from "./sessionCoordinator";
import { hydrateSessionMergeThreshold } from "./sessionMergeSetting";

/**
 * Before each open of the dashboard (#523): what a newly built window loaded
 * at start-up, loaded again, since the window now lives as long as the app.
 * The snapshot (Rust sends none to a hidden window) and every setting, and no
 * dialog or request left over from the last open.
 */
export async function prepareForOpen(): Promise<void> {
  useTreadmillStore.setState({ pendingConfirmation: null, programRequest: null, leaveGuard: null });
  await Promise.all([refreshAppSnapshot(), loadSettings(), hydrateSessionMergeThreshold()]);
}

/**
 * Background work that only the main window runs. Call once at startup: the
 * window is built once and lives as long as the app, hidden between opens.
 */
export function startServices(): void {
  if (getCurrentWindow().label !== "main") return;
  startSettingsSync();
  startHistoryRefresh();
  void hydrateSessionMergeThreshold();
  startWindowLife(prepareForOpen).catch((e) => console.error("[dashboard] show and hide not followed", e));
}

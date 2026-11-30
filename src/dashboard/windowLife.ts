// The dashboard window lives as long as the app (#523): Rust hides it when it
// closes and shows it again on the next open, instead of building a new
// WebView2 window each time. While hidden the page is unmounted, so it runs no
// timers, animations or re-renders and holds nothing stale to show. Each open
// mounts it again from fresh state before Rust shows the window:
//
//   Rust  `dashboard-show` {show}  ->  page: `prepare()`, then mount
//   page  `dashboard_ready` {show} ->  Rust: show the window (or a timeout does)
//   Rust  `dashboard-revealed`     ->  page: report the first paint for the log
//   Rust  `dashboard-hidden`       ->  page: unmount
//
// A window Rust built and showed at once (the old cold path, still used before
// the hidden one exists) is shown when the page loads and mounts straight away.

import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import { flushSync } from "react-dom";
import { dispatch } from "../ipc";
import { afterPaint, reportPainted } from "./openTiming";

/** Rust's events to the dashboard window (`dashboard.rs`). */
export const EVENT_SHOW = "dashboard-show";
export const EVENT_REVEALED = "dashboard-revealed";
export const EVENT_HIDDEN = "dashboard-hidden";

interface State {
  /** The window shows (or is about to: mounted and ready for Rust to show it). */
  shown: boolean;
  /** Counts the opens; the page mounts afresh under each one. */
  open: number;
}

let state: State = { shown: false, open: 0 };
const listeners = new Set<() => void>();

function set(next: State) {
  state = next;
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** The open the page is mounted for, or null while the window is hidden. */
export function useDashboardOpen(): number | null {
  return useSyncExternalStore(subscribe, () => (state.shown ? state.open : null));
}

/** Whether the dashboard shows, for services outside React. */
export function dashboardShown(): boolean {
  return state.shown;
}

/** Mount the page for a new open, synchronously, so it is on the page when this returns. */
function mountNewOpen() {
  flushSync(() => set({ shown: true, open: state.open + 1 }));
}

/** The show request being prepared; a hide in the meantime cancels it. */
let pendingShow: number | null = null;

function hide() {
  pendingShow = null;
  if (state.shown) set({ ...state, shown: false });
}

/**
 * One show request from Rust: bring the state the page reads up to date
 * (`prepare`), mount the page on it, and once it has painted tell Rust it can
 * show the window. A failed `prepare` still mounts: the page then loads what
 * it can, as a freshly built window would.
 */
export async function onShowRequest(show: number, prepare: () => Promise<void>): Promise<void> {
  pendingShow = show;
  try {
    await prepare();
  } catch (e) {
    console.warn("[dashboard] refresh before show failed", e);
  }
  // Hidden again meanwhile, or a newer request took over: that one mounts.
  if (pendingShow !== show) return;
  pendingShow = null;
  mountNewOpen();
  afterPaint(() => {
    dispatch({ type: "dashboard_ready", show }).catch((e) => console.warn("[dashboard] ready not sent", e));
  });
}

let started = false;

/**
 * Follow Rust's show and hide events for the life of the page. `prepare`
 * refreshes what the page shows (the snapshot, settings) before each open.
 * Call once, from the dashboard window only.
 */
export async function startWindowLife(prepare: () => Promise<void>): Promise<void> {
  if (started) return;
  started = true;
  // A window shown as it was built mounts at once; a hidden one waits for its first open.
  if (document.visibilityState === "visible") {
    set({ shown: true, open: 1 });
    reportPainted();
  }
  await Promise.all([
    listen<{ show: number }>(EVENT_SHOW, (e) => void onShowRequest(e.payload.show, prepare)),
    listen(EVENT_REVEALED, () => reportPainted()),
    listen(EVENT_HIDDEN, () => hide()),
  ]);
  // Listening now: Rust waits for this page's ready from here on (0 is no open).
  await dispatch({ type: "dashboard_ready", show: 0 });
}

/** Tests only: back to a page that has not started. */
export function resetWindowLife(): void {
  started = false;
  pendingShow = null;
  state = { shown: false, open: 0 };
}

import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import { act, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  EVENT_HIDDEN,
  EVENT_REVEALED,
  EVENT_SHOW,
  dashboardShown,
  resetWindowLife,
  startWindowLife,
  useDashboardOpen,
} from "./windowLife";

const handlers = new Map<string, EventCallback<unknown>>();

function emit(name: string, payload: unknown = null) {
  const h = handlers.get(name);
  if (!h) throw new Error(`nobody listens to ${name}`);
  act(() => h({ event: name, id: 0, payload }));
}

let mounts = 0;
function Page() {
  const [n] = useState(() => ++mounts);
  return <div>page {n}</div>;
}
/** Like `main.tsx`: nothing while hidden, a fresh page for each open. */
function Root() {
  const open = useDashboardOpen();
  return open === null ? null : <Page key={open} />;
}

/** The commands the page dispatched, in order. */
function dispatched(): unknown[] {
  return vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, args]) => (args as { command: unknown }).command);
}

function setVisibility(state: DocumentVisibilityState) {
  Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
}

beforeEach(() => {
  resetWindowLife();
  handlers.clear();
  mounts = 0;
  vi.mocked(invoke).mockClear();
  vi.mocked(listen).mockImplementation(async (name, cb) => {
    handlers.set(name, cb as EventCallback<unknown>);
    return () => undefined;
  });
});

afterEach(() => setVisibility("visible"));

describe("the dashboard window's life (#523)", () => {
  it("a window built hidden mounts nothing until its first open, and says it listens", async () => {
    setVisibility("hidden");
    render(<Root />);
    await startWindowLife(async () => undefined);
    expect(screen.queryByText(/page/)).toBeNull();
    expect(dashboardShown()).toBe(false);
    expect(dispatched()).toEqual([{ type: "dashboard_ready", show: 0 }]);
  });

  it("an open refreshes first, then mounts the page, then tells Rust it is ready", async () => {
    setVisibility("hidden");
    render(<Root />);
    const seenAtPrepare: (string | null)[] = [];
    await startWindowLife(async () => {
      seenAtPrepare.push(screen.queryByText(/page/)?.textContent ?? null);
    });
    emit(EVENT_SHOW, { show: 7 });
    await screen.findByText("page 1");
    expect(seenAtPrepare).toEqual([null]);
    await waitFor(() => expect(dispatched()).toContainEqual({ type: "dashboard_ready", show: 7 }));
    expect(dashboardShown()).toBe(true);
  });

  it("a hide unmounts the page, and the next open mounts a fresh one", async () => {
    setVisibility("hidden");
    render(<Root />);
    await startWindowLife(async () => undefined);
    emit(EVENT_SHOW, { show: 1 });
    await screen.findByText("page 1");
    emit(EVENT_HIDDEN);
    expect(screen.queryByText(/page/)).toBeNull();
    expect(dashboardShown()).toBe(false);
    emit(EVENT_SHOW, { show: 2 });
    await screen.findByText("page 2");
  });

  it("a hide while an open is being prepared calls the open off", async () => {
    setVisibility("hidden");
    render(<Root />);
    let finish: () => void = () => undefined;
    await startWindowLife(() => new Promise<void>((resolve) => (finish = resolve)));
    emit(EVENT_SHOW, { show: 3 });
    emit(EVENT_HIDDEN);
    await act(async () => finish());
    expect(screen.queryByText(/page/)).toBeNull();
    expect(dispatched()).not.toContainEqual({ type: "dashboard_ready", show: 3 });
  });

  it("a failed refresh still mounts the page and shows it", async () => {
    setVisibility("hidden");
    render(<Root />);
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    await startWindowLife(() => Promise.reject(new Error("no snapshot")));
    emit(EVENT_SHOW, { show: 4 });
    await screen.findByText("page 1");
    await waitFor(() => expect(dispatched()).toContainEqual({ type: "dashboard_ready", show: 4 }));
  });

  it("a window shown as it was built mounts at once and reports its first paint", async () => {
    render(<Root />);
    await act(() => startWindowLife(async () => undefined));
    await screen.findByText("page 1");
    await waitFor(() => expect(dispatched()).toContainEqual({ type: "dashboard_painted" }));
  });

  it("reports the first paint after Rust shows the window", async () => {
    setVisibility("hidden");
    render(<Root />);
    await startWindowLife(async () => undefined);
    emit(EVENT_REVEALED);
    await waitFor(() => expect(dispatched()).toContainEqual({ type: "dashboard_painted" }));
  });
});

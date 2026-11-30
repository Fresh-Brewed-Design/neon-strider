import { invoke } from "@tauri-apps/api/core";
import { describe, expect, it, vi } from "vitest";
import { useTreadmillStore } from "../store/treadmillStore";
import { loadSettings, startSettingsSync, type RustConfig } from "./controlOrchestrator";

vi.mock("../state/useAppState", () => ({ subscribeAppSnapshot: () => () => undefined }));

describe("loading settings again before the dashboard shows (#523)", () => {
  it("takes Rust's newer values into the store without pushing them back", async () => {
    const calls = vi.mocked(invoke);
    let rust: Partial<RustConfig> = { body_mass_kg: 70, max_speed: 10, last_device_id: "AAAA" };
    calls.mockImplementation(async (cmd) => (cmd === "get_rust_config" ? rust : undefined));
    startSettingsSync();
    await vi.waitFor(() => expect(useTreadmillStore.getState().isHydrated).toBe(true));
    expect(useTreadmillStore.getState().bodyMassKg).toBe(70);

    // While the window was hidden, Rust saved another treadmill and the settings changed.
    rust = { body_mass_kg: 82, max_speed: 9, last_device_id: "BBBB" };
    calls.mockClear();
    await loadSettings();
    const s = useTreadmillStore.getState();
    expect([s.bodyMassKg, s.maxSpeed, s.lastDeviceId]).toEqual([82, 9, "BBBB"]);
    expect(calls.mock.calls.some(([cmd]) => cmd === "sync_orchestrator_config")).toBe(false);

    // A change made in the dashboard afterwards still goes to Rust, with the loaded treadmill.
    s.updateSettings({ bodyMassKg: 75 });
    expect(calls).toHaveBeenLastCalledWith("sync_orchestrator_config", {
      config: expect.objectContaining({ body_mass_kg: 75, last_device_id: "BBBB" }),
    });
  });
});

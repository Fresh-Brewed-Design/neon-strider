import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, DataHavenAccount, DataHavenBackup, DataHavenSync } from "../../ipc";
import { LAST_WRITER_WINS, WHAT_LEAVES } from "./dataHavenText";

let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(select: (s: AppSnapshot) => T) => (current ? select(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { DataHavenSection, NOT_CONFIGURED } = await import("./DataHavenSection");
const { LabsSection } = await import("./LabsSection");

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);
const SIGN_IN = /Sign in with Google/i;

function show(account: DataHavenAccount, enabled = true) {
  current!.data_haven = { enabled, account, last_result: null, backup: null, sync: null };
  return render(<DataHavenSection />);
}

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("System -> DATA_HAVEN", () => {
  it("is hidden while its Labs switch is off", () => {
    const { container } = show({ state: "signed_out" }, false);
    expect(container.innerHTML).toBe("");
  });

  it("says when the build has no built-in project, with no button", () => {
    show({ state: "not_configured" });
    expect(screen.getByText(NOT_CONFIGURED)).toBeTruthy();
    expect(screen.queryByRole("button", { name: SIGN_IN })).toBeNull();
  });

  it("signs in with Google from signed out", async () => {
    show({ state: "signed_out" });
    expect(screen.getByText("Opens Google in your browser.")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: SIGN_IN })));
    expect(dispatched()).toEqual([{ command: { type: "data_haven_sign_in" } }]);
  });

  it("waits for the browser with a cancel while signing in", async () => {
    show({ state: "signing_in" });
    expect(screen.getByRole("button", { name: /Waiting for Google/i })).toHaveProperty("disabled", true);
    expect(screen.getByText("Finish the sign-in in your browser.")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Cancel" })));
    expect(dispatched()).toEqual([{ command: { type: "data_haven_cancel_sign_in" } }]);
  });

  it("shows Rust's sentence after a failed sign-in, and the button again", () => {
    show({ state: "error", message: "Google sent no answer within 5 minutes.", not_allowed: false });
    expect(screen.getByRole("alert").textContent).toContain("Google sent no answer within 5 minutes.");
    expect(screen.getByRole("button", { name: SIGN_IN })).toHaveProperty("disabled", false);
  });

  it("points a refused account to its own project", () => {
    const message = "Google refused the account. The built-in cloud project is private.";
    show({ state: "error", message, not_allowed: true });
    expect(screen.getByRole("alert").textContent).toContain(message);
  });

  it("shows the account, signs out and renames the device when signed in", async () => {
    show({ state: "signed_in", email: "walker@example.com", device_name: "DESK-PC" });
    expect(screen.getByText("walker@example.com")).toBeTruthy();
    expect(screen.getByText("Names your PC in DATA_HAVEN.")).toBeTruthy();
    const input = screen.getByLabelText("Device name");
    expect(input).toHaveProperty("value", "DESK-PC");
    expect(screen.getByRole("button", { name: /^Save$/i })).toHaveProperty("disabled", true);
    fireEvent.change(input, { target: { value: "Standing desk" } });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /^Save$/i })));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Sign out/i })));
    expect(dispatched()).toEqual([
      { command: { type: "data_haven_set_device_name", name: "Standing desk" } },
      { command: { type: "data_haven_sign_out" } },
    ]);
  });
});

describe("DATA_HAVEN's walk backup", () => {
  const SIGNED_IN: DataHavenAccount = { state: "signed_in", email: "walker@example.com", device_name: "DESK-PC" };
  const BACKUP: DataHavenBackup = {
    last_sync_ms: null,
    waiting: 0,
    uploading: false,
    last_error: null,
    not_backed_up: 0,
    history: null,
  };

  function showBackup(backup: DataHavenBackup, sync: DataHavenSync | null = null) {
    current!.data_haven = { enabled: true, account: SIGNED_IN, last_result: null, backup, sync };
    return render(<DataHavenSection />);
  }

  it("says what leaves the PC, where the backup stands and Rust's error", () => {
    showBackup({ ...BACKUP, waiting: 2, last_error: "Could not reach Firestore. Check your internet connection." });
    expect(screen.getByText("2 walks waiting to upload.")).toBeTruthy();
    expect(screen.getByText("Could not reach Firestore. Check your internet connection.")).toBeTruthy();
    expect(screen.getByText(WHAT_LEAVES)).toBeTruthy();
    expect(screen.getByText("Your Strava sign-in and per-device settings stay on your PC.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Back up history/i })).toBeNull();
  });

  it("offers BACK UP HISTORY for walks only on the PC and asks Rust", async () => {
    showBackup({ ...BACKUP, not_backed_up: 312 });
    expect(screen.getByText("312 walks are only on your PC.")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Back up history/i })));
    expect(dispatched()).toEqual([{ command: { type: "data_haven_back_up_history" } }]);
  });

  it("shows BACK UP HISTORY's progress under the button while it runs", () => {
    showBackup({ ...BACKUP, history: { done: 12, total: 340 } });
    expect(screen.getByText("12 of 340 older walks backed up.")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Backing up history/i })).toHaveProperty("disabled", true);
  });

  it("shows the sync with other devices and the walks it brought (#554)", () => {
    const sync: DataHavenSync = {
      last_sync_ms: null,
      syncing: true,
      last_error: "Firestore asked for a fresh sign-in.",
      walks_rev: 3,
      pulled_walks: 4,
      conflict: "Program Workday changed on two devices, so the newer copy stays.",
    };
    showBackup(BACKUP, sync);
    expect(screen.getByText("Program Workday changed on two devices, so the newer copy stays.")).toBeTruthy();
    expect(screen.getByText(LAST_WRITER_WINS)).toBeTruthy();
    expect(screen.getByText("Syncing with your other devices now.")).toBeTruthy();
    expect(screen.getByText("History shows 4 walks from your other devices.")).toBeTruthy();
    expect(screen.getByText("Firestore asked for a fresh sign-in.")).toBeTruthy();
  });

  it("shows nothing of the backup while signed out", () => {
    show({ state: "signed_out" });
    expect(screen.queryByText(WHAT_LEAVES)).toBeNull();
  });
});

describe("System -> Labs DATA_HAVEN", () => {
  const SWITCH = "DATA_HAVEN: Sign in to a cloud account";

  it("is off by default and asks Rust to switch it on", async () => {
    render(<LabsSection />);
    expect(screen.getByRole("switch", { name: SWITCH })).toHaveAttribute("aria-checked", "false");
    await act(async () => fireEvent.click(screen.getByRole("switch", { name: SWITCH })));
    expect(dispatched()).toEqual([{ command: { type: "data_haven_set", on: true } }]);
  });
});

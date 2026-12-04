import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, DataHavenAccount, DataHavenBackup, DataHavenProject, DataHavenSync } from "../../ipc";
import { LAST_WRITER_WINS, PASSWORD_KEPT, QR_HOLDS, USE_OWN_INSTEAD, WHAT_LEAVES } from "./dataHavenText";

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

const BUILT_IN: DataHavenProject = { built_in: true, own: null, testing: false, test: null, qr: [] };

function show(account: DataHavenAccount, enabled = true, project: DataHavenProject = BUILT_IN) {
  current!.data_haven = { enabled, account, last_result: null, backup: null, sync: null, project };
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

  it("points a refused account to its own project", async () => {
    const message = "Google refused the account. The built-in cloud project is private.";
    show({ state: "error", message, not_allowed: true });
    expect(screen.getByRole("alert").textContent).toContain(message);
    expect(screen.queryByLabelText("Web config")).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: USE_OWN_INSTEAD })));
    expect(screen.getByLabelText("Web config")).toBeTruthy();
  });

  it("offers no own-project line after a refusal that isn't about the project", () => {
    show({ state: "error", message: "Google sent no answer within 5 minutes.", not_allowed: false });
    expect(screen.queryByRole("button", { name: USE_OWN_INSTEAD })).toBeNull();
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
    current!.data_haven = { enabled: true, account: SIGNED_IN, last_result: null, backup, sync, project: BUILT_IN };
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

describe("USE YOUR OWN PROJECT (#568)", () => {
  const OWN: DataHavenProject = {
    built_in: true,
    own: {
      projectId: "my-walks-1234",
      apiKey: "AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q",
      appId: "1:1:web:ab",
      databaseId: "(default)",
    },
    testing: false,
    test: null,
    qr: ["1110", "1010", "0111", "1001"],
  };

  it("pastes a web config and asks Rust to use it", async () => {
    show({ state: "signed_out" });
    expect(screen.getByText("DATA_HAVEN sends your data to the built-in project, run by Fresh Brewed Design.")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Use your own project/i })));
    const box = screen.getByLabelText("Web config");
    expect(screen.getByRole("button", { name: /Save project/i })).toHaveProperty("disabled", true);
    fireEvent.change(box, { target: { value: "const firebaseConfig = { projectId: 'x' };" } });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Save project/i })));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Setup guide/i })));
    expect(dispatched()).toEqual([
      { command: { type: "data_haven_set_project", config: "const firebaseConfig = { projectId: 'x' };" } },
      { command: { type: "data_haven_open_setup_guide" } },
    ]);
  });

  it("opens the paste box at once in a build without the built-in project", () => {
    show({ state: "not_configured" }, true, { ...BUILT_IN, built_in: false });
    expect(screen.getByLabelText("Web config")).toBeTruthy();
    expect(screen.queryByText(/DATA_HAVEN sends your data/)).toBeNull();
  });

  it("signs in to the own project with email and a masked password that is never kept", async () => {
    show({ state: "signed_out" }, true, OWN);
    expect(screen.queryByRole("button", { name: /Sign in with Google/i })).toBeNull();
    expect(screen.getByText("Using your project my-walks-1234.")).toBeTruthy();
    expect(screen.getByText("DATA_HAVEN sends your data to your Firebase project my-walks-1234 only.")).toBeTruthy();
    expect(screen.getByText(PASSWORD_KEPT)).toBeTruthy();
    const password = screen.getByLabelText("Password");
    expect(password).toHaveAttribute("type", "password");
    fireEvent.change(screen.getByLabelText("Email"), { target: { value: "walker@example.com" } });
    fireEvent.change(password, { target: { value: "s3cret" } });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /^Sign in$/i })));
    expect(dispatched()).toEqual([
      { command: { type: "data_haven_sign_in_email", email: "walker@example.com", password: "s3cret" } },
    ]);
    expect(password).toHaveProperty("value", "");
  });

  it("shows TEST's checks under the button, the QR code and USE BUILT-IN", async () => {
    show({ state: "signed_out" }, true, {
      ...OWN,
      test: [
        { state: "ok", sentence: "The project answers." },
        { state: "failed", sentence: "Email/Password sign-in is off." },
        { state: "skipped", sentence: "The rules were not checked." },
      ],
    });
    const result = screen.getByRole("list", { name: "Test result" });
    expect(result.textContent).toContain("Email/Password sign-in is off.");
    expect(screen.queryByRole("img", { name: /QR code/ })).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Show QR/i })));
    expect(screen.getByRole("img", { name: /QR code/ })).toBeTruthy();
    expect(screen.getByText(QR_HOLDS)).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /^Test$/i })));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Use built-in/i })));
    expect(dispatched()).toEqual([
      { command: { type: "data_haven_test_project" } },
      { command: { type: "data_haven_use_built_in" } },
    ]);
  });

  it("says TEST is running while Rust checks", () => {
    show({ state: "signed_out" }, true, { ...OWN, testing: true });
    expect(screen.getByRole("button", { name: /Testing/i })).toHaveProperty("disabled", true);
    expect(screen.getByText("Testing the project…")).toBeTruthy();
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

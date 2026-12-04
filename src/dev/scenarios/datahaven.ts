// Labs: DATA_HAVEN, the cloud account. ?datahaven=signedout|signingin|signedin|error|notallowed|unconfigured
// switches it on in that state (System -> LINKS). In the preview SIGN IN WITH GOOGLE waits 3 s for
// "the browser", then signs in; SIGN OUT and the device name work in memory.
// The walk backup (#552), signed in: =signedin every walk backed up (History marks them), =older
// 312 walks only on the PC with BACK UP HISTORY offered (pressing it counts them up, one a
// second), =syncing a walk uploading, =waiting two walks waiting, =syncerror two waiting after
// Firestore could not be reached, =backfill BACK UP HISTORY 12 of 340 in.
// Sync with other devices (#554): =pulled three walks from a phone and one from a device whose
// name hasn't arrived, in History with their device's line; =conflict the note after another
// device's newer copy of a program won over a change made here (#553).
import type { DataHavenAccount, DataHavenBackup, DataHavenSync } from "../../ipc";
import { params, publish, snapshot } from "../mockState";
import { sessions } from "./history";
import type { Scenario } from "./types";

const EMAIL = "walker@example.com";
const DEVICE = "DESK-PC";
// Rust's sentences (cloud/mod.rs `AuthError::sentence`).
const TIMED_OUT = "Google sent no answer within 5 minutes.";
const NOT_ALLOWED =
  "Google refused the account. The built-in cloud project is private.";

const SIGNED_IN: DataHavenAccount = { state: "signed_in", email: EMAIL, device_name: DEVICE };
// Rust's sentence (cloud/firestore.rs `WriteError::sentence`).
const OFFLINE = "Could not reach Firestore. Check your internet connection.";
const MINUTE = 60_000;

const STATES: Record<string, DataHavenAccount> = {
  signedout: { state: "signed_out" },
  signingin: { state: "signing_in" },
  signedin: SIGNED_IN,
  older: SIGNED_IN,
  syncing: SIGNED_IN,
  waiting: SIGNED_IN,
  syncerror: SIGNED_IN,
  backfill: SIGNED_IN,
  pulled: SIGNED_IN,
  conflict: SIGNED_IN,
  error: { state: "error", message: TIMED_OUT, not_allowed: false },
  notallowed: { state: "error", message: NOT_ALLOWED, not_allowed: true },
  unconfigured: { state: "not_configured" },
};

const SYNCED: DataHavenBackup = {
  last_sync_ms: Date.now() - 40 * MINUTE,
  waiting: 0,
  uploading: false,
  last_error: null,
  not_backed_up: 0,
  history: null,
};

const SYNC: DataHavenSync = {
  last_sync_ms: Date.now() - 4 * MINUTE,
  syncing: false,
  last_error: null,
  walks_rev: 0,
  pulled_walks: 0,
  conflict: null,
};

/** The sync in each signed-in state. */
function syncFor(flag: string): DataHavenSync {
  switch (flag) {
    case "pulled":
      return { ...SYNC, pulled_walks: 4 };
    case "conflict":
      return { ...SYNC, conflict: "Program Workday changed on two devices, so the newer copy stays." };
    default:
      return SYNC;
  }
}

/** Mark walks as recorded on other devices: three of the phone's, one from a device not named yet. */
function pull(flag: string) {
  if (flag !== "pulled") return;
  const n = sessions.length;
  [n - 2, n - 4, n - 7].forEach((i) => {
    if (sessions[i]) sessions[i].from_device = "PIXEL-8";
  });
  if (sessions[n - 9]) sessions[n - 9].from_device = "";
}

/** The backup in each signed-in state, and how many of History's newest walks it holds. */
function backupFor(flag: string): { backup: DataHavenBackup; held: number } {
  const all = sessions.length;
  switch (flag) {
    case "older":
      return { backup: { ...SYNCED, last_sync_ms: Date.now() - 3 * MINUTE, not_backed_up: 312 }, held: 2 };
    case "syncing":
      return { backup: { ...SYNCED, waiting: 1, uploading: true }, held: all - 1 };
    case "waiting":
      return { backup: { ...SYNCED, waiting: 2 }, held: all - 2 };
    case "syncerror":
      return { backup: { ...SYNCED, waiting: 2, last_error: OFFLINE }, held: all - 2 };
    case "backfill":
      return { backup: { ...SYNCED, last_sync_ms: Date.now() - MINUTE, history: { done: 12, total: 340 } }, held: 14 };
    default:
      return { backup: SYNCED, held: all };
  }
}

/** Mark History's newest `held` walks backed up. */
function hold(held: number) {
  sessions.forEach((s, i) => {
    s.backed_up = i >= sessions.length - held;
  });
}

let deviceName = DEVICE;
let signInTimer: ReturnType<typeof setTimeout> | null = null;

function record(ok: boolean, message: string) {
  const last = snapshot.data_haven.last_result?.at_ms ?? 0;
  snapshot.data_haven.last_result = { ok, message, at_ms: Math.max(Date.now(), last + 1) };
}

function stopWaiting() {
  if (signInTimer) clearTimeout(signInTimer);
  signInTimer = null;
}

export const dataHaven: Scenario = {
  apply() {
    const flag = params.get("datahaven");
    if (flag === null) return;
    snapshot.data_haven.enabled = true;
    snapshot.data_haven.account = STATES[flag] ?? STATES.signedout;
    if (snapshot.data_haven.account.state === "signed_in") {
      const { backup, held } = backupFor(flag);
      snapshot.data_haven.backup = backup;
      snapshot.data_haven.sync = syncFor(flag);
      hold(held);
      pull(flag);
    }
  },
  tick() {
    // BACK UP HISTORY counting up in the preview, one walk a second.
    const b = snapshot.data_haven.backup;
    if (!b?.history) return false;
    const done = b.history.done + 1;
    snapshot.data_haven.backup =
      done >= b.history.total
        ? { ...b, history: null, last_sync_ms: Date.now() }
        : { ...b, history: { ...b.history, done }, last_sync_ms: Date.now() };
    return true;
  },
  commands: {
    data_haven_set: (c) => {
      snapshot.data_haven.enabled = c.on;
      // Rust reports the backup only while the switch is on and the account signed in.
      const signedIn = snapshot.data_haven.account.state === "signed_in";
      snapshot.data_haven.backup = c.on && signedIn ? (snapshot.data_haven.backup ?? SYNCED) : null;
      snapshot.data_haven.sync = c.on && signedIn ? (snapshot.data_haven.sync ?? SYNC) : null;
      if (!c.on && snapshot.data_haven.account.state === "signing_in") {
        stopWaiting();
        snapshot.data_haven.account = { state: "signed_out" };
      }
    },
    data_haven_sign_in: () => {
      if (snapshot.data_haven.account.state === "not_configured") {
        throw "Neon Strider was built without the built-in cloud project.";
      }
      snapshot.data_haven.account = { state: "signing_in" };
      stopWaiting();
      signInTimer = setTimeout(() => {
        snapshot.data_haven.account = { state: "signed_in", email: EMAIL, device_name: deviceName };
        snapshot.data_haven.backup = { ...SYNCED, last_sync_ms: null, not_backed_up: sessions.length };
        snapshot.data_haven.sync = { ...SYNC, last_sync_ms: Date.now() };
        record(true, "Signed in to DATA_HAVEN.");
        publish();
      }, 3000);
    },
    data_haven_cancel_sign_in: () => {
      stopWaiting();
      snapshot.data_haven.account = { state: "signed_out" };
    },
    data_haven_sign_out: () => {
      stopWaiting();
      snapshot.data_haven.account = { state: "signed_out" };
      snapshot.data_haven.backup = null;
      snapshot.data_haven.sync = null;
      record(true, "Signed out of DATA_HAVEN.");
    },
    data_haven_back_up_history: () => {
      const b = snapshot.data_haven.backup;
      if (!b) throw "Sign in to DATA_HAVEN first.";
      if (b.not_backed_up > 0) {
        snapshot.data_haven.backup = { ...b, not_backed_up: 0, history: { done: 0, total: b.not_backed_up } };
      }
    },
    data_haven_set_device_name: (c) => {
      const name = c.name.trim().replace(/\s+/g, " ");
      if (name.length < 1 || name.length > 40) throw "Device names take 1 to 40 characters.";
      deviceName = name;
      if (snapshot.data_haven.account.state === "signed_in") {
        snapshot.data_haven.account = { ...snapshot.data_haven.account, device_name: name };
      }
    },
  },
};

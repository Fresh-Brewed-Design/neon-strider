// Labs: DATA_HAVEN, the cloud account. ?datahaven=signedout|signingin|signedin|error|notallowed|unconfigured
// switches it on in that state (System -> LINKS). In the preview SIGN IN WITH GOOGLE waits 3 s for
// "the browser", then signs in; SIGN OUT and the device name work in memory.
import type { DataHavenAccount } from "../../ipc";
import { params, publish, snapshot } from "../mockState";
import type { Scenario } from "./types";

const EMAIL = "walker@example.com";
const DEVICE = "DESK-PC";
// Rust's sentences (cloud/mod.rs `AuthError::sentence`).
const TIMED_OUT = "Google sent no answer within 5 minutes.";
const NOT_ALLOWED =
  "Only the owner's Google account can use the built-in project, so use your own project instead.";

const STATES: Record<string, DataHavenAccount> = {
  signedout: { state: "signed_out" },
  signingin: { state: "signing_in" },
  signedin: { state: "signed_in", email: EMAIL, device_name: DEVICE },
  error: { state: "error", message: TIMED_OUT, not_allowed: false },
  notallowed: { state: "error", message: NOT_ALLOWED, not_allowed: true },
  unconfigured: { state: "not_configured" },
};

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
  },
  commands: {
    data_haven_set: (c) => {
      snapshot.data_haven.enabled = c.on;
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
      record(true, "Signed out of DATA_HAVEN.");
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

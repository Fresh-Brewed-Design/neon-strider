// DATA_HAVEN's Firestore rules against the Firestore emulator: the owner's reads and
// writes go through, and the prototype security spec's twelve attack cases are refused.
// Run with `npm run test:rules` (starts the emulator; needs Java 21).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  assertFails,
  assertSucceeds,
  initializeTestEnvironment,
  type RulesTestContext,
  type RulesTestEnvironment,
} from "@firebase/rules-unit-testing";
import { afterAll, beforeAll, beforeEach, describe, it } from "vitest";
import { SETTING_LIMITS } from "../../src/ipc/bindings/SETTING_LIMITS.ts";

type Data = Record<string, unknown>;

const ALICE = "alice";
const BOB = "bob";
const NOW = 1_764_000_000_000;

let env: RulesTestEnvironment;

beforeAll(async () => {
  env = await initializeTestEnvironment({
    // A demo- project needs no real Firebase project or credentials.
    projectId: "demo-neon-strider",
    firestore: {
      rules: readFileSync(fileURLToPath(new URL("../firestore.rules", import.meta.url)), "utf8"),
    },
  });
});

afterAll(async () => {
  await env?.cleanup();
});

beforeEach(async () => {
  await env.clearFirestore();
});

function as(uid: string): RulesTestContext {
  return env.authenticatedContext(uid);
}

function db(uid: string) {
  return as(uid).firestore();
}

/** Writes documents with the rules off, as an existing state to test against. */
async function seed(docs: Record<string, Data>): Promise<void> {
  await env.withSecurityRulesDisabled(async (ctx) => {
    const fs = ctx.firestore();
    for (const [path, data] of Object.entries(docs)) {
      await fs.doc(path).set(data);
    }
  });
}

const profile = (uid: string, extra: Data = {}): Data => ({
  uid,
  displayName: "Walker",
  dailyQuotaKm: 5,
  easyStart: true,
  stravaMuteMode: "all",
  stravaMuteUnderMinutes: 10,
  stravaShiftEnd: "17:30",
  updatedAtMs: NOW,
  ...extra,
});

const step = { duration_minutes: 10, speed_kmh: 4, incline_pct: 5 };

const program = (uid: string, extra: Data = {}): Data => ({
  ownerUid: uid,
  localId: 1,
  name: "Post-meal",
  note: "Walking soon after a meal blunts the rise in blood sugar.",
  steps: [step],
  updatedAtMs: NOW,
  deleted: false,
  ...extra,
});

const treadmill = (uid: string, extra: Data = {}): Data => ({
  ownerUid: uid,
  treadmillKey: "a1b2c3d4e5f6",
  label: "Desk deck",
  beltLoopCm: 280,
  minSpeedKmh: 0.6,
  maxSpeedKmh: 12,
  maxInclineLevel: 15,
  inclinePctPerLevel: 1,
  inclineOffsetPct: 5,
  calibrationPoints: [{ speed: 3, stride_length_cm: 60, distance_scale: 1.02 }],
  updatedAtMs: NOW,
  ...extra,
});

const session = (uid: string, extra: Data = {}): Data => ({
  ownerUid: uid,
  startTimeMs: NOW,
  endTimeMs: NOW + 1_800_000,
  durationS: 1800,
  distanceM: 2000,
  steps: 2600,
  avgSpeedKmh: 4,
  avgHr: 110,
  sourceDeviceId: "0f6c2a9e-3b1d-4c55-9a7e-2d3f4b5c6d7e",
  stravaUploadState: "none",
  updatedAtMs: NOW,
  deleted: false,
  ...extra,
});

const chunk = (uid: string, index: number, samples: number, extra: Data = {}): Data => ({
  ownerUid: uid,
  chunkIndex: index,
  startOffsetS: index * 600,
  timestamps: Array.from({ length: samples }, (_, i) => index * 600 + i),
  speeds: Array.from({ length: samples }, () => 4.5),
  inclines: Array.from({ length: samples }, () => 5.5),
  distances: Array.from({ length: samples }, (_, i) => i * 1.25),
  heartRates: Array.from({ length: samples }, () => 110),
  ...extra,
});

const device = (uid: string, extra: Data = {}): Data => ({
  ownerUid: uid,
  name: "Desk PC",
  updatedAtMs: NOW,
  ...extra,
});

const DEVICE_PATH = `users/${ALICE}/devices/0f6c2a9e-3b1d-4c55-9a7e-2d3f4b5c6d7e`;

const SESSION_PATH = `users/${ALICE}/sessions/s1`;

describe("the owner", () => {
  it("creates, reads, updates and deletes their profile", async () => {
    const me = db(ALICE);
    await assertSucceeds(me.doc(`users/${ALICE}`).set(profile(ALICE)));
    await assertSucceeds(me.doc(`users/${ALICE}`).get());
    await assertSucceeds(me.doc(`users/${ALICE}`).update({ easyStop: true, updatedAtMs: NOW + 1 }));
    await assertSucceeds(me.doc(`users/${ALICE}`).delete());
  });

  it("writes with an unverified email (owning the uid is the check)", async () => {
    const me = as(ALICE).firestore();
    const unverified = env
      .authenticatedContext(ALICE, { email: "walker@example.com", email_verified: false })
      .firestore();
    await assertSucceeds(unverified.doc(`users/${ALICE}`).set(profile(ALICE)));
    await assertSucceeds(me.doc(`users/${ALICE}`).get());
  });

  it("saves and lists programs, treadmills and sessions", async () => {
    const me = db(ALICE);
    await assertSucceeds(me.doc(`users/${ALICE}/programs/p1`).set(program(ALICE)));
    await assertSucceeds(me.doc(`users/${ALICE}/treadmills/t1`).set(treadmill(ALICE)));
    await assertSucceeds(me.doc(SESSION_PATH).set(session(ALICE)));
    await assertSucceeds(me.collection(`users/${ALICE}/programs`).get());
    await assertSucceeds(me.collection(`users/${ALICE}/treadmills`).get());
    await assertSucceeds(me.collection(`users/${ALICE}/sessions`).get());
  });

  it("updates and soft-deletes a program, and deletes it", async () => {
    await seed({ [`users/${ALICE}/programs/p1`]: program(ALICE) });
    const me = db(ALICE);
    await assertSucceeds(
      me.doc(`users/${ALICE}/programs/p1`).update({ name: "After lunch", updatedAtMs: NOW + 1 }),
    );
    await assertSucceeds(
      me.doc(`users/${ALICE}/programs/p1`).update({ deleted: true, updatedAtMs: NOW + 2 }),
    );
    await assertSucceeds(me.doc(`users/${ALICE}/programs/p1`).delete());
  });

  it("updates a session's totals and Strava state", async () => {
    await seed({ [SESSION_PATH]: session(ALICE) });
    await assertSucceeds(
      db(ALICE)
        .doc(SESSION_PATH)
        .update({ stravaUploadState: "uploaded", stravaActivityId: "16012345678", updatedAtMs: NOW + 1 }),
    );
  });

  it("stores a full 600-sample chunk under an existing session and reads it back", async () => {
    await seed({ [SESSION_PATH]: session(ALICE) });
    const me = db(ALICE);
    await assertSucceeds(me.doc(`${SESSION_PATH}/sampleChunks/0`).set(chunk(ALICE, 0, 600)));
    await assertSucceeds(me.doc(`${SESSION_PATH}/sampleChunks/1`).set(chunk(ALICE, 1, 120)));
    await assertSucceeds(me.collection(`${SESSION_PATH}/sampleChunks`).get());
  });

  it("accepts the app's own limits at their edges", async () => {
    const me = db(ALICE);
    await assertSucceeds(
      me.doc(`users/${ALICE}`).set(
        profile(ALICE, {
          dailyQuotaKm: SETTING_LIMITS.daily_quota_km.max,
          stravaTitleTemplate: "x".repeat(SETTING_LIMITS.title_template_chars),
          stravaDescriptionTemplate: "x".repeat(SETTING_LIMITS.description_template_chars),
        }),
      ),
    );
    await assertSucceeds(
      me.doc(`users/${ALICE}/programs/p1`).set(
        program(ALICE, {
          name: "x".repeat(SETTING_LIMITS.program_name_chars),
          steps: Array.from({ length: SETTING_LIMITS.program_steps }, () => step),
        }),
      ),
    );
    await assertSucceeds(
      me.doc(`users/${ALICE}/treadmills/t1`).set(
        treadmill(ALICE, {
          minSpeedKmh: SETTING_LIMITS.min_speed_kmh.min,
          maxSpeedKmh: SETTING_LIMITS.max_speed_kmh.max,
          maxInclineLevel: SETTING_LIMITS.max_incline_level.max,
          inclineOffsetPct: SETTING_LIMITS.incline_offset_pct.min,
        }),
      ),
    );
  });
});

describe("devices (#554)", () => {
  it("lets the owner name a device, rename it and list them", async () => {
    const me = db(ALICE);
    await assertSucceeds(me.doc(DEVICE_PATH).set(device(ALICE)));
    await assertSucceeds(me.doc(DEVICE_PATH).update({ name: "Pixel 8", updatedAtMs: NOW + 1 }));
    await assertSucceeds(me.collection(`users/${ALICE}/devices`).get());
    await assertSucceeds(me.doc(DEVICE_PATH).set(device(ALICE, { name: "x".repeat(40) })));
  });

  it("refuses another user, a blank or long name, extra fields and a new owner", async () => {
    await seed({ [DEVICE_PATH]: device(ALICE) });
    const me = db(ALICE);
    await assertFails(db(BOB).doc(DEVICE_PATH).get());
    await assertFails(db(BOB).collection(`users/${ALICE}/devices`).get());
    await assertFails(me.doc(DEVICE_PATH).set(device(ALICE, { name: "" })));
    await assertFails(me.doc(DEVICE_PATH).set(device(ALICE, { name: "x".repeat(41) })));
    await assertFails(me.doc(DEVICE_PATH).set(device(ALICE, { email: "a@b.c" })));
    await assertFails(me.doc(DEVICE_PATH).update({ ownerUid: BOB }));
  });
});

describe("settings and treadmill profiles (#553)", () => {
  it("takes the personal settings at the app's limits", async () => {
    const me = db(ALICE);
    await assertSucceeds(
      me.doc(`users/${ALICE}`).set(
        profile(ALICE, {
          maxHeartRate: SETTING_LIMITS.max_heart_rate_bpm.max,
          beltReminderKm: SETTING_LIMITS.maintenance_km.min,
          beltReminderDays: SETTING_LIMITS.maintenance_days.max,
          beltReminderHours: SETTING_LIMITS.maintenance_hours.max,
          beltReminderBasis: "hours",
        }),
      ),
    );
    await assertSucceeds(
      me.doc(`users/${ALICE}`).update({ maxHeartRate: SETTING_LIMITS.max_heart_rate_bpm.min, updatedAtMs: NOW + 1 }),
    );
  });

  it("refuses settings outside the app's limits", async () => {
    const me = db(ALICE);
    await assertFails(
      me.doc(`users/${ALICE}`).set(profile(ALICE, { maxHeartRate: SETTING_LIMITS.max_heart_rate_bpm.max + 1 })),
    );
    await assertFails(
      me.doc(`users/${ALICE}`).set(profile(ALICE, { beltReminderKm: SETTING_LIMITS.maintenance_km.min - 1 })),
    );
    await assertFails(me.doc(`users/${ALICE}`).set(profile(ALICE, { beltReminderBasis: "weeks" })));
  });

  it("takes the belt reminder's service date from 2020 on and refuses an earlier one (#561)", async () => {
    const me = db(ALICE);
    await assertSucceeds(me.doc(`users/${ALICE}`).set(profile(ALICE, { beltServiceAtMs: 1_577_836_800_000 })));
    await assertSucceeds(me.doc(`users/${ALICE}`).update({ beltServiceAtMs: NOW, updatedAtMs: NOW + 1 }));
    await assertFails(me.doc(`users/${ALICE}`).update({ beltServiceAtMs: 1_577_836_799_999, updatedAtMs: NOW + 2 }));
    await assertFails(me.doc(`users/${ALICE}`).update({ beltServiceAtMs: "2026-12-06", updatedAtMs: NOW + 2 }));
  });

  it("takes the body mass at the app's limits and refuses it outside them (#578)", async () => {
    const me = db(ALICE);
    await assertSucceeds(
      me.doc(`users/${ALICE}`).set(profile(ALICE, { bodyMassKg: SETTING_LIMITS.body_mass_kg.min })),
    );
    await assertSucceeds(
      me.doc(`users/${ALICE}`).update({ bodyMassKg: SETTING_LIMITS.body_mass_kg.max, updatedAtMs: NOW + 1 }),
    );
    await assertSucceeds(me.doc(`users/${ALICE}`).update({ bodyMassKg: 82.5, updatedAtMs: NOW + 2 }));
    await assertFails(
      me.doc(`users/${ALICE}`).set(profile(ALICE, { bodyMassKg: SETTING_LIMITS.body_mass_kg.min - 1 })),
    );
    await assertFails(
      me.doc(`users/${ALICE}`).set(profile(ALICE, { bodyMassKg: SETTING_LIMITS.body_mass_kg.max + 1 })),
    );
    await assertFails(me.doc(`users/${ALICE}`).set(profile(ALICE, { bodyMassKg: "82" })));
  });

  it("takes a treadmill's limits at the app's edges and refuses them outside (#578)", async () => {
    const me = db(ALICE);
    await assertSucceeds(
      me.doc(`users/${ALICE}/treadmills/t1`).set(
        treadmill(ALICE, {
          minSpeedKmh: SETTING_LIMITS.min_speed_kmh.max,
          maxSpeedKmh: SETTING_LIMITS.max_speed_kmh.min,
          maxInclineLevel: SETTING_LIMITS.max_incline_level.min,
          inclinePctPerLevel: SETTING_LIMITS.tilt_multiplier.max,
          inclineOffsetPct: SETTING_LIMITS.incline_offset_pct.max,
        }),
      ),
    );
    await assertSucceeds(
      me.doc(`users/${ALICE}/treadmills/t1`).update({
        maxSpeedKmh: 4,
        inclinePctPerLevel: SETTING_LIMITS.tilt_multiplier.min,
        updatedAtMs: NOW + 1,
      }),
    );
    for (const bad of [
      { maxSpeedKmh: SETTING_LIMITS.max_speed_kmh.max + 1 },
      { minSpeedKmh: SETTING_LIMITS.min_speed_kmh.min - 0.1 },
      { maxInclineLevel: SETTING_LIMITS.max_incline_level.max + 1 },
      { maxInclineLevel: 2.5 },
      { inclinePctPerLevel: SETTING_LIMITS.tilt_multiplier.max + 1 },
      { inclineOffsetPct: SETTING_LIMITS.incline_offset_pct.min - 1 },
    ]) {
      await assertFails(me.doc(`users/${ALICE}/treadmills/t1`).set(treadmill(ALICE, bad)));
    }
  });

  it("keeps the points set aside and DECK_PROFILE with a treadmill", async () => {
    const me = db(ALICE);
    const deckProfile = { bytes: { "6": { took: 6 }, "15": "refused" }, levels: { "0": { took: 0 } } };
    await assertSucceeds(
      me.doc(`users/${ALICE}/treadmills/t1`).set(
        treadmill(ALICE, { calibrationPointsAside: [{ speed: 2 }], deckProfile, strideFitKmh: 4.5 }),
      ),
    );
    await assertSucceeds(
      me.doc(`users/${ALICE}/treadmills/t1`).update({ calibrationPointsAside: [], updatedAtMs: NOW + 1 }),
    );
    await assertFails(
      me.doc(`users/${ALICE}/treadmills/t1`).set(treadmill(ALICE, { deckProfile: { bytes: {}, hacked: {} } })),
    );
    await assertFails(
      me
        .doc(`users/${ALICE}/treadmills/t1`)
        .set(treadmill(ALICE, { calibrationPointsAside: Array.from({ length: 33 }, () => ({ speed: 3 })) })),
    );
  });
});

describe("the twelve attack cases", () => {
  it("1. refuses a read of another user's profile", async () => {
    await seed({ [`users/${ALICE}`]: profile(ALICE) });
    await assertFails(db(BOB).doc(`users/${ALICE}`).get());
    await assertFails(env.unauthenticatedContext().firestore().doc(`users/${ALICE}`).get());
  });

  it("2. refuses a list of another user's sessions, and of all users", async () => {
    await seed({ [SESSION_PATH]: session(ALICE) });
    await assertFails(db(BOB).collection(`users/${ALICE}/sessions`).get());
    await assertFails(db(BOB).doc(SESSION_PATH).get());
    await assertFails(db(ALICE).collection("users").get());
  });

  it("3. refuses writes that aren't the owner's (replaces the prototype's email_verified case)", async () => {
    const signedOut = env.unauthenticatedContext().firestore();
    await assertFails(signedOut.doc(`users/${ALICE}`).set(profile(ALICE)));
    await assertFails(db(BOB).doc(`users/${ALICE}`).set(profile(ALICE)));
    await assertFails(db(BOB).doc(`users/${ALICE}/programs/p1`).set(program(ALICE)));
  });

  it("4. refuses extra fields", async () => {
    const me = db(ALICE);
    await assertFails(me.doc(`users/${ALICE}/programs/p1`).set(program(ALICE, { isAdmin: true })));
    await assertFails(me.doc(`users/${ALICE}`).set(profile(ALICE, { role: "admin" })));
    await assertFails(me.doc(SESSION_PATH).set(session(ALICE, { stravaToken: "abc" })));
  });

  it("5. refuses a document that names another owner", async () => {
    const me = db(ALICE);
    await assertFails(me.doc(SESSION_PATH).set(session(BOB)));
    await assertFails(me.doc(`users/${ALICE}`).set(profile(BOB)));
    await assertFails(me.doc(`users/${ALICE}/treadmills/t1`).set(treadmill(BOB)));
  });

  it("6. refuses changing a document's owner or fixed fields", async () => {
    await seed({
      [SESSION_PATH]: session(ALICE),
      [`users/${ALICE}/treadmills/t1`]: treadmill(ALICE),
    });
    const me = db(ALICE);
    await assertFails(me.doc(SESSION_PATH).update({ ownerUid: BOB }));
    await assertFails(me.doc(SESSION_PATH).update({ startTimeMs: NOW - 1000 }));
    await assertFails(me.doc(SESSION_PATH).update({ sourceDeviceId: "other-device" }));
    await assertFails(me.doc(`users/${ALICE}/treadmills/t1`).update({ treadmillKey: "ffffffffffff" }));
  });

  it("7. refuses a sample chunk with no session, or under a mismatched id", async () => {
    const me = db(ALICE);
    await assertFails(
      me.doc(`users/${ALICE}/sessions/missing/sampleChunks/0`).set(chunk(ALICE, 0, 10)),
    );
    await seed({ [SESSION_PATH]: session(ALICE) });
    await assertFails(me.doc(`${SESSION_PATH}/sampleChunks/5`).set(chunk(ALICE, 0, 10)));
    await assertFails(db(BOB).doc(`${SESSION_PATH}/sampleChunks/0`).set(chunk(BOB, 0, 10)));
  });

  it("8. refuses poisoned document ids", async () => {
    const me = db(ALICE);
    await assertFails(me.doc(`users/${ALICE}/programs/${"p".repeat(129)}`).set(program(ALICE)));
    await assertFails(me.doc(`users/${ALICE}/programs/bad$id`).set(program(ALICE)));
    await assertFails(me.doc(`users/${ALICE}/programs/bad id`).set(program(ALICE)));
    const longUid = "u".repeat(129);
    await assertFails(db(longUid).doc(`users/${longUid}`).set(profile(longUid)));
  });

  it("9. refuses oversized arrays", async () => {
    await seed({ [SESSION_PATH]: session(ALICE) });
    const me = db(ALICE);
    await assertFails(me.doc(`${SESSION_PATH}/sampleChunks/0`).set(chunk(ALICE, 0, 601)));
    await assertFails(
      me.doc(`users/${ALICE}/programs/p1`).set(
        program(ALICE, { steps: Array.from({ length: SETTING_LIMITS.program_steps + 1 }, () => step) }),
      ),
    );
    await assertFails(
      me.doc(`users/${ALICE}/treadmills/t1`).set(
        treadmill(ALICE, { calibrationPoints: Array.from({ length: 33 }, () => ({ speed: 3 })) }),
      ),
    );
    // Series that don't line up with the timestamps.
    await assertFails(
      me.doc(`${SESSION_PATH}/sampleChunks/0`).set(chunk(ALICE, 0, 10, { speeds: [4.5] })),
    );
  });

  it("10. refuses oversized strings", async () => {
    const me = db(ALICE);
    await assertFails(
      me
        .doc(`users/${ALICE}/programs/p1`)
        .set(program(ALICE, { name: "x".repeat(SETTING_LIMITS.program_name_chars + 1) })),
    );
    await assertFails(
      me.doc(`users/${ALICE}`).set(
        profile(ALICE, {
          stravaDescriptionTemplate: "x".repeat(SETTING_LIMITS.description_template_chars + 1),
        }),
      ),
    );
    await assertFails(
      me
        .doc(`users/${ALICE}`)
        .set(profile(ALICE, { stravaTitleTemplate: "x".repeat(SETTING_LIMITS.title_template_chars + 1) })),
    );
  });

  it("11. refuses bad enum values and out-of-range numbers", async () => {
    const me = db(ALICE);
    await assertFails(me.doc(SESSION_PATH).set(session(ALICE, { stravaUploadState: "hacked" })));
    await assertFails(me.doc(`users/${ALICE}`).set(profile(ALICE, { stravaMuteMode: "invalid" })));
    await assertFails(me.doc(`users/${ALICE}`).set(profile(ALICE, { stravaShiftEnd: "25:00" })));
    await assertFails(
      me
        .doc(`users/${ALICE}`)
        .set(profile(ALICE, { dailyQuotaKm: SETTING_LIMITS.daily_quota_km.max + 1 })),
    );
    await assertFails(me.doc(SESSION_PATH).set(session(ALICE, { durationS: 86_401 })));
    await assertFails(me.doc(SESSION_PATH).set(session(ALICE, { endTimeMs: NOW - 1 })));
  });

  it("12. refuses reads and writes outside users/", async () => {
    const me = db(ALICE);
    await assertFails(me.doc("admin/config").set({ open: true }));
    await assertFails(me.doc("test/connection").get());
    await assertFails(me.doc("test/connection").set({ ok: true }));
    await assertFails(me.doc(`other/${ALICE}`).set({ uid: ALICE }));
  });
});

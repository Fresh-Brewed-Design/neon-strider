import { describe, expect, it } from "vitest";
import type { DataHavenBackup, DataHavenProject, DataHavenSync } from "../../ipc";
import { backupLine, historyLine, pulledLine, syncLine, whereDataGoes } from "./dataHavenText";
import { dayText, timeText } from "./dates";

const B: DataHavenBackup = {
  last_sync_ms: null,
  waiting: 0,
  uploading: false,
  last_error: null,
  not_backed_up: 0,
  history: null,
};
const NOW = new Date(2026, 11, 3, 15, 0).getTime();

describe("DATA_HAVEN backup lines", () => {
  it("puts uploading first, then walks waiting, then the last backup", () => {
    expect(backupLine({ ...B, uploading: true, waiting: 3 }, NOW)).toBe("Uploading a walk now.");
    expect(backupLine({ ...B, waiting: 1 }, NOW)).toBe("1 walk waiting to upload.");
    expect(backupLine(B, NOW)).toBe("No walk backed up yet.");
    const today = NOW - 30 * 60_000;
    expect(backupLine({ ...B, last_sync_ms: today }, NOW)).toBe(`Last backup at ${timeText(today)}.`);
    const before = NOW - 3 * 86_400_000;
    expect(backupLine({ ...B, last_sync_ms: before }, NOW)).toBe(
      `Last backup on ${dayText(before, NOW)}, ${timeText(before)}.`,
    );
  });

  it("says what BACK UP HISTORY would send, then its progress", () => {
    expect(historyLine(B, "PC")).toBeNull();
    expect(historyLine({ ...B, not_backed_up: 1 }, "Mac")).toBe("1 walk is only on your Mac.");
    expect(historyLine({ ...B, history: { done: 3, total: 9 } }, "PC")).toBe("3 of 9 older walks backed up.");
  });
});

describe("DATA_HAVEN sync lines (#554)", () => {
  const S: DataHavenSync = {
    last_sync_ms: null,
    syncing: false,
    last_error: null,
    walks_rev: 0,
    pulled_walks: 0,
    conflict: null,
  };

  it("says where the sync stands", () => {
    expect(syncLine({ ...S, syncing: true, last_sync_ms: NOW }, NOW)).toBe("Syncing with your other devices now.");
    expect(syncLine(S, NOW)).toBe("No sync with your other devices yet.");
    const today = NOW - 4 * 60_000;
    expect(syncLine({ ...S, last_sync_ms: today }, NOW)).toBe(`Last sync at ${timeText(today)}.`);
    const before = NOW - 2 * 86_400_000;
    expect(syncLine({ ...S, last_sync_ms: before }, NOW)).toBe(`Last sync on ${dayText(before, NOW)}, ${timeText(before)}.`);
  });

  it("counts the walks from other devices", () => {
    expect(pulledLine(S)).toBeNull();
    expect(pulledLine({ ...S, pulled_walks: 1 })).toBe("History shows 1 walk from your other devices.");
    expect(pulledLine({ ...S, pulled_walks: 9 })).toBe("History shows 9 walks from your other devices.");
  });
});

describe("where DATA_HAVEN's data goes (#568)", () => {
  const P: DataHavenProject = { built_in: true, own: null, testing: false, test: null, qr: [] };

  it("names the project in plain words", () => {
    expect(whereDataGoes(P)).toBe("DATA_HAVEN sends your data to the built-in project, run by Fresh Brewed Design.");
    const own = { projectId: "my-walks-1234", apiKey: "k", appId: "a", databaseId: "(default)" };
    expect(whereDataGoes({ ...P, own })).toBe("DATA_HAVEN sends your data to your Firebase project my-walks-1234 only.");
    expect(whereDataGoes({ ...P, built_in: false })).toBeNull();
  });
});

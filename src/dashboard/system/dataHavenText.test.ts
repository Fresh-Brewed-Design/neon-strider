import { describe, expect, it } from "vitest";
import type { DataHavenBackup } from "../../ipc";
import { backupLine, historyLine } from "./dataHavenText";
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

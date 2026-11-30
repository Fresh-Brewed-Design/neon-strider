import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useBackendAction } from "../../../components/useAction";
import type { StravaSnapshot } from "../../../ipc";
import { AutoSyncOptions, SyncActions } from "./Sync";

const { snapshot: mock } = await import("../../../dev/mockBackend");

function Options({ strava }: { strava: StravaSnapshot }) {
  const retry = useBackendAction(strava.last_result, false);
  return <AutoSyncOptions strava={strava} retry={retry} busy={false} />;
}

function Actions({ strava }: { strava: StravaSnapshot }) {
  const connect = useBackendAction(strava.last_result, false);
  const retry = useBackendAction(strava.last_result, false);
  return <SyncActions strava={strava} connect={connect} retry={retry} busy={false} activityText={null} />;
}

const REASON = "Strava turned off your API app because you need a Strava subscription.";
const paused: Partial<StravaSnapshot> = {
  activity: { state: "paused", reason: REASON },
  last_result: { ok: false, message: `Auto-sync failed. ${REASON} Auto-sync is paused until you press Retry.`, at_ms: 1, hint: "open_api_settings" },
};

beforeEach(() => vi.mocked(invoke).mockClear());

describe("Strava rollup time", () => {
  it("can't be changed while Daily rollup is off, and keeps the saved time", () => {
    render(<Options strava={{ ...mock.strava, daily_rollup: false, shift_end: "17:30" }} />);
    const time = screen.getByLabelText("Upload time");
    expect(time).toBeDisabled();
    expect(time).toHaveValue("17:30");
  });

  it("can be set while Daily rollup is on", () => {
    render(<Options strava={{ ...mock.strava, daily_rollup: true, shift_end: "17:30" }} />);
    expect(screen.getByLabelText("Upload time")).toBeEnabled();
  });
});

describe("Strava paused auto-sync", () => {
  it("says why once, under AUTO-SYNC, with RETRY NOW beside it", async () => {
    const strava = { ...mock.strava, ...paused };
    render(
      <>
        <Options strava={strava} />
        <Actions strava={strava} />
      </>,
    );
    expect(screen.getAllByText(new RegExp(REASON.slice(0, 30)))).toHaveLength(1);
    // The PAUSED tag says so: the note starts at the reason.
    expect(screen.getByRole("alert").textContent?.startsWith(REASON)).toBe(true);
    expect(screen.getByRole("button", { name: "Open Strava API settings" })).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Retry now" })));
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "strava_retry_now" } });
  });
});

describe("Strava paused auto-sync switch", () => {
  it("shows the switch paused, not plain on", () => {
    render(<Options strava={{ ...mock.strava, auto_sync: true, ...paused }} />);
    const sw = screen.getByRole("switch", { name: "Auto-sync" });
    expect(sw).toHaveAttribute("aria-checked", "true");
    expect(sw).not.toHaveClass("bg-neon-cyan");
    expect(screen.getByText("Paused")).toHaveClass("text-red-400");
  });

  it("stays plain cyan while auto-sync runs", () => {
    render(<Options strava={{ ...mock.strava, auto_sync: true }} />);
    expect(screen.getByRole("switch", { name: "Auto-sync" })).toHaveClass("bg-neon-cyan");
    expect(screen.queryByText("Paused")).toBeNull();
  });
});
describe("Strava actions without a linked account", () => {
  it("offer only Save for Strava, with no stacked reasons", () => {
    render(<Actions strava={{ ...mock.strava, connected: false, has_credentials: false, last_result: null }} />);
    expect(screen.getByRole("button", { name: "Save for Strava" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Sync now" })).toBeNull();
    expect(screen.queryByTestId("daily-uplink")).toBeNull();
    expect(screen.queryByText("Nothing uploaded yet.")).toBeNull();
  });
});

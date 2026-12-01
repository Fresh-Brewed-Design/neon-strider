import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../../../ipc";

let current: AppSnapshot | null = null;
vi.mock("../../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(sel: (s: AppSnapshot) => T) => (current ? sel(current) : null),
}));

const { snapshot: mock } = await import("../../../dev/mockBackend");
const { CalibrateOffer } = await import("./CalibrateOffer");
const { resetOfferNotNow } = await import("./offerNotNow");

const types = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, args]) => (args as { command: { type: string } }).command.type);

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
  act(() => resetOfferNotNow());
});

describe("the first-connect offer", () => {
  it("stays hidden unless Rust offers it", () => {
    render(<CalibrateOffer onCalibrate={() => {}} />);
    expect(screen.queryByRole("region", { name: "Calibrate your treadmill" })).toBeNull();
  });

  it("is GROUND_TRUTH with its plain line, an information card in cyan", () => {
    current!.calibration.offer = true;
    render(<CalibrateOffer onCalibrate={() => {}} />);
    const card = screen.getByRole("region", { name: "Calibrate your treadmill" });
    expect(screen.getByText("GROUND_TRUTH")).toBeTruthy();
    expect(screen.getByText("belt calibration")).toBeTruthy();
    expect(screen.queryByText(/NEON STRIDER \/\//)).toBeNull();
    expect(card.className).toContain("border-neon-cyan/60");
    expect(card.className).not.toContain("neon-yellow");
  });

  it("opens calibration without touching the belt", () => {
    current!.calibration.offer = true;
    const onCalibrate = vi.fn();
    render(<CalibrateOffer onCalibrate={onCalibrate} />);
    expect(screen.getByText("Your treadmill has no calibration yet.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Calibrate" }));
    expect(onCalibrate).toHaveBeenCalledOnce();
    expect(types()).toEqual([]);
  });

  it("puts its actions in one row under the text, CALIBRATE last", () => {
    current!.calibration.offer = true;
    render(<CalibrateOffer onCalibrate={() => {}} />);
    const names = screen.getAllByRole("button").map((b) => b.textContent);
    expect(names).toEqual(["Don't ask again", "Not now", "Calibrate"]);
  });

  it("NOT NOW hides the offer until the app starts again and tells Rust nothing", async () => {
    current!.calibration.offer = true;
    render(<CalibrateOffer onCalibrate={() => {}} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Not now" })));
    expect(screen.queryByRole("region", { name: "Calibrate your treadmill" })).toBeNull();
    expect(types()).toEqual([]);
  });

  it("DON'T ASK AGAIN tells Rust, which keeps it for the treadmill", async () => {
    current!.calibration.offer = true;
    render(<CalibrateOffer onCalibrate={() => {}} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Don't ask again" })));
    expect(types()).toEqual(["calibration_offer_skip"]);
  });

  it("shows a failed DON'T ASK AGAIN under the buttons", async () => {
    current!.calibration.offer = true;
    vi.mocked(invoke).mockRejectedValueOnce("Connect your treadmill first.");
    render(<CalibrateOffer onCalibrate={() => {}} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Don't ask again" })));
    expect(screen.getByText("Connect your treadmill first.")).toBeTruthy();
  });
});

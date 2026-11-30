import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot, CalibrationResult, CalibrationRunView } from "../../../ipc";

let current: AppSnapshot | null = null;
vi.mock("../../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(sel: (s: AppSnapshot) => T) => (current ? sel(current) : null),
}));

const { snapshot: mock } = await import("../../../dev/mockBackend");
const { useTreadmillStore } = await import("../../../store/treadmillStore");
const { GuidedCalibration } = await import("./GuidedCalibration");
const { ConfirmDialog } = await import("../../ConfirmDialog");

const dispatched = () =>
  vi
    .mocked(invoke)
    .mock.calls.filter(([cmd]) => cmd === "dispatch")
    .map(([, args]) => (args as { command: { type: string } }).command);

const taps = () => dispatched().filter((c) => c.type === "calibration_tap");

/** The target list and RUN ALL sit under TARGET_LIST, with its plain line under the codename. */
const openAdvanced = () => fireEvent.click(screen.getByRole("button", { name: /TARGET_LIST/ }));

const saved = { speed: 3, stride_length_cm: 68, distance_scale: 0.9, runs: 1 };

/** The mocked snapshot with a 280 cm belt for this treadmill. */
function ready(): AppSnapshot {
  const s = structuredClone(mock);
  s.calibration.belt_cm = 280;
  s.calibration.belt_treadmill = true;
  return s;
}

function runView(view: Partial<CalibrationRunView>): CalibrationRunView {
  return {
    target_kmh: 3,
    phase: "settling",
    passes: 0,
    kept: 0,
    dropped: 0,
    elapsed_s: 0,
    measured_kmh: null,
    reported_kmh: null,
    note: null,
    result: null,
    saved: false,
    undone: false,
    steps: null,
    ...view,
  };
}

function result(r: Partial<CalibrationResult> = {}): CalibrationResult {
  return {
    point: { speed: 3, stride_length_cm: 68, distance_scale: 3 / 2.82, runs: 1, stride_runs: 0, stride_only: false, learned_walks: 0 },
    real_kmh: 2.82,
    reported_kmh: 3,
    real_m: 25,
    reported_m: 26.6,
    cadence_spm: null,
    stride_measured: false,
    averaged: null,
    ...r,
  };
}

/** GROUND_TRUTH starts shut for a calibrated treadmill; open it unless a run holds it open. */
function renderOpen() {
  const view = render(<GuidedCalibration />);
  const details = screen.queryByText("GROUND_TRUTH details");
  if (details) fireEvent.click(details);
  return view;
}

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = ready();
  useTreadmillStore.setState({ calibrationPoints: [saved] });
});

describe("GuidedCalibration", () => {
  it("lists every target speed, repeats a saved one and runs a new one", async () => {
    renderOpen();
    expect(screen.getAllByText("RUN")).toHaveLength(4);
    expect(screen.getAllByText("ADD RUN")).toHaveLength(1);
    expect(screen.getByText("280 cm")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getAllByText("RUN")[1]));
    expect(dispatched()).toContainEqual({ type: "calibration_run_start", target_kmh: 4 });
  });

  it("asks the belt loop first, starting empty, and keeps RUN off until then", async () => {
    current!.calibration.belt_cm = null;
    renderOpen();
    expect(screen.getByText("LENGTH")).toBeTruthy();
    expect(screen.queryByText("RUN ALL")).toBeNull();
    expect(screen.queryByText("RUN")).toBeNull();
    const input = screen.getByLabelText("Belt loop length in cm") as HTMLInputElement;
    expect(input.value).toBe("");
    fireEvent.change(input, { target: { value: "276" } });
    await act(async () => fireEvent.click(screen.getByText("SAVE")));
    expect(dispatched()).toContainEqual({ type: "calibration_belt_set", cm: 276 });
  });

  it("CHANGE opens the belt loop with this treadmill's measured length", () => {
    renderOpen();
    fireEvent.click(screen.getByText("CHANGE"));
    expect((screen.getByLabelText("Belt loop length in cm") as HTMLInputElement).value).toBe("280");
  });

  it("shows the applied value under a stored factor outside the limits, and none inside", () => {
    useTreadmillStore.setState({
      calibrationPoints: [saved, { speed: 4.5, stride_length_cm: 74, distance_scale: 0.15 }],
    });
    renderOpen();
    expect(screen.getAllByText("Applied as 0.20.")).toHaveLength(1);
    expect(screen.getByText("0.150x")).toBeTruthy();
    expect(screen.getByText("0.900x")).toBeTruthy();
  });

  it("says a treadmill must be known before a belt length can be kept", () => {
    current!.calibration.belt_cm = null;
    current!.calibration.belt_treadmill = false;
    renderOpen();
    expect(screen.getByText(/Connect your treadmill first/)).toBeTruthy();
  });

  it("TAP, and Space in the dashboard, each send one tap; Rust times them", async () => {
    current!.calibration.run = runView({ phase: "tapping", passes: 4, kept: 3, measured_kmh: 2.8, reported_kmh: 3 });
    renderOpen();
    expect(screen.getByText("TAPPING")).toBeTruthy();
    expect(screen.getByText("3 of 8 agreeing times between passes.")).toBeTruthy();
    expect(screen.getByText("Your treadmill shows 3.0 km/h. Your belt measures 2.80 km/h.")).toBeTruthy();
    await act(async () => fireEvent.pointerDown(screen.getByText("TAP"), { button: 0 }));
    await act(async () => fireEvent.keyDown(window, { key: " " }));
    // A held key repeats, and Alt+Space is the input hook's, not the window's.
    await act(async () => fireEvent.keyDown(window, { key: " ", repeat: true }));
    await act(async () => fireEvent.keyDown(window, { key: " ", altKey: true }));
    expect(taps()).toHaveLength(2);
  });

  it("Space is not a tap while a dialog is open", async () => {
    current!.calibration.run = runView({ phase: "tapping", passes: 2, kept: 1 });
    useTreadmillStore.setState({ pendingConfirmation: null });
    render(
      <>
        <GuidedCalibration />
        <ConfirmDialog />
      </>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete the 3.0 km/h point" }));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    await act(async () => fireEvent.keyDown(window, { key: " " }));
    expect(taps()).toHaveLength(0);
    // Closed again, Space taps as before.
    await act(async () => fireEvent.keyDown(window, { key: "Escape" }));
    await act(async () => fireEvent.keyDown(window, { key: " " }));
    expect(taps()).toHaveLength(1);
  });

  it("Space typed into a field is not a tap", async () => {
    current!.calibration.run = runView({ phase: "tapping", passes: 2, kept: 1 });
    renderOpen();
    openAdvanced();
    await act(async () => fireEvent.keyDown(screen.getByLabelText("ADD_SPEED"), { key: " " }));
    expect(taps()).toHaveLength(0);
  });

  it("names dropped taps and Rust's restart note", () => {
    current!.calibration.run = runView({
      phase: "tapping",
      passes: 7,
      kept: 5,
      dropped: 1,
      note: "The speed changed (3.0 to 3.5 km/h), so tapping starts again.",
    });
    renderOpen();
    expect(screen.getByText("1 tap dropped as a miss or a double.")).toBeTruthy();
    expect(screen.getByText(/so tapping starts again/)).toBeTruthy();
  });

  it("a measured run says in plain words that Rust saved the point, and offers UNDO and TAP AGAIN", async () => {
    current!.calibration.run = runView({ phase: "measured", passes: 9, kept: 8, saved: true, result: result() });
    renderOpen();
    expect(screen.getByText("At 3.0 km/h your belt runs 6.0% slower than your treadmill shows. Saved.")).toBeTruthy();
    expect(screen.queryByText("TAP")).toBeNull();
    for (const gone of ["SAVE POINT", "AVERAGE IN", "Discard"]) expect(screen.queryByText(gone)).toBeNull();
    // The point is saved: no STOP, one result row, and CLOSE is the way on.
    expect(screen.queryByText("STOP")).toBeNull();
    expect(screen.getAllByText("TRUE_VELOCITY")).toHaveLength(1);
    expect(screen.getAllByText("PASSES")).toHaveLength(1);
    expect(screen.getByText("TAP AGAIN")).toBeTruthy();
    expect(screen.getByText("CLOSE").className).toContain("border-neon-cyan");
    expect(screen.getByText("UNDO").className).not.toContain("neon-cyan");
    await act(async () => fireEvent.keyDown(window, { key: " " }));
    expect(taps()).toHaveLength(0);
    // The card sends nothing to the store or to the saved points: Rust saved them.
    expect(useTreadmillStore.getState().calibrationPoints).toEqual([saved]);
    expect(dispatched().filter((c) => c.type.startsWith("calibration_"))).toEqual([]);
    await act(async () => fireEvent.click(screen.getByText("UNDO")));
    expect(dispatched()).toContainEqual({ type: "calibration_undo" });
  });

  it("after UNDO the card says the run is undone and offers no UNDO", () => {
    current!.calibration.run = runView({ phase: "measured", passes: 9, kept: 8, undone: true, result: result() });
    renderOpen();
    expect(screen.getByText("At 3.0 km/h your belt runs 6.0% slower than your treadmill shows. Undone.")).toBeTruthy();
    expect(screen.queryByText("UNDO")).toBeNull();
    expect(screen.getByText("TAP AGAIN")).toBeTruthy();
    expect(screen.getByText("CLOSE")).toBeTruthy();
  });

  it("TAP AGAIN asks Rust to clear the taps", async () => {
    current!.calibration.run = runView({ phase: "measured", passes: 9, kept: 8, result: result() });
    renderOpen();
    await act(async () => fireEvent.click(screen.getByText("TAP AGAIN")));
    expect(dispatched()).toContainEqual({ type: "calibration_tap_reset" });
  });

  it("shows a tapping run from the snapshot without pressing RUN (dashboard reopened)", () => {
    current!.calibration.run = runView({ target_kmh: 4, phase: "tapping", passes: 3, kept: 2, elapsed_s: 23 });
    renderOpen();
    expect(screen.getByText("TAPPING")).toBeTruthy();
    expect(screen.getByText("0:23.0")).toBeTruthy();
    expect(screen.getByText("TAP")).toBeTruthy();
  });

  it("RUN ALL leaves the speeds to Rust's stored list", async () => {
    renderOpen();
    openAdvanced();
    await act(async () => fireEvent.click(screen.getByText("RUN ALL")));
    expect(dispatched()).toContainEqual({ type: "calibration_sweep_start" });
  });

  it("a sweep between speeds offers RUN on the next one and hides the row buttons", async () => {
    current!.calibration.sweep = { targets_kmh: [2, 3, 4], marks: ["saved", "skipped", "pending"], current: 2 };
    renderOpen();
    expect(screen.getByText("SWEEP 3/3")).toBeTruthy();
    expect(screen.queryByText("RUN ALL")).toBeNull();
    expect(screen.queryAllByText("RUN")).toHaveLength(0);
    expect(screen.queryAllByText("ADD RUN")).toHaveLength(0);
    await act(async () => fireEvent.click(screen.getByText("RUN 4.0 km/h")));
    expect(dispatched()).toContainEqual({ type: "calibration_sweep_run" });
    // STOP is there too, and nothing in the sweep starts the belt by itself.
    await act(async () => fireEvent.click(screen.getByText("STOP")));
    expect(dispatched()).toContainEqual({ type: "stop" });
  });

  it("in a sweep, a saved run offers UNDO and RUN on the next speed", async () => {
    current!.calibration.sweep = { targets_kmh: [3, 4], marks: ["saved", "pending"], current: 1 };
    current!.calibration.run = runView({ phase: "measured", passes: 9, kept: 8, saved: true, result: result() });
    renderOpen();
    expect(screen.getByText("UNDO")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByText("RUN 4.0 km/h")));
    expect(dispatched()).toContainEqual({ type: "calibration_sweep_run" });
  });

  it("in a sweep, an undone speed is up again, with RUN and NEXT", async () => {
    current!.calibration.sweep = { targets_kmh: [3, 4], marks: ["pending", "pending"], current: 0 };
    current!.calibration.run = runView({ phase: "measured", passes: 9, kept: 8, undone: true, result: result() });
    renderOpen();
    expect(screen.queryByText("UNDO")).toBeNull();
    await act(async () => fireEvent.click(screen.getByText("NEXT")));
    expect(dispatched()).toContainEqual({ type: "calibration_sweep_next", saved: false });
  });

  it("STOP in the run panel is never disabled", () => {
    current!.calibration.run = runView({ target_kmh: 4, phase: "tapping", passes: 2, kept: 1 });
    renderOpen();
    expect((screen.getByText("STOP") as HTMLButtonElement).disabled).toBe(false);
  });

  it("STOP is a magenta outline and END RUN says it leaves your belt going", async () => {
    current!.calibration.run = runView({ target_kmh: 4, phase: "tapping", passes: 2, kept: 1 });
    renderOpen();
    expect(screen.getByText("STOP").className).toContain("border-neon-magenta");
    expect(screen.getByText("STOP").className).not.toContain("red");
    expect(screen.getByText("END RUN leaves your belt going.")).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByText("END RUN")));
    expect(dispatched()).toContainEqual({ type: "calibration_run_close" });
  });

  it("asks the fastest walk and offers START FRESH under the points, not above them", () => {
    renderOpen();
    const points = screen.getByText("POINTS");
    const fastest = screen.getByText("Fastest walk");
    const fresh = screen.getByText("START FRESH");
    expect(points.compareDocumentPosition(fastest) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(points.compareDocumentPosition(fresh) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // Its stepper carries its unit.
    expect(fastest.closest("div")!.textContent).toContain("km/h");
  });

  it("asks before deleting a measured point, naming its speed and runs", () => {
    useTreadmillStore.setState({ calibrationPoints: [{ ...saved, runs: 3 }], pendingConfirmation: null });
    renderOpen();
    fireEvent.click(screen.getByRole("button", { name: "Delete the 3.0 km/h point" }));
    expect(useTreadmillStore.getState().calibrationPoints).toHaveLength(1);
    const ask = useTreadmillStore.getState().pendingConfirmation;
    expect(ask).toMatchObject({
      title: "Delete the 3.0 km/h point",
      message: "The 3.0 km/h point and its 3 runs are deleted for good.",
      confirmLabel: "Delete",
      tone: "danger",
    });
    act(() => ask?.onConfirm());
    expect(useTreadmillStore.getState().calibrationPoints).toEqual([]);
  });

  it("a DECK_GAIT stride says it was learned, and a stride-only point shows no factor", () => {
    useTreadmillStore.setState({
      calibrationPoints: [
        { speed: 1, stride_length_cm: 19.4, distance_scale: 0.9, runs: 0, stride_only: true, learned_walks: 2 },
        saved,
        { speed: 4.5, stride_length_cm: 71.2, distance_scale: 0.887, runs: 1, learned_walks: 3 },
      ],
      pendingConfirmation: null,
    });
    renderOpen();
    expect(screen.getAllByText("DECK_GAIT")).toHaveLength(2);
    // What replaces a learned stride is the same for every row, so it shows once under the list.
    expect(screen.getAllByText("A GAIT_SYNC run at a point's speed replaces its learned stride.")).toHaveLength(1);
    expect(screen.queryByText("learned stride")).toBeNull();
    expect(screen.getByText("Stride learned from your treadmill's steps over 2 walks.")).toBeTruthy();
    expect(screen.getByText("Stride learned from your treadmill's steps over 3 walks.")).toBeTruthy();
    expect(screen.getByText("No belt run at 1.0 km/h yet.")).toBeTruthy();
    expect(screen.queryByText("No belt run at 4.5 km/h yet.")).toBeNull();
    expect(screen.getByText("--")).toBeTruthy();
    expect(screen.getByText("0.887x")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Delete the 1.0 km/h point" }));
    expect(useTreadmillStore.getState().pendingConfirmation).toMatchObject({
      message: "The 1.0 km/h point and its learned stride is deleted for good.",
    });
  });

  it("ADD sends the speed to Rust and shows the list Rust keeps", async () => {
    const { rerender } = renderOpen();
    openAdvanced();
    fireEvent.change(screen.getByLabelText("ADD_SPEED"), { target: { value: "3.5" } });
    await act(async () => fireEvent.click(screen.getByText("ADD")));
    expect(dispatched()).toContainEqual({ type: "calibration_target_add", kmh: 3.5 });
    expect(screen.queryByText("3.5 km/h")).toBeNull();
    current = structuredClone(current!);
    current.calibration.targets.push({ kmh: 3.5, runnable: true });
    rerender(<GuidedCalibration />);
    expect(screen.getByText("3.5 km/h")).toBeTruthy();
  });

  it("shows Rust's refusal under ADD_SPEED", async () => {
    vi.mocked(invoke).mockRejectedValueOnce("4.0 km/h is already in the list.");
    renderOpen();
    openAdvanced();
    fireEvent.change(screen.getByLabelText("ADD_SPEED"), { target: { value: "4" } });
    await act(async () => fireEvent.click(screen.getByText("ADD")));
    expect(screen.getByText("4.0 km/h is already in the list.")).toBeTruthy();
    expect((screen.getByLabelText("ADD_SPEED") as HTMLInputElement).value).toBe("4");
  });

  it("removes an uncalibrated speed through Rust, never a saved point's or the open run's", async () => {
    current!.calibration.run = runView({ target_kmh: 5 });
    renderOpen();
    expect(screen.queryByLabelText("Remove 3.0 km/h from the target list")).toBeNull();
    expect(screen.queryByLabelText("Remove 5.0 km/h from the target list")).toBeNull();
    await act(async () => fireEvent.click(screen.getByLabelText("Remove 4.0 km/h from the target list")));
    expect(dispatched()).toContainEqual({ type: "calibration_target_remove", kmh: 4 });
  });

  it("a stored speed outside the treadmill's range is listed but can't be run", () => {
    current!.calibration.targets.push({ kmh: 14, runnable: false });
    renderOpen();
    expect(screen.getByText("14.0 km/h")).toBeTruthy();
    expect(screen.getByText(/14.0 km\/h is outside your treadmill's speed range/)).toBeTruthy();
    const runs = screen.getAllByText("RUN").map((r) => r.closest("button")!);
    expect(runs[runs.length - 1].disabled).toBe(true);
    expect(screen.getByLabelText("Remove 14.0 km/h from the target list")).toBeTruthy();
  });
});

describe("GuidedCalibration Close", () => {
  it("shows a refused Close under the run's buttons", async () => {
    current!.calibration.run = runView({ phase: "measured", passes: 9, kept: 8, result: result() });
    renderOpen();
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    await act(async () => fireEvent.click(screen.getByText("CLOSE")));
    expect(dispatched()).toContainEqual({ type: "calibration_run_close" });
    expect(screen.getByText("Treadmill not connected")).toBeTruthy();
  });
  it("shows a status line and keeps the panel shut for a calibrated treadmill until asked", () => {
    render(<GuidedCalibration />);
    // Counted against every speed the panel lists (2.0 to 6.0 km/h).
    expect(screen.getByText(/1 of 5 calibrated · 3.0 km\/h/)).toBeTruthy();
    expect(screen.queryByText("RUN")).toBeNull();
    const details = screen.getByRole("button", { name: "GROUND_TRUTH details" });
    expect(details.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(details);
    expect(details.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getAllByText("RUN").length).toBeGreaterThan(0);
  });

  it("is open with no status line for a treadmill with no points", () => {
    useTreadmillStore.setState({ calibrationPoints: [] });
    render(<GuidedCalibration />);
    expect(screen.queryByText("GROUND_TRUTH details")).toBeNull();
    expect(screen.getAllByText("RUN").length).toBeGreaterThan(0);
  });

  it("stays open while a run is open", () => {
    current!.calibration.run = runView({ target_kmh: 3 });
    render(<GuidedCalibration />);
    expect(screen.queryByText("GROUND_TRUTH details")).toBeNull();
    expect(screen.getByText("TAP")).toBeTruthy();
  });

  it("lists only saved points until the loop is saved, and says why beside BELT_LOOP's field", () => {
    current!.calibration.belt_cm = null;
    renderOpen();
    expect(screen.getAllByText("Press SAVE to list the speeds to RUN.")).toHaveLength(1);
    // The 3.0 km/h point stays (it can be deleted); the four empty speeds wait for the loop.
    expect(screen.getAllByText("VELOCITY")).toHaveLength(1);
    expect(screen.queryByText("Uncalibrated")).toBeNull();
    expect(screen.queryByText("RUN")).toBeNull();
    expect(screen.queryByText("ADD RUN")).toBeNull();
  });

  it("shows no POINTS heading with nothing to list before the loop is saved", () => {
    current!.calibration.belt_cm = null;
    useTreadmillStore.setState({ calibrationPoints: [] });
    render(<GuidedCalibration />);
    expect(screen.queryByText("POINTS")).toBeNull();
    expect(screen.getByText("LENGTH")).toBeTruthy();
  });

  it("puts STRIDE_FIT under the points, apart from calibration", () => {
    renderOpen();
    const points = screen.getByText("POINTS");
    const fit = screen.getByText("STRIDE_FIT");
    expect(points.compareDocumentPosition(fit) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("says the tape and RUN once, only while a RUN shows", () => {
    renderOpen();
    expect(screen.getByText("Press RUN, then tap each time the mark passes.")).toBeTruthy();
  });

  it("marks the panel and brings it into view while GROUND_TRUTH holds the dashboard on top", () => {
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    current!.guided_task = { pinned: true, tasks: ["ground_truth"], unpin_in_s: 1500 };
    renderOpen();
    const panel = screen.getByTestId("ground-truth");
    expect(panel.className).toContain("border-neon-yellow");
    expect(screen.getByText("LOCKED ON TOP")).toBeTruthy();
    expect(scroll.mock.contexts).toContain(panel);
  });

  it("leaves the panel unmarked with no guided task", () => {
    renderOpen();
    expect(screen.getByTestId("ground-truth").className).not.toContain("border-neon-yellow");
    expect(screen.queryByText("LOCKED ON TOP")).toBeNull();
  });
});

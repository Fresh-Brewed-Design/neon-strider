import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../../ipc";

let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(sel: (s: AppSnapshot) => T) => (current ? sel(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { useTreadmillStore } = await import("../../store/treadmillStore");
const { OPEN_LINK_EVENT } = await import("../util");
const { ProgramsPage } = await import("./ProgramsPage");

function show(patch: (s: AppSnapshot) => void) {
  const s = structuredClone(mock);
  s.active_program = null;
  patch(s);
  current = s;
  useTreadmillStore.setState({ pendingConfirmation: null });
  return render(<ProgramsPage />);
}

beforeEach(() => vi.mocked(invoke).mockClear());

describe("Programs empty state", () => {
  it("says there are no programs and points to New and ECHO", () => {
    show((s) => (s.programs = []));
    const empty = screen.getByTestId("programs-empty");
    expect(empty).toHaveTextContent("No programs yet.");
    expect(empty).toHaveTextContent("Use New to build a program or ECHO on History to turn a walk into a program.");
  });

  it("has a New button that opens the editor like the header's", () => {
    show((s) => (s.programs = []));
    const news = screen.getAllByRole("button", { name: "New" });
    expect(news).toHaveLength(2);
    fireEvent.click(news[1]);
    expect(screen.queryByTestId("programs-empty")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "New" })).not.toBeInTheDocument();
  });
});

describe("Programs offline", () => {
  it("shows why Run is off with a Connect that opens the link dialog", () => {
    const opened = vi.fn();
    window.addEventListener(OPEN_LINK_EVENT, opened);
    show((s) => Object.assign(s.connection, { connected: false, link: { state: "idle" } }));
    // The link's pill and line, as Live shows them.
    expect(screen.getByTestId("programs-offline")).toHaveTextContent("NO_CARRIER");
    expect(screen.getByTestId("programs-offline")).toHaveTextContent("Treadmill offline.");
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    expect(opened).toHaveBeenCalledTimes(1);
    window.removeEventListener(OPEN_LINK_EVENT, opened);
    expect(vi.mocked(invoke).mock.calls.filter(([c]) => c === "dispatch")).toEqual([]);
  });

  it("offers no Connect while linking, and nothing when connected", () => {
    const { unmount } = show((s) => Object.assign(s.connection, { connected: false, link: { state: "connecting", attempt: 1, of: 3 } }));
    expect(screen.getByTestId("programs-offline")).toHaveTextContent("Linking to treadmill… try 1 of 3");
    expect(screen.queryByRole("button", { name: "Connect" })).not.toBeInTheDocument();
    unmount();
    show((s) => Object.assign(s.connection, { connected: true }));
    expect(screen.queryByTestId("programs-offline")).not.toBeInTheDocument();
  });
});

describe("Programs delete", () => {
  it("shows a refused delete in the program's own row", async () => {
    show(() => {});
    const name = current!.programs[0].name;
    fireEvent.click(screen.getByRole("button", { name: `Delete ${name}` }));
    vi.mocked(invoke).mockRejectedValueOnce("Program is running");
    await act(async () => useTreadmillStore.getState().pendingConfirmation!.onConfirm());
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("dispatch", { command: { type: "program_delete", id: current!.programs[0].id } });
    const row = screen.getByRole("button", { name: `Delete ${name}` }).closest("li")!;
    expect(within(row).getByRole("alert")).toHaveTextContent("Program is running");
  });
});

describe("Clone", () => {
  it("opens the editor with a copy as a new program and saves nothing", () => {
    show(() => undefined);
    fireEvent.click(screen.getByRole("button", { name: "Clone Brisk" }));
    expect(screen.getByText("New program")).toBeInTheDocument();
    expect(screen.getByLabelText("Name")).toHaveValue("Brisk // CLONE");
    expect(screen.getAllByDisplayValue("5.0")).toHaveLength(1);
    expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch")).toHaveLength(0);
  });

  it("saves the copy as id 0 through program_save", async () => {
    show(() => undefined);
    fireEvent.click(screen.getByRole("button", { name: "Clone Brisk" }));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /^save$/i })));
    const saves = vi
      .mocked(invoke)
      .mock.calls.filter(([cmd]) => cmd === "dispatch")
      .map(([, args]) => (args as { command: { type: string; program: { id: number; name: string } } }).command);
    expect(saves).toHaveLength(1);
    expect(saves[0].type).toBe("program_save");
    expect(saves[0].program).toMatchObject({ id: 0, name: "Brisk // CLONE" });
  });

  it("does not leak into the New draft opened after it", () => {
    show(() => undefined);
    fireEvent.click(screen.getByRole("button", { name: "Clone Brisk" }));
    fireEvent.click(screen.getAllByRole("button", { name: "Cancel" })[0]);
    fireEvent.click(screen.getByRole("button", { name: "New" }));
    expect(screen.getByLabelText("Name")).toHaveValue("");
  });
});

import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppSnapshot } from "../../ipc";

let current: AppSnapshot | null = null;
vi.mock("../../state/useAppState", () => ({
  useAppSnapshot: () => current,
  useAppState: <T,>(select: (s: AppSnapshot) => T) => (current ? select(current) : null),
}));

const { snapshot: mock } = await import("../../dev/mockBackend");
const { HudPage } = await import("./HudPage");

const dispatched = () => vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "dispatch").map(([, a]) => a);

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  current = structuredClone(mock);
});

describe("HUD page minify shortcut", () => {
  it("names the minify shortcut and where to change it", () => {
    render(<HudPage />);
    expect(screen.getByText("Alt+Insert shrinks the HUD to a strip and back.")).toBeInTheDocument();
    expect(screen.getByText("Set the key in System, CORE, Shortcuts.")).toBeInTheDocument();
  });

  it("says Off while it has no key", () => {
    const minify = current!.shortcuts.list.find((v) => v.shortcut === "toggle_minified")!;
    minify.keys = [];
    render(<HudPage />);
    expect(screen.getByText("The minify shortcut is off.")).toBeInTheDocument();
  });
});

describe("HUD page widget rows", () => {
  it("puts each stat's HUD label in one right-hand column, with HUD said once per list", () => {
    current!.hud.widgets = ["VELOCITY", "CONTROLS"];
    render(<HudPage />);
    // HUD heads the column in each list, and no row repeats it.
    expect(screen.getAllByText("HUD").filter((e) => e.tagName === "SPAN")).toHaveLength(2);
    expect(screen.queryByText(/HUD:/)).toBeNull();
    const shorts = screen.getAllByTestId("hud-short").map((e) => e.textContent);
    // Pinned: VELOCITY's VEL, and the CONTROLS module shows as itself with no label.
    expect(shorts.slice(0, 2)).toEqual(["VEL", ""]);
    expect(shorts).toContain("TILT");
    expect(shorts).toContain("WALKED");
    // The plain line keeps its own line under the name.
    expect(screen.getByText("belt speed")).toBeInTheDocument();
    expect(screen.getByText("PC time spent walking")).toBeInTheDocument();
  });
});

describe("HUD page widget list columns", () => {
  it("makes each list one grid whose header and rows take its columns, with no set widths", () => {
    current!.hud.widgets = ["VELOCITY", "CONTROLS"];
    render(<HudPage />);
    for (const id of ["hud-list-pinned", "hud-list-available"]) {
      const list = screen.getByTestId(id);
      expect(list.className).toMatch(/\bgrid\b/);
      const rows = [...list.querySelectorAll("li"), list.firstElementChild!];
      expect(rows.length).toBeGreaterThan(1);
      for (const row of rows) expect(row.className).toContain("grid-cols-subgrid");
      expect(list.innerHTML).not.toMatch(/w-\[|pl-\[/);
    }
    // The short label sits on the codename's line, in the column after the name.
    const vel = screen.getAllByTestId("hud-short")[0];
    expect(vel.style.gridRow).toBe("1");
    expect(vel.style.gridColumn).toBe("2");
  });
});

describe("HUD page pickers with the keyboard", () => {
  it("moves the display on Enter after an arrow key, and a click on the primary forgets a missing one", async () => {
    render(<HudPage />);
    const group = screen.getByRole("radiogroup", { name: "Display" });
    const primary = screen.getByRole("radio", { name: /^Display 1/ });
    expect(group).toContainElement(primary);
    expect(primary).toHaveAttribute("tabindex", "0");
    await act(async () => fireEvent.keyDown(primary, { key: "ArrowDown" }));
    expect(dispatched()).toEqual([]);
    const second = screen.getByRole("radio", { name: /^Display 2/ });
    expect(second).toHaveFocus();
    await act(async () => fireEvent.keyDown(second, { key: "Enter" }));
    await act(async () => fireEvent.click(primary));
    expect(dispatched()).toEqual([
      { command: { type: "hud_set_monitor", monitor: mock.hud_monitors[1].name } },
      { command: { type: "hud_set_monitor", monitor: null } },
    ]);
  });

  it("sends the next idle mode on ArrowDown and the last on End", async () => {
    render(<HudPage />);
    const full = screen.getByRole("radio", { name: /^Show everything/ });
    await act(async () => fireEvent.keyDown(full, { key: "ArrowDown" }));
    await act(async () => fireEvent.keyDown(full, { key: "End" }));
    expect(dispatched()).toEqual([
      { command: { type: "hud_set_idle_mode", mode: "strip" } },
      { command: { type: "hud_set_idle_mode", mode: "hidden" } },
    ]);
  });
});

describe("HUD page status lines", () => {
  it("shows a refused remove under the widget's own row", async () => {
    render(<HudPage />);
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    const remove = screen.getAllByRole("button", { name: "Remove" })[0];
    await act(async () => fireEvent.click(remove));
    expect(remove.closest("li")).toHaveTextContent("Treadmill not connected");
  });

  it("shows a refused corner under the corner picker", async () => {
    render(<HudPage />);
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Top left" })));
    expect(dispatched()).toEqual([{ command: { type: "hud_set_anchor", anchor: "top_left" } }]);
    expect(screen.getByRole("alert")).toHaveTextContent("Treadmill not connected");
  });
});

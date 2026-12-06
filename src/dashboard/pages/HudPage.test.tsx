import { act, fireEvent, render, screen, within } from "@testing-library/react";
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
    expect(screen.getByRole("button", { name: "Change the key" })).toBeInTheDocument();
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

describe("HUD page quick programs", () => {
  const seatedSent = () =>
    dispatched().map((a) => (a as { command: { type: string } }).command).filter((c) => c.type === "seated_set_config");
  const chips = () => within(screen.getByRole("list", { name: "Programs on the HUD" })).getAllByRole("button");

  it("numbers the picks in the order picked and offers Use the first three", async () => {
    current!.seated = { ...current!.seated, program_ids: [3, 1], custom_programs: true };
    render(<HudPage />);
    const picked = chips().filter((b) => b.getAttribute("aria-pressed") === "true");
    expect(picked.map((b) => b.textContent)).toEqual(["2Post-meal", "1Focus"]);
    expect(screen.getByText(/show up to 3 picks, in the order of their numbers\. Programs you delete drop off the HUD\./)).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Use the first three" })));
    expect(seatedSent()).toEqual([
      { type: "seated_set_config", enabled: current!.seated.enabled, minutes: current!.seated.minutes, program_ids: null },
    ]);
  });

  it("adds a pick at the end, and holds the rest back once three are picked", async () => {
    current!.seated = { ...current!.seated, program_ids: [3, 1], custom_programs: true };
    const { unmount } = render(<HudPage />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Brisk" })));
    expect(seatedSent().slice(-1)[0]).toMatchObject({ program_ids: [3, 1, 5] });
    unmount();

    current!.seated = { ...current!.seated, program_ids: [1, 2, 3], custom_programs: false };
    render(<HudPage />);
    expect(screen.getByRole("button", { name: "Brisk" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "Use the first three" })).toBeNull();
    expect(screen.getByText(/Until you pick some, they show your first three\./)).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Workday/ })));
    expect(seatedSent().slice(-1)[0]).toMatchObject({ program_ids: [1, 3] });
  });

  it("works with the sit-too-long reminder off, which it keeps off", async () => {
    current!.seated = { ...current!.seated, enabled: false };
    render(<HudPage />);
    expect(screen.queryByText(/waits until your treadmill connects/)).toBeNull();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Focus/ })));
    expect(seatedSent()).toEqual([
      { type: "seated_set_config", enabled: false, minutes: current!.seated.minutes, program_ids: [1, 2] },
    ]);
  });

  it("says where programs come from with none saved", () => {
    current!.programs = [];
    current!.seated = { ...current!.seated, program_ids: [] };
    render(<HudPage />);
    expect(screen.queryByRole("list", { name: "Programs on the HUD" })).toBeNull();
    expect(screen.getByText("Programs saved on the Programs page appear on the HUD.")).toBeInTheDocument();
  });

  it("shows a refused pick under the chips", async () => {
    render(<HudPage />);
    vi.mocked(invoke).mockRejectedValueOnce("Treadmill not connected");
    const list = screen.getByRole("list", { name: "Programs on the HUD" });
    await act(async () => fireEvent.click(within(list).getAllByRole("button")[0]));
    const status = screen.getByRole("alert");
    expect(status).toHaveTextContent("Treadmill not connected");
    expect(list.nextElementSibling).toBe(status);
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

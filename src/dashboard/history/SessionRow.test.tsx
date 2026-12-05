import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { EchoProgram } from "../../ipc";
import type { MergedSession } from "../../services/sessionMerge";
import { BACKED_UP, SessionRow } from "./SessionRow";

function walk(extra: Partial<MergedSession> = {}): MergedSession {
  const start = new Date(2026, 10, 19, 9, 0).getTime();
  return {
    id: 1,
    mergedIds: [1],
    start_time: start,
    end_time: start + 1_800_000,
    duration_seconds: 1800,
    distance_meters: 1800,
    raw_distance_meters: 1800,
    calories: 90,
    steps: 0,
    raw_steps: 0,
    estimated_steps: 0,
    avg_speed: 3.6,
    raw_avg_speed: 3.6,
    avg_incline: 0,
    strava_id: null,
    neural_heat: 0,
    neural_ticks: 0,
    last_hardware_time: 0,
    avg_heart_rate: null,
    max_heart_rate: null,
    program_name: null,
    program_runs: [],
    avg_cadence: null,
    climb_m: 0,
    backed_up: false, from_device: null,
    ...extra,
  };
}

function row(
  session: MergedSession,
  {
    live = false,
    onEcho = vi.fn<() => Promise<EchoProgram>>(),
    onOpenProgram = vi.fn<(id: number) => void>(),
  }: {
    live?: boolean;
    onEcho?: () => Promise<EchoProgram>;
    onOpenProgram?: (id: number) => void;
  } = {},
) {
  return render(
    <SessionRow
      session={session}
      expanded
      stravaLinked={false}
      uploadState="idle"
      live={live}
      onToggle={vi.fn()}
      onUpload={vi.fn()}
      onSave={vi.fn()}
      onOpenFolder={vi.fn()}
      onMarkUploaded={vi.fn()}
      onInspect={vi.fn()}
      onDelete={vi.fn()}
      onEcho={onEcho}
      onOpenProgram={onOpenProgram}
    />,
  );
}

describe("SessionRow Strava state", () => {
  it("shows the upload state as its icon, with the word in its tooltip and name", () => {
    render(
      <SessionRow
        session={walk()}
        expanded={false}
        stravaLinked
        uploadState="idle"
        live={false}
        onToggle={vi.fn()}
        onUpload={vi.fn()}
        onSave={vi.fn()}
        onOpenFolder={vi.fn()}
        onMarkUploaded={vi.fn()}
        onInspect={vi.fn()}
        onDelete={vi.fn()}
        onEcho={vi.fn()}
        onOpenProgram={vi.fn()}
      />,
    );
    // The row shows the icon alone; the word leads the tooltip and the accessible name.
    expect(screen.queryByText("Not uploaded")).toBeNull();
    const up = screen.getByRole("button", { name: /^Not uploaded\./ });
    expect(up.title).toBe("Not uploaded. Click to upload to Strava.");
    expect(up.querySelector("svg")).not.toBeNull();
    expect(up.textContent).toBe("");
  });

  it("leaves a walk from another device to that device (#582)", () => {
    const onUpload = vi.fn();
    render(
      <SessionRow
        session={walk({ from_device: "PIXEL-8" })}
        expanded={false}
        stravaLinked
        uploadState="idle"
        live={false}
        onToggle={vi.fn()}
        onUpload={onUpload}
        onSave={vi.fn()}
        onOpenFolder={vi.fn()}
        onMarkUploaded={vi.fn()}
        onInspect={vi.fn()}
        onDelete={vi.fn()}
        onEcho={vi.fn()}
        onOpenProgram={vi.fn()}
      />,
    );
    const up = screen.getByRole("button", { name: "The device that recorded the walk sends it to Strava." });
    expect(up).toBeDisabled();
    fireEvent.click(up);
    expect(onUpload).not.toHaveBeenCalled();
  });
});

describe("SessionRow heart rate", () => {
  it("shows the average and maximum for a walk saved with a sensor", () => {
    row(walk({ avg_heart_rate: 112, max_heart_rate: 131 }));
    expect(screen.getByText("Avg heart rate")).toBeTruthy();
    expect(screen.getByText("112 bpm")).toBeTruthy();
    expect(screen.getByText("Max heart rate")).toBeTruthy();
    expect(screen.getByText("131 bpm")).toBeTruthy();
  });

  it("shows no heart rate for a walk without a sensor", () => {
    const { container } = row(walk());
    expect(container.textContent).not.toMatch(/heart rate|bpm/i);
  });
});

describe("SessionRow ALTITUDE_GAIN", () => {
  it("shows the metres climbed for a walk that went uphill", () => {
    row(walk({ climb_m: 72.6 }));
    expect(screen.getByText("72")).toBeTruthy();
    // On the row's one stat line, in climb's magenta, named in its tooltip.
    expect(screen.getByTitle("ALTITUDE_GAIN: metres climbed")).toHaveTextContent("72m");
    cleanup();
    row(walk({ climb_m: 4.25 }));
    expect(screen.getByText("4.2")).toBeTruthy();
  });

  it("shows no climb for a flat walk", () => {
    const { container } = row(walk());
    expect(container.textContent).not.toMatch(/climbed/);
  });
});

describe("SessionRow cadence", () => {
  it("shows the average cadence for a walk the deck counted", () => {
    row(walk({ avg_cadence: 101 }));
    expect(screen.getByText("Avg cadence")).toBeTruthy();
    expect(screen.getByText("101 spm")).toBeTruthy();
  });

  it("shows no cadence for a walk on a deck that counts nothing", () => {
    const { container } = row(walk());
    expect(container.textContent).not.toMatch(/cadence|spm/i);
  });
});

describe("SessionRow ECHO", () => {
  const saved: EchoProgram = { id: 7, name: "ECHO // 2026-11-19", step_count: 3 };

  it("saves the walk, says where, and opens the new program on request", async () => {
    let finish: (p: EchoProgram) => void = () => {};
    const onEcho = vi.fn(() => new Promise<EchoProgram>((r) => (finish = r)));
    const onOpenProgram = vi.fn();
    row(walk(), { onEcho, onOpenProgram });
    const button = screen.getByRole("button", { name: "ECHO" });
    fireEvent.click(button);
    expect(onEcho).toHaveBeenCalledOnce();
    expect(screen.getByText("Building the ECHO program…")).toBeTruthy();
    expect((button as HTMLButtonElement).disabled).toBe(true);
    await act(async () => finish(saved));
    expect(screen.getByText("Saved ECHO // 2026-11-19 to Programs.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Open in Programs" }));
    expect(onOpenProgram).toHaveBeenCalledWith(7);
  });

  it("shows Rust's message when the walk gives no program", async () => {
    const onEcho = vi.fn(() => Promise.reject("ECHO needs a walk of at least 3 minutes."));
    row(walk(), { onEcho });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "ECHO" })));
    expect(screen.getByRole("alert").textContent).toContain("ECHO needs a walk of at least 3 minutes.");
    expect(screen.queryByRole("button", { name: "Open in Programs" })).toBeNull();
  });

  it("waits while the walk is still recording", () => {
    const onEcho = vi.fn<() => Promise<EchoProgram>>();
    row(walk(), { live: true, onEcho });
    const button = screen.getByRole("button", { name: "ECHO" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    expect(button.title).toBe("ECHO");
  });
});

function actionRow(expanded: boolean, stravaLinked: boolean, onSave = vi.fn()) {
  return (
    <SessionRow
      session={walk()}
      expanded={expanded}
      stravaLinked={stravaLinked}
      uploadState="idle"
      onToggle={vi.fn()}
      onUpload={vi.fn()}
      onSave={onSave}
      onOpenFolder={vi.fn()}
      onMarkUploaded={vi.fn()}
      onInspect={vi.fn()}
      onDelete={vi.fn()}
      onEcho={vi.fn()}
      onOpenProgram={vi.fn()}
    />
  );
}

describe("SessionRow actions", () => {
  it("keeps Upload and Delete as icons and puts the rest in the expanded row", () => {
    const { rerender } = render(actionRow(false, true));
    expect(screen.getByRole("button", { name: /^Not uploaded\./ })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Delete session" })).toBeTruthy();
    for (const name of ["Save for Strava", "Preview TCX", "ECHO"]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
    rerender(actionRow(true, true));
    for (const name of ["Save for Strava", "Preview TCX", "ECHO"]) {
      expect(screen.getByRole("button", { name })).toBeTruthy();
    }
  });

  it("gives every button the same aria-label and title", () => {
    render(actionRow(true, true));
    for (const b of screen.getAllByRole("button")) {
      if (b.hasAttribute("aria-expanded")) continue;
      expect(b.getAttribute("title")).toBe(b.getAttribute("aria-label"));
    }
  });

  it("shows the save result under its own button", async () => {
    const onSave = vi.fn(() => Promise.resolve({ file_name: "walk.tcx" }));
    render(actionRow(true, false, onSave));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Save for Strava" })));
    expect(screen.getByText(/Saved walk\.tcx/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open folder" })).toBeTruthy();
  });
});

describe("SessionRow delete while recording", () => {
  it("is disabled with a title saying why", () => {
    row(walk(), { live: true });
    const del = screen.getByRole("button", { name: /Still recording\. Delete/ }) as HTMLButtonElement;
    expect(del.disabled).toBe(true);
    expect(del.title).toBe(del.getAttribute("aria-label"));
  });
});

describe("SessionRow programs", () => {
  const LONG = "Lunchtime hill climb with long cooldowns";

  it("tags each program the walk ran once, with its name as saved", () => {
    row(walk({ program_name: "Workday + Brisk" }));
    expect(screen.getByTitle("Workday").textContent).toBe("Workday");
    expect(screen.getByTitle("Brisk").textContent).toBe("Brisk");
    expect(screen.getByTitle("Workday").className).toContain("text-neon-yellow");
    expect(screen.getByTitle("Workday").className).not.toContain("uppercase");
  });

  it("shows no tag for a walk with no program", () => {
    const { container } = row(walk());
    expect(container.querySelector(".text-neon-yellow")).toBeNull();
  });

  it("wraps a long name inside its tag, whole, with the name in its tooltip", () => {
    row(walk({ program_name: LONG }));
    const tag = screen.getByTitle(LONG);
    expect(tag.textContent).toBe(LONG);
    expect(tag.className).not.toContain("truncate");
    expect(tag.className).toContain("break-words");
  });
});

describe("SessionRow sweep (STYLE.md)", () => {
  const listed = (extra: Partial<Parameters<typeof SessionRow>[0]> = {}) =>
    render(
      <SessionRow
        session={walk({ climb_m: 30 })}
        expanded={false}
        stravaLinked
        uploadState="idle"
        onToggle={vi.fn()}
        onUpload={vi.fn()}
        onSave={vi.fn()}
        onOpenFolder={vi.fn(() => Promise.resolve())}
        onMarkUploaded={vi.fn(() => Promise.resolve())}
        onInspect={vi.fn()}
        onDelete={vi.fn()}
        onEcho={vi.fn()}
        onOpenProgram={vi.fn()}
        {...extra}
      />,
    );

  it("says Saved once for a walk saved for a manual upload, with OPEN FOLDER and MARK AS ON STRAVA as buttons", () => {
    listed({ saved: true });
    expect(screen.getByRole("button", { name: "Saved for Strava, not uploaded. Click to upload." })).toBeInTheDocument();
    expect(screen.queryByText("Saved")).toBeNull();
    expect(screen.getByText("Upload your TCX file to Strava, then press MARK AS ON STRAVA.")).toBeInTheDocument();
    for (const name of [/Open folder/, /Mark as on Strava/]) {
      expect(screen.getByRole("button", { name }).className).toContain("border-neon-cyan/60");
    }
  });

  it("opens the save folder from the saved line", async () => {
    const onOpenFolder = vi.fn(() => Promise.resolve());
    listed({ saved: true, onOpenFolder });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /Open folder/ })));
    expect(onOpenFolder).toHaveBeenCalledOnce();
  });

  it("names an upload running or failed in the icon's tooltip, and keeps a failure's line under the row", () => {
    listed({ uploadState: "uploading", step: "Waiting for Strava…" });
    expect(screen.getByRole("button", { name: "Uploading. Waiting for Strava…" })).toBeDisabled();
    cleanup();
    listed({ uploadState: "error", error: "Strava is down." });
    const up = screen.getByRole("button", { name: "Upload failed. Strava is down. Click to try again." });
    expect(up.className).toContain("text-red-400");
    expect(screen.getByRole("alert")).toHaveTextContent("Strava is down.");
  });

  it("ticks an uploaded walk in cyan, not green, and draws delete in magenta", () => {
    listed({ session: walk({ strava_id: "42" }) });
    const up = screen.getByRole("button", { name: "Uploaded to Strava." });
    expect(up.className).toContain("text-neon-cyan");
    expect(up.className).not.toContain("emerald");
    expect(screen.getByRole("button", { name: "Delete session" }).className).toContain("text-neon-magenta/80");
  });

  it("keeps the walk's numbers white, with the climb on the same line in magenta", () => {
    listed();
    expect(screen.getByText("1.80")).toHaveClass("text-white");
    expect(screen.getByTitle("ALTITUDE_GAIN: metres climbed").firstElementChild).toHaveClass("text-neon-magenta");
  });
});

describe("SessionRow columns", () => {
  it("puts each part of the header in its column of the list (session-list.css)", () => {
    const { container } = row(walk({ climb_m: 40, program_name: "Workday + Brisk", mergedIds: [1, 2] }));
    const panel = container.querySelector(".session-row")!;
    expect(panel).toHaveClass("has-climb");
    const head = panel.querySelector(":scope > .session-head")!;
    // The chevron beside one block of text lines: ×N in the room kept at the first line's end, the
    // time, the stats as one grid of cells, and the tags.
    expect(head.querySelector(":scope > .sr-chev")).not.toBeNull();
    const main = head.querySelector(":scope > .sr-main")!;
    expect(main.querySelector(":scope > .sr-act-room > .sr-n")).toHaveTextContent("×2");
    expect(main.querySelector(":scope > .sr-time")).not.toBeNull();
    const stats = main.querySelector(":scope > .sr-stats")!;
    for (const part of ["sr-km", "sr-dur", "sr-kcal", "sr-kmh", "sr-climb"]) {
      expect(stats.querySelector(`:scope > .${part}`), part).not.toBeNull();
    }
    expect(main.querySelector(":scope > .sr-tags")).not.toBeNull();
    expect(panel.querySelector(":scope > .sr-act")).not.toBeNull();
  });
});

describe("SessionRow DATA_HAVEN marker", () => {
  function marked(session: MergedSession, haven: boolean) {
    return render(
      <SessionRow
        session={session}
        expanded={false}
        stravaLinked={false}
        uploadState="idle"
        haven={haven}
        onToggle={vi.fn()}
        onUpload={vi.fn()}
        onSave={vi.fn()}
        onOpenFolder={vi.fn()}
        onMarkUploaded={vi.fn()}
        onInspect={vi.fn()}
        onDelete={vi.fn()}
        onEcho={vi.fn()}
        onOpenProgram={vi.fn()}
      />,
    );
  }

  it("marks a backed-up walk while DATA_HAVEN backs up", () => {
    marked(walk({ backed_up: true }), true);
    expect(screen.getByRole("img", { name: BACKED_UP })).toBeTruthy();
    cleanup();
    marked(walk({ backed_up: false }), true);
    expect(screen.queryByRole("img", { name: BACKED_UP })).toBeNull();
    cleanup();
    marked(walk({ backed_up: true }), false);
    expect(screen.queryByRole("img", { name: BACKED_UP })).toBeNull();
  });

  it("is a quiet cyan database, never a cloud beside Strava's upload", () => {
    marked(walk({ backed_up: true }), true);
    const mark = screen.getByRole("img", { name: BACKED_UP });
    expect(mark).toHaveAttribute("title", BACKED_UP);
    expect(mark).toHaveClass("text-neon-cyan/60");
    expect(mark.querySelector("svg.lucide-database-backup")).not.toBeNull();
    expect(mark.querySelector("svg[class*='lucide-cloud']")).toBeNull();
  });

  it("keeps the marker's room in a row DATA_HAVEN hasn't backed up, so the actions line up", () => {
    const { container } = marked(walk({ backed_up: false }), true);
    const panel = container.querySelector(".session-row")!;
    // The room at the first line's end grows by the marker in every row alike (session-list.css).
    expect(panel).toHaveClass("sr-haven");
    const mark = panel.querySelector(":scope > .sr-act > .sr-mark")!;
    expect(mark).toHaveClass("invisible");
    expect(mark).toHaveAttribute("aria-hidden", "true");
    cleanup();
    const off = marked(walk({ backed_up: true }), false).container.querySelector(".session-row")!;
    expect(off).not.toHaveClass("sr-haven");
    expect(off.querySelector(".sr-mark")).toBeNull();
  });

  it("says which device recorded a walk pulled from another device (#554)", () => {
    marked(walk({ from_device: "PIXEL-8" }), true);
    expect(screen.getByText("Recorded on PIXEL-8.")).toBeTruthy();
    cleanup();
    marked(walk({ from_device: "" }), true);
    expect(screen.getByText("Recorded on another device.")).toBeTruthy();
    cleanup();
    marked(walk(), true);
    expect(screen.queryByText(/Recorded on/)).toBeNull();
  });
});

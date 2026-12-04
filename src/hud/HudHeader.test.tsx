import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { FOLD, HudHeader, SCRAMBLE_FRAMES, type HeaderToggle } from "./HudHeader";
import { CHIP_SIZERS } from "./status";
import { ADVANCE, scrambled } from "./titleScramble";

const header = (simulated?: boolean, toggle?: HeaderToggle) =>
  render(
    <HudHeader
      link={{ text: "LINKED", tone: "live" }}
      relink={null}
      onRelink={() => {}}
      logo={{} as Parameters<typeof HudHeader>[0]["logo"]}
      dragging={false}
      simulated={simulated}
      toggle={toggle}
    />,
  );

/** The arrow's two ends: [tail, tip], from its path's first segment. */
const arrowEnds = () => {
  const d = document.querySelector(".hud-fold-arrow")?.getAttribute("d") ?? "";
  const [x1, y1, x2, y2] = (d.match(/^M([\d.]+) ([\d.]+)L([\d.]+) ([\d.]+)/)?.slice(1) ?? []).map(Number);
  return { tail: [x1, y1], tip: [x2, y2] };
};

// The size button is the panel's top-right corner turned down, with an arrow into the corner
// (minify) or out of it (expand); its name, tooltip and press are the bordered button's.
describe("the corner fold", () => {
  it("is one button with the same name, tooltip and press, its drawing hidden from screen readers", () => {
    const onClick = vi.fn();
    header(false, { kind: "minify", title: "Shrink the HUD to a strip (Alt+Insert)", onClick });
    const btn = screen.getByRole("button", { name: "Minify the HUD" });
    expect(btn).toHaveAttribute("title", "Shrink the HUD to a strip (Alt+Insert)");
    expect(btn).toHaveClass("hud-btn", "hud-btn-minify");
    fireEvent.click(btn);
    expect(onClick).toHaveBeenCalledTimes(1);
    const svg = btn.querySelector("svg.hud-fold");
    expect(svg).toHaveAttribute("aria-hidden", "true");
    expect(svg).toHaveAttribute("viewBox", `0 0 ${FOLD} ${FOLD}`);
    expect(btn.querySelector(".hud-fold-face")).toHaveAttribute("points", `0,0 ${FOLD},${FOLD} 0,${FOLD}`);
    expect(btn.querySelector(".hud-fold-ring")).toBeInTheDocument();
  });

  it("points the arrow up and right, into the corner, on the whole panel", () => {
    header(false, { kind: "minify", title: "t", onClick: () => {} });
    const { tail, tip } = arrowEnds();
    expect(tip[0]).toBeGreaterThan(tail[0]);
    expect(tip[1]).toBeLessThan(tail[1]);
  });

  it("points the arrow down and left, out of the corner, on the strips", () => {
    header(false, { kind: "expand", title: "Show the whole HUD (Alt+Insert)", onClick: () => {} });
    expect(screen.getByRole("button", { name: "Show the whole HUD" })).toHaveAttribute("title", "Show the whole HUD (Alt+Insert)");
    const { tail, tip } = arrowEnds();
    expect(tip[0]).toBeLessThan(tail[0]);
    expect(tip[1]).toBeGreaterThan(tail[1]);
  });

  it("keeps the arrow inside the fold", () => {
    for (const kind of ["minify", "expand"] as const) {
      const { unmount } = header(false, { kind, title: "t", onClick: () => {} });
      const nums = (document.querySelector(".hud-fold-arrow")?.getAttribute("d") ?? "").match(/[\d.]+/g)!.map(Number);
      for (let i = 0; i < nums.length; i += 2) {
        const [x, y] = [nums[i], nums[i + 1]];
        // Inside the triangle 0,0 FOLD,FOLD 0,FOLD: right of its left leg, above its foot, below the cut.
        expect(x).toBeGreaterThan(0);
        expect(y).toBeLessThan(FOLD);
        expect(y).toBeGreaterThan(x);
      }
      unmount();
    }
  });

  it("stays in place but off while disabled", () => {
    header(false, { kind: "minify", title: "The whole HUD stays up for 30 s while your program waits for GO.", onClick: () => {}, disabled: true });
    expect(screen.getByRole("button", { name: "Minify the HUD" })).toBeDisabled();
  });
});

describe("HudHeader", () => {
  it("tags the dev builds' simulated treadmill", () => {
    header(true);
    expect(screen.getByText("SIM")).toBeInTheDocument();
  });

  it("shows no tag for a real treadmill", () => {
    header(false);
    expect(screen.queryByText("SIM")).not.toBeInTheDocument();
  });
});

// The header wrapped by the status word, moving every control under it (#420).
describe("the link chip's cell", () => {
  it("lays the widest words unseen beside the shown one, hidden from screen readers", () => {
    header();
    // The widest words make the status's room, unseen and hidden from screen readers; the word shown lies over it.
    const room = document.querySelector(".hud-status-room");
    expect(room).toHaveAttribute("aria-hidden", "true");
    const sizers = Array.from(room?.querySelectorAll(".hud-status-sizer") ?? []);
    expect(sizers.map((s) => s.textContent)).toEqual(CHIP_SIZERS.map((w) => w.text));
    expect(document.querySelector(".hud-status-shown .hud-status-slot > .hud-status")).toHaveTextContent("LINKED");
  });

  it("sizes for the longest deck word and the longest link words", () => {
    const words = CHIP_SIZERS.map((w) => w.text);
    for (const w of ["SPIN-DOWN", "NO_CARRIER", "RELINK 120S", "LINKING 3/3", "STATE ?255"]) expect(words).toContain(w);
  });
});

describe("LINK UP scramble", () => {
  it("never draws a glyph wider than the letter it covers, and keeps the space", () => {
    const title = "NEON STRIDER";
    for (let run = 0; run < 200; run++) {
      for (let frame = 1; frame < SCRAMBLE_FRAMES; frame++) {
        const noise = Array.from(scrambled(frame, run));
        expect(noise).toHaveLength(title.length);
        expect(noise[4]).toBe(" ");
        noise.forEach((g, i) => {
          if (title[i] !== " ") expect(ADVANCE[g]).toBeLessThanOrEqual(ADVANCE[title[i]]);
        });
      }
    }
  });
});

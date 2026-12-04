import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FOLD } from "./HudHeader";

// The HUD's own sheet, then the shared one it imports (Swap's cells, #454).
const hudCss = readFileSync(join(process.cwd(), "src/hud/hud.css"), "utf8");
const css = [hudCss, ...["src/components/swap.css", "src/components/lineup.css"].map((f) => readFileSync(join(process.cwd(), f), "utf8"))].join("\n");
/** The body of the first rule whose selector list names `selector`, alone or beside others (`.a, .b`). */
const rule = (selector: string) => {
  const bare = css.replace(/\/\*[\s\S]*?\*\//g, "");
  for (const chunk of bare.split("}")) {
    const [head, body] = chunk.split("{");
    if (body !== undefined && head.split(",").some((s) => s.trim() === selector)) return body;
  }
  return "";
};

// Layout is structural (lineup.css): no width query whose number comes from today's labels.
describe("HUD layout is structural", () => {
  it("switches no layout at a measured width", () => {
    expect(hudCss).not.toMatch(/@container/);
    expect(hudCss).not.toMatch(/@media[^{]*width/);
  });

  it("sizes text boxes in rem, keeping px only where a comment names the drawn or window-fixed size", () => {
    // Every px in a box size, gap, padding or font size sits under a stylelint-disable line with its reason.
    const lines = hudCss.split("\n");
    lines.forEach((line, i) => {
      const decl = line.match(/^\s*(font-size|padding[\w-]*|gap|row-gap|column-gap|min-width|min-height|max-width|max-height)\s*:[^;]*\d+px/);
      if (!decl) return;
      expect(lines[i - 1], line).toMatch(/stylelint-disable-next-line declaration-property-unit-disallowed-list -- \S/);
    });
  });
});

// At a larger Windows text size the HUD content is wider than at 100 %, so nothing may be
// pinned to one line when a card's width is fixed.
describe("HUD CSS at larger text sizes", () => {
  it("lets the blink step name wrap instead of clipping", () => {
    const cue = rule(".hud-eyebreak-cue");
    expect(cue).not.toBe("");
    expect(cue).not.toMatch(/white-space:\s*nowrap/);
    expect(cue).toMatch(/overflow-wrap:\s*anywhere/);
  });

  it("lays a card's actions as a wrap row across the card, never at the right at their own width", () => {
    expect(rule(".hud-card-actions")).not.toMatch(/justify-content|flex-end/);
    expect(css).not.toMatch(/\.hud-card-actions[^{]*\{[^}]*white-space:\s*nowrap/);
    expect(rule(".hud-card-actions.hud-card-transport")).toMatch(/--wrap-gap:\s*0\.75rem/);
  });
});

// Windows' text size reaches the HUD as a page zoom (WebView2 measured at 150 % display scale and
// 121 % text size: devicePixelRatio 1.815, the 340 px window laid out 281 CSS px wide), so every
// readout has to fit a narrower column without cutting digits.
describe("HUD distance readouts at larger text sizes", () => {
  it("sizes every stat value from its own cell's value line, a spanning cell as a cell beside another", () => {
    // The value's line is the size reference; the cell itself is a lineup item, which a container can't be.
    expect(css).toMatch(/\.hud-stat-line \{ display: flex; container-type: inline-size; \}/);
    expect(rule(".hud-stat")).not.toMatch(/container-type/);
    const value = rule(".hud-stat .hud-value");
    // A unit that doesn't fit beside its number wraps under it, on the lineup's value line.
    expect(value).toMatch(/flex-wrap:\s*wrap/);
    expect(value).toMatch(/font-size:\s*clamp\(0\.6875rem, max\(17cqi, min\(18cqi, 0\.9375rem\)\), 1\.375rem\)/);
    expect(rule(".hud-stat:last-child:nth-child(odd) > .hud-stat-line")).toMatch(/max-width:/);
  });

  it("stacks the stat cells when two columns would be too narrow", () => {
    expect(rule(".hud-stats")).toMatch(/grid-template-columns:\s*repeat\(auto-fit/);
  });

  it("wraps the running strip's stats, program line and buttons instead of overlapping them", () => {
    const stats = rule(".hud-run-stats");
    expect(stats).toMatch(/flex-wrap:\s*wrap/);
    expect(stats).not.toMatch(/minmax\(0/);
    expect(rule(".hud-run-program")).toMatch(/flex-wrap:\s*wrap/);
    expect(rule(".hud-run-program")).not.toMatch(/height|overflow/);
  });

  it("puts HOLD / GO on its own row, then NEXT and PASS as a pair beside END", () => {
    expect(rule(".hud-auto-actions > .hud-hold-group")).toMatch(/flex-basis:\s*100%/);
  });

  // A stepper's label is VEL TARGET or TILT TARGET at every size, with no unit to drop or hide.
  it("keeps no unit rules for a stepper's label", () => {
    expect(css).not.toMatch(/\.hud-stepper > \.hud-label > \.hud-unit/);
    expect(css).not.toMatch(/\.hud-stepper > \.hud-label\s*\{[^}]*white-space:\s*nowrap/);
  });

  it("folds the status row away while it has nothing to say, and keeps the tallest line's room in a reserved cell", () => {
    expect(css).toMatch(/\.hud-status-row\.folds:has\(> \.hud-status-line:empty\)\s*\{\s*display:\s*none/);
    expect(rule(".hud-status-row")).not.toMatch(/(^|[\s;])height:/);
    expect(rule(".hud-status-reserve")).toMatch(/display:\s*grid/);
    expect(css).not.toMatch(/padding-top:\s*29px/);
  });

  it("lets a stepper shrink to a column narrower than it, as at 225 % text size", () => {
    const button = rule(".hud-btn-step");
    expect(button).toMatch(/flex:\s*0 1 2rem/);
    expect(button).toMatch(/min-width:\s*1\.5rem/);
    expect(button).not.toMatch(/(^|[\s;])width:/);
    expect(rule(".hud-stepper-value")).toMatch(/clamp\(0\.6875rem,\s*16cqi,\s*0\.9375rem\)/);
  });

  it("wraps the neural flow label instead of hiding its percentage", () => {
    const label = rule(".hud-neural .hud-label");
    expect(label).not.toBe("");
    expect(label).not.toMatch(/ellipsis|nowrap/);
    expect(rule(".hud-neural")).toMatch(/flex-wrap:\s*wrap/);
  });

  it("wraps the STRIDE_FIT line the same way", () => {
    expect(rule(".hud-stride .hud-label")).not.toMatch(/ellipsis|nowrap/);
    expect(rule(".hud-stride .hud-label")).toMatch(/overflow-wrap:\s*anywhere/);
    expect(rule(".hud-stride")).toMatch(/flex-wrap:\s*wrap/);
  });

  it("never sizes text under 11px, including the smallest a fluid size can reach", () => {
    const sizes = [...css.matchAll(/font-size:\s*([^;]+);/g)].map((m) => m[1].trim());
    expect(sizes.length).toBeGreaterThan(0);
    for (const size of sizes) {
      const smallest = size.startsWith("clamp(") ? size.slice(6).split(",")[0].trim() : size;
      const m = smallest.match(/^(\d+(?:\.\d+)?)(px|rem)$/);
      expect(m, size).not.toBeNull();
      // rem is 16 px at 100 % text size; a larger text size zooms both alike.
      expect(Number(m![1]) * (m![2] === "rem" ? 16 : 1), size).toBeGreaterThanOrEqual(11);
    }
  });
});

// The belt's buttons sit in the same column as the VEL and TILT steppers and never push past it.
describe("HUD controls share one right edge", () => {
  it("lays the main button, DUMP and QUIET as a wrap row, the main button taking the spare width", () => {
    expect(rule(".hud-transport-main")).toMatch(/--grow:\s*9999/);
    expect(rule(".hud-transport")).toMatch(/--wrap-gap:\s*0\.75rem/);
  });

  it("gives DUMP no set width: the wrap row sizes it from its words", () => {
    expect(rule(".hud-btn-stop")).toBe("");
  });
});

// The header's right-hand group (SIM tag, link status, minify) was wider than its own box (the minify
// button's negative margin stuck out 6 px) and, with the SIM tag at 340 px and 175 % text size, wider
// than the header (#231).
describe("HUD header at 340 px", () => {
  it("puts the LED in a column of its own and the logo and status in a text column that wraps", () => {
    expect(rule(".hud-header-row")).toMatch(/display:\s*flex/);
    expect(rule(".hud-led-line")).toMatch(/height:\s*1lh/);
    const main = rule(".hud-header-main");
    expect(main).toMatch(/flex-wrap:\s*wrap/);
    expect(main).toMatch(/justify-content:\s*space-between/);
    // The status shown lies over its room: at the room's right on the logo's line, at its left once wrapped.
    expect(rule(".hud-status-room")).toMatch(/visibility:\s*hidden/);
    const shown = rule(".hud-status-shown");
    expect(shown).toMatch(/position-anchor:\s*--hud-status-room/);
    expect(shown).toMatch(/justify-self:\s*safe end/);
    const word = rule(".hud-status-slot > .hud-status");
    expect(word).toMatch(/white-space:\s*nowrap/);
    expect(word).not.toMatch(/anywhere|break-all|break-word/);
  });

  it("keeps negative margins off the children, so they stay inside the header's box", () => {
    expect(rule(".hud-relink")).not.toMatch(/margin/);
    expect(rule(".hud-btn.hud-btn-minify")).toMatch(/margin:\s*0;/);
  });
});

// The size button is the panel's top-right corner turned down (a bordered square before).
describe("HUD size button as the corner fold", () => {
  it("cuts the top-right corner to the fold's size, the bottom-left to the panel's", () => {
    // The cut and the fold drawn in it are one size.
    expect(FOLD).toBe(22);
    expect(css).toMatch(new RegExp(`--hud-cut-tr:\\s*${FOLD}px;`));
    expect(css).toMatch(/--hud-cut:\s*12px;/);
    const clip = rule(".hud-panel").match(/clip-path:\s*polygon\(([^;]*)\);/)?.[1] ?? "";
    expect(clip).toMatch(/calc\(100% - var\(--hud-cut-tr\)\) 0,\s*100% var\(--hud-cut-tr\),/);
    expect(clip).toMatch(/var\(--hud-cut\) 100%,\s*0 calc\(100% - var\(--hud-cut\)\)/);
  });

  it("lays the hit box over the header's right end, from the panel's outer corner", () => {
    expect(rule(".hud-header")).toMatch(/position:\s*relative/);
    const btn = rule(".hud-btn.hud-btn-minify");
    expect(btn).toMatch(/position:\s*absolute/);
    expect(btn).toMatch(/top:\s*-1px/);
    expect(btn).toMatch(/right:\s*-1px/);
    expect(btn).toMatch(/width:\s*var\(--hud-fold-hit\)/);
    // An absolute <button> sizes to its content in Chrome, so its height is set, not top + bottom.
    expect(btn).toMatch(/height:\s*calc\(100% \+ 1px\)/);
    expect(btn).not.toMatch(/bottom:/);
    expect(btn).toMatch(/border:\s*none/);
    // The hit box narrows with the header, continuously, from 40px to 30px.
    expect(rule(".hud-header")).toMatch(/--hud-fold-hit:\s*clamp\(30px,[^;]*40px\)/);
  });

  it("marks focus with a ring inside the fold, never an outline the clip would cut", () => {
    expect(rule(".hud-btn.hud-btn-minify:focus-visible")).toMatch(/outline:\s*none/);
    expect(rule(".hud-btn-minify:focus-visible .hud-fold-ring")).toMatch(/stroke:\s*var\(--hud-ink\)/);
    expect(rule(".hud-btn-minify:focus-visible .hud-fold-arrow")).toBe("");
  });

  it("dims the fold while it is off but keeps the panel's line on the cut", () => {
    expect(css).toMatch(/\.hud-btn-minify:disabled :is\(\.hud-fold-face, \.hud-fold-arrow\) \{ opacity: 0\.3; \}/);
    expect(rule(".hud-btn-minify:disabled .hud-fold-edge")).toMatch(/stroke:\s*var\(--hud-line\)/);
  });
});

// While the belt rests only the live stats dim: errors, notes, the link state and GO stay readable.
describe("HUD at rest", () => {
  it("dims only the stats, and not while a note shows", () => {
    expect(rule(".hud-panel.is-resting")).toBe("");
    expect(rule(".hud-panel.is-resting:not(:has(.hud-note)) .hud-stats")).toMatch(/opacity:\s*0\.8/);
    expect(rule(".hud-panel.is-resting:not(:has(.hud-note)) .hud-strip-total")).toMatch(/opacity:\s*0\.8/);
  });

  it("keeps GO's plain-words line dark on its yellow fill", () => {
    expect(rule(".hud-btn.hud-btn-go .hud-btn-sub")).toMatch(/color:\s*color-mix\(in srgb, #05080c 75%/);
  });

  // The size button's 24px square after the clip is a drawn shape; check it in scripts/layout-diff.py's HUD sheets.
  it("gives the header's relink button a 24px target", () => {
    expect(rule(".hud-relink")).toMatch(/min-height:\s*1\.5rem/);
  });
});

// The header wrapped by the status word at 175 % and up, moving every control under it (#420).
describe("HUD header keeps one height whatever the chip reads", () => {
  it("gives the logo one letter spacing in every state, closing up only with the header's width", () => {
    expect(rule(".hud-title")).toMatch(/letter-spacing:\s*clamp\(0\.04em,[^;]*cqi[^;]*0\.2em\)/);
    expect(css).not.toMatch(/tone-(down|warn)\)[^{]*\.hud-title\s*\{/);
  });

  it("lays the chip's widest words unseen in one cell, one line high", () => {
    expect(rule(".hud-status-slot")).toMatch(/display:\s*grid/);
    expect(rule(".hud-status-slot")).toMatch(/grid-template-rows:\s*1lh/);
    expect(rule(".hud-status-slot > .hud-status")).toMatch(/grid-area:\s*1 \/ 1/);
    const sizer = rule(".hud-status-slot > .hud-status-sizer");
    expect(sizer).toMatch(/visibility:\s*hidden/);
    expect(sizer).toMatch(/box-sizing:\s*border-box/);
    // Each sizer at the spacing its words take when shown.
    expect(rule(".hud-header .hud-status-slot > .hud-status-sizer.is-deck")).toMatch(/letter-spacing:\s*clamp\(0em, var\(--status-spacing\), 0\.18em\)/);
    expect(rule(".hud-header .hud-status-slot > .hud-status-sizer.is-link")).toMatch(/letter-spacing:\s*clamp\(0em, var\(--status-spacing\), 0\.04em\)/);
  });

  it("keeps the LED centred on the logo's first line", () => {
    expect(rule(".hud-led-line")).toMatch(/align-items:\s*center/);
    expect(rule(".hud-led-line")).toMatch(/flex-shrink:\s*0/);
  });
});

// The strip's stat slot pushed ENGAGE onto its own line where TODAY didn't (#436), and its
// note covered the logo row (#435).
describe("HUD strip keeps ENGAGE and the logo row in place", () => {
  it("sizes the stat slot from the row, never from what it shows", () => {
    // A side row (lineup.css): the slot's minimum is a design one, so ENGAGE wraps at one width.
    expect(rule(".hud-strip-row.side-row")).toMatch(/--side-text-min:\s*4rem/);
    // Every shape the slot shows lies in one cell, so the slot is one height in every state.
    expect(rule(".hud-strip-held")).toMatch(/display:\s*grid/);
    expect(rule(".hud-strip-cell")).toMatch(/display:\s*grid/);
  });

  it("lets the slot's value wrap in sight, with no hidden line", () => {
    const value = rule(".hud-strip-cell .hud-value");
    expect(value).toMatch(/flex-wrap:\s*wrap/);
    expect(value).not.toMatch(/height|overflow/);
    expect(rule(".hud-strip-cell .hud-value .hud-stasis-clock")).toMatch(/display:\s*contents/);
  });

  it("keeps the note inside the strip: from the header's edge to the row's foot", () => {
    const pop = rule(".hud-strip-cell > .hud-note-pop");
    expect(pop).toMatch(/top:\s*calc\(-1 \* var\(--strip-pad-top\)\)/);
    expect(pop).toMatch(/bottom:\s*calc\(-1 \* var\(--strip-pad-bottom\)\)/);
    expect(pop).toMatch(/overflow:\s*hidden/);
    expect(pop).not.toMatch(/min-height/);
    expect(rule(".hud-strip-cell > .hud-note-pop > .hud-note-text")).toMatch(/-webkit-line-clamp:\s*var\(--note-lines/);
  });
});

// A note, a quiet line or the link going down never moves a control (#387).
describe("HUD controls stay put", () => {
  it("draws the panel's note over the readings, out of the layout, letting clicks through", () => {
    const pop = rule(".hud-note.hud-note-pop");
    expect(pop).toMatch(/position:\s*absolute/);
    expect(pop).toMatch(/bottom:\s*0/);
    expect(pop).toMatch(/pointer-events:\s*none/);
  });

  it("shows only the status row's first line, its unseen lines in the same cell", () => {
    expect(rule(".hud-status-line > :not(:first-child)")).toMatch(/display:\s*none/);
    expect(rule(".hud-status-row > *")).toMatch(/grid-area:\s*1 \/ 1/);
  });

  it("sizes QUIET for both of its lines, so turning it on moves nothing", () => {
    expect(css).toMatch(/@import "\.\.\/components\/swap\.css"/);
    expect(rule(".swap > *")).toMatch(/grid-area:\s*1 \/ 1/);
    expect(rule(".swap > :not(.is-shown)")).toMatch(/visibility:\s*hidden/);
  });

  it("keeps the header one line while the link word is long", () => {
    expect(css).toMatch(/\.hud-header:has\(\.hud-led\.tone-down, \.hud-led\.tone-warn, \.hud-led\.tone-busy\) \.hud-status \{ letter-spacing: clamp\(0em, var\(--status-spacing\), 0\.04em\); \}/);
  });

  it("dims the readings while no treadmill is linked", () => {
    expect(rule(".hud-panel.is-offline .hud-stats")).toMatch(/opacity:\s*0\.45/);
  });
});

// RUN PROGRAM at a large text size: the 340 px window lays out narrower, and a grid track that
// can't shrink below its button's text pushed the right column past the module (232 vs 218 px at 135 %).
describe("HUD program picker at larger text sizes", () => {
  // One row per program: a long name wraps to two lines at most (the tooltip has it whole), the speed never wraps.
  it("keeps each program to one row that never runs past the module", () => {
    expect(rule(".hud-programs")).toMatch(/flex-direction:\s*column/);
    expect(rule(".hud-programs .hud-btn-program")).toMatch(/min-width:\s*0/);
    expect(rule(".hud-programs .hud-btn-program-name")).toMatch(/-webkit-line-clamp:\s*2/);
    expect(rule(".hud-programs .hud-btn-program-name")).toMatch(/min-width:\s*0/);
    expect(rule(".hud-programs .hud-btn-program .hud-btn-sub")).toMatch(/white-space:\s*nowrap/);
  });

  // At 225 % a name beside its speed kept three letters; the speed drops under it instead, at its start.
  it("drops the speed under the name where both don't fit on one line", () => {
    expect(rule(".hud-programs .hud-btn-program")).toMatch(/flex-wrap:\s*wrap/);
    expect(rule(".hud-programs .hud-btn-program")).toMatch(/justify-content:\s*space-between/);
    expect(rule(".hud-programs .hud-btn-program .hud-btn-sub")).not.toMatch(/margin-left/);
  });

  // Mixed fonts on one row share a baseline, so the name and its speed sit level.
  it("sets the name and its speed on one baseline", () => {
    expect(rule(".hud-programs .hud-btn-program")).toMatch(/align-items:\s*baseline/);
  });
});

// At 225 % text size the strip's row is about 93px wide (#443).
describe("HUD strips fit the narrowest row", () => {
  it("gives ENGAGE the row's width once it no longer fits beside the slot", () => {
    expect(rule(".hud-strip-engage > .hud-btn-main")).toMatch(/flex:\s*1 1 auto/);
    expect(css).not.toMatch(/min-width:\s*min\(104px/);
  });

  it("lays the running strip's ENGAGE and DUMP as a wrap row, 12px apart", () => {
    expect(rule(".hud-run-strip .hud-strip-row")).toMatch(/--wrap-gap:\s*0\.75rem/);
  });

  it("puts the program line's label on its parts' line height", () => {
    expect(rule(".hud-run-program")).toMatch(/gap:\s*0 0\.5rem/);
    expect(rule(".hud-run-program .hud-label")).toMatch(/line-height:\s*1\.0125rem/);
  });
});

// Siblings share their row's lines (lineup.css, #522): names on one line, plain lines on the next.
describe("HUD lineup", () => {
  it("lays each sibling over the row's lines with subgrid, on their baselines", () => {
    const item = rule(".lineup > .lineup-item");
    expect(item).toMatch(/grid-template-rows:\s*subgrid/);
    expect(item).toMatch(/grid-row:\s*span var\(--lines, 2\)/);
    expect(item).toMatch(/align-items:\s*baseline/);
    expect(rule(".lineup")).toMatch(/display:\s*grid/);
  });

  it("centres a stacked button's lines in it, and never holds them with a min-height", () => {
    const stack = rule(".hud-btn.hud-btn-stack");
    expect(stack).not.toMatch(/min-height/);
    expect(stack).toMatch(/align-content:\s*center/);
    expect(css).not.toMatch(/\.hud-eyebreak-actions[^{]*\{[^}]*min-height/);
  });

  it("keeps a lineup item free of containment, which would cut it off the row's lines", () => {
    expect(rule(".hud-stat"), ".hud-stat").not.toMatch(/container-type/);
    expect(rule(".hud-stepper-row")).toMatch(/container-type:\s*inline-size/);
  });
});

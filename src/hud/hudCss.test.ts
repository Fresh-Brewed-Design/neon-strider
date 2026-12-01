import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FOLD } from "./HudHeader";

// The HUD's own sheet, then the shared one it imports (Swap's cells, #454).
const css = ["src/hud/hud.css", "src/components/swap.css", "src/components/lineup.css"].map((f) => readFileSync(join(process.cwd(), f), "utf8")).join("\n");
/** The body of the first rule whose selector list names `selector`, alone or beside others (`.a, .b`). */
const rule = (selector: string) => {
  const bare = css.replace(/\/\*[\s\S]*?\*\//g, "");
  for (const chunk of bare.split("}")) {
    const [head, body] = chunk.split("{");
    if (body !== undefined && head.split(",").some((s) => s.trim() === selector)) return body;
  }
  return "";
};

// At a larger Windows text size the HUD content is wider than at 100 %, so nothing may be
// pinned to one line when a card's width is fixed.
describe("HUD CSS at larger text sizes", () => {
  it("lets the blink step name wrap instead of clipping", () => {
    const cue = rule(".hud-eyebreak-cue");
    expect(cue).not.toBe("");
    expect(cue).not.toMatch(/white-space:\s*nowrap/);
    expect(cue).toMatch(/overflow-wrap:\s*anywhere/);
  });

  it("keeps card button names on one line and wraps the row", () => {
    expect(rule(".hud-card-actions")).toMatch(/flex-wrap:\s*wrap/);
    expect(rule(".hud-card-actions")).toMatch(/justify-content:\s*flex-end/);
    expect(css).toMatch(/\.hud-card-actions \.hud-btn-sm\s*\{\s*white-space:\s*nowrap/);
  });
});

// Windows' text size reaches the HUD as a page zoom (WebView2 measured at 150 % display scale and
// 121 % text size: devicePixelRatio 1.815, the 340 px window laid out 281 CSS px wide), so every
// readout has to fit a narrower column without cutting digits.
describe("HUD distance readouts at larger text sizes", () => {
  it("sizes stat values to their own cell, so a long value can't push its neighbour off the panel", () => {
    // The value's line is the size reference; the cell itself is a lineup item, which a container can't be.
    expect(rule(".hud-stat-line")).toMatch(/container-type:\s*inline-size/);
    expect(rule(".hud-stat")).not.toMatch(/container-type/);
    const value = rule(".hud-stat .hud-value");
    // Value and unit share one line at every text size: a narrow cell shrinks the number instead.
    expect(value).toMatch(/flex-wrap:\s*nowrap/);
    expect(css).not.toMatch(/\.hud-stat \.hud-value \{[^}]*flex-wrap:\s*wrap/);
    expect(css).toMatch(/@container \(max-width: 89\.98px\) \{\s*\.hud-stat \.hud-value \{ gap: 3px; font-size: clamp\(11px, [\d.]+cqi, 15px\); \}/);
    expect(value).toMatch(/font-size:\s*clamp\(\s*\d+px\s*,\s*[\d.]+cqi\s*,\s*22px\s*\)/);
  });

  it("stacks the stat cells when two columns would be too narrow", () => {
    expect(rule(".hud-stats")).toMatch(/grid-template-columns:\s*repeat\(auto-fit/);
  });

  it("wraps the running strip's stats, program line and buttons instead of overlapping them", () => {
    const stats = rule(".hud-run-stats");
    expect(stats).toMatch(/flex-wrap:\s*wrap/);
    expect(stats).not.toMatch(/minmax\(0/);
    expect(rule(".hud-run-program")).toMatch(/flex-wrap:\s*wrap/);
    expect(css).not.toMatch(/\.hud-run-strip \.hud-strip-row\s*\{[^}]*nowrap/);
    expect(css).not.toMatch(/\.hud-run-strip \.hud-btn-main\s*\{[^}]*min-width:\s*0/);
  });

  it("wraps the program buttons and steppers rather than pushing them past the panel", () => {
    // One a row by default, two then three as the program block widens.
    expect(rule(".hud-auto-actions")).toMatch(/grid-template-columns:\s*minmax\(0, 1fr\)/);
    expect(css).toMatch(/@container \(min-width: 111px\) \{\s*\.hud-auto-actions \{ grid-template-columns: repeat\(2, minmax\(min-content, 1fr\)\); \}/);
    expect(css).toMatch(/@container \(min-width: 174px\) \{\s*\.hud-auto-actions \{ grid-template-columns: repeat\(3, minmax\(min-content, 1fr\)\); \}/);
    expect(rule(".hud-steppers")).toMatch(/repeat\(auto-fit/);
  });

  it("wraps a program button's line inside it, as END does at 225 % text size", () => {
    expect(rule(".hud-auto-actions .hud-btn-sub")).toMatch(/white-space:\s*normal/);
  });

  // A stepper's label is VEL TARGET or TILT TARGET at every size, with no unit to drop or hide.
  it("keeps no unit rules for a stepper's label", () => {
    expect(css).not.toMatch(/\.hud-stepper > \.hud-label > \.hud-unit/);
    expect(css).not.toMatch(/\.hud-stepper > \.hud-label\s*\{[^}]*white-space:\s*nowrap/);
  });

  it("folds the status row away while it has nothing to say, and keeps its room in a reserved program cell", () => {
    expect(css).toMatch(/\.hud-status-row\.folds:has\(> \.hud-status-line:empty\)\s*\{\s*display:\s*none/);
    expect(css).toMatch(/\.hud-program-stack\.is-reserved > \.hud-reserve\s*\{\s*padding-top:\s*29px/);
  });

  it("lets the steppers shrink to a column narrower than one of them, as at 225 % text size", () => {
    expect(rule(".hud-steppers")).toMatch(/minmax\(min\(100px,\s*100%\),\s*1fr\)/);
    expect(rule(".hud-stepper")).toMatch(/min-width:\s*0/);
    const button = rule(".hud-btn-step");
    expect(button).toMatch(/flex:\s*0 1 32px/);
    expect(button).toMatch(/min-width:\s*24px/);
    expect(button).not.toMatch(/(^|[\s;])width:/);
    expect(rule(".hud-stepper-value")).toMatch(/clamp\(11px,\s*16cqi,\s*15px\)/);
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
      expect(smallest, size).toMatch(/^\d+(\.\d+)?px$/);
      expect(parseFloat(smallest), size).toBeGreaterThanOrEqual(11);
    }
  });
});

// The STASIS and DUMP buttons sit in the same column as the VEL and TILT steppers. At a larger text
// size STASIS can't shrink below its label, so a fixed-width DUMP beside it pushed the row about
// 6 CSS px past the steppers' right edge.
describe("HUD controls share one right edge", () => {
  it("wraps DUMP under STASIS when the two don't fit side by side", () => {
    // One a row by default; DUMP and QUIET side by side from 161px; STASIS beside DUMP from 205px;
    // all three from 262px. STASIS takes the spare width, never less than its longest line, so DUMP
    // and QUIET sit at one x in every state.
    expect(rule(".hud-transport")).toMatch(/grid-template-columns:\s*minmax\(0, 1fr\)/);
    expect(css).toMatch(/@container hud-controls \(min-width: 205px\) \{\s*\.hud-transport \{ grid-template-columns: minmax\(min-content, 1fr\) auto; \}/);
    expect(css).toMatch(/@container hud-controls \(min-width: 262px\) \{\s*\.hud-transport \{ grid-template-columns: minmax\(min-content, 1fr\) auto auto; \}/);
  });

  it("keeps DUMP 72px or the width of its longest line, whichever is wider", () => {
    const stop = rule(".hud-btn-stop");
    expect(stop).toMatch(/min-width:\s*72px/);
    expect(stop).not.toMatch(/(^|[\s;])width:/);
  });
});

// The header's right-hand group (SIM tag, link status, minify) was wider than its own box (the minify
// button's negative margin stuck out 6 px) and, with the SIM tag at 340 px and 175 % text size, wider
// than the header (#231).
describe("HUD header at 340 px", () => {
  it("keeps the logo and status clear of the size button and lets the status wrap under the logo, never past the header", () => {
    const row = rule(".hud-header-row");
    expect(row).toMatch(/display:\s*flex/);
    expect(row).not.toMatch(/flex-wrap:\s*wrap/);
    const main = rule(".hud-header-main");
    expect(main).toMatch(/flex-wrap:\s*wrap/);
    expect(main).toMatch(/justify-content:\s*space-between/);
    expect(main).toMatch(/min-width:\s*0/);
    const status = rule(".hud-header-status");
    expect(status).toMatch(/min-width:\s*0/);
    expect(status).toMatch(/max-width:\s*100%/);
    // Stacked, the status starts under the logo's letters (the LED's 7px and its 8px gap).
    expect(rule(".hud-header-main.is-stacked > .hud-header-status")).toMatch(/padding-left:\s*15px/);
    expect(rule(".hud-header-main.is-stacked .hud-status-slot")).toMatch(/justify-items:\s*start/);
    const word = rule(".hud-status-slot > .hud-status");
    expect(word).toMatch(/white-space:\s*nowrap/);
    expect(word).not.toMatch(/anywhere|break-all|break-word/);
  });

  it("keeps negative margins off the children, so they stay inside the header's box", () => {
    expect(rule(".hud-relink")).not.toMatch(/margin:[^;]*-\d+px\s+-\d+px/);
    expect(rule(".hud-btn.hud-btn-minify")).toMatch(/margin:\s*0;/);
    expect(rule(".hud-header-row > .hud-btn.hud-btn-minify")).not.toMatch(/margin/);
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
  });

  it("keeps the row's room for the hit box: its width less the border, plus 5px", () => {
    expect(css).toMatch(/--hud-fold-hit:\s*40px;/);
    expect(rule(".hud-header-row")).toMatch(/padding:\s*7px calc\(var\(--hud-fold-hit\) - 1px \+ 5px\) 7px 12px;/);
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

// Under the controls the panel's note grew up over the TILT stepper (#502).
describe("HUD note under the controls", () => {
  it("grows down over the program block", () => {
    expect(rule(".hud-status-row.grows-down > .hud-note-pop")).toMatch(/top:\s*0;\s*bottom:\s*auto/);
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

  // The size button's 24px square after the clip is measured in scripts/hud-layout-check.py.
  it("gives the header's relink button a 24px target", () => {
    expect(rule(".hud-relink")).toMatch(/min-height:\s*24px/);
  });
});

// NO_CARRIER and RELINK 12S stay on one line up to 225 % text size (#392).
describe("HUD link chip in a narrow header", () => {
  it("closes up its letters and padding, sizers too, under 150px of header", () => {
    expect(css).toMatch(/\.hud-header\s*\{\s*container-type:\s*inline-size;\s*\}/);
    const narrow = css.match(/@container \(max-width: 150px\)\s*\{([\s\S]*?)\n\}/)?.[1] ?? "";
    expect(narrow).toMatch(/\.hud-header:has\(\.hud-led\) \.hud-status-slot > \.hud-status\s*\{\s*letter-spacing:\s*0;/);
    expect(narrow).toMatch(/\.hud-header:has\(\.hud-led\) \.hud-status-slot > \.hud-relink\s*\{\s*padding:\s*3px 2px;/);
    const narrower = css.match(/@container \(max-width: 170px\)\s*\{([\s\S]*?)\n\}/)?.[1] ?? "";
    expect(narrower).toMatch(/\.hud-header-row\s*\{\s*--hud-fold-hit:\s*30px;\s*padding-left:\s*8px;\s*padding-right:\s*calc\(var\(--hud-fold-hit\) - 1px \+ 5px\);/);
    // There the status takes a third line that can reach the corner's column: the hit box stops above it.
    expect(narrower).toMatch(/\.hud-header-row > \.hud-btn\.hud-btn-minify\s*\{\s*height:\s*40px;/);
  });
});

// The header wrapped by the status word at 175 % and up, moving every control under it (#420).
describe("HUD header keeps one height whatever the chip reads", () => {
  it("gives the logo one letter spacing in every state", () => {
    expect(rule(".hud-title")).toMatch(/letter-spacing:\s*0\.2em/);
    expect(css).not.toMatch(/tone-(down|warn)\)[^{]*\.hud-title\s*\{/);
  });

  it("lays the chip's word over its widest words, unseen, in one cell", () => {
    expect(rule(".hud-status-slot")).toMatch(/display:\s*grid/);
    expect(rule(".hud-status-slot > .hud-status")).toMatch(/grid-area:\s*1 \/ 1/);
    const sizer = rule(".hud-status-slot > .hud-status-sizer");
    expect(sizer).toMatch(/visibility:\s*hidden/);
    expect(sizer).toMatch(/box-sizing:\s*border-box/);
    // Each sizer at the spacing its words take when shown.
    expect(rule(".hud-header .hud-status-slot > .hud-status-sizer.is-deck")).toMatch(/letter-spacing:\s*0\.18em/);
    expect(rule(".hud-header .hud-status-slot > .hud-status-sizer.is-link")).toMatch(/letter-spacing:\s*0\.04em/);
  });

  it("keeps the LED with the logo, so neither takes a line alone", () => {
    expect(rule(".hud-header-brand")).toMatch(/display:\s*inline-flex/);
    expect(rule(".hud-header-main")).toMatch(/flex-wrap:\s*wrap/);
  });
});

// The strip's stat slot pushed ENGAGE onto its own line where TODAY didn't (#436), and its
// note covered the logo row (#435).
describe("HUD strip keeps ENGAGE and the logo row in place", () => {
  it("sizes the stat slot from the row, never from what it shows", () => {
    const cell = rule(".hud-strip-cell");
    expect(cell).toMatch(/flex:\s*1 1 0;/);
    expect(cell).toMatch(/min-width:\s*60px/);
    expect(rule(".hud-strip-cell > .hud-strip-total")).toMatch(/min-width:\s*0/);
  });

  it("keeps the slot's value one line, its units wrapping out of sight", () => {
    const value = rule(".hud-strip-cell .hud-value");
    expect(value).toMatch(/flex-wrap:\s*wrap/);
    expect(value).toMatch(/height:\s*calc\(15px \* 1\.1\)/);
    expect(value).toMatch(/overflow:\s*hidden/);
    expect(rule(".hud-strip-cell .hud-value .hud-stasis-clock")).toMatch(/display:\s*contents/);
  });

  it("keeps the note inside the strip: from the header's edge to the row's foot", () => {
    const pop = rule(".hud-strip-cell > .hud-note-pop");
    expect(pop).toMatch(/top:\s*-7px/);
    expect(pop).toMatch(/bottom:\s*-6px/);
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

  it("keeps the status row one fixed line and shows only its first line", () => {
    expect(rule(".hud-status-row")).toMatch(/height:\s*30px/);
    expect(rule(".hud-status-line > :not(:first-child)")).toMatch(/display:\s*none/);
  });

  it("sizes QUIET for both of its lines, so turning it on moves nothing", () => {
    expect(css).toMatch(/@import "\.\.\/components\/swap\.css"/);
    expect(rule(".swap > *")).toMatch(/grid-area:\s*1 \/ 1/);
    expect(rule(".swap > :not(.is-shown)")).toMatch(/visibility:\s*hidden/);
  });

  it("keeps the header one line while the link word is long", () => {
    expect(css).toMatch(/\.hud-header:has\(\.hud-led\.tone-down, \.hud-led\.tone-warn, \.hud-led\.tone-busy\) \.hud-status \{ letter-spacing: 0\.04em; \}/);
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

  // At 225 % a name beside its speed kept three letters; the speed now drops under it instead.
  it("drops the speed under the name where both don't fit on one line", () => {
    expect(rule(".hud-programs .hud-btn-program")).toMatch(/flex-wrap:\s*wrap/);
    expect(rule(".hud-programs .hud-btn-program-name")).toMatch(/flex:\s*1 0 auto/);
    expect(rule(".hud-programs .hud-btn-program .hud-btn-sub")).toMatch(/margin-left:\s*auto/);
  });

  // Mixed fonts on one row share a baseline, so the name and its speed sit level.
  it("sets the name and its speed on one baseline", () => {
    expect(rule(".hud-programs .hud-btn-program")).toMatch(/align-items:\s*baseline/);
  });
});

// At 225 % text size the strip's row is about 93px wide (#443).
describe("HUD strips fit the narrowest row", () => {
  it("lets ENGAGE shrink to the strip and wraps its plain line", () => {
    expect(rule(".hud-strip .hud-btn-main")).toMatch(/flex:\s*0 1 auto/);
    expect(rule(".hud-strip .hud-btn-main")).toMatch(/min-width:\s*min\(104px, 100%\)/);
    expect(rule(".hud-strip .hud-btn-sub")).toMatch(/white-space:\s*normal/);
  });

  // At 72px "end walk" wrapped and DUMP stood 54.8px beside HOLD's 44px at 100 %.
  it("sizes the running strip's DUMP to its longest plain line, never past the row", () => {
    expect(rule(".hud-run-strip .hud-btn-stop")).toMatch(/max-width:\s*100%/);
    expect(rule(".hud-btn-stop")).toMatch(/min-width:\s*72px/);
  });

  it("puts the running strip's DUMP under STASIS where the two don't fit side by side", () => {
    expect(rule(".hud-run-strip .hud-strip-row.lineup")).toMatch(/grid-template-columns:\s*minmax\(0, 1fr\)/);
    expect(css).toMatch(/@container hud-run \(min-width: 213px\) \{\s*\.hud-run-strip \.hud-strip-row\.lineup \{ grid-template-columns: minmax\(min-content, 1fr\) auto; \}/);
  });

  it("gives the program line whole lines only", () => {
    expect(rule(".hud-run-program")).toMatch(/gap:\s*0 8px/);
    expect(rule(".hud-run-program .hud-label")).toMatch(/line-height:\s*calc\(1\.35 \* 12px\)/);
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

  it("never centres a stacked button's lines on their own, nor holds them with a min-height", () => {
    const stack = rule(".hud-btn.hud-btn-stack");
    expect(stack).not.toMatch(/min-height/);
    expect(stack).not.toMatch(/justify-content:\s*center/);
    expect(css).not.toMatch(/\.hud-eyebreak-actions[^{]*\{[^}]*min-height/);
  });

  it("keeps a lineup item free of containment, which would cut it off the row's lines", () => {
    for (const sel of [".hud-stat", ".hud-stepper"]) expect(rule(sel), sel).not.toMatch(/container-type/);
    expect(rule(".hud-stepper-row")).toMatch(/container-type:\s*inline-size/);
  });
});

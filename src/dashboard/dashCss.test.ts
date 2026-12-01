import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const css = readFileSync(join(process.cwd(), "src/index.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");

/** The body of the `@container` block whose query starts with `query`, braces matched. */
function containerBlock(query: string): string {
  const start = css.indexOf(`@container ${query}`);
  if (start < 0) return "";
  const open = css.indexOf("{", start);
  let depth = 0;
  for (let i = open; i < css.length; i++) {
    if (css[i] === "{") depth++;
    if (css[i] === "}" && --depth === 0) return css.slice(open + 1, i);
  }
  return "";
}

/** The declarations of `selector` inside a block (or the whole sheet). */
function rule(block: string, selector: string): string {
  const at = block.indexOf(`${selector} {`);
  if (at < 0) return "";
  return block.slice(block.indexOf("{", at) + 1, block.indexOf("}", at));
}

// Windows' text size reaches the dashboard as a page zoom, so the 760 px window lays out
// 760 / scale CSS px wide (338 at 225 %). The layout must follow that width, not the screen's.
describe("dashboard CSS at larger text sizes", () => {
  it("sizes the dashboard against its own root, which the zoom shrinks", () => {
    expect(rule(css, ".dash-root")).toMatch(/container:\s*dash\s*\/\s*size/);
  });

  it("collapses the rail to icons only below 740 px, keeping 100 % (760 px) as it is", () => {
    const compact = containerBlock("dash (max-width: 739px)");
    expect(compact).not.toBe("");
    expect(rule(compact, ".dash-rail")).toMatch(/width:\s*3\.25rem/);
    // The names stay in the accessibility tree (no display: none), only out of sight.
    const label = rule(compact, ".dash-rail-text");
    expect(label).toMatch(/clip-path:\s*inset\(50%\)/);
    expect(label).not.toMatch(/display:\s*none/);
  });

  it("lets the page header scroll away on a short window", () => {
    const short = containerBlock("dash (max-height: 399px)");
    expect(rule(short, ".dash-page")).toMatch(/overflow-y:\s*auto/);
  });

  it("shows the link's state icon only in the icon-only rail, where its label is hidden", () => {
    expect(rule(css, ".dash-rail-state")).toMatch(/display:\s*none/);
    expect(rule(containerBlock("dash (max-width: 739px)"), ".dash-rail-state")).toMatch(/display:\s*block/);
  });

  it("hides a fitHeader page's title from view under 450 px tall, but not from screen readers", () => {
    const short = containerBlock("dash (max-height: 449px)");
    const heading = rule(short, ".dash-page-fit .dash-page-heading");
    expect(heading).toMatch(/clip-path:\s*inset\(50%\)/);
    expect(heading).not.toMatch(/display:\s*none/);
  });

  it("wraps STEP_MAP rows and the editor's step rows when narrow", () => {
    expect(rule(containerBlock("(max-width: 30rem)"), ".step-map-row")).toMatch(/flex-wrap:\s*wrap/);
  });

  it("lays the editor's steps on one grid, and narrow gives each field its name and input lines", () => {
    const narrow = containerBlock("(max-width: 28rem)");
    // Six even columns, so the three fields are thirds; no letter-spacing tuned to fit MINUTES.
    expect(rule(narrow, ".program-step-row")).toMatch(/grid-template-columns:\s*repeat\(6, minmax\(0, 1fr\)\)/);
    const cell = rule(narrow, ".program-step-row > .program-step-cell");
    expect(cell).toMatch(/grid-template-rows:\s*subgrid/);
    expect(cell).toMatch(/grid-row:\s*2 \/ span 2/);
    expect(rule(narrow, ".program-step-cell-label")).not.toMatch(/letter-spacing/);
    expect(rule(narrow, ".program-step-grid")).toMatch(/grid-template-columns:\s*minmax\(0, 1fr\)/);
  });
});

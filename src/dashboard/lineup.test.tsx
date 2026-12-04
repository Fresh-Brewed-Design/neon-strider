import { readFileSync } from "node:fs";
import { join } from "node:path";
import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ButtonRow, LINEUP_ITEM, Lineup, ROW_BUTTON, SIDE_CONTROLS, SIDE_TEXT, SideRow, WRAP_ITEM, WrapRow } from "./lineup";

describe("Lineup", () => {
  it("is one grid whose lines each sibling spans", () => {
    const { container } = render(
      <Lineup lines={4} gap="0.75rem" lineGap="0.375rem">
        <div className={LINEUP_ITEM}>a</div>
      </Lineup>,
    );
    const row = container.firstElementChild as HTMLElement;
    expect(row).toHaveClass("lineup");
    expect(row.style.getPropertyValue("--lines")).toBe("4");
    expect(row.style.getPropertyValue("--lineup-gap")).toBe("0.75rem");
    expect(row.style.getPropertyValue("--line-gap")).toBe("0.375rem");
    expect(row.firstElementChild).toHaveClass("lineup-item");
  });

  it("leaves the gaps to lineup.css unless given", () => {
    const { container } = render(<Lineup>x</Lineup>);
    const row = container.firstElementChild as HTMLElement;
    expect(row.style.getPropertyValue("--lines")).toBe("2");
    expect(row.style.getPropertyValue("--lineup-gap")).toBe("");
  });
});

describe("ButtonRow", () => {
  it("puts its buttons in one row of columns, each a lineup item", () => {
    const { container } = render(
      <ButtonRow even>
        <button type="button" className={ROW_BUTTON}>
          <span>NEXT</span> <span>skip step</span>
        </button>
      </ButtonRow>,
    );
    const row = container.firstElementChild as HTMLElement;
    expect(row).toHaveClass("lineup", "grid-flow-col", "auto-cols-fr");
    expect(row.querySelector("button")).toHaveClass("lineup-item", "justify-items-center");
  });
});

describe("WrapRow", () => {
  const groupsOf = (n: number) => {
    const { container } = render(
      <WrapRow>
        {Array.from({ length: n }, (_, i) => (
          <button key={i} type="button" className={WRAP_ITEM}>
            {i}
          </button>
        ))}
      </WrapRow>,
    );
    return [...(container.firstElementChild as HTMLElement).children].map((g) => [...g.children].map((b) => b.textContent));
  };

  it("groups in twos, the last alone when odd", () => {
    expect(groupsOf(1)).toEqual([["0"]]);
    expect(groupsOf(2)).toEqual([["0", "1"]]);
    expect(groupsOf(3)).toEqual([["0", "1"], ["2"]]);
    expect(groupsOf(4)).toEqual([
      ["0", "1"],
      ["2", "3"],
    ]);
  });

  it("puts its buttons in groups of two inside a wrapping row, leaving out what renders nothing", () => {
    const { container } = render(
      <WrapRow gap="0.25rem" rowGap="0.5rem" lineGap="0.125rem">
        <button type="button" className={WRAP_ITEM}>HOLD</button>
        {false}
        <button type="button" className={WRAP_ITEM}>NEXT</button>
        {null}
        <button type="button" className={WRAP_ITEM}>END</button>
      </WrapRow>,
    );
    const row = container.firstElementChild as HTMLElement;
    expect(row).toHaveClass("wrap-row");
    expect(row.style.getPropertyValue("--wrap-gap")).toBe("0.25rem");
    expect(row.style.getPropertyValue("--wrap-row-gap")).toBe("0.5rem");
    expect(row.style.getPropertyValue("--line-gap")).toBe("0.125rem");
    const groups = [...row.children];
    expect(groups.map((g) => g.className)).toEqual(["wrap-group", "wrap-group"]);
    expect(groups.map((g) => [...g.children].map((b) => b.textContent))).toEqual([["HOLD", "NEXT"], ["END"]]);
    expect(row.querySelector("button")).toHaveClass("wrap-item");
  });
});

describe("SideRow", () => {
  it("sets only the variables it is given", () => {
    const { container, rerender } = render(
      <SideRow textMin="8rem" gap="0.5rem" align="baseline">
        <div className={SIDE_TEXT}>text</div>
        <div className={SIDE_CONTROLS}>controls</div>
      </SideRow>,
    );
    let row = container.firstElementChild as HTMLElement;
    expect(row).toHaveClass("side-row");
    expect(row.style.getPropertyValue("--side-text-min")).toBe("8rem");
    expect(row.style.getPropertyValue("--side-gap")).toBe("0.5rem");
    expect(row.style.getPropertyValue("--side-align")).toBe("baseline");
    expect(row.children[0]).toHaveClass("side-text");
    expect(row.children[1]).toHaveClass("side-controls");
    rerender(<SideRow>x</SideRow>);
    row = container.firstElementChild as HTMLElement;
    expect(row.style.getPropertyValue("--side-text-min")).toBe("");
    expect(row.style.getPropertyValue("--side-align")).toBe("");
  });
});

describe("lineup.css", () => {
  const css = readFileSync(join(process.cwd(), "src/components/lineup.css"), "utf8");
  // The rules (lineup.css header): no breakpoints measured off labels, no px but a hairline, a
  // drawn shape or a size the window fixes; none of those belong in the shared primitives.
  it("has no container or media query and no px", () => {
    const rules = css.replace(/\/\*[\s\S]*?\*\//g, "");
    expect(rules).not.toMatch(/@container|@media/);
    expect(rules).not.toMatch(/\dpx/);
  });
});

describe("lineup.css on the dashboard", () => {
  const css = readFileSync(join(process.cwd(), "src/index.css"), "utf8");
  it("is imported into the components layer, so utilities on a row win", () => {
    expect(css).toMatch(/@import "\.\/components\/lineup\.css" layer\(components\);/);
  });
});

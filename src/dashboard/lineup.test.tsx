import { readFileSync } from "node:fs";
import { join } from "node:path";
import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ButtonRow, LINEUP_ITEM, Lineup, ROW_BUTTON } from "./lineup";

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

describe("lineup.css on the dashboard", () => {
  const css = readFileSync(join(process.cwd(), "src/index.css"), "utf8");
  it("is imported into the components layer, so utilities on a row win", () => {
    expect(css).toMatch(/@import "\.\/components\/lineup\.css" layer\(components\);/);
  });
});

import { describe, expect, it } from "vitest";
import { noteBlocks, parseBlocks, parseInline } from "./parse";

describe("release notes parser", () => {
  it("reads headings, bullets with wrapped lines, rules and paragraphs", () => {
    const md = [
      "## v1.3.0",
      "",
      "### New",
      "",
      "- **Walk-away safety**: locking the PC",
      "  pauses the belt.",
      "* Second",
      "",
      "Plain text",
      "over two lines.",
      "---",
      "<!-- installer-note -->",
    ].join("\r\n");
    expect(parseBlocks(md)).toEqual([
      { kind: "heading", level: 2, text: "v1.3.0" },
      { kind: "heading", level: 3, text: "New" },
      { kind: "list", items: ["**Walk-away safety**: locking the PC pauses the belt.", "Second"] },
      { kind: "paragraph", text: "Plain text over two lines." },
      { kind: "rule" },
    ]);
  });

  it("keeps HTML as text and drops comments", () => {
    expect(parseBlocks("<img src=x onerror=alert(1)>\n<!-- hidden -->")).toEqual([
      { kind: "paragraph", text: "<img src=x onerror=alert(1)>" },
    ]);
    expect(parseBlocks("")).toEqual([]);
    expect(parseBlocks("#NoSpace")).toEqual([{ kind: "paragraph", text: "#NoSpace" }]);
  });

  it("splits bold and code runs", () => {
    expect(parseInline("A **bold** and `code` end")).toEqual([
      { kind: "text", text: "A " },
      { kind: "bold", text: "bold" },
      { kind: "text", text: " and " },
      { kind: "code", text: "code" },
      { kind: "text", text: " end" },
    ]);
    expect(parseInline("no ** pair")).toEqual([{ kind: "text", text: "no ** pair" }]);
    expect(parseInline("")).toEqual([]);
  });
});

describe("release note blocks", () => {
  it("never print an empty heading", () => {
    const md = ["## v1.3.0", "", "### New", "", "- One", "", "### Fixed", "", "## v1.2.1", "", "### Fixed"].join("\n");
    expect(noteBlocks(md)).toEqual([
      { kind: "heading", level: 2, text: "v1.3.0" },
      { kind: "heading", level: 3, text: "New" },
      { kind: "list", items: ["One"] },
    ]);
  });

  it("drop the leading heading for the version the title already names", () => {
    const md = "## v1.3.0\n\n- One\n\n## v1.2.1\n\n- Two";
    expect(noteBlocks(md, "1.3.0")).toEqual([
      { kind: "list", items: ["One"] },
      { kind: "heading", level: 2, text: "v1.2.1" },
      { kind: "list", items: ["Two"] },
    ]);
    expect(noteBlocks(md, "1.2.1")[0]).toEqual({ kind: "heading", level: 2, text: "v1.3.0" });
  });
});

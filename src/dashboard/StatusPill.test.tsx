import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { StatusPill } from "./StatusPill";

describe("StatusPill state icon", () => {
  it("adds the tone's icon after the glyph when asked, for the icon-only rail", () => {
    const { container } = render(
      <StatusPill bare icon="bluetooth" tone="problem" label="NO_CARRIER" labelClassName="dash-rail-text" toneIconClassName="dash-rail-state" />,
    );
    const icons = container.querySelectorAll("svg");
    expect(icons).toHaveLength(2);
    expect(icons[1]).toHaveClass("dash-rail-state");
    expect(icons[1]).toHaveAttribute("aria-hidden", "true");
  });

  it("keeps one icon otherwise", () => {
    const { container } = render(<StatusPill tone="ok" label="LINKED" />);
    expect(container.querySelectorAll("svg")).toHaveLength(1);
  });

  it("wraps a long label instead of cutting it off", () => {
    const { getByText } = render(<StatusPill tone="idle" label="HEART_LINK // NO_CARRIER" />);
    expect(getByText("HEART_LINK // NO_CARRIER")).not.toHaveClass("truncate");
  });
});

describe("StatusPill working tone", () => {
  it("is cyan with a spinner, not a yellow warning (UPLOADING, SCANNING)", () => {
    const { getByText } = render(<StatusPill tone="working" label="UPLOADING" />);
    const pill = getByText("UPLOADING").closest("span.inline-flex")!;
    expect(pill).toHaveClass("text-neon-cyan");
    expect(pill.className).not.toContain("yellow");
  });
});

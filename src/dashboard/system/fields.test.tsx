import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Lineup } from "../lineup";
import { ChoiceGroup, NumberField, Toggle } from "./fields";
import { splitCodename } from "./splitCodename";

function field(onCommit = vi.fn().mockResolvedValue(undefined), value = 80) {
  render(<NumberField label="Body weight" value={value} min={30} max={250} unit="kg" onCommit={onCommit} />);
  return { input: screen.getByRole("spinbutton") as HTMLInputElement, onCommit };
}

describe("NumberField lines", () => {
  it("keeps label, input with its status, and hint as three lines", async () => {
    render(
      <Lineup lines={3} gap="0rem" lineGap="0rem" className="grid-cols-2">
        <NumberField label="Body weight" value={80} min={30} max={250} unit="kg" hint="Kept on your computer." onCommit={vi.fn().mockResolvedValue(undefined)} />
        <NumberField label="Top speed" value={6} min={1} max={12} unit="km/h" hint="Never above your top speed." onCommit={vi.fn()} />
      </Lineup>,
    );
    const items = [...document.querySelectorAll(".lineup > .lineup-item")];
    expect(items).toHaveLength(2);
    for (const item of items) expect(item.children).toHaveLength(3);
    // The label still names its input.
    const input = screen.getByLabelText("Body weight") as HTMLInputElement;
    fireEvent.change(input, { target: { value: "90" } });
    fireEvent.blur(input);
    await waitFor(() => expect(screen.getByText("Saved.")).toBeTruthy());
    // "Saved." goes under the first field's input, on its second line; its hint stays the third,
    // level with the neighbour's.
    expect(items[0].children[1]).toHaveTextContent("Saved.");
    expect(items[0].children[2]).toHaveTextContent("Kept on your computer.");
    expect(items[1].children[2]).toHaveTextContent("Never above your top speed.");
  });
});

describe("NumberField done line", () => {
  it("says Saved after a commit", async () => {
    const { input, onCommit } = field();
    fireEvent.change(input, { target: { value: "90" } });
    fireEvent.blur(input);
    await waitFor(() => expect(screen.getByText("Saved.")).toBeTruthy());
    expect(onCommit).toHaveBeenCalledWith(90);
  });

  it("names the limit when the value was held to it", async () => {
    const { input, onCommit } = field();
    fireEvent.change(input, { target: { value: "400" } });
    fireEvent.blur(input);
    await waitFor(() => expect(screen.getByText("Kept to 250 kg, the most allowed.")).toBeTruthy());
    expect(onCommit).toHaveBeenCalledWith(250);
  });

  it("says nothing when the value did not change", () => {
    const { input, onCommit } = field();
    fireEvent.change(input, { target: { value: "80" } });
    fireEvent.blur(input);
    expect(onCommit).not.toHaveBeenCalled();
    expect(screen.queryByText("Saved.")).toBeNull();
  });
});

describe("Toggle More", () => {
  it("keeps the extra facts behind a collapsed More, one expander for the switch", () => {
    render(<Toggle label="Easy stop" description="One sentence." hint={["First fact.", "Second fact."]} checked={false} onChange={() => {}} />);
    expect(screen.getByText("One sentence.")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: /More/ })).toHaveLength(1);
    const more = screen.getByRole("button", { name: "More about Easy stop" });
    expect(more.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("First fact.")).toBeNull();
    fireEvent.click(more);
    expect(more.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("First fact.")).toBeTruthy();
    expect(screen.getByText("Second fact.")).toBeTruthy();
  });

  it("shows a single extra fact as it is, with no More", () => {
    render(<Toggle label="Easy stop" description="One sentence." hint="Only fact." checked={false} onChange={() => {}} />);
    expect(screen.getByText("Only fact.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /More/ })).toBeNull();
  });

  it("has no More without extra facts", () => {
    render(<Toggle label="Easy stop" description="One sentence." checked={false} onChange={() => {}} />);
    expect(screen.queryByRole("button", { name: /More/ })).toBeNull();
  });
});

// Colour roles (#391): cyan is on and selected, whatever the section's own colour.
describe("switch and choice colours", () => {
  it("turns every switch on cyan", () => {
    render(<Toggle label="Auto-sync" checked onChange={() => {}} />);
    expect(screen.getByRole("switch", { name: "Auto-sync" })).toHaveClass("bg-neon-cyan");
  });

  it("dims a switch that is on but paused, keeping its place", () => {
    render(<Toggle label="Auto-sync" checked paused onChange={() => {}} />);
    const sw = screen.getByRole("switch", { name: "Auto-sync" });
    expect(sw).toHaveAttribute("aria-checked", "true");
    expect(sw).not.toHaveClass("bg-neon-cyan");
    expect(sw).toHaveClass("bg-neon-cyan/20");
  });
  it("marks the chosen option cyan", () => {
    render(
      <ChoiceGroup
        label="Mute from home feed"
        options={[
          { value: "all", label: "Mute all" },
          { value: "none", label: "Don't mute" },
        ]}
        value="all"
        onChange={() => {}}
      />,
    );
    const chosen = screen.getByRole("radio", { name: "Mute all" });
    expect(chosen.className).toContain("text-neon-cyan");
    expect(chosen.className).not.toContain("magenta");
  });
});

describe("codename labels", () => {
  it("put the codename on line one and its plain line under it", () => {
    expect(splitCodename("DEADMAN_SWITCH: Empty-belt stop")).toEqual({ code: "DEADMAN_SWITCH", plain: "empty-belt stop" });
    expect(splitCodename("GHOST_POD power: Send running power to my watch")).toEqual({
      code: "GHOST_POD power",
      plain: "send running power to my watch",
    });
    expect(splitCodename("Install automatically")).toEqual({ code: "Install automatically", plain: null });
  });

  it("keep the whole label as the switch's name", () => {
    render(<Toggle label="FOOTFALL: Steps count as input" checked onChange={() => {}} />);
    expect(screen.getByRole("switch", { name: "FOOTFALL: Steps count as input" })).toBeInTheDocument();
    expect(screen.getByText("FOOTFALL")).toBeInTheDocument();
    expect(screen.getByText("steps count as input")).toBeInTheDocument();
  });
});

describe("NumberField decimals", () => {
  it("shows a speed with one decimal", () => {
    render(<NumberField label="Top speed" value={12} min={1} max={20} step={0.5} decimals={1} unit="km/h" onCommit={() => {}} />);
    expect(screen.getByRole("spinbutton")).toHaveValue(12);
    expect((screen.getByRole("spinbutton") as HTMLInputElement).value).toBe("12.0");
  });
});

describe("Toggle lines", () => {
  it("puts the switch on the codename's line and opens More in rows below it", () => {
    // Two facts, so they sit behind More (a single fact shows without it).
    render(
      <Toggle
        label="EASE_IN: Easy start"
        description="Belt starts slowly."
        hint={["More facts.", "Even more facts."]}
        checked
        onChange={() => {}}
      />,
    );
    const grid = screen.getByTestId("toggle");
    const sw = screen.getByRole("switch");
    // The switch's box takes the grid's second column on its first line, the codename's.
    const place = sw.parentElement!;
    expect(place.parentElement).toBe(grid);
    expect(place.style.gridRow).toBe("1");
    expect(place.style.gridColumn).toBe("2");
    const code = screen.getByText("EASE_IN");
    // The codename is a row of the toggle's own grid, not inside a block centred beside the switch.
    expect(code.parentElement!.classList.contains("contents")).toBe(true);
    expect(code.parentElement!.parentElement).toBe(grid);
    fireEvent.click(screen.getByRole("button", { name: /more/i }));
    expect(screen.getByText("More facts.")).toBeInTheDocument();
    // Opening More adds lines under the label; the switch keeps its place.
    expect(place.style.gridRow).toBe("1");
    expect(code.compareDocumentPosition(screen.getByText("More facts.")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

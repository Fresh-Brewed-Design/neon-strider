import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ADVANCE, DECODE_FRAME_MS, SWAP_DECODE, decodeFrame, decodeFrames, noiseFor } from "./decode";
import { Swap } from "./Swap";

const WORDS = ["LINKED", "RELINK 11S", "NO_CARRIER"];
/** What a screen reader gets from `el`: its text with everything aria-hidden left out. */
const read = (el: HTMLElement) => {
  const copy = el.cloneNode(true) as HTMLElement;
  copy.querySelectorAll("[aria-hidden]").forEach((n) => n.remove());
  return copy.textContent;
};
const reduceMotion = (reduce: boolean) => vi.stubGlobal("matchMedia", (query: string) => ({ matches: reduce && query.includes("reduce"), media: query }));

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("decodeFrame", () => {
  it("draws one glyph per character, a digit for a digit, keeps spaces and ends on the text", () => {
    const text = "SHUTTER // CLOSE 12";
    for (let seed = 0; seed < 50; seed++) {
      for (let frame = 0; frame < decodeFrames(SWAP_DECODE); frame++) {
        const noise = Array.from(decodeFrame(text, frame, SWAP_DECODE, seed));
        expect(noise).toHaveLength(text.length);
        noise.forEach((g, i) => {
          if (text[i] === " ") expect(g).toBe(" ");
          else if (/\d/.test(text[i])) expect(g).toMatch(/\d/);
          else if (g !== text[i]) {
            expect(g).not.toMatch(/\d/);
            expect(ADVANCE[g]).toBeLessThanOrEqual(ADVANCE[text[i]] ?? ADVANCE.E);
          }
        });
      }
    }
    expect(decodeFrame(text, decodeFrames(SWAP_DECODE), SWAP_DECODE, 7)).toBe(text);
  });

  it("settles from the left", () => {
    // Frame lead + 2 of 4: the first half settled.
    const f = decodeFrame("ABCDEFGH", SWAP_DECODE.lead + 2, SWAP_DECODE, 3);
    expect(f.slice(0, 4)).toBe("ABCD");
  });

  it("keeps a pool for characters it has no width for", () => {
    expect(noiseFor("a", true).length).toBeGreaterThan(1);
    expect(noiseFor("I")).toBe("I|");
  });
});

describe("Swap glitch", () => {
  const swap = (shown: string, glitch = true) => <Swap shown={shown} all={WORDS} glitch={glitch} />;

  it("never decodes on mount", () => {
    render(swap("LINKED"));
    expect(screen.queryByTestId("swap-decoding")).not.toBeInTheDocument();
  });

  it("decodes a new wording in about a quarter second, reading only the new text", () => {
    vi.useFakeTimers();
    const { rerender } = render(swap("LINKED"));
    rerender(swap("NO_CARRIER"));
    const cell = screen.getByTestId("swap-decoding");
    // Noise from the first frame, hidden from screen readers, over see-through real letters.
    const noise = [...cell.querySelectorAll(".decode-noise")];
    expect(noise.length).toBeGreaterThan(0);
    for (const n of noise) expect(n).toHaveAttribute("aria-hidden", "true");
    expect(read(cell)).toBe("NO_CARRIER");
    act(() => vi.advanceTimersByTime(DECODE_FRAME_MS * decodeFrames(SWAP_DECODE)));
    expect(screen.queryByTestId("swap-decoding")).not.toBeInTheDocument();
    expect(DECODE_FRAME_MS * decodeFrames(SWAP_DECODE)).toBeLessThanOrEqual(300);
  });

  it("never decodes when only digits change", () => {
    const { rerender } = render(swap("RELINK 11S"));
    rerender(swap("RELINK 9S"));
    expect(screen.queryByTestId("swap-decoding")).not.toBeInTheDocument();
  });

  it("stays plain without glitch and under reduced motion", () => {
    const { rerender } = render(swap("LINKED", false));
    rerender(swap("NO_CARRIER", false));
    expect(screen.queryByTestId("swap-decoding")).not.toBeInTheDocument();
    reduceMotion(true);
    rerender(swap("LINKED"));
    rerender(swap("NO_CARRIER"));
    expect(screen.queryByTestId("swap-decoding")).not.toBeInTheDocument();
  });

  it("keeps a button working while its label decodes", () => {
    const onClick = vi.fn();
    const button = (shown: string) => (
      <button type="button" onClick={onClick}>
        <Swap shown={shown} all={["STASIS", "RE-JACK"]} glitch />
      </button>
    );
    const { rerender } = render(button("STASIS"));
    rerender(button("RE-JACK"));
    expect(screen.getByTestId("swap-decoding")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "RE-JACK" }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });
});

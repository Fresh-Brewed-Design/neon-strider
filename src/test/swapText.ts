// Reading text drawn by `Swap` (#454): digits sit in cells of their own, and
// hidden wordings are drawn by CSS, so a plain getByText misses them.

/** Matches the innermost element whose whole text is `text` (or matches it), across digit cells. */
export function wholeText(text: string | RegExp) {
  // Whitespace as getByText reads it: runs (no-break spaces too) as one space.
  const norm = (t: string | null | undefined) => (t ?? "").replace(/\s+/g, " ").trim();
  const hit = (t: string | null | undefined) => (typeof text === "string" ? norm(t) === text : text.test(norm(t)));
  return (_: string, el: Element | null) => !!el && hit(el.textContent) && !Array.from(el.children).some((c) => hit(c.textContent));
}

/** Every wording a Swap cell holds, the shown one first as it reads; a hidden wording's digits read as 0. */
export function swapWordings(swap: Element | null): string[] {
  return Array.from(swap?.querySelectorAll(":scope > span") ?? []).map((w) =>
    w.classList.contains("is-shown")
      ? (w.textContent ?? "")
      : Array.from(w.querySelectorAll(".ghost, .fig"))
          .map((p) => (p.classList.contains("fig") ? "0" : p.getAttribute("data-text")))
          .join(""),
  );
}

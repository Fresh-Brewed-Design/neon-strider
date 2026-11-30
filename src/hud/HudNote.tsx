import { useLayoutEffect, useRef, useState } from "react";

/** A rejected command, inside the card that holds the button. */
export function HudNote({ error }: { error: string | null }) {
  if (!error) return null;
  return (
    <div className="hud-note" role="alert">
      {error}
    </div>
  );
}

/** A note on the panel: the themed line, and Rust's plain words under it when it has some. */
export interface PanelNote {
  text: string;
  detail?: string | null;
  /** "warn": the deck adjusted a target (yellow); otherwise a refusal or a failure (red). */
  tone?: "warn";
}

/** The whole note as one sentence run: the themed line, then Rust's plain words. */
const noteWhole = (note: PanelNote) => (note.detail ? `${note.text}. ${note.detail}` : note.text);

/** A themed line's code: the words before its " // " ("DECK_REFUSED", "SYS"), or the line itself. */
const noteCode = (text: string) => text.split(" // ")[0];

/**
 * The whole panel's one note (a refused press, a deck reply, a start that failed) in the status
 * row's place, right under the controls (`StatusRow`): one line, so it fits the room the panel
 * keeps for that row and no control moves when it comes or goes. The line is the themed line
 * whole where it fits, else its code alone (cut at the code, never mid-word); the whole note, with
 * Rust's plain words, is its tooltip and what a screen reader reads.
 */
export function NoteRow({ note }: { note: PanelNote | null }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [fits, setFits] = useState(true);
  const text = note?.text ?? null;
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    // The themed line laid out whole on one line, unseen: wider than the row, the code shows.
    const check = () => setFits(el.scrollWidth <= el.clientWidth + 1);
    check();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  }, [text]);
  if (!note) return null;
  const whole = noteWhole(note);
  return (
    <div className={`hud-note hud-note-row${note.tone === "warn" ? " is-warn" : ""}`} role="alert" data-testid="hud-note" title={whole}>
      <span className="hud-note-text" aria-hidden="true">
        {fits ? note.text : noteCode(note.text)}
      </span>
      <span className="hud-sr-only">{whole}</span>
      <span ref={ref} className="hud-note-measure" aria-hidden="true">
        {note.text}
      </span>
    </div>
  );
}

/**
 * A strip's one note (a refused press, a deck reply, a start that failed),
 * drawn over the readings next to the controls instead of between them, so
 * no control moves when it comes or goes. hud.css places it in each view;
 * clicks pass through it. A note with plain words under it (a deck reply)
 * shows as its one themed line while that line fits, so it covers no
 * reading; the plain words are then the panel row's tooltip and still read
 * out. A line too long for one row shows whole, with the words under it.
 */
export function NotePop({ note }: { note: PanelNote | null }) {
  const ref = useRef<HTMLSpanElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [fits, setFits] = useState(true);
  const detail = note?.detail ?? null;
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !detail) return;
    // Wider than the row on one line: the whole note shows.
    const check = () => setFits(el.scrollWidth <= el.clientWidth + 1);
    check();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  }, [detail, note?.text]);
  // How many lines of the themed text fit the note's box, as --note-lines:
  // the strip's note has a fixed box and ends its text with an ellipsis
  // there (hud.css), so no line is cut in half.
  useLayoutEffect(() => {
    const el = box.current;
    const text = el?.querySelector<HTMLElement>(".hud-note-text");
    if (!el || !text) return;
    const fit = () => {
      const cs = getComputedStyle(el);
      const room = el.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
      const line = parseFloat(getComputedStyle(text).lineHeight);
      if (!(room > 0) || !(line > 0)) return;
      el.style.setProperty("--note-lines", String(Math.max(1, Math.floor((room + 0.5) / line))));
    };
    fit();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, [note?.text]);
  if (!note) return null;
  const oneLine = detail !== null && fits;
  return (
    <div
      ref={box}
      className={`hud-note hud-note-pop${oneLine ? " is-one-line" : ""}${note.tone === "warn" ? " is-warn" : ""}`}
      role="alert"
      data-testid="hud-note"
    >
      <span className="hud-note-text">{note.text}</span>
      {detail && <span className="hud-note-detail">{detail}</span>}
      {/* The themed line laid out on one line, unseen, to see if it fits. */}
      {detail && (
        <span ref={ref} className="hud-note-measure" aria-hidden="true">
          {note.text}
        </span>
      )}
    </div>
  );
}

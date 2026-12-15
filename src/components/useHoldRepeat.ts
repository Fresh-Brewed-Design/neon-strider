import { useCallback, useEffect, useRef, type MouseEvent as ReactMouseEvent, type PointerEvent as ReactPointerEvent } from "react";
import type { AppSnapshot } from "../ipc";

/**
 * Held this long before the first repeat. A click's press is about 100 ms and a slow one under
 * 300, so a click stays one step; much longer and a hold feels like a click that did nothing.
 */
export const HOLD_DELAY_MS = 400;

/**
 * Between repeats, about three steps a second. Rust coalesces nudges into the next target, and the
 * engine writes at most one packet per `COMMAND_GAP` (150 ms), a due target before a due poll: at
 * a 150 ms repeat every write slot went to a target and the deck went unpolled for the whole hold
 * (sim probe: no polls in 3 s), which DEADMAN_SWITCH reads as nobody on the belt after 3 s. At
 * 300 ms every other slot stays a status poll, and each repeat still reaches the deck.
 */
export const HOLD_EVERY_MS = 300;

/**
 * Whether a held + or − on VEL or TILT may repeat (HOLD_JACK, #676): only while the belt runs,
 * with no eased stop and no program paused or waiting for GO. On a still, paused or stopping belt
 * a hold is the one press, so it never does more than a click there. Rust checks the same before
 * it takes a repeat (`held_press_may_repeat`).
 */
export function holdRepeats(s: AppSnapshot): boolean {
  const p = s.active_program;
  return s.connection.connected && s.deck.status === "Running" && !s.easy_stop.easing && !(p && (p.paused || p.wait !== null));
}

/** One step: `held` for a repeat. Resolves false when the step was refused (its note shows). */
type Step = (held: boolean) => Promise<boolean>;

interface Hold {
  timer: ReturnType<typeof setTimeout> | undefined;
  live: boolean;
}

/**
 * A button that keeps stepping while held, like a treadmill remote. The press itself steps at
 * pointerdown, as a click did; the click that follows sends nothing, so a click is one step.
 * Held for `HOLD_DELAY_MS` it repeats every `HOLD_EVERY_MS` while `repeats` holds. It stops on
 * release, the pointer leaving the button or losing capture, a cancel, the window losing focus,
 * the button becoming disabled, `repeats` going false, a refused step, and unmount. Enter and
 * Space activate it through the click (`detail` 0), one step per press.
 */
export function useHoldRepeat({ step, disabled, repeats }: { step: Step; disabled: boolean; repeats: boolean }) {
  const latest = useRef({ step, disabled, repeats });
  useEffect(() => {
    latest.current = { step, disabled, repeats };
  });
  const hold = useRef<Hold | null>(null);

  const stop = useCallback(() => {
    const h = hold.current;
    if (!h) return;
    h.live = false;
    clearTimeout(h.timer);
    hold.current = null;
  }, []);

  useEffect(() => {
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("blur", stop);
      stop();
    };
  }, [stop]);

  useEffect(() => {
    if (disabled || !repeats) stop();
  }, [disabled, repeats, stop]);

  const onPointerDown = useCallback(
    (e: ReactPointerEvent<HTMLButtonElement>) => {
      // The main button only (jsdom's events carry no button).
      if (e.button > 0 || latest.current.disabled) return;
      stop();
      let pending = latest.current.step(false);
      if (!latest.current.repeats) return;
      const h: Hold = { timer: undefined, live: true };
      hold.current = h;
      const tick = async () => {
        const ok = await pending;
        if (!h.live) return;
        if (!ok || latest.current.disabled || !latest.current.repeats) {
          stop();
          return;
        }
        pending = latest.current.step(true);
        h.timer = setTimeout(() => void tick(), HOLD_EVERY_MS);
      };
      h.timer = setTimeout(() => void tick(), HOLD_DELAY_MS);
    },
    [stop],
  );

  const onClick = useCallback((e: ReactMouseEvent<HTMLButtonElement>) => {
    // A pointer's click already stepped at pointerdown; Enter or Space (detail 0) steps here.
    if (e.detail !== 0 || latest.current.disabled) return;
    void latest.current.step(false);
  }, []);

  return {
    onPointerDown,
    onPointerUp: stop,
    onPointerCancel: stop,
    onPointerLeave: stop,
    onLostPointerCapture: stop,
    onClick,
  };
}

import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

vi.mock("sonner", () => ({ toast: { dismiss: vi.fn() } }));
const { toast } = await import("sonner");
const { STRAVA_TOAST_ID, stravaOnScreen, useStravaOnScreen } = await import("./onScreen");

function Shown() {
  useStravaOnScreen();
  return null;
}

describe("Strava on screen", () => {
  it("drops a background toast once System, Strava shows its line (style rule 19)", () => {
    const { unmount } = render(<Shown />);
    expect(stravaOnScreen()).toBe(true);
    expect(toast.dismiss).toHaveBeenCalledWith(STRAVA_TOAST_ID);
    unmount();
    expect(stravaOnScreen()).toBe(false);
  });
});

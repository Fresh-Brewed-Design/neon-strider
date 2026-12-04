// The jump a link inside one dashboard page uses to open another page, optionally at one of its
// parts (the HUD page's programs from System, Desk). DashboardApp owns the open page and follows
// the requests, through `leavePage`, so an editor with unsaved edits still asks first.

export type DashboardPage = "live" | "programs" | "history" | "hud" | "system";

type Listener = (page: DashboardPage, partId: string | null) => void;
const listeners = new Set<Listener>();

/** DashboardApp follows page jumps asked for from inside a page. */
export function subscribePageJump(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Opens a page and, with `partId`, scrolls the element with that id into view. */
export function jumpToPage(page: DashboardPage, partId: string | null = null): void {
  for (const l of listeners) l(page, partId);
}

/** Scrolls a part of a page just opened into view. 80 ms is a frame or so for the page to render. */
export function scrollToPart(partId: string): void {
  setTimeout(() => document.getElementById(partId)?.scrollIntoView({ block: "start" }), 80);
}

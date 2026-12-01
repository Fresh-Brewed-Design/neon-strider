import { DashboardApp } from "./DashboardApp";
import { useDashboardOpen } from "./windowLife";

/** Nothing while the window is hidden; a freshly mounted dashboard for each open (`windowLife.ts`). */
export function DashboardRoot() {
  const open = useDashboardOpen();
  return open === null ? null : <DashboardApp key={open} />;
}

import type { HudWidget } from "../ipc";
import { statWidget } from "../widgets/registry";

/** A run of stats pinned one after another (one lineup), or one module. */
export type PanelPart = { stats: HudWidget[] } | { module: HudWidget };

/**
 * The whole panel's body in pin order (the HUD page's "top to bottom"): stats pinned next to each
 * other share one lineup, and CONTROLS and PROGRAMS each take their own place between them.
 */
export function panelParts(widgets: HudWidget[]): PanelPart[] {
  const parts: PanelPart[] = [];
  for (const id of widgets) {
    const last = parts[parts.length - 1];
    if (statWidget(id) === undefined) parts.push({ module: id });
    else if (last && "stats" in last) last.stats.push(id);
    else parts.push({ stats: [id] });
  }
  return parts;
}

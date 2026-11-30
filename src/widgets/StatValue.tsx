import { Swap } from "../components/Swap";
import type { AppSnapshot } from "../ipc";
import type { StatWidget } from "./registry";

/**
 * A stat's value in a cell that keeps the room of its longest form (`hold`), so the unit beside
 * it never moves. By default the value sits against its unit, as on any readout; with no unit
 * it sits at the start, under or after its label. `start` sets every value at the start of its
 * cell, the HUD panel's one rule: each number lines up with its label, and the room a longer
 * value would take sits between the number and its unit, which keeps its place. `end` sets every
 * value at the end of its cell, the Live page's rule: its numbers share one right edge, with or
 * without a unit after them.
 */
export function StatValue({ def, snapshot, start = false, end = false }: { def: StatWidget; snapshot: AppSnapshot; start?: boolean; end?: boolean }) {
  const { value, unit } = def.read(snapshot);
  return <Swap shown={value} all={def.hold ? [def.hold(snapshot)] : []} align={end || (unit && !start) ? "end" : "start"} />;
}

/** A stat's detail line (today's walking time), keeping the room of its longest form (`detailHold`). */
export function StatDetail({ def, snapshot, text }: { def: StatWidget; snapshot: AppSnapshot; text: string }) {
  return <Swap shown={text} all={def.detailHold ? [def.detailHold(snapshot)] : []} align="start" />;
}

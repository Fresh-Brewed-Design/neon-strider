import { Swap } from "../components/Swap";
import type { AppSnapshot } from "../ipc";
import type { StatWidget } from "./registry";

/**
 * A stat's value in a cell that keeps the room of its longest form (`hold`), so the unit beside
 * it never moves. The value sits against its unit, as on any readout; with no unit it sits at
 * the start, under or after its label.
 */
export function StatValue({ def, snapshot }: { def: StatWidget; snapshot: AppSnapshot }) {
  const { value, unit } = def.read(snapshot);
  return <Swap shown={value} all={def.hold ? [def.hold(snapshot)] : []} align={unit ? "end" : "start"} />;
}

/** A stat's detail line (today's walking time), keeping the room of its longest form (`detailHold`). */
export function StatDetail({ def, snapshot, text }: { def: StatWidget; snapshot: AppSnapshot; text: string }) {
  return <Swap shown={text} all={def.detailHold ? [def.detailHold(snapshot)] : []} align="start" />;
}

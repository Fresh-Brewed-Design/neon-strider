import { Swap } from "../components/Swap";
import type { AppSnapshot } from "../ipc";
import type { StatWidget } from "./registry";

/** A stat's value in a cell that keeps the room of its longest form (`hold`), so the unit beside it never moves. */
export function StatValue({ def, snapshot }: { def: StatWidget; snapshot: AppSnapshot }) {
  return <Swap shown={def.read(snapshot).value} all={def.hold ? [def.hold(snapshot)] : []} align="start" />;
}

/** A stat's detail line (today's walking time), keeping the room of its longest form (`detailHold`). */
export function StatDetail({ def, snapshot, text }: { def: StatWidget; snapshot: AppSnapshot; text: string }) {
  return <Swap shown={text} all={def.detailHold ? [def.detailHold(snapshot)] : []} align="start" />;
}

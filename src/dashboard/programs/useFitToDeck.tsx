import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { dispatch, type FitToDeckOffer } from "../../ipc";
import { useTreadmillStore } from "../../store/treadmillStore";
import { LEAD_BUTTON_NARROW } from "../lineup";
import { FitToDeckButton } from "./FitToDeck";

/**
 * FIT_TO_DECK on a seeded program's card (#225): Rust offers it for an
 * unedited seeded program with a step above STRIDE_FIT
 * (`snapshot.fit_to_deck`) and writes every line shown. The user always
 * confirms first; the save never starts the program. The button sits with the
 * card's other actions and its status line under them; Rust's summary stays
 * in the card's text (`FitToDeckSummary`). The hook lives on every card, so the
 * saved line stays under the card once Rust drops the offer.
 */
export function useFitToDeck(offer: FitToDeckOffer | null) {
  const action = useAction();
  const confirm = useTreadmillStore((s) => s.confirm);
  const ask = (o: FitToDeckOffer) =>
    confirm({
      title: "FIT_TO_DECK",
      message: o.message,
      hint: o.hint,
      confirmLabel: "Fit to deck",
      onConfirm: () => void action.run(() => dispatch({ type: "program_fit_to_deck", id: o.program_id }), { done: o.done }),
    });
  const button = offer ? (
    <FitToDeckButton
      className={LEAD_BUTTON_NARROW}
      disabled={action.pending}
      onClick={() => ask(offer)}
      title="Set each step above STRIDE_FIT to your fit speed, with more tilt."
    />
  ) : null;
  const status = <ActionStatus pending={action.pending} error={action.error} done={action.done} className="justify-end text-right" />;
  return { button, status };
}

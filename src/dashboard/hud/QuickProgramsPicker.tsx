import { SETTING_LIMITS, type AppSnapshot } from "../../ipc";
import { QUICK_PROGRAMS_ID, saveSeated } from "./quickPrograms";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { Hint, Label } from "../ui";
import { cx } from "../util";
import { OutlineButton } from "../system/fields";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow } from "../lineup";

/** Rust's cap on picks (`seated_program_buttons`): RUN PROGRAM and the sit-too-long card have room for three. */
const MAX_PROGRAM_BUTTONS = SETTING_LIMITS.seated_program_buttons;

/**
 * The programs RUN PROGRAM on the HUD and the sit-too-long card offer (`seated.program_ids`, as
 * Rust resolves them): up to three, in the order picked, each picked chip numbered with its place.
 */
export function QuickProgramsPicker({ snapshot }: { snapshot: AppSnapshot }) {
  // The chips and Use the first three share one status line, under the chips.
  const action = useAction();
  const { seated, programs } = snapshot;
  const full = seated.program_ids.length >= MAX_PROGRAM_BUTTONS;

  const toggle = (id: number) => {
    const next = seated.program_ids.includes(id)
      ? seated.program_ids.filter((p) => p !== id)
      : [...seated.program_ids, id].slice(0, MAX_PROGRAM_BUTTONS);
    void action.run(() => saveSeated(seated, { program_ids: next.length > 0 ? next : null }));
  };

  return (
    <div id={QUICK_PROGRAMS_ID} className="scroll-mt-3">
      <SideRow gap="0.5rem">
        <Label className={SIDE_TEXT}>Programs on the HUD</Label>
        {seated.custom_programs && (
          <OutlineButton
            className={SIDE_CONTROLS}
            disabled={action.pending}
            onClick={() => void action.run(() => saveSeated(seated, { program_ids: null }))}
          >
            Use the first three
          </OutlineButton>
        )}
      </SideRow>
      {programs.length === 0 ? (
        <Hint className="mt-1">Programs saved on the Programs page appear on the HUD.</Hint>
      ) : (
        <ul className="mt-1.5 flex flex-wrap gap-1.5" aria-label="Programs on the HUD">
          {programs.map((p) => {
            const place = seated.program_ids.indexOf(p.id);
            const picked = place >= 0;
            return (
              <li key={p.id} className="min-w-0 max-w-full">
                <button
                  type="button"
                  aria-pressed={picked}
                  disabled={(!picked && full) || action.pending}
                  onClick={() => toggle(p.id)}
                  className={cx(
                    "max-w-full break-words rounded border px-2.5 py-1.5 text-left font-mono text-2xs transition-colors",
                    "disabled:cursor-default disabled:opacity-35",
                    picked
                      ? "border-neon-cyan bg-neon-cyan/15 text-neon-cyan"
                      : "border-white/15 text-white/70 hover:border-neon-cyan/50",
                  )}
                >
                  {picked && (
                    <span className="mr-1.5 font-bold" data-testid="pick-place">
                      {place + 1}
                    </span>
                  )}
                  {p.name}
                </button>
              </li>
            );
          })}
        </ul>
      )}
      <ActionStatus pending={action.pending} error={action.error} className="mt-1.5" />
      <Hint className="mt-1.5">RUN PROGRAM and the sit-too-long card show your picks.</Hint>
      <Hint className="mt-1.5">The HUD lists your picks in the order of their numbers.</Hint>
      {seated.enabled && (
        <Hint className="mt-1.5">A program picked on the sit-too-long card waits until your treadmill connects.</Hint>
      )}
      <Hint className="mt-1.5">
        Up to {MAX_PROGRAM_BUTTONS}.{" "}
        {seated.custom_programs
          ? "Programs you delete drop off the HUD."
          : "Until you pick some, the HUD shows your first three."}
      </Hint>
    </div>
  );
}

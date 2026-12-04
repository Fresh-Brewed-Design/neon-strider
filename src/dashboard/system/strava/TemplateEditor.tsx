import { useEffect, useId, useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { Either } from "../../../components/Swap";
import { invoke } from "@tauri-apps/api/core";
import { ActionStatus } from "../../../components/ActionStatus";
import { useAction } from "../../../components/useAction";
import { SETTING_LIMITS, TEMPLATE_FIELDS, type StravaSnapshot } from "../../../ipc";
import { useTreadmillStore } from "../../../store/treadmillStore";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow } from "../../lineup";
import { Hint, Label } from "../../ui";
import { cx, post } from "../../util";
import { INPUT_CLASS, OutlineButton } from "../fields";

type Preview = { title: string; rollup_title: string; description: string };

/** The upload title and description templates, with a sample rendered by Rust. */
export function TemplateEditor({ strava }: { strava: StravaSnapshot }) {
  const [draft, setDraft] = useState<{ title?: string; rollup?: string; description?: string }>({});
  const title = draft.title ?? strava.title_template;
  const rollup = draft.rollup ?? strava.rollup_title_template;
  const description = draft.description ?? strava.description_template;
  const [preview, setPreview] = useState<Preview | null>(null);
  const saving = useAction();

  // Rust renders the preview so it can never drift from what is uploaded.
  useEffect(() => {
    let stale = false;
    const timer = setTimeout(() => {
      invoke<Preview>("strava_template_preview", { title, rollupTitle: rollup, description })
        .then((p) => !stale && setPreview(p))
        .catch(() => !stale && setPreview(null));
    }, 150); // a pause in typing, so the preview isn't asked for on every key
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [title, rollup, description]);

  const commit = () => {
    if (draft.title === undefined && draft.rollup === undefined && draft.description === undefined) return;
    void saving.run(post({ type: "strava_set_templates", title, rollup_title: rollup, description }), {
      done: "Saved.",
    });
    setDraft({});
  };

  const reset = () =>
    useTreadmillStore.getState().confirm({
      title: "Reset Strava templates",
      message: "The default title and description templates replace your own.",
      confirmLabel: "Reset",
      tone: "danger",
      onConfirm: () => {
        void saving.run(post({ type: "strava_set_templates", title: "", rollup_title: "", description: "" }), {
          done: "Reset to the default templates.",
        });
        setDraft({});
      },
    });

  return (
    <div className="flex flex-col gap-3">
      {/* RESET TO DEFAULT beside the heading, or under it at the full width once the heading would
          get less than the side row's text minimum. */}
      <SideRow gap="0.375rem 0.75rem">
        <Label className={SIDE_TEXT}>Title and description</Label>
        <OutlineButton danger className={SIDE_CONTROLS} onClick={reset} disabled={saving.pending}>
          <Either on={saving.pending} yes="Saving…" no="Reset to default" glitch />
        </OutlineButton>
      </SideRow>
      <ActionStatus pending={saving.pending && "Saving…"} error={saving.error} done={saving.done} />

      <label className="block">
        <span className="font-mono text-xs text-white/60">Title</span>
        <input
          type="text"
          maxLength={SETTING_LIMITS.title_template_chars}
          value={title}
          onChange={(e) => setDraft((d) => ({ ...d, title: e.target.value }))}
          onBlur={commit}
          className={cx(INPUT_CLASS, "mt-1 w-full")}
        />
      </label>
      {strava.daily_rollup && (
        <label className="block">
          <span className="font-mono text-xs text-white/60">DAILY_UPLINK title</span>
          <input
            type="text"
            maxLength={SETTING_LIMITS.title_template_chars}
            value={rollup}
            onChange={(e) => setDraft((d) => ({ ...d, rollup: e.target.value }))}
            onBlur={commit}
            className={cx(INPUT_CLASS, "mt-1 w-full")}
          />
        </label>
      )}
      <label className="block">
        <span className="font-mono text-xs text-white/60">Description</span>
        <textarea
          rows={3}
          maxLength={SETTING_LIMITS.description_template_chars}
          value={description}
          onChange={(e) => setDraft((d) => ({ ...d, description: e.target.value }))}
          onBlur={commit}
          className={cx(INPUT_CLASS, "mt-1 w-full resize-none")}
        />
      </label>

      <TemplateFields />

      <div
        aria-label="Preview from a sample walk"
        className="select-text rounded border border-white/10 bg-black/30 p-3 font-mono text-2xs leading-relaxed"
      >
        <div className="text-white/60">Preview · sample walk</div>
        {preview ? (
          <>
            <div className="mt-1 break-words font-bold text-white/85">{preview.title}</div>
            {strava.daily_rollup && <div className="break-words text-white/60">{preview.rollup_title}</div>}
            <div className="mt-1 whitespace-pre-wrap break-words text-white/60">{preview.description}</div>
          </>
        ) : (
          <div className="mt-1 text-white/35">…</div>
        )}
      </div>
    </div>
  );
}

/** The template fields, behind a disclosure: eighteen rows would bury the rest of the section. */
function TemplateFields() {
  const [open, setOpen] = useState(false);
  const panel = useId();
  return (
    <div className="flex flex-col gap-1">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? panel : undefined}
        onClick={() => setOpen((v) => !v)}
        className="flex w-fit items-center gap-1 font-mono text-2xs font-bold uppercase tracking-[0.15em] text-white/60 transition-colors hover:text-neon-cyan"
      >
        {open ? <ChevronDown size={12} aria-hidden /> : <ChevronRight size={12} aria-hidden />}
        Template fields
      </button>
      {open && (
        <div id={panel} className="flex flex-col gap-1">
          <dl aria-label="Template fields" className="grid grid-cols-[auto_1fr] gap-x-3 font-mono text-2xs leading-relaxed">
            {TEMPLATE_FIELDS.map((f) => (
              <div key={f.name} className="contents">
                <dt className="select-text text-cyan-300/80">{`{${f.name}}`}</dt>
                <dd className="min-w-0 break-words text-white/60">{f.about}</dd>
              </div>
            ))}
          </dl>
          <Hint>A field with no value for a walk is left out with its label and one separator.</Hint>
          <Hint>Anything else in braces stays as typed.</Hint>
          <Hint>Titles stop at {SETTING_LIMITS.title_chars} characters.</Hint>
        </div>
      )}
    </div>
  );
}

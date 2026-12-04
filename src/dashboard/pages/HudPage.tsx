import type { ReactNode } from "react";
import { ArrowDown, ArrowUp, Plus, X } from "lucide-react";
import {
  dispatch,
  type HudAnchor,
  type HudIdleMode,
  type HudMonitor,
  type HudWidget,
  type ShortcutsSnapshot,
} from "../../ipc";
import { ActionStatus } from "../../components/ActionStatus";
import { useAction } from "../../components/useAction";
import { useAppSnapshot } from "../../state/useAppState";
import { shortcutLabel } from "../../hud/shortcutLabel";
import { MODULE_WIDGETS, STAT_WIDGETS, widgetName } from "../../widgets/registry";
import { QuickProgramsPicker } from "../hud/QuickProgramsPicker";
import { Codename, GhostButton, Hint, Label, OptionPicker, Page, Panel, Waiting } from "../ui";
import { SIDE_CONTROLS, SIDE_TEXT, SideRow, SUBGRID_ROW } from "../lineup";
import { cx, post } from "../util";

const CORNERS: { anchor: HudAnchor; label: string; className: string }[] = [
  { anchor: "top_left", label: "Top left", className: "left-2 top-2" },
  { anchor: "top_right", label: "Top right", className: "right-2 top-2" },
  { anchor: "bottom_left", label: "Bottom left", className: "bottom-2 left-2" },
  { anchor: "bottom_right", label: "Bottom right", className: "bottom-2 right-2" },
];

/**
 * Every widget, in both lists: its plain line under the name, and a stat's short label on the
 * HUD ("VEL") in the right-hand column, whose header says HUD once (STYLE.md, conflicts settled).
 * The two modules show as themselves, so their column is empty.
 */
const ALL: { id: HudWidget; description: string; short: string | null }[] = [
  ...MODULE_WIDGETS.map((m) => ({ id: m.id, description: m.description, short: null })),
  ...STAT_WIDGETS.map((w) => ({ id: w.id, description: w.plain ?? "", short: w.label })),
];

const widgetInfo = (id: HudWidget) => ALL.find((w) => w.id === id);

/**
 * A widget list is one grid: its header and every row take the list's columns through subgrid
 * (`SUBGRID_ROW`), so the names, the HUD labels and the buttons each start or end at one x down the
 * list with no set widths. A row's lines are its own: the codename, then the plain line, then any
 * status line. Pinned: name | HUD label | buttons. Available: add icon | name | HUD label.
 */
const LIST_ROW = SUBGRID_ROW;

/**
 * A row's box: a subgrid's border and padding inset its columns, so the header takes the same box
 * (its border clear) to keep its columns over the rows'.
 */
const ROW_BOX = "rounded border px-2.5";

/** A widget's codename and HUD label on the row's first line, its plain line under the codename. */
function WidgetName({ id, tone, column }: { id: HudWidget; tone: string; /** The name's column; the HUD label takes the next. */ column: number }) {
  const info = widgetInfo(id);
  return (
    <>
      <span
        className={cx("min-w-0 font-mono text-xs font-bold uppercase tracking-[0.1em] [overflow-wrap:anywhere]", tone)}
        style={{ gridColumn: column, gridRow: 1 }}
      >
        <Codename text={widgetName(id)} />
      </span>
      <span
        className="justify-self-end font-mono text-2xs leading-4 font-bold tracking-[0.12em] text-white/70"
        style={{ gridColumn: column + 1, gridRow: 1 }}
        data-testid="hud-short"
      >
        {info?.short ?? ""}
      </span>
      {info?.description && (
        <span className="min-w-0 break-words font-mono text-2xs text-white/60" style={{ gridColumn: column, gridRow: 2 }}>
          {info.description}
        </span>
      )}
    </>
  );
}

/** A list's heading row, with HUD said once over the column of HUD labels; its box is the rows' (ROW_BOX). */
function ListHead({ title, hudColumn }: { title: ReactNode; hudColumn: number }) {
  return (
    <div className={cx(LIST_ROW, ROW_BOX, "mb-2 items-baseline border-transparent")}>
      <span className="min-w-0" style={{ gridColumn: hudColumn - 1 }}>
        {title}
      </span>
      <span className="justify-self-end font-mono text-2xs font-bold tracking-[0.2em] text-white/60" style={{ gridColumn: hudColumn }}>
        HUD
      </span>
    </div>
  );
}

function CornerPicker({ anchor, custom }: { anchor: HudAnchor; custom: boolean }) {
  const set = useAction();
  return (
    <div className="flex flex-col gap-1">
      <div className="relative mx-auto aspect-[16/10] w-full max-w-64 rounded-md border border-white/15 bg-white/[0.02]">
        <div className="absolute inset-x-0 bottom-0 h-3 rounded-b-md border-t border-white/10 bg-white/5" />
        {CORNERS.map((c) => {
          const active = !custom && c.anchor === anchor;
          return (
            <button
              key={c.anchor}
              type="button"
              aria-pressed={active}
              title={c.label}
              disabled={set.pending}
              onClick={() => void set.run(post({ type: "hud_set_anchor", anchor: c.anchor }))}
              className={cx(
                "absolute h-10 w-12 rounded-sm border transition-colors",
                c.className,
                c.anchor.startsWith("bottom") && "bottom-5",
                active
                  ? "border-neon-cyan bg-neon-cyan/20 shadow-[0_0_10px_rgba(0,243,255,0.4)]"
                  : "border-white/15 bg-black/40 hover:border-neon-cyan/50",
              )}
            >
              <span className="sr-only">{c.label}</span>
            </button>
          );
        })}
      </div>
      <ActionStatus pending={set.pending} error={set.error} />
    </div>
  );
}

/**
 * Where the HUD is: a corner, or where its logo was dragged to, with Reset
 * (the same as double-clicking the logo) to go back to the corner.
 */
function PlacementRow({ anchor, custom }: { anchor: HudAnchor; custom: boolean }) {
  const reset = useAction();
  const corner = CORNERS.find((c) => c.anchor === anchor)?.label ?? "Bottom right";
  return (
    <div className="flex flex-col gap-1">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="font-mono text-2xs text-white/70" aria-live="polite">
          {custom ? "Custom position" : `${corner} corner`}
        </span>
        {custom && (
          <GhostButton
            disabled={reset.pending}
            onClick={() => void reset.run(() => dispatch({ type: "hud_reset_position" }))}
          >
            Reset
          </GhostButton>
        )}
      </div>
      <ActionStatus pending={reset.pending} error={reset.error} />
      <Hint>Drag the NEON STRIDER logo to move the HUD.</Hint>
    </div>
  );
}

/** The look of one row in the HUD page's pick-one lists. */
const rowOption = (active: boolean) =>
  cx(
    "w-full rounded border px-2 py-1.5 text-left font-mono text-2xs transition-colors",
    active ? "border-neon-cyan bg-neon-cyan/15 text-neon-cyan" : "border-white/15 text-white/70 hover:border-neon-cyan/50",
  );

/** Which display the HUD sits on. Hidden when there is only one. */
function MonitorPicker({ monitors, selected }: { monitors: HudMonitor[]; selected: string | null }) {
  const set = useAction();
  if (monitors.length < 2) return null;
  // Rust says which display the HUD is on: the saved one, found by name or by
  // position, or the primary when it is gone.
  const current = monitors.find((m) => m.active);
  const active = current?.name ?? monitors.find((m) => m.is_primary)?.name ?? monitors[0].name;
  const missing = selected !== null && (!current || current.is_primary);
  return (
    <div className="flex flex-col gap-1.5">
      <Label>Display</Label>
      <OptionPicker
        label="Display"
        activation="manual"
        className="flex flex-col gap-1"
        options={monitors.map((m) => ({
          value: m.name,
          label: (
            <>
              {m.label}
              {m.is_primary && <span className="text-white/60"> (primary)</span>}
            </>
          ),
        }))}
        value={active}
        disabled={set.pending}
        onChange={(name) =>
          void set.run(
            post({ type: "hud_set_monitor", monitor: monitors.find((m) => m.name === name)?.is_primary ? null : name }),
          )
        }
        optionClassName={rowOption}
      />
      <ActionStatus pending={set.pending} error={set.error} />
      {missing && (
        <p className="font-mono text-2xs leading-relaxed text-neon-yellow/80">
          The chosen display is not connected, so the HUD sits on the primary display.
        </p>
      )}
    </div>
  );
}

/** Each mode with its one short line. */
const IDLE_MODES: { mode: HudIdleMode; label: string; line: string }[] = [
  { mode: "full", label: "Show everything", line: "the whole HUD panel" },
  { mode: "strip", label: "Shrink to a strip", line: "one slim row" },
  { mode: "hidden", label: "Hide", line: "back when your belt moves" },
];

/** "When the belt is still": the whole panel, a strip, or nothing until the belt moves. */
function IdleModePicker({ mode }: { mode: HudIdleMode }) {
  const set = useAction();
  return (
    <div className="flex flex-col gap-1.5">
      <Label>When your belt is still</Label>
      <OptionPicker
        label="When your belt is still"
        className="flex flex-col gap-1"
        options={IDLE_MODES.map((m) => ({
          value: m.mode,
          label: (
            <>
              {m.label}
              <span className="block text-white/60">{m.line}</span>
            </>
          ),
        }))}
        value={mode}
        disabled={set.pending}
        onChange={(next) => void set.run(() => dispatch({ type: "hud_set_idle_mode", mode: next }))}
        optionClassName={rowOption}
      />
      <ActionStatus pending={set.pending} error={set.error} />
      <Hint>Cards that need an answer still show.</Hint>
      <Hint>The HUD hides while your treadmill sleeps.</Hint>
    </div>
  );
}

/** The minify shortcut, changed with the rest in System -> Shortcuts. */
function MinifyShortcutNote({ shortcuts }: { shortcuts: ShortcutsSnapshot }) {
  const key = shortcutLabel(shortcuts, "toggle_minified");
  return (
    <div className="flex flex-col gap-1">
      <Label>Minify shortcut</Label>
      <Hint>{key ? `${key} shrinks the HUD to a strip and back.` : "The minify shortcut is off."}</Hint>
      <Hint>Set the key in System, CORE, Shortcuts.</Hint>
    </div>
  );
}

/** Where clicks go: through the HUD to the app under it, except on the HUD panel. */
function ClicksNote() {
  return (
    <div className="flex flex-col gap-1">
      <Label>Clicks</Label>
      <Hint>Clicks outside the HUD panel reach the app under it.</Hint>
    </div>
  );
}

/** One widget on the HUD, with its move and remove buttons and their status line under it. */
function PinnedRow({ widgets, index: i }: { widgets: HudWidget[]; index: number }) {
  const action = useAction();
  const id = widgets[i];
  const move = (by: -1 | 1) => {
    const next = [...widgets];
    const j = i + by;
    if (j < 0 || j >= next.length) return;
    [next[i], next[j]] = [next[j], next[i]];
    void action.run(post({ type: "hud_set_widgets", widgets: next }));
  };
  return (
    // The codename, its HUD label and the buttons on the first line's baseline, which the buttons'
    // padding makes as tall as they are; each icon sits on a line of text, centred on its letters,
    // so the buttons keep to that first line when the codename wraps.
    <li className={cx(LIST_ROW, ROW_BOX, "items-baseline border-white/10 bg-black/30 py-1.5")}>
      <WidgetName id={id} tone="text-neon-cyan" column={1} />
      <span className="flex items-baseline gap-1" style={{ gridColumn: 3, gridRow: 1 }}>
        <GhostButton narrow aria-label="Move up" title="Move up" disabled={i === 0 || action.pending} onClick={() => move(-1)}>
          <ArrowUp size={14} className="inline align-middle" />
        </GhostButton>
        <GhostButton narrow aria-label="Move down" title="Move down" disabled={i === widgets.length - 1 || action.pending} onClick={() => move(1)}>
          <ArrowDown size={14} className="inline align-middle" />
        </GhostButton>
        <GhostButton
          narrow
          aria-label="Remove"
          title="Remove"
          className="ml-1"
          disabled={action.pending}
          onClick={() => void action.run(post({ type: "hud_toggle_widget", widget: id }))}
        >
          <X size={14} className="inline align-middle" />
        </GhostButton>
      </span>
      <ActionStatus pending={action.pending} error={action.error} align="end" className="col-span-full mt-1" />
    </li>
  );
}

/** One widget not on the HUD: a press adds it, and a refusal shows under it. */
function AvailableRow({ id }: { id: HudWidget }) {
  const add = useAction();
  return (
    <li className={cx(LIST_ROW, "gap-y-1")}>
      <button
        type="button"
        disabled={add.pending}
        onClick={() => void add.run(post({ type: "hud_toggle_widget", widget: id }))}
        className={cx(LIST_ROW, ROW_BOX, "items-baseline border-white/10 py-1.5 text-left transition-colors hover:border-neon-cyan/50 hover:bg-neon-cyan/5")}
      >
        {/* A line of the codename's text, so the icon centres on its letters and keeps to its first
            line when the codename wraps. */}
        <span className="font-mono text-xs" style={{ gridColumn: 1, gridRow: 1 }}>
          <Plus size={14} className="inline align-middle text-white/60" />
        </span>
        <WidgetName id={id} tone="text-white/80" column={2} />
      </button>
      <ActionStatus pending={add.pending} error={add.error} className="col-span-full" />
    </li>
  );
}

export function HudPage() {
  const s = useAppSnapshot();
  if (!s) return <Waiting />;
  const { widgets, anchor, monitor } = s.hud;
  const available = ALL.filter((w) => !widgets.includes(w.id));

  return (
    <Page codename="OVERLAY_CONFIG" title="HUD">
      {/* The widget lists beside the 14rem placement column, or the column under them at the full
          width once the lists would get less than the side row's text minimum. */}
      <SideRow align="start">
        <div className={cx(SIDE_TEXT, "flex flex-col gap-3")}>
          <Panel className="p-3">
            {/* Name | HUD label | move and remove buttons, shared by the header and every row. */}
            <div className="grid grid-cols-[minmax(0,1fr)_auto_auto] gap-x-2" data-testid="hud-list-pinned">
              <ListHead
                hudColumn={2}
                title={
                  <>
                    <Label className="block">On the HUD</Label>
                    <span className="block font-mono text-2xs text-white/60">top to bottom</span>
                  </>
                }
              />
              {widgets.length === 0 ? (
                <p className="col-span-full px-1 py-3 font-mono text-xs text-white/60">
                  Nothing pinned, so the HUD is hidden. Add a widget from Available.
                </p>
              ) : (
                <ul className={cx(LIST_ROW, "gap-y-1")}>
                  {widgets.map((id, i) => (
                    <PinnedRow key={id} widgets={widgets} index={i} />
                  ))}
                </ul>
              )}
            </div>
            {/* Said once for the list: it holds for VEL and TILT wherever they sit. */}
            <Hint className="mt-2 px-1">Speed and tilt pop-ups stay hidden while VEL or TILT is on the HUD.</Hint>
          </Panel>

          {/* Under the pin order, where PROGRAMS sits: the picks fill its RUN PROGRAM rows. */}
          <Panel className="p-3">
            <QuickProgramsPicker snapshot={s} />
          </Panel>

          {available.length > 0 && (
            <Panel className="p-3">
              {/* Add icon | name | HUD label: the header's title takes the name's column. */}
              <div className="grid grid-cols-[auto_minmax(0,1fr)_auto] gap-x-2" data-testid="hud-list-available">
                <ListHead hudColumn={3} title={<Label>Available</Label>} />
                <ul className={cx(LIST_ROW, "gap-y-1")}>
                  {available.map((w) => (
                    <AvailableRow key={w.id} id={w.id} />
                  ))}
                </ul>
              </div>
            </Panel>
          )}
        </div>

        <Panel className={cx(SIDE_CONTROLS, "flex basis-56 flex-col gap-3 p-3")}>
          <Label>Corner</Label>
          <CornerPicker anchor={anchor} custom={s.hud.custom !== null} />
          <PlacementRow anchor={anchor} custom={s.hud.custom !== null} />
          <MonitorPicker monitors={s.hud_monitors} selected={monitor} />
          <IdleModePicker mode={s.hud.idle_mode} />
          <MinifyShortcutNote shortcuts={s.shortcuts} />
          <ClicksNote />
        </Panel>
      </SideRow>
    </Page>
  );
}

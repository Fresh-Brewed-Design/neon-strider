import { useEffect, useRef, useState, type ComponentType } from "react";
import { Swap } from "../components/Swap";
import { Activity, History, LayoutDashboard, ListChecks, Pin, PinOff, Settings2 } from "lucide-react";
import { toast, Toaster } from "sonner";
import { ActionStatus } from "../components/ActionStatus";
import { useAction } from "../components/useAction";
import { subscribeAppSnapshot, useAppState } from "../state/useAppState";
import { useTreadmillStore } from "../store/treadmillStore";
import { ConfirmDialog } from "./ConfirmDialog";
import { GuidedPinMarker } from "./guided/GuidedPinMarker";
import { leavePage } from "./leavePage";
import { SUBGRID_ROW } from "./lineup";
import { LinkControl } from "./link/LinkControl";
import { readPref, writePref } from "./localPrefs";
import { scrollToPart, subscribePageJump, type DashboardPage } from "./pageJump";
import { cx, post } from "./util";
import { LivePage } from "./pages/LivePage";
import { ProgramsPage } from "./pages/ProgramsPage";
import { HistoryPage } from "./pages/HistoryPage";
import { HudPage } from "./pages/HudPage";
import { SystemPage } from "./pages/SystemPage";
import { CalibrateOffer } from "./system/calibration/CalibrateOffer";
import { STRAVA_TOAST_ID, stravaOnScreen } from "./system/strava/onScreen";
import { showSystemSection } from "./system/systemTabs";
import { UpdateDot } from "./system/updates/UpdateDot";
import { showUpdateBadge } from "./system/updates/updates";
import { WhatsNewDialog } from "./system/updates/WhatsNewDialog";

type PageId = DashboardPage;

const PAGES: { id: PageId; label: string; Icon: ComponentType<{ size?: number }>; Page: ComponentType }[] = [
  { id: "live", label: "Live", Icon: Activity, Page: LivePage },
  { id: "programs", label: "Programs", Icon: ListChecks, Page: ProgramsPage },
  { id: "history", label: "History", Icon: History, Page: HistoryPage },
  { id: "hud", label: "HUD", Icon: LayoutDashboard, Page: HudPage },
  { id: "system", label: "System", Icon: Settings2, Page: SystemPage },
];

const PAGE_KEY = "dashboard.page";
/** The last HUD "open the notes" request this dashboard followed (`update.show_notes_at_ms`). */
const NOTES_SHOWN_KEY = "dashboard.updateNotesShownAt";

function readPage(): PageId {
  const saved = readPref(PAGE_KEY);
  return PAGES.find((p) => p.id === saved)?.id ?? "live";
}

/**
 * Raises a toast for results that land while their button may be off screen
 * (auto-sync failing in the background). The inline message stays where the
 * button is; this is the supplement, so it stays quiet while System -> Strava
 * shows (the line is under AUTO-SYNC there).
 */
function BackgroundToasts() {
  const result = useAppState((s) => s.strava.last_result);
  const seen = useRef<number | null | undefined>(undefined);
  useEffect(() => {
    const at = result?.at_ms ?? null;
    if (seen.current === undefined) {
      seen.current = at;
      return;
    }
    if (at === seen.current) return;
    seen.current = at;
    if (result && !result.ok && !stravaOnScreen()) toast.error(result.message, { id: STRAVA_TOAST_ID, duration: 8000 });
  }, [result]);
  return null;
}

/** The tray popup: a nav rail on the left, the chosen page on the right. */

/** A row of the rail's grid, or a group of its rows: it takes the rail's columns (icon | label). */
const RAIL_ROW = SUBGRID_ROW;

/** The rail's pin button, off and on. */
const PIN_WORDS = ["Pin open", "Pinned"];
export function DashboardApp() {
  const pinned = useAppState((s) => s.hud.dashboard_pinned) ?? false;
  const pin = useAction();
  const [page, setPage] = useState<PageId>(readPage);
  const Current = PAGES.find((p) => p.id === page)?.Page ?? LivePage;

  const updateBadge = useAppState((s) => showUpdateBadge(s.update)) ?? false;

  const openPage = (id: PageId) => {
    setPage(id);
    writePref(PAGE_KEY, id);
  };
  const openCalibration = () =>
    leavePage(() => {
      openPage("system");
      showSystemSection("sys-calibration");
    });

  // ECHO's "Open in Programs" on a History row: show the Programs page, where the editor opens it.
  useEffect(
    () =>
      useTreadmillStore.subscribe((st, prev) => {
        if (st.programRequest === null || st.programRequest === prev.programRequest) return;
        writePref(PAGE_KEY, "programs");
        setPage("programs");
      }),
    [],
  );

  // A link inside a page that opens another page (System, Desk's link to the HUD page's programs, the HUD
  // page's link to System's Shortcuts). A System section opens on its tab.
  useEffect(
    () =>
      subscribePageJump((id, partId) =>
        leavePage(() => {
          useTreadmillStore.getState().clearProgramRequest();
          writePref(PAGE_KEY, id);
          setPage(id);
          if (partId && id === "system") showSystemSection(partId);
          else if (partId) scrollToPart(partId);
        }),
      ),
    [],
  );

  // NOTES on the HUD's update card: open System, CORE, Updates on the notes, once per request.
  useEffect(
    () =>
      subscribeAppSnapshot((s) => {
        const at = s.update.show_notes_at_ms;
        if (at === null || String(at) === readPref(NOTES_SHOWN_KEY)) return;
        writePref(NOTES_SHOWN_KEY, String(at));
        leavePage(() => {
          writePref(PAGE_KEY, "system");
          setPage("system");
          showSystemSection("sys-updates");
        });
      }),
    [],
  );

  return (
    // fixed inset-0, not w-screen/h-screen: the window's own box under any zoom, so at a large
    // Windows text size the root (the container index.css sizes the layout by) is never wider.
    <div className="dash-root fixed inset-0 flex overflow-hidden bg-[#050505] text-white select-none">
      <div className="crt-overlay" />
      {/* The rail is one grid (icon | label) whose rows are the page links, the pin and
          the link: every item takes its columns through subgrid, so each label starts at one x
          whatever its icon's size, and the link's plain line sits under its label. */}
      <nav
        className="dash-rail grid w-40 shrink-0 grid-cols-[auto_minmax(0,1fr)] grid-rows-[auto_auto_1fr_auto] gap-x-3 border-r border-neon-cyan/15 bg-black/50"
        aria-label="Sections"
        data-testid="rail"
      >
        <div className="dash-rail-logo col-span-full row-start-1 px-4 pb-4 pt-4" data-tauri-drag-region>
          <div className="font-digital text-sm font-black tracking-[0.25em] text-neon-cyan" data-tauri-drag-region>
            N<span className="dash-rail-text">EON</span>
          </div>
          <div className="font-digital text-sm font-black tracking-[0.25em] text-neon-magenta" data-tauri-drag-region>
            S<span className="dash-rail-text">TRIDER</span>
          </div>
        </div>

        <ul className={cx(RAIL_ROW, "dash-rail-list row-start-2 gap-y-1 px-2")}>
          {PAGES.map(({ id, label, Icon }) => {
            const active = id === page;
            return (
              <li key={id} className={RAIL_ROW}>
                <button
                  type="button"
                  aria-current={active ? "page" : undefined}
                  title={label}
                  onClick={() =>
                    leavePage(() => {
                      useTreadmillStore.getState().clearProgramRequest();
                      openPage(id);
                    })
                  }
                  className={cx(
                    RAIL_ROW,
                    "dash-rail-item relative items-center rounded px-3 py-2.5 text-left transition-colors",
                    active ? "bg-neon-cyan/10 text-neon-cyan" : "text-white/55 hover:bg-white/5 hover:text-white",
                  )}
                >
                  {active && <span className="absolute inset-y-1.5 left-0 w-0.5 rounded bg-neon-cyan shadow-[0_0_8px_#00f3ff]" />}
                  <Icon size={16} />
                  {/* The label's cell is named, so the update dot can share it: placed by itself, the
                      label would give the dot its cell and drop to a line of its own. */}
                  <span className="dash-rail-text col-start-2 row-start-1 font-mono text-xs font-bold uppercase tracking-[0.2em]">{label}</span>
                  {/* On the label's line at its end; the labels are short words, so the dot never meets one. */}
                  {id === "system" && updateBadge && <UpdateDot className="dash-rail-dot col-start-2 row-start-1 justify-self-end" />}
                </button>
              </li>
            );
          })}
        </ul>

        <div className={cx(RAIL_ROW, "dash-rail-foot row-start-4 gap-y-1 border-t border-white/5 p-2")}>
          <div className="dash-wide-only col-span-full empty:hidden">
            <GuidedPinMarker onOpen={openCalibration} />
          </div>
          <button
            type="button"
            aria-pressed={pinned}
            disabled={pin.pending}
            onClick={() => void pin.run(post({ type: "dashboard_set_pinned", pinned: !pinned }))}
            title={pinned ? "Close the dashboard when it loses focus" : "Keep the dashboard open when it loses focus"}
            className={cx(
              RAIL_ROW,
              "dash-rail-item items-center rounded px-2.5 py-2 text-left transition-colors hover:bg-white/5",
              pinned ? "text-neon-cyan" : "text-white/60",
            )}
          >
            {pinned ? <Pin size={14} /> : <PinOff size={14} />}
            <span className="dash-rail-text font-mono text-2xs font-bold uppercase tracking-[0.18em]">
              <Swap shown={pinned ? PIN_WORDS[1] : PIN_WORDS[0]} all={PIN_WORDS} align="start" glitch />
            </span>
          </button>
          {/* The icon-only rail has no room for a sentence: there the line shows beside it, under the page. */}
          <div className="dash-wide-only col-span-full empty:hidden">
            <ActionStatus error={pin.error} className="px-1" />
          </div>
          <LinkControl />
        </div>
      </nav>

      <main className="flex min-w-0 flex-1 flex-col">
        {/* With the rail at icons only, the guided task's marker sits over the page instead. */}
        <div className="dash-compact-only shrink-0 px-3 pt-2">
          <GuidedPinMarker onOpen={openCalibration} />
        </div>
        {/* The first-connect calibration offer heads every page but System, where calibration
            lives, and Live, which shows it under the controls so they never move. */}
        {page !== "system" && page !== "live" && <CalibrateOffer className="mx-5 mt-4" onCalibrate={openCalibration} />}
        <div className="min-h-0 flex-1">{page === "live" ? <LivePage onCalibrate={openCalibration} /> : <Current />}</div>
        {/* With the rail at icons only, a refused pin shows at the page's foot, beside the pin button. */}
        <div className="dash-compact-only shrink-0 px-3 pb-2">
          <ActionStatus error={pin.error} />
        </div>
      </main>

      {/* Toasts use the mono face like every other body line (style rule 18). */}
      <Toaster position="bottom-right" theme="dark" expand={false} richColors toastOptions={{ className: "font-mono text-xs" }} />
      <BackgroundToasts />
      <WhatsNewDialog />
      <ConfirmDialog />
    </div>
  );
}

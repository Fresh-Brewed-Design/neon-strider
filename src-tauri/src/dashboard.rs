//! The dashboard window: a tray popup that opens where the user last left it
//! (or bottom-right of the primary display; on macOS it drops down from the
//! menu bar icon each time, `platform::MENU_BAR_APP`) and closes when it loses focus,
//! unless pinned: by the user (`Pin open`) or by a guided task
//! (`guided_task.rs`), which also keeps it on top.
//!
//! The window lives as long as the app (#523). It is built hidden a few
//! seconds after startup (`build_hidden_later`); closing it (a blur, close to
//! tray, a guided task ending) hides it (`hide_dashboard`), and an open shows
//! it again (`show_dashboard`). While hidden its page is unmounted and Rust
//! sends it no snapshots (`snapshot/frame.rs`). An open places the window,
//! asks the page to mount afresh on the current state (`EVENT_SHOW`), and
//! shows the window once the page says it is ready (`page_ready`, from
//! `src/dashboard/windowLife.ts`), so it never shows what it held last time.

use crate::{persistence, placement};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::{Emitter, EventTarget, Manager};

pub(crate) const DASHBOARD_LABEL: &str = "main";
/// Settings key (JSON, see `placement::SavedPosition`) for where the dashboard was.
const KEY_DASHBOARD_POSITION: &str = "dashboard_position";
/// The size the dashboard's layout is designed at (`/dashboard-preview.html`).
const DASHBOARD_SIZE: (f64, f64) = (760.0, 600.0);
/// Gap from the primary display's right and bottom edges when there is no
/// saved spot, logical px (the bottom one clears the taskbar).
const DEFAULT_MARGIN: (f64, f64) = (20.0, 60.0);
/// Below the menu bar, and in from the display's edges, for the macOS
/// dropdown, points (the gap macOS leaves under its own menu bar extras).
const MENU_BAR_GAP: i32 = 6;
const MENU_BAR_MARGIN: i32 = 8;
/// Quiet time after the last move event before the position is saved.
/// Windows sends a move event per frame while dragging; half a second after the
/// last one the drag is over, so a drag is one write.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);
/// Move events for this long after we placed the window ourselves are ours, not
/// the user's drag, and are not saved.
/// The moves Windows reports after a `set_position` arrive within a few frames;
/// 800 ms covers a slow repaint and is shorter than a deliberate drag.
const PLACE_GRACE: Duration = Duration::from_millis(800);
/// A focus loss this soon after opening is part of opening (the tray click
/// that opened it), not the user leaving.
/// The tray click's focus change lands within a few hundred ms; a second covers
/// a busy PC and is shorter than any real look away.
const OPEN_GRACE: Duration = Duration::from_millis(1000);
/// How long after startup the hidden dashboard is built. Building it starts a
/// WebView2 renderer and loads the page, a few hundred ms of CPU; the HUD's
/// window and the first link attempt start in the first second or two and go
/// first. An open before then builds the window itself, as every open did
/// before #523.
const BUILD_HIDDEN_AFTER: Duration = Duration::from_secs(3);
/// How long an open waits for the page to say it is ready before the window
/// shows anyway. From the request to shown, the page's refresh and mount took
/// 40 to 130 ms in a dev build (#523), which loads slower than a release one;
/// 400 ms covers a busy PC several times over and still shows sooner than
/// building the window, the open it replaces (shown 140 to 240 ms, painted 480
/// to 760 ms in the same dev build).
const READY_TIMEOUT: Duration = Duration::from_millis(400);

/// Rust's events to the dashboard page (`src/dashboard/windowLife.ts`).
const EVENT_SHOW: &str = "dashboard-show";
const EVENT_REVEALED: &str = "dashboard-revealed";
const EVENT_HIDDEN: &str = "dashboard-hidden";

static PLACED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static OPENED_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// The open being timed for the log (#523), until the page reports its first paint.
static OPEN_TIMING: Mutex<Option<OpenTiming>> = Mutex::new(None);
/// The open waiting for the page to be ready.
static PENDING_SHOW: Mutex<Option<PendingShow>> = Mutex::new(None);
/// Numbers each open's show request (0 is the page's "loaded", no open).
static NEXT_SHOW: AtomicU32 = AtomicU32::new(1);
/// The page has loaded and follows show requests (`page_ready` with 0).
static PAGE_LISTENING: AtomicBool = AtomicBool::new(false);
/// A window is being built; an open meanwhile waits in `OPEN_AFTER_BUILD`.
static BUILDING: AtomicBool = AtomicBool::new(false);
static OPEN_AFTER_BUILD: Mutex<Option<PendingShow>> = Mutex::new(None);
/// The page missed a ready: destroy the window at its next close, so the next
/// open builds it afresh (a crashed or stuck page heals as it did when every
/// close destroyed the window).
static REBUILD_ON_HIDE: AtomicBool = AtomicBool::new(false);
/// When the dashboard last closed, and when the tray icon was last pressed
/// (`tray_click_opens`).
static CLOSED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static TRAY_PRESSED_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// Latest move not yet saved: (x, y, when). Taken together with the scheduled
/// flag's clearing, so a move arriving mid-save starts a new save.
static PENDING: Mutex<Option<(i32, i32, Instant)>> = Mutex::new(None);
static SAVE_SCHEDULED: AtomicBool = AtomicBool::new(false);

/// What asked for the dashboard, named in the open-time log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenFrom {
    TrayClick,
    TrayMenu,
    SecondLaunch,
    HudConnect,
    HudUpdateNotes,
    WhatsNewAtStartup,
    GuidedTask,
}

impl OpenFrom {
    fn words(self) -> &'static str {
        match self {
            OpenFrom::TrayClick => "tray click",
            OpenFrom::TrayMenu => "tray menu",
            OpenFrom::SecondLaunch => "second launch",
            OpenFrom::HudConnect => "HUD connect",
            OpenFrom::HudUpdateNotes => "HUD update notes",
            OpenFrom::WhatsNewAtStartup => "What's new at startup",
            OpenFrom::GuidedTask => "guided task",
        }
    }
}

/// Whether an open built the window or showed the hidden one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenKind {
    ColdSpawn,
    Reuse,
}

impl OpenKind {
    fn words(self) -> &'static str {
        match self {
            OpenKind::ColdSpawn => "cold spawn",
            OpenKind::Reuse => "reuse",
        }
    }
}

/// One open, from the request to the page's first paint.
#[derive(Debug, Clone, Copy)]
struct OpenTiming {
    asked: Instant,
    kind: OpenKind,
    shown: Instant,
}

/// An open on its way to the screen.
#[derive(Debug, Clone, Copy)]
struct PendingShow {
    show: u32,
    asked: Instant,
    from: OpenFrom,
    kind: OpenKind,
}

/// The payload of `EVENT_SHOW`: the number `page_ready` answers with.
#[derive(Clone, Serialize)]
struct ShowRequest {
    show: u32,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whole milliseconds from `from` to `to`.
fn ms_between(from: Instant, to: Instant) -> u128 {
    to.saturating_duration_since(from).as_millis()
}

/// The window is on screen: log the time since the request.
fn note_shown(open: PendingShow) {
    let now = Instant::now();
    log::info!(
        "Dashboard shown {} ms after the open request ({}, {})",
        ms_between(open.asked, now),
        open.kind.words(),
        open.from.words()
    );
    *lock(&OPEN_TIMING) = Some(OpenTiming {
        asked: open.asked,
        kind: open.kind,
        shown: now,
    });
}

/// The page painted its first frame after a show (`Command::DashboardPainted`):
/// log it once per open. A report with no open being timed is ignored.
pub(crate) fn note_painted() {
    let Some(timing) = lock(&OPEN_TIMING).take() else {
        return;
    };
    let now = Instant::now();
    log::info!(
        "Dashboard painted {} ms after the open request ({} ms after shown, {})",
        ms_between(timing.asked, now),
        ms_between(timing.shown, now),
        timing.kind.words()
    );
}

fn to_page() -> EventTarget {
    EventTarget::webview_window(DASHBOARD_LABEL)
}

/// Open (or focus) the dashboard window.
pub(crate) fn show_dashboard(app: &tauri::AppHandle, from: OpenFrom) {
    let asked = Instant::now();
    let Some(window) = app.get_webview_window(DASHBOARD_LABEL) else {
        build_and_show(app, asked, from);
        return;
    };
    // Reopening a hidden window is "opening" too: the click that asked for it
    // (a HUD button, the tray) can still steal focus back, and that blur must
    // not hide the window again before it was seen.
    *lock(&OPENED_AT) = Some(Instant::now());
    if window.is_visible().unwrap_or(false) {
        // Open already (pinned, or a blur that did not close it): to the front.
        let _ = window.set_focus();
        return;
    }
    // Placed while hidden, so a monitor change or a saved spot counts at every
    // open; our own moves are not a drag (`PLACE_GRACE`).
    crate::snapshot::refresh_monitors(app);
    *lock(&PLACED_AT) = Some(Instant::now());
    place(app, &window);
    let open = PendingShow {
        show: NEXT_SHOW.fetch_add(1, Ordering::SeqCst),
        asked,
        from,
        kind: OpenKind::Reuse,
    };
    if !PAGE_LISTENING.load(Ordering::SeqCst) {
        // The page is still loading (the window was built moments ago): show
        // it now, as a newly built window shows; it paints once loaded.
        reveal(app, &window, open);
        return;
    }
    *lock(&PENDING_SHOW) = Some(open);
    crate::platform::set_webview_visible(&window, true);
    if let Err(e) = app.emit_to(to_page(), EVENT_SHOW, ShowRequest { show: open.show }) {
        log::warn!("Dashboard show request not sent: {}", e);
        if let Some(open) = take_pending(Some(open.show)) {
            reveal(app, &window, open);
        }
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(READY_TIMEOUT);
        let Some(open) = take_pending(Some(open.show)) else {
            return;
        };
        log::warn!(
            "Dashboard page not ready {} ms after the open request; showing it anyway, and building it afresh at its next close",
            READY_TIMEOUT.as_millis()
        );
        REBUILD_ON_HIDE.store(true, Ordering::SeqCst);
        if let Some(window) = app.get_webview_window(DASHBOARD_LABEL) {
            reveal(&app, &window, open);
        }
    });
}

/// The pending open, taken if it is `show` (any one for None).
fn take_pending(show: Option<u32>) -> Option<PendingShow> {
    let mut pending = lock(&PENDING_SHOW);
    match *pending {
        Some(p) if show.is_none_or(|s| s == p.show) => pending.take(),
        _ => None,
    }
}

/// The page is ready for show request `show` (`Command::DashboardReady`):
/// show the window. 0 is the page saying it has loaded and follows show
/// requests; an open still waiting then shows too.
pub(crate) fn page_ready(app: &tauri::AppHandle, show: u32) {
    let open = if show == 0 {
        PAGE_LISTENING.store(true, Ordering::SeqCst);
        log::debug!("Dashboard page loaded");
        take_pending(None)
    } else {
        take_pending(Some(show))
    };
    if let (Some(open), Some(window)) = (open, app.get_webview_window(DASHBOARD_LABEL)) {
        reveal(app, &window, open);
    }
}

/// Put the placed, ready window on screen and give it focus.
fn reveal(app: &tauri::AppHandle, window: &tauri::WebviewWindow, open: PendingShow) {
    crate::platform::set_webview_visible(window, true);
    *lock(&OPENED_AT) = Some(Instant::now());
    let _ = window.show();
    let _ = window.set_focus();
    note_shown(open);
    let _ = app.emit_to(to_page(), EVENT_REVEALED, ());
}

/// No window yet: build one and show it at once, as every open did before #523.
fn build_and_show(app: &tauri::AppHandle, asked: Instant, from: OpenFrom) {
    let open = PendingShow {
        show: 0,
        asked,
        from,
        kind: OpenKind::ColdSpawn,
    };
    // Stamped before `build()` as well as after it. Called off the main thread
    // (a HUD button, the startup "What's new"), the main thread handles the new
    // window's events while `build()` waits, and a focus loss then would find
    // the previous open's stamp and close the window before it was seen.
    *lock(&OPENED_AT) = Some(Instant::now());
    if BUILDING.swap(true, Ordering::SeqCst) {
        // The hidden one is being built: it shows once built.
        *lock(&OPEN_AFTER_BUILD) = Some(open);
        return;
    }
    let built = build(app, "for an open");
    BUILDING.store(false, Ordering::SeqCst);
    let Some(w) = built else {
        // Built meanwhile by `build_hidden_later` after all: show that one.
        if app.get_webview_window(DASHBOARD_LABEL).is_some() {
            show_dashboard(app, from);
        }
        return;
    };
    crate::snapshot::refresh_monitors(app);
    *lock(&PLACED_AT) = Some(Instant::now());
    place(app, &w);
    reveal(app, &w, open);
}

/// Build the dashboard window, hidden.
fn build(app: &tauri::AppHandle, why: &str) -> Option<tauri::WebviewWindow> {
    log::info!("Building the dashboard window ({})", why);
    PAGE_LISTENING.store(false, Ordering::SeqCst);
    let (width, height) = DASHBOARD_SIZE;
    let built = tauri::WebviewWindowBuilder::new(
        app,
        DASHBOARD_LABEL,
        tauri::WebviewUrl::App("index.html".into()),
    )
    .title("NEON STRIDER")
    .inner_size(width, height)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build();
    match built {
        Ok(w) => {
            crate::platform::prepare_popup_window(&w);
            Some(w)
        }
        Err(e) => {
            log::warn!("Dashboard window not created: {}", e);
            None
        }
    }
}

/// Build the dashboard hidden, `BUILD_HIDDEN_AFTER` from now, so the first
/// open only shows it. Call once, at startup.
pub(crate) fn build_hidden_later(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(BUILD_HIDDEN_AFTER).await;
        if app.get_webview_window(DASHBOARD_LABEL).is_some()
            || BUILDING.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let built = build(&app, "hidden, for the first open");
        BUILDING.store(false, Ordering::SeqCst);
        let Some(w) = built else {
            return;
        };
        crate::platform::set_webview_visible(&w, false);
        // An open that came while it was being built.
        if let Some(open) = lock(&OPEN_AFTER_BUILD).take() {
            crate::snapshot::refresh_monitors(&app);
            *lock(&PLACED_AT) = Some(Instant::now());
            place(&app, &w);
            reveal(&app, &w, open);
        }
    });
}

/// Close the dashboard: hide it for the next open (#523). An open still on
/// its way is called off.
pub(crate) fn hide_dashboard(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window(DASHBOARD_LABEL) else {
        return;
    };
    let pending = lock(&PENDING_SHOW).take();
    let shown = window.is_visible().unwrap_or(true);
    if !shown && pending.is_none() {
        // Hidden already (a blur's close, then close to tray).
        return;
    }
    if shown {
        *lock(&CLOSED_AT) = Some(Instant::now());
    }
    if REBUILD_ON_HIDE.swap(false, Ordering::SeqCst) {
        log::info!("Dashboard closed; destroyed so the next open builds it afresh");
        PAGE_LISTENING.store(false, Ordering::SeqCst);
        let _ = window.destroy();
        return;
    }
    let _ = window.hide();
    crate::platform::set_webview_visible(&window, false);
    let _ = app.emit_to(to_page(), EVENT_HIDDEN, ());
    log::debug!("Dashboard hidden");
}

// ---- The tray icon's click ----

/// A close this long before the tray press, or later, was the press's own: the
/// press took the dashboard's focus, and the blur and the press reach the app
/// in either order, a frame or two apart (both come from one mouse press; the
/// debug line in `tray_release_opens` logs the gap). A deliberate press to open
/// it again needs the pointer moved to the icon first, which takes longer.
const PRESS_RACE: Duration = Duration::from_millis(150);
/// With no press seen for a release, a close this soon before it was the
/// click's own (the rule before #523): the blur lands within a few frames, and
/// 300 ms is shorter than a deliberate second click.
const RELEASE_DEBOUNCE: Duration = Duration::from_millis(300);
/// A press longer ago than this is not the one a release ends.
const PRESS_MAX: Duration = Duration::from_secs(10);

/// The left button went down on the tray icon.
pub(crate) fn note_tray_press() {
    *lock(&TRAY_PRESSED_AT) = Some(Instant::now());
}

/// The left button came up on the tray icon: whether it opens the dashboard.
pub(crate) fn tray_release_opens() -> bool {
    let press = lock(&TRAY_PRESSED_AT).take();
    let closed = *lock(&CLOSED_AT);
    if let (Some(p), Some(c)) = (press, closed) {
        // Signed: negative when the close came before the press.
        let gap = if c >= p {
            ms_between(p, c) as i128
        } else {
            -(ms_between(c, p) as i128)
        };
        log::debug!("Tray click: last close {} ms after the press", gap);
    }
    tray_click_opens(press, Instant::now(), closed)
}

/// The tray click rule (#523): a click opens the dashboard unless that same
/// click closed it. Pressing the icon takes the focus from an open dashboard,
/// which closes on the blur; the release then must not open it again, so a
/// click on the icon while the dashboard shows closes it. Any other click
/// opens it, however soon after a close, so no deliberate click is lost.
/// `press` is the button going down for this release, `closed` the last close.
pub(crate) fn tray_click_opens(
    press: Option<Instant>,
    release: Instant,
    closed: Option<Instant>,
) -> bool {
    let Some(closed) = closed.filter(|c| *c <= release) else {
        return true;
    };
    let press = press.filter(|p| *p <= release && release.duration_since(*p) <= PRESS_MAX);
    match press {
        // Closed by the press (or in the moment before it reached the app).
        Some(press) => closed + PRESS_RACE < press,
        None => release.duration_since(closed) >= RELEASE_DEBOUNCE,
    }
}

/// Where the user last left it, if that spot is still on a screen; otherwise
/// bottom-right of the primary display, like a tray popup. In the macOS menu
/// bar, under the icon.
fn place(app: &tauri::AppHandle, w: &tauri::WebviewWindow) {
    let monitors = crate::display::current_monitors(app);
    if crate::platform::MENU_BAR_APP {
        place_below_menu_bar_icon(app, w, &monitors);
        return;
    }
    let restored = persistence::read_setting(app, KEY_DASHBOARD_POSITION)
        .and_then(|raw| placement::parse_saved_position(&raw))
        .and_then(|saved| placement::resolve_dashboard_position(&saved, DASHBOARD_SIZE, &monitors));

    if let Some((x, y)) = restored {
        log::debug!("Restoring dashboard position ({}, {})", x, y);
        let pos = tauri::PhysicalPosition::new(x, y);
        let _ = w.set_position(pos);
        // Crossing to a monitor with another scale makes Windows resize and
        // nudge the window; the second call lands it exactly.
        let _ = w.set_position(pos);
        return;
    }
    // The primary first: the current monitor can be unreliable this early.
    let monitor = w
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| w.current_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        let size = monitor.size().to_logical::<f64>(scale);
        let pos = monitor.position().to_logical::<f64>(scale);
        let x = pos.x + size.width - DASHBOARD_SIZE.0 - DEFAULT_MARGIN.0;
        let y = pos.y + size.height - DASHBOARD_SIZE.1 - DEFAULT_MARGIN.1;
        let _ = w.set_position(tauri::LogicalPosition::new(x, y));
    }
}

/// Drop down from the menu bar icon, or from the top-right of the primary
/// display if the icon can't be found.
fn place_below_menu_bar_icon(
    app: &tauri::AppHandle,
    w: &tauri::WebviewWindow,
    monitors: &[placement::MonitorGeom],
) {
    let cursor_x = crate::platform::cursor_position().map(|(x, _)| x);
    let icon_x = crate::display::tray_icon_center_x(app, cursor_x).or_else(|| {
        monitors
            .iter()
            .find(|m| m.is_primary)
            .map(|m| m.work.x + m.work.w)
    });
    let size = (DASHBOARD_SIZE.0 as i32, DASHBOARD_SIZE.1 as i32);
    let spot = icon_x.and_then(|x| {
        placement::below_menu_bar_icon(x, size, MENU_BAR_GAP, MENU_BAR_MARGIN, monitors)
    });
    if let Some((x, y)) = spot {
        log::debug!("Dashboard below the menu bar icon at ({}, {})", x, y);
        let _ = w.set_position(crate::display::position(x, y));
    }
}

/// The dashboard lost focus. Returns whether it should close now: not while
/// pinned, and not within `OPEN_GRACE` of opening.
pub(crate) fn should_close_on_blur(app: &tauri::AppHandle) -> bool {
    let fresh = lock(&OPENED_AT).is_some_and(|t| t.elapsed() < OPEN_GRACE);
    if persistence::is_window_pinned(app) {
        log::debug!("Main window blurred but pinned. Keeping.");
        false
    } else if crate::guided_task::pinned() {
        log::debug!("Main window blurred during a guided task. Keeping.");
        false
    } else if fresh {
        log::debug!("Main window blurred while opening. Keeping.");
        false
    } else {
        log::debug!("Main window blurred. Hiding tray menu.");
        true
    }
}

/// A guided task pinned or unpinned the dashboard. Pinned: it shows and stays
/// on top. Unpinned: a dashboard the user has left (no focus, no `Pin open`)
/// closes the way a blur would have closed it, since no blur is coming to do
/// it; one still in use stays until its next blur.
pub(crate) fn on_guided_pin_changed(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window(DASHBOARD_LABEL) else {
        return;
    };
    let shown = window.is_visible().unwrap_or(true);
    if crate::guided_task::pinned() {
        let _ = window.set_always_on_top(true);
        if !shown {
            show_dashboard(app, OpenFrom::GuidedTask);
        }
        return;
    }
    let focused = window.is_focused().unwrap_or(true);
    if shown && !focused && !persistence::is_window_pinned(app) {
        log::debug!("Guided task over and the dashboard has no focus. Hiding.");
        hide_dashboard(app);
    }
}

/// Called for every move event of the dashboard. A drag fires them continuously,
/// so only the latest position is kept and written once it has been still for
/// `SAVE_DEBOUNCE`. The write happens even if the window is destroyed
/// meanwhile (it closes on blur), because the position comes from the event.
pub(crate) fn dashboard_moved(app: &tauri::AppHandle, x: i32, y: i32) {
    // A menu bar dropdown always opens under its icon; a drag lasts while it's open.
    if crate::platform::MENU_BAR_APP {
        return;
    }
    let ours = lock(&PLACED_AT).is_some_and(|t| t.elapsed() < PLACE_GRACE);
    if ours {
        return;
    }
    *lock(&PENDING) = Some((x, y, Instant::now()));
    if SAVE_SCHEDULED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(SAVE_DEBOUNCE);
        let due = {
            let mut pending = lock(&PENDING);
            match *pending {
                Some((x, y, at)) if at.elapsed() >= SAVE_DEBOUNCE => {
                    *pending = None;
                    SAVE_SCHEDULED.store(false, Ordering::SeqCst);
                    Some((x, y))
                }
                // Still moving: wait another round.
                Some(_) => None,
                None => {
                    SAVE_SCHEDULED.store(false, Ordering::SeqCst);
                    return;
                }
            }
        };
        if let Some((x, y)) = due {
            save_position(&app, x, y);
            return;
        }
    });
}

fn save_position(app: &tauri::AppHandle, x: i32, y: i32) {
    let monitors = crate::display::current_monitors(app);
    let Some(saved) = placement::save_position(x, y, &monitors) else {
        // Minimised windows report (-32000, -32000); nothing worth remembering.
        log::debug!(
            "Dashboard at ({}, {}) is on no monitor; position not saved",
            x,
            y
        );
        return;
    };
    let Ok(json) = serde_json::to_string(&saved) else {
        return;
    };
    match persistence::write_setting(app, KEY_DASHBOARD_POSITION, &json) {
        Ok(()) => log::debug!("Saved dashboard position {}", json),
        Err(e) => log::warn!("Failed to save dashboard position: {}", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_click_with_the_dashboard_closed_opens_it() {
        let t = Instant::now();
        assert!(tray_click_opens(Some(t), t + ms(80), None));
        assert!(tray_click_opens(Some(t + ms(5000)), t + ms(5090), Some(t)));
    }

    #[test]
    fn the_click_that_closed_the_dashboard_does_not_open_it_again() {
        let t = Instant::now();
        // The blur reached the app after the press...
        assert!(!tray_click_opens(Some(t), t + ms(90), Some(t + ms(4))));
        // ...or just before it.
        assert!(!tray_click_opens(Some(t + ms(20)), t + ms(110), Some(t)));
        // A slow press: the release comes long after the close.
        assert!(!tray_click_opens(Some(t), t + ms(1500), Some(t + ms(10))));
    }

    #[test]
    fn a_quick_click_after_a_close_elsewhere_is_not_lost() {
        let t = Instant::now();
        // Closed by a click on another window; the icon pressed 200 ms later.
        // The rule before #523 (300 ms after any close) dropped this click.
        assert!(tray_click_opens(Some(t + ms(200)), t + ms(260), Some(t)));
    }

    #[test]
    fn with_no_press_seen_a_close_just_before_the_release_wins() {
        let t = Instant::now();
        assert!(!tray_click_opens(None, t + ms(100), Some(t)));
        assert!(tray_click_opens(None, t + ms(400), Some(t)));
        // A press from long ago is not this click's.
        let stale = Some(t);
        let closed = Some(t + ms(10_900));
        assert!(!tray_click_opens(stale, t + ms(11_000), closed));
    }
}

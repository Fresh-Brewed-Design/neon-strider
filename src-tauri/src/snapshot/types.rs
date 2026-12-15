//! The IPC types: the `AppSnapshot` every window reads and the `Command` every
//! window sends. ts-rs exports them to `src/ipc/bindings/`, doc comments
//! included, so the `///` text here is part of the generated TypeScript.

use super::{
    CallsSnapshot, DeskSync, LightsOutSnapshot, MaintenanceBasis, MaintenanceSnapshot,
    OdometerSnapshot, PcWalkShare, SeatedSnapshot, WalkAwaySnapshot, WallClock, WeeklySummary,
};
use crate::link::{LastError, LinkState};
use crate::placement;
use crate::programs::{ActiveProgram, Program};
use crate::protocol::MachineStatus;
use crate::strava_status::{StravaActivity, StravaHint};
use serde::{Deserialize, Serialize};

// Fields are grouped by feature under `// ---- ... ----` markers: a new field
// goes at the end of its feature's group, or in a new group at the end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct AppSnapshot {
    // ---- The treadmill and the walk ----
    pub connection: ConnectionSnapshot,
    pub deck: DeckSnapshot,
    pub session: SessionSnapshot,
    /// VELOCITY's spark chart (#362, `speed_trace.rs`): the belt's speed in
    /// km/h over the last 10 minutes, one point per 5 s, oldest first, always
    /// a full window; `None` is a step with the link down or no walk open.
    /// Empty while the window holds no speed, so there is no chart. Hot: it
    /// moves every 5 s while walking.
    pub speed_trace: Vec<Option<f32>>,

    // ---- Programs ----
    pub programs: Vec<Program>,
    pub active_program: Option<ActiveProgram>,
    /// FIT_TO_DECK (#225): the seeded programs that may trade speed above
    /// STRIDE_FIT for incline, with Rust's words for the card and the
    /// confirm dialog. Empty while STRIDE_FIT is unset.
    pub fit_to_deck: Vec<crate::programs::fit_to_deck::FitToDeckOffer>,
    /// FIT_TO_TIME (#258): the lengths each program may run at once, for the
    /// picker beside its Run. A program whose length can't change has none.
    pub fit_to_time: Vec<crate::programs::fit_to_time::FitToTimeOption>,
    /// Program tones (off by default): the switch and the latest cue for the
    /// HUD to play (`program_tones.rs`).
    pub program_tones: crate::snapshot::program_tones::ProgramTonesSnapshot,
    /// The program run last (#336), for the LAST_RUN tag on its Programs
    /// row; the "Run or end a program" shortcut starts the same one. None
    /// until a program runs, or once the program run last is deleted.
    pub program_last_run_id: Option<u32>,

    // ---- Neural flow ----
    pub neural: NeuralSnapshot,

    // ---- Speed drift ----
    /// Speed drift (#251): its settings, what it is doing and Rust's sentence
    /// for it. The HUD shows a line while it sets the speed.
    pub speed_drift: crate::speed_drift::SpeedDriftSnapshot,

    // ---- HUD ----
    pub hud: HudConfig,
    /// How the HUD panel shows right now: in full, as a strip or not at all
    /// (`hud.idle_mode` while the belt is still; see `snapshot/stasis.rs`).
    pub hud_view: HudView,
    /// A program's wait for GO holds the whole panel (its first 30 s,
    /// `stasis::GO_HOLD`): the HUD keeps minify off meanwhile.
    pub hud_go_hold: bool,
    /// The one card the HUD shows now, picked by rank from the cards due
    /// (`card_queue.rs`, #421). The HUD renders this one and no other.
    pub hud_card: crate::snapshot::card_queue::HudCard,
    /// Displays the HUD can be placed on. Refreshed every few seconds, not per tick.
    pub hud_monitors: Vec<HudMonitor>,

    // ---- Strava ----
    pub strava: StravaSnapshot,

    // ---- Belt reminder and stats ----
    pub maintenance: MaintenanceSnapshot,
    /// Last week against the week before, and this week so far.
    pub weekly: WeeklySummary,
    /// DESK_SYNC: how many of the recent desk days (days the PC was used)
    /// were walked on.
    pub desk_sync: DeskSync,
    /// WALL_CLOCK: for each local hour, how many of DESK_SYNC's desk days had
    /// walking in it.
    pub wall_clock: WallClock,
    /// Distance and belt hours over every saved session plus the live one.
    pub odometer: OdometerSnapshot,
    /// DAILY_QUOTA (#439): today's km against the optional daily target,
    /// for the bar under DAILY_TOTAL. Default (no target) while off.
    pub daily_quota: crate::daily_quota::DailyQuotaSnapshot,

    // ---- MARK_STOP ----
    /// MARK_STOP (#585): the current walk's optional distance mark and how
    /// far is left to it. Default (no mark) while none is set.
    pub mark_stop: crate::snapshot::mark_stop::MarkStopSnapshot,

    // ---- Desk: idle nudge, eye breaks, calls, walk-away, LIGHTS_OUT ----
    /// The idle nudge: its settings and whether the HUD card shows.
    pub seated: SeatedSnapshot,
    /// Eye breaks: their settings, the phase and the tone counters.
    pub eye_break: crate::snapshot::EyeBreakSnapshot,
    /// Slow down on calls: its settings and whether the microphone is in use.
    pub calls: CallsSnapshot,
    /// Walk-away safety: its settings and which HUD card shows.
    pub walkaway: WalkAwaySnapshot,
    /// Lights out: stop the belt when the PC's display turns off.
    pub lights_out: LightsOutSnapshot,
    /// Hold cards while presenting: the switch, whether Windows says the
    /// user is presenting, and whether the HUD holds its cards back now.
    pub presenting: crate::snapshot::presenting::PresentingSnapshot,
    /// WHEEL_JOG: whether the mouse wheel over a speed or incline reading
    /// steps its target.
    pub wheel_steps: crate::snapshot::wheel_steps::WheelStepsSnapshot,

    // ---- Easy start ----
    /// Every belt start eases up from the slowest speed (on by default).
    pub easy_start: crate::easy_start::EasyStartSnapshot,
    /// STOP on a manual walk eases the belt down first (off by default),
    /// and the ramp while the belt eases down.
    pub easy_stop: crate::easy_stop::EasyStopSnapshot,
    /// DEADMAN_SWITCH, the footfall safety stop: its switch, whether the
    /// deck's step counter is live, and the card after it stopped the belt.
    pub footfall_stop: crate::footfall_stop::FootfallStopSnapshot,

    // ---- Auto-update ----
    /// Auto-update: the running version, any update on offer and its notes.
    pub update: crate::update::UpdateSnapshot,

    // ---- Diagnostics ----
    /// The Diagnostics traffic recorder (off at every start).
    pub traffic: crate::traffic::TrafficSnapshot,

    // ---- Labs ----
    /// The guided calibration (GROUND_TRUTH): its limits, the first-connect
    /// offer, any run and any guided walk.
    pub calibration: crate::calibration::CalibrationSnapshot,
    /// Labs: GHOST_POD, the PC as a foot pod for a watch (off by default).
    pub ghost_pod: crate::ghost_pod::GhostPodSnapshot,
    /// Labs: typing by speed, key presses per minute in each speed band over
    /// recent walks (off by default).
    pub typing_speed: crate::typing_speed::TypingSpeedSnapshot,

    // ---- HEART_LINK ----
    pub heart_rate: crate::heart_rate::HeartRateSnapshot,

    // ---- Guided tasks ----
    /// The dashboard held open and on top during a guided task (GROUND_TRUTH).
    pub guided_task: crate::guided_task::GuidedTaskSnapshot,

    // ---- PC time walked ----
    /// Today's active PC seconds (keyboard or mouse input within the last
    /// minute), how many of them the belt was running, and that share.
    pub pc_walk_share: PcWalkShare,
    /// Today from the first PC input to now, in runs of 5-minute slots: away,
    /// at the PC, or walking. None on a day with no PC input yet.
    pub today_timeline: Option<super::pc_walk_share::TodayTimeline>,

    // ---- Shortcuts ----
    /// Each shortcut's keys as the OS writes them, and which another app has.
    pub shortcuts: crate::shortcuts::ShortcutsSnapshot,

    // ---- Platform ----
    /// The OS, its OS-only features and how it writes the shortcuts, so the
    /// windows word things the OS's way and hide what it lacks.
    pub platform: crate::platform::PlatformSnapshot,

    // ---- DATA_HAVEN ----
    /// Labs: DATA_HAVEN, the cloud account (off by default): the switch and
    /// the Google sign-in to the built-in project. No token ever appears here.
    pub data_haven: crate::data_haven::DataHavenSnapshot,
}

/// Strava as the windows see it. Tokens and the client secret never appear here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct StravaSnapshot {
    /// A client ID and secret are saved.
    pub has_credentials: bool,
    /// An account is linked (a token is stored).
    pub connected: bool,
    pub athlete_name: Option<String>,
    pub auto_sync: bool,
    pub daily_rollup: bool,
    /// Local "HH:MM" after which a day is rolled up.
    pub shift_end: String,
    /// An upload is queued or running (`activity` says what exactly).
    pub syncing: bool,
    /// What the Strava worker is doing: authorizing, which upload step, backing off.
    pub activity: StravaActivity,
    /// Sessions in the upload that is running, for the History spinners.
    #[ts(type = "Array<number>")]
    pub uploading_session_ids: Vec<i64>,
    /// Why each session's last upload failed (session id to message). Cleared on
    /// success or when the upload is retried.
    #[ts(type = "Record<string, string>")]
    pub upload_errors: std::collections::BTreeMap<i64, String>,
    /// Walks saved as a TCX file for a manual Strava upload (not yet marked as on Strava).
    #[ts(type = "Array<number>")]
    pub saved_session_ids: Vec<i64>,
    pub last_result: Option<StravaResult>,
    /// The linked login predates a permission the app now asks for (shoes, duplicate check).
    pub needs_reconnect: bool,
    /// Set while the client secret or login sits in the database because Windows
    /// Credential Manager could not take it: one sentence to show under the account.
    pub login_storage: Option<String>,
    /// Cached shoes from the athlete's profile.
    pub gear: Vec<StravaGear>,
    /// Shoe applied to every upload; None = none.
    pub gear_id: Option<String>,
    /// The shoe list is being fetched.
    pub gear_loading: bool,
    pub mute_mode: MuteMode,
    /// Under this many minutes counts as short (used by `MuteMode::Short`).
    pub mute_under_minutes: u32,
    /// Templates in effect (a blank saved template shows its default).
    pub title_template: String,
    pub rollup_title_template: String,
    pub description_template: String,
    /// DAILY_UPLINK: today's walks not on Strava yet, to upload now as one activity.
    pub today: StravaToday,
}

/// What DAILY_UPLINK (upload today as one activity) would send now.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct StravaToday {
    /// Walks of today not on Strava yet, joined as History joins them.
    pub walks: u32,
    /// Their distance.
    pub distance_km: f64,
    /// Activities from today already on Strava, which stay as they are.
    pub on_strava: u32,
    /// Why there is nothing to upload now, one sentence; None when ready.
    pub blocked: Option<String>,
    /// About today's activities already on Strava, when the press sends more beside them.
    pub note: Option<String>,
}

// The Strava feed's mute mode and a shoe are the upload plan's types (neon-core).
pub use crate::strava_plan::{MuteMode, StravaGear};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct StravaResult {
    pub ok: bool,
    pub message: String,
    /// Epoch ms; always increases, so a change means a new result.
    #[ts(type = "number")]
    pub at_ms: i64,
    /// What the person can do about a failure.
    pub hint: StravaHint,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct ConnectionSnapshot {
    /// The link is up (also true while `link` is `no_data`).
    pub connected: bool,
    pub connecting: bool,
    pub device_id: Option<String>,
    /// A treadmill is saved, so the watchdog keeps trying it and `ConnectNow`
    /// works. Without one, the HUD's link label sends `OpenConnectDialog`.
    pub has_saved_device: bool,
    /// What the link is doing; the fields above are kept for older readers.
    pub link: LinkState,
    /// The most recent link problem, in plain words.
    pub last_error: Option<LastError>,
    /// An Engage was sent and the deck hasn't reported Starting or Running yet.
    pub start_pending: bool,
    /// How the last Engage went; a failure says what to do. None while one is
    /// pending, and cleared once the deck's status changes (it woke up).
    pub start_result: Option<crate::link::StartResult>,
    /// Which press `start_pending` and `start_result` belong to: Engage, a
    /// program's GO or the sit-too-long card's ENGAGE, so each shows under the
    /// control that was pressed.
    pub start_press: crate::link::StartPress,
    /// When the HUD asked the dashboard to open its connect dialog (epoch ms);
    /// the dashboard opens it once per new value.
    #[ts(type = "number | null")]
    pub connect_dialog_at_ms: Option<i64>,
    /// The linked deck is the dev builds' simulated treadmill (the windows
    /// show a SIM tag). Always false in release builds.
    pub simulated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DeckSnapshot {
    pub status: MachineStatus,
    /// The deck sent a status byte we don't recognise (status then reads
    /// Stopped). Shown as "Treadmill state unknown (code N)".
    pub unknown_status_code: Option<u8>,
    /// The deck reports standby (off or asleep): it refuses starts.
    pub standby: bool,
    /// Calibrated belt speed.
    pub speed_kmh: f32,
    /// What the deck itself reports.
    pub raw_speed_kmh: f32,
    /// Commanded target (resolve_target), calibrated.
    pub target_speed_kmh: f32,
    /// The speed a press of Engage starts a still belt at (`engage_start_speed`),
    /// as the deck will run it. ENGAGE's plain line names it while the belt is still.
    pub engage_speed_kmh: f32,
    pub incline_level: u8,
    pub incline_pct: f32,
    pub target_incline_level: u8,
    pub target_incline_pct: f32,
    /// Calibrated, like `max_speed_kmh`: the belt's floor in km/h.
    pub min_speed_kmh: f32,
    /// Calibrated.
    pub max_speed_kmh: f32,
    /// The highest incline level setting, or the deck's own top level once
    /// DECK_PROFILE has seen it, whichever is lower.
    pub max_incline_level: u8,
    pub max_incline_pct: f32,
    /// incline_pct = level * incline_pct_per_level + incline_offset_pct.
    pub incline_offset_pct: f32,
    pub incline_pct_per_level: f32,
    /// The deck changed or refused the last target ("asked X, got Y"), for a
    /// few seconds; the HUD shows it under the speed controls.
    pub target_note: Option<String>,
    /// Plain words under `target_note`: what the deck did and, where known,
    /// the limit it met (its top or slowest speed, its top tilt).
    pub target_note_hint: Option<String>,
    /// The speeds the controls may offer, slowest first: every speed from
    /// the floor to the top that DECK_PROFILE does not know the deck skips.
    /// Empty until the deck has answered a target, and the controls then
    /// behave as before.
    pub speed_steps: Vec<DeckSpeedStep>,
    /// The incline levels the controls may offer, lowest first: flat up to
    /// the top level, without those DECK_PROFILE knows the deck skips. Empty
    /// until the deck has answered an incline.
    pub incline_steps: Vec<u8>,
    pub profile: DeckProfileSnapshot,
    /// STRIDE_FIT: the fastest speed (calibrated km/h) the user's stride
    /// still fits this treadmill's deck, set by feel and held to the speed
    /// range. None while unset. The program editor flags steps above it.
    pub stride_fit_kmh: Option<f32>,
    /// STRIDE_FIT's HUD line: the belt runs faster than STRIDE_FIT, by hand
    /// or from a program (`stride_fit::above`). False while it is unset. A
    /// hint only; nothing changes the speed.
    pub above_stride_fit: bool,
    /// The STASIS clock: whole seconds since the belt paused, counted from
    /// the first paused frame. None unless the deck reports Paused; it
    /// clears on resume and on stop. Only shown.
    pub paused_for_s: Option<u32>,
}

/// One speed the deck runs, or has not been asked yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DeckSpeedStep {
    /// The deck's own km/h (the hardware byte / 10), the unit of the top
    /// speed setting.
    pub hw_kmh: f32,
    /// Calibrated km/h, the unit of every other speed.
    pub kmh: f32,
}

/// DECK_PROFILE, for System -> Diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct DeckProfileSnapshot {
    /// Speeds the deck has answered a target at.
    pub learned: u32,
    /// The deck's floor and ceiling, calibrated km/h, once seen.
    pub floor_kmh: Option<f32>,
    pub ceiling_kmh: Option<f32>,
    /// The same limits in the deck's own km/h, the unit of the min and max speed settings.
    pub floor_hw_kmh: Option<f32>,
    pub ceiling_hw_kmh: Option<f32>,
    /// Speeds asked that the deck changed or refused, calibrated km/h.
    pub skipped_kmh: Vec<f32>,
    /// Incline levels the deck has answered a target at.
    pub learned_levels: u32,
    /// The deck's top incline level, once seen.
    pub ceiling_level: Option<u8>,
    /// Incline levels asked that the deck changed or refused.
    pub skipped_levels: Vec<u8>,
    /// DECK_SWEEP, while it runs.
    pub sweep: Option<crate::profile_sweep::ProfileSweepView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct SessionSnapshot {
    #[ts(type = "number | null")]
    pub active_id: Option<i64>,
    #[ts(type = "number")]
    pub duration_s: u64,
    pub distance_m: f64,
    #[ts(type = "number")]
    pub steps: u64,
    pub calories: f32,
    /// Today's saved sessions plus the live one.
    pub daily_distance_m: f64,
    /// Seconds walked today, from the same sessions as `daily_distance_m`
    /// (a walk counts toward the day it started).
    #[ts(type = "number")]
    pub daily_time_s: u64,
    /// ALTITUDE_GAIN: metres climbed on this walk (`climb.rs`).
    pub climb_m: f64,
    /// GAIT_TEMPO (#472): steps a minute from the deck's footfall sensor over
    /// the last 20 s (`footfall::CADENCE_WINDOW`). None unless the counter is
    /// live and the belt is running; never worked out from speed and stride.
    pub cadence_spm: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct NeuralSnapshot {
    pub enabled: bool,
    /// Target / base: 1.0 while the belt is not being eased off.
    pub factor: f32,
    /// The belt is being eased off right now because of typing.
    pub active: bool,
    /// The speed set by hand or by the program step.
    pub base_kmh: f32,
    /// What Neural flow asks for (the base when not active).
    pub target_kmh: f32,
    /// Key presses per minute over the last 20 s (a count only).
    pub keys_per_min: f32,
    /// "Slowest speed", % of the base.
    pub floor_pct: f32,
    pub sensitivity: crate::neural::NeuralSensitivity,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct HudConfig {
    pub widgets: Vec<HudWidget>,
    pub anchor: HudAnchor,
    /// Name of the display the HUD was put on, as the OS reported it; `None` is
    /// the primary display. Which display it is now is `HudMonitor::active`.
    pub monitor: Option<String>,
    pub dashboard_pinned: bool,
    /// That display's bounds when it was chosen, so it is still found after a
    /// driver update renames it. Rust-only.
    #[serde(skip)]
    #[ts(skip)]
    pub monitor_rect: Option<placement::Rect>,
    /// Dragged by its logo to a spot that is not a corner: `anchor` is then
    /// only what Reset goes back to. `None` = the `anchor` corner.
    pub custom: Option<placement::HudCustom>,
    /// What the panel does while the belt is still (paused, stopped or offline).
    pub idle_mode: HudIdleMode,
    /// Minified by the user (the HUD's minify button or its shortcut): the
    /// running strip instead of the whole panel, until expanded again.
    pub minified: bool,
}

/// The HUD setting "When the belt is still".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum HudIdleMode {
    /// The whole panel, as when the belt moves.
    #[default]
    Full,
    /// One small strip: link state, today's total, expand and Engage.
    Strip,
    /// No panel until the belt moves again (cards and toasts still show).
    Hidden,
}

/// How the HUD panel shows right now. Cards and toasts are not affected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum HudView {
    #[default]
    Full,
    /// The still-belt strip: today's total, expand and Engage.
    Strip,
    Hidden,
    /// Minified by the user: speed, time, distance, the program step, expand,
    /// Engage/Stasis and Dump.
    Minified,
}

impl HudConfig {
    /// The saved display, for `placement::choose_monitor`.
    pub fn saved_monitor(&self) -> Option<placement::SavedMonitor> {
        self.monitor.as_ref().map(|name| placement::SavedMonitor {
            name: Some(name.clone()),
            rect: self.monitor_rect,
        })
    }
}

/// One display, for the HUD page's selector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct HudMonitor {
    /// The value to send back in `hud_set_monitor`.
    pub name: String,
    /// For example "Display 2 - 2560x1440".
    pub label: String,
    pub is_primary: bool,
    /// The HUD is on this display (the saved one as found, or the primary).
    pub active: bool,
    pub width: u32,
    pub height: u32,
}

// SCREAMING_SNAKE_CASE matches the names already stored in `pinned_elements`.
// Deserialisation goes through `HudWidgetRepr` so the earlier "AUTOMATION" name
// still loads (ts-rs can't parse `serde(alias)` and warns, so the alias lives there).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum HudWidget {
    Timer,
    Distance,
    Calories,
    Steps,
    Incline,
    Velocity,
    Neural,
    Programs,
    Daily,
    Controls,
    Odometer,
    HeartRate,
    PcWalkShare,
    AltitudeGain,
    Cadence,
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum HudWidgetRepr {
    Timer,
    Distance,
    Calories,
    Steps,
    Incline,
    Velocity,
    Neural,
    #[serde(alias = "AUTOMATION")]
    Programs,
    Daily,
    Controls,
    Odometer,
    HeartRate,
    PcWalkShare,
    AltitudeGain,
    Cadence,
}

impl<'de> Deserialize<'de> for HudWidget {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        HudWidgetRepr::deserialize(d).map(Self::from)
    }
}

impl From<HudWidgetRepr> for HudWidget {
    fn from(r: HudWidgetRepr) -> Self {
        match r {
            HudWidgetRepr::Timer => Self::Timer,
            HudWidgetRepr::Distance => Self::Distance,
            HudWidgetRepr::Calories => Self::Calories,
            HudWidgetRepr::Steps => Self::Steps,
            HudWidgetRepr::Incline => Self::Incline,
            HudWidgetRepr::Velocity => Self::Velocity,
            HudWidgetRepr::Neural => Self::Neural,
            HudWidgetRepr::Programs => Self::Programs,
            HudWidgetRepr::Daily => Self::Daily,
            HudWidgetRepr::Controls => Self::Controls,
            HudWidgetRepr::Odometer => Self::Odometer,
            HudWidgetRepr::HeartRate => Self::HeartRate,
            HudWidgetRepr::PcWalkShare => Self::PcWalkShare,
            HudWidgetRepr::AltitudeGain => Self::AltitudeGain,
            HudWidgetRepr::Cadence => Self::Cadence,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum HudAnchor {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

// Variants are grouped by feature under `// ---- ... ----` markers, in the same
// order as the match in `commands.rs`: a new variant goes at the end of its
// feature's group, or in a new group at the end of both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum Command {
    // ---- Belt: start, stop, speed and incline ----
    Start,
    Pause,
    Stop,
    ToggleStart,
    NudgeSpeed {
        up: bool,
    },
    NudgeIncline {
        up: bool,
    },
    SetSpeed {
        kmh: f32,
    },
    SetInclineLevel {
        level: u8,
    },
    /// HOLD_JACK (#676): one repeat of a held VEL or TILT + or − on the HUD
    /// or the Live page, after the press itself went as `NudgeSpeed` or
    /// `NudgeIncline`. Taken only while the belt runs
    /// (`OrchestratorState::held_press_may_repeat`), else ignored, and never
    /// a takeover of a safety stop (`takes_the_belt`).
    NudgeRepeat {
        /// TILT's step; false is VEL's.
        incline: bool,
        up: bool,
    },

    // ---- Treadmill link ----
    /// Try the saved treadmill now instead of waiting for the next retry.
    ConnectNow,
    /// Show the dashboard with its connect dialog open (the HUD's link label
    /// when no treadmill is saved yet).
    OpenConnectDialog,

    // ---- Programs ----
    ProgramSave {
        /// id 0 creates a new program.
        program: Program,
    },
    ProgramDelete {
        id: u32,
    },
    ProgramRun {
        id: u32,
        /// FIT_TO_TIME (#258): run once at this many minutes, from
        /// `snapshot.fit_to_time`. Absent runs the program as saved.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        minutes: Option<u32>,
    },
    ProgramPause,
    ProgramResume,
    ProgramSkip,
    /// PASS (#428): sit out one cycle of a repeating program and keep its
    /// schedule (`OrchestratorState::pass_program`). Never starts the belt.
    ProgramPass,
    ProgramEnd,
    /// FIT_TO_DECK, after the user confirmed it: the seeded program's steps
    /// above STRIDE_FIT set to it with more incline. Refused unless the
    /// program is still offered. Never starts the program or moves the belt.
    ProgramFitToDeck {
        id: u32,
    },
    /// Program tones on or off: the HUD beeps at step changes, a wait for
    /// GO and just before a faster step. Sound only; never moves the belt.
    ProgramTonesSet {
        on: bool,
    },

    // ---- HUD and dashboard windows ----
    HudToggleWidget {
        widget: HudWidget,
    },
    HudSetWidgets {
        widgets: Vec<HudWidget>,
    },
    /// Also drops a custom (dragged) position.
    HudSetAnchor {
        anchor: HudAnchor,
    },
    /// The HUD's logo was pressed and moved: Rust follows the cursor until the
    /// button is released. `grab_*` is where the logo was grabbed, relative to
    /// the content's top-left, in CSS px.
    HudDragStart {
        grab_x: f64,
        grab_y: f64,
    },
    /// Back to the corner anchor (double-click on the logo, or Reset).
    HudResetPosition,
    /// `None` puts the HUD on the primary display.
    HudSetMonitor {
        monitor: Option<String>,
    },
    DashboardSetPinned {
        pinned: bool,
    },
    /// What the HUD panel does while the belt is still.
    HudSetIdleMode {
        mode: HudIdleMode,
    },
    /// Show the whole panel until the belt next moves (the strip's expand
    /// button). Also ends a minify.
    HudExpand,
    /// Minify the HUD to the running strip, or expand it again (persisted).
    HudSetMinified {
        minified: bool,
    },

    // ---- Strava ----
    StravaSetCredentials {
        client_id: String,
        client_secret: String,
    },
    /// Open the browser to authorize; Rust receives and exchanges the code.
    StravaConnect,
    StravaDisconnect,
    StravaSetAutoSync {
        enabled: bool,
    },
    StravaSetDailyRollup {
        enabled: bool,
        /// Local "HH:MM".
        shift_end: String,
    },
    /// Upload exactly these sessions as one activity (queued; see `strava.last_result`).
    StravaUpload {
        #[ts(type = "Array<number>")]
        session_ids: Vec<i64>,
    },
    /// Run the auto-sync pass now.
    StravaSyncNow,
    /// Clear any back-off or pause and run the auto-sync pass now.
    StravaRetryNow,
    /// Stop waiting for the browser login.
    StravaCancelConnect,
    /// Open strava.com/settings/api in the browser.
    StravaOpenApiSettings,
    /// The user dropped these walks on Strava by hand: mark them as on Strava.
    StravaMarkUploaded {
        #[ts(type = "Array<number>")]
        session_ids: Vec<i64>,
    },
    /// Show the Downloads\Neon Strider folder.
    StravaOpenSaveFolder,
    /// Shoe to put on every upload; None = no shoe.
    StravaSetGear {
        gear_id: Option<String>,
    },
    /// Re-read the shoe list from Strava.
    StravaRefreshGear,
    /// Mute mode, and the minutes below which a walk counts as short.
    StravaSetMute {
        mode: MuteMode,
        under_minutes: u32,
    },
    /// Title and description templates; a blank one resets that template to its default.
    StravaSetTemplates {
        title: String,
        rollup_title: String,
        description: String,
    },
    /// DAILY_UPLINK: upload today's walks not on Strava yet as one activity now
    /// (queued; see `strava.last_result`).
    StravaUploadToday,

    // ---- Belt reminder (maintenance) ----
    /// The belt was just serviced.
    MaintenanceMarkServiced,
    /// Correct the last service date (epoch ms; not in the future, not before 2020).
    MaintenanceSetLastService {
        #[ts(type = "number")]
        at_ms: i64,
    },
    /// Distance interval 50 to 5000 km; days 0 to 730 (0 = no time limit).
    MaintenanceSetIntervals {
        km: f32,
        days: u32,
    },
    /// What the belt reminder counts (distance or belt hours) and the hours
    /// interval, 5 to 1000.
    MaintenanceSetBasis {
        basis: MaintenanceBasis,
        hours: f32,
    },

    // ---- Weekly summary ----
    /// The user dismissed the last-week card; remembered per ISO week.
    WeeklySummaryAck,

    // ---- Idle nudge (ATROPHY_WARNING) ----
    /// Idle nudge settings: on or off, minutes 15 to 240, and up to three
    /// programs for the card's buttons (`None` or empty = the first three saved).
    SeatedSetConfig {
        enabled: bool,
        minutes: u32,
        program_ids: Option<Vec<u32>>,
    },
    /// ENGAGE on the idle-nudge card: what Engage does on a still belt.
    SeatedEngage,
    /// A program button on the idle-nudge card.
    SeatedStart {
        id: u32,
    },
    /// SNOOZE on the card: hide it for 15 minutes, 30 the second time, then 60
    /// (`seated.snooze_minutes`); the idle time is kept.
    SeatedSnooze,

    // ---- Eye breaks (OCULAR_IMPLANT) ----
    /// Eye-break settings: on or off, minutes of screen use between breaks (10 to
    /// 120), seconds a break lasts (20 to 300), whether the HUD plays tones,
    /// whether a break pauses a walking belt and whether breaks fit into a
    /// running program's rests.
    EyeBreakSetConfig {
        enabled: bool,
        minutes: u32,
        seconds: u32,
        sound: bool,
        pause_belt: bool,
        fit_rests: bool,
    },
    /// SKIP on an eye-break card: no break now, and the count starts again. A
    /// belt the break paused stays paused, and the resume card shows.
    EyeBreakSkip,
    /// RESUME on the eye-break resume card: GO on the paused program, or the
    /// treadmill's resume on a manual walk. A press.
    EyeBreakResume,
    /// STAY STILL on the eye-break resume card: the card goes, the belt stays
    /// paused.
    EyeBreakStayStill,

    // ---- Speed drift ----
    /// Speed drift settings: on or off, the band (calibrated km/h, 0.5 to 12,
    /// 0.2 to 1.5 wide) and the minutes between changes (2 to 30).
    SpeedDriftSetConfig {
        enabled: bool,
        low_kmh: f32,
        high_kmh: f32,
        every_minutes: u32,
    },

    // ---- Slow down on calls ----
    /// Slow-down-on-calls settings: on or off, and the quiet speed 0.5 to 6 km/h.
    CallsSetConfig {
        enabled: bool,
        quiet_kmh: f32,
    },
    /// Quiet now: ease a running belt to the quiet speed, or put the speed
    /// back on the second press. Never starts a still belt.
    QuietNow,

    // ---- Walk-away safety ----
    /// Walk-away settings: stop on lock, and stop after no input for
    /// `idle_minutes` (2 to 30).
    WalkawaySetConfig {
        lock_enabled: bool,
        idle_enabled: bool,
        idle_minutes: u32,
    },
    /// STAY on the walk-away warning card.
    WalkawayStay,
    /// OK on the walk-away stopped card: the card goes. Sends nothing.
    WalkawayOk,
    /// FOOTFALL: the deck's steps count as input for walk-away's idle timer
    /// (`on`, the default), or not.
    WalkawayStepsInputSet {
        on: bool,
    },

    // ---- LIGHTS_OUT ----
    /// Lights out: a full Stop (any program ends) when the PC's
    /// display turns off.
    LightsOutSetConfig {
        enabled: bool,
    },

    // ---- Hold cards while presenting ----
    /// Hold the HUD's non-urgent cards and toasts while Windows says the user
    /// is presenting or a full-screen app is in front.
    PresentingSetConfig {
        enabled: bool,
    },

    // ---- WHEEL_JOG ----
    /// The mouse wheel over a speed or incline reading steps its target
    /// (`on`, the default), or does nothing there.
    WheelStepsSet {
        on: bool,
    },

    // ---- Auto-update ----
    /// Check for an update now (System -> Updates).
    UpdateCheck,
    /// Download, verify and install the offered update, then restart. A moving
    /// belt is paused first.
    UpdateInstall,
    /// "Not now": hide the offer for this version until the next daily check.
    UpdateDismiss,
    /// NOTES (`open`) or LATER on the HUD's update card. NOTES opens the
    /// dashboard on the notes; it never installs by itself.
    UpdateHudCard {
        open: bool,
    },
    /// The "What's new" notes were read.
    UpdateWhatsNewAck,
    /// Install an offered update by itself when the belt and the PC are idle
    /// (`on`), or only by hand.
    UpdateAutoInstall {
        on: bool,
    },

    // ---- Diagnostics: traffic recorder ----
    /// Diagnostics: record every packet to and from the treadmill to a new
    /// file (`on`), or stop. Sends nothing to the treadmill.
    TrafficRecord {
        on: bool,
    },
    /// Show the folder the traffic recordings are saved in.
    TrafficOpenFolder,
    /// Diagnostics' POLL_RATE: ask the deck for a status frame every `ms`,
    /// one of `engine::POLL_CHOICES_MS`. Not saved: 150 ms at every start.
    /// Sends only polls, never a command.
    TrafficPollRate {
        ms: u32,
    },
    /// Diagnostics: save POLL_TEST (`traffic::poll_test_program`) to
    /// Programs, once. Never starts it; refused when one is there already.
    TrafficPollTestAdd,

    // ---- DECK_PROFILE and DECK_SWEEP ----
    /// Diagnostics: forget the speeds DECK_PROFILE learned from the deck's
    /// replies. Sends nothing to the treadmill.
    DeckProfileForget,
    /// Labs: DECK_SWEEP steps the moving belt through every speed the profile
    /// has no reply for. A press; refused on a still belt or a program.
    DeckProfileSweepStart,
    /// Labs: DECK_SWEEP steps the moving belt through every incline level the
    /// profile has no reply for, up to the top level, then back to its
    /// incline. A press; refused on a still belt or a program.
    DeckProfileSweepInclineStart,
    /// End DECK_SWEEP. The belt keeps going, back at the speed or incline
    /// from before the sweep.
    DeckProfileSweepStop,

    // ---- Easy start ----
    /// System -> Treadmill: every belt start eases up from the slowest speed
    /// (`on`, the default) or runs straight to the target. Persisted.
    EasyStartSet {
        on: bool,
    },
    /// System -> Treadmill: STOP on a manual walk eases the belt down to the
    /// slowest speed first (`on`) or stops it at once (the default). Persisted.
    EasyStopSet {
        on: bool,
    },
    /// System -> Treadmill: the footfall safety stop stops the belt 3 s
    /// after the deck's steps stop (`on`, the default) or never. Persisted.
    FootfallStopSet {
        on: bool,
    },
    /// OK on the footfall safety stop's card. It only hides the card.
    FootfallStopOk,

    // ---- Guided calibration (GROUND_TRUTH) ----
    /// RUN (or REPEAT) on a target speed: set the belt to `target_kmh` (deck
    /// km/h) and start it if it is still. The press is his.
    CalibrationRunStart {
        target_kmh: f32,
    },
    /// TAP: the belt mark passed now (the TAP button or Space in a window;
    /// Alt+Space anywhere comes through the input hook). Rust timestamps it;
    /// the point appears in `calibration.run.result` once the taps agree.
    /// Never moves the belt.
    CalibrationTap,
    /// The point a finished run measures is saved by itself. TAP AGAIN: take
    /// that point back, clear the run's taps and result. The belt keeps going.
    CalibrationTapReset,
    /// UNDO: put the saved points back as they were before this run. Stays
    /// available until the next run starts or the run closes.
    CalibrationUndo,
    /// BELT_LOOP: the belt loop's length in cm, kept for this treadmill.
    CalibrationBeltSet {
        cm: f32,
    },
    /// Close the run (after saving its point, or to cancel). The belt keeps going.
    CalibrationRunClose,
    /// ADD_SPEED: put `kmh` (deck km/h, 0.1 steps, inside the treadmill's
    /// min/max, not already listed) in the stored target list.
    CalibrationTargetAdd {
        kmh: f32,
    },
    /// Take `kmh` out of the target list. Refused for a speed with a saved
    /// point or the open run's speed.
    CalibrationTargetRemove {
        kmh: f32,
    },
    /// RUN ALL: walk the stored target list and the saved points' speeds
    /// slowest first, running the first now. The press is his.
    CalibrationSweepStart,
    /// RUN on the sweep's current speed. The press is his.
    CalibrationSweepRun,
    /// SAVE (`saved`) or SKIP the sweep's current speed and close its run.
    /// The belt keeps its speed until the next RUN.
    CalibrationSweepNext {
        saved: bool,
    },
    /// End the sweep and any run. The belt keeps going.
    CalibrationSweepEnd,
    /// TAP STEPS (or TAP AGAIN on the steps): start the footstep phase on
    /// the measured run; TAP then times footsteps. TAP AGAIN takes back a
    /// stride the last one saved. Never moves the belt.
    CalibrationStepsStart,
    /// SKIP on the footsteps: the stride stays as it was.
    CalibrationStepsSkip,
    /// The stride a settled footstep phase measures is saved by itself.
    /// UNDO: put the point back as the belt run left it.
    CalibrationStepsUndo,
    /// SKIP on "Calibrate this treadmill": the first-connect offer stays off
    /// for this treadmill (kept per treadmill). Never moves the belt.
    CalibrationOfferSkip,
    /// "What's the fastest you'll walk?": open the guided walk from the
    /// deck's slowest speed to `top_kmh` (deck km/h). Plans only; the belt
    /// waits for RUN.
    CalibrationGuideStart {
        top_kmh: f32,
    },
    /// RUN on the guided walk's next speed. The press is his.
    CalibrationGuideRun,
    /// SKIP the guided walk's next speed. The belt keeps its speed.
    CalibrationGuideSkip,
    /// End the guided walk and any run. The belt keeps going.
    CalibrationGuideEnd,
    /// START FRESH: set this treadmill's points aside so the guided walk
    /// starts from none. Kept, not lost. Never moves the belt.
    CalibrationStartFresh,
    /// RESTORE: bring back the set aside and drop the points measured since;
    /// any open run or walk ends. Never moves the belt.
    CalibrationRestore,
    /// KEEP NEW: delete the set aside and keep the new points.
    CalibrationKeepNew,
    /// STRIDE_FIT: the fastest speed (calibrated km/h) the user's stride
    /// still fits the deck, kept for this treadmill; None clears it. Held to
    /// the deck's speed range. Never moves the belt.
    StrideFitSet {
        kmh: Option<f32>,
    },

    // ---- GHOST_POD (Labs) ----
    /// Labs: GHOST_POD on (`on`) or off. On, the PC advertises as a Bluetooth
    /// foot pod and sends the belt speed to a paired watch once a second.
    GhostPodSet {
        on: bool,
    },
    /// Labs: GHOST_POD's power switch. On, the pod also serves running power
    /// (the Cycling Power service) while GHOST_POD is on.
    GhostPodPowerSet {
        on: bool,
    },

    // ---- Typing by speed (Labs) ----
    /// Labs: count key presses per minute while walking (`on`) and save the
    /// count with the walk's samples, or stop (off, the default).
    TypingSpeedSet {
        on: bool,
    },

    // ---- HEART_LINK ----
    /// HEART_LINK: scan for heart rate sensors (about 5 s); the result is
    /// `heart_rate.found`.
    HeartRateScan,
    /// HEART_LINK: read the heart rate from this sensor (one from the scan).
    HeartRatePick {
        id: String,
        name: String,
    },
    /// HEART_LINK: stop reading and forget the sensor (the default).
    HeartRateForget,
    /// The maximum heart rate (bpm) that program heart rate zones are a
    /// percentage of.
    HeartRateMaxSet {
        bpm: u16,
    },

    // ---- Guided tasks ----
    /// Hold the dashboard open and on top while `task` runs (starting it again
    /// restarts its timeout).
    GuidedTaskStart {
        task: crate::guided_task::GuidedTask,
    },
    /// `task` is over; the dashboard unpins once no task is left.
    GuidedTaskEnd {
        task: crate::guided_task::GuidedTask,
    },
    /// UNPIN: end every guided task's pin now.
    GuidedTaskCancel,

    // ---- Shortcuts ----
    /// Give a shortcut these keys (up to two; none switches it off).
    ShortcutsSet {
        shortcut: crate::hooks::Shortcut,
        keys: Vec<crate::shortcuts::KeyCombo>,
    },
    /// Every shortcut back to this OS's defaults.
    ShortcutsReset,
    /// The dashboard is recording a key (`on`): the shortcuts pause meanwhile,
    /// so the key reaches it.
    ShortcutsRecording {
        on: bool,
    },

    // ---- Platform ----
    /// Open the OS's settings where `permission` is allowed (macOS: the
    /// Privacy & Security pane for it).
    OpenPermissionSettings {
        permission: crate::platform::PermissionKind,
    },

    // ---- DAILY_QUOTA ----
    /// The daily km target (`daily_quota::MIN_KM` to `MAX_KM`), or none to
    /// switch DAILY_QUOTA off. Display only; never moves the belt.
    DailyQuotaSet {
        km: Option<f32>,
    },

    // ---- MARK_STOP ----
    /// The + (`up`) or − press on MARK_STOP: set or raise the current walk's distance
    /// mark by `mark_stop::STEP_KM`, or lower it, clearing it from its
    /// lowest. Sends nothing to the treadmill; reaching the mark stops the
    /// belt as DUMP does.
    MarkStopNudge {
        up: bool,
    },

    // ---- DESK_SYNC ----
    /// History's DESK_SYNC card played today's light switching on
    /// (`DeskSync::today_lit`), so no window plays it again today.
    DeskSyncLightShown,

    // ---- Dashboard window ----
    /// The dashboard painted its first frame after a show: Rust logs the time
    /// from the open request (#523). Sent by the dashboard window only.
    DashboardPainted,
    /// The dashboard page has mounted afresh for show request `show`, so Rust
    /// shows the window (`dashboard::page_ready`); 0 is the page saying it has
    /// loaded and follows show requests. Sent by the dashboard window only.
    DashboardReady {
        show: u32,
    },

    // ---- DATA_HAVEN ----
    /// Open Google's sign-in in the browser; Rust catches the redirect, signs
    /// in to Firebase and reports in `data_haven.last_result`.
    DataHavenSignIn,
    /// Stop waiting for the browser sign-in.
    DataHavenCancelSignIn,
    /// Forget the sign-in and delete its stored token.
    DataHavenSignOut,
    /// This device's name in DATA_HAVEN (1 to `MAX_DEVICE_NAME_CHARS` characters).
    DataHavenSetDeviceName {
        name: String,
    },
    /// BACK UP HISTORY: queue every saved walk the cloud doesn't have yet,
    /// paced to stay inside the free plan; progress in `data_haven.backup`.
    DataHavenBackUpHistory,
    /// USE YOUR OWN PROJECT (#568): use the pasted Firebase web config
    /// instead of the built-in project. Signs out of the one before.
    DataHavenSetProject {
        config: String,
    },
    /// USE BUILT-IN: back to the built-in project. Signs out.
    DataHavenUseBuiltIn,
    /// TEST the own project; the checks show in `data_haven.project.test`.
    DataHavenTestProject,
    /// Sign in to the own project with email and password. The password is
    /// used once and never kept.
    DataHavenSignInEmail {
        email: String,
        #[ts(type = "string")]
        password: crate::data_haven::Password,
    },
    /// Open the setup guide for a project of one's own (docs/cloud-setup.md).
    DataHavenOpenSetupGuide,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::{self, Program};

    #[test]
    fn command_deserialises_from_tagged_json() {
        let c: Command = serde_json::from_str(r#"{"type":"nudge_speed","up":true}"#).unwrap();
        assert_eq!(c, Command::NudgeSpeed { up: true });

        let c: Command = serde_json::from_str(r#"{"type":"toggle_start"}"#).unwrap();
        assert_eq!(c, Command::ToggleStart);

        let c: Command = serde_json::from_str(r#"{"type":"wheel_steps_set","on":false}"#).unwrap();
        assert_eq!(c, Command::WheelStepsSet { on: false });

        let c: Command = serde_json::from_str(r#"{"type":"set_speed","kmh":4.5}"#).unwrap();
        assert_eq!(c, Command::SetSpeed { kmh: 4.5 });

        let c: Command =
            serde_json::from_str(r#"{"type":"hud_toggle_widget","widget":"TIMER"}"#).unwrap();
        assert_eq!(
            c,
            Command::HudToggleWidget {
                widget: HudWidget::Timer
            }
        );

        let c: Command =
            serde_json::from_str(r#"{"type":"hud_set_anchor","anchor":"top_left"}"#).unwrap();
        assert_eq!(
            c,
            Command::HudSetAnchor {
                anchor: HudAnchor::TopLeft
            }
        );

        let c: Command =
            serde_json::from_str(r#"{"type":"hud_set_monitor","monitor":"DISPLAY2"}"#).unwrap();
        assert_eq!(
            c,
            Command::HudSetMonitor {
                monitor: Some("DISPLAY2".to_string())
            }
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"hud_set_monitor","monitor":null}"#).unwrap();
        assert_eq!(c, Command::HudSetMonitor { monitor: None });

        let c: Command =
            serde_json::from_str(r#"{"type":"hud_set_idle_mode","mode":"strip"}"#).unwrap();
        assert_eq!(
            c,
            Command::HudSetIdleMode {
                mode: HudIdleMode::Strip
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"hud_expand"}"#).unwrap();
        assert_eq!(c, Command::HudExpand);
        let c: Command =
            serde_json::from_str(r#"{"type":"hud_set_minified","minified":true}"#).unwrap();
        assert_eq!(c, Command::HudSetMinified { minified: true });
        assert!(
            serde_json::from_str::<Command>(r#"{"type":"hud_set_idle_mode","mode":"tiny"}"#)
                .is_err()
        );

        let c: Command = serde_json::from_str(
            r#"{"type":"program_save","program":{"id":0,"name":"A","steps":[{"duration_minutes":null,"speed_kmh":2.5,"incline_pct":5}],"repeat_every_minutes":null}}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::ProgramSave {
                program: Program {
                    id: 0,
                    name: "A".to_string(),
                    steps: vec![programs::ProgramStep {
                        duration_minutes: None,
                        speed_kmh: 2.5,
                        incline_pct: 5.0,
                        zone: None,
                        kind: None,
                        pulse_end: None,
                    }],
                    repeat_every_minutes: None,
                    note: None
                }
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"program_run","id":3}"#).unwrap();
        assert_eq!(
            c,
            Command::ProgramRun {
                id: 3,
                minutes: None
            }
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"program_run","id":3,"minutes":25}"#).unwrap();
        assert_eq!(
            c,
            Command::ProgramRun {
                id: 3,
                minutes: Some(25)
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"program_skip"}"#).unwrap();
        assert_eq!(c, Command::ProgramSkip);
        assert!(serde_json::from_str::<Command>(r#"{"type":"automation_toggle"}"#).is_err());

        let c: Command = serde_json::from_str(
            r#"{"type":"strava_set_credentials","client_id":"1","client_secret":"s"}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::StravaSetCredentials {
                client_id: "1".to_string(),
                client_secret: "s".to_string()
            }
        );
        let c: Command = serde_json::from_str(
            r#"{"type":"strava_set_daily_rollup","enabled":true,"shift_end":"18:00"}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::StravaSetDailyRollup {
                enabled: true,
                shift_end: "18:00".to_string()
            }
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"strava_upload","session_ids":[4,5]}"#).unwrap();
        assert_eq!(
            c,
            Command::StravaUpload {
                session_ids: vec![4, 5]
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"strava_sync_now"}"#).unwrap();
        assert_eq!(c, Command::StravaSyncNow);
        let c: Command =
            serde_json::from_str(r#"{"type":"strava_set_gear","gear_id":"g1"}"#).unwrap();
        assert_eq!(
            c,
            Command::StravaSetGear {
                gear_id: Some("g1".to_string())
            }
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"strava_set_gear","gear_id":null}"#).unwrap();
        assert_eq!(c, Command::StravaSetGear { gear_id: None });
        let c: Command = serde_json::from_str(r#"{"type":"strava_refresh_gear"}"#).unwrap();
        assert_eq!(c, Command::StravaRefreshGear);
        let c: Command =
            serde_json::from_str(r#"{"type":"strava_set_mute","mode":"short","under_minutes":20}"#)
                .unwrap();
        assert_eq!(
            c,
            Command::StravaSetMute {
                mode: MuteMode::Short,
                under_minutes: 20
            }
        );
        assert!(serde_json::from_str::<Command>(
            r#"{"type":"strava_set_mute","mode":"most","under_minutes":20}"#
        )
        .is_err());
        let c: Command = serde_json::from_str(
            r#"{"type":"strava_set_templates","title":"a","rollup_title":"","description":"c"}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::StravaSetTemplates {
                title: "a".to_string(),
                rollup_title: String::new(),
                description: "c".to_string()
            }
        );

        let c: Command = serde_json::from_str(r#"{"type":"maintenance_mark_serviced"}"#).unwrap();
        assert_eq!(c, Command::MaintenanceMarkServiced);
        let c: Command = serde_json::from_str(
            r#"{"type":"maintenance_set_last_service","at_ms":1700000000000}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::MaintenanceSetLastService {
                at_ms: 1_700_000_000_000
            }
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"maintenance_set_intervals","km":400.0,"days":60}"#)
                .unwrap();
        assert_eq!(
            c,
            Command::MaintenanceSetIntervals {
                km: 400.0,
                days: 60
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"weekly_summary_ack"}"#).unwrap();
        assert_eq!(c, Command::WeeklySummaryAck);
        let c: Command = serde_json::from_str(
            r#"{"type":"maintenance_set_basis","basis":"hours","hours":60.0}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::MaintenanceSetBasis {
                basis: MaintenanceBasis::Hours,
                hours: 60.0
            }
        );
        let c: Command = serde_json::from_str(
            r#"{"type":"seated_set_config","enabled":true,"minutes":45,"program_ids":[2,3]}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::SeatedSetConfig {
                enabled: true,
                minutes: 45,
                program_ids: Some(vec![2, 3])
            }
        );
        let c: Command = serde_json::from_str(
            r#"{"type":"seated_set_config","enabled":false,"minutes":60,"program_ids":null}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::SeatedSetConfig {
                enabled: false,
                minutes: 60,
                program_ids: None
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"seated_start","id":2}"#).unwrap();
        assert_eq!(c, Command::SeatedStart { id: 2 });
        let c: Command = serde_json::from_str(r#"{"type":"seated_snooze"}"#).unwrap();
        assert_eq!(c, Command::SeatedSnooze);
        let c: Command = serde_json::from_str(r#"{"type":"seated_engage"}"#).unwrap();
        assert_eq!(c, Command::SeatedEngage);
        let c: Command =
            serde_json::from_str(r#"{"type":"calls_set_config","enabled":true,"quiet_kmh":1.8}"#)
                .unwrap();
        assert_eq!(
            c,
            Command::CallsSetConfig {
                enabled: true,
                quiet_kmh: 1.8
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"quiet_now"}"#).unwrap();
        assert_eq!(c, Command::QuietNow);
        assert!(serde_json::from_str::<Command>(
            r#"{"type":"maintenance_set_basis","basis":"miles","hours":60.0}"#
        )
        .is_err());

        let c: Command = serde_json::from_str(r#"{"type":"update_check"}"#).unwrap();
        assert_eq!(c, Command::UpdateCheck);
        let c: Command = serde_json::from_str(r#"{"type":"update_install"}"#).unwrap();
        assert_eq!(c, Command::UpdateInstall);
        let c: Command = serde_json::from_str(r#"{"type":"update_dismiss"}"#).unwrap();
        assert_eq!(c, Command::UpdateDismiss);
        let c: Command = serde_json::from_str(r#"{"type":"open_connect_dialog"}"#).unwrap();
        assert_eq!(c, Command::OpenConnectDialog);
        let c: Command = serde_json::from_str(r#"{"type":"update_hud_card","open":true}"#).unwrap();
        assert_eq!(c, Command::UpdateHudCard { open: true });
        let c: Command = serde_json::from_str(r#"{"type":"update_whats_new_ack"}"#).unwrap();
        assert_eq!(c, Command::UpdateWhatsNewAck);
        let c: Command =
            serde_json::from_str(r#"{"type":"update_auto_install","on":false}"#).unwrap();
        assert_eq!(c, Command::UpdateAutoInstall { on: false });
        let c: Command = serde_json::from_str(r#"{"type":"traffic_record","on":true}"#).unwrap();
        assert_eq!(c, Command::TrafficRecord { on: true });
        let c: Command = serde_json::from_str(r#"{"type":"traffic_poll_rate","ms":150}"#).unwrap();
        assert_eq!(c, Command::TrafficPollRate { ms: 150 });
        let c: Command = serde_json::from_str(r#"{"type":"traffic_poll_test_add"}"#).unwrap();
        assert_eq!(c, Command::TrafficPollTestAdd);
        let c: Command = serde_json::from_str(r#"{"type":"ghost_pod_set","on":true}"#).unwrap();
        assert_eq!(c, Command::GhostPodSet { on: true });
        let c: Command = serde_json::from_str(r#"{"type":"typing_speed_set","on":true}"#).unwrap();
        assert_eq!(c, Command::TypingSpeedSet { on: true });
        let c: Command = serde_json::from_str(r#"{"type":"data_haven_sign_in"}"#).unwrap();
        assert_eq!(c, Command::DataHavenSignIn);
        let c: Command = serde_json::from_str(r#"{"type":"data_haven_cancel_sign_in"}"#).unwrap();
        assert_eq!(c, Command::DataHavenCancelSignIn);
        let c: Command = serde_json::from_str(r#"{"type":"data_haven_sign_out"}"#).unwrap();
        assert_eq!(c, Command::DataHavenSignOut);
        let c: Command = serde_json::from_str(
            r#"{"type":"data_haven_sign_in_email","email":"a@b.c","password":"pw"}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            Command::DataHavenSignInEmail {
                email: "a@b.c".into(),
                password: crate::data_haven::Password::new("pw"),
            }
        );
        assert!(
            !format!("{c:?}").contains("pw\""),
            "no password in a debug print"
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"data_haven_set_project","config":"{}"}"#).unwrap();
        assert_eq!(
            c,
            Command::DataHavenSetProject {
                config: "{}".into()
            }
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"data_haven_set_device_name","name":"Desk"}"#).unwrap();
        assert_eq!(
            c,
            Command::DataHavenSetDeviceName {
                name: "Desk".into()
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"heart_rate_scan"}"#).unwrap();
        assert_eq!(c, Command::HeartRateScan);
        let c: Command =
            serde_json::from_str(r#"{"type":"heart_rate_pick","id":"A1","name":"Watch"}"#).unwrap();
        assert_eq!(
            c,
            Command::HeartRatePick {
                id: "A1".into(),
                name: "Watch".into()
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"heart_rate_forget"}"#).unwrap();
        assert_eq!(c, Command::HeartRateForget);
        let c: Command =
            serde_json::from_str(r#"{"type":"guided_task_start","task":"ground_truth"}"#).unwrap();
        assert_eq!(
            c,
            Command::GuidedTaskStart {
                task: crate::guided_task::GuidedTask::GroundTruth
            }
        );
        let c: Command =
            serde_json::from_str(r#"{"type":"guided_task_end","task":"ground_truth"}"#).unwrap();
        assert_eq!(
            c,
            Command::GuidedTaskEnd {
                task: crate::guided_task::GuidedTask::GroundTruth
            }
        );
        let c: Command = serde_json::from_str(r#"{"type":"guided_task_cancel"}"#).unwrap();
        assert_eq!(c, Command::GuidedTaskCancel);
        let c: Command =
            serde_json::from_str(r#"{"type":"ghost_pod_power_set","on":true}"#).unwrap();
        assert_eq!(c, Command::GhostPodPowerSet { on: true });
        assert!(serde_json::from_str::<Command>(r#"{"type":"wrist_link_set","on":true}"#).is_err());
        let c: Command = serde_json::from_str(r#"{"type":"traffic_open_folder"}"#).unwrap();
        assert_eq!(c, Command::TrafficOpenFolder);

        assert!(serde_json::from_str::<Command>(r#"{"type":"explode"}"#).is_err());
        assert!(serde_json::from_str::<Command>(r#"{"type":"nudge_speed"}"#).is_err());
    }
}

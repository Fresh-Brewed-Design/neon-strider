//! GROUND_TRUTH on the phone (#561): the desktop's calibration
//! (`calibration.rs`: tap runs, GAIT_SYNC, the guided walk, START FRESH and
//! DECK_GAIT) driven from the phone's System screen.
//!
//! The runs, the maths and the saved points are neon-core's, the same as the
//! PC's; this module only turns a press into the calibration call and the
//! calibration's state into the phone's card ([`CalibrationView`]), with
//! Rust's words and the buttons each moment offers, so the Kotlin screen only
//! draws. The words follow the dashboard's (`src/dashboard/system/calibration`).
//!
//! A tap is timed when the press reaches Rust (`Deck::calibrate`), before any
//! lock, as the desktop's `calibration_tap`. Only RUN (a point's, or the
//! guided walk's next speed) sets the belt's speed: it is the user's press,
//! and nothing here starts, resumes or stops the belt otherwise.
//!
//! The points save to the phone's database under the treadmill's key
//! (`calibrationPoints:<id>`), the key DATA_HAVEN pulls the PC's copy into.

use crate::calibration::{
    self, CalibrationGuideView, CalibrationPhase, CalibrationRunView, CalibrationSnapshot,
    CheckVerdict, GuideCheck, GuideMark, StepRunView, StepSource,
};
use crate::engine::OrchestratorState;
use crate::protocol::CalibrationPoint;

/// A press on the phone's GROUND_TRUTH card: the desktop's calibration
/// `Command`s that the phone offers.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum CalibrationPress {
    /// BELT_LOOP: the belt loop's length for this treadmill, cm.
    SetBelt { cm: f32 },
    /// START on "What's the fastest you'll walk?": open the guided walk.
    GuideStart { top_kmh: f32 },
    /// RUN on the walk's next speed: sets the belt there.
    GuideRun,
    /// NEXT on the walk's next speed: no run there.
    GuideSkip,
    /// END WALK, or CLOSE once every speed is done.
    GuideEnd,
    /// RUN (ADD RUN) on a saved point: a tap run at its speed.
    RunAt { kmh: f32 },
    /// TAP: the belt mark (or a footstep) passed.
    Tap,
    /// TAP AGAIN on a measured run.
    TapAgain,
    /// UNDO on a saved run.
    Undo,
    /// END RUN (leaves the belt going), NEXT in the walk, or CLOSE.
    RunClose,
    /// TAP STEPS or COUNT STEPS (TAP AGAIN, COUNT AGAIN on a saved stride).
    StepsStart,
    /// KEEP STRIDE: the stride stays as it was.
    StepsSkip,
    /// UNDO on the stride.
    StepsUndo,
    /// START FRESH: the points go aside for a new walk.
    StartFresh,
    /// RESTORE: the points set aside come back.
    Restore,
    /// KEEP NEW: the points set aside are deleted.
    KeepNew,
}

/// One reading on the card: a codename over its value.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalReading {
    pub label: String,
    pub value: String,
}

fn reading(label: &str, value: String) -> CalReading {
    CalReading {
        label: label.to_string(),
        value,
    }
}

/// A button the card offers now, with Rust's label.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalButton {
    pub press: CalibrationPress,
    pub label: String,
    /// What the press does, a verb and its object, lower case.
    pub plain: String,
    /// The way on (filled); the others are second thoughts (outlined).
    pub primary: bool,
}

fn button(press: CalibrationPress, label: &str, primary: bool) -> CalButton {
    let plain = match (&press, label) {
        (CalibrationPress::GuideRun, _) => "set belt speed",
        (CalibrationPress::GuideSkip, _) => "skip this speed",
        (CalibrationPress::GuideEnd, "CLOSE") => "close the walk",
        (CalibrationPress::GuideEnd, _) => "end the walk",
        (CalibrationPress::RunClose, "NEXT") => "skip this speed",
        (CalibrationPress::RunClose, "CLOSE") => "close the run",
        (CalibrationPress::RunClose, _) => "end the run",
        (CalibrationPress::Tap, _) => "tap footsteps",
        (CalibrationPress::TapAgain, _) => "restart the taps",
        (CalibrationPress::Undo, _) => "take back point",
        (CalibrationPress::StepsStart, "COUNT STEPS") => "count footsteps",
        (CalibrationPress::StepsStart, "TAP STEPS") => "time footsteps",
        (CalibrationPress::StepsStart, _) => "measure again",
        (CalibrationPress::StepsSkip, _) => "keep the stride",
        (CalibrationPress::StepsUndo, _) => "restore the point",
        (CalibrationPress::StartFresh, _) => "set points aside",
        (CalibrationPress::Restore, _) => "bring points back",
        (CalibrationPress::KeepNew, _) => "delete old points",
        _ => "",
    };
    CalButton {
        press,
        label: label.to_string(),
        plain: plain.to_string(),
        primary,
    }
}

/// One saved point.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalPointRow {
    /// Deck km/h.
    pub kmh: f32,
    pub readings: Vec<CalReading>,
    /// DECK_GAIT's lines, when the stride was learned.
    pub lines: Vec<String>,
    /// RUN's label (ADD RUN on a point a belt run timed, RUN on a
    /// stride-only one); none while a run or walk is open or nothing is linked.
    pub run_label: Option<String>,
}

/// How a speed of the guided walk stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum ChipMark {
    /// The speed RUN goes to next.
    Next,
    Pending,
    Saved,
    Skipped,
}

/// One speed of the guided walk.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct GuideChip {
    /// "2.8", the speed the deck ran once measured.
    pub label: String,
    pub mark: ChipMark,
}

/// The guided walk from the deck's slowest speed to the user's top speed.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalGuideCard {
    /// "WALK 0.6 TO 5.0 km/h".
    pub title: String,
    pub chips: Vec<GuideChip>,
    pub note: Option<String>,
    /// One line per midpoint check.
    pub checks: Vec<String>,
    /// Once every speed is done: what was calibrated and how far off it is.
    pub summary: Vec<String>,
    /// What RUN does next, while no run is open.
    pub hint: Option<String>,
    pub buttons: Vec<CalButton>,
}

/// GAIT_SYNC, the footstep phase on a measured run.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalStepsCard {
    pub readings: Vec<CalReading>,
    /// 0 to 1: agreeing footsteps, or the seconds the deck has counted.
    pub progress: f32,
    pub lines: Vec<String>,
    pub note: Option<String>,
    pub buttons: Vec<CalButton>,
}

/// A tap run.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalRunCard {
    /// SPIN_UP, TAPPING or MEASURED.
    pub word: String,
    pub readings: Vec<CalReading>,
    /// 0 to 1: agreeing times between passes, while tapping.
    pub progress: f32,
    pub lines: Vec<String>,
    pub note: Option<String>,
    pub buttons: Vec<CalButton>,
    /// GAIT_SYNC, once the run's point is saved or its steps started.
    pub steps: Option<CalStepsCard>,
    /// The phase's line and the button that starts it, before it starts.
    pub steps_offer: Option<String>,
}

/// GROUND_TRUTH as the phone's System screen shows it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct CalibrationView {
    /// A treadmill is known, so a belt loop and points are kept for it.
    pub treadmill: bool,
    /// The treadmill is linked, so RUN can set the belt.
    pub linked: bool,
    pub belt_cm: Option<f32>,
    pub min_belt_cm: f32,
    pub max_belt_cm: f32,
    /// The guided walk's top speed: from the deck's slowest to its top.
    pub slow_kmh: f32,
    pub max_kmh: f32,
    /// What the card asks for now, in plain words.
    pub lines: Vec<String>,
    /// "What's the fastest you'll walk?" is offered.
    pub guide_offered: bool,
    pub points: Vec<CalPointRow>,
    /// Under the points, once, while any shows DECK_GAIT.
    pub learned_note: Option<String>,
    /// START FRESH, RESTORE or KEEP NEW, with their lines.
    pub fresh_lines: Vec<String>,
    pub fresh_buttons: Vec<CalButton>,
    pub guide: Option<CalGuideCard>,
    pub run: Option<CalRunCard>,
    /// The big TAP target and the volume-down key take a tap now.
    pub listening: bool,
}

/// What a press leaves to save in the phone's database.
pub enum Saved {
    Nothing,
    Points(Vec<CalibrationPoint>),
    /// START FRESH, RESTORE and KEEP NEW's own save.
    Fresh(calibration::FreshSave),
    /// BELT_LOOP, cm, checked as it saves (`calibration::set_belt`).
    Belt(f32),
}

/// What a press does, apart from saving: the calibration's own calls, as the
/// desktop's `snapshot/commands.rs` makes them. `snap` is the card's last
/// state; `linked` gates every press that sets the belt; `at` is when the
/// press reached Rust.
pub fn press(
    state: &mut OrchestratorState,
    press: &CalibrationPress,
    snap: &CalibrationSnapshot,
    linked: bool,
    at: std::time::Instant,
) -> Result<Saved, String> {
    let need_link = || {
        if linked {
            Ok(())
        } else {
            Err("Link your treadmill first.".to_string())
        }
    };
    let points = |p: Vec<CalibrationPoint>| Saved::Points(p);
    Ok(match *press {
        CalibrationPress::SetBelt { cm } => Saved::Belt(cm),
        CalibrationPress::GuideStart { top_kmh } => {
            calibration::guide_start(state, top_kmh)?;
            Saved::Nothing
        }
        CalibrationPress::GuideRun => {
            need_link()?;
            calibration::guide_run(state)?;
            Saved::Nothing
        }
        CalibrationPress::GuideSkip => {
            calibration::guide_skip()?;
            Saved::Nothing
        }
        CalibrationPress::GuideEnd => {
            calibration::close_all();
            Saved::Nothing
        }
        CalibrationPress::RunAt { kmh } => {
            need_link()?;
            calibration::run_start(state, kmh)?;
            Saved::Nothing
        }
        CalibrationPress::Tap => calibration::tap(state, at)?.map_or(Saved::Nothing, points),
        CalibrationPress::TapAgain => calibration::retap(state)?.map_or(Saved::Nothing, points),
        CalibrationPress::Undo => points(calibration::undo(state)?),
        CalibrationPress::RunClose => {
            // In the walk, closing a run with no saved point skips its speed,
            // as the dashboard's NEXT does.
            let measured = snap.run.as_ref().is_some_and(|r| r.result.is_some());
            if snap.guide.is_some() && !measured {
                calibration::guide_skip()?;
            } else {
                calibration::close();
            }
            Saved::Nothing
        }
        CalibrationPress::StepsStart => {
            calibration::steps_start(state)?.map_or(Saved::Nothing, points)
        }
        CalibrationPress::StepsSkip => {
            calibration::steps_skip()?;
            Saved::Nothing
        }
        CalibrationPress::StepsUndo => points(calibration::steps_undo(state)?),
        CalibrationPress::StartFresh => Saved::Fresh(calibration::start_fresh(state)?),
        CalibrationPress::Restore => Saved::Fresh(calibration::restore(state)?),
        CalibrationPress::KeepNew => Saved::Fresh(calibration::keep_new()?),
    })
}

/// Seconds as m:ss.t for a run's clock (the dashboard's `chrono`).
fn chrono(seconds: f32) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round() as u32;
    let m = tenths / 600;
    let rest = (tenths - m * 600) as f32 / 10.0;
    format!("{m}:{rest:04.1}")
}

/// A deck within this much of the belt reads as matching it: half a percent
/// is under the deck's own 0.1 km/h step at a walk.
const MATCH_PCT: f32 = 0.5;

/// The plain-words result of a tap run (the dashboard's `deckVerdict`).
fn verdict(speed_kmh: f32, real_kmh: f32, reported_kmh: f32, status: &str) -> String {
    let pct = (real_kmh / reported_kmh - 1.0) * 100.0;
    let at = format!("At {speed_kmh:.1} km/h");
    if !pct.is_finite() {
        return format!("{at} the taps gave no speed. {status}.");
    }
    if pct.abs() < MATCH_PCT {
        return format!("{at} your belt matches your treadmill's display. {status}.");
    }
    let size = if pct.abs() < 10.0 {
        format!("{:.1}", pct.abs())
    } else {
        format!("{:.0}", pct.abs())
    };
    let way = if pct < 0.0 { "slower" } else { "faster" };
    format!("{at} your belt runs {size}% {way} than your treadmill shows. {status}.")
}

fn dropped_line(dropped: u32, what: &str) -> Option<String> {
    match dropped {
        0 => None,
        1 => Some(format!("1 {what} dropped as a miss or a double.")),
        n => Some(format!("{n} {what}s dropped as misses or doubles.")),
    }
}

/// Speeds as plain words: "0.6, 2.8 and 5.0 km/h".
fn speed_list(kmh: &[f32]) -> String {
    let s: Vec<String> = kmh.iter().map(|k| format!("{k:.1}")).collect();
    match s.split_last() {
        None => "no km/h".into(),
        Some((last, [])) => format!("{last} km/h"),
        Some((last, rest)) => format!("{} and {last} km/h", rest.join(", ")),
    }
}

/// One line per midpoint check (the dashboard's `checkLine`).
fn check_line(c: &GuideCheck, tolerance_pct: f32) -> String {
    let span = format!("{:.1} to {:.1} km/h", c.lo_kmh, c.hi_kmh);
    let at = format!("{:.1}", c.ran_kmh.unwrap_or(c.mid_kmh));
    let off = c.error_pct.map(|e| format!("{e:.1}%")).unwrap_or_default();
    match c.verdict {
        CheckVerdict::Pending => match c.halfway_kmh {
            None => format!("{span}: the check at {at} km/h waits for RUN."),
            Some(h) => format!(
                "{span}: your treadmill skips {h:.1}, so the check at {at} km/h waits for RUN."
            ),
        },
        CheckVerdict::Agreed => {
            format!("{span}: {off} off at {at} km/h, within {tolerance_pct:.1}%.")
        }
        CheckVerdict::Split => format!("{span}: {off} off at {at} km/h. {at} km/h is now a point."),
        CheckVerdict::AtLimit => {
            format!("{span}: {off} off at {at} km/h after the last check level.")
        }
        CheckVerdict::Skipped => {
            format!("{span}: the check at {at} km/h was skipped, so the error there is unknown.")
        }
    }
}

/// The walk's summary once every speed is done (the dashboard's `guideSummary`).
fn guide_summary(g: &CalibrationGuideView) -> Vec<String> {
    let saved: Vec<f32> = g
        .speeds
        .iter()
        .filter(|s| s.mark == GuideMark::Saved)
        .map(|s| s.ran_kmh.unwrap_or(s.kmh))
        .collect();
    let mut lines = vec![if saved.is_empty() {
        "No speed was calibrated.".to_string()
    } else {
        format!("Calibrated {}.", speed_list(&saved))
    }];
    if let Some(err) = g.remaining_error_pct {
        lines.push(if err <= g.tolerance_pct {
            format!("Between the calibrated speeds, distance is within {err:.1}% of your belt.")
        } else {
            format!("Distance is still up to {err:.1}% off between some calibrated speeds.")
        });
    } else if saved.len() >= 2 && g.checks.is_empty() {
        lines
            .push("Your treadmill has no speed between the two calibrated speeds to check.".into());
    }
    if g.checks.iter().any(|c| c.verdict == CheckVerdict::Skipped) {
        lines.push("A skipped check leaves the distance error at its midpoint unknown.".into());
    }
    if g.checks
        .iter()
        .any(|c| matches!(c.verdict, CheckVerdict::Agreed | CheckVerdict::AtLimit))
    {
        lines.push(
            "Each check run measured the error halfway between two calibrated speeds.".into(),
        );
    }
    lines
}

/// DECK_GAIT's lines on a point (the dashboard's `learnedLines`).
fn learned_lines(p: &CalibrationPoint) -> Vec<String> {
    if p.learned_walks == 0 {
        return vec![];
    }
    let walks = if p.learned_walks == 1 {
        "1 walk".to_string()
    } else {
        format!("{} walks", p.learned_walks)
    };
    let mut lines = vec![format!(
        "Stride learned from your treadmill's steps over {walks}."
    )];
    if p.stride_only {
        let kmh = format!("{:.1}", p.speed);
        lines.push(format!("No belt run at {kmh} km/h yet."));
        lines.push(format!("Distance at {kmh} km/h follows your belt points."));
    }
    lines
}

fn guide_card(g: &CalibrationGuideView, run_open: bool, linked: bool) -> CalGuideCard {
    let done = g.next_kmh.is_none();
    let same = |a: f32, b: f32| (a - b).abs() < 0.05;
    let chips = g
        .speeds
        .iter()
        .map(|s| GuideChip {
            label: format!("{:.1}", s.ran_kmh.unwrap_or(s.kmh)),
            mark: match s.mark {
                _ if g.next_kmh.is_some_and(|n| same(n, s.kmh)) => ChipMark::Next,
                GuideMark::Pending => ChipMark::Pending,
                GuideMark::Saved => ChipMark::Saved,
                GuideMark::Skipped => ChipMark::Skipped,
            },
        })
        .collect();
    let mut buttons = vec![];
    let mut hint = None;
    if let (Some(next), false) = (g.next_kmh, run_open) {
        let is_check = g
            .checks
            .iter()
            .any(|c| c.verdict == CheckVerdict::Pending && same(c.mid_kmh, next));
        hint = Some(if is_check {
            "A check run measures the distance error halfway between two calibrated speeds."
                .to_string()
        } else {
            format!("RUN sets your belt to the next speed, {next:.1} km/h.")
        });
        if linked {
            buttons.push(button(
                CalibrationPress::GuideRun,
                &format!("RUN {next:.1} km/h"),
                true,
            ));
        }
        buttons.push(button(CalibrationPress::GuideSkip, "NEXT", false));
    }
    buttons.push(button(
        CalibrationPress::GuideEnd,
        if done { "CLOSE" } else { "END WALK" },
        done,
    ));
    CalGuideCard {
        title: format!("WALK {:.1} TO {:.1} km/h", g.slow_kmh, g.top_kmh),
        chips,
        note: g.note.clone(),
        checks: g
            .checks
            .iter()
            .map(|c| check_line(c, g.tolerance_pct))
            .collect(),
        summary: if done { guide_summary(g) } else { vec![] },
        hint,
        buttons,
    }
}

fn steps_card(s: &StepRunView, kmh: f32, snap: &CalibrationSnapshot) -> CalStepsCard {
    let limits = &snap.limits;
    let counting = s.source == StepSource::Deck;
    let cadence = s
        .cadence_spm
        .map_or("--".into(), |c| format!("{c:.0} /min"));
    let stride = s.stride_cm.map_or("--".into(), |c| format!("{c:.1} cm"));
    let readings = vec![
        reading("STEPS", s.steps.to_string()),
        reading("CADENCE", cadence),
        reading("STRIDE", stride),
        reading("TIME", chrono(s.elapsed_s)),
    ];
    let mut lines = vec![];
    let mut buttons = vec![];
    let speed = format!("{kmh:.1}");
    let progress;
    if let Some(r) = &s.result {
        progress = 1.0;
        lines.push(if s.undone {
            format!("UNDO restored the {speed} km/h point to your belt run's result.")
        } else {
            format!(
                "Stride {:.1} cm at {:.0} steps a minute for {speed} km/h{}. Saved.",
                r.point.stride_length_cm,
                r.cadence_spm.unwrap_or(0.0),
                if counting {
                    ", from your treadmill's count"
                } else {
                    ""
                }
            )
        });
        if s.saved {
            buttons.push(button(CalibrationPress::StepsUndo, "UNDO", true));
        }
        buttons.push(button(
            CalibrationPress::StepsStart,
            if snap.deck_counts {
                "COUNT AGAIN"
            } else {
                "TAP AGAIN"
            },
            false,
        ));
    } else if counting {
        progress = (s.elapsed_s / limits.deck_span_s as f32).clamp(0.0, 1.0);
        lines.push(format!(
            "Walk as you do. Your treadmill counts your footsteps at {speed} km/h."
        ));
        lines.push(match s.spread_pct {
            None => format!(
                "GAIT_SYNC settles once {} s of steps agree within {:.0}%.",
                limits.deck_span_s, limits.deck_agree_pct
            ),
            Some(p) => format!(
                "The last two half minutes are {p:.1}% apart. GAIT_SYNC ends at {:.0}%.",
                limits.deck_agree_pct
            ),
        });
        if let Some(d) = match s.doubles {
            0 => None,
            1 => Some("1 double count dropped.".to_string()),
            n => Some(format!("{n} double counts dropped.")),
        } {
            lines.push(d);
        }
        lines.push("TAP INSTEAD, or volume down, switches to tapping footsteps.".into());
        buttons.push(button(CalibrationPress::Tap, "TAP INSTEAD", false));
        buttons.push(button(CalibrationPress::StepsSkip, "KEEP STRIDE", false));
    } else {
        progress = (s.kept as f32 / limits.min_steps as f32).clamp(0.0, 1.0);
        lines.push(
            "Tap each footstep, left and right. GAIT_SYNC ends by itself once the steps agree."
                .into(),
        );
        lines.push(format!(
            "{} of {} agreeing times between footsteps.",
            s.kept, limits.min_steps
        ));
        lines.extend(dropped_line(s.dropped, "footstep"));
        buttons.push(button(CalibrationPress::StepsSkip, "KEEP STRIDE", false));
    }
    CalStepsCard {
        readings,
        progress,
        lines,
        note: s.note.clone(),
        buttons,
    }
}

fn run_card(
    run: &CalibrationRunView,
    snap: &CalibrationSnapshot,
    shown_kmh: f32,
    in_guide: bool,
) -> CalRunCard {
    let limits = &snap.limits;
    let word = match run.phase {
        CalibrationPhase::Settling => "SPIN_UP",
        CalibrationPhase::Tapping => "TAPPING",
        CalibrationPhase::Measured => "MEASURED",
    };
    let mut lines = vec![];
    let mut buttons = vec![];
    let readings;
    let progress;
    if let Some(r) = &run.result {
        progress = 1.0;
        lines.push(verdict(
            r.point.speed,
            r.real_kmh,
            r.reported_kmh,
            if run.saved { "Saved" } else { "Undone" },
        ));
        readings = vec![
            reading("REAL", format!("{:.2} km/h", r.real_kmh)),
            reading("SHOWN", format!("{:.2} km/h", r.reported_kmh)),
            reading("FACTOR", format!("{:.3}x", r.point.distance_scale)),
            reading("PASSES", run.passes.to_string()),
        ];
        lines.extend(dropped_line(run.dropped, "tap"));
        if run.saved {
            buttons.push(button(CalibrationPress::Undo, "UNDO", false));
        }
        buttons.push(button(CalibrationPress::TapAgain, "TAP AGAIN", false));
        // In the walk, its own card has RUN and NEXT for the speed.
        if !in_guide {
            buttons.push(button(CalibrationPress::RunClose, "CLOSE", true));
        }
    } else {
        progress = (run.kept as f32 / limits.min_agreeing as f32).clamp(0.0, 1.0);
        readings = vec![
            reading("SHOWN", format!("{shown_kmh:.1} km/h")),
            reading(
                "REAL",
                run.measured_kmh
                    .map_or("--".into(), |k| format!("{k:.2} km/h")),
            ),
            reading("PASSES", run.passes.to_string()),
            reading("TIME", chrono(run.elapsed_s)),
        ];
        lines.push(match run.phase {
            CalibrationPhase::Settling => format!(
                "When your belt is steady at {:.1} km/h, tap each time the mark passes.",
                run.target_kmh
            ),
            _ => "Keep tapping each time the mark passes. The run ends by itself once the times agree."
                .into(),
        });
        lines.push("TAP, or volume down, takes a pass.".into());
        lines.push(format!(
            "{} of {} agreeing times between passes.",
            run.kept, limits.min_agreeing
        ));
        if let (Some(shown), Some(real)) = (run.reported_kmh, run.measured_kmh) {
            lines.push(format!(
                "Your treadmill shows {shown:.1} km/h. Your belt measures {real:.2} km/h."
            ));
        }
        lines.extend(dropped_line(run.dropped, "tap"));
        buttons.push(button(
            CalibrationPress::RunClose,
            if in_guide { "NEXT" } else { "END RUN" },
            false,
        ));
        lines.push(if in_guide {
            "NEXT moves on and leaves your belt going.".into()
        } else {
            "END RUN leaves your belt going.".into()
        });
    }
    let ran_kmh = run
        .result
        .as_ref()
        .map_or(run.target_kmh, |r| r.point.speed);
    let steps = run.steps.as_ref().map(|s| steps_card(s, ran_kmh, snap));
    // The stride joins the point the belt run saved; once UNDO took that
    // back, TAP AGAIN on the belt comes first.
    let steps_offer = (run.steps.is_none() && run.saved).then(|| {
        if snap.deck_counts {
            format!(
                "GAIT_SYNC: your treadmill counts your footsteps to measure your stride at {ran_kmh:.1} km/h."
            )
        } else {
            format!(
                "GAIT_SYNC: tap each footstep, left and right, to measure your stride at {ran_kmh:.1} km/h."
            )
        }
    });
    if steps_offer.is_some() {
        buttons.insert(
            0,
            button(
                CalibrationPress::StepsStart,
                if snap.deck_counts {
                    "COUNT STEPS"
                } else {
                    "TAP STEPS"
                },
                true,
            ),
        );
        // One way on: GAIT_SYNC takes the filled button.
        for b in buttons.iter_mut().skip(1) {
            b.primary = false;
        }
    }
    CalRunCard {
        word: word.to_string(),
        readings,
        progress,
        lines,
        note: run.note.clone(),
        buttons,
        steps,
        steps_offer,
    }
}

/// The card. `snap` is `calibration::snapshot` from the last status frame;
/// `slow_kmh` the deck's slowest speed and `max_kmh` its top, for the walk's
/// top speed.
pub fn view(
    state: &OrchestratorState,
    snap: &CalibrationSnapshot,
    linked: bool,
    slow_kmh: f32,
    max_kmh: f32,
) -> CalibrationView {
    let run_open = snap.run.is_some();
    let walk_open = snap.guide.is_some() || snap.sweep.is_some();
    let busy = run_open || walk_open;
    let mut points: Vec<&CalibrationPoint> = state.calibration_points.iter().collect();
    points.sort_by(|a, b| a.speed.total_cmp(&b.speed));
    let rows: Vec<CalPointRow> = points
        .iter()
        .map(|p| {
            let mut readings = vec![
                reading("SPEED", format!("{:.1} km/h", p.speed)),
                reading("STRIDE", format!("{:.1} cm", p.stride_length_cm)),
            ];
            if !p.stride_only {
                readings.push(reading("FACTOR", format!("{:.3}x", p.distance_scale)));
                readings.push(reading("RUNS", p.runs.max(1).to_string()));
            }
            CalPointRow {
                kmh: p.speed,
                readings,
                lines: learned_lines(p),
                run_label: (linked && !busy && snap.belt_cm.is_some())
                    .then(|| if p.stride_only { "RUN" } else { "ADD RUN" }.to_string()),
            }
        })
        .collect();
    let learned_note = points
        .iter()
        .any(|p| p.learned_walks > 0)
        .then(|| "A GAIT_SYNC run at a point's speed replaces its learned stride.".to_string());

    let mut lines = vec![];
    if !snap.belt_treadmill {
        lines.push(
            "Link your treadmill to calibrate it. Its belt loop and points are kept for it.".into(),
        );
    } else if snap.belt_cm.is_none() {
        lines.push("Measure your belt loop: the belt's whole length, around both rollers.".into());
        lines.push("Put a mark on the belt, such as tape, to tap as it passes.".into());
    } else if !busy {
        lines.push("GROUND_TRUTH times your belt to make distance true.".into());
        lines.push("What's the fastest you'll walk? The walk times your slowest speed and that one, then checks between them.".into());
        if !linked {
            lines.push("Link your treadmill to run the walk.".into());
        }
    }
    let guide_offered = snap.belt_cm.is_some() && !busy;

    let (fresh_lines, fresh_buttons) = match snap.aside_count {
        Some(n) => (
            vec![
                format!(
                    "POINTS_ASIDE: {n} old {} kept.",
                    if n == 1 { "point" } else { "points" }
                ),
                "RESTORE brings the old points back. KEEP NEW deletes them.".into(),
            ],
            vec![
                button(CalibrationPress::Restore, "RESTORE", false),
                button(CalibrationPress::KeepNew, "KEEP NEW", false),
            ],
        ),
        None if !busy && !rows.is_empty() && snap.belt_treadmill => (
            vec![
                "START FRESH sets your saved points aside for a new walk.".into(),
                "Nothing is deleted. You can bring your points back later.".into(),
            ],
            vec![button(CalibrationPress::StartFresh, "START FRESH", false)],
        ),
        None => (vec![], vec![]),
    };

    let in_guide = snap.guide.is_some();
    let shown_kmh = state.hardware_speed;
    CalibrationView {
        treadmill: snap.belt_treadmill,
        linked,
        belt_cm: snap.belt_cm,
        min_belt_cm: snap.limits.min_belt_cm,
        max_belt_cm: snap.limits.max_belt_cm,
        slow_kmh,
        max_kmh,
        lines,
        guide_offered,
        points: rows,
        learned_note,
        fresh_lines,
        fresh_buttons,
        guide: snap.guide.as_ref().map(|g| guide_card(g, run_open, linked)),
        run: snap
            .run
            .as_ref()
            .map(|r| run_card(r, snap, shown_kmh, in_guide)),
        listening: snap.run.as_ref().is_some_and(|r| {
            r.result.is_none() || r.steps.as_ref().is_some_and(|s| s.result.is_none())
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_says_what_it_does() {
        use CalibrationPress as P;
        let offered = [
            (P::GuideRun, "RUN 3.0 km/h"),
            (P::GuideSkip, "NEXT"),
            (P::GuideEnd, "END WALK"),
            (P::GuideEnd, "CLOSE"),
            (P::RunClose, "NEXT"),
            (P::RunClose, "END RUN"),
            (P::RunClose, "CLOSE"),
            (P::Tap, "TAP INSTEAD"),
            (P::TapAgain, "TAP AGAIN"),
            (P::Undo, "UNDO"),
            (P::StepsStart, "TAP STEPS"),
            (P::StepsStart, "COUNT STEPS"),
            (P::StepsStart, "TAP AGAIN"),
            (P::StepsStart, "COUNT AGAIN"),
            (P::StepsSkip, "KEEP STRIDE"),
            (P::StepsUndo, "UNDO"),
            (P::StartFresh, "START FRESH"),
            (P::Restore, "RESTORE"),
            (P::KeepNew, "KEEP NEW"),
        ];
        for (press, label) in offered {
            let b = button(press, label, false);
            assert!(!b.plain.is_empty(), "{label}");
            assert_eq!(b.plain, b.plain.to_lowercase(), "{label}");
        }
    }

    #[test]
    fn a_runs_clock_reads_minutes_and_tenths() {
        assert_eq!(chrono(0.0), "0:00.0");
        assert_eq!(chrono(65.43), "1:05.4");
    }

    #[test]
    fn the_verdict_reads_as_the_dashboards() {
        assert_eq!(
            verdict(3.0, 3.0, 3.0, "Saved"),
            "At 3.0 km/h your belt matches your treadmill's display. Saved."
        );
        assert_eq!(
            verdict(3.0, 2.4, 3.0, "Saved"),
            "At 3.0 km/h your belt runs 20% slower than your treadmill shows. Saved."
        );
        assert_eq!(
            verdict(4.0, 4.2, 4.0, "Undone"),
            "At 4.0 km/h your belt runs 5.0% faster than your treadmill shows. Undone."
        );
    }

    #[test]
    fn speeds_read_as_a_list() {
        assert_eq!(speed_list(&[0.6]), "0.6 km/h");
        assert_eq!(speed_list(&[0.6, 2.8, 5.0]), "0.6, 2.8 and 5.0 km/h");
    }

    #[test]
    fn dropped_taps_are_counted_in_words() {
        assert_eq!(dropped_line(0, "tap"), None);
        assert_eq!(
            dropped_line(1, "tap").as_deref(),
            Some("1 tap dropped as a miss or a double.")
        );
        assert_eq!(
            dropped_line(3, "footstep").as_deref(),
            Some("3 footsteps dropped as misses or doubles.")
        );
    }
}

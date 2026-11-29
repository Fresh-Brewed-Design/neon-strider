//! GROUND_TRUTH's footstep phase: after a belt run has timed the belt at a
//! speed, GAIT_SYNC measures the stride at that speed. The stride is the
//! belt's measured speed over the cadence, saved by itself for the run's
//! speed with the belt's factor left as it is
//! (`averaged_point(.., factor_counted = false)`), through the same save and
//! UNDO as a belt run (`with_result_saved`, `with_save_undone`). Nothing here
//! ever sends anything to the treadmill.
//!
//! The footsteps come from one of two places ([`StepSource`]):
//!
//! - **The deck's counter.** On a deck whose step counter is live
//!   (`footfall::FootfallTracker::live`), the user just walks: each status
//!   frame's real steps (doubles dropped by `footfall.rs`) are counted, and
//!   the phase ends by itself once the cadence settles: the steps span
//!   [`DECK_SPAN`] and the two newest [`DECK_WINDOW`]s agree within
//!   [`DECK_AGREE`]. A counter reset starts a new stretch and loses no time;
//!   [`DECK_QUIET`] with no step starts the count over. A deck counter that
//!   stops being live (a new link) falls back to tapping, and a tap while
//!   the deck counts switches to tapping too.
//! - **Taps.** On a deck that counts nothing the user taps each footstep
//!   (both feet) for about 20 steps, with the same inputs and the same
//!   maths as the belt taps (`tap.rs`): missed and doubled taps are dropped
//!   against the median time between steps, and the kept times give the
//!   cadence. Their mean is used, not their median: left and right steps
//!   alternate two slightly different times, and a median picks one foot's
//!   time whenever the count is uneven, while the mean sits between the two.
//!   A tapping phase with no tap yet moves to the deck's count as soon as the
//!   counter is live.

use super::tap::{self, Rules};
use super::{
    averaged_point, in_range, summarize_samples, CalibrationPhase, CalibrationResult, SavedPoint,
    MAX_STRIDE_CM, MIN_STRIDE_CM, SAME_SPEED_KMH, STOPPED_BELOW_KMH,
};
use crate::footfall::Footfalls;
use crate::protocol::CalibrationPoint;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Kept times between steps a step run needs. Left and right steps often
/// differ by a few percent; twenty times are ten of each foot, so the median
/// sits between the two. At a walk's two steps a second they take about 10 s,
/// the "about 20 steps" the step asks for.
pub const MIN_STEPS: usize = 20;

/// The kept times must agree this closely: their standard error over the
/// median. The stride is the belt's speed over the cadence, so the two errors
/// add: the belt is held to 1 % (`tap::MAX_STANDARD_ERROR`), and 1.5 % here
/// keeps both together under the 2 % the calibration aims for (the root of
/// 1² + 1.5² is about 1.8). A footstep lands less evenly than a mark on a
/// belt, so a tighter bound would keep a walker tapping for a minute or more.
pub const MAX_STEP_STANDARD_ERROR: f32 = 0.015;

/// The rules a step run finishes by.
pub const STEPS: Rules = Rules {
    min_agreeing: MIN_STEPS,
    max_standard_error: MAX_STEP_STANDARD_ERROR,
};

/// The deck's count is judged over windows this long: the cadence of the
/// newest one against the one before. Settled against the traffic
/// recordings of the Jogwell Ares 11 Elite (2026-11-15 to 2026-11-28: four
/// steady walks of 5 to 10 minutes at 1.9 and 2.0 km/h, 88 to 95 steps a
/// minute, and 9 minutes at 1.0 km/h, 80 a minute), starting the phase every
/// 5 s along each walk and comparing the settled cadence with the next
/// 3 minutes' mean:
/// - 10 s windows: off by 1.2 to 2.6 % (median) and 4.6 to 6.1 % (90th
///   percentile). A walker's cadence wanders that much over 10 s.
/// - 20 s windows: 0.8 to 2.0 % and 3.0 to 3.7 %.
/// - 30 s windows: 0.6 to 1.8 % and 2.0 to 3.1 %, settled 60 to 68 s in.
///
/// 30 s keeps the cadence about as close as the tapped one
/// ([`MAX_STEP_STANDARD_ERROR`]) for a minute of walking with nothing to do.
/// The 1.0 km/h walk stays 2 to 8 % off at any window: a shuffle that slow
/// has no steady cadence.
pub const DECK_WINDOW: Duration = Duration::from_secs(30);

/// The counted steps must span this long before the cadence can settle: two
/// full [`DECK_WINDOW`]s to compare.
pub const DECK_SPAN: Duration = Duration::from_secs(60);

/// The two newest windows' cadences must agree this closely, over their
/// mean. In the recordings 30 s windows settled at the first chance at 3 %
/// (60.3 to 60.5 s, median) and rarely needed more than 8 s past it; 3 % of
/// a cadence of 90 is under 3 steps a minute.
pub const DECK_AGREE: f32 = 0.03;

/// No real step for this long while the deck counts starts the count over:
/// the walker stepped off or stopped. Across five recordings (about 3,500
/// steps) the longest gap between steps while walking was 2.4 s (#468), so
/// 3 s never cuts into a walk.
pub const DECK_QUIET: Duration = Duration::from_secs(3);

/// Where a step run's footsteps come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum StepSource {
    /// The user taps each footstep (TAP, Space or the shortcut).
    Taps,
    /// The deck's live step counter, doubles dropped.
    Deck,
}

/// Cadence (steps a minute) and stride (cm) from a belt really moving at
/// `real_kmh` and a typical `step_s` between footsteps. A stride
/// outside `MIN_STRIDE_CM..=MAX_STRIDE_CM` is refused with the reason.
pub fn stride_from(real_kmh: f32, step_s: f64) -> Result<(f32, f32), String> {
    if !(step_s.is_finite() && step_s > 0.0) {
        return Err("Tap each footstep, left and right.".into());
    }
    let cadence_spm = (60.0 / step_s) as f32;
    let stride_cm = (real_kmh as f64 / 3.6 * step_s * 100.0) as f32;
    if !in_range(stride_cm, MIN_STRIDE_CM, MAX_STRIDE_CM) {
        return Err(format!(
            "The taps give a stride of {stride_cm:.0} cm, outside {MIN_STRIDE_CM:.0} to {MAX_STRIDE_CM:.0} cm, so tapping starts again. Tap every footstep, left and right."
        ));
    }
    Ok((cadence_spm, stride_cm))
}

/// [`stride_from`] for the deck's count, with the reason in its words.
fn stride_from_deck(real_kmh: f32, step_s: f64) -> Result<(f32, f32), String> {
    stride_from(real_kmh, step_s).map_err(|_| {
        let stride_cm = real_kmh as f64 / 3.6 * step_s * 100.0;
        format!(
            "Deck steps gave a {stride_cm:.0} cm stride, outside {MIN_STRIDE_CM:.0} to {MAX_STRIDE_CM:.0} cm, so counting starts over."
        )
    })
}

/// The mean time between steps from `from` to `to`, over unbroken stretches
/// of step times (a counter reset breaks one): the stretches' time over
/// their gaps, so the time across a reset counts for nothing. None with no
/// gap in the span.
fn mean_step_s(stretches: &[Vec<Instant>], from: Instant, to: Instant) -> Option<f64> {
    let (mut gaps, mut secs) = (0usize, 0.0f64);
    for stretch in stretches {
        let mut inside = stretch.iter().filter(|t| **t >= from && **t <= to);
        let Some(first) = inside.next() else {
            continue;
        };
        let (n, last) = inside.fold((0usize, *first), |(n, _), t| (n + 1, *t));
        gaps += n;
        secs += last.duration_since(*first).as_secs_f64();
    }
    (gaps > 0 && secs > 0.0).then(|| secs / gaps as f64)
}

/// The deck's count so far: real step times in unbroken stretches, newest
/// last, kept back to two windows before the newest step.
#[derive(Debug, Clone, PartialEq, Default)]
struct DeckCount {
    stretches: Vec<Vec<Instant>>,
    /// The first step counted, for the span and the clock.
    first: Option<Instant>,
    /// The newest step counted.
    newest: Option<Instant>,
    /// When the frame with the newest step arrived, for [`DECK_QUIET`].
    heard: Option<Instant>,
    /// Real steps counted.
    steps: u32,
    /// Counts dropped as doubles.
    doubles: u32,
}

impl DeckCount {
    /// A counter reset: the steps after it start a new stretch.
    fn break_stretch(&mut self) {
        if self.stretches.last().is_some_and(|s| !s.is_empty()) {
            self.stretches.push(vec![]);
        }
    }

    fn add(&mut self, f: &Footfalls) {
        if self.stretches.is_empty() {
            self.stretches.push(vec![]);
        }
        for t in f.step_times() {
            self.stretches.last_mut().expect("a stretch").push(t);
            self.first.get_or_insert(t);
            self.newest = Some(t);
            self.heard = Some(f.at);
            self.steps += 1;
        }
        // Only the two newest windows are ever read.
        if let Some(cut) = self.newest.and_then(|n| n.checked_sub(DECK_WINDOW * 2)) {
            for s in &mut self.stretches {
                s.retain(|t| *t >= cut);
            }
            let newest = self.stretches.pop();
            self.stretches.retain(|s| !s.is_empty());
            self.stretches.extend(newest);
        }
    }

    /// The span from the first step to the newest.
    fn span(&self) -> Duration {
        match (self.first, self.newest) {
            (Some(a), Some(b)) => b.duration_since(a),
            _ => Duration::ZERO,
        }
    }

    /// The two newest windows' mean step times, once the steps span
    /// [`DECK_SPAN`].
    fn windows(&self) -> Option<(f64, f64)> {
        let newest = self.newest?;
        if self.span() < DECK_SPAN {
            return None;
        }
        let older = mean_step_s(
            &self.stretches,
            newest - DECK_WINDOW * 2,
            newest - DECK_WINDOW,
        )?;
        let newer = mean_step_s(&self.stretches, newest - DECK_WINDOW, newest)?;
        Some((older, newer))
    }

    /// How far apart the two newest windows' cadences are, over their mean.
    fn spread(&self) -> Option<f64> {
        let (a, b) = self.windows()?;
        Some((a - b).abs() / ((a + b) / 2.0))
    }

    /// The mean step time over the steps kept (the two newest windows).
    fn mean_step_s(&self) -> Option<f64> {
        let (first, newest) = (self.first?, self.newest?);
        let from = newest
            .checked_sub(DECK_WINDOW * 2)
            .map_or(first, |cut| cut.max(first));
        mean_step_s(&self.stretches, from, newest)
    }
}

/// One step run, kept inside the belt run it follows.
#[derive(Debug, Clone, PartialEq)]
pub struct StepRun {
    /// The belt run's result: the real speed the stride comes from.
    belt: CalibrationResult,
    source: StepSource,
    taps: Vec<Instant>,
    deck: DeckCount,
    /// The deck's reported speed while the steps come in.
    samples: Vec<f32>,
    note: Option<String>,
    result: Option<CalibrationResult>,
    /// What the stride's save wrote, until UNDO puts it back.
    saved: Option<SavedPoint>,
    /// UNDO was pressed on this stride.
    undone: bool,
}

impl StepRun {
    /// A tapped step run.
    #[cfg(test)]
    pub fn new(belt: CalibrationResult) -> Self {
        Self::counting(belt, StepSource::Taps)
    }

    /// A step run counting from `source`.
    pub fn counting(belt: CalibrationResult, source: StepSource) -> Self {
        Self {
            belt,
            source,
            taps: vec![],
            deck: DeckCount::default(),
            samples: vec![],
            note: None,
            result: None,
            saved: None,
            undone: false,
        }
    }

    pub fn listening(&self) -> bool {
        self.result.is_none()
    }

    pub fn result(&self) -> Option<&CalibrationResult> {
        self.result.as_ref()
    }

    fn tap_seconds(&self) -> Vec<f64> {
        let Some(first) = self.taps.first() else {
            return vec![];
        };
        self.taps
            .iter()
            .map(|t| t.duration_since(*first).as_secs_f64())
            .collect()
    }

    /// No step taken or counted since the steps last started over.
    fn empty(&self) -> bool {
        self.taps.is_empty() && self.deck.steps == 0
    }

    fn restart(&mut self, why: impl Into<String>) {
        self.taps.clear();
        self.deck = DeckCount::default();
        self.samples.clear();
        self.note = Some(why.into());
    }

    /// Count from `source` from here on, starting the steps over.
    fn switch_to(&mut self, source: StepSource) {
        self.source = source;
        self.taps.clear();
        self.deck = DeckCount::default();
        self.samples.clear();
    }

    /// The deck's speeds so far, checked against the speed the belt run
    /// timed: the stride needs the belt at that same speed.
    fn check_speed(&self) -> Result<f32, String> {
        let mut all = vec![self.belt.reported_kmh];
        all.extend_from_slice(&self.samples);
        summarize_samples(&all).map_err(|_| {
            format!(
                "Your belt left {:.1} km/h, so counting starts over.",
                self.belt.reported_kmh
            )
        })
    }

    /// One footstep at `now`, with the deck reporting `raw_kmh`. `points` are
    /// the saved points, read when the steps agree. A tap while the deck
    /// counts switches to tapping. Never touches the belt.
    pub fn tap(
        &mut self,
        now: Instant,
        raw_kmh: f32,
        target_kmh: f32,
        points: &[CalibrationPoint],
    ) {
        if self.result.is_some() {
            self.note = Some("The stride is measured. TAP AGAIN starts the steps over.".into());
            return;
        }
        if self.source == StepSource::Deck {
            self.switch_to(StepSource::Taps);
            self.note = None;
        }
        if raw_kmh < STOPPED_BELOW_KMH {
            self.restart("Your belt is not moving, so step tapping starts again.");
            return;
        }
        if let Some(last) = self.taps.last() {
            if now.duration_since(*last).as_secs_f64() < tap::DOUBLE_TAP_S {
                return;
            }
        }
        if self.taps.len() == 1 {
            self.note = None;
        }
        self.taps.push(now);
        self.samples.push(raw_kmh);
        if let Err(why) = self.check_speed() {
            self.restart(why);
            return;
        }
        self.try_finish(target_kmh, points);
    }

    /// One status frame's footfalls, with the deck reporting `raw_kmh` and
    /// its counter `live` or not. Counts the frame's real steps while the
    /// deck counts; finishes by itself once the cadence settles. A tapping
    /// phase with no tap yet moves to the deck's count once it is live.
    /// Never touches the belt.
    pub fn footfalls(
        &mut self,
        f: &Footfalls,
        live: bool,
        raw_kmh: f32,
        target_kmh: f32,
        points: &[CalibrationPoint],
    ) {
        if self.result.is_some() {
            return;
        }
        match (self.source, live) {
            (StepSource::Taps, true) if self.taps.is_empty() => {
                self.switch_to(StepSource::Deck);
            }
            (StepSource::Deck, false) => {
                self.switch_to(StepSource::Taps);
                self.note = Some(
                    "Your treadmill's step counter went quiet, so press TAP or Space at each footstep.".into(),
                );
                return;
            }
            (StepSource::Taps, _) | (StepSource::Deck, true) => {}
        }
        if self.source != StepSource::Deck || raw_kmh < STOPPED_BELOW_KMH {
            return;
        }
        if f.reset {
            self.deck.break_stretch();
        }
        self.deck.doubles += f.doubles() as u32;
        if f.steps == 0 {
            let quiet = self
                .deck
                .heard
                .is_some_and(|heard| f.at.saturating_duration_since(heard) >= DECK_QUIET);
            if quiet {
                self.restart(format!(
                    "No footsteps for {} s, so counting starts over.",
                    DECK_QUIET.as_secs()
                ));
            }
            return;
        }
        if self.deck.steps == 0 {
            self.note = None;
        }
        self.deck.add(f);
        self.samples.push(raw_kmh);
        if let Err(why) = self.check_speed() {
            self.restart(why);
            return;
        }
        if !self.deck.spread().is_some_and(|s| s <= DECK_AGREE as f64) {
            return;
        }
        let Some(step_s) = self.deck.mean_step_s() else {
            return;
        };
        let (cadence_spm, stride_cm) = match stride_from_deck(self.belt.real_kmh, step_s) {
            Ok(v) => v,
            Err(why) => return self.restart(why),
        };
        let elapsed_s = self.deck.span().as_secs_f32();
        self.finish(cadence_spm, stride_cm, elapsed_s, target_kmh, points);
    }

    /// The deck's speed each snapshot tick while the steps come in.
    pub fn sample(&mut self, raw_kmh: f32) {
        if self.empty() || self.result.is_some() {
            return;
        }
        self.samples.push(raw_kmh);
        if let Err(why) = self.check_speed() {
            self.restart(why);
        }
    }

    fn try_finish(&mut self, target_kmh: f32, points: &[CalibrationPoint]) {
        let secs = self.tap_seconds();
        let stats = tap::analyse_with(&secs, &STEPS);
        let (true, Some(step_s)) = (stats.settled, stats.mean_s) else {
            return;
        };
        let (cadence_spm, stride_cm) = match stride_from(self.belt.real_kmh, step_s) {
            Ok(v) => v,
            Err(why) => return self.restart(why),
        };
        let elapsed_s = secs.last().copied().unwrap_or(0.0) as f32;
        self.finish(cadence_spm, stride_cm, elapsed_s, target_kmh, points);
    }

    /// The steps agreed: the result, averaged into the saved point at the
    /// speed if there is one.
    fn finish(
        &mut self,
        cadence_spm: f32,
        stride_cm: f32,
        elapsed_s: f32,
        target_kmh: f32,
        points: &[CalibrationPoint],
    ) {
        let reported_kmh = self.check_speed().unwrap_or(self.belt.reported_kmh);
        let mut r = CalibrationResult {
            point: CalibrationPoint {
                stride_length_cm: stride_cm,
                runs: 1,
                stride_runs: 1,
                stride_only: false,
                learned_walks: 0,
                ..self.belt.point.clone()
            },
            real_kmh: self.belt.real_kmh,
            reported_kmh,
            real_m: self.belt.real_kmh / 3.6 * elapsed_s,
            reported_m: reported_kmh / 3.6 * elapsed_s,
            cadence_spm: Some(cadence_spm),
            stride_measured: true,
            averaged: None,
        };
        let saved = points
            .iter()
            .find(|p| (p.speed - target_kmh).abs() <= SAME_SPEED_KMH);
        // The stride joins the saved point; its factor stays as it is. The
        // belt run already counted this run when it saved, so the count of
        // runs stays too.
        r.averaged = saved.map(|s| CalibrationPoint {
            runs: s.runs,
            ..averaged_point(s, &r, false)
        });
        let (how, count) = match self.source {
            StepSource::Taps => ("tapped", self.taps.len() as u32),
            StepSource::Deck => ("counted by the deck", self.deck.steps),
        };
        log::info!(
            "Calibration steps at {target_kmh:.1} km/h measured: {cadence_spm:.0} steps a minute, stride {stride_cm:.1} cm over {count} steps {how}"
        );
        self.result = Some(r);
        self.note = None;
    }

    /// The stride's save wrote `saved`.
    pub(super) fn set_saved(&mut self, saved: SavedPoint) {
        self.saved = Some(saved);
    }

    /// What the stride's save wrote, taken for UNDO.
    pub(super) fn take_saved(&mut self) -> Option<SavedPoint> {
        self.saved.take()
    }

    pub(super) fn mark_undone(&mut self) {
        self.undone = true;
    }

    pub fn view(&self, now: Instant) -> StepRunView {
        let measured = self.result.is_some();
        let mut v = StepRunView {
            phase: match (measured, self.empty()) {
                (true, _) => CalibrationPhase::Measured,
                (false, true) => CalibrationPhase::Settling,
                (false, false) => CalibrationPhase::Tapping,
            },
            source: self.source,
            steps: 0,
            kept: 0,
            dropped: 0,
            doubles: 0,
            elapsed_s: 0.0,
            cadence_spm: None,
            stride_cm: None,
            spread_pct: None,
            note: self.note.clone(),
            result: self.result.clone(),
            saved: self.saved.is_some(),
            undone: self.undone,
        };
        let mean_s = match self.source {
            StepSource::Taps => {
                let secs = self.tap_seconds();
                let stats = tap::analyse_with(&secs, &STEPS);
                v.steps = self.taps.len() as u32;
                v.kept = stats.kept as u32;
                v.dropped = stats.dropped as u32;
                v.elapsed_s = match (self.taps.first(), measured) {
                    (Some(_), true) => secs.last().copied().unwrap_or(0.0) as f32,
                    (Some(first), false) => now.duration_since(*first).as_secs_f32(),
                    (None, _) => 0.0,
                };
                stats.mean_s
            }
            StepSource::Deck => {
                v.steps = self.deck.steps;
                v.kept = self.deck.steps;
                v.doubles = self.deck.doubles;
                v.elapsed_s = match (self.deck.first, measured) {
                    (Some(_), true) => self.deck.span().as_secs_f32(),
                    (Some(first), false) => now.saturating_duration_since(first).as_secs_f32(),
                    (None, _) => 0.0,
                };
                v.spread_pct = self.deck.spread().map(|s| (s * 100.0) as f32);
                self.deck.mean_step_s()
            }
        };
        v.cadence_spm = mean_s.map(|m| (60.0 / m) as f32);
        v.stride_cm = mean_s.map(|m| (self.belt.real_kmh as f64 / 3.6 * m * 100.0) as f32);
        v
    }
}

/// The footstep phase as the windows see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct StepRunView {
    /// Settling: no step tapped or counted yet; Tapping: steps are coming in
    /// (tapped or counted); Measured: the steps agreed.
    pub phase: CalibrationPhase,
    /// Where the footsteps come from: taps, or the deck's live counter.
    pub source: StepSource,
    /// Footsteps tapped or counted since the steps last started over.
    pub steps: u32,
    /// Times between taps that agree with the median; every counted step
    /// while the deck counts.
    pub kept: u32,
    /// Times dropped as a missed or doubled tap.
    pub dropped: u32,
    /// Counts the deck counted twice, dropped (while the deck counts).
    pub doubles: u32,
    /// Seconds since the first step (to the last once measured).
    pub elapsed_s: f32,
    /// Steps a minute from the steps so far.
    pub cadence_spm: Option<f32>,
    /// The stride from the steps so far, cm.
    pub stride_cm: Option<f32>,
    /// While the deck counts: how far apart the two newest windows'
    /// cadences are, %, once the steps span `DECK_SPAN`. The phase ends at
    /// `DECK_AGREE` or under.
    pub spread_pct: Option<f32>,
    pub note: Option<String>,
    /// The measured stride, cadence and point, once the steps agree.
    pub result: Option<CalibrationResult>,
    /// The stride is saved, and UNDO can put the point back.
    pub saved: bool,
    /// UNDO put the point back: the stride is not saved.
    pub undone: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A belt run at 3.0 km/h on the deck that really ran 2.7 km/h.
    fn belt() -> CalibrationResult {
        super::super::point_from_taps(300.0, 4.0, 36.0, 3.0, |_| 74.0).unwrap()
    }

    fn pt(speed: f32, stride: f32, scale: f32, runs: u32) -> CalibrationPoint {
        CalibrationPoint {
            speed,
            stride_length_cm: stride,
            distance_scale: scale,
            runs,
            stride_runs: 0,
            stride_only: false,
            learned_walks: 0,
        }
    }

    /// `n` footsteps every `gap` s from `t`, with the deck at `kmh`.
    fn steps(
        s: &mut StepRun,
        t: Instant,
        gap: f64,
        n: usize,
        kmh: f32,
        points: &[CalibrationPoint],
    ) {
        for i in 0..n {
            s.tap(
                t + Duration::from_secs_f64(i as f64 * gap),
                kmh,
                3.0,
                points,
            );
        }
    }

    #[test]
    fn cadence_is_the_median_step_and_stride_is_speed_over_cadence() {
        // 2.7 km/h is 0.75 m/s; a step every 0.6 s is 100 a minute and 45 cm.
        let (cadence, stride) = stride_from(2.7, 0.6).unwrap();
        assert!((cadence - 100.0).abs() < 1e-3);
        assert!((stride - 45.0).abs() < 1e-3);
        assert!(stride_from(2.7, f64::NAN).is_err());
        assert!(stride_from(2.7, 0.0).is_err());
    }

    #[test]
    fn a_stride_outside_the_limits_is_refused_in_plain_words() {
        // Every other footstep tapped at 6 km/h: 1.4 s apart is 233 cm.
        let e = stride_from(6.0, 1.4).unwrap_err();
        assert!(e.contains("233 cm, outside 15 to 200 cm"), "{e}");
        assert!(e.contains("every footstep"), "{e}");
        // A shuffle at 0.6 km/h, 0.1 s apart, is 1.7 cm.
        assert!(stride_from(0.6, 0.1).is_err());
        assert!(stride_from(0.6, 1.0).is_ok(), "17 cm, just over the floor");
    }

    #[test]
    fn steps_finish_by_themselves_after_twenty_agreeing_times() {
        let t = Instant::now();
        let mut s = StepRun::new(belt());
        assert_eq!(s.view(t).phase, CalibrationPhase::Settling);
        steps(&mut s, t, 0.6, 20, 3.0, &[]);
        let v = s.view(t);
        assert_eq!(
            (v.phase, v.steps, v.kept),
            (CalibrationPhase::Tapping, 20, 19)
        );
        assert!(
            (v.cadence_spm.unwrap() - 100.0).abs() < 1e-3,
            "live cadence"
        );
        assert!((v.stride_cm.unwrap() - 45.0).abs() < 1e-3, "live stride");
        assert!(s.listening());
        s.tap(t + Duration::from_secs_f64(12.0), 3.0, 3.0, &[]);
        let v = s.view(t);
        assert_eq!(v.phase, CalibrationPhase::Measured);
        let r = v.result.unwrap();
        assert_eq!(r.cadence_spm.map(|c| c.round()), Some(100.0));
        assert!(r.stride_measured);
        assert!((r.point.stride_length_cm - 45.0).abs() < 1e-3);
        // The belt's factor and speed carry over.
        assert_eq!(r.point.distance_scale, belt().point.distance_scale);
        assert_eq!(r.point.speed, 3.0);
        assert!(!s.listening());
        assert_eq!(r.averaged, None, "no saved point at 3.0 km/h");
    }

    #[test]
    fn the_stride_joins_the_saved_point_and_the_factor_stays() {
        let t = Instant::now();
        let saved = pt(3.0, 70.0, 0.9, 1);
        let mut s = StepRun::new(belt());
        steps(
            &mut s,
            t,
            0.6,
            21,
            3.0,
            &[pt(4.0, 80.0, 1.1, 1), saved.clone()],
        );
        let v = s.view(t);
        let p = v.result.unwrap().averaged.unwrap();
        assert_eq!(p.distance_scale, 0.9, "the factor stays");
        assert!(
            (p.stride_length_cm - 45.0).abs() < 1e-3,
            "a stride never measured is replaced"
        );
        assert_eq!(p.stride_runs, 1);
        assert_eq!(p.runs, saved.runs, "the belt save counted the run");
        // Over a stride measured once, the new one averages in.
        let saved = CalibrationPoint {
            stride_runs: 1,
            stride_only: false,
            learned_walks: 0,
            ..saved
        };
        let mut s = StepRun::new(belt());
        steps(&mut s, t, 0.6, 21, 3.0, &[saved]);
        let p = s.view(t).result.unwrap().averaged.unwrap();
        assert!((p.stride_length_cm - (70.0 + 45.0) / 2.0).abs() < 1e-3);
        assert_eq!(p.stride_runs, 2);
    }

    #[test]
    fn missed_and_doubled_steps_are_dropped_and_honest_jitter_is_kept() {
        let t = Instant::now();
        let mut s = StepRun::new(belt());
        // ±15 ms on each step at 0.6 s, one step missed and one tapped twice.
        let mut at = vec![];
        for i in 0..26 {
            let j = if i % 2 == 0 { 0.015 } else { -0.015 };
            at.push(i as f64 * 0.6 + j);
        }
        at.remove(9);
        at.insert(15, at[14] + 0.3);
        for a in at {
            s.tap(t + Duration::from_secs_f64(a), 3.0, 3.0, &[]);
        }
        let v = s.view(t);
        assert_eq!(v.phase, CalibrationPhase::Measured, "{v:?}");
        assert!(v.dropped >= 2);
        let stride = v.result.unwrap().point.stride_length_cm;
        assert!((stride - 45.0).abs() < 0.5, "{stride}");
    }

    #[test]
    fn uneven_left_and_right_steps_give_the_stride_between_them() {
        // Left 0.57 s, right 0.63 s, 21 steps: 11 short gaps and 10 long. A
        // median would say 0.57 s (42.8 cm); the mean says 0.6 s.
        let t = Instant::now();
        let mut s = StepRun::new(belt());
        let mut at = 0.0;
        for i in 0..22 {
            s.tap(t + Duration::from_secs_f64(at), 3.0, 3.0, &[]);
            at += if i % 2 == 0 { 0.57 } else { 0.63 };
        }
        let r = s.view(t).result.expect("settled");
        assert!(
            (r.point.stride_length_cm - 45.0).abs() < 0.2,
            "{}",
            r.point.stride_length_cm
        );
    }

    #[test]
    fn every_other_footstep_is_refused_and_starts_over() {
        // 1.6 s between taps at 6 km/h real: 267 cm.
        let mut b = belt();
        b.real_kmh = 6.0;
        let t = Instant::now();
        let mut s = StepRun::new(b);
        steps(&mut s, t, 1.6, 21, 3.0, &[]);
        let v = s.view(t);
        assert_eq!(v.result, None);
        assert_eq!(v.steps, 0);
        assert!(v.note.unwrap().contains("every footstep"));
    }

    #[test]
    fn a_belt_that_stops_or_leaves_the_timed_speed_starts_the_steps_over() {
        let t = Instant::now();
        let mut s = StepRun::new(belt());
        steps(&mut s, t, 0.6, 5, 3.0, &[]);
        s.sample(3.5);
        let v = s.view(t);
        assert_eq!(v.steps, 0);
        assert!(v.note.unwrap().contains("left 3.0 km/h"));
        s.tap(t, 0.0, 3.0, &[]);
        assert!(s.view(t).note.unwrap().contains("not moving"));
        assert_eq!(s.view(t).steps, 0);
    }

    /// A walker on the deck, seen through status frames every 0.15 s (150 ms
    /// polls arrive about that often), each frame fed to the step run with
    /// the deck at 3.0 km/h. Every `double_every`th step is counted twice,
    /// 0.1 s later. The counter is live from the start, as after a walk.
    struct Walker {
        tracker: crate::footfall::FootfallTracker,
        t0: Instant,
        count: u16,
        next_step_s: f64,
        doubles_due: Vec<f64>,
        n: u64,
        frame_s: f64,
    }

    impl Walker {
        fn new(t0: Instant) -> Self {
            let mut tracker = crate::footfall::FootfallTracker::default();
            tracker.on_frame(t0, 0, true);
            // Three counting frames make the counter live, as a walk does.
            for c in 1..=3u16 {
                tracker.on_frame(t0 + Duration::from_millis(600 * c as u64), c, true);
            }
            assert!(tracker.live());
            Self {
                tracker,
                t0,
                count: 3,
                next_step_s: 2.4,
                doubles_due: vec![],
                n: 0,
                frame_s: 1.8,
            }
        }

        fn at(&self, s: f64) -> Instant {
            self.t0 + Duration::from_secs_f64(s)
        }

        /// Walk until `until_s`, a step every `step_s` (0: standing still).
        fn walk(&mut self, run: &mut StepRun, until_s: f64, step_s: f64, double_every: u64) {
            while self.frame_s + 0.15 <= until_s {
                let to = self.frame_s + 0.15;
                if step_s <= 0.0 {
                    self.next_step_s = to;
                }
                while step_s > 0.0 && self.next_step_s <= to {
                    self.count = self.count.wrapping_add(1);
                    self.n += 1;
                    if double_every > 0 && self.n.is_multiple_of(double_every) {
                        self.doubles_due.push(self.next_step_s + 0.1);
                    }
                    self.next_step_s += step_s;
                }
                let due = self.doubles_due.iter().filter(|d| **d <= to).count();
                self.doubles_due.retain(|d| *d > to);
                self.count = self.count.wrapping_add(due as u16);
                self.frame_s = to;
                let f = self.tracker.on_frame(self.at(to), self.count, true);
                run.footfalls(&f, self.tracker.live(), 3.0, 3.0, &[]);
            }
        }
    }

    #[test]
    fn the_decks_count_settles_after_a_minute_with_the_doubles_dropped() {
        let t0 = Instant::now();
        let mut w = Walker::new(t0);
        let mut s = StepRun::counting(belt(), StepSource::Deck);
        assert_eq!(s.view(w.at(3.0)).phase, CalibrationPhase::Settling);
        // A step every 0.6 s (100 a minute), every 5th counted twice.
        w.walk(&mut s, 40.0, 0.6, 5);
        let v = s.view(w.at(40.0));
        assert_eq!(
            (v.phase, v.source),
            (CalibrationPhase::Tapping, StepSource::Deck)
        );
        assert!(v.doubles >= 10, "{v:?}");
        assert!((v.cadence_spm.unwrap() - 100.0).abs() < 2.0, "{v:?}");
        assert_eq!(v.spread_pct, None, "no two full windows yet");
        assert!(s.listening());
        w.walk(&mut s, 70.0, 0.6, 5);
        let v = s.view(w.at(70.0));
        assert_eq!(v.phase, CalibrationPhase::Measured, "{v:?}");
        assert!(v.elapsed_s >= 60.0 && v.elapsed_s < 62.0, "{}", v.elapsed_s);
        let r = v.result.unwrap();
        assert!(r.stride_measured);
        assert_eq!(r.point.stride_runs, 1);
        assert!((r.cadence_spm.unwrap() - 100.0).abs() < 0.5, "{r:?}");
        // 2.7 km/h real is 0.75 m/s: 45 cm a step.
        assert!((r.point.stride_length_cm - 45.0).abs() < 0.3, "{r:?}");
        assert_eq!(r.point.distance_scale, belt().point.distance_scale);
        assert!(!s.listening());
    }

    #[test]
    fn a_counter_reset_mid_count_loses_no_time_and_no_cadence() {
        let t0 = Instant::now();
        let mut w = Walker::new(t0);
        let mut s = StepRun::counting(belt(), StepSource::Deck);
        w.walk(&mut s, 33.0, 0.6, 0);
        // The counter drops to 0, as recorded (438 to 0).
        w.count = 0;
        w.walk(&mut s, 70.0, 0.6, 0);
        let v = s.view(w.at(70.0));
        assert_eq!(v.phase, CalibrationPhase::Measured, "{v:?}");
        assert_eq!(v.note, None);
        let r = v.result.unwrap();
        assert!((r.cadence_spm.unwrap() - 100.0).abs() < 0.5, "{r:?}");
    }

    #[test]
    fn a_cadence_that_changes_waits_for_two_windows_that_agree() {
        let t0 = Instant::now();
        let mut w = Walker::new(t0);
        let mut s = StepRun::counting(belt(), StepSource::Deck);
        // 120 a minute for 30 s, then 100: the windows disagree by 18 %.
        w.walk(&mut s, 33.0, 0.5, 0);
        w.walk(&mut s, 70.0, 0.6, 0);
        let v = s.view(w.at(70.0));
        assert_eq!(v.phase, CalibrationPhase::Tapping);
        assert!(v.spread_pct.unwrap() > DECK_AGREE * 100.0, "{v:?}");
        w.walk(&mut s, 100.0, 0.6, 0);
        let r = s.view(w.at(100.0)).result.expect("settled at 100 a minute");
        // The windows agree once the older one holds only a few fast steps,
        // so the cadence lands within DECK_AGREE of the new pace.
        assert!((r.cadence_spm.unwrap() - 100.0).abs() < 2.0, "{r:?}");
    }

    #[test]
    fn three_quiet_seconds_start_the_count_over() {
        let t0 = Instant::now();
        let mut w = Walker::new(t0);
        let mut s = StepRun::counting(belt(), StepSource::Deck);
        w.walk(&mut s, 40.0, 0.6, 0);
        w.walk(&mut s, 42.0, 0.0, 0);
        assert!(s.view(w.at(42.0)).steps > 0, "2 s is a pause in a walk");
        w.walk(&mut s, 44.0, 0.0, 0);
        let v = s.view(w.at(44.0));
        assert_eq!((v.phase, v.steps), (CalibrationPhase::Settling, 0));
        assert!(v.note.unwrap().contains("No footsteps for 3 s"));
        w.walk(&mut s, 110.0, 0.6, 0);
        assert!(
            s.view(w.at(110.0)).result.is_some(),
            "a minute after the restart"
        );
    }

    #[test]
    fn taps_take_over_when_the_deck_stops_counting_or_the_user_taps() {
        let t0 = Instant::now();
        let mut w = Walker::new(t0);
        let mut s = StepRun::counting(belt(), StepSource::Deck);
        w.walk(&mut s, 20.0, 0.6, 0);
        // A new link: the counter is not live until it counts again.
        w.tracker.on_connect();
        w.walk(&mut s, 20.2, 0.6, 0);
        let v = s.view(w.at(20.2));
        assert_eq!((v.source, v.steps), (StepSource::Taps, 0));
        assert!(v
            .note
            .unwrap()
            .contains("press TAP or Space at each footstep"));
        // Live again with no tap yet: the deck counts once more.
        w.walk(&mut s, 25.0, 0.6, 0);
        let v = s.view(w.at(25.0));
        assert_eq!(v.source, StepSource::Deck);
        assert!(v.steps > 0);
        // A tap while the deck counts: tapping from here on, from that tap.
        s.tap(w.at(25.1), 3.0, 3.0, &[]);
        let v = s.view(w.at(25.1));
        assert_eq!((v.source, v.steps), (StepSource::Taps, 1));
        w.walk(&mut s, 40.0, 0.6, 0);
        assert_eq!(s.view(w.at(40.0)).source, StepSource::Taps, "taps stay");
        steps(&mut s, w.at(40.0), 0.6, 22, 3.0, &[]);
        assert!(s.view(w.at(53.0)).result.is_some());
    }

    #[test]
    fn a_tapping_phase_with_no_tap_yet_moves_to_the_live_count() {
        let t0 = Instant::now();
        let mut w = Walker::new(t0);
        let mut s = StepRun::new(belt());
        w.walk(&mut s, 70.0, 0.6, 0);
        let v = s.view(w.at(70.0));
        assert_eq!(v.source, StepSource::Deck);
        assert!(v.result.is_some(), "{v:?}");
    }

    #[test]
    fn a_deck_stride_outside_the_limits_starts_the_count_over() {
        // A step every 2.9 s at 6 km/h real: 483 cm.
        let mut b = belt();
        b.real_kmh = 6.0;
        let t0 = Instant::now();
        let mut w = Walker::new(t0);
        let mut s = StepRun::counting(b, StepSource::Deck);
        w.walk(&mut s, 66.0, 2.9, 0);
        let v = s.view(w.at(66.0));
        assert_eq!(v.result, None);
        let note = v.note.unwrap();
        assert!(note.contains("Deck steps gave a "), "{note}");
    }
}

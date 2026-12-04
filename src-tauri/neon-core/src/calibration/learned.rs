//! DECK_GAIT: strides learned from walks with the deck's step count (#470).
//!
//! On a deck with a live footfall counter (`footfall.rs`, doubles dropped),
//! a walk's steady walking at one deck speed gives a cadence. Where that
//! cadence disagrees with the one the calibration expects at that speed
//! (real speed over the stride there) by more than [`OFF_PCT`], the same way
//! on [`WALKS`] walks that agree with each other, the calibration is wrong
//! there: the stride becomes real speed over the deck's cadence.
//!
//! - The engine keeps this walk's tally ([`WalkTally`], fed every status
//!   frame) and hands it over when the walk ends.
//! - The walks before are kept per treadmill under [`tally_key_for`]
//!   (`strideTally:<id>`), the newest [`WALKS`] at each deck speed.
//! - A point at that deck speed gets the learned stride, unless GAIT_SYNC
//!   tapped its stride: a tapped stride wins. A walked speed with no point
//!   gets a stride-only point (`CalibrationPoint::stride_only`), such as a
//!   slow speed below the slowest point, where the stride is held flat.
//! - Only the stride is learned. The distance factor needs the belt mark.
//!
//! Nothing here moves the belt: the points are saved when the walk has
//! ended, through `OrchestratorState::set_calibration_points` like any other
//! save (`CurveHold`), and a stride never changes the speed curve.

use crate::protocol::CalibrationPoint;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Only frames polled at least this often count: the too-close rule for
/// double steps needs frames shorter than `footfall::DOUBLE_STEP_GAP`
/// (0.3 s). At 150 ms they come about 180 ms apart; at the 600 ms poll a
/// frame often carries two real steps, so its doubles read as steps
/// (docs/protocol.md, "The step counter").
pub const FAST_POLL: Duration = Duration::from_millis(150);

/// A stretch counts from this long after the deck reached its speed or the
/// walker stepped back on. In the recordings (2026-11-15 to 2026-11-28) the
/// cadence runs high just after a start: 30 s windows from 10 s in read
/// 116, 100, 96, then 90 to 92 steps a minute on a 2.0 km/h deck walk, and a
/// 2-minute window from 10 s in read 100.5 against 91 later (10 % high). From
/// 70 s in it read 92.5, within 2 %.
pub const SETTLE: Duration = Duration::from_secs(60);

/// No real step for this long is the walker off the belt or standing: the
/// stretch ends. The slowest recorded walk (1.0 km/h on the deck) steps
/// every 0.75 s and a dropped double leaves a gap of about 1.5 s; with
/// nobody on, the counter stays flat for 26 to 88 s.
pub const SILENCE: Duration = Duration::from_secs(3);

/// A walk counts at a deck speed with at least this much steady walking
/// there (the issue's proposal, 2 minutes). Over 2-minute windows of one
/// steady walk the recorded cadence moves by 3 to 10 % (76 to 83.5 steps a
/// minute at 1.0 km/h on the deck), which is why one walk alone never
/// decides.
pub const MIN_WALK_S: f32 = 120.0;

/// A walk disagrees with the calibration when its cadence is more than this
/// far off the expected one, in %. At 3 to 4 km/h, where the calibration is
/// right, the deck and the curve agree within 0 to 4 % (#470's table); at the
/// slow end they are 2 to 130 % apart (ratios 1.02 to 2.3).
pub const OFF_PCT: f32 = 5.0;

/// The disagreeing walks must agree with each other within this much, in %.
/// Whole walks at one deck speed on different days read 92.8 and 94.7 steps
/// a minute (2 % apart, 2.0 km/h on the deck); two stretches of one walk
/// 88.9 and 89.1. Twice the spread seen, and the noise of a 2-minute window.
pub const AGREE_PCT: f32 = 5.0;

/// Walks that must disagree the same way before a stride is learned (the
/// issue's proposal): one walk can be an odd day, two that agree are the
/// walker's stride. Also how many walks are kept at each deck speed.
pub const WALKS: usize = 2;

/// The settings key the walks of the treadmill with this device id (as
/// DECK_PROFILE normalizes it) are kept under.
pub fn tally_key_for(device_id: &str) -> String {
    format!("strideTally:{device_id}")
}

/// The deck speed a frame reports, as its byte (tenths of km/h).
pub fn speed_byte(kmh: f32) -> u8 {
    (kmh * 10.0).round().clamp(0.0, u8::MAX as f32) as u8
}

/// One walk's steady walking at one deck speed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WalkCadence {
    /// The deck's speed, tenths of km/h.
    pub byte: u8,
    /// Steady seconds there.
    pub secs: f32,
    /// Real steps in them (doubles dropped).
    pub steps: u32,
}

impl WalkCadence {
    /// Steps a minute.
    pub fn spm(&self) -> f32 {
        if self.secs > 0.0 {
            self.steps as f32 / self.secs * 60.0
        } else {
            0.0
        }
    }
}

/// The stretch being walked: the deck's speed and incline, and since when.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    byte: u8,
    incline: u8,
    since: Instant,
}

/// One walk's tally, fed every status frame while a session is open.
#[derive(Debug, Default)]
pub struct WalkTally {
    stretch: Option<Stretch>,
    last_frame: Option<Instant>,
    speeds: Vec<WalkCadence>,
}

impl WalkTally {
    /// A frame at `at`: the deck at `byte` and `incline`, with `steps` real
    /// steps. `steady` is the belt running with a live counter, polled fast
    /// enough for the double-step rule; `last_step_seen` is when the newest
    /// real step's frame came. A change of speed or incline, a stop, a pause
    /// or [`SILENCE`] ends the stretch, and the next one counts after
    /// [`SETTLE`].
    pub fn on_frame(
        &mut self,
        at: Instant,
        byte: u8,
        incline: u8,
        steady: bool,
        last_step_seen: Option<Instant>,
        steps: u8,
    ) {
        let since_frame = self
            .last_frame
            .replace(at)
            .map(|l| at.saturating_duration_since(l));
        let stepping = last_step_seen.is_some_and(|s| at.saturating_duration_since(s) <= SILENCE);
        if !steady || !stepping || byte == 0 {
            self.stretch = None;
            return;
        }
        let stretch = match self.stretch {
            Some(s) if s.byte == byte && s.incline == incline => s,
            _ => {
                self.stretch = Some(Stretch {
                    byte,
                    incline,
                    since: at,
                });
                return;
            }
        };
        if at.saturating_duration_since(stretch.since) < SETTLE {
            return;
        }
        let Some(dt) = since_frame else {
            return;
        };
        let entry = match self.speeds.iter_mut().find(|c| c.byte == byte) {
            Some(c) => c,
            None => {
                self.speeds.push(WalkCadence {
                    byte,
                    secs: 0.0,
                    steps: 0,
                });
                self.speeds.last_mut().expect("just pushed")
            }
        };
        entry.secs += dt.as_secs_f32();
        entry.steps += steps as u32;
    }

    /// The walk's steady walking at each deck speed, and a fresh tally.
    pub fn take(&mut self) -> Vec<WalkCadence> {
        let speeds = std::mem::take(&mut self.speeds);
        *self = Self::default();
        speeds
    }
}

/// A stride learned at one deck speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Learned {
    /// Deck km/h.
    pub kmh: f32,
    pub stride_cm: f32,
    /// The stride the calibration gave there before.
    pub was_cm: f32,
    /// A stride-only point was added (none was at that speed).
    pub added: bool,
}

/// The stored walks, if the value is a readable JSON array.
pub fn decode(raw: Option<&str>) -> Vec<WalkCadence> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    serde_json::from_str(raw).unwrap_or_else(|e| {
        log::warn!("could not read the DECK_GAIT walks: {e}");
        Vec::new()
    })
}

pub fn encode(walks: &[WalkCadence]) -> String {
    serde_json::to_string(walks).unwrap_or_else(|_| "[]".into())
}

/// Cadence a minute for `real_kmh` with strides of `stride_cm`.
fn cadence(real_kmh: f32, stride_cm: f32) -> f32 {
    real_kmh * 100_000.0 / 60.0 / stride_cm
}

/// The newest walks at `byte`, oldest first.
fn walks_at(kept: &[WalkCadence], byte: u8) -> Vec<WalkCadence> {
    kept.iter().copied().filter(|w| w.byte == byte).collect()
}

/// Fold one walk into the `kept` walks and learn what they settle.
///
/// `real_kmh` is the speed curve (deck km/h to real km/h) and `stride_at` the
/// stride curve (real km/h to cm), both the calibration in use. Gives the
/// points with every learned stride saved, sorted by speed, and what was
/// learned; the points are `points` unchanged when nothing was. A deck speed
/// that learned starts its walks over, so the next change needs [`WALKS`]
/// new ones against the new stride.
pub fn learn(
    kept: &mut Vec<WalkCadence>,
    walk: &[WalkCadence],
    points: &[CalibrationPoint],
    real_kmh: impl Fn(f32) -> f32,
    stride_at: impl Fn(f32) -> f32,
) -> (Vec<CalibrationPoint>, Vec<Learned>) {
    let walked: Vec<WalkCadence> = walk
        .iter()
        .copied()
        .filter(|w| w.secs >= MIN_WALK_S && w.steps > 0)
        .collect();
    for w in &walked {
        kept.push(*w);
        let at = walks_at(kept, w.byte);
        if at.len() > WALKS {
            // Drop the oldest at this speed.
            let oldest = kept
                .iter()
                .position(|k| k.byte == w.byte)
                .expect("at least one");
            kept.remove(oldest);
        }
    }
    let mut out = points.to_vec();
    let mut learned = Vec::new();
    // A real speed needs a belt run: with no point timed by the belt mark
    // there is no speed to learn a stride against.
    if !points.iter().any(CalibrationPoint::has_factor) {
        return (out, learned);
    }
    for w in &walked {
        let at = walks_at(kept, w.byte);
        if at.len() < WALKS {
            continue;
        }
        let kmh = w.byte as f32 / 10.0;
        let real = real_kmh(kmh);
        let was_cm = stride_at(real);
        let expected = cadence(real, was_cm);
        if !(real > 0.0 && expected > 0.0) {
            continue;
        }
        let offs: Vec<f32> = at
            .iter()
            .map(|c| (c.spm() / expected - 1.0) * 100.0)
            .collect();
        let all_off_one_way =
            offs.iter().all(|o| *o > OFF_PCT) || offs.iter().all(|o| *o < -OFF_PCT);
        let (lo, hi) = at.iter().fold((f32::MAX, f32::MIN), |(lo, hi), c| {
            (lo.min(c.spm()), hi.max(c.spm()))
        });
        let agree = lo > 0.0 && (hi / lo - 1.0) * 100.0 <= AGREE_PCT;
        if !(all_off_one_way && agree) {
            continue;
        }
        let (secs, steps) = at
            .iter()
            .fold((0.0, 0u32), |(s, n), c| (s + c.secs, n + c.steps));
        let spm = steps as f32 / secs * 60.0;
        let stride_cm = real * 100_000.0 / 60.0 / spm;
        if !super::in_range(stride_cm, super::MIN_STRIDE_CM, super::MAX_STRIDE_CM) {
            log::info!(
                "DECK_GAIT at {kmh:.1} km/h: a stride of {stride_cm:.1} cm is outside the limits, so none was learned"
            );
            continue;
        }
        let same = out
            .iter()
            .position(|p| (p.speed - kmh).abs() <= super::SAME_SPEED_KMH);
        let added = match same {
            // A stride GAIT_SYNC tapped is the user's own count of the
            // steps, so it stays. Its walks stay too: a re-tap that undoes
            // it lets the next walk decide.
            Some(i) if out[i].stride_runs > 0 => continue,
            Some(i) => {
                out[i].stride_length_cm = stride_cm;
                out[i].learned_walks = at.len() as u32;
                false
            }
            None => {
                out.push(CalibrationPoint {
                    speed: kmh,
                    stride_length_cm: stride_cm,
                    // The curve's factor there, so an older build that reads
                    // the point as a belt point keeps its speeds.
                    distance_scale: kmh / real,
                    runs: 0,
                    stride_runs: 0,
                    stride_only: true,
                    learned_walks: at.len() as u32,
                });
                true
            }
        };
        kept.retain(|k| k.byte != w.byte);
        learned.push(Learned {
            kmh,
            stride_cm,
            was_cm,
            added,
        });
    }
    out.sort_by(|a, b| a.speed.total_cmp(&b.speed));
    (out, learned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(speed: f32, stride: f32, scale: f32) -> CalibrationPoint {
        CalibrationPoint {
            speed,
            stride_length_cm: stride,
            distance_scale: scale,
            runs: 1,
            stride_runs: 0,
            stride_only: false,
            learned_walks: 0,
        }
    }

    /// The issue's points: 1.86, 3.62 and 6.20 km/h real, the slowest with a
    /// 44.5 cm stride held flat below it. Deck speeds at a factor of 1.
    fn today() -> Vec<CalibrationPoint> {
        vec![
            point(1.86, 44.5, 1.0),
            point(3.62, 60.0, 1.0),
            point(6.2, 75.0, 1.0),
        ]
    }

    fn real(kmh: f32) -> f32 {
        kmh
    }

    /// The stride curve of `today()`, held flat outside it.
    fn stride(points: &[CalibrationPoint]) -> impl Fn(f32) -> f32 + '_ {
        move |kmh| {
            let (first, last) = (&points[0], &points[points.len() - 1]);
            if kmh <= first.speed {
                return first.stride_length_cm;
            }
            if kmh >= last.speed {
                return last.stride_length_cm;
            }
            let pair = points
                .windows(2)
                .find(|p| kmh >= p[0].speed && kmh <= p[1].speed)
                .unwrap();
            let t = (kmh - pair[0].speed) / (pair[1].speed - pair[0].speed);
            pair[0].stride_length_cm + t * (pair[1].stride_length_cm - pair[0].stride_length_cm)
        }
    }

    fn walk(byte: u8, secs: f32, spm: f32) -> WalkCadence {
        WalkCadence {
            byte,
            secs,
            steps: (spm * secs / 60.0).round() as u32,
        }
    }

    /// 0.9 km/h with today's points expects 34.9 steps a minute; the deck
    /// counts about 80 (#470's table). Two such walks add a stride-only
    /// point at 0.9 km/h; the first alone changes nothing.
    #[test]
    fn two_slow_walks_below_the_slowest_point_add_a_stride_only_point() {
        let points = today();
        let mut kept = Vec::new();
        let (after_one, learned) = learn(
            &mut kept,
            &[walk(9, 540.0, 80.2)],
            &points,
            real,
            stride(&points),
        );
        assert!(learned.is_empty());
        assert_eq!(after_one, points);
        assert_eq!(kept.len(), 1);

        let (after_two, learned) = learn(
            &mut kept,
            &[walk(9, 300.0, 78.5)],
            &points,
            real,
            stride(&points),
        );
        assert_eq!(learned.len(), 1);
        assert!(learned[0].added);
        let p = &after_two[0];
        assert_eq!(p.speed, 0.9);
        assert!(p.stride_only && p.learned_walks == 2 && p.stride_runs == 0 && p.runs == 0);
        // 0.9 km/h is 1500 cm a minute; about 79.6 steps a minute.
        assert!(
            (p.stride_length_cm - 1500.0 / 79.6).abs() < 0.2,
            "{}",
            p.stride_length_cm
        );
        assert_eq!(p.distance_scale, 1.0, "the curve's own factor there");
        assert_eq!(&after_two[1..], &points[..]);
        assert!(kept.is_empty(), "the speed starts its walks over");
    }

    /// From 3 to 4 km/h the deck and the curve agree within 0 to 4 %: no
    /// number of walks there changes anything.
    #[test]
    fn walks_that_agree_with_the_calibration_change_nothing() {
        let points = today();
        let mut kept = Vec::new();
        let expected = |kmh: f32| cadence(kmh, stride(&points)(kmh));
        for _ in 0..5 {
            let walks = [
                walk(30, 600.0, expected(3.0) * 1.0),
                walk(31, 600.0, expected(3.1) * 1.04),
                walk(39, 600.0, expected(3.9) * 0.97),
            ];
            let (after, learned) = learn(&mut kept, &walks, &points, real, stride(&points));
            assert!(learned.is_empty());
            assert_eq!(after, points);
        }
        assert_eq!(kept.len(), 3 * WALKS, "the newest walks at each speed");
    }

    #[test]
    fn a_walk_needs_two_steady_minutes_at_one_speed() {
        let points = today();
        let mut kept = Vec::new();
        learn(
            &mut kept,
            &[walk(9, 119.0, 80.0)],
            &points,
            real,
            stride(&points),
        );
        let (_, learned) = learn(
            &mut kept,
            &[walk(9, 119.0, 80.0)],
            &points,
            real,
            stride(&points),
        );
        assert!(learned.is_empty());
        assert!(kept.is_empty(), "short stretches are not kept");
    }

    /// Two walks off the curve in different ways, or far apart from each
    /// other, are not a consistent disagreement.
    #[test]
    fn walks_that_disagree_with_each_other_learn_nothing() {
        let points = today();
        let e = cadence(2.0, stride(&points)(2.0));
        for (a, b) in [(e * 1.10, e * 0.90), (e * 1.08, e * 1.20)] {
            let mut kept = Vec::new();
            learn(
                &mut kept,
                &[walk(20, 600.0, a)],
                &points,
                real,
                stride(&points),
            );
            let (after, learned) = learn(
                &mut kept,
                &[walk(20, 600.0, b)],
                &points,
                real,
                stride(&points),
            );
            assert!(learned.is_empty(), "{a} and {b}");
            assert_eq!(after, points);
        }
    }

    /// One walk that agrees among the newest two holds it off.
    #[test]
    fn an_agreeing_walk_resets_the_count() {
        let points = today();
        let e = cadence(2.0, stride(&points)(2.0));
        let mut kept = Vec::new();
        learn(
            &mut kept,
            &[walk(20, 600.0, e * 1.12)],
            &points,
            real,
            stride(&points),
        );
        learn(
            &mut kept,
            &[walk(20, 600.0, e)],
            &points,
            real,
            stride(&points),
        );
        let (_, learned) = learn(
            &mut kept,
            &[walk(20, 600.0, e * 1.12)],
            &points,
            real,
            stride(&points),
        );
        assert!(learned.is_empty());
        let (after, learned) = learn(
            &mut kept,
            &[walk(20, 600.0, e * 1.13)],
            &points,
            real,
            stride(&points),
        );
        assert_eq!(learned.len(), 1);
        assert_eq!(
            after.len(),
            4,
            "a stride-only point at 2.0, between two points"
        );
    }

    #[test]
    fn a_point_at_the_speed_takes_the_stride_and_keeps_its_factor() {
        let mut points = today();
        points[0].distance_scale = 0.93;
        let points_ref = points.clone();
        // Held flat at the slowest point's stride, as the engine does.
        let stride = |kmh: f32| stride(&points_ref)(kmh.min(1.86));
        let mut kept = Vec::new();
        let e = cadence(1.9, 44.5);
        learn(
            &mut kept,
            &[walk(19, 600.0, e * 1.2)],
            &points,
            real,
            stride,
        );
        let (after, learned) = learn(
            &mut kept,
            &[walk(19, 600.0, e * 1.2)],
            &points,
            real,
            stride,
        );
        assert_eq!(learned.len(), 1);
        assert!(!learned[0].added);
        let p = &after[0];
        assert_eq!((p.speed, p.distance_scale, p.runs), (1.86, 0.93, 1));
        assert!(!p.stride_only);
        assert_eq!((p.stride_runs, p.learned_walks), (0, 2));
        assert!(
            (p.stride_length_cm - 44.5 / 1.2).abs() < 0.1,
            "{}",
            p.stride_length_cm
        );
    }

    /// GAIT_SYNC's tapped stride wins over the deck's count.
    #[test]
    fn a_tapped_stride_is_never_replaced() {
        let mut points = today();
        points[0].speed = 0.9;
        points[0].stride_runs = 1;
        let mut kept = Vec::new();
        learn(
            &mut kept,
            &[walk(9, 600.0, 80.0)],
            &points,
            real,
            stride(&points),
        );
        let (after, learned) = learn(
            &mut kept,
            &[walk(9, 600.0, 80.0)],
            &points,
            real,
            stride(&points),
        );
        assert!(learned.is_empty());
        assert_eq!(after, points);
    }

    /// With no belt run there is no real speed to learn against.
    #[test]
    fn no_stride_is_learned_without_a_belt_point() {
        let mut kept = Vec::new();
        let none: Vec<CalibrationPoint> = vec![];
        let flat = |_: f32| 60.0;
        learn(&mut kept, &[walk(9, 600.0, 80.0)], &none, real, flat);
        let (after, learned) = learn(&mut kept, &[walk(9, 600.0, 80.0)], &none, real, flat);
        assert!(after.is_empty() && learned.is_empty());
        assert_eq!(kept.len(), 2, "the walks wait for a belt point");
    }

    #[test]
    fn the_stored_walks_round_trip_and_a_damaged_value_reads_as_none() {
        let walks = vec![walk(9, 540.0, 80.2), walk(20, 300.0, 90.0)];
        assert_eq!(decode(Some(&encode(&walks))), walks);
        assert!(decode(Some("not json")).is_empty());
        assert!(decode(None).is_empty());
    }

    fn feed(
        tally: &mut WalkTally,
        t0: Instant,
        secs: u64,
        byte: u8,
        every_ms: u64,
        step_every: u64,
    ) {
        let frames = secs * 1000 / every_ms;
        for i in 1..=frames {
            let at = t0 + Duration::from_millis(i * every_ms);
            let step = (i % step_every == 0) as u8;
            tally.on_frame(at, byte, 0, true, Some(at), step);
        }
    }

    /// Steps in the first minute at a speed don't count; after it each
    /// frame adds its time and steps.
    #[test]
    fn the_tally_counts_after_the_speed_settles() {
        let mut tally = WalkTally::default();
        let t0 = Instant::now();
        // 180 ms frames, a step every 4th: 83.3 steps a minute.
        feed(&mut tally, t0, 200, 10, 180, 4);
        let walk = tally.take();
        assert_eq!(walk.len(), 1);
        assert_eq!(walk[0].byte, 10);
        assert!((walk[0].secs - 140.0).abs() < 0.5, "{}", walk[0].secs);
        assert!((walk[0].spm() - 83.3).abs() < 1.0, "{}", walk[0].spm());
        assert!(tally.take().is_empty(), "a fresh tally");
    }

    #[test]
    fn a_speed_change_or_unsteady_frame_starts_the_settle_again() {
        let mut tally = WalkTally::default();
        let t0 = Instant::now();
        feed(&mut tally, t0, 50, 10, 180, 4);
        // A new speed 50 s in: neither speed gets a minute.
        feed(&mut tally, t0 + Duration::from_secs(50), 50, 11, 180, 4);
        assert!(tally.take().is_empty());
        // Steady at one speed, then a frame that isn't (a slow poll, a
        // pause, a counter not live): the settle starts over.
        let mut tally = WalkTally::default();
        feed(&mut tally, t0, 50, 10, 180, 4);
        let at = t0 + Duration::from_secs(51);
        tally.on_frame(at, 10, 0, false, Some(at), 1);
        feed(&mut tally, at, 50, 10, 180, 4);
        assert!(tally.take().is_empty());
    }

    /// Nobody stepping for SILENCE ends the stretch.
    #[test]
    fn stepping_off_ends_the_stretch() {
        let mut tally = WalkTally::default();
        let t0 = Instant::now();
        feed(&mut tally, t0, 70, 10, 180, 4);
        let walked = tally.speeds[0].secs;
        let step = t0 + Duration::from_secs(70);
        let later = step + SILENCE + Duration::from_millis(200);
        tally.on_frame(later, 10, 0, true, Some(step), 0);
        assert!(tally.stretch.is_none());
        assert_eq!(tally.speeds[0].secs, walked, "the silence adds nothing");
    }
}

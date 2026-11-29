//! The deck's footfall sensor, read one status frame at a time.
//!
//! Bytes 11 and 12 of the 0x51 frame are a step counter fed by a real
//! footfall sensor: it stops dead with nobody on the belt (docs/protocol.md,
//! "The step counter"). [`FootfallTracker`] turns that counter into steps:
//!
//! - **Sum of increases.** Each frame adds the counter's increase since the
//!   frame before. A fall, or a jump of more than [`RESET_JUMP`], is a reset:
//!   it adds nothing and counting carries on from the new value.
//! - **Double steps dropped.** Some heel-toe strikes count twice. A count
//!   that cannot have come [`DOUBLE_STEP_GAP`] after the step before it is
//!   dropped, judged from when the frames arrived (`place_steps`).
//! - **Live rule.** The counter is a sensor once it has counted in
//!   [`LIVE_MOVES`] frames while the belt ran on this connection. A deck that
//!   always sends 0 never gets there.
//!
//! # API for the engine and the features built on it
//!
//! `OrchestratorState::footfall` is the one tracker. `bluetooth::apply_telemetry`
//! feeds it every status frame through `OrchestratorState::take_footfalls`,
//! which is the place to react to a frame's steps.
//!
//! - [`FootfallTracker::on_frame`] returns that frame's [`Footfalls`]:
//!   `raw` (what the deck's counter added), `steps` (the real steps among
//!   them), `doubles()`, `reset`, and `step_times()`, one estimated instant
//!   per real step ("new real step at time t").
//! - [`FootfallTracker::live`]: the live rule, per connection.
//! - [`FootfallTracker::last_step_at`] and [`FootfallTracker::last_step_seen_at`]:
//!   the newest real step, as estimated and as the frame that showed it
//!   arrived. Silence since `last_step_seen_at` is "no new step".
//! - [`FootfallTracker::steps_since`]: real steps in a recent window, from a
//!   ring of the newest [`RECENT_STEPS`] step times (cadence).
//! - [`FootfallTracker::count`]: the counter's last value, kept across a
//!   reconnect, so the first frame of a new link says whether it moved.
//! - [`FootfallTracker::totals`]: what the tracker has seen since the app
//!   started, for diagnostics.
//!
//! The tracker only reads. Nothing here sends a packet or moves the belt.
//! A walk's own totals live in `engine::SessionState` (`raw_steps`, `steps`).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// A count that comes sooner than this after the step before it is a double,
/// not a footstep. Settled against the traffic recordings of the Jogwell
/// Ares 11 Elite (2026-11-15 to 2026-11-28), with each count placed in the
/// middle of its frame's time:
/// - 9 minutes at 1.0 km/h on the deck, polled every 150 ms: 796 counts,
///   87.2 a minute. 0.25 s drops 57 and 0.3 s drops 63 (7.9 %, leaving
///   80.3 a minute). Past 0.3 s the drops climb without levelling off
///   (86 at 0.35 s, 122 at 0.4 s): the cut-off is eating real steps.
/// - Three 10-minute walks at 1.9 and 2.0 km/h on the deck, polled every
///   600 ms, where the deck's count is within 4 % of tapped strides: 0 of
///   2,745 counts dropped at 0.3 s.
/// - 33 s at 2.5 km/h on the deck (101 counts a minute, steps 0.58 s apart)
///   with frames arriving in bunches: 1 of 55 dropped at 0.3 s, 4 at 0.35 s.
///
/// So 0.3 s is the longest cut-off that leaves the steps of a brisk walk
/// alone.
pub const DOUBLE_STEP_GAP: Duration = Duration::from_millis(300);

/// A jump of more than this between two frames is the counter being reset,
/// not steps. At the 600 ms poll a frame carries 1 to 3 counts; the most
/// seen in one frame was 3, after 2.4 s of silence. 5 leaves room for a
/// longer silence, and a reset lands far outside it (45 to 0, 438 to 0).
pub const RESET_JUMP: u16 = 5;

/// The counter is live once this many frames showed it counting while the
/// belt ran on this connection. One move can be a quirk of a walk starting;
/// three is a counter that counts. Walk-away's FOOTFALL and DEADMAN_SWITCH
/// read this tracker's `live`, so one rule decides for all of them.
pub const LIVE_MOVES: u32 = 3;

/// How many of the newest real step times are kept for [`FootfallTracker::steps_since`].
/// 64 steps is over half a minute at 110 steps a minute, room for a cadence
/// window of 10 to 30 s.
pub const RECENT_STEPS: usize = 64;

/// What one status frame added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footfalls {
    /// When the frame arrived.
    pub at: Instant,
    /// Counts the deck's counter added since the frame before, doubles
    /// included. 0 on a reset.
    pub raw: u8,
    /// The real steps among them.
    pub steps: u8,
    /// The counter fell or jumped: nothing was added, and counting carries
    /// on from the new value. A reset is not a step.
    pub reset: bool,
    /// The first real step's estimated time, and the gap to each next one.
    first_at: Instant,
    spacing: Duration,
}

impl Footfalls {
    fn none(at: Instant) -> Self {
        Self {
            at,
            raw: 0,
            steps: 0,
            reset: false,
            first_at: at,
            spacing: Duration::ZERO,
        }
    }

    /// Counts dropped as double steps.
    pub fn doubles(&self) -> u8 {
        self.raw - self.steps
    }

    /// The estimated time of each real step, oldest first. A frame only says
    /// its steps came since the frame before, so a time is good to about
    /// half that gap (0.1 s at the 150 ms poll).
    pub fn step_times(&self) -> impl Iterator<Item = Instant> + '_ {
        (0..self.steps as u32).map(|k| self.first_at + self.spacing * k)
    }

    /// The newest real step's estimated time.
    pub fn last_step_at(&self) -> Option<Instant> {
        self.step_times().last()
    }
}

/// Running counts since the app started (or the tracker was made).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FootfallTotals {
    /// The counter's increases, doubles included.
    pub raw: u64,
    /// Real steps.
    pub steps: u64,
    /// Counts dropped as doubles.
    pub doubles: u64,
    /// Resets seen.
    pub resets: u64,
}

/// Where a frame's real steps go: how many of `counts` are kept, the first
/// one's time and the gap between them.
///
/// The frame's counts came some time in `(from, to]`, the time since the
/// frame before. `last` is the step before them.
/// - One count is placed in the middle of that time, its likeliest moment.
///   It is kept if that is [`DOUBLE_STEP_GAP`] or more after `last`.
/// - Several counts mean a late frame or a double. As many are kept as fit
///   into the frame's time [`DOUBLE_STEP_GAP`] apart, the first no sooner
///   than [`DOUBLE_STEP_GAP`] after `last`. So +2 in a 0.24 s frame keeps
///   one, and +2 in a frame 0.66 s after the one before keeps both.
///
/// Frame arrival times alone would not do: a frame that arrives late and
/// the on-time one after it look close together when their steps were not
/// (see [`DOUBLE_STEP_GAP`], the bunched recording).
fn place_steps(
    last: Option<Instant>,
    from: Instant,
    to: Instant,
    counts: u8,
) -> (u8, Instant, Duration) {
    let earliest = last.map(|l| l + DOUBLE_STEP_GAP);
    let span = to.saturating_duration_since(from);
    if counts == 1 {
        let at = from + span / 2;
        let kept = earliest.is_none_or(|e| at >= e);
        return (kept as u8, at, Duration::ZERO);
    }
    let start = earliest.map_or(from, |e| e.max(from));
    if start > to {
        return (0, to, Duration::ZERO);
    }
    let room = to - start;
    let fit = 1 + (room.as_millis() / DOUBLE_STEP_GAP.as_millis()) as u32;
    let kept = fit.min(counts as u32);
    // Spread evenly over the room, each in the middle of its share.
    let spacing = room / kept;
    (kept as u8, start + spacing / 2, spacing)
}

/// The deck's step counter turned into steps. See the module comment.
#[derive(Debug, Default)]
pub struct FootfallTracker {
    /// The counter in the last frame, and when that frame arrived.
    last: Option<(u16, Instant)>,
    /// The newest real step: its estimated time and when its frame arrived.
    last_step: Option<(Instant, Instant)>,
    /// Frames that showed the counter counting while the belt ran, on this
    /// connection.
    live_moves: u32,
    /// The newest real step times, oldest first.
    recent: VecDeque<Instant>,
    totals: FootfallTotals,
}

impl FootfallTracker {
    /// A new connection: the live rule starts over, as the deck may be
    /// another one. The counter's last value stays, so a short drop in the
    /// link loses no steps and a counter that changed meanwhile reads as a
    /// reset.
    pub fn on_connect(&mut self) {
        self.live_moves = 0;
    }

    /// One status frame: the counter reads `count` at `at`. `running` is the
    /// belt running (status 3) in this frame; only counts seen then make the
    /// counter live.
    pub fn on_frame(&mut self, at: Instant, count: u16, running: bool) -> Footfalls {
        let mut out = Footfalls::none(at);
        let Some((before, from)) = self.last.replace((count, at)) else {
            return out;
        };
        if count == before {
            return out;
        }
        if count < before || count - before > RESET_JUMP {
            out.reset = true;
            self.totals.resets += 1;
            return out;
        }
        out.raw = (count - before) as u8;
        let last = self.last_step.map(|(step, _)| step);
        (out.steps, out.first_at, out.spacing) = place_steps(last, from, at, out.raw);
        if let Some(step) = out.last_step_at() {
            self.last_step = Some((step, at));
        }
        for step in out.step_times() {
            if self.recent.len() == RECENT_STEPS {
                self.recent.pop_front();
            }
            self.recent.push_back(step);
        }
        if running {
            self.live_moves = self.live_moves.saturating_add(1);
        }
        self.totals.raw += out.raw as u64;
        self.totals.steps += out.steps as u64;
        self.totals.doubles += out.doubles() as u64;
        out
    }

    /// The counter is a working footfall sensor on this connection
    /// ([`LIVE_MOVES`]).
    pub fn live(&self) -> bool {
        self.live_moves >= LIVE_MOVES
    }

    /// Frames that showed the counter counting while the belt ran, on this
    /// connection (Diagnostics; [`Self::live`] is the rule).
    pub fn live_moves(&self) -> u32 {
        self.live_moves
    }

    /// The counter's value in the last frame; none before the first frame.
    pub fn count(&self) -> Option<u16> {
        self.last.map(|(count, _)| count)
    }

    /// The newest real step's estimated time.
    pub fn last_step_at(&self) -> Option<Instant> {
        self.last_step.map(|(step, _)| step)
    }

    /// When the frame that showed the newest real step arrived.
    pub fn last_step_seen_at(&self) -> Option<Instant> {
        self.last_step.map(|(_, seen)| seen)
    }

    /// Real steps estimated at or after `since`, among the newest
    /// [`RECENT_STEPS`].
    pub fn steps_since(&self, since: Instant) -> usize {
        self.recent
            .iter()
            .rev()
            .take_while(|t| **t >= since)
            .count()
    }

    /// What the tracker has counted since it was made.
    pub fn totals(&self) -> FootfallTotals {
        self.totals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Feed `(ms since start, counter)` frames with the belt running; the
    /// frames' results.
    fn feed(tracker: &mut FootfallTracker, t0: Instant, frames: &[(u64, u16)]) -> Vec<Footfalls> {
        frames
            .iter()
            .map(|(t, count)| tracker.on_frame(t0 + ms(*t), *count, true))
            .collect()
    }

    fn sums(frames: &[Footfalls]) -> (u32, u32) {
        frames.iter().fold((0, 0), |(raw, steps), f| {
            (raw + f.raw as u32, steps + f.steps as u32)
        })
    }

    #[test]
    fn the_first_frame_only_sets_the_baseline() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let f = t.on_frame(t0, 438, true);
        assert_eq!((f.raw, f.steps, f.reset), (0, 0, false));
        assert_eq!(t.count(), Some(438));
        assert_eq!(t.last_step_at(), None);
    }

    /// The sum of increases, never last minus first: a reset mid-walk
    /// (438 to 0, as recorded) adds nothing and loses nothing.
    #[test]
    fn a_walk_is_the_sum_of_increases_across_resets() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let mut frames = vec![(0, 436)];
        // Two steps, a fall to 0, three more steps, a jump of 40, one step.
        frames.extend([(700, 437), (1400, 438), (2100, 0)]);
        frames.extend([(2800, 1), (3500, 2), (4200, 3), (4900, 43), (5600, 44)]);
        let out = feed(&mut t, t0, &frames);
        assert_eq!(sums(&out), (6, 6));
        assert_eq!(out.iter().filter(|f| f.reset).count(), 2);
        assert_eq!(t.totals().resets, 2);
        assert_eq!(t.count(), Some(44));
        // A reset frame is not a step: the newest step is still the one before.
        assert_eq!(out[3].steps, 0);
        assert_eq!(out[3].last_step_at(), None);
    }

    #[test]
    fn a_jump_of_five_counts_and_six_is_a_reset() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let out = feed(&mut t, t0, &[(0, 10), (4000, 15), (8000, 21)]);
        assert_eq!((out[1].raw, out[1].steps, out[1].reset), (5, 5, false));
        assert_eq!((out[2].raw, out[2].reset), (0, true));
    }

    /// At the 150 ms poll frames come about 180 ms apart: a count in the
    /// frame right after a counted one is under 0.3 s on and is dropped; one
    /// two frames on is kept.
    #[test]
    fn a_count_too_soon_after_a_step_is_a_double() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let out = feed(
            &mut t,
            t0,
            &[
                (0, 0),
                (180, 1), // a step
                (360, 2), // 180 ms on: its double
                (540, 2),
                (720, 2),
                (900, 3), // 720 ms after the step: a step
                (1080, 3),
                (1260, 4), // 360 ms on: a quick step, kept
            ],
        );
        let kept: Vec<u8> = out.iter().map(|f| f.steps).collect();
        assert_eq!(kept, [0, 1, 0, 0, 0, 1, 0, 1]);
        assert_eq!(out[2].doubles(), 1);
        assert_eq!(sums(&out), (4, 3));
        assert_eq!(t.totals().doubles, 1);
        // The dropped count leaves the step's time alone.
        assert_eq!(out[1].last_step_at(), Some(t0 + ms(90)));
        assert_eq!(t.last_step_seen_at(), Some(t0 + ms(1260)));
    }

    /// +2 in one short frame: the extra count is the double.
    #[test]
    fn plus_two_in_a_short_frame_keeps_one() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let out = feed(&mut t, t0, &[(0, 0), (180, 0), (420, 2), (600, 2)]);
        assert_eq!((out[2].raw, out[2].steps, out[2].doubles()), (2, 1, 1));
    }

    /// A late frame carries several real steps: +2 after 0.66 s (the 600 ms
    /// poll) and +3 after 2.4 s of silence are all kept.
    #[test]
    fn a_late_frame_keeps_every_step_that_fits() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let out = feed(
            &mut t,
            t0,
            &[(0, 0), (660, 1), (1320, 3), (1980, 4), (4380, 7)],
        );
        let kept: Vec<u8> = out.iter().map(|f| f.steps).collect();
        assert_eq!(kept, [0, 1, 2, 1, 3]);
        // Their times are spread over the frame's time, oldest first.
        let times: Vec<Instant> = out[4].step_times().collect();
        assert_eq!(times.len(), 3);
        assert!(times[0] > t0 + ms(1980) && times[2] < t0 + ms(4380));
        assert!(times.windows(2).all(|w| w[1] - w[0] >= DOUBLE_STEP_GAP));
    }

    /// Frames that bunch up (a late one, then the next on time): arrival
    /// times are 245 ms apart, but the late frame's step was some time in
    /// its 0.82 s, so the second count is a step, not a double.
    #[test]
    fn a_step_after_a_late_frame_is_judged_by_the_frames_time_not_arrival() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let out = feed(&mut t, t0, &[(0, 7), (823, 8), (1068, 9)]);
        assert_eq!((out[1].steps, out[2].steps), (1, 1));
    }

    /// Two frames delivered together (0 ms apart) after a gap: the second
    /// one's count has no time of its own and is dropped as a double.
    #[test]
    fn a_count_in_a_frame_delivered_with_the_one_before_is_dropped() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let out = feed(&mut t, t0, &[(0, 7), (300, 8), (300, 9)]);
        assert_eq!((out[1].steps, out[2].steps), (1, 0));
    }

    #[test]
    fn live_needs_three_counting_frames_with_the_belt_running() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        // Counting with the belt not running (winding down) does not count.
        t.on_frame(t0, 0, false);
        t.on_frame(t0 + ms(700), 1, false);
        assert!(!t.live());
        // A deck that always sends 0 never goes live; resets do not count.
        for i in 0..20 {
            t.on_frame(t0 + ms(1400 + i * 700), 0, true);
        }
        assert!(!t.live());
        feed(&mut t, t0, &[(20_000, 1), (20_700, 2)]);
        assert!(!t.live());
        feed(&mut t, t0, &[(21_400, 3)]);
        assert!(t.live());
    }

    /// A new link starts the live rule over but keeps the counter, so a
    /// short drop loses no steps and tells whether the counter moved.
    #[test]
    fn a_reconnect_restarts_live_and_keeps_the_count() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        feed(&mut t, t0, &[(0, 10), (700, 11), (1400, 12), (2100, 13)]);
        assert!(t.live());
        t.on_connect();
        assert!(!t.live());
        assert_eq!(t.count(), Some(13));
        // 3 s later the deck is 4 further on: those steps count.
        let f = t.on_frame(t0 + ms(5100), 17, true);
        assert_eq!((f.raw, f.steps, f.reset), (4, 4, false));
        // A deck switched off and on meanwhile reads 0: a reset.
        t.on_connect();
        let f = t.on_frame(t0 + ms(60_000), 0, true);
        assert!(f.reset);
        assert_eq!(t.totals().steps, 7);
    }

    #[test]
    fn steps_since_counts_the_recent_real_steps() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let frames: Vec<(u64, u16)> = (0..=100).map(|i| (i * 700, i as u16)).collect();
        feed(&mut t, t0, &frames);
        // Steps sit mid-frame: 350, 1050, ... 69_650 ms. The last 10 s hold 14.
        assert_eq!(t.steps_since(t0 + ms(60_000)), 14);
        assert_eq!(t.steps_since(t0 + ms(70_000)), 0);
        // Only the newest RECENT_STEPS are kept.
        assert_eq!(t.steps_since(t0), RECENT_STEPS);
    }

    /// The wrap at 65535 reads as a fall: a reset, which loses the frame's
    /// one or two steps and nothing else.
    #[test]
    fn the_counter_wrapping_is_a_reset() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        let out = feed(
            &mut t,
            t0,
            &[(0, 65_534), (700, 65_535), (1400, 0), (2100, 1)],
        );
        assert_eq!(sums(&out), (2, 2));
        assert!(out[2].reset);
    }
}

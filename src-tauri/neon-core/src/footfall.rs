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
//! - **Known live.** A treadmill whose counter went live once is remembered
//!   ([`KnownLive`], per treadmill), so the first walk of a later connection
//!   counts the deck's steps from its first step. Only the walk's step count
//!   reads it: the live rule, and everything that gates on it, still waits
//!   for [`LIVE_MOVES`] on each connection. A remembered counter that stays
//!   still for [`KNOWN_LIVE_FROZEN`] of running belt is forgotten.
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
//! - [`FootfallTracker::frozen_running`]: running belt since the counter last
//!   counted, on this connection.
//! - [`KnownLive`]: the treadmill's counter proved live on an earlier
//!   connection (`OrchestratorState::deck_steps_known_live`).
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

/// A remembered counter (`KnownLive`) that has not counted once in this much
/// running belt on a connection is taken as not counting: the walk falls back
/// to the estimate and the memory is cleared. The belt can run empty before
/// the first step, and that must not clear it. In the traffic recordings of
/// the Jogwell Ares 11 Elite (2026-11-15 to 2026-11-28) the first count came
/// 0.4 to 3.5 s after the belt started on 9 walks, and 88.9 s on one where
/// the belt ran empty first; the longest still stretch inside a walk was
/// 58.2 s (stepping off). 2 minutes is clear of all of them. A wrong clear
/// only costs one walk the estimate-then-swap of a deck never seen counting,
/// and the memory comes back once the counter goes live.
pub const KNOWN_LIVE_FROZEN: Duration = Duration::from_secs(120);

/// How many of the newest real step times are kept for [`FootfallTracker::steps_since`]
/// and [`FootfallTracker::cadence_spm`]. 64 steps cover [`CADENCE_WINDOW`] up
/// to 190 steps a minute, past a run on any walking deck; the recordings
/// walked at 88 to 106.
pub const RECENT_STEPS: usize = 64;

/// The window cadence is worked out over. A step's time is only known to
/// within its frame, and frames arrive bunched by up to about 0.5 s, so a
/// short window swings with every late frame. Over the traffic recordings of
/// the Jogwell Ares 11 Elite at a steady 1.9 to 2.5 km/h (88 to 106 steps a
/// minute, 600 ms poll) the reading spread (one standard deviation) by 4.8
/// to 8.3 steps a minute over 10 s, 2.9 to 6.4 over 20 s and 1.7 to 5.0 over
/// 30 s. 20 s takes most of that gain and still follows a speed change
/// within one look at the HUD.
pub const CADENCE_WINDOW: Duration = Duration::from_secs(20);

/// The shortest run of steps a cadence is given for: 10 s, half the window,
/// so the first reading of a walk is already steadier than a few frames.
pub const CADENCE_MIN_SPAN: Duration = Duration::from_secs(10);

/// A gap between steps longer than this is someone off the deck, not a slow
/// step: cadence counts only the steps since it, and none shows until there
/// are [`CADENCE_MIN_SPAN`] of them again. While walking, the recordings'
/// longest wait between two frames that counted was 2.4 s (one after 2 s,
/// three over 2 s in 3,532 counting frames); 3 s clears it.
pub const CADENCE_SILENCE: Duration = Duration::from_secs(3);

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
    /// Running belt since the counter last counted, on this connection.
    frozen_running: Duration,
    totals: FootfallTotals,
}

impl FootfallTracker {
    /// A new connection: the live rule starts over, as the deck may be
    /// another one. The counter's last value stays, so a short drop in the
    /// link loses no steps and a counter that changed meanwhile reads as a
    /// reset.
    pub fn on_connect(&mut self) {
        self.live_moves = 0;
        self.frozen_running = Duration::ZERO;
    }

    /// One status frame: the counter reads `count` at `at`. `running` is the
    /// belt running (status 3) in this frame; only counts seen then make the
    /// counter live.
    pub fn on_frame(&mut self, at: Instant, count: u16, running: bool) -> Footfalls {
        let mut out = Footfalls::none(at);
        let Some((before, from)) = self.last.replace((count, at)) else {
            return out;
        };
        if count <= before || count - before > RESET_JUMP {
            // Not counting: time with the belt running adds up.
            if running {
                self.frozen_running += at.saturating_duration_since(from);
            }
        } else {
            self.frozen_running = Duration::ZERO;
        }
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

    /// Running belt since the counter last counted, on this connection: the
    /// frames' time while the belt ran and the counter stood still (or
    /// reset). 0 after any count, and on a new connection.
    pub fn frozen_running(&self) -> Duration {
        self.frozen_running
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

    /// Steps a minute at `now`, from the real steps of the last
    /// [`CADENCE_WINDOW`]: the steps between the first and the newest over the
    /// time between them, so where the window's edges fall changes nothing.
    /// Only the steps since the last gap over [`CADENCE_SILENCE`] count. None
    /// while the counter isn't live, with no step for [`CADENCE_SILENCE`], or
    /// with under [`CADENCE_MIN_SPAN`] of steps to go on.
    pub fn cadence_spm(&self, now: Instant) -> Option<f32> {
        if !self.live() {
            return None;
        }
        let newest = *self.recent.back()?;
        let seen = self.last_step_seen_at()?;
        if now.saturating_duration_since(seen) > CADENCE_SILENCE {
            return None;
        }
        let since = now.checked_sub(CADENCE_WINDOW);
        let mut first = newest;
        let mut gaps = 0u32;
        for t in self.recent.iter().rev().skip(1) {
            if since.is_some_and(|s| *t < s)
                || first.saturating_duration_since(*t) > CADENCE_SILENCE
            {
                break;
            }
            first = *t;
            gaps += 1;
        }
        let span = newest.saturating_duration_since(first);
        if span < CADENCE_MIN_SPAN {
            return None;
        }
        Some(gaps as f32 * 60.0 / span.as_secs_f32())
    }

    /// What the tracker has counted since it was made.
    pub fn totals(&self) -> FootfallTotals {
        self.totals
    }
}

/// The settings key that remembers the step counter of the treadmill with
/// this device id (as DECK_PROFILE normalizes it) proved live. Kept beside
/// `beltLoop:<id>` and `calibrationPoints:<id>`, loaded with them
/// (`bluetooth::switch_calibration`).
pub fn known_live_key_for(device_id: &str) -> String {
    format!("deckStepsLive:{device_id}")
}

/// The treadmill in use has a step counter that went live on an earlier
/// connection. Only the walk's step count reads it
/// (`SessionState::deck_counted`); [`FootfallTracker::live`] stays per
/// connection, so the features that gate on a live counter still wait for
/// it on each link.
#[derive(Debug, Default)]
pub struct KnownLive {
    /// The settings key of the treadmill in use; none before one is known.
    key: Option<String>,
    live: bool,
    /// Changed since it was loaded or saved.
    unsaved: bool,
}

impl KnownLive {
    /// The value stored for the treadmill under `key`.
    pub fn load(&mut self, key: String, live: bool) {
        self.key = Some(key);
        self.live = live;
        self.unsaved = false;
    }

    /// The counter proved live before.
    pub fn get(&self) -> bool {
        self.live
    }

    /// Remember (`true`) or forget the counter. Does nothing before a
    /// treadmill is known, as there is nowhere to keep it.
    pub fn set(&mut self, live: bool) {
        if self.key.is_some() && self.live != live {
            self.live = live;
            self.unsaved = true;
        }
    }

    /// The key and the value to save, once per change.
    pub fn take_unsaved(&mut self) -> Option<(String, bool)> {
        if !std::mem::take(&mut self.unsaved) {
            return None;
        }
        self.key.clone().map(|k| (k, self.live))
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

    /// Frames every `gap_ms` with one count each, from `from_ms`.
    fn walk(
        t: &mut FootfallTracker,
        t0: Instant,
        from_ms: u64,
        gap_ms: u64,
        frames: u64,
        count: u16,
    ) -> u16 {
        let mut c = count;
        for i in 0..frames {
            c += 1;
            t.on_frame(t0 + ms(from_ms + i * gap_ms), c, true);
        }
        c
    }

    /// 100 steps a minute: one step every 600 ms.
    #[test]
    fn cadence_is_steps_a_minute_over_the_window() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        t.on_frame(t0, 0, true);
        // 9 s of steps: live, but under CADENCE_MIN_SPAN.
        walk(&mut t, t0, 600, 600, 16, 0);
        assert!(t.live());
        assert_eq!(t.cadence_spm(t0 + ms(9_700)), None);
        walk(&mut t, t0, 10_200, 600, 50, 16);
        let spm = t.cadence_spm(t0 + ms(39_700)).unwrap();
        assert!((spm - 100.0).abs() < 0.5, "{spm}");
    }

    /// Bunched frames (one late by 0.5 s, then the next on time) barely move
    /// the reading, as they would over a few frames.
    #[test]
    fn cadence_rides_out_bunched_frames() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        t.on_frame(t0, 0, true);
        let mut c = 0;
        for i in 1..=60u64 {
            c += 1;
            let late = if i % 7 == 0 { 500 } else { 0 };
            t.on_frame(t0 + ms(i * 600 + late), c, true);
        }
        let spm = t.cadence_spm(t0 + ms(36_100)).unwrap();
        assert!((spm - 100.0).abs() < 3.0, "{spm}");
    }

    /// Stepping off: no cadence after CADENCE_SILENCE, and back on, only the
    /// new steps count, so the stop never drags the reading down.
    #[test]
    fn cadence_ends_when_the_steps_stop_and_restarts_from_the_new_steps() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        t.on_frame(t0, 0, true);
        let c = walk(&mut t, t0, 600, 600, 30, 0);
        assert!(t.cadence_spm(t0 + ms(18_100)).is_some());
        // Frames keep coming with the count still.
        for i in 1..=8u64 {
            t.on_frame(t0 + ms(18_000 + i * 600), c, true);
        }
        assert_eq!(t.cadence_spm(t0 + ms(21_300)), None);
        // 5 s off the deck, then 6 s of steps at 120 a minute: too few yet.
        let c = walk(&mut t, t0, 23_300, 500, 12, c);
        assert_eq!(t.cadence_spm(t0 + ms(28_600)), None);
        walk(&mut t, t0, 29_300, 500, 12, c);
        let spm = t.cadence_spm(t0 + ms(34_900)).unwrap();
        assert!((spm - 120.0).abs() < 0.5, "{spm}");
    }

    /// A counter that isn't live (a deck that never counts, or a new link)
    /// gives no cadence.
    #[test]
    fn no_cadence_without_a_live_counter() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        t.on_frame(t0, 0, true);
        let c = walk(&mut t, t0, 600, 600, 30, 0);
        assert!(t.cadence_spm(t0 + ms(18_100)).is_some());
        t.on_connect();
        assert_eq!(t.cadence_spm(t0 + ms(18_100)), None);
        walk(&mut t, t0, 18_600, 600, 3, c);
        assert!(t.cadence_spm(t0 + ms(19_900)).is_some());
        assert_eq!(FootfallTracker::default().cadence_spm(t0), None);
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

    /// Running belt adds up while the counter stands still or resets; a
    /// count, or a new connection, starts it over. A stopped belt adds
    /// nothing.
    #[test]
    fn frozen_running_counts_still_running_belt() {
        let mut t = FootfallTracker::default();
        let t0 = Instant::now();
        feed(&mut t, t0, &[(0, 5), (1000, 5), (2000, 5), (3000, 0)]);
        assert_eq!(t.frozen_running(), ms(3000));
        t.on_frame(t0 + ms(4000), 0, false);
        assert_eq!(t.frozen_running(), ms(3000));
        feed(&mut t, t0, &[(5000, 1)]);
        assert_eq!(t.frozen_running(), Duration::ZERO);
        feed(&mut t, t0, &[(6000, 1)]);
        t.on_connect();
        assert_eq!(t.frozen_running(), Duration::ZERO);
    }

    /// Known live is saved once per change, and only for a known treadmill.
    #[test]
    fn known_live_saves_each_change_once() {
        let mut k = KnownLive::default();
        k.set(true);
        assert!(!k.get(), "no treadmill yet");
        assert_eq!(k.take_unsaved(), None);
        k.load(known_live_key_for("AABB"), false);
        k.set(true);
        k.set(true);
        assert!(k.get());
        assert_eq!(k.take_unsaved(), Some(("deckStepsLive:AABB".into(), true)));
        assert_eq!(k.take_unsaved(), None);
        k.set(false);
        assert_eq!(k.take_unsaved(), Some(("deckStepsLive:AABB".into(), false)));
        k.load(known_live_key_for("CCDD"), true);
        assert_eq!(k.take_unsaved(), None, "a load is not a change");
    }
}

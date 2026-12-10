//! TRIM_TAIL (#673): cut a saved walk at a point picked on its History chart,
//! for a walk where the belt kept running after the walker left it.
//!
//! `plan_trim` is the pure rule: it snaps the picked time to a saved sample,
//! works out how much belt time goes with the tail, and refuses a cut that
//! would leave too little walk. `trim_session` applies a plan inside one
//! transaction through the same cut a walk-away stop makes
//! (`persistence::cut_session`: samples after the point go, the totals are
//! worked out again from what is left, and the cut belt time and distance go
//! to `belt_extra_*`, since the belt really ran them), then queues the walk
//! for DATA_HAVEN as a whole walk (`cloud::outbox::walk_edited`), so the
//! cloud copy and the other devices get the shorter walk and its fewer sample
//! chunks. A walk already on Strava keeps its Strava copy as uploaded.

use crate::cloud::outbox;
use crate::persistence::{self, Sample};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// The shortest walk a trim may leave: a minute of belt time. Under that the
/// walk is noise (a step on and off), and DELETE is the better tool for it.
pub const MIN_KEEP_S: i64 = 60;
/// The fewest samples a trim may leave: two, the least History's chart draws
/// (one point is not a line), so a trimmed walk can still be read and trimmed.
pub const MIN_KEEP_SAMPLES: usize = 2;

/// Where a trim cuts and what it keeps, for the confirm text and the result.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct TrimPlan {
    /// The kept walk's last sample (epoch ms); every later sample goes.
    #[ts(type = "number")]
    pub at_ms: i64,
    /// `at_ms` on the chart's clock: seconds from the walk's first sample.
    #[ts(type = "number")]
    pub at_chart_s: i64,
    /// The walk's distance after the cut, in metres.
    pub keep_m: f64,
    /// The walk's belt time after the cut, in seconds.
    #[ts(type = "number")]
    pub keep_s: i64,
    /// The belt time the cut takes off, in seconds.
    #[ts(type = "number")]
    pub cut_s: i64,
}

/// Why a trim is refused, in Rust's words for the line under TRIM_TAIL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimRefusal {
    /// No such walk, or it has too few samples to cut.
    NoSamples,
    /// The picked point is the walk's last sample: nothing after it to cut.
    NothingAfter,
    /// The cut would leave under `MIN_KEEP_S` or `MIN_KEEP_SAMPLES`.
    TooShort,
}

impl TrimRefusal {
    pub fn sentence(self) -> &'static str {
        match self {
            TrimRefusal::NoSamples => "TRIM_TAIL needs a walk with saved samples.",
            TrimRefusal::NothingAfter => "Pick a point before your walk's end.",
            TrimRefusal::TooShort => "TRIM_TAIL keeps at least 1 minute of walking.",
        }
    }
}

/// The index of the sample nearest `at_ms` (the earlier one on a tie), in
/// samples ordered by time. `None` without samples.
fn nearest(samples: &[Sample], at_ms: i64) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (i, s) in samples.iter().enumerate() {
        let d = (s.timestamp.unwrap_or(0) - at_ms).abs();
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Seconds the belt ran from sample `from` to the walk's end (`end_ms`): each
/// sample's time to the next (or to the end) while its speed was above 0. A
/// sample is saved each second while a walk is open, paused too (at 0 km/h),
/// so this is the deck's running time the tail held; a gap with the belt
/// running (a lost link) counts, as the deck's timer counted it.
fn running_s_after(samples: &[Sample], from: usize, end_ms: i64) -> i64 {
    let mut ms = 0i64;
    for (i, s) in samples.iter().enumerate().skip(from) {
        let at = s.timestamp.unwrap_or(0);
        let next = samples
            .get(i + 1)
            .and_then(|n| n.timestamp)
            .unwrap_or(end_ms);
        if s.speed > 0.0 {
            ms += (next - at).max(0);
        }
    }
    ms / 1000
}

/// Plan a trim of a walk with these `samples` (oldest first), its saved belt
/// time `duration_s` and end `end_ms`, at the picked time `pick_ms`, which
/// snaps to the nearest sample.
pub fn plan_trim(
    samples: &[Sample],
    duration_s: i64,
    end_ms: i64,
    pick_ms: i64,
) -> Result<TrimPlan, TrimRefusal> {
    if samples.len() < MIN_KEEP_SAMPLES {
        return Err(TrimRefusal::NoSamples);
    }
    let k = nearest(samples, pick_ms).ok_or(TrimRefusal::NoSamples)?;
    if k + 1 >= samples.len() {
        return Err(TrimRefusal::NothingAfter);
    }
    let duration_s = duration_s.max(0);
    let cut_s = running_s_after(samples, k, end_ms).min(duration_s);
    let keep_s = duration_s - cut_s;
    if k + 1 < MIN_KEEP_SAMPLES || keep_s < MIN_KEEP_S {
        return Err(TrimRefusal::TooShort);
    }
    let at_ms = samples[k].timestamp.unwrap_or(0);
    let first_ms = samples[0].timestamp.unwrap_or(at_ms);
    Ok(TrimPlan {
        at_ms,
        at_chart_s: (at_ms - first_ms).max(0) / 1000,
        keep_m: f64::from(samples[k].distance).max(0.0),
        keep_s,
        cut_s,
    })
}

/// A trim that went through: the plan, and whether DATA_HAVEN queued the
/// walk (so its worker should wake).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trimmed {
    pub plan: TrimPlan,
    pub queued: bool,
}

/// What `trim_session` found.
pub type TrimResult = Result<Trimmed, TrimRefusal>;

/// Read walk `id` and plan a trim at `pick_ms`, changing nothing (the
/// confirm text). A walk recorded on another device is refused by the caller.
pub fn plan_for(
    conn: &Connection,
    id: i64,
    pick_ms: i64,
) -> rusqlite::Result<Result<TrimPlan, TrimRefusal>> {
    let row = conn
        .query_row(
            "SELECT COALESCE(duration_seconds, 0), end_time FROM sessions WHERE id = ?1",
            params![id],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?;
    let Some((duration_s, end_ms)) = row else {
        return Ok(Err(TrimRefusal::NoSamples));
    };
    let samples = persistence::samples_of(conn, id)?;
    Ok(plan_trim(&samples, duration_s, end_ms, pick_ms))
}

/// Trim walk `id` at `pick_ms` (snapped to a sample) in one transaction: the
/// cut, then the walk queued for DATA_HAVEN when the cloud has it or is about
/// to (`outbox::walk_edited`, a whole walk, so the cloud drops the chunks the
/// walk no longer has).
pub fn trim_session(
    conn: &mut Connection,
    id: i64,
    pick_ms: i64,
    now_ms: i64,
) -> rusqlite::Result<TrimResult> {
    let tx = conn.transaction()?;
    let plan = match plan_for(&tx, id, pick_ms)? {
        Ok(plan) => plan,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if persistence::cut_session(&tx, id, plan.at_ms, plan.cut_s)?.is_none() {
        // The point is not inside the walk's start and end: nothing to cut.
        return Ok(Err(TrimRefusal::NothingAfter));
    }
    let queued = outbox::walk_edited(&tx, id, outbox::Kind::Walk, now_ms)?;
    tx.commit()?;
    Ok(Ok(Trimmed { plan, queued }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::{insert_sample, memory_db, samples_of};

    const T0: i64 = 1_800_000_000_000;

    /// One sample a second for `n` seconds at `kmh`, the distance adding up.
    fn steady(n: usize, kmh: f32) -> Vec<Sample> {
        (0..n)
            .map(|i| Sample {
                timestamp: Some(T0 + i as i64 * 1000),
                speed: kmh,
                distance: kmh / 3.6 * i as f32,
                ..Sample::default()
            })
            .collect()
    }

    #[test]
    fn the_pick_snaps_to_the_nearest_sample_and_keeps_its_distance() {
        let samples = steady(600, 3.6);
        let plan = plan_trim(&samples, 600, T0 + 600_000, T0 + 300_400).unwrap();
        assert_eq!(plan.at_ms, T0 + 300_000);
        assert_eq!(plan.at_chart_s, 300);
        assert!((plan.keep_m - 300.0).abs() < 0.01, "{}", plan.keep_m);
        assert_eq!((plan.keep_s, plan.cut_s), (300, 300));
        let plan = plan_trim(&samples, 600, T0 + 600_000, T0 + 300_600).unwrap();
        assert_eq!(plan.at_ms, T0 + 301_000);
    }

    #[test]
    fn paused_seconds_in_the_tail_cost_no_belt_time() {
        // 5 minutes walked, 2 paused (0 km/h), 3 more walked: the deck's 480 s.
        let mut samples = steady(600, 3.6);
        for s in &mut samples[300..420] {
            s.speed = 0.0;
        }
        let plan = plan_trim(&samples, 480, T0 + 600_000, T0 + 240_000).unwrap();
        assert_eq!(plan.cut_s, 60 + 180, "the pause is not belt time");
        assert_eq!(plan.keep_s, 240);
    }

    #[test]
    fn a_cut_leaving_under_a_minute_or_at_the_end_is_refused() {
        let samples = steady(600, 3.6);
        assert_eq!(
            plan_trim(&samples, 600, T0 + 600_000, T0 + 30_000),
            Err(TrimRefusal::TooShort)
        );
        assert_eq!(
            plan_trim(&samples, 600, T0 + 600_000, T0),
            Err(TrimRefusal::TooShort),
            "one sample is no walk"
        );
        assert_eq!(
            plan_trim(&samples, 600, T0 + 600_000, T0 + 9_999_000),
            Err(TrimRefusal::NothingAfter)
        );
        assert_eq!(
            plan_trim(&samples[..1], 600, T0 + 600_000, T0),
            Err(TrimRefusal::NoSamples)
        );
        assert!(plan_trim(&samples, 600, T0 + 600_000, T0 + 60_000).is_ok());
    }

    /// A walk row ending at `end` and its samples, saved the way a walk's end
    /// saves them; the totals follow the samples (calories 0.06 a metre, the
    /// steps the last sample's, heart rate and cadence their averages).
    fn save_walk(conn: &Connection, samples: &[Sample], end: i64) -> i64 {
        let last = samples.last().unwrap();
        let duration = running_s_after(samples, 0, end);
        let distance = f64::from(last.distance);
        let hr: Vec<u16> = samples.iter().filter_map(|s| s.heart_rate).collect();
        let cad: Vec<u16> = samples.iter().filter_map(|s| s.cadence).collect();
        let avg = |v: &[u16]| {
            (!v.is_empty())
                .then(|| (v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64).round() as i64)
        };
        let moving: Vec<f32> = samples
            .iter()
            .filter(|s| s.speed > 0.0)
            .map(|s| s.incline)
            .collect();
        conn.execute(
            "INSERT INTO sessions (start_time, end_time, duration_seconds, distance_meters,
                raw_distance_meters, calories, steps, raw_steps, estimated_steps, avg_speed,
                raw_avg_speed, avg_incline, avg_heart_rate, max_heart_rate, avg_cadence, climb_m)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                samples[0].timestamp.unwrap(),
                end,
                duration,
                distance,
                distance * 0.06,
                f64::from(last.steps),
                f64::from(last.raw_steps),
                f64::from(last.estimated_steps),
                distance / duration as f64 * 3.6,
                moving.iter().sum::<f32>() / moving.len() as f32,
                avg(&hr),
                hr.iter().max().map(|&m| m as i64),
                avg(&cad),
                crate::strava_plan::session_climb_m(distance, samples),
            ],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        for s in samples {
            insert_sample(conn, id, s, s.timestamp.unwrap()).unwrap();
        }
        id
    }

    /// 20 minutes walked uphill with a watch and a step counter, then 10
    /// minutes of belt with nobody on it.
    fn padded_walk() -> Vec<Sample> {
        (0..1800)
            .map(|i| {
                let walked = i < 1200;
                Sample {
                    timestamp: Some(T0 + i as i64 * 1000),
                    speed: 4.0,
                    raw_speed: 4.0,
                    incline: if i < 600 { 2.0 } else { 5.0 },
                    distance: 4.0 / 3.6 * i as f32,
                    raw_distance: 4.0 / 3.6 * i as f32,
                    steps: (i.min(1200) * 2) as f32,
                    raw_steps: (i.min(1200) * 2) as f32,
                    estimated_steps: (i * 2) as f32,
                    heart_rate: walked.then_some(100 + (i % 40) as u16),
                    cadence: walked.then_some(110 + (i % 7) as u16),
                    key_presses: None,
                }
            })
            .collect()
    }

    /// A walk's saved totals: (end, belt time), the measures in the order
    /// named in `MEASURES`, and (avg and max heart rate, avg cadence).
    #[derive(Debug, PartialEq)]
    struct Totals {
        end_and_time: (i64, i64),
        measures: [f64; 8],
        readings: (Option<i64>, Option<i64>, Option<i64>),
    }

    const MEASURES: [&str; 8] = [
        "distance_meters",
        "raw_distance_meters",
        "calories",
        "steps",
        "estimated_steps",
        "avg_speed",
        "avg_incline",
        "climb_m",
    ];

    fn totals(conn: &Connection, id: i64) -> Totals {
        conn.query_row(
            &format!(
                "SELECT end_time, duration_seconds, avg_heart_rate, max_heart_rate, avg_cadence, {}
                 FROM sessions WHERE id = ?1",
                MEASURES.join(", ")
            ),
            params![id],
            |r| {
                let mut measures = [0.0; 8];
                for (i, m) in measures.iter_mut().enumerate() {
                    *m = r.get(5 + i)?;
                }
                Ok(Totals {
                    end_and_time: (r.get(0)?, r.get(1)?),
                    readings: (r.get(2)?, r.get(3)?, r.get(4)?),
                    measures,
                })
            },
        )
        .unwrap()
    }

    #[test]
    fn a_trimmed_walk_adds_up_like_a_walk_saved_with_only_its_kept_samples() {
        let conn = &mut memory_db();
        let all = padded_walk();
        let long = save_walk(conn, &all, T0 + 1_800_000);
        // The same walk had the walker pressed DUMP at 20:00, with the
        // samples up to then.
        let short = save_walk(conn, &all[..=1200], T0 + 1_200_000);

        let done = trim_session(conn, long, T0 + 1_200_300, T0)
            .unwrap()
            .unwrap();
        assert_eq!(done.plan.at_ms, T0 + 1_200_000);
        assert!(!done.queued, "never backed up: nothing for the cloud");

        let (t, s) = (totals(conn, long), totals(conn, short));
        assert_eq!(t.end_and_time, s.end_and_time, "end and belt time");
        assert_eq!(t.readings, s.readings, "heart rate and cadence");
        for (i, name) in MEASURES.iter().enumerate() {
            let (a, b) = (t.measures[i], s.measures[i]);
            assert!(
                (a - b).abs() <= 0.01,
                "{name}: trimmed {a}, saved short {b}"
            );
        }
        assert_eq!(samples_of(conn, long).unwrap().len(), 1201);
    }

    #[test]
    fn a_backed_up_walk_is_queued_whole_after_a_trim() {
        let conn = &mut memory_db();
        let id = save_walk(conn, &padded_walk(), T0 + 1_800_000);
        conn.execute(
            "UPDATE sessions SET cloud_synced_ms = 1, cloud_chunks = 2 WHERE id = ?1",
            params![id],
        )
        .unwrap();
        let done = trim_session(conn, id, T0 + 600_000, T0).unwrap().unwrap();
        assert!(done.queued);
        let kind: String = conn
            .query_row(
                "SELECT kind FROM cloud_outbox WHERE session_id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kind, "walk", "the samples go up again, not only the totals");
    }

    #[test]
    fn a_refused_trim_changes_nothing() {
        let conn = &mut memory_db();
        let id = save_walk(conn, &padded_walk(), T0 + 1_800_000);
        let before = totals(conn, id);
        assert_eq!(
            trim_session(conn, id, T0 + 20_000, T0).unwrap(),
            Err(TrimRefusal::TooShort)
        );
        assert_eq!(totals(conn, id), before);
        assert_eq!(samples_of(conn, id).unwrap().len(), 1800);
        assert_eq!(
            trim_session(conn, 999, T0, T0).unwrap(),
            Err(TrimRefusal::NoSamples)
        );
    }
}

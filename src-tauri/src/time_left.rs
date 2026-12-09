//! TIME_LEFT (#668): roughly how many minutes of walking a distance still to
//! go takes, for DAILY_QUOTA's km left today and MARK_STOP's km to the mark.
//! A readout only: nothing here sends a toast, raises a card or moves the
//! belt. Pure, so the maths is unit-tested; the snapshot emitter picks the
//! pace and the two features put the result in their own snapshots.

use crate::protocol::MachineStatus;

/// The slowest pace worth timing a distance by. Under it the belt is easing
/// up or winding down (or today's walks are too short to say), and the
/// minutes would run to days: no reading is better than a wild one.
pub const MIN_PACE_KMH: f32 = 0.5;

/// Seconds of walking today before their average stands in for a still
/// belt's pace. A minute keeps a belt's ramp from a start, a few slow
/// seconds, from passing for the day's pace.
pub const MIN_AVERAGE_S: u64 = 60;

/// The pace the minutes are worked out at: the belt's own speed while it
/// runs, else today's average walking speed, else none.
///
/// Today's average is today's distance over today's walking time
/// (`session.daily_distance_m` over `session.daily_time_s`): both already in
/// the snapshot, both from the same walks (saved ones and the open one), and
/// the time is the deck's own walk clock, which stops with the belt, so a
/// pause or a long STASIS does not drag the pace down. It is the user's pace
/// at this desk today, the best guess for the walk that finishes the day's
/// km or the paused walk that reaches its mark. Older walks are left out on
/// purpose: a pace from other days (a program day, a slow day) would say
/// less about today than today's own walks.
pub fn pace_kmh(status: MachineStatus, belt_kmh: f32, daily_m: f64, daily_s: u64) -> Option<f32> {
    if status == MachineStatus::Running && belt_kmh >= MIN_PACE_KMH {
        return Some(belt_kmh);
    }
    if daily_s < MIN_AVERAGE_S || daily_m <= 0.0 {
        return None;
    }
    let average = (daily_m / 1000.0 / (daily_s as f64 / 3600.0)) as f32;
    (average.is_finite() && average >= MIN_PACE_KMH).then_some(average)
}

/// Whole minutes to walk `left_km` at `pace_kmh`, to the nearest minute; 0
/// for under a minute. None with nothing left or no pace.
pub fn minutes(left_km: f32, pace_kmh: Option<f32>) -> Option<u32> {
    let pace = pace_kmh.filter(|p| p.is_finite() && *p >= MIN_PACE_KMH)?;
    if !(left_km.is_finite() && left_km > 0.0) {
        return None;
    }
    let raw = left_km / pace * 60.0;
    Some(if raw < 1.0 { 0 } else { raw.round() as u32 })
}

/// The minutes as the windows show them: "under 1 min", "12 min", "1 h",
/// "1 h 5 min". Empty with none.
pub fn text(minutes: Option<u32>) -> String {
    match minutes {
        None => String::new(),
        Some(0) => "under 1 min".into(),
        Some(m) if m < 60 => format!("{m} min"),
        Some(m) if m % 60 == 0 => format!("{} h", m / 60),
        Some(m) => format!("{} h {} min", m / 60, m % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moving_belt_times_by_its_own_speed() {
        // A slow day's average is ignored while the belt runs.
        assert_eq!(
            pace_kmh(MachineStatus::Running, 3.2, 2000.0, 3600),
            Some(3.2)
        );
        assert_eq!(minutes(0.8, Some(3.2)), Some(15));
    }

    #[test]
    fn a_still_belt_times_by_todays_average() {
        // 4.2 km in 1 h 12 min is 3.5 km/h.
        let pace = pace_kmh(MachineStatus::Paused, 0.0, 4200.0, 72 * 60).unwrap();
        assert!((pace - 3.5).abs() < 1e-4, "{pace}");
        assert_eq!(minutes(0.7, Some(pace)), Some(12));
        // Stopped, or running below the slowest pace worth timing by (a ramp).
        assert!(pace_kmh(MachineStatus::Stopped, 0.0, 4200.0, 72 * 60).is_some());
        let ramp = pace_kmh(MachineStatus::Running, 0.3, 4200.0, 72 * 60).unwrap();
        assert!((ramp - 3.5).abs() < 1e-4);
    }

    #[test]
    fn no_pace_known_gives_no_minutes() {
        // Nothing walked today, or too little to average.
        assert_eq!(pace_kmh(MachineStatus::Stopped, 0.0, 0.0, 0), None);
        assert_eq!(pace_kmh(MachineStatus::Stopped, 0.0, 40.0, 30), None);
        // An average too slow to time by.
        assert_eq!(pace_kmh(MachineStatus::Stopped, 0.0, 100.0, 3600), None);
        assert_eq!(minutes(1.0, None), None);
        assert_eq!(minutes(1.0, Some(0.0)), None);
        assert_eq!(text(None), "");
    }

    #[test]
    fn nothing_left_gives_no_minutes() {
        assert_eq!(minutes(0.0, Some(3.5)), None);
        assert_eq!(minutes(-0.2, Some(3.5)), None);
    }

    #[test]
    fn minutes_round_to_the_nearest_and_under_one_says_so() {
        // 0.05 km at 3.5 km/h is 51 s.
        assert_eq!(minutes(0.05, Some(3.5)), Some(0));
        assert_eq!(text(Some(0)), "under 1 min");
        // 0.06 km is 62 s: 1 min.
        assert_eq!(minutes(0.06, Some(3.5)), Some(1));
        // 0.5 km at 3.5 km/h is 8.57 min: 9.
        assert_eq!(minutes(0.5, Some(3.5)), Some(9));
        assert_eq!(text(Some(9)), "9 min");
        assert_eq!(text(Some(59)), "59 min");
    }

    #[test]
    fn an_hour_and_more_reads_as_hours_and_minutes() {
        // 5 km at 3.5 km/h is 85.7 min.
        assert_eq!(minutes(5.0, Some(3.5)), Some(86));
        assert_eq!(text(Some(86)), "1 h 26 min");
        assert_eq!(text(Some(60)), "1 h");
        assert_eq!(text(Some(125)), "2 h 5 min");
        // The far end: 60 km at the slowest pace timed by.
        assert_eq!(text(minutes(60.0, Some(MIN_PACE_KMH))), "120 h");
    }
}

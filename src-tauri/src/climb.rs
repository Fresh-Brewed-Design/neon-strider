//! ALTITUDE_GAIN: metres climbed. Each metre walked uphill rises by the
//! incline (distance x incline / 100); flat and downhill add nothing and never
//! count back. One rule for every use: the live walk (`engine::integrate`),
//! the saved walk (`sessions.climb_meters`), History and Strava's `{climb_m}`
//! (`strava_plan`).

/// Metres risen walking `distance_m` metres at `incline_pct` percent.
pub fn rise_m(distance_m: f64, incline_pct: f64) -> f64 {
    if distance_m > 0.0 && incline_pct > 0.0 {
        distance_m * (incline_pct / 100.0)
    } else {
        0.0
    }
}

/// Metres climbed over one session's readings, in time order: each is the
/// metres walked since the session began and the incline at that reading.
/// The stretch up to a reading counts at that reading's incline; a distance
/// that goes back (a reset) adds nothing.
pub fn climb_over(readings: impl IntoIterator<Item = (f64, f64)>) -> f64 {
    let mut climb = 0.0_f64;
    let mut last = 0.0_f64;
    for (distance_m, incline_pct) in readings {
        if distance_m > last {
            climb += rise_m(distance_m - last, incline_pct);
        }
        last = distance_m;
    }
    climb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_walk_climbs_nothing() {
        assert_eq!(climb_over([(0.0, 0.0), (500.0, 0.0), (1000.0, 0.0)]), 0.0);
        assert_eq!(rise_m(1000.0, 0.0), 0.0);
    }

    #[test]
    fn uphill_rises_by_the_incline() {
        // 1 km at 5 %: 50 m.
        assert!((rise_m(1000.0, 5.0) - 50.0).abs() < 1e-9);
        // 100 m at 4 %, then 50 m at 10 %: 4 + 5 m.
        let c = climb_over([(0.0, 2.0), (100.0, 4.0), (150.0, 10.0)]);
        assert!((c - 9.0).abs() < 1e-9, "{c}");
    }

    #[test]
    fn downhill_and_resets_never_count_back() {
        assert_eq!(rise_m(100.0, -3.0), 0.0);
        assert_eq!(rise_m(-5.0, 10.0), 0.0);
        // Up 4 m, then downhill, then a distance reset, then up 1 m.
        let c = climb_over([(100.0, 4.0), (200.0, -2.0), (0.0, 5.0), (10.0, 10.0)]);
        assert!((c - 5.0).abs() < 1e-9, "{c}");
    }
}

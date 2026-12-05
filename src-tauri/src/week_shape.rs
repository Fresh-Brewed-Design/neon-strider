//! WEEK_SHAPE: the usual km on each weekday, Monday to Friday (issue #584).
//!
//! For each weekday, the average km walked on that weekday's desk days over
//! the last `WEEKS` weeks. Desk days are DESK_SYNC's (`desk_sync`): a day
//! the PC was used, plus every day walked on this PC (`counted_walk_days`).
//! A day the PC wasn't used is not a desk day, so it is left out of the
//! average instead of counting as 0 km. Weekends are not shown.
//!
//! A day's km is every saved walk that started on it, walks pulled from
//! other devices included (it is a desk day, so they count, as in DESK_SYNC).
//! Today is left out until it is over.
//!
//! No best day, record or streak: the bars only show the averages and how
//! many desk days each one is over.
//!
//! The pure part is `compute`; `week_shape` is the read-only query History
//! calls. This file is declared from `snapshot.rs` (`#[path]`), not `lib.rs`.

use crate::persistence;
use crate::snapshot::desk_sync::{counted_walk_days, day_key, local_date, parse_day, shift_back};
use crate::snapshot::weekly::SessionRow;
use crate::util::now_ms;
use chrono::{Datelike, NaiveDate, TimeZone, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tauri::AppHandle;

/// How many weeks back the averages look, ending yesterday.
/// Eight weeks gives each weekday up to eight desk days, enough that one odd
/// day doesn't set the bar, and recent enough that a change of routine shows
/// within two months.
pub const WEEKS: u32 = 8;

/// The weekdays shown, in order.
const SHOWN: [Weekday; 5] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
];

/// One weekday's bar.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct WeekdayShape {
    /// ISO weekday: 1 is Monday, 5 is Friday.
    pub weekday: u32,
    /// Average km walked on this weekday's desk days; 0 with none.
    pub avg_km: f64,
    /// This weekday's desk days in the window, which the average is over.
    pub desk_days: u32,
}

/// WEEK_SHAPE for History: Monday to Friday.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct WeekShape {
    /// Monday to Friday, always five entries.
    pub days: Vec<WeekdayShape>,
    /// Weekday desk days in the window, all five added up.
    pub desk_days: u32,
    /// How many weeks back the window reaches (`WEEKS`).
    pub weeks: u32,
}

fn metres(row: &SessionRow) -> f64 {
    if row.distance_m.is_finite() {
        row.distance_m.max(0.0)
    } else {
        0.0
    }
}

/// The averages over the `weeks` weeks before `today` (today left out).
///
/// `desk` is the recorded desk days; every day walked on this PC is a desk
/// day too, as DESK_SYNC counts them. Rows on other days are ignored.
pub fn compute<Tz: TimeZone>(
    rows: &[SessionRow],
    desk: &BTreeSet<NaiveDate>,
    today: NaiveDate,
    weeks: u32,
    tz: &Tz,
) -> WeekShape {
    let since = shift_back(today, u64::from(weeks) * 7);
    let walked = counted_walk_days(rows, desk, tz);
    let desk_days: BTreeSet<NaiveDate> = desk
        .union(&walked)
        .copied()
        .filter(|d| *d >= since && *d < today && SHOWN.contains(&d.weekday()))
        .collect();
    let mut km: BTreeMap<NaiveDate, f64> = desk_days.iter().map(|d| (*d, 0.0)).collect();
    for row in rows {
        let Some(date) = local_date(row.start_ms, tz) else {
            continue;
        };
        if let Some(day_km) = km.get_mut(&date) {
            *day_km += metres(row) / 1000.0;
        }
    }
    let days: Vec<WeekdayShape> = SHOWN
        .iter()
        .map(|wd| {
            let on: Vec<f64> = km
                .iter()
                .filter(|(d, _)| d.weekday() == *wd)
                .map(|(_, k)| *k)
                .collect();
            let n = on.len() as u32;
            WeekdayShape {
                weekday: wd.number_from_monday(),
                avg_km: if n == 0 {
                    0.0
                } else {
                    on.iter().sum::<f64>() / f64::from(n)
                },
                desk_days: n,
            }
        })
        .collect();
    WeekShape {
        desk_days: days.iter().map(|d| d.desk_days).sum(),
        days,
        weeks,
    }
}

/// WEEK_SHAPE from the saved desk days and walks. Only reads the database.
#[tauri::command]
pub async fn week_shape(app: AppHandle) -> Result<WeekShape, String> {
    crate::util::blocking(move || {
        let tz = chrono::Local;
        let now = now_ms();
        let today = local_date(now, &tz).unwrap_or_default();
        let since = shift_back(today, u64::from(WEEKS) * 7);
        let desk: BTreeSet<NaiveDate> = persistence::desk_days_since(&app, &day_key(since))?
            .iter()
            .filter_map(|r| parse_day(r))
            .collect();
        // A day early, so a walk saved in UTC near midnight is still read.
        let since_ms = since
            .and_hms_opt(0, 0, 0)
            .and_then(|n| tz.from_local_datetime(&n).earliest())
            .map(|d| d.timestamp_millis() - 24 * 60 * 60 * 1000)
            .unwrap_or(now - (i64::from(WEEKS) * 7 + 1) * 24 * 60 * 60 * 1000);
        let rows = persistence::session_rows_since(&app, since_ms, None)?;
        Ok(compute(&rows, &desk, today, WEEKS, &tz))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn d(s: &str) -> NaiveDate {
        parse_day(s).unwrap()
    }

    fn noon(s: &str) -> i64 {
        d(s).and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp_millis()
    }

    fn walk(day: &str, km: f64) -> SessionRow {
        SessionRow {
            start_ms: noon(day),
            end_ms: noon(day) + 1_800_000,
            distance_m: km * 1000.0,
            duration_s: 1800,
            calories: 100.0,
            pulled: false,
        }
    }

    fn set(days: &[&str]) -> BTreeSet<NaiveDate> {
        days.iter().map(|s| d(s)).collect()
    }

    fn bar(shape: &WeekShape, weekday: u32) -> (f64, u32) {
        let day = &shape.days[weekday as usize - 1];
        assert_eq!(day.weekday, weekday);
        ((day.avg_km * 100.0).round() / 100.0, day.desk_days)
    }

    // 2026-11-30 is a Monday; today is Friday 2026-12-04.
    const TODAY: &str = "2026-12-04";

    #[test]
    fn each_weekday_averages_its_desk_days() {
        // Two Mondays at the desk: 2 km and a day with no walk.
        // Two Tuesdays: 1 km and 3 km, the second in two walks.
        let desk = set(&["2026-11-23", "2026-11-30", "2026-11-24", "2026-12-01"]);
        let rows = [
            walk("2026-11-23", 2.0),
            walk("2026-11-24", 1.0),
            walk("2026-12-01", 1.0),
            walk("2026-12-01", 2.0),
        ];
        let s = compute(&rows, &desk, d(TODAY), WEEKS, &Utc);
        assert_eq!(s.days.len(), 5);
        assert_eq!(bar(&s, 1), (1.0, 2));
        assert_eq!(bar(&s, 2), (2.0, 2));
        assert_eq!(bar(&s, 3), (0.0, 0));
        assert_eq!((s.desk_days, s.weeks), (4, WEEKS));
    }

    #[test]
    fn weekends_are_left_out() {
        // Saturday and Sunday at the desk and walked: in no bar.
        let desk = set(&["2026-11-28", "2026-11-29", "2026-12-02"]);
        let rows = [
            walk("2026-11-28", 5.0),
            walk("2026-11-29", 5.0),
            walk("2026-12-02", 1.5),
        ];
        let s = compute(&rows, &desk, d(TODAY), WEEKS, &Utc);
        assert_eq!(bar(&s, 3), (1.5, 1));
        assert_eq!(s.desk_days, 1);
        assert!(s.days.iter().all(|x| x.weekday <= 5));
    }

    #[test]
    fn days_off_the_pc_are_left_out() {
        // Thursday 2026-11-26 the PC was not used and the only walk is from
        // the phone: not a desk day, so it neither adds km nor a zero day.
        let desk = set(&["2026-12-03"]);
        let phone = SessionRow {
            pulled: true,
            ..walk("2026-11-26", 4.0)
        };
        let rows = [phone, walk("2026-12-03", 2.0)];
        let s = compute(&rows, &desk, d(TODAY), WEEKS, &Utc);
        assert_eq!(bar(&s, 4), (2.0, 1));
        // The same phone walk on a desk day counts.
        let desk = set(&["2026-11-26", "2026-12-03"]);
        let s = compute(&rows, &desk, d(TODAY), WEEKS, &Utc);
        assert_eq!(bar(&s, 4), (3.0, 2));
    }

    #[test]
    fn a_walk_on_this_pc_makes_a_desk_day() {
        // Before desk days were recorded, a walk here is a desk day (DESK_SYNC's rule).
        let s = compute(
            &[walk("2026-12-01", 2.4)],
            &BTreeSet::new(),
            d(TODAY),
            WEEKS,
            &Utc,
        );
        assert_eq!(bar(&s, 2), (2.4, 1));
    }

    #[test]
    fn today_and_days_older_than_the_window_are_left_out() {
        // Friday today is still being walked; the Friday nine weeks ago is too old.
        let desk = set(&[TODAY, "2026-10-02", "2026-11-27"]);
        let rows = [
            walk(TODAY, 0.5),
            walk("2026-10-02", 9.0),
            walk("2026-11-27", 3.0),
        ];
        let s = compute(&rows, &desk, d(TODAY), WEEKS, &Utc);
        assert_eq!(bar(&s, 5), (3.0, 1));
        // The oldest day in the window: exactly eight weeks back.
        let s = compute(&[walk("2026-10-09", 2.0)], &set(&[]), d(TODAY), WEEKS, &Utc);
        assert_eq!(bar(&s, 5), (2.0, 1));
    }

    #[test]
    fn no_desk_days_is_five_empty_bars() {
        let s = compute(&[], &BTreeSet::new(), d(TODAY), WEEKS, &Utc);
        let weekdays: Vec<u32> = s.days.iter().map(|x| x.weekday).collect();
        assert_eq!(weekdays, vec![1, 2, 3, 4, 5]);
        assert!(s.days.iter().all(|x| x.desk_days == 0 && x.avg_km == 0.0));
        assert_eq!(s.desk_days, 0);
    }
}

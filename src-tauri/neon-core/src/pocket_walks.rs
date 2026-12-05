//! Where the phone keeps its walks (POCKET_DECK, #559): the phone's database
//! (neon-core's schema, the desktop's tables), so a walk on the phone is a
//! saved walk like a PC walk. It shows in the phone's History, waits in the
//! DATA_HAVEN outbox (`cloud::outbox`, the desktop's rows and backoff) to
//! reach the cloud and the PC's History, and waits for Health Connect while
//! BIO_FEED is on (`pocket_haven::queue_changes`).
//!
//! The engine (`pocket.rs`) writes through [`WalkBook`]: a row when the belt
//! starts a walk, a sample a second, the totals every few seconds, and the
//! end. A phone given no database folder (and the link tests) keeps its
//! walks in memory, numbered down from -1 as the desktop's simulated deck
//! numbers them, so they never reach the outbox.
//!
//! Offline first: nothing here waits on the network. A walk ended while
//! DATA_HAVEN's Labs switch is on joins the outbox, signed in or not; the
//! phone's sync pass sends it once it can (`pocket_haven::push_pass`).

use crate::cloud::outbox;
use crate::persistence::{self, Sample, Session};
use crate::pocket_haven::{self, Store};
use crate::util::now_ms;
use rusqlite::{params, OptionalExtension};
use std::sync::atomic::{AtomicI64, Ordering};

/// Where the phone's walks go.
pub trait WalkBook: Send {
    /// A new walk's row, starting now; its id.
    fn open(&self) -> Result<i64, String>;
    /// One sample of walk `id`, stamped now.
    fn sample(&self, id: i64, sample: &Sample) -> Result<(), String>;
    /// Walk `id`'s running totals.
    fn update(&self, id: i64, record: &Session) -> Result<(), String>;
    /// Walk `id` ended and its last totals are saved: it joins DATA_HAVEN's
    /// outbox and BIO_FEED's queue as their switches say. True when it went
    /// into the outbox.
    fn ended(&self, id: i64) -> Result<bool, String>;
}

/// Walks kept in memory only: ids from -1 down, never saved or sent.
#[derive(Debug)]
pub struct MemoryWalks(AtomicI64);

impl Default for MemoryWalks {
    fn default() -> Self {
        Self(AtomicI64::new(-1))
    }
}

impl WalkBook for MemoryWalks {
    fn open(&self) -> Result<i64, String> {
        Ok(self.0.fetch_sub(1, Ordering::Relaxed))
    }
    fn sample(&self, _: i64, _: &Sample) -> Result<(), String> {
        Ok(())
    }
    fn update(&self, _: i64, _: &Session) -> Result<(), String> {
        Ok(())
    }
    fn ended(&self, _: i64) -> Result<bool, String> {
        Ok(false)
    }
}

/// Walks in the phone's database.
pub struct StoreWalks<S: Store + Send>(pub S);

impl<S: Store + Send> WalkBook for StoreWalks<S> {
    fn open(&self) -> Result<i64, String> {
        let now = now_ms();
        self.0.db(|c| persistence::create_session(c, now))
    }

    fn sample(&self, id: i64, sample: &Sample) -> Result<(), String> {
        let now = now_ms();
        self.0
            .db(|c| persistence::insert_sample(c, id, sample, now))
    }

    fn update(&self, id: i64, record: &Session) -> Result<(), String> {
        let now = now_ms();
        self.0
            .db(|c| persistence::update_session(c, id, record, now))
    }

    fn ended(&self, id: i64) -> Result<bool, String> {
        let now = now_ms();
        self.0.db(|c| walk_ended(c, id, now))
    }
}

/// A saved walk joins the outbox while DATA_HAVEN's Labs switch is on, and
/// BIO_FEED's queue while BIO_FEED is on. True when it joined the outbox.
pub fn walk_ended(c: &rusqlite::Connection, id: i64, now_ms: i64) -> rusqlite::Result<bool> {
    if id <= 0 {
        return Ok(false);
    }
    let on = |key: &str| -> rusqlite::Result<bool> {
        Ok(c.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .as_deref()
            == Some("true"))
    };
    let queued = outbox::walk_saved(c, id, on(pocket_haven::KEY_LABS)?, now_ms)?;
    if on(pocket_haven::KEY_BIO_FEED)? {
        let cloud_id: Option<String> = c
            .query_row(
                "SELECT cloud_id FROM sessions WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if let Some(cloud_id) = cloud_id {
            pocket_haven::queue_changes(c, &[cloud_id], &[])?;
        }
    }
    Ok(queued)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Mem(Mutex<rusqlite::Connection>);

    impl Store for Mem {
        fn db<T>(
            &self,
            f: impl FnOnce(&mut rusqlite::Connection) -> rusqlite::Result<T>,
        ) -> Result<T, String> {
            f(&mut self.0.lock().unwrap()).map_err(|e| e.to_string())
        }
    }

    fn book() -> StoreWalks<Mem> {
        StoreWalks(Mem(Mutex::new(persistence::memory_db())))
    }

    fn set(book: &StoreWalks<Mem>, key: &str, value: &str) {
        book.0
            .db(|c| {
                c.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                    params![key, value],
                )
            })
            .unwrap();
    }

    fn count(book: &StoreWalks<Mem>, sql: &str) -> i64 {
        book.0.db(|c| c.query_row(sql, [], |r| r.get(0))).unwrap()
    }

    fn record(distance_m: f64) -> Session {
        Session {
            id: None,
            start_time: 0,
            end_time: 0,
            duration_seconds: 600,
            distance_meters: distance_m,
            raw_distance_meters: distance_m,
            calories: 40.0,
            steps: 1000.0,
            raw_steps: 1000.0,
            estimated_steps: 0.0,
            avg_speed: 3.0,
            raw_avg_speed: 3.0,
            avg_incline: 0.0,
            strava_id: None,
            neural_heat: 0.0,
            neural_ticks: 0,
            last_hardware_time: 600,
            hardware_time_offset: 0,
            avg_heart_rate: None,
            max_heart_rate: None,
            program_name: None,
            program_runs: Vec::new(),
            climb_m: 0.0,
            avg_cadence: None,
            backed_up: false,
            from_device: None,
        }
    }

    #[test]
    fn a_walk_is_saved_with_its_samples_and_a_cloud_id() {
        let b = book();
        let id = b.open().unwrap();
        assert!(id > 0);
        b.sample(id, &Sample::default()).unwrap();
        b.update(id, &record(500.0)).unwrap();
        assert!(
            !b.ended(id).unwrap(),
            "DATA_HAVEN off: kept on the phone only"
        );
        assert_eq!(count(&b, "SELECT COUNT(*) FROM samples"), 1);
        assert_eq!(
            count(&b, "SELECT COUNT(*) FROM sessions WHERE cloud_id IS NOT NULL AND distance_meters = 500"),
            1
        );
        assert_eq!(count(&b, "SELECT COUNT(*) FROM cloud_outbox"), 0);
    }

    #[test]
    fn with_data_haven_on_a_walk_waits_in_the_outbox_signed_in_or_not() {
        let b = book();
        set(&b, pocket_haven::KEY_LABS, "true");
        let id = b.open().unwrap();
        b.update(id, &record(800.0)).unwrap();
        assert!(b.ended(id).unwrap());
        assert_eq!(
            count(&b, "SELECT COUNT(*) FROM cloud_outbox WHERE kind = 'walk'"),
            1
        );
    }

    #[test]
    fn with_bio_feed_on_a_walk_waits_for_health_connect() {
        let b = book();
        set(&b, pocket_haven::KEY_BIO_FEED, "true");
        let id = b.open().unwrap();
        b.update(id, &record(800.0)).unwrap();
        b.ended(id).unwrap();
        let work = b.0.db(|c| pocket_haven::bio_feed_work(c, 10)).unwrap();
        assert_eq!(work.send.len(), 1);
        assert!((work.send[0].distance_m - 800.0).abs() < 1e-9);
    }

    #[test]
    fn memory_walks_count_down_and_never_queue() {
        let m = MemoryWalks::default();
        assert_eq!((m.open().unwrap(), m.open().unwrap()), (-1, -2));
        assert!(!m.ended(-1).unwrap());
    }
}

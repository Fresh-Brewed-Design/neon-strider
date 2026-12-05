//! DATA_HAVEN's pull of walks and device names (#554): what a walk from the
//! cloud does to the local database. Every function takes a connection, so
//! the tests run on an in-memory database. The desktop's `data_haven/sync.rs`
//! and the phone's `pocket_haven.rs` read the cloud and call these, so both
//! merge walks the same way.
//!
//! A walk recorded on another device lands in `sessions` and `samples` with
//! its `cloud_id` and `source_device_id` (migration 26): History lists it with
//! its device's name, DAILY_TOTAL, the weekly card, DESK_SYNC and WALL_CLOCK
//! count it (DESK_SYNC only on a day this PC was used), and the odometer, the
//! belt reminder, a resumed walk and Strava's auto-sync leave it out. Its
//! Strava activity id comes with it, so it is never uploaded twice.
//!
//! Who wins:
//! - a change of the walk still waiting in the outbox here is newer than the
//!   cloud's copy, so the cloud's copy waits (the upload brings them level);
//! - a tombstone from another device deletes the walk here, with no tombstone
//!   of its own (the cloud already has one), unless it is the walk being
//!   recorded;
//! - otherwise a newer cloud copy (`updatedAtMs`) replaces the local one.

use super::firestore::{CloudWalk, WalkSample};
use rusqlite::{params, Connection, OptionalExtension};

/// Settings key: how far the walks pull has read, for which account.
pub const KEY_WALKS_CURSOR: &str = "data_haven_pull_walks";
/// Settings key: how far the device names pull has read.
pub const KEY_DEVICES_CURSOR: &str = "data_haven_pull_devices";

/// What one walk from the cloud does here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Nothing: already level, a change here is waiting to upload, our own
    /// walk we no longer have, or a deletion of a walk never pulled.
    Skip,
    /// Read its samples, then add it (`replace: None`) or put it in place of
    /// the pulled walk with that id (it got longer or shorter).
    Fetch { replace: Option<i64> },
    /// Take its totals and Strava id.
    Update(i64),
    /// Delete the walk with that id: another device deleted it.
    Delete(i64),
}

struct Local {
    id: i64,
    pulled: bool,
    cloud_updated_ms: Option<i64>,
    duration_s: i64,
}

fn local(conn: &Connection, cloud_id: &str) -> rusqlite::Result<Option<Local>> {
    conn.query_row(
        "SELECT id, source_device_id IS NOT NULL, cloud_updated_ms, COALESCE(duration_seconds, 0)
         FROM sessions WHERE cloud_id = ?1",
        params![cloud_id],
        |r| {
            Ok(Local {
                id: r.get(0)?,
                pulled: r.get(1)?,
                cloud_updated_ms: r.get(2)?,
                duration_s: r.get(3)?,
            })
        },
    )
    .optional()
}

fn waiting_upload(conn: &Connection, cloud_id: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT COUNT(*) FROM cloud_outbox WHERE cloud_id = ?1",
        params![cloud_id],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
}

/// What to do with `w`. `my_device` is this install's id; `active` the walk
/// being recorded, never deleted under the belt.
pub fn plan_walk(
    conn: &Connection,
    w: &CloudWalk,
    my_device: &str,
    active: Option<i64>,
) -> rusqlite::Result<Plan> {
    if waiting_upload(conn, &w.cloud_id)? {
        return Ok(Plan::Skip);
    }
    let Some(l) = local(conn, &w.cloud_id)? else {
        if w.deleted || w.device_id == my_device {
            return Ok(Plan::Skip);
        }
        return Ok(Plan::Fetch { replace: None });
    };
    if l.cloud_updated_ms.is_some_and(|ms| w.updated_ms <= ms) {
        return Ok(Plan::Skip);
    }
    if w.deleted {
        return Ok(if Some(l.id) == active {
            Plan::Skip
        } else {
            Plan::Delete(l.id)
        });
    }
    if l.pulled && l.duration_s != w.totals.duration_s {
        return Ok(Plan::Fetch {
            replace: Some(l.id),
        });
    }
    Ok(Plan::Update(l.id))
}

/// Take the cloud copy's totals (a pulled walk) or only its Strava id (a
/// walk recorded here, whose totals are this device's own).
pub fn update_walk(conn: &Connection, id: i64, w: &CloudWalk) -> rusqlite::Result<()> {
    let t = &w.totals;
    conn.execute(
        "UPDATE sessions SET strava_id = COALESCE(?2, strava_id), cloud_updated_ms = ?3
         WHERE id = ?1",
        params![id, t.strava_id, w.updated_ms],
    )?;
    conn.execute(
        "UPDATE sessions SET start_time = ?2, end_time = ?3, duration_seconds = ?4,
             distance_meters = ?5, raw_distance_meters = ?6, calories = ?7, steps = ?8,
             estimated_steps = ?8, avg_speed = ?9, avg_incline = ?10, climb_m = ?11,
             avg_heart_rate = ?12, max_heart_rate = ?13, avg_cadence = ?14,
             program_runs = CASE WHEN program_name IS ?15 AND program_runs IS NOT NULL
                                 THEN program_runs ELSE ?16 END,
             program_name = ?15
         WHERE id = ?1 AND source_device_id IS NOT NULL",
        params![
            id,
            t.start_ms,
            t.end_ms,
            t.duration_s,
            t.distance_m,
            t.raw_distance_m,
            t.calories,
            t.steps,
            t.avg_speed_kmh,
            t.avg_incline_pct,
            t.climb_m,
            t.avg_hr,
            t.max_hr,
            t.avg_cadence,
            t.program_name,
            program_runs_here(conn, t.program_name.as_deref())?,
        ],
    )?;
    Ok(())
}

/// The programs a walk from another device ran, as this device numbers them
/// (#603): its ids are the other device's own, so each name is matched to the
/// program of that name here, as programs sync by name. Kept while the names
/// stay the same, so a later rename here keeps the walk's ids.
fn program_runs_here(conn: &Connection, names: Option<&str>) -> rusqlite::Result<Option<String>> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![crate::programs::KEY_PROGRAMS],
            |r| r.get(0),
        )
        .optional()?;
    let programs = crate::programs::ids_and_names(stored.as_deref());
    Ok(crate::persistence::program_runs_json(
        &crate::programs::runs_by_name(names, &programs),
    ))
}

/// Another device deleted the walk: it goes here too, samples first, with
/// no tombstone (the cloud has one).
pub fn delete_walk(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM samples WHERE session_id = ?1", params![id])?;
    tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
    tx.commit()
}

/// Add a walk from another device with its samples, or put it in place of
/// the pulled walk `replace`. Returns its id.
pub fn store_walk(
    conn: &mut Connection,
    w: &CloudWalk,
    samples: &[WalkSample],
    chunks: u32,
    replace: Option<i64>,
    now_ms: i64,
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let id = match replace {
        Some(id) => {
            tx.execute("DELETE FROM samples WHERE session_id = ?1", params![id])?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO sessions (start_time, end_time, cloud_id, source_device_id)
                 VALUES (?1, ?2, ?3, ?4)",
                params![w.totals.start_ms, w.totals.end_ms, w.cloud_id, w.device_id],
            )?;
            tx.last_insert_rowid()
        }
    };
    update_walk(&tx, id, w)?;
    tx.execute(
        "UPDATE sessions SET cloud_synced_ms = ?2, cloud_chunks = ?3, source_device_id = ?4
         WHERE id = ?1",
        params![id, now_ms, chunks, w.device_id],
    )?;
    {
        let mut insert = tx.prepare(
            "INSERT INTO samples (session_id, timestamp, speed, incline, distance, heart_rate, cadence)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?;
        for s in samples {
            insert.execute(params![
                id,
                s.at_ms,
                s.speed_kmh,
                s.incline_pct,
                s.distance_m,
                s.heart_rate,
                s.cadence
            ])?;
        }
    }
    tx.commit()?;
    Ok(id)
}

/// A device's name, for History's line under its walks.
pub fn store_device(
    conn: &Connection,
    device_id: &str,
    name: &str,
    updated_ms: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO cloud_devices (device_id, name, updated_ms) VALUES (?1, ?2, ?3)
         ON CONFLICT(device_id) DO UPDATE SET name = ?2, updated_ms = ?3
         WHERE ?3 >= cloud_devices.updated_ms",
        params![device_id, name, updated_ms],
    )?;
    Ok(())
}

/// How far a pull has read for `uid` (epoch ms of the newest `updatedAtMs`
/// taken); 0 for another account or none yet, so a new account reads all.
pub fn cursor(conn: &Connection, key: &str, uid: &str) -> rusqlite::Result<i64> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?;
    Ok(raw
        .and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok())
        .filter(|v| v["uid"] == uid)
        .and_then(|v| v["ms"].as_i64())
        .unwrap_or(0))
}

pub fn set_cursor(conn: &Connection, key: &str, uid: &str, ms: i64) -> rusqlite::Result<()> {
    let value = serde_json::json!({ "uid": uid, "ms": ms }).to_string();
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![key, value],
    )?;
    Ok(())
}

/// Walks from other devices stored here.
pub fn pulled_count(conn: &Connection) -> rusqlite::Result<u32> {
    conn.query_row(
        "SELECT COUNT(*) FROM sessions WHERE source_device_id IS NOT NULL",
        [],
        |r| r.get(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::firestore::test_support::{samples, walk};
    use crate::persistence::{memory_db, session_from_row, Session, SESSION_COLS};

    const ME: &str = "pc-1";
    const PHONE: &str = "phone-1";

    fn cloud(id: &str, device: &str, updated: i64) -> CloudWalk {
        CloudWalk {
            cloud_id: id.into(),
            updated_ms: updated,
            deleted: false,
            device_id: device.into(),
            totals: walk(),
        }
    }

    fn session(conn: &Connection, id: i64) -> Session {
        conn.query_row(
            &format!("SELECT {SESSION_COLS} FROM sessions WHERE id = ?1"),
            params![id],
            session_from_row,
        )
        .unwrap()
    }

    fn sample_count(conn: &Connection, id: i64) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM samples WHERE session_id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn a_walk_from_the_phone_is_added_with_its_samples_and_device() {
        let mut conn = memory_db();
        store_device(&conn, PHONE, "Pixel 8", 1).unwrap();
        let w = cloud("c1", PHONE, 10);
        assert_eq!(
            plan_walk(&conn, &w, ME, None).unwrap(),
            Plan::Fetch { replace: None }
        );
        let id = store_walk(&mut conn, &w, &samples(700, walk().start_ms), 2, None, 99).unwrap();
        let s = session(&conn, id);
        assert_eq!(s.from_device.as_deref(), Some("Pixel 8"));
        assert_eq!(
            s.strava_id.as_deref(),
            Some("987654321"),
            "never uploaded again"
        );
        assert!(s.backed_up, "the cloud has it");
        assert_eq!(s.duration_seconds, 1800);
        assert_eq!(sample_count(&conn, id), 700);
        // Seen again: nothing to do.
        assert_eq!(plan_walk(&conn, &w, ME, None).unwrap(), Plan::Skip);
        assert_eq!(pulled_count(&conn).unwrap(), 1);
    }

    /// #603: a walk from another device ran that device's program ids, so it
    /// takes the ids of the programs of its names here, and keeps them while
    /// its names stay the same, through a rename here.
    #[test]
    fn a_pulled_walk_gets_this_devices_program_ids_by_name() {
        use crate::programs::ProgramRan;
        let mut conn = memory_db();
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('programs', ?1)",
            params![r#"[{"id":4,"name":"Workday","steps":[]},{"id":9,"name":"Brisk","steps":[]}]"#],
        )
        .unwrap();
        let mut w = cloud("c1", PHONE, 10);
        w.totals.program_name = Some("Brisk + Gone".into());
        let id = store_walk(&mut conn, &w, &[], 0, None, 99).unwrap();
        let ran = |id: Option<u32>, name: &str| ProgramRan {
            id,
            name: name.into(),
        };
        let both = vec![ran(Some(9), "Brisk"), ran(None, "Gone")];
        assert_eq!(session(&conn, id).program_runs, both);
        // Brisk renamed here; a newer copy with the same names keeps the ids.
        conn.execute(
            "UPDATE settings SET value = ?1 WHERE key = 'programs'",
            params![r#"[{"id":9,"name":"Brisk plus","steps":[]}]"#],
        )
        .unwrap();
        w.updated_ms = 20;
        update_walk(&conn, id, &w).unwrap();
        assert_eq!(session(&conn, id).program_runs, both);
        // New names are matched again.
        w.updated_ms = 30;
        w.totals.program_name = Some("Brisk plus".into());
        update_walk(&conn, id, &w).unwrap();
        assert_eq!(
            session(&conn, id).program_runs,
            vec![ran(Some(9), "Brisk plus")]
        );
    }

    #[test]
    fn our_own_walks_and_deletions_of_unknown_walks_are_skipped() {
        let conn = memory_db();
        assert_eq!(
            plan_walk(&conn, &cloud("c1", ME, 1), ME, None).unwrap(),
            Plan::Skip
        );
        let mut gone = cloud("c2", PHONE, 1);
        gone.deleted = true;
        assert_eq!(plan_walk(&conn, &gone, ME, None).unwrap(), Plan::Skip);
    }

    #[test]
    fn a_newer_copy_updates_and_an_older_one_is_skipped() {
        let mut conn = memory_db();
        let w = cloud("c1", PHONE, 10);
        let id = store_walk(&mut conn, &w, &[], 0, None, 1).unwrap();
        let mut older = w.clone();
        older.updated_ms = 9;
        assert_eq!(plan_walk(&conn, &older, ME, None).unwrap(), Plan::Skip);
        let mut newer = w.clone();
        newer.updated_ms = 20;
        newer.totals.strava_id = Some("555".into());
        newer.totals.calories = 300.0;
        assert_eq!(
            plan_walk(&conn, &newer, ME, None).unwrap(),
            Plan::Update(id)
        );
        update_walk(&conn, id, &newer).unwrap();
        let s = session(&conn, id);
        assert_eq!(s.strava_id.as_deref(), Some("555"));
        assert_eq!(s.calories, 300.0);
        // A longer copy (a resumed walk) brings its samples again.
        let mut longer = newer.clone();
        longer.updated_ms = 30;
        longer.totals.duration_s = 2400;
        assert_eq!(
            plan_walk(&conn, &longer, ME, None).unwrap(),
            Plan::Fetch { replace: Some(id) }
        );
        store_walk(&mut conn, &longer, &samples(5, 0), 1, Some(id), 2).unwrap();
        assert_eq!(sample_count(&conn, id), 5);
        assert_eq!(session(&conn, id).duration_seconds, 2400);
    }

    #[test]
    fn a_walk_recorded_here_takes_only_the_strava_id() {
        let conn = memory_db();
        conn.execute(
            "INSERT INTO sessions (start_time, end_time, distance_meters, cloud_id, calories)
             VALUES (1, 2, 500, 'own', 10)",
            [],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        let mut w = cloud("own", ME, 10);
        w.totals.strava_id = Some("777".into());
        assert_eq!(plan_walk(&conn, &w, ME, None).unwrap(), Plan::Update(id));
        update_walk(&conn, id, &w).unwrap();
        let s = session(&conn, id);
        assert_eq!(s.strava_id.as_deref(), Some("777"));
        assert_eq!(
            (s.distance_meters, s.calories),
            (500.0, 10.0),
            "totals stay ours"
        );
        assert_eq!(s.from_device, None);
    }

    #[test]
    fn a_tombstone_from_another_device_deletes_the_walk_but_never_the_one_running() {
        let mut conn = memory_db();
        let w = cloud("c1", PHONE, 10);
        let id = store_walk(&mut conn, &w, &samples(3, 0), 1, None, 1).unwrap();
        let mut gone = w.clone();
        gone.deleted = true;
        gone.updated_ms = 11;
        assert_eq!(plan_walk(&conn, &gone, ME, Some(id)).unwrap(), Plan::Skip);
        assert_eq!(plan_walk(&conn, &gone, ME, None).unwrap(), Plan::Delete(id));
        delete_walk(&mut conn, id).unwrap();
        assert_eq!(sample_count(&conn, id), 0);
        assert_eq!(pulled_count(&conn).unwrap(), 0);
        // No tombstone of its own: the cloud has one.
        let waiting: i64 = conn
            .query_row("SELECT COUNT(*) FROM cloud_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(waiting, 0);
    }

    #[test]
    fn a_change_waiting_to_upload_wins_over_the_cloud_copy() {
        let mut conn = memory_db();
        let w = cloud("c1", PHONE, 10);
        let id = store_walk(&mut conn, &w, &[], 0, None, 1).unwrap();
        // Deleted here before the pull: its tombstone waits in the outbox.
        conn.execute(
            "INSERT INTO cloud_outbox (cloud_id, kind, queued_ms) VALUES ('c1', 'tombstone', 5)",
            [],
        )
        .unwrap();
        conn.execute("DELETE FROM sessions WHERE id = ?1", params![id])
            .unwrap();
        let mut newer = w.clone();
        newer.updated_ms = 50;
        assert_eq!(plan_walk(&conn, &newer, ME, None).unwrap(), Plan::Skip);
    }

    #[test]
    fn cursors_belong_to_one_account_and_device_names_only_move_forward() {
        let conn = memory_db();
        assert_eq!(cursor(&conn, KEY_WALKS_CURSOR, "u1").unwrap(), 0);
        set_cursor(&conn, KEY_WALKS_CURSOR, "u1", 42).unwrap();
        assert_eq!(cursor(&conn, KEY_WALKS_CURSOR, "u1").unwrap(), 42);
        assert_eq!(cursor(&conn, KEY_WALKS_CURSOR, "u2").unwrap(), 0);
        store_device(&conn, PHONE, "New", 5).unwrap();
        store_device(&conn, PHONE, "Old", 3).unwrap();
        let name: String = conn
            .query_row("SELECT name FROM cloud_devices", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "New");
    }
}

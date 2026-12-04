//! DATA_HAVEN's outbox (#552): the walks waiting to reach the cloud, kept in
//! SQLite (`cloud_outbox`, migration 25) so a closed app, a lost network or a
//! refused write never loses one.
//!
//! One row per cloud id. A row is the newest thing to send for that walk:
//! its totals only (a Strava upload changed them), the whole walk with its
//! samples, or a tombstone once the walk is deleted. A later change folds
//! into the same row (`Kind::merge`) and bumps `rev`, so an upload that was
//! under way while the walk changed leaves the row for the newer copy.
//!
//! What goes in:
//! - a walk saved while DATA_HAVEN is on and signed in (`walk_saved`);
//! - an edit or delete of a walk the cloud has or is about to get, whatever
//!   the switch (`walk_edited`, `tombstone_before_delete`), so a deletion
//!   always reaches the cloud once DATA_HAVEN is back;
//! - BACK UP HISTORY's older walks, as `history` rows (`queue_history`).
//!
//! Never a simulated walk: SIM_DECK's walks have negative ids and no row.
//!
//! Order: new walks, edits and deletes first, then history; oldest queued
//! first within each. A failed row waits `backoff_ms` before its next try.
//! Every function takes a connection, so the tests run on an in-memory
//! database.

use crate::cloud::firestore::{self, Target, Tombstone, Upload, WalkSample, WalkTotals, Write};
use crate::persistence::{self, session_from_row, SESSION_COLS};
use rusqlite::{params, Connection, OptionalExtension};

/// Settings key: this install's id in the cloud (`sourceDeviceId`), made once.
const KEY_DEVICE_ID: &str = "data_haven_device_id";
/// Settings key: the account the walks marked backed up went to.
const KEY_ACCOUNT: &str = "data_haven_backup_uid";
/// Settings key: how many walks BACK UP HISTORY queued, for its progress line.
const KEY_HISTORY_TOTAL: &str = "data_haven_history_total";

/// The first retry after a failure. A dropped connection or a token refresh
/// usually clears within seconds, so half a minute is soon without hammering.
const FIRST_RETRY_MS: i64 = 30_000;
/// The longest wait between tries. Doubling from 30 s reaches it on the 8th
/// failure; past it a walk still reaches the cloud within an hour of the
/// network or Firestore coming back, and a day offline costs 24 tries a row.
const MAX_RETRY_MS: i64 = 60 * 60 * 1000;

/// Writes a day BACK UP HISTORY may spend. Firebase's free plan allows 20,000
/// document writes a day for the whole project; a quarter leaves 15,000 for
/// new walks (a two-hour walk is 13 writes), the Android app and later sync
/// steps, so a long archive can never use up the day.
pub const HISTORY_WRITES_PER_DAY: i64 = 5_000;
/// 86,400,000 ms a day / 5,000 writes = 17,280 ms a write: after an older walk
/// of `n` writes (its session, its chunks, any deletes) the next one waits
/// `n` × 17.28 s, so any 24 hours hold at most 5,000 backfill writes plus one
/// walk's worth. An hour's walk (7 writes) waits about 2 minutes; at three
/// half-hour walks a day (4 writes each), a year of history is about 4,400
/// writes, under a day of backfill.
pub const HISTORY_MS_PER_WRITE: i64 = 86_400_000 / HISTORY_WRITES_PER_DAY;

/// How long a row waits after its `attempts`th failure in a row: 30 s, 1 min,
/// 2 min, doubling up to an hour.
pub fn backoff_ms(attempts: u32) -> i64 {
    let doublings = attempts.saturating_sub(1).min(16);
    (FIRST_RETRY_MS << doublings).min(MAX_RETRY_MS)
}

/// How long the backfill waits after an older walk of `writes` writes.
pub fn history_pause_ms(writes: u32) -> i64 {
    i64::from(writes.max(1)) * HISTORY_MS_PER_WRITE
}

/// What a row sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The session document only.
    Totals,
    /// The session and its sample chunks.
    Walk,
    /// The walk was deleted: its tombstone and its chunks deleted.
    Tombstone,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Totals => "totals",
            Kind::Walk => "walk",
            Kind::Tombstone => "tombstone",
        }
    }

    fn parse(s: &str) -> Kind {
        match s {
            "totals" => Kind::Totals,
            "tombstone" => Kind::Tombstone,
            _ => Kind::Walk,
        }
    }

    /// A change on top of one still waiting: the larger send covers both
    /// (a whole walk includes its totals; a deletion ends everything else).
    pub fn merge(self, newer: Kind) -> Kind {
        self.max(newer)
    }
}

/// One waiting row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub cloud_id: String,
    pub session_id: Option<i64>,
    pub kind: Kind,
    /// Queued by BACK UP HISTORY: paced, and after everything else.
    pub history: bool,
    pub rev: i64,
    pub attempts: u32,
    tombstone: Option<String>,
}

/// The cloud side of a saved walk.
struct CloudRow {
    cloud_id: String,
    synced: bool,
    chunks: u32,
}

fn cloud_row(conn: &Connection, session_id: i64) -> rusqlite::Result<Option<CloudRow>> {
    let row = conn
        .query_row(
            "SELECT cloud_id, cloud_synced_ms IS NOT NULL, COALESCE(cloud_chunks, 0)
             FROM sessions WHERE id = ?1",
            params![session_id],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((cloud_id, synced, chunks)) = row else {
        return Ok(None);
    };
    // Every row has one (migration 25 and its trigger); a NULL would only come
    // from a hand-edited database, so it gets one now.
    let cloud_id = match cloud_id {
        Some(id) => id,
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            conn.execute(
                "UPDATE sessions SET cloud_id = ?1 WHERE id = ?2",
                params![id, session_id],
            )?;
            id
        }
    };
    Ok(Some(CloudRow {
        cloud_id,
        synced,
        chunks: chunks.clamp(0, firestore::MAX_CHUNKS as i64) as u32,
    }))
}

fn queued(conn: &Connection, cloud_id: &str) -> rusqlite::Result<Option<(Kind, bool)>> {
    conn.query_row(
        "SELECT kind, history FROM cloud_outbox WHERE cloud_id = ?1",
        params![cloud_id],
        |r| Ok((Kind::parse(&r.get::<_, String>(0)?), r.get::<_, bool>(1)?)),
    )
    .optional()
}

/// Put `kind` in the outbox for `cloud_id`, folding it into a waiting row:
/// the row keeps its place, takes the larger kind, and stops being a history
/// row once anything else asks for it.
fn upsert(
    conn: &Connection,
    cloud_id: &str,
    session_id: Option<i64>,
    kind: Kind,
    history: bool,
    tombstone: Option<&str>,
    now_ms: i64,
) -> rusqlite::Result<()> {
    match queued(conn, cloud_id)? {
        Some((old, was_history)) => conn.execute(
            "UPDATE cloud_outbox SET kind = ?2, history = ?3, session_id = ?4,
                 tombstone = COALESCE(?5, tombstone), rev = rev + 1
             WHERE cloud_id = ?1",
            params![
                cloud_id,
                old.merge(kind).as_str(),
                was_history && history,
                session_id,
                tombstone
            ],
        )?,
        None => conn.execute(
            "INSERT INTO cloud_outbox (cloud_id, session_id, kind, history, queued_ms, tombstone)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                cloud_id,
                session_id,
                kind.as_str(),
                history,
                now_ms,
                tombstone
            ],
        )?,
    };
    Ok(())
}

/// A walk was saved at its end. Queued while DATA_HAVEN is `active` (on and
/// signed in), or when the cloud has it or is about to (a resumed walk ending
/// again). True when queued. SIM_DECK's walks (ids below 1) never are.
pub fn walk_saved(
    conn: &Connection,
    session_id: i64,
    active: bool,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    if session_id <= 0 {
        return Ok(false);
    }
    let Some(walk) = cloud_row(conn, session_id)? else {
        return Ok(false);
    };
    if !(active || walk.synced || queued(conn, &walk.cloud_id)?.is_some()) {
        return Ok(false);
    }
    upsert(
        conn,
        &walk.cloud_id,
        Some(session_id),
        Kind::Walk,
        false,
        None,
        now_ms,
    )?;
    Ok(true)
}

/// A saved walk changed (`Kind::Totals` for its Strava state). Queued only
/// when the cloud has it or is about to; any other walk goes up whole when it
/// is backed up. True when queued.
pub fn walk_edited(
    conn: &Connection,
    session_id: i64,
    kind: Kind,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    let Some(walk) = cloud_row(conn, session_id)? else {
        return Ok(false);
    };
    let waiting = queued(conn, &walk.cloud_id)?;
    if !(walk.synced || waiting.is_some()) {
        return Ok(false);
    }
    let history = waiting.is_some_and(|(_, h)| h);
    upsert(
        conn,
        &walk.cloud_id,
        Some(session_id),
        kind,
        history,
        None,
        now_ms,
    )?;
    Ok(true)
}

/// Call inside the transaction that deletes walk `session_id`, before its
/// rows go: a walk the cloud has (or is about to get) leaves a tombstone row
/// with what the tombstone needs. A walk never backed up just goes. True when
/// a tombstone is queued.
pub fn tombstone_before_delete(
    conn: &Connection,
    session_id: i64,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    let Some(walk) = cloud_row(conn, session_id)? else {
        return Ok(false);
    };
    let waiting = queued(conn, &walk.cloud_id)?;
    if !(walk.synced || waiting.is_some()) {
        return Ok(false);
    }
    let (start_ms, end_ms, duration_s, distance_m, samples) = conn.query_row(
        "SELECT start_time, end_time, COALESCE(duration_seconds, 0),
                COALESCE(distance_meters, 0),
                (SELECT COUNT(*) FROM samples WHERE session_id = ?1)
         FROM sessions WHERE id = ?1",
        params![session_id],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, f64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        },
    )?;
    // An upload under way may be writing chunks the row doesn't count yet,
    // so a queued walk's own samples count too.
    let chunks = walk
        .chunks
        .max(firestore::chunk_count(samples.max(0) as usize));
    let tombstone = Tombstone {
        start_ms,
        end_ms,
        duration_s,
        distance_m,
        chunks,
    };
    let json = serde_json::to_string(&tombstone).unwrap_or_default();
    upsert(
        conn,
        &walk.cloud_id,
        None,
        Kind::Tombstone,
        false,
        Some(&json),
        now_ms,
    )?;
    Ok(true)
}

/// BACK UP HISTORY: queue every saved walk the cloud doesn't have and the
/// outbox doesn't hold, newest first (the walks most worth having go first),
/// as paced history rows. `active_session` (the walk being recorded) waits for
/// its own save. Returns how many were queued.
pub fn queue_history(
    conn: &Connection,
    active_session: Option<i64>,
    now_ms: i64,
) -> rusqlite::Result<u32> {
    let added = conn.execute(
        "INSERT INTO cloud_outbox (cloud_id, session_id, kind, history, queued_ms)
         SELECT cloud_id, id, 'walk', 1, ?1 FROM sessions
         WHERE cloud_synced_ms IS NULL AND cloud_id IS NOT NULL AND id > 0
           AND id IS NOT ?2
           AND cloud_id NOT IN (SELECT cloud_id FROM cloud_outbox)
         ORDER BY start_time DESC, id DESC",
        params![now_ms, active_session],
    )? as u32;
    // The progress line counts from the walks still waiting when pressed.
    let waiting: u32 = conn.query_row(
        "SELECT COUNT(*) FROM cloud_outbox WHERE history = 1",
        [],
        |r| r.get(0),
    )?;
    // A press while older walks still wait adds to the count it started.
    let still_waiting = waiting.saturating_sub(added);
    let total = if still_waiting > 0 {
        history_total(conn)?
            .unwrap_or(still_waiting)
            .max(still_waiting)
            + added
    } else {
        waiting
    };
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![KEY_HISTORY_TOTAL, total.to_string()],
    )?;
    Ok(added)
}

fn history_total(conn: &Connection) -> rusqlite::Result<Option<u32>> {
    Ok(conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![KEY_HISTORY_TOTAL],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|v| v.trim().parse().ok()))
}

/// The next row to send at `now_ms`: due (past its retry time), new before
/// history, oldest queued first. History rows only while `history_open`
/// (the backfill's pace allows one).
pub fn next_due(
    conn: &Connection,
    now_ms: i64,
    history_open: bool,
) -> rusqlite::Result<Option<Row>> {
    conn.query_row(
        "SELECT cloud_id, session_id, kind, history, rev, attempts, tombstone
         FROM cloud_outbox
         WHERE next_try_ms <= ?1 AND (history = 0 OR ?2)
         ORDER BY history ASC, queued_ms ASC, rowid ASC
         LIMIT 1",
        params![now_ms, history_open],
        |r| {
            Ok(Row {
                cloud_id: r.get(0)?,
                session_id: r.get(1)?,
                kind: Kind::parse(&r.get::<_, String>(2)?),
                history: r.get(3)?,
                rev: r.get(4)?,
                attempts: r.get::<_, i64>(5)?.clamp(0, u32::MAX as i64) as u32,
                tombstone: r.get(6)?,
            })
        },
    )
    .optional()
}

/// When the soonest waiting row may go (history rows only if `history`).
pub fn next_try_ms(conn: &Connection, history: bool) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT MIN(next_try_ms) FROM cloud_outbox WHERE history = 0 OR ?1",
        params![history],
        |r| r.get(0),
    )
}

/// A row ready to send: its commits, and the chunk count the cloud will hold
/// after it (`None` for a totals-only row, which leaves the chunks alone).
pub struct Prepared {
    pub commits: Vec<Vec<Write>>,
    pub chunks_after: Option<u32>,
}

fn totals_of(s: &persistence::Session) -> WalkTotals {
    WalkTotals {
        start_ms: s.start_time,
        end_ms: s.end_time,
        duration_s: s.duration_seconds,
        distance_m: s.distance_meters,
        raw_distance_m: s.raw_distance_meters,
        calories: s.calories.into(),
        steps: s.steps,
        avg_speed_kmh: s.avg_speed.into(),
        avg_incline_pct: s.avg_incline.into(),
        climb_m: s.climb_m,
        avg_hr: s.avg_heart_rate,
        max_hr: s.max_heart_rate,
        avg_cadence: s.avg_cadence,
        program_name: s.program_name.clone(),
        strava_id: s.strava_id.clone(),
    }
}

/// Build what `row` sends, read fresh from the database (so an edit made
/// while it waited goes up). A walk that is gone without a tombstone (deleted
/// while DATA_HAVEN never had it) leaves the outbox: `None`.
pub fn prepare(
    conn: &Connection,
    row: &Row,
    target: &Target,
    device_id: &str,
    now_ms: i64,
) -> rusqlite::Result<Option<Prepared>> {
    let uid = &target.uid;
    if row.kind == Kind::Tombstone {
        let t: Tombstone = row
            .tombstone
            .as_deref()
            .and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default();
        let upload = Upload::Tombstone {
            session: firestore::tombstone_fields(uid, device_id, &t, now_ms),
            chunks: t.chunks,
        };
        return Ok(Some(Prepared {
            commits: firestore::commits(target, &row.cloud_id, upload),
            chunks_after: Some(0),
        }));
    }
    let session = match row.session_id {
        Some(id) => conn
            .query_row(
                &format!("SELECT {SESSION_COLS} FROM sessions WHERE id = ?1 AND cloud_id = ?2"),
                params![id, row.cloud_id],
                session_from_row,
            )
            .optional()?,
        None => None,
    };
    let Some(session) = session else {
        conn.execute(
            "DELETE FROM cloud_outbox WHERE cloud_id = ?1",
            params![row.cloud_id],
        )?;
        return Ok(None);
    };
    let id = session.id.unwrap_or_default();
    let fields = firestore::session_fields(uid, device_id, &totals_of(&session), now_ms);
    let cloud_chunks = cloud_row(conn, id)?.map_or(0, |c| c.chunks);
    if row.kind == Kind::Totals && cloud_chunks > 0 {
        return Ok(Some(Prepared {
            commits: firestore::commits(target, &row.cloud_id, Upload::Totals { session: fields }),
            chunks_after: None,
        }));
    }
    let samples: Vec<WalkSample> = persistence::samples_of(conn, id)?
        .into_iter()
        .map(|s| WalkSample {
            at_ms: s.timestamp.unwrap_or(session.start_time),
            speed_kmh: s.speed.into(),
            incline_pct: s.incline.into(),
            distance_m: s.distance.into(),
            heart_rate: s.heart_rate,
            cadence: s.cadence,
        })
        .collect();
    let chunks = firestore::sample_chunks(uid, session.start_time, &samples);
    let count = chunks.len() as u32;
    Ok(Some(Prepared {
        commits: firestore::commits(
            target,
            &row.cloud_id,
            Upload::Walk {
                session: fields,
                chunks,
                cloud_chunks,
            },
        ),
        chunks_after: Some(count),
    }))
}

/// `row` reached the cloud. The walk is marked backed up; the row goes unless
/// the walk changed meanwhile (its `rev` moved on), so the newer copy still
/// goes up. True when the row went.
pub fn uploaded(
    conn: &Connection,
    row: &Row,
    chunks_after: Option<u32>,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    let gone = conn.execute(
        "DELETE FROM cloud_outbox WHERE cloud_id = ?1 AND rev = ?2",
        params![row.cloud_id, row.rev],
    )? > 0;
    if row.kind != Kind::Tombstone {
        if let Some(id) = row.session_id {
            conn.execute(
                "UPDATE sessions SET cloud_synced_ms = ?1,
                     cloud_chunks = COALESCE(?2, cloud_chunks)
                 WHERE id = ?3 AND cloud_id = ?4",
                params![now_ms, chunks_after, id, row.cloud_id],
            )?;
        }
    }
    if !gone {
        // Uploaded, but changed since: the next try sends the newer copy soon.
        conn.execute(
            "UPDATE cloud_outbox SET attempts = 0, next_try_ms = 0, last_error = NULL
             WHERE cloud_id = ?1",
            params![row.cloud_id],
        )?;
    }
    Ok(gone)
}

/// `row` failed with `sentence`: it waits `backoff_ms` before its next try.
/// Returns that time.
pub fn failed(conn: &Connection, row: &Row, sentence: &str, now_ms: i64) -> rusqlite::Result<i64> {
    let attempts = row.attempts.saturating_add(1);
    let next = now_ms + backoff_ms(attempts);
    conn.execute(
        "UPDATE cloud_outbox SET attempts = ?2, next_try_ms = ?3, last_error = ?4
         WHERE cloud_id = ?1",
        params![row.cloud_id, attempts, next, sentence],
    )?;
    Ok(next)
}

/// What the dashboard shows of the backup.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Counts {
    /// New walks, edits and deletes waiting.
    pub waiting: u32,
    /// BACK UP HISTORY's walks still waiting, and how many it started with.
    pub history_waiting: u32,
    pub history_total: u32,
    /// Saved walks the cloud doesn't have and nothing has queued.
    pub not_backed_up: u32,
    /// The newest time a walk reached the cloud.
    pub last_synced_ms: Option<i64>,
}

/// The counts, leaving out `active_session` (the walk being recorded).
pub fn counts(conn: &Connection, active_session: Option<i64>) -> rusqlite::Result<Counts> {
    let (waiting, history_waiting): (u32, u32) = conn.query_row(
        "SELECT COALESCE(SUM(history = 0), 0), COALESCE(SUM(history = 1), 0) FROM cloud_outbox",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (not_backed_up, last_synced_ms): (u32, Option<i64>) = conn.query_row(
        "SELECT COALESCE(SUM(cloud_synced_ms IS NULL AND id IS NOT ?1
                    AND cloud_id NOT IN (SELECT cloud_id FROM cloud_outbox)), 0),
                MAX(cloud_synced_ms)
         FROM sessions",
        params![active_session],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let history_total = if history_waiting == 0 {
        0
    } else {
        history_total(conn)?
            .unwrap_or(history_waiting)
            .max(history_waiting)
    };
    Ok(Counts {
        waiting,
        history_waiting,
        history_total,
        not_backed_up,
        last_synced_ms,
    })
}

/// This install's id in the cloud, made the first time it is needed and kept
/// in the database (so a restored backup keeps it, and Firestore's rule that
/// a walk's device never changes holds).
pub fn device_id(conn: &Connection) -> rusqlite::Result<String> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![KEY_DEVICE_ID],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = stored
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        return Ok(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![KEY_DEVICE_ID, id],
    )?;
    Ok(id)
}

/// Before sending as `uid`: when the walks marked backed up went to another
/// account, that account's marks and tombstones mean nothing here, so they
/// go and every walk counts as not backed up (a waiting totals row becomes a
/// whole walk). True when that happened.
pub fn switch_account(conn: &Connection, uid: &str) -> rusqlite::Result<bool> {
    let before: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![KEY_ACCOUNT],
            |r| r.get(0),
        )
        .optional()?;
    if before.as_deref() == Some(uid) {
        return Ok(false);
    }
    let reset = before.is_some();
    if reset {
        conn.execute_batch(
            "UPDATE sessions SET cloud_synced_ms = NULL, cloud_chunks = 0
                 WHERE cloud_synced_ms IS NOT NULL OR cloud_chunks != 0;
             DELETE FROM cloud_outbox WHERE kind = 'tombstone';
             UPDATE cloud_outbox SET kind = 'walk' WHERE kind = 'totals';",
        )?;
    }
    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
        params![KEY_ACCOUNT, uid],
    )?;
    Ok(reset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::firestore::tests::FakeFirestore;
    use crate::persistence::memory_db;

    const NOW: i64 = 1_800_000_000_000;

    fn target() -> Target {
        Target {
            project_id: "demo-p".into(),
            database_id: "(default)".into(),
            uid: "uid1".into(),
        }
    }

    /// A walk with `samples` one-a-second samples; returns its id.
    fn walk(conn: &Connection, start: i64, samples: usize) -> i64 {
        conn.execute(
            "INSERT INTO sessions (start_time, end_time, duration_seconds, distance_meters, calories, avg_speed)
             VALUES (?1, ?2, ?3, ?4, 10, 3.5)",
            params![start, start + samples as i64 * 1000, samples as i64, samples as f64],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        for i in 0..samples as i64 {
            conn.execute(
                "INSERT INTO samples (session_id, timestamp, speed, incline, distance) VALUES (?1, ?2, 3.5, 1, ?3)",
                params![id, start + i * 1000, i as f64],
            )
            .unwrap();
        }
        id
    }

    fn rows(conn: &Connection) -> Vec<(i64, String, bool)> {
        conn.prepare(
            "SELECT COALESCE(session_id, -1), kind, history FROM cloud_outbox ORDER BY rowid",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
    }

    /// Send every due row through `fake` the way the worker does; returns the
    /// writes of each upload in order.
    fn drain(conn: &Connection, fake: &FakeFirestore, now: i64, history_open: bool) -> Vec<u32> {
        let mut sent = vec![];
        while let Some(row) = next_due(conn, now, history_open).unwrap() {
            let Some(p) = prepare(conn, &row, &target(), "dev-1", now).unwrap() else {
                continue;
            };
            match futures::executor::block_on(firestore::send(fake, &target(), "tok", &p.commits)) {
                Ok(n) => {
                    uploaded(conn, &row, p.chunks_after, now).unwrap();
                    sent.push(n);
                }
                Err(e) => {
                    failed(conn, &row, &e.sentence(), now).unwrap();
                }
            }
        }
        sent
    }

    #[test]
    fn every_walk_gets_a_uuid_and_old_walks_got_one_in_the_migration() {
        let conn = memory_db();
        let a = walk(&conn, 1000, 0);
        let b = walk(&conn, 2000, 0);
        let ids: Vec<String> = conn
            .prepare("SELECT cloud_id FROM sessions WHERE id IN (?1, ?2)")
            .unwrap()
            .query_map(params![a, b], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        for id in &ids {
            let parsed = uuid::Uuid::parse_str(id).expect("a UUID");
            assert_eq!(parsed.get_version_num(), 4);
        }
    }

    #[test]
    fn migration_25_backfills_cloud_ids_for_walks_saved_before() {
        let mut conn = Connection::open_in_memory().unwrap();
        // Up to migration 24, a walk, then the rest.
        crate::persistence::tests_migrate_to(&mut conn, 24);
        conn.execute_batch(
            "INSERT INTO sessions (id, start_time, end_time) VALUES (1, 0, 0), (2, 5, 5);",
        )
        .unwrap();
        crate::persistence::tests_migrate_to(&mut conn, 25);
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(DISTINCT cloud_id) FROM sessions WHERE length(cloud_id) = 36",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
        let synced: Option<i64> = conn
            .query_row("SELECT MAX(cloud_synced_ms) FROM sessions", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(synced, None, "nothing is backed up yet");
    }

    #[test]
    fn a_walk_saved_while_signed_in_is_queued_and_a_simulated_one_never() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 5);
        assert!(
            !walk_saved(&conn, id, false, NOW).unwrap(),
            "off: not queued"
        );
        assert!(rows(&conn).is_empty());
        assert!(walk_saved(&conn, id, true, NOW).unwrap());
        assert_eq!(rows(&conn), vec![(id, "walk".into(), false)]);
        // SIM_DECK's walks are numbered down from -1 and never written.
        assert!(!walk_saved(&conn, -1, true, NOW).unwrap());
        assert!(!walk_saved(&conn, 0, true, NOW).unwrap());
        assert_eq!(rows(&conn).len(), 1);
    }

    #[test]
    fn a_walk_uploads_its_session_then_its_chunks_and_is_marked_backed_up() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 650);
        walk_saved(&conn, id, true, NOW).unwrap();
        let fake = FakeFirestore::default();
        assert_eq!(drain(&conn, &fake, NOW, false), vec![3]);
        let bodies = fake.bodies();
        assert_eq!(bodies.len(), 2, "the session, then both chunks");
        assert_eq!(bodies[0]["writes"].as_array().unwrap().len(), 1);
        assert_eq!(bodies[1]["writes"].as_array().unwrap().len(), 2);
        assert!(rows(&conn).is_empty());
        let s = conn
            .query_row(
                &format!("SELECT {SESSION_COLS} FROM sessions WHERE id = ?1"),
                params![id],
                session_from_row,
            )
            .unwrap();
        assert!(s.backed_up);
        let c = counts(&conn, None).unwrap();
        assert_eq!(c.last_synced_ms, Some(NOW));
        assert_eq!((c.waiting, c.not_backed_up), (0, 0));
    }

    #[test]
    fn the_outbox_sends_new_walks_first_then_history_oldest_queued_first() {
        let conn = memory_db();
        let old1 = walk(&conn, 1000, 1);
        let old2 = walk(&conn, 2000, 1);
        let new1 = walk(&conn, 3000, 1);
        let new2 = walk(&conn, 4000, 1);
        assert_eq!(queue_history(&conn, None, NOW).unwrap(), 4);
        walk_saved(&conn, new2, true, NOW + 1).unwrap();
        walk_saved(&conn, new1, true, NOW + 2).unwrap();
        let order: Vec<i64> = std::iter::from_fn(|| {
            let row = next_due(&conn, NOW + 10, true).unwrap()?;
            conn.execute(
                "DELETE FROM cloud_outbox WHERE cloud_id = ?1",
                params![row.cloud_id],
            )
            .unwrap();
            row.session_id
        })
        .collect();
        // new2 and new1 were history rows: saving them made them new ones,
        // in their queued place; history goes newest walk first.
        assert_eq!(order, vec![new2, new1, old2, old1]);
    }

    #[test]
    fn history_rows_wait_while_the_pace_is_closed() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 1);
        queue_history(&conn, None, NOW).unwrap();
        assert_eq!(next_due(&conn, NOW, false).unwrap(), None);
        assert_eq!(
            next_due(&conn, NOW, true)
                .unwrap()
                .and_then(|r| r.session_id),
            Some(id)
        );
    }

    #[test]
    fn the_walk_being_recorded_is_left_out_of_history() {
        let conn = memory_db();
        let done = walk(&conn, 1000, 1);
        let live = walk(&conn, 2000, 1);
        assert_eq!(queue_history(&conn, Some(live), NOW).unwrap(), 1);
        assert_eq!(rows(&conn), vec![(done, "walk".into(), true)]);
        assert_eq!(counts(&conn, Some(live)).unwrap().not_backed_up, 0);
    }

    #[test]
    fn a_failure_backs_off_and_a_retry_goes_through() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 3);
        walk_saved(&conn, id, true, NOW).unwrap();
        let fake = FakeFirestore::answering(vec![Err(())]);
        assert!(drain(&conn, &fake, NOW, false).is_empty());
        let row = conn
            .query_row(
                "SELECT attempts, next_try_ms, last_error FROM cloud_outbox",
                [],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(row.0, 1);
        assert_eq!(row.1, NOW + 30_000);
        assert_eq!(
            row.2,
            "Could not reach Firestore. Check your internet connection."
        );
        assert_eq!(next_due(&conn, NOW + 29_999, false).unwrap(), None, "waits");
        assert_eq!(next_try_ms(&conn, false).unwrap(), Some(NOW + 30_000));
        assert_eq!(drain(&conn, &fake, NOW + 30_000, false), vec![2]);
        assert!(rows(&conn).is_empty());
    }

    #[test]
    fn backoff_doubles_from_30_seconds_to_an_hour() {
        let got: Vec<i64> = (1..=9).map(backoff_ms).collect();
        assert_eq!(
            got,
            vec![
                30_000, 60_000, 120_000, 240_000, 480_000, 960_000, 1_920_000, 3_600_000, 3_600_000
            ]
        );
        assert_eq!(backoff_ms(0), 30_000);
        assert_eq!(backoff_ms(u32::MAX), 3_600_000);
    }

    #[test]
    fn the_backfill_stays_inside_a_quarter_of_the_free_plan() {
        assert_eq!(HISTORY_MS_PER_WRITE, 17_280);
        assert_eq!(
            history_pause_ms(7),
            120_960,
            "an hour's walk: about 2 minutes"
        );
        // Walks of 1 to 20 writes back to back: a day holds 5,000 writes.
        let (mut t, mut writes, mut n) = (0i64, 0i64, 0u32);
        while t < 86_400_000 {
            let w = 1 + n % 20;
            writes += i64::from(w);
            t += history_pause_ms(w);
            n += 1;
        }
        assert!(writes <= HISTORY_WRITES_PER_DAY + 20, "{writes} writes");
        assert!(writes * 4 <= 20_000 + 80);
    }

    #[test]
    fn an_edit_of_a_backed_up_walk_sends_its_totals_and_an_unsynced_one_waits() {
        let conn = memory_db();
        let backed = walk(&conn, 1000, 3);
        let local = walk(&conn, 2000, 3);
        walk_saved(&conn, backed, true, NOW).unwrap();
        drain(&conn, &FakeFirestore::default(), NOW, false);
        assert!(walk_edited(&conn, backed, Kind::Totals, NOW).unwrap());
        assert!(!walk_edited(&conn, local, Kind::Totals, NOW).unwrap());
        let fake = FakeFirestore::default();
        assert_eq!(drain(&conn, &fake, NOW, false), vec![1], "only the session");
    }

    #[test]
    fn a_totals_edit_folds_into_a_waiting_walk() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 3);
        walk_saved(&conn, id, true, NOW).unwrap();
        walk_edited(&conn, id, Kind::Totals, NOW).unwrap();
        assert_eq!(rows(&conn), vec![(id, "walk".into(), false)]);
        assert_eq!(Kind::Totals.merge(Kind::Walk), Kind::Walk);
        assert_eq!(Kind::Walk.merge(Kind::Tombstone), Kind::Tombstone);
    }

    #[test]
    fn a_change_during_an_upload_keeps_the_row_for_the_newer_copy() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 3);
        walk_saved(&conn, id, true, NOW).unwrap();
        let row = next_due(&conn, NOW, false).unwrap().unwrap();
        walk_edited(&conn, id, Kind::Totals, NOW).unwrap();
        assert!(!uploaded(&conn, &row, Some(1), NOW).unwrap());
        assert_eq!(rows(&conn).len(), 1);
        assert!(counts(&conn, None).unwrap().last_synced_ms.is_some());
    }

    #[test]
    fn deleting_a_backed_up_walk_sends_a_tombstone_and_deletes_its_chunks() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 1300);
        walk_saved(&conn, id, true, NOW).unwrap();
        drain(&conn, &FakeFirestore::default(), NOW, false);
        assert!(tombstone_before_delete(&conn, id, NOW).unwrap());
        conn.execute("DELETE FROM samples WHERE session_id = ?1", params![id])
            .unwrap();
        conn.execute("DELETE FROM sessions WHERE id = ?1", params![id])
            .unwrap();
        let fake = FakeFirestore::default();
        assert_eq!(drain(&conn, &fake, NOW + 1, false), vec![4]);
        let body = &fake.bodies()[0];
        let writes = body["writes"].as_array().unwrap();
        let fields = &writes[0]["update"]["fields"];
        assert_eq!(fields["deleted"]["booleanValue"], true);
        assert_eq!(fields["startTimeMs"]["integerValue"], "1000");
        assert_eq!(fields["sourceDeviceId"]["stringValue"], "dev-1");
        assert!(writes[3]["delete"]
            .as_str()
            .unwrap()
            .ends_with("/sampleChunks/2"));
        assert!(rows(&conn).is_empty());
    }

    #[test]
    fn deleting_a_walk_never_backed_up_leaves_nothing_to_send() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 3);
        assert!(!tombstone_before_delete(&conn, id, NOW).unwrap());
        assert!(rows(&conn).is_empty());
    }

    #[test]
    fn deleting_a_queued_walk_turns_its_row_into_a_tombstone() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 3);
        walk_saved(&conn, id, true, NOW).unwrap();
        assert!(tombstone_before_delete(&conn, id, NOW).unwrap());
        assert_eq!(rows(&conn), vec![(-1, "tombstone".into(), false)]);
    }

    #[test]
    fn a_shorter_walk_deletes_the_chunks_it_no_longer_has() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 1300);
        walk_saved(&conn, id, true, NOW).unwrap();
        drain(&conn, &FakeFirestore::default(), NOW, false);
        conn.execute(
            "DELETE FROM samples WHERE session_id = ?1 AND timestamp >= ?2",
            params![id, 1000 + 500 * 1000],
        )
        .unwrap();
        walk_saved(&conn, id, false, NOW + 1).unwrap();
        let fake = FakeFirestore::default();
        drain(&conn, &fake, NOW + 1, false);
        let last = fake.bodies().pop().unwrap();
        let deletes: Vec<&str> = last["writes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|w| w["delete"].as_str())
            .collect();
        assert_eq!(deletes.len(), 2, "chunks 1 and 2 go");
        let chunks: i64 = conn
            .query_row(
                "SELECT cloud_chunks FROM sessions WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(chunks, 1);
    }

    #[test]
    fn a_refused_walk_waits_while_the_others_go_on() {
        let conn = memory_db();
        let a = walk(&conn, 1000, 1);
        let b = walk(&conn, 2000, 1);
        walk_saved(&conn, a, true, NOW).unwrap();
        walk_saved(&conn, b, true, NOW + 1).unwrap();
        let fake = FakeFirestore::answering(vec![Ok((
            403,
            r#"{"error":{"status":"PERMISSION_DENIED"}}"#.into(),
        ))]);
        assert_eq!(drain(&conn, &fake, NOW + 2, false).len(), 1, "b went");
        assert_eq!(rows(&conn), vec![(a, "walk".into(), false)]);
    }

    #[test]
    fn history_progress_counts_from_the_press() {
        let conn = memory_db();
        for i in 0..4 {
            walk(&conn, 1000 + i, 1);
        }
        let c = counts(&conn, None).unwrap();
        assert_eq!((c.not_backed_up, c.history_total), (4, 0));
        queue_history(&conn, None, NOW).unwrap();
        let row = next_due(&conn, NOW, true).unwrap().unwrap();
        let p = prepare(&conn, &row, &target(), "d", NOW).unwrap().unwrap();
        uploaded(&conn, &row, p.chunks_after, NOW).unwrap();
        let c = counts(&conn, None).unwrap();
        assert_eq!((c.history_waiting, c.history_total), (3, 4));
        assert_eq!(c.not_backed_up, 0);
        // A second press while it runs keeps counting from the first.
        walk(&conn, 9000, 1);
        queue_history(&conn, None, NOW).unwrap();
        let c = counts(&conn, None).unwrap();
        assert_eq!((c.history_waiting, c.history_total), (4, 5));
    }

    #[test]
    fn another_account_starts_the_marks_over() {
        let conn = memory_db();
        let id = walk(&conn, 1000, 1);
        assert!(!switch_account(&conn, "uid1").unwrap(), "the first account");
        walk_saved(&conn, id, true, NOW).unwrap();
        drain(&conn, &FakeFirestore::default(), NOW, false);
        assert!(!switch_account(&conn, "uid1").unwrap());
        assert!(switch_account(&conn, "uid2").unwrap());
        assert_eq!(counts(&conn, None).unwrap().not_backed_up, 1);
    }

    #[test]
    fn the_device_id_is_made_once() {
        let conn = memory_db();
        let a = device_id(&conn).unwrap();
        assert_eq!(a.len(), 36);
        assert_eq!(device_id(&conn).unwrap(), a);
    }
}

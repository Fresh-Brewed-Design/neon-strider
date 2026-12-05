//! Two-way sync of small items (#553): programs, treadmill profiles and the
//! personal settings. What to push, pull or delete from what this device
//! holds, what it last synced, and what the cloud changed ([`plan`], pure),
//! and the record of the last sync in `cloud_items` (migration 26). The
//! desktop's `data_haven/items.rs` and the phone's `pocket_haven.rs` read the
//! items and carry the steps out, so both devices decide the same way.
//!
//! **Last writer wins per item.** Each item's cloud copy carries
//! `updatedAtMs`; a change made here is dated when the sync first saw it
//! (`dirty_ms`, a few seconds after the change, since a synced setting wakes
//! the sync). When both changed since the last sync, the later one stays and
//! the other is dropped; a deletion is a change like any other (a tombstone,
//! `deleted: true`). On first contact (an item this device never synced) the
//! cloud's copy wins: it was there first, so a new device takes the
//! settings, programs and calibration the others already share.

use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

/// A short fingerprint of an item's content, to tell whether it changed
/// since the last sync. 16 hex digits of SHA-256 leave no real chance of two
/// contents sharing one.
pub fn hash(content: &serde_json::Value) -> String {
    let digest = Sha256::digest(content.to_string().as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// An item this device holds now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    /// Its key here: a program's id, a treadmill's id, `profile`.
    pub key: String,
    pub hash: String,
    /// What first contact matches on (a program's name, lower case); none
    /// for items whose cloud id is their key.
    pub match_name: Option<String>,
}

/// What the last sync of one cloud item left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Synced {
    pub cloud_id: String,
    /// The local item it is; none once deleted.
    pub key: Option<String>,
    /// The content's hash at that sync; empty once deleted.
    pub hash: String,
    /// The cloud copy's `updatedAtMs` at that sync.
    pub synced_ms: i64,
    /// When a change made here since was first seen.
    pub dirty_ms: Option<i64>,
}

/// A cloud item changed since the last pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub cloud_id: String,
    pub updated_ms: i64,
    pub deleted: bool,
    /// What first contact matches on, as `Local::match_name`.
    pub match_name: Option<String>,
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Send the local item `key`; `cloud_id` none means a new cloud item.
    Push {
        key: String,
        cloud_id: Option<String>,
    },
    /// The local item went: send a tombstone.
    PushTombstone { cloud_id: String },
    /// Take the cloud copy into the local item `key` (none: a new one).
    /// `lost` is set when a change made here was dropped for it.
    Pull {
        cloud_id: String,
        key: Option<String>,
        lost: bool,
    },
    /// The cloud copy is a tombstone: delete the local item `key`.
    DeleteLocal {
        cloud_id: String,
        key: String,
        lost: bool,
    },
    /// The cloud copy is a tombstone of an item gone here too: just note it.
    Forget { cloud_id: String },
}

/// Mark synced items changed here since their sync, at `now_ms`: the
/// `(cloud_id, dirty_ms)` pairs to save. Called before `plan`, so a change
/// is dated when first seen and keeps that date until it is sent.
pub fn newly_dirty(local: &[Local], synced: &[Synced], now_ms: i64) -> Vec<(String, i64)> {
    synced
        .iter()
        .filter(|s| s.dirty_ms.is_none() && changed_here(local, s))
        .map(|s| (s.cloud_id.clone(), now_ms))
        .collect()
}

fn local_for<'a>(local: &'a [Local], s: &Synced) -> Option<&'a Local> {
    s.key
        .as_deref()
        .and_then(|k| local.iter().find(|l| l.key == k))
}

/// The local side differs from what was synced (changed, deleted or
/// brought back).
fn changed_here(local: &[Local], s: &Synced) -> bool {
    match local_for(local, s) {
        Some(l) => l.hash != s.hash,
        None => !s.hash.is_empty(),
    }
}

/// What to do, from the items here, the last sync's record and the cloud's
/// changes since. `now_ms` dates a change here not yet marked dirty.
pub fn plan(local: &[Local], synced: &[Synced], remote: &[Remote], now_ms: i64) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut handled: Vec<String> = Vec::new(); // local keys taken care of
    let mut handled_cloud: Vec<String> = Vec::new();
    for r in remote {
        let record = synced.iter().find(|s| s.cloud_id == r.cloud_id);
        if record.is_some_and(|s| r.updated_ms <= s.synced_ms) {
            continue; // already level, or this device's own write coming back
        }
        handled_cloud.push(r.cloud_id.clone());
        let (target, changed, changed_ms) = match record {
            Some(s) => (
                local_for(local, s).map(|l| l.key.clone()),
                changed_here(local, s),
                s.dirty_ms.unwrap_or(now_ms),
            ),
            None => {
                // First contact: the same item already here, by key or name.
                let mapped = |k: &str| {
                    synced
                        .iter()
                        .any(|s| s.key.as_deref() == Some(k) && s.cloud_id != r.cloud_id)
                };
                let found = local
                    .iter()
                    .filter(|l| !mapped(&l.key) && !handled.contains(&l.key))
                    .find(|l| match (&l.match_name, &r.match_name) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => l.key == r.cloud_id,
                        _ => false,
                    });
                (found.map(|l| l.key.clone()), false, i64::MIN)
            }
        };
        if let Some(k) = &target {
            handled.push(k.clone());
        }
        if changed && changed_ms > r.updated_ms {
            // The change made here is the newer one.
            steps.push(match &target {
                Some(k) => Step::Push {
                    key: k.clone(),
                    cloud_id: Some(r.cloud_id.clone()),
                },
                None => Step::PushTombstone {
                    cloud_id: r.cloud_id.clone(),
                },
            });
            continue;
        }
        steps.push(match (r.deleted, target) {
            (true, Some(key)) => Step::DeleteLocal {
                cloud_id: r.cloud_id.clone(),
                key,
                lost: changed,
            },
            (true, None) => Step::Forget {
                cloud_id: r.cloud_id.clone(),
            },
            (false, key) => Step::Pull {
                cloud_id: r.cloud_id.clone(),
                key,
                lost: changed,
            },
        });
    }
    // Changes here with nothing newer in the cloud.
    for s in synced {
        if handled_cloud.contains(&s.cloud_id) {
            continue;
        }
        if let Some(k) = &s.key {
            handled.push(k.clone());
        }
        match local_for(local, s) {
            Some(l) if l.hash != s.hash => steps.push(Step::Push {
                key: l.key.clone(),
                cloud_id: Some(s.cloud_id.clone()),
            }),
            Some(_) => {}
            None if !s.hash.is_empty() => steps.push(Step::PushTombstone {
                cloud_id: s.cloud_id.clone(),
            }),
            None => {}
        }
    }
    // Items the cloud has never had.
    for l in local {
        if !handled.contains(&l.key) && !synced.iter().any(|s| s.key.as_deref() == Some(&l.key)) {
            steps.push(Step::Push {
                key: l.key.clone(),
                cloud_id: None,
            });
        }
    }
    steps
}

// ---- The record of the last sync (`cloud_items`, migration 26) ----

/// What the last sync left for each cloud item of `kind`.
pub fn synced_rows(conn: &Connection, kind: &str) -> rusqlite::Result<Vec<Synced>> {
    let mut stmt = conn.prepare(
        "SELECT cloud_id, local_key, hash, synced_ms, dirty_ms FROM cloud_items WHERE kind = ?1",
    )?;
    let rows = stmt.query_map(params![kind], |r| {
        Ok(Synced {
            cloud_id: r.get(0)?,
            key: r.get(1)?,
            hash: r.get(2)?,
            synced_ms: r.get(3)?,
            dirty_ms: r.get(4)?,
        })
    })?;
    rows.collect()
}

/// Keep what a sync of one cloud item left.
pub fn save_synced(conn: &Connection, kind: &str, s: &Synced) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO cloud_items (kind, cloud_id, local_key, hash, synced_ms, dirty_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![kind, s.cloud_id, s.key, s.hash, s.synced_ms, s.dirty_ms],
    )?;
    Ok(())
}

/// Date the changes [`newly_dirty`] found.
pub fn mark_dirty(conn: &Connection, kind: &str, marks: &[(String, i64)]) -> rusqlite::Result<()> {
    for (cloud_id, ms) in marks {
        conn.execute(
            "UPDATE cloud_items SET dirty_ms = ?3 WHERE kind = ?1 AND cloud_id = ?2",
            params![kind, cloud_id, ms],
        )?;
    }
    Ok(())
}

/// Another account's records mean nothing here: a new account starts over.
pub fn switch_account(conn: &Connection, uid: &str) -> rusqlite::Result<()> {
    const KEY_ACCOUNT: &str = "data_haven_items_uid";
    let before: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![KEY_ACCOUNT],
            |r| r.get(0),
        )
        .optional()?;
    if before.as_deref() != Some(uid) {
        conn.execute("DELETE FROM cloud_items", [])?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![KEY_ACCOUNT, uid],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn local(key: &str, hash: &str) -> Local {
        Local {
            key: key.into(),
            hash: hash.into(),
            match_name: None,
        }
    }

    fn synced(cloud: &str, key: Option<&str>, hash: &str, ms: i64, dirty: Option<i64>) -> Synced {
        Synced {
            cloud_id: cloud.into(),
            key: key.map(Into::into),
            hash: hash.into(),
            synced_ms: ms,
            dirty_ms: dirty,
        }
    }

    fn remote(cloud: &str, ms: i64, deleted: bool) -> Remote {
        Remote {
            cloud_id: cloud.into(),
            updated_ms: ms,
            deleted,
            match_name: None,
        }
    }

    #[test]
    fn the_hash_follows_the_content() {
        assert_eq!(hash(&json!({"a": 1})), hash(&json!({"a": 1})));
        assert_ne!(hash(&json!({"a": 1})), hash(&json!({"a": 2})));
        assert_eq!(hash(&json!(null)).len(), 16);
    }

    #[test]
    fn a_new_item_here_goes_up_and_an_unchanged_one_stays() {
        let l = [local("1", "h1"), local("2", "h2")];
        let s = [synced("c2", Some("2"), "h2", 5, None)];
        assert_eq!(
            plan(&l, &s, &[], 10),
            vec![Step::Push {
                key: "1".into(),
                cloud_id: None
            }]
        );
    }

    #[test]
    fn a_change_here_goes_up_and_a_deletion_leaves_a_tombstone() {
        let l = [local("1", "new")];
        let s = [
            synced("c1", Some("1"), "old", 5, Some(8)),
            synced("c2", Some("2"), "h2", 5, None),
        ];
        assert_eq!(
            plan(&l, &s, &[], 10),
            vec![
                Step::Push {
                    key: "1".into(),
                    cloud_id: Some("c1".into())
                },
                Step::PushTombstone {
                    cloud_id: "c2".into()
                }
            ]
        );
        // Nothing to send twice once a tombstone went up.
        let s = [synced("c2", None, "", 9, None)];
        assert_eq!(plan(&[], &s, &[], 10), vec![]);
    }

    #[test]
    fn the_cloud_copy_comes_down_when_nothing_changed_here() {
        let l = [local("1", "h1")];
        let s = [synced("c1", Some("1"), "h1", 5, None)];
        assert_eq!(
            plan(&l, &s, &[remote("c1", 7, false)], 10),
            vec![Step::Pull {
                cloud_id: "c1".into(),
                key: Some("1".into()),
                lost: false
            }]
        );
        assert_eq!(
            plan(&l, &s, &[remote("c1", 7, true)], 10),
            vec![Step::DeleteLocal {
                cloud_id: "c1".into(),
                key: "1".into(),
                lost: false
            }]
        );
        // This device's own write coming back changes nothing.
        assert_eq!(plan(&l, &s, &[remote("c1", 5, false)], 10), vec![]);
        // A new item from another device.
        assert_eq!(
            plan(&l, &s, &[remote("c9", 7, false)], 10),
            vec![Step::Pull {
                cloud_id: "c9".into(),
                key: None,
                lost: false
            }]
        );
    }

    #[test]
    fn the_newer_change_wins_a_conflict() {
        let l = [local("1", "mine")];
        // Changed here at 8; the cloud copy is from 9: the cloud wins.
        let s = [synced("c1", Some("1"), "old", 5, Some(8))];
        assert_eq!(
            plan(&l, &s, &[remote("c1", 9, false)], 20),
            vec![Step::Pull {
                cloud_id: "c1".into(),
                key: Some("1".into()),
                lost: true
            }]
        );
        // Changed here at 12, after the cloud's 9: this one goes up.
        let s = [synced("c1", Some("1"), "old", 5, Some(12))];
        assert_eq!(
            plan(&l, &s, &[remote("c1", 9, true)], 20),
            vec![Step::Push {
                key: "1".into(),
                cloud_id: Some("c1".into())
            }]
        );
        // Deleted here at 12, edited elsewhere at 9: the tombstone wins.
        let s = [synced("c1", Some("1"), "old", 5, Some(12))];
        assert_eq!(
            plan(&[], &s, &[remote("c1", 9, false)], 20),
            vec![Step::PushTombstone {
                cloud_id: "c1".into()
            }]
        );
        // A change not dated yet counts as now.
        let s = [synced("c1", Some("1"), "old", 5, None)];
        assert_eq!(
            plan(&l, &s, &[remote("c1", 9, false)], 20)[0],
            Step::Push {
                key: "1".into(),
                cloud_id: Some("c1".into())
            }
        );
    }

    #[test]
    fn first_contact_takes_the_cloud_copy_of_an_item_already_here() {
        let mut workday = local("7", "seeded");
        workday.match_name = Some("workday".into());
        let mut r = remote("cW", 3, false);
        r.match_name = Some("workday".into());
        assert_eq!(
            plan(std::slice::from_ref(&workday), &[], &[r], 10),
            vec![Step::Pull {
                cloud_id: "cW".into(),
                key: Some("7".into()),
                lost: false
            }]
        );
        // Keyed items match on their cloud id (a treadmill's id).
        let t = local("a1b2", "h");
        assert_eq!(
            plan(&[t], &[], &[remote("a1b2", 3, false)], 10),
            vec![Step::Pull {
                cloud_id: "a1b2".into(),
                key: Some("a1b2".into()),
                lost: false
            }]
        );
    }

    #[test]
    fn changes_are_dated_when_first_seen() {
        let l = [local("1", "new"), local("2", "same")];
        let s = [
            synced("c1", Some("1"), "old", 5, None),
            synced("c2", Some("2"), "same", 5, None),
            synced("c3", Some("3"), "gone", 5, Some(7)),
        ];
        assert_eq!(newly_dirty(&l, &s, 42), vec![("c1".to_string(), 42)]);
    }
}

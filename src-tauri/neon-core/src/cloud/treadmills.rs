//! A treadmill's profile in the cloud (#553): `users/{uid}/treadmills/{id}`,
//! keyed by the treadmill's id as DECK_PROFILE normalizes it
//! (`deck_profile::device_key`), with its belt loop, GROUND_TRUTH's points
//! and the set START FRESH put aside, DECK_PROFILE and STRIDE_FIT.
//!
//! The desktop syncs these both ways (`data_haven/items.rs` there); the
//! phone takes them (#559), so its engine walks with the calibration and
//! DECK_PROFILE the PC learned. Both write a cloud copy into the settings
//! table with [`apply_treadmill`], so the same keys hold it on either.

use crate::cloud::firestore::Doc;
use rusqlite::{params, Connection};
use serde_json::Value;

/// Settings key: the newest `updatedAtMs` of the treadmills read so far.
pub const KEY_TREADMILLS_CURSOR: &str = "data_haven_pull_treadmills";

/// Per-treadmill keys that sync (`<prefix><treadmill id>`), and their
/// fields in `users/{uid}/treadmills/{id}`: the belt loop, GROUND_TRUTH's
/// points and the set START FRESH put aside, DECK_PROFILE and STRIDE_FIT.
pub const TREADMILL_SYNCED: &[(&str, &str)] = &[
    ("beltLoop:", "beltLoopCm"),
    ("calibrationPoints:", "calibrationPoints"),
    ("calibrationPointsAside:", "calibrationPointsAside"),
    ("deckProfile:", "deckProfile"),
    ("strideFit:", "strideFitKmh"),
];

/// A treadmill id the rules take as a document id.
pub fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Write a treadmill's synced settings from its document.
pub fn apply_treadmill(conn: &Connection, id: &str, doc: &Doc) -> rusqlite::Result<()> {
    for (prefix, field) in TREADMILL_SYNCED {
        let key = format!("{prefix}{id}");
        let value = doc.fields.get(*field).and_then(|v| match v {
            Value::Number(n) => Some(n.to_string()),
            Value::Array(_) | Value::Object(_) => Some(v.to_string()),
            _ => None,
        });
        // A treadmill keeps its points as a list, empty when it has none.
        let value = match (*field, value) {
            ("calibrationPoints", None) => Some("[]".to_string()),
            (_, v) => v,
        };
        match value {
            Some(v) => conn.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, v],
            )?,
            None => conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?,
        };
    }
    Ok(())
}

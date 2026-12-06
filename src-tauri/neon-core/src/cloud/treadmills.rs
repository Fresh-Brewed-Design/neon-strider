//! A treadmill's profile in the cloud (#553): `users/{uid}/treadmills/{id}`,
//! keyed by the treadmill's id as DECK_PROFILE normalizes it
//! (`deck_profile::device_key`), with its belt loop, GROUND_TRUTH's points
//! and the set START FRESH put aside, DECK_PROFILE, STRIDE_FIT and the
//! limits set in System -> Treadmill (#578).
//!
//! Both the desktop (`data_haven/items.rs` there) and the phone
//! (`pocket_haven::treadmills_pass`, #561) sync these both ways, with the
//! document built here, so either one's engine walks with the calibration,
//! DECK_PROFILE and limits the other keeps. Both write a cloud copy into the settings
//! table with [`apply_treadmill`], so the same keys hold it on either.

use crate::cloud::firestore::{self, Doc};
use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// `cloud_items.kind` for a treadmill (`cloud::items`).
pub const KIND_TREADMILL: &str = "treadmill";

/// GROUND_TRUTH keeps about a dozen points; the rules allow 32 a list.
pub const MAX_POINTS: usize = 32;

/// Settings key: the newest `updatedAtMs` of the treadmills read so far.
pub const KEY_TREADMILLS_CURSOR: &str = "data_haven_pull_treadmills";

/// Per-treadmill keys that sync (`<prefix><treadmill id>`), and their
/// fields in `users/{uid}/treadmills/{id}`: the belt loop, GROUND_TRUTH's
/// points and the set START FRESH put aside, DECK_PROFILE, STRIDE_FIT and
/// the limits set in System -> Treadmill (#578, [`TREADMILL_LIMITS`]).
pub const TREADMILL_SYNCED: &[(&str, &str)] = &[
    ("beltLoop:", "beltLoopCm"),
    ("calibrationPoints:", "calibrationPoints"),
    ("calibrationPointsAside:", "calibrationPointsAside"),
    ("deckProfile:", "deckProfile"),
    ("strideFit:", "strideFitKmh"),
    ("minSpeed:", "minSpeedKmh"),
    ("maxSpeed:", "maxSpeedKmh"),
    ("maxIncline:", "maxInclineLevel"),
    ("tiltMultiplier:", "inclinePctPerLevel"),
    ("inclineOffset:", "inclineOffsetPct"),
];

/// The range a treadmill limit's field holds (#578).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Limit {
    /// A whole number in a range.
    Int { min: i64, max: i64 },
    /// A number in a range.
    Number { min: f64, max: f64 },
}

/// The treadmill limits' fields in the treadmill's document and their ranges
/// (#578). The ranges are the app's own (persistence.rs
/// `clamp_treadmill_ranges`) and the rules' (`cloud/firestore.rules`), so a
/// stored value outside them is left out instead of refusing the document.
pub const TREADMILL_LIMITS: &[(&str, Limit)] = &[
    // MIN_SPEED_SETTING_KMH to MAX_SPEED_SETTING_KMH, 0.1 to 25 km/h.
    (
        "minSpeedKmh",
        Limit::Number {
            min: 0.1,
            max: 25.0,
        },
    ),
    // MIN_TOP_SPEED_KMH to MAX_SPEED_SETTING_KMH, 1 to 25 km/h.
    (
        "maxSpeedKmh",
        Limit::Number {
            min: 1.0,
            max: 25.0,
        },
    ),
    // engine.rs INCLINE_LEVEL_LIMIT, levels 0 to 20.
    ("maxInclineLevel", Limit::Int { min: 0, max: 20 }),
    // MIN_TILT_MULTIPLIER to MAX_TILT_MULTIPLIER, 0.1 to 5 % a level.
    ("inclinePctPerLevel", Limit::Number { min: 0.1, max: 5.0 }),
    // MIN_INCLINE_OFFSET_PCT to MAX_INCLINE_OFFSET_PCT, -5 to 10 % at level 0.
    (
        "inclineOffsetPct",
        Limit::Number {
            min: -5.0,
            max: 10.0,
        },
    ),
];

/// The range of a treadmill limit's field, if `field` is one.
pub fn treadmill_limit(field: &str) -> Option<Limit> {
    TREADMILL_LIMITS
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, limit)| *limit)
}

/// The value to store for a limit's field, or none when the document lacks it.
/// A field the rules let through always converts.
fn limit_value(limit: Limit, v: Option<&Value>) -> Option<String> {
    let v = v?;
    match limit {
        Limit::Int { .. } => v.as_i64().map(|i| i.to_string()),
        Limit::Number { .. } => v.as_f64().map(|f| f.to_string()),
    }
}

/// A limit's stored value as its field, or none when it is absent or outside
/// its range (left out rather than refused by the rules).
fn limit_field(limit: Limit, stored: &str) -> Option<Value> {
    let v = stored.trim().trim_matches('"').parse::<f64>().ok()?;
    match limit {
        Limit::Int { min, max } => (v.fract() == 0.0)
            .then_some(v as i64)
            .filter(|v| (min..=max).contains(v))
            .map(|v| json!(v)),
        Limit::Number { min, max } => (v.is_finite() && (min..=max).contains(&v)).then(|| json!(v)),
    }
}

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
        if let Some(limit) = treadmill_limit(field) {
            // A limit the document lacks keeps the one here: every save writes
            // all five, so only a build from before #578 leaves them out, and
            // the defaults (a 12 km/h top speed) must not replace a set limit.
            if let Some(v) = limit_value(limit, doc.fields.get(*field)) {
                conn.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                    params![key, v],
                )?;
            }
            continue;
        }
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

/// The treadmills with anything synced stored here, by id.
pub fn treadmill_ids(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT key FROM settings")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut ids: Vec<String> = Vec::new();
    for key in rows {
        let key = key?;
        for (prefix, _) in TREADMILL_SYNCED {
            if let Some(id) = key.strip_prefix(prefix) {
                if valid_id(id) && !ids.iter().any(|i| i == id) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids.sort();
    Ok(ids)
}

/// A treadmill's synced settings as its document's fields.
pub fn treadmill_content(read: impl Fn(&str) -> Option<String>, id: &str) -> Map<String, Value> {
    let mut f = Map::new();
    for (prefix, field) in TREADMILL_SYNCED {
        let Some(stored) = read(&format!("{prefix}{id}")) else {
            continue;
        };
        if let Some(limit) = treadmill_limit(field) {
            if let Some(v) = limit_field(limit, &stored) {
                f.insert(field.to_string(), v);
            }
            continue;
        }
        let value = match *field {
            "beltLoopCm" | "strideFitKmh" => stored
                .trim()
                .trim_matches('"')
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .map(|v| json!(v)),
            _ => serde_json::from_str::<Value>(&stored).ok(),
        };
        let value = match (value, *field) {
            (Some(Value::Array(mut points)), "calibrationPoints" | "calibrationPointsAside") => {
                points.truncate(MAX_POINTS);
                Some(Value::Array(points))
            }
            (Some(Value::Object(p)), "deckProfile") => Some(Value::Object(p)),
            (Some(v @ Value::Number(_)), _) => Some(v),
            _ => None,
        };
        if let Some(v) = value {
            f.insert(field.to_string(), v);
        }
    }
    f
}

/// `users/{uid}/treadmills/{id}`.
pub fn treadmill_fields(
    uid: &str,
    id: &str,
    content: &Map<String, Value>,
    now: i64,
) -> BTreeMap<String, Value> {
    let mut f = content.clone();
    f.insert("ownerUid".into(), json!(uid));
    f.insert("treadmillKey".into(), json!(id));
    // A name for the treadmill; the app knows it by its id.
    f.insert("label".into(), json!(id));
    f.entry("calibrationPoints").or_insert_with(|| json!([]));
    f.insert("updatedAtMs".into(), json!(now));
    firestore::fields_of(&f)
}

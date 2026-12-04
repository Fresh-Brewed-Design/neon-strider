//! Firestore over REST for DATA_HAVEN's walk backup (#552): the documents a
//! walk becomes, and the `documents:commit` requests that write them.
//!
//! A walk is `users/{uid}/sessions/{cloud_id}` (its totals) with its
//! one-a-second samples in `sampleChunks/{n}`, 600 to a chunk, the chunk's
//! index as its id (docs/cloud.md). Every document here is built to pass
//! `cloud/firestore.rules`: its required keys, no others, and each value's type
//! and range (the tests check the keys and types against the rules file).
//!
//! The builders started as the AI Studio prototype's `cloudSync.ts`
//! (`buildSessionPayload`, `buildSampleChunks`), ported to Rust and to the
//! rules on this branch. Nothing here touches Tauri or the database: the
//! desktop's `data_haven/outbox.rs` reads the walk and hands it over as
//! [`WalkTotals`] and [`WalkSample`]s.

use super::error_code;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::future::Future;

const BASE_URL: &str = "https://firestore.googleapis.com/v1";

/// Samples in one chunk. The rules allow 600: an hour's walk is 6 chunks,
/// and a chunk (600 × six numbers) stays far under Firestore's 1 MiB limit.
pub const CHUNK_SAMPLES: usize = 600;
/// A walk is under a day by the rules (`durationS <= 86400`), so chunks 0 to
/// 143; samples past that are not uploaded (a resumed walk over a day long).
pub const MAX_CHUNKS: usize = 144;
/// Chunk writes in one commit. Each chunk's rule calls `exists()` on its
/// session, and Firestore allows 20 such calls in one batched request; 10
/// keeps well inside that and still writes a 100-minute walk's samples in
/// one request.
pub const CHUNKS_PER_COMMIT: usize = 10;

/// The rules' bounds, each with its reason in `cloud/firestore.rules`.
const MAX_DURATION_S: i64 = 86_400;
const MAX_DISTANCE_M: i64 = 600_000;
const MAX_SPEED_KMH: f64 = 30.0;
const MIN_INCLINE_PCT: f64 = -5.0;
const MAX_INCLINE_PCT: f64 = 110.0;
const HEART_RATE_BPM: std::ops::RangeInclusive<u16> = 20..=260;
const MAX_CADENCE_SPM: u16 = 300;
const MAX_PROGRAM_NAME_CHARS: usize = 40;
const MAX_STRAVA_ID_CHARS: usize = 64;
const MAX_DEVICE_ID_CHARS: usize = 64;

/// A document's fields in Firestore's typed JSON, by name.
pub type Fields = BTreeMap<&'static str, Value>;

fn int(v: i64) -> Value {
    json!({ "integerValue": v.to_string() })
}

/// A double. Firestore takes no NaN or infinity in JSON, so those become 0.
fn num(v: f64) -> Value {
    json!({ "doubleValue": if v.is_finite() { v } else { 0.0 } })
}

fn text(v: &str) -> Value {
    json!({ "stringValue": v })
}

fn boolean(v: bool) -> Value {
    json!({ "booleanValue": v })
}

fn array(values: Vec<Value>) -> Value {
    if values.is_empty() {
        json!({ "arrayValue": {} })
    } else {
        json!({ "arrayValue": { "values": values } })
    }
}

fn finite(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// At most `max` characters of `s`, trimmed; `None` when nothing is left.
fn cut(s: &str, max: usize) -> Option<String> {
    let s: String = s.trim().chars().take(max).collect();
    let s = s.trim_end().to_string();
    (!s.is_empty()).then_some(s)
}

/// One walk's totals, as History has them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WalkTotals {
    pub start_ms: i64,
    pub end_ms: i64,
    pub duration_s: i64,
    pub distance_m: f64,
    pub raw_distance_m: f64,
    pub calories: f64,
    pub steps: f64,
    pub avg_speed_kmh: f64,
    pub avg_incline_pct: f64,
    pub climb_m: f64,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_cadence: Option<u16>,
    pub program_name: Option<String>,
    pub strava_id: Option<String>,
}

/// One second of a walk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WalkSample {
    pub at_ms: i64,
    pub speed_kmh: f64,
    pub incline_pct: f64,
    pub distance_m: f64,
    pub heart_rate: Option<u16>,
    pub cadence: Option<u16>,
}

/// What a tombstone keeps of a deleted walk: the fields the rules require,
/// with the start and recording device as first written (the rules never let
/// them change).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tombstone {
    pub start_ms: i64,
    pub end_ms: i64,
    pub duration_s: i64,
    pub distance_m: f64,
    /// Sample chunks the cloud may hold, deleted with the tombstone.
    pub chunks: u32,
}

/// The fields every session document needs, shared by a walk and its tombstone
/// (`base` carries the start, end, duration and distance).
fn session_base(
    uid: &str,
    device_id: &str,
    base: &Tombstone,
    now_ms: i64,
    deleted: bool,
) -> Fields {
    let Tombstone {
        start_ms,
        end_ms,
        duration_s,
        distance_m,
        ..
    } = *base;
    let start = start_ms.max(0);
    let mut f = Fields::new();
    f.insert("ownerUid", text(uid));
    f.insert("startTimeMs", int(start));
    f.insert("endTimeMs", int(end_ms.max(start)));
    f.insert("durationS", int(duration_s.clamp(0, MAX_DURATION_S)));
    f.insert(
        "distanceM",
        int((finite(distance_m).round() as i64).clamp(0, MAX_DISTANCE_M)),
    );
    let device: String = device_id.chars().take(MAX_DEVICE_ID_CHARS).collect();
    f.insert("sourceDeviceId", text(&device));
    f.insert("updatedAtMs", int(now_ms.max(0)));
    f.insert("deleted", boolean(deleted));
    f
}

/// `users/{uid}/sessions/{cloud_id}` for a walk (`buildSessionPayload`).
/// Values outside the rules' ranges are held to them; a heart rate or cadence
/// beyond any human one (a bad sensor reading) is left out instead.
pub fn session_fields(uid: &str, device_id: &str, w: &WalkTotals, now_ms: i64) -> Fields {
    let base = Tombstone {
        start_ms: w.start_ms,
        end_ms: w.end_ms,
        duration_s: w.duration_s,
        distance_m: w.distance_m,
        chunks: 0,
    };
    let mut f = session_base(uid, device_id, &base, now_ms, false);
    f.insert(
        "rawDistanceM",
        int((finite(w.raw_distance_m).round() as i64).clamp(0, MAX_DISTANCE_M)),
    );
    f.insert("calories", num(finite(w.calories).max(0.0)));
    f.insert("steps", int((finite(w.steps).round() as i64).max(0)));
    f.insert(
        "avgSpeedKmh",
        num(finite(w.avg_speed_kmh).clamp(0.0, MAX_SPEED_KMH)),
    );
    f.insert(
        "avgInclinePct",
        num(finite(w.avg_incline_pct).clamp(MIN_INCLINE_PCT, MAX_INCLINE_PCT)),
    );
    f.insert("climbM", num(finite(w.climb_m).max(0.0)));
    if let Some(hr) = w.avg_hr.filter(|h| HEART_RATE_BPM.contains(h)) {
        f.insert("avgHr", int(hr.into()));
    }
    if let Some(hr) = w.max_hr.filter(|h| HEART_RATE_BPM.contains(h)) {
        f.insert("maxHr", int(hr.into()));
    }
    if let Some(c) = w.avg_cadence.filter(|c| *c <= MAX_CADENCE_SPM) {
        f.insert("avgCadence", int(c.into()));
    }
    if let Some(name) = w
        .program_name
        .as_deref()
        .and_then(|n| cut(n, MAX_PROGRAM_NAME_CHARS))
    {
        f.insert("programName", text(&name));
    }
    match w
        .strava_id
        .as_deref()
        .and_then(|id| cut(id, MAX_STRAVA_ID_CHARS))
    {
        Some(id) => {
            f.insert("stravaActivityId", text(&id));
            f.insert("stravaUploadState", text("uploaded"));
        }
        None => {
            f.insert("stravaUploadState", text("none"));
        }
    }
    f
}

/// A deleted walk's session document: `deleted: true` and only the fields the
/// rules require, so another device sees the deletion before the document goes.
pub fn tombstone_fields(uid: &str, device_id: &str, t: &Tombstone, now_ms: i64) -> Fields {
    let mut f = session_base(uid, device_id, t, now_ms, true);
    f.insert("stravaUploadState", text("none"));
    f
}

/// The walk's samples as `sampleChunks` documents, in order: the chunk at
/// index `n` is document `n` (`buildSampleChunks`). Heart rate and cadence go
/// in only when a sample in the chunk has one; a second without a reading is
/// 0 there, since the lists run one value per sample.
pub fn sample_chunks(uid: &str, start_ms: i64, samples: &[WalkSample]) -> Vec<Fields> {
    samples
        .chunks(CHUNK_SAMPLES)
        .take(MAX_CHUNKS)
        .enumerate()
        .map(|(index, chunk)| {
            let first = chunk.first().map_or(start_ms, |s| s.at_ms);
            let offset_s = ((first - start_ms).max(0) / 1000).min(MAX_DURATION_S);
            let mut f = Fields::new();
            f.insert("ownerUid", text(uid));
            f.insert("chunkIndex", int(index as i64));
            f.insert("startOffsetS", int(offset_s));
            f.insert(
                "timestamps",
                array(chunk.iter().map(|s| int(s.at_ms.max(0))).collect()),
            );
            f.insert(
                "speeds",
                array(
                    chunk
                        .iter()
                        .map(|s| num(finite(s.speed_kmh).clamp(0.0, MAX_SPEED_KMH)))
                        .collect(),
                ),
            );
            f.insert(
                "inclines",
                array(
                    chunk
                        .iter()
                        .map(|s| num(finite(s.incline_pct).clamp(MIN_INCLINE_PCT, MAX_INCLINE_PCT)))
                        .collect(),
                ),
            );
            f.insert(
                "distances",
                array(
                    chunk
                        .iter()
                        .map(|s| num(finite(s.distance_m).max(0.0)))
                        .collect(),
                ),
            );
            if chunk.iter().any(|s| s.heart_rate.is_some()) {
                f.insert(
                    "heartRates",
                    array(
                        chunk
                            .iter()
                            .map(|s| int(s.heart_rate.unwrap_or(0).into()))
                            .collect(),
                    ),
                );
            }
            if chunk.iter().any(|s| s.cadence.is_some()) {
                f.insert(
                    "cadences",
                    array(
                        chunk
                            .iter()
                            .map(|s| int(s.cadence.unwrap_or(0).into()))
                            .collect(),
                    ),
                );
            }
            f
        })
        .collect()
}

/// Chunks `samples` fill (at most [`MAX_CHUNKS`]).
pub fn chunk_count(samples: usize) -> u32 {
    samples.div_ceil(CHUNK_SAMPLES).min(MAX_CHUNKS) as u32
}

/// Where the documents go: the project, its database (`(default)` or a named
/// one) and the signed-in user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub project_id: String,
    pub database_id: String,
    pub uid: String,
}

impl Target {
    fn documents(&self) -> String {
        format!(
            "projects/{}/databases/{}/documents",
            self.project_id, self.database_id
        )
    }

    pub fn session_name(&self, cloud_id: &str) -> String {
        format!(
            "{}/users/{}/sessions/{}",
            self.documents(),
            self.uid,
            cloud_id
        )
    }

    pub fn chunk_name(&self, cloud_id: &str, index: u32) -> String {
        format!("{}/sampleChunks/{}", self.session_name(cloud_id), index)
    }

    pub fn commit_url(&self) -> String {
        format!("{BASE_URL}/{}:commit", self.documents())
    }
}

/// One write in a commit.
#[derive(Debug, Clone, PartialEq)]
pub enum Write {
    /// The whole document, replacing any older copy (no update mask).
    Set {
        name: String,
        fields: Fields,
    },
    Delete {
        name: String,
    },
}

impl Write {
    fn to_json(&self) -> Value {
        match self {
            Write::Set { name, fields } => json!({ "update": { "name": name, "fields": fields } }),
            Write::Delete { name } => json!({ "delete": name }),
        }
    }
}

/// The body of `documents:commit`.
pub fn commit_body(writes: &[Write]) -> Value {
    json!({ "writes": writes.iter().map(Write::to_json).collect::<Vec<_>>() })
}

/// What to send for one outbox row.
#[derive(Debug, Clone, PartialEq)]
pub enum Upload {
    /// A walk and its samples. `cloud_chunks` is how many chunks the cloud
    /// held before; any past the new count are deleted.
    Walk {
        session: Fields,
        chunks: Vec<Fields>,
        cloud_chunks: u32,
    },
    /// Only the session document (a Strava upload changed its state).
    Totals { session: Fields },
    /// A deleted walk: its tombstone, and its chunks deleted.
    Tombstone { session: Fields, chunks: u32 },
}

/// The commits for one upload, to send in order. The session goes first and
/// on its own: a chunk's rule needs its session to exist already, and
/// `exists()` sees the database as it was before the commit.
pub fn commits(target: &Target, cloud_id: &str, upload: Upload) -> Vec<Vec<Write>> {
    match upload {
        Upload::Totals { session } => vec![vec![Write::Set {
            name: target.session_name(cloud_id),
            fields: session,
        }]],
        Upload::Tombstone { session, chunks } => {
            let mut writes = vec![Write::Set {
                name: target.session_name(cloud_id),
                fields: session,
            }];
            writes.extend((0..chunks.min(MAX_CHUNKS as u32)).map(|n| Write::Delete {
                name: target.chunk_name(cloud_id, n),
            }));
            vec![writes]
        }
        Upload::Walk {
            session,
            chunks,
            cloud_chunks,
        } => {
            let mut out = vec![vec![Write::Set {
                name: target.session_name(cloud_id),
                fields: session,
            }]];
            let count = chunks.len() as u32;
            let mut sets: Vec<Write> = chunks
                .into_iter()
                .enumerate()
                .map(|(n, fields)| Write::Set {
                    name: target.chunk_name(cloud_id, n as u32),
                    fields,
                })
                .collect();
            while !sets.is_empty() {
                let rest = sets.split_off(sets.len().min(CHUNKS_PER_COMMIT));
                out.push(std::mem::replace(&mut sets, rest));
            }
            // Deletes call no exists(), so they ride on the last commit.
            let stale: Vec<Write> = (count..cloud_chunks.min(MAX_CHUNKS as u32))
                .map(|n| Write::Delete {
                    name: target.chunk_name(cloud_id, n),
                })
                .collect();
            if !stale.is_empty() {
                if out.len() > 1 {
                    out.last_mut().expect("chunk commits").extend(stale);
                } else {
                    out.push(stale);
                }
            }
            out
        }
    }
}

/// Why a commit did not go through. Each has a sentence for the dashboard,
/// which never holds a token or text from the reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// No answer.
    Network,
    /// Firestore did not take the ID token (expired or revoked).
    Unauthenticated,
    /// The free plan's daily quota is used up.
    Quota,
    /// Firestore failed on its side (HTTP 5xx, a timeout there).
    Server { status: u16 },
    /// Firestore refused these documents (the rules, a bad value); the code it sent.
    Refused { code: String },
}

impl WriteError {
    pub fn sentence(&self) -> String {
        match self {
            WriteError::Network => {
                "Could not reach Firestore. Check your internet connection.".to_string()
            }
            WriteError::Unauthenticated => "Firestore asked for a fresh sign-in.".to_string(),
            WriteError::Quota => "Firebase's free plan has no writes left today.".to_string(),
            WriteError::Server { status } => {
                format!("Firestore could not save walks (HTTP {status}).")
            }
            WriteError::Refused { code } => format!("Firestore refused a walk ({code})."),
        }
    }

    /// Every other walk would fail the same way now (no network, no sign-in,
    /// no quota, Firestore down), so the outbox waits instead of trying each.
    /// A refusal is about one walk's documents, so the others go on.
    pub fn holds_queue(&self) -> bool {
        !matches!(self, WriteError::Refused { .. })
    }
}

/// Read a commit's answer.
pub fn parse_commit(status: u16, body: &str) -> Result<(), WriteError> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    let code = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["status"].as_str().map(error_code))
        .filter(|c| c != "no code")
        .unwrap_or_else(|| format!("HTTP {status}"));
    Err(match (status, code.as_str()) {
        (401, _) | (_, "UNAUTHENTICATED") => WriteError::Unauthenticated,
        (429, _) | (_, "RESOURCE_EXHAUSTED") => WriteError::Quota,
        (408, _) | (500..=599, _) => WriteError::Server { status },
        _ => WriteError::Refused { code },
    })
}

/// How a commit reaches Firestore: `reqwest` in the app, a fake in the tests.
pub trait Transport: Sync {
    /// POST `body` as JSON with the bearer token; the status and body, or
    /// `Err` when no answer came.
    fn post(
        &self,
        url: &str,
        bearer: &str,
        body: &Value,
    ) -> impl Future<Output = Result<(u16, String), ()>> + Send;
}

impl Transport for reqwest::Client {
    async fn post(&self, url: &str, bearer: &str, body: &Value) -> Result<(u16, String), ()> {
        let reply = reqwest::Client::post(self, url)
            .bearer_auth(bearer)
            .json(body)
            .send()
            .await
            .map_err(|e| {
                // reqwest's error text names the URL, never the token.
                log::info!("DATA_HAVEN: Firestore request failed: {}", e.without_url());
            })?;
        let status = reply.status().as_u16();
        let text = reply.text().await.map_err(|_| ())?;
        Ok((status, text))
    }
}

/// Send the commits in order; stops at the first failure. Returns the writes
/// sent (deletes included), for the backfill's pacing.
pub async fn send(
    transport: &impl Transport,
    target: &Target,
    token: &str,
    commits: &[Vec<Write>],
) -> Result<u32, WriteError> {
    let url = target.commit_url();
    let mut writes = 0;
    for commit in commits.iter().filter(|c| !c.is_empty()) {
        let (status, body) = transport
            .post(&url, token, &commit_body(commit))
            .await
            .map_err(|_| WriteError::Network)?;
        parse_commit(status, &body)?;
        writes += commit.len() as u32;
    }
    Ok(writes)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// The rules file the documents must pass.
    const RULES: &str = include_str!("../../../cloud/firestore.rules");

    /// The body of `function <name>(` in the rules, up to the next function.
    fn rule_body(name: &str) -> &'static str {
        let start = RULES
            .find(&format!("function {name}("))
            .unwrap_or_else(|| panic!("{name} is in the rules"));
        let rest = &RULES[start..];
        let end = rest[1..].find("function ").map_or(rest.len(), |e| e + 1);
        &rest[..end]
    }

    /// The quoted names in the first `<call>([ ... ])` of a rule body.
    fn listed(body: &str, call: &str) -> Vec<String> {
        let start = body.find(&format!("{call}([")).expect("the list") + call.len() + 2;
        let end = start + body[start..].find("])").expect("the list's end");
        body[start..end]
            .split(',')
            .map(|s| s.trim().trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// The type a rule body checks for `data.<key>` (or `data.<key>[0]`).
    fn rule_type(body: &str, key: &str) -> Option<&'static str> {
        ["int", "number", "string", "bool", "list"]
            .into_iter()
            .find(|t| body.contains(&format!("data.{key} is {t}")))
            .or_else(|| {
                // An enum of strings, or the owner's uid.
                (body.contains(&format!("data.{key} in ["))
                    || body.contains(&format!("data.{key} == uid")))
                .then_some("string")
            })
            .or_else(|| {
                body.contains(&format!("isEpochMs(data.{key})"))
                    .then_some("int")
            })
            .or_else(|| {
                body.contains(&format!("isListOf(data.{key},"))
                    .then_some("list")
            })
    }

    fn element_type(body: &str, key: &str) -> Option<&'static str> {
        ["int", "number"]
            .into_iter()
            .find(|t| body.contains(&format!("data.{key}[0] is {t}")))
    }

    fn value_kind(v: &Value) -> &'static str {
        let o = v.as_object().expect("a typed value");
        assert_eq!(o.len(), 1, "one type per value: {v}");
        match o.keys().next().unwrap().as_str() {
            "integerValue" => "int",
            "doubleValue" => "double",
            "stringValue" => "string",
            "booleanValue" => "bool",
            "arrayValue" => "list",
            other => panic!("unexpected value type {other}"),
        }
    }

    fn fits(rule: &str, kind: &str) -> bool {
        match rule {
            // `is number` takes an int or a double.
            "number" => kind == "int" || kind == "double",
            r => r == kind,
        }
    }

    /// Each key is allowed and has the rules' type; every required key is there.
    fn check_against_rules(fields: &Fields, rule: &str) {
        let body = rule_body(rule);
        let required = listed(body, "hasAll");
        let allowed = listed(body, "hasOnly");
        for key in &required {
            assert!(
                fields.contains_key(key.as_str()),
                "{rule}: {key} is required"
            );
        }
        for (key, value) in fields {
            assert!(
                allowed.iter().any(|a| a == key),
                "{rule}: {key} is not allowed"
            );
            let want = rule_type(body, key).unwrap_or_else(|| panic!("{rule}: a type for {key}"));
            let kind = value_kind(value);
            assert!(
                fits(want, kind),
                "{rule}: {key} is {kind}, the rules want {want}"
            );
            if kind == "list" {
                let want = element_type(body, key)
                    .unwrap_or_else(|| panic!("{rule}: an element type for {key}"));
                for item in value["arrayValue"]["values"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    assert!(fits(want, value_kind(item)), "{rule}: {key}[] is {want}");
                }
            }
        }
    }

    fn int_of(v: &Value) -> i64 {
        v["integerValue"].as_str().unwrap().parse().unwrap()
    }

    fn list_of(v: &Value) -> Vec<Value> {
        v["arrayValue"]["values"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn walk() -> WalkTotals {
        WalkTotals {
            start_ms: 1_700_000_000_000,
            end_ms: 1_700_001_800_000,
            duration_s: 1800,
            distance_m: 1750.4,
            raw_distance_m: 1800.0,
            calories: 120.5,
            steps: 2400.0,
            avg_speed_kmh: 3.5,
            avg_incline_pct: 3.0,
            climb_m: 52.5,
            avg_hr: Some(118),
            max_hr: Some(132),
            avg_cadence: Some(104),
            program_name: Some("Workday".into()),
            strava_id: Some("987654321".into()),
        }
    }

    pub(crate) fn samples(n: usize, start_ms: i64) -> Vec<WalkSample> {
        (0..n)
            .map(|i| WalkSample {
                at_ms: start_ms + i as i64 * 1000,
                speed_kmh: 3.4,
                incline_pct: 2.0,
                distance_m: i as f64 * 0.9,
                heart_rate: (i != 0).then_some(112),
                cadence: (i % 2 == 0).then_some(102),
            })
            .collect()
    }

    fn target() -> Target {
        Target {
            project_id: "demo-p".into(),
            database_id: "(default)".into(),
            uid: "uid_abc".into(),
        }
    }

    #[test]
    fn a_walk_passes_the_session_rule() {
        let f = session_fields("uid_abc", "device-1", &walk(), 5);
        check_against_rules(&f, "isValidSession");
        assert_eq!(f["stravaUploadState"], text("uploaded"));
        assert_eq!(f["stravaActivityId"], text("987654321"));
        assert_eq!(f["sourceDeviceId"], text("device-1"));
        assert_eq!(f["distanceM"], int(1750));
        assert_eq!(f["deleted"], boolean(false));
    }

    #[test]
    fn a_bare_walk_leaves_out_what_it_lacks() {
        let w = WalkTotals {
            strava_id: None,
            avg_hr: None,
            max_hr: None,
            avg_cadence: None,
            program_name: None,
            ..walk()
        };
        let f = session_fields("u", "d", &w, 5);
        check_against_rules(&f, "isValidSession");
        assert_eq!(f["stravaUploadState"], text("none"));
        for key in [
            "stravaActivityId",
            "avgHr",
            "maxHr",
            "avgCadence",
            "programName",
        ] {
            assert!(!f.contains_key(key), "{key}");
        }
    }

    #[test]
    fn values_are_held_to_the_rules_ranges() {
        let w = WalkTotals {
            start_ms: 10_000,
            end_ms: 5_000,
            duration_s: 200_000,
            distance_m: 9e9,
            raw_distance_m: -3.0,
            calories: f64::NAN,
            avg_speed_kmh: 99.0,
            avg_incline_pct: -40.0,
            avg_hr: Some(300),
            max_hr: Some(10),
            avg_cadence: Some(301),
            program_name: Some(format!("  {}", "Workday + VO2 max + ".repeat(5))),
            strava_id: Some("x".repeat(90)),
            ..walk()
        };
        let f = session_fields("u", "d", &w, 5);
        check_against_rules(&f, "isValidSession");
        assert_eq!(
            int_of(&f["endTimeMs"]),
            10_000,
            "ends at or after its start"
        );
        assert_eq!(int_of(&f["durationS"]), 86_400);
        assert_eq!(int_of(&f["distanceM"]), 600_000);
        assert_eq!(int_of(&f["rawDistanceM"]), 0);
        assert_eq!(f["calories"], num(0.0));
        assert_eq!(f["avgSpeedKmh"], num(30.0));
        assert_eq!(f["avgInclinePct"], num(-5.0));
        assert!(!f.contains_key("avgHr") && !f.contains_key("maxHr"));
        assert!(!f.contains_key("avgCadence"));
        let name = f["programName"]["stringValue"].as_str().unwrap();
        assert!(name.chars().count() <= 40 && name.starts_with("Workday"));
        assert_eq!(
            f["stravaActivityId"]["stringValue"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            64
        );
    }

    #[test]
    fn a_tombstone_passes_the_session_rule() {
        let t = Tombstone {
            start_ms: 1000,
            end_ms: 2000,
            duration_s: 1,
            distance_m: 3.0,
            chunks: 2,
        };
        let f = tombstone_fields("u", "d", &t, 9);
        check_against_rules(&f, "isValidSession");
        assert_eq!(f["deleted"], boolean(true));
        assert_eq!(int_of(&f["startTimeMs"]), 1000);
    }

    /// The prototype's chunking test, at this branch's limits.
    #[test]
    fn samples_split_into_chunks_of_600_with_whole_heart_rates() {
        let start = 1_700_000_000_000;
        let chunks = sample_chunks("user123", start, &samples(650, start));
        assert_eq!(chunks.len(), 2);
        for (n, c) in chunks.iter().enumerate() {
            check_against_rules(c, "isValidSampleChunk");
            assert_eq!(
                int_of(&c["chunkIndex"]),
                n as i64,
                "the index is the doc id"
            );
        }
        assert_eq!(list_of(&chunks[0]["timestamps"]).len(), 600);
        assert_eq!(int_of(&chunks[0]["startOffsetS"]), 0);
        // A second without a reading is 0, so the list stays one value a sample.
        assert_eq!(int_of(&list_of(&chunks[0]["heartRates"])[0]), 0);
        assert_eq!(int_of(&list_of(&chunks[0]["heartRates"])[1]), 112);
        assert_eq!(list_of(&chunks[1]["timestamps"]).len(), 50);
        assert_eq!(list_of(&chunks[1]["speeds"]).len(), 50);
        assert_eq!(int_of(&chunks[1]["startOffsetS"]), 600);
        assert_eq!(chunk_count(650), 2);
        assert_eq!(chunk_count(600), 1);
        assert_eq!(chunk_count(0), 0);
    }

    #[test]
    fn a_chunk_without_heart_rate_or_cadence_leaves_both_out() {
        let mut s = samples(3, 0);
        for x in &mut s {
            x.heart_rate = None;
            x.cadence = None;
        }
        let c = &sample_chunks("u", 0, &s)[0];
        check_against_rules(c, "isValidSampleChunk");
        assert!(!c.contains_key("heartRates") && !c.contains_key("cadences"));
    }

    #[test]
    fn a_walk_over_a_day_stops_at_chunk_143() {
        let chunks = sample_chunks("u", 0, &samples(CHUNK_SAMPLES * 150, 0));
        assert_eq!(chunks.len(), MAX_CHUNKS);
        let last = chunks.last().unwrap();
        check_against_rules(last, "isValidSampleChunk");
        assert_eq!(int_of(&last["chunkIndex"]), 143);
        assert_eq!(chunk_count(CHUNK_SAMPLES * 150), 144);
    }

    #[test]
    fn names_and_urls_use_the_database() {
        let mut t = target();
        assert_eq!(
            t.commit_url(),
            "https://firestore.googleapis.com/v1/projects/demo-p/databases/(default)/documents:commit"
        );
        t.database_id = "haven".into();
        assert_eq!(
            t.chunk_name("c-1", 3),
            "projects/demo-p/databases/haven/documents/users/uid_abc/sessions/c-1/sampleChunks/3"
        );
    }

    #[test]
    fn a_walk_writes_its_session_first_then_chunks_in_tens_and_drops_stale_ones() {
        let t = target();
        let chunks = sample_chunks("u", 0, &samples(CHUNK_SAMPLES * 12, 0));
        let plan = commits(
            &t,
            "c",
            Upload::Walk {
                session: session_fields("u", "d", &walk(), 1),
                chunks,
                cloud_chunks: 14,
            },
        );
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[0].len(), 1, "the session alone");
        assert!(matches!(&plan[0][0], Write::Set { name, .. } if name.ends_with("/sessions/c")));
        assert_eq!(plan[1].len(), 10);
        assert_eq!(plan[2].len(), 2 + 2, "two chunks, then 12 and 13 deleted");
        assert!(
            matches!(&plan[2][3], Write::Delete { name } if name.ends_with("/sampleChunks/13"))
        );
        let body = commit_body(&plan[0]);
        assert!(body["writes"][0]["update"]["fields"]["ownerUid"].is_object());
    }

    #[test]
    fn a_walk_with_no_samples_deletes_old_chunks_in_a_commit_of_their_own() {
        let plan = commits(
            &target(),
            "c",
            Upload::Walk {
                session: Fields::new(),
                chunks: vec![],
                cloud_chunks: 2,
            },
        );
        assert_eq!(plan.len(), 2);
        assert!(plan[1].iter().all(|w| matches!(w, Write::Delete { .. })));
    }

    #[test]
    fn a_tombstone_deletes_the_chunks_with_it() {
        let plan = commits(
            &target(),
            "c",
            Upload::Tombstone {
                session: Fields::new(),
                chunks: 3,
            },
        );
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].len(), 4);
        assert_eq!(
            commit_body(&plan[0])["writes"][3]["delete"]
                .as_str()
                .unwrap()
                .rsplit('/')
                .next(),
            Some("2")
        );
    }

    #[test]
    fn replies_sort_into_errors() {
        assert_eq!(parse_commit(200, "{}"), Ok(()));
        let e = |status, s: &str| {
            parse_commit(
                status,
                &format!(r#"{{"error":{{"code":{status},"status":"{s}","message":"a@b.c"}}}}"#),
            )
            .unwrap_err()
        };
        assert_eq!(e(401, "UNAUTHENTICATED"), WriteError::Unauthenticated);
        assert_eq!(e(429, "RESOURCE_EXHAUSTED"), WriteError::Quota);
        assert_eq!(e(503, "UNAVAILABLE"), WriteError::Server { status: 503 });
        let refused = e(403, "PERMISSION_DENIED");
        assert_eq!(
            refused.sentence(),
            "Firestore refused a walk (PERMISSION_DENIED)."
        );
        assert!(!refused.holds_queue());
        assert!(WriteError::Network.holds_queue());
        assert_eq!(
            parse_commit(400, "not json").unwrap_err(),
            WriteError::Refused {
                code: "HTTP 400".into()
            }
        );
    }

    /// A Firestore stand-in: answers from a script and keeps every request.
    #[derive(Default)]
    pub(crate) struct FakeFirestore {
        pub replies: Mutex<VecDeque<Result<(u16, String), ()>>>,
        pub requests: Mutex<Vec<(String, String, Value)>>,
    }

    impl FakeFirestore {
        pub fn answering(replies: Vec<Result<(u16, String), ()>>) -> Self {
            Self {
                replies: Mutex::new(replies.into()),
                ..Default::default()
            }
        }

        pub fn bodies(&self) -> Vec<Value> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|r| r.2.clone())
                .collect()
        }
    }

    impl Transport for FakeFirestore {
        async fn post(&self, url: &str, bearer: &str, body: &Value) -> Result<(u16, String), ()> {
            self.requests
                .lock()
                .unwrap()
                .push((url.to_string(), bearer.to_string(), body.clone()));
            self.replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Ok((200, "{}".into())))
        }
    }

    #[test]
    fn send_stops_at_the_first_failure() {
        let fake = FakeFirestore::answering(vec![Ok((200, "{}".into())), Ok((503, "{}".into()))]);
        let plan = vec![
            vec![Write::Delete { name: "a".into() }],
            vec![Write::Delete { name: "b".into() }],
            vec![Write::Delete { name: "c".into() }],
        ];
        let got = futures::executor::block_on(send(&fake, &target(), "tok", &plan));
        assert_eq!(got, Err(WriteError::Server { status: 503 }));
        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].1, "tok");
        assert!(requests[0].0.ends_with("documents:commit"));
    }
}

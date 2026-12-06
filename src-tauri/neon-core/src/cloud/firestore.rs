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
    /// The device that recorded a walk pulled from another device (#554):
    /// the rules never let a walk's device change. None for a walk recorded
    /// here (this install's id goes up).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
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
        device_id: None,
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
    /// The same as `Set`, for fields named at run time.
    SetOwned {
        name: String,
        fields: BTreeMap<String, Value>,
    },
    Delete {
        name: String,
    },
    /// Only these fields, the rest of the document kept (an update mask).
    Patch {
        name: String,
        fields: BTreeMap<String, Value>,
    },
}

impl Write {
    fn to_json(&self) -> Value {
        match self {
            Write::Set { name, fields } => json!({ "update": { "name": name, "fields": fields } }),
            Write::SetOwned { name, fields } => {
                json!({ "update": { "name": name, "fields": fields } })
            }
            Write::Delete { name } => json!({ "delete": name }),
            Write::Patch { name, fields } => json!({
                "update": { "name": name, "fields": fields },
                "updateMask": { "fieldPaths": fields.keys().collect::<Vec<_>>() },
            }),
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
    /// POST `body` as JSON with the bearer token (none when empty); the
    /// status and body, or `Err` when no answer came.
    fn post(
        &self,
        url: &str,
        bearer: &str,
        body: &Value,
    ) -> impl Future<Output = Result<(u16, String), ()>> + Send;

    /// GET with the bearer token (none when empty); the status and body.
    fn get(
        &self,
        url: &str,
        bearer: &str,
    ) -> impl Future<Output = Result<(u16, String), ()>> + Send;
}

impl Transport for reqwest::Client {
    async fn post(&self, url: &str, bearer: &str, body: &Value) -> Result<(u16, String), ()> {
        let mut request = reqwest::Client::post(self, url).json(body);
        if !bearer.is_empty() {
            request = request.bearer_auth(bearer);
        }
        let reply = request.send().await.map_err(|e| {
            // reqwest's error text names the URL, never the token.
            log::info!("DATA_HAVEN: Firestore request failed: {}", e.without_url());
        })?;
        let status = reply.status().as_u16();
        let text = reply.text().await.map_err(|_| ())?;
        Ok((status, text))
    }

    async fn get(&self, url: &str, bearer: &str) -> Result<(u16, String), ()> {
        let mut request = reqwest::Client::get(self, url);
        if !bearer.is_empty() {
            request = request.bearer_auth(bearer);
        }
        let reply = request.send().await.map_err(|e| {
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

// ---- Reading (#554, #553) ----

/// Plain JSON as Firestore's typed JSON: integers stay integers, other
/// numbers are doubles, objects are maps. Programs' steps, calibration points
/// and DECK_PROFILE go up this way, the same shape the app stores them in.
pub fn to_value(v: &Value) -> Value {
    match v {
        Value::Null => json!({ "nullValue": null }),
        Value::Bool(b) => boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => int(i),
            None => num(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => text(s),
        Value::Array(items) => array(items.iter().map(to_value).collect()),
        Value::Object(map) => {
            let fields: serde_json::Map<String, Value> =
                map.iter().map(|(k, v)| (k.clone(), to_value(v))).collect();
            json!({ "mapValue": { "fields": fields } })
        }
    }
}

/// Firestore's typed JSON back to plain JSON; `None` for a type the app
/// never writes (timestamps, references, bytes, geo points).
pub fn from_value(v: &Value) -> Option<Value> {
    let (kind, inner) = v.as_object()?.iter().next()?;
    Some(match kind.as_str() {
        "nullValue" => Value::Null,
        "booleanValue" => Value::Bool(inner.as_bool()?),
        "integerValue" => {
            let i = match inner {
                Value::String(s) => s.parse::<i64>().ok()?,
                other => other.as_i64()?,
            };
            json!(i)
        }
        "doubleValue" => json!(inner.as_f64()?),
        "stringValue" => Value::String(inner.as_str()?.to_string()),
        "arrayValue" => Value::Array(
            inner
                .get("values")
                .and_then(Value::as_array)
                .map(|vs| vs.iter().filter_map(from_value).collect())
                .unwrap_or_default(),
        ),
        "mapValue" => Value::Object(
            inner
                .get("fields")
                .and_then(Value::as_object)
                .map(|fs| {
                    fs.iter()
                        .filter_map(|(k, v)| Some((k.clone(), from_value(v)?)))
                        .collect()
                })
                .unwrap_or_default(),
        ),
        _ => return None,
    })
}

/// Plain JSON fields as a document's typed fields.
pub fn fields_of(map: &serde_json::Map<String, Value>) -> BTreeMap<String, Value> {
    map.iter().map(|(k, v)| (k.clone(), to_value(v))).collect()
}

/// One document read back: its id (the last part of its name) and its
/// fields as plain JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub id: String,
    pub fields: serde_json::Map<String, Value>,
}

impl Doc {
    pub fn int(&self, key: &str) -> Option<i64> {
        self.fields.get(key).and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f as i64))
        })
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        self.fields
            .get(key)
            .and_then(Value::as_f64)
            .filter(|f| f.is_finite())
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.fields.get(key).and_then(Value::as_str)
    }

    pub fn flag(&self, key: &str) -> Option<bool> {
        self.fields.get(key).and_then(Value::as_bool)
    }

    /// When the document was last written (`updatedAtMs`), 0 without one.
    pub fn updated_ms(&self) -> i64 {
        self.int("updatedAtMs").unwrap_or(0)
    }
}

/// A document from its REST JSON (`{"name": ..., "fields": {...}}`).
pub fn parse_doc(v: &Value) -> Option<Doc> {
    let name = v.get("name")?.as_str()?;
    let id = name.rsplit('/').next()?.to_string();
    let fields = v
        .get("fields")
        .and_then(Value::as_object)
        .map(|fs| {
            fs.iter()
                .filter_map(|(k, v)| Some((k.clone(), from_value(v)?)))
                .collect()
        })
        .unwrap_or_default();
    Some(Doc { id, fields })
}

/// Why a read did not go through. Each has a sentence for the dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    Network,
    Unauthenticated,
    /// The free plan's daily reads are used up.
    Quota,
    Server {
        status: u16,
    },
    Refused {
        code: String,
    },
}

impl ReadError {
    pub fn sentence(&self) -> String {
        match self {
            ReadError::Network => {
                "Could not reach Firestore. Check your internet connection.".to_string()
            }
            ReadError::Unauthenticated => "Firestore asked for a fresh sign-in.".to_string(),
            ReadError::Quota => "Firebase's free plan has no reads left today.".to_string(),
            ReadError::Server { status } => {
                format!("Firestore could not send your data (HTTP {status}).")
            }
            ReadError::Refused { code } => format!("Firestore refused a sync request ({code})."),
        }
    }
}

/// The error status Firestore names in a reply body, or the HTTP status.
fn status_code(status: u16, body: &str) -> String {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            // runQuery answers errors as an array of one.
            let e = v.get("error").or_else(|| v.get(0)?.get("error"))?.clone();
            e["status"].as_str().map(error_code)
        })
        .filter(|c| c != "no code")
        .unwrap_or_else(|| format!("HTTP {status}"))
}

fn read_error(status: u16, body: &str) -> ReadError {
    let code = status_code(status, body);
    match (status, code.as_str()) {
        (401, _) | (_, "UNAUTHENTICATED") => ReadError::Unauthenticated,
        (429, _) | (_, "RESOURCE_EXHAUSTED") => ReadError::Quota,
        (408, _) | (500..=599, _) => ReadError::Server { status },
        _ => ReadError::Refused { code },
    }
}

/// Read a `runQuery` answer: an array of `{"document": ...}` entries (an
/// entry without one only carries the read time).
pub fn parse_query(status: u16, body: &str) -> Result<Vec<Doc>, ReadError> {
    if !(200..300).contains(&status) {
        return Err(read_error(status, body));
    }
    let v: Value = serde_json::from_str(body).map_err(|_| ReadError::Refused {
        code: "bad reply".to_string(),
    })?;
    Ok(v.as_array()
        .map(|entries| {
            entries
                .iter()
                .filter_map(|e| e.get("document").and_then(parse_doc))
                .collect()
        })
        .unwrap_or_default())
}

/// Read a list answer (`{"documents": [...]}`, none when empty).
pub fn parse_list(status: u16, body: &str) -> Result<Vec<Doc>, ReadError> {
    if !(200..300).contains(&status) {
        return Err(read_error(status, body));
    }
    let v: Value = serde_json::from_str(body).map_err(|_| ReadError::Refused {
        code: "bad reply".to_string(),
    })?;
    Ok(v.get("documents")
        .and_then(Value::as_array)
        .map(|ds| ds.iter().filter_map(parse_doc).collect())
        .unwrap_or_default())
}

/// Read a single-document answer: `None` when it doesn't exist.
pub fn parse_get(status: u16, body: &str) -> Result<Option<Doc>, ReadError> {
    if status == 404 && status_code(status, body) == "NOT_FOUND" {
        return Ok(None);
    }
    if !(200..300).contains(&status) {
        return Err(read_error(status, body));
    }
    let v: Value = serde_json::from_str(body).map_err(|_| ReadError::Refused {
        code: "bad reply".to_string(),
    })?;
    Ok(parse_doc(&v))
}

/// The `runQuery` body for the documents of `collection` (under the user)
/// written after `after_ms`, oldest change first, at most `limit`. One field
/// filter and its own order: Firestore indexes a single field by itself, so
/// no composite index is needed (`cloud/firestore.indexes.json` stays empty).
pub fn changed_since(collection: &str, after_ms: i64, limit: u32) -> Value {
    json!({
        "structuredQuery": {
            "from": [{ "collectionId": collection }],
            "where": { "fieldFilter": {
                "field": { "fieldPath": "updatedAtMs" },
                "op": "GREATER_THAN",
                "value": int(after_ms)
            }},
            "orderBy": [{ "field": { "fieldPath": "updatedAtMs" }, "direction": "ASCENDING" }],
            "limit": limit
        }
    })
}

impl Target {
    /// `users/{uid}`, the profile document.
    pub fn user_name(&self) -> String {
        format!("{}/users/{}", self.documents(), self.uid)
    }

    /// A document under the user: `users/{uid}/{collection}/{id}`.
    pub fn doc_name(&self, collection: &str, id: &str) -> String {
        format!("{}/{}/{}", self.user_name(), collection, id)
    }

    /// Where a query over one of the user's collections goes.
    pub fn query_url(&self) -> String {
        format!("{BASE_URL}/{}:runQuery", self.user_name())
    }

    /// The URL of a document (its full name).
    pub fn doc_url(name: &str) -> String {
        format!("{BASE_URL}/{name}")
    }

    /// A walk's sample chunks, all in one page (a walk has at most 144).
    pub fn chunks_url(&self, cloud_id: &str) -> String {
        format!(
            "{BASE_URL}/{}/sampleChunks?pageSize={MAX_CHUNKS}",
            self.session_name(cloud_id)
        )
    }
}

/// A walk read back from `users/{uid}/sessions/{id}`.
#[derive(Debug, Clone, PartialEq)]
pub struct CloudWalk {
    pub cloud_id: String,
    pub updated_ms: i64,
    pub deleted: bool,
    pub device_id: String,
    pub totals: WalkTotals,
}

/// A session document as a walk; `None` when it lacks what the rules require.
pub fn walk_from_doc(doc: &Doc) -> Option<CloudWalk> {
    let start_ms = doc.int("startTimeMs")?;
    let end_ms = doc.int("endTimeMs")?;
    let hr = |k: &str| {
        doc.int(k)
            .and_then(|v| u16::try_from(v).ok())
            .filter(|h| HEART_RATE_BPM.contains(h))
    };
    let totals = WalkTotals {
        start_ms,
        end_ms,
        duration_s: doc.int("durationS")?.clamp(0, MAX_DURATION_S),
        distance_m: doc.number("distanceM")?.max(0.0),
        raw_distance_m: doc.number("rawDistanceM").unwrap_or(0.0).max(0.0),
        calories: doc.number("calories").unwrap_or(0.0).max(0.0),
        steps: doc.number("steps").unwrap_or(0.0).max(0.0),
        avg_speed_kmh: doc.number("avgSpeedKmh").unwrap_or(0.0),
        avg_incline_pct: doc.number("avgInclinePct").unwrap_or(0.0),
        climb_m: doc.number("climbM").unwrap_or(0.0).max(0.0),
        avg_hr: hr("avgHr"),
        max_hr: hr("maxHr"),
        avg_cadence: doc
            .int("avgCadence")
            .and_then(|v| u16::try_from(v).ok())
            .filter(|c| *c <= MAX_CADENCE_SPM),
        program_name: doc
            .text("programName")
            .and_then(|n| cut(n, MAX_PROGRAM_NAME_CHARS)),
        strava_id: doc
            .text("stravaActivityId")
            .and_then(|id| cut(id, MAX_STRAVA_ID_CHARS)),
    };
    Some(CloudWalk {
        cloud_id: doc.id.clone(),
        updated_ms: doc.updated_ms(),
        deleted: doc.flag("deleted")?,
        device_id: doc.text("sourceDeviceId")?.to_string(),
        totals,
    })
}

/// A walk's samples from its chunks, in chunk order. A chunk whose series
/// don't line up is skipped (the rules make that impossible; this is
/// belt and braces); a heart rate or cadence of 0 is "no reading".
pub fn samples_from_chunks(chunks: &[Doc]) -> Vec<WalkSample> {
    let mut sorted: Vec<&Doc> = chunks.iter().collect();
    sorted.sort_by_key(|d| d.int("chunkIndex").unwrap_or(i64::MAX));
    let list = |d: &Doc, k: &str| -> Vec<Value> {
        d.fields
            .get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for d in sorted {
        let times = list(d, "timestamps");
        let (speeds, inclines, distances) =
            (list(d, "speeds"), list(d, "inclines"), list(d, "distances"));
        if speeds.len() != times.len()
            || inclines.len() != times.len()
            || distances.len() != times.len()
        {
            continue;
        }
        let (hrs, cads) = (list(d, "heartRates"), list(d, "cadences"));
        let reading = |vs: &[Value], i: usize| {
            vs.get(i)
                .and_then(Value::as_u64)
                .and_then(|v| u16::try_from(v).ok())
                .filter(|v| *v > 0)
        };
        for i in 0..times.len() {
            out.push(WalkSample {
                at_ms: times[i].as_i64().unwrap_or(0),
                speed_kmh: speeds[i].as_f64().unwrap_or(0.0),
                incline_pct: inclines[i].as_f64().unwrap_or(0.0),
                distance_m: distances[i].as_f64().unwrap_or(0.0),
                heart_rate: reading(&hrs, i),
                cadence: reading(&cads, i),
            });
        }
    }
    out
}

/// `users/{uid}/devices/{deviceId}`: a device's name, so another device's
/// History can say where a walk was recorded.
pub fn device_fields(uid: &str, name: &str, now_ms: i64) -> BTreeMap<String, Value> {
    let mut f = BTreeMap::new();
    f.insert("ownerUid".to_string(), text(uid));
    f.insert("name".to_string(), text(&cut(name, 40).unwrap_or_default()));
    f.insert("updatedAtMs".to_string(), int(now_ms.max(0)));
    f
}

/// A write of a document whose field names are owned strings (the synced
/// items build theirs from settings).
pub fn set_owned(name: String, fields: BTreeMap<String, Value>) -> Write {
    Write::SetOwned { name, fields }
}

/// GET a document or a list; `post` covers queries and commits.
pub async fn get_doc(
    transport: &impl Transport,
    url: &str,
    token: &str,
) -> Result<(u16, String), ReadError> {
    transport
        .get(url, token)
        .await
        .map_err(|_| ReadError::Network)
}

/// Run a query; the documents it found.
pub async fn query(
    transport: &impl Transport,
    target: &Target,
    token: &str,
    body: &Value,
) -> Result<Vec<Doc>, ReadError> {
    let (status, text) = transport
        .post(&target.query_url(), token, body)
        .await
        .map_err(|_| ReadError::Network)?;
    parse_query(status, &text)
}

/// Test helpers: the rules file the documents must pass, a walk and its
/// samples, a document as the REST API sends it, and a Firestore stand-in.
/// The desktop crate's tests use them too (`test-support`).
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// The rules file the documents must pass.
    const RULES: &str = include_str!("../../../../cloud/firestore.rules");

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
        ["int", "number", "string", "bool", "list", "map"]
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
        ["int", "number", "map"]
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
            "mapValue" => "map",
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
    pub fn check_against_rules<K: AsRef<str> + Ord>(fields: &BTreeMap<K, Value>, rule: &str) {
        let body = rule_body(rule);
        let required = listed(body, "hasAll");
        let allowed = listed(body, "hasOnly");
        for key in &required {
            assert!(
                fields.keys().any(|k| k.as_ref() == key.as_str()),
                "{rule}: {key} is required"
            );
        }
        for (key, value) in fields {
            let key = key.as_ref();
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

    pub fn walk() -> WalkTotals {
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

    pub fn samples(n: usize, start_ms: i64) -> Vec<WalkSample> {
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

    /// A Firestore stand-in: answers from a script and keeps every request.
    #[derive(Default)]
    pub struct FakeFirestore {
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

        async fn get(&self, url: &str, bearer: &str) -> Result<(u16, String), ()> {
            self.requests
                .lock()
                .unwrap()
                .push((url.to_string(), bearer.to_string(), Value::Null));
            self.replies
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(Ok((200, "{}".into())))
        }
    }

    /// A document as the REST API sends it back.
    pub fn rest_doc<K: AsRef<str> + Ord>(name: &str, fields: &BTreeMap<K, Value>) -> Value {
        let fields: serde_json::Map<String, Value> = fields
            .iter()
            .map(|(k, v)| (k.as_ref().to_string(), v.clone()))
            .collect();
        json!({ "name": name, "fields": fields })
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    fn int_of(v: &Value) -> i64 {
        v["integerValue"].as_str().unwrap().parse().unwrap()
    }

    fn list_of(v: &Value) -> Vec<Value> {
        v["arrayValue"]["values"]
            .as_array()
            .cloned()
            .unwrap_or_default()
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
            device_id: None,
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

    #[test]
    fn plain_json_goes_to_firestore_and_back_unchanged() {
        let plain = json!({
            "speed": 3.5, "runs": 2, "name": "Brisk", "on": true, "zone": null,
            "steps": [{ "speed_kmh": 4.0, "kind": "walk" }], "empty": [], "map": {}
        });
        let typed = to_value(&plain);
        assert_eq!(
            typed["mapValue"]["fields"]["runs"],
            json!({ "integerValue": "2" })
        );
        assert_eq!(
            typed["mapValue"]["fields"]["speed"],
            json!({ "doubleValue": 3.5 })
        );
        assert_eq!(from_value(&typed), Some(plain));
        assert_eq!(
            from_value(&json!({ "timestampValue": "2026-01-01T00:00:00Z" })),
            None
        );
    }

    #[test]
    fn a_walk_read_back_matches_what_was_written() {
        let fields = session_fields("uid1", "dev-a", &walk(), 7);
        let doc = parse_doc(&rest_doc(
            "projects/p/databases/(default)/documents/users/uid1/sessions/c1",
            &fields,
        ))
        .unwrap();
        assert_eq!(doc.id, "c1");
        let w = walk_from_doc(&doc).unwrap();
        assert_eq!(w.cloud_id, "c1");
        assert_eq!(w.updated_ms, 7);
        assert!(!w.deleted);
        assert_eq!(w.device_id, "dev-a");
        let mut want = walk();
        // Distance and steps go up as whole numbers.
        want.distance_m = want.distance_m.round();
        want.raw_distance_m = want.raw_distance_m.round();
        want.steps = want.steps.round();
        assert_eq!(w.totals, want);
        let t = tombstone_fields("uid1", "dev-a", &Tombstone::default(), 9);
        let doc = parse_doc(&rest_doc("x/sessions/c2", &t)).unwrap();
        assert!(walk_from_doc(&doc).unwrap().deleted);
    }

    #[test]
    fn samples_come_back_from_their_chunks_in_order() {
        let mut all = samples(1300, 1_000_000);
        all[5].heart_rate = None;
        let chunks = sample_chunks("u", 1_000_000, &all);
        // The list may come back in any order.
        let docs: Vec<Doc> = chunks
            .iter()
            .enumerate()
            .rev()
            .map(|(i, f)| parse_doc(&rest_doc(&format!("x/sampleChunks/{i}"), f)).unwrap())
            .collect();
        let back = samples_from_chunks(&docs);
        assert_eq!(back.len(), 1300);
        assert_eq!(back[0].at_ms, all[0].at_ms);
        assert_eq!(back[1299].at_ms, all[1299].at_ms);
        assert_eq!(back[5].heart_rate, None, "0 is no reading");
        assert_eq!(back[6].heart_rate, all[6].heart_rate);
        assert_eq!(back[700].speed_kmh, all[700].speed_kmh);
    }

    #[test]
    fn queries_ask_only_for_changes_and_read_their_answers() {
        let q = changed_since("sessions", 1234, 50);
        let sq = &q["structuredQuery"];
        assert_eq!(sq["from"][0]["collectionId"], "sessions");
        assert_eq!(sq["where"]["fieldFilter"]["op"], "GREATER_THAN");
        assert_eq!(sq["where"]["fieldFilter"]["value"]["integerValue"], "1234");
        assert_eq!(sq["limit"], 50);
        let t = target();
        assert!(t.query_url().ends_with("/documents/users/uid_abc:runQuery"));
        assert!(t
            .chunks_url("c1")
            .ends_with("/sessions/c1/sampleChunks?pageSize=144"));
        let body = r#"[{"readTime":"x"},{"document":{"name":"a/b/sessions/s9","fields":{"updatedAtMs":{"integerValue":"5"}}}}]"#;
        let docs = parse_query(200, body).unwrap();
        assert_eq!(docs.len(), 1);
        assert_eq!((docs[0].id.as_str(), docs[0].updated_ms()), ("s9", 5));
        assert_eq!(parse_query(200, r#"[{"readTime":"x"}]"#).unwrap(), vec![]);
        assert_eq!(
            parse_query(403, r#"[{"error":{"status":"PERMISSION_DENIED"}}]"#),
            Err(ReadError::Refused {
                code: "PERMISSION_DENIED".into()
            })
        );
        assert_eq!(parse_query(429, "").unwrap_err(), ReadError::Quota);
        assert_eq!(
            parse_get(404, r#"{"error":{"code":404,"status":"NOT_FOUND"}}"#),
            Ok(None)
        );
        assert_eq!(parse_list(200, "{}").unwrap(), vec![]);
    }

    #[test]
    fn a_device_document_passes_its_rule() {
        let f = device_fields("uid1", "  Desk PC  ", 5);
        check_against_rules(&f, "isValidDevice");
        assert_eq!(f["name"], json!({ "stringValue": "Desk PC" }));
    }

    #[test]
    fn send_stops_at_the_first_failure() {
        let fake = FakeFirestore::answering(vec![Ok((200, "{}".into())), Ok((503, "{}".into()))]);
        let plan = vec![
            vec![Write::Delete { name: "a".into() }],
            vec![Write::Delete { name: "b".into() }],
            vec![Write::Delete { name: "c".into() }],
        ];
        let got = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(send(&fake, &target(), "tok", &plan));
        assert_eq!(got, Err(WriteError::Server { status: 503 }));
        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].1, "tok");
        assert!(requests[0].0.ends_with("documents:commit"));
    }
}

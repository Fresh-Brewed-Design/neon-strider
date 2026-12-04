//! Which settings DATA_HAVEN syncs (#553) and which stay on each device.
//!
//! Every key in the settings table is in exactly one list here, and
//! docs/cloud.md lists the same keys under "Settings that sync" and
//! "Settings that stay on each device". A test reads every settings key the
//! code names and fails when one is in neither list, so a new setting has to
//! be placed before it ships.
//!
//! The synced personal settings go to the profile document `users/{uid}`,
//! one field each (`SYNCED`). The per-treadmill keys (`TREADMILL_SYNCED`,
//! a prefix and the treadmill's id) go to `users/{uid}/treadmills/{id}`.

use serde_json::{json, Value};

/// How a stored value becomes its cloud field and back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Conv {
    /// `true` or `false`.
    Bool,
    /// A whole number in a range.
    Int { min: i64, max: i64 },
    /// A number in a range.
    Number { min: f64, max: f64 },
    /// Minutes stored, seconds in the cloud (the merge gap), in a minutes range.
    MinutesAsSeconds { min: i64, max: i64 },
    /// Text up to `max` characters, stored as typed.
    Text { max: usize },
    /// Text stored JSON-quoted (`"18:00"`, as the dashboard first wrote it).
    QuotedText { max: usize },
    /// One of a few words.
    Word(&'static [&'static str]),
}

/// One synced setting: its key here, its field in `users/{uid}`, and how it converts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Synced {
    pub key: &'static str,
    pub field: &'static str,
    pub conv: Conv,
}

/// The personal settings: the same on every device the user walks from.
/// The ranges match the app's own limits and the rules' (`cloud/firestore.rules`),
/// so a stored value outside them is left out instead of refusing the profile.
pub const SYNCED: &[Synced] = &[
    // DAILY_QUOTA: daily_quota.rs, 0.5 to 60 km; absent is off.
    Synced {
        key: "daily_quota_km",
        field: "dailyQuotaKm",
        conv: Conv::Number {
            min: 0.5,
            max: 60.0,
        },
    },
    // HEART_LINK's maximum heart rate: heart_rate/worker.rs, 120 to 230 bpm.
    Synced {
        key: "max_heart_rate",
        field: "maxHeartRate",
        conv: Conv::Int { min: 120, max: 230 },
    },
    // The belt reminder's intervals: maintenance.rs, 50 to 5000 km, 0 to 730 days,
    // 5 to 1000 hours. The service date and the odometer stay per treadmill.
    Synced {
        key: "maintenance_interval_km",
        field: "beltReminderKm",
        conv: Conv::Number {
            min: 50.0,
            max: 5000.0,
        },
    },
    Synced {
        key: "maintenance_interval_days",
        field: "beltReminderDays",
        conv: Conv::Int { min: 0, max: 730 },
    },
    Synced {
        key: "maintenance_basis",
        field: "beltReminderBasis",
        conv: Conv::Word(&["distance", "hours"]),
    },
    Synced {
        key: "maintenance_interval_hours",
        field: "beltReminderHours",
        conv: Conv::Number {
            min: 5.0,
            max: 1000.0,
        },
    },
    Synced {
        key: "easy_start",
        field: "easyStart",
        conv: Conv::Bool,
    },
    Synced {
        key: "easy_stop",
        field: "easyStop",
        conv: Conv::Bool,
    },
    // limits.rs session_merge_minutes, 1 to 60 minutes.
    Synced {
        key: "session_merge_threshold_minutes",
        field: "sessionMergeGapS",
        conv: Conv::MinutesAsSeconds { min: 1, max: 60 },
    },
    Synced {
        key: "stravaAutoSync",
        field: "stravaAutoSync",
        conv: Conv::Bool,
    },
    Synced {
        key: "strava_daily_rollup_enabled",
        field: "stravaDailyRollup",
        conv: Conv::Bool,
    },
    Synced {
        key: "shift_end_time",
        field: "stravaShiftEnd",
        conv: Conv::QuotedText { max: 5 },
    },
    // strava_plan.rs clean_gear_id: at most 40 characters.
    Synced {
        key: "strava_gear_id",
        field: "stravaGearId",
        conv: Conv::Text { max: 40 },
    },
    Synced {
        key: "strava_mute_mode",
        field: "stravaMuteMode",
        conv: Conv::Word(&["none", "short", "all"]),
    },
    // limits.rs strava_mute_minutes, 1 to 240.
    Synced {
        key: "strava_mute_under_minutes",
        field: "stravaMuteUnderMinutes",
        conv: Conv::Int { min: 1, max: 240 },
    },
    // strava_template.rs: 300 for titles, 2000 for the description.
    Synced {
        key: "strava_title_template",
        field: "stravaTitleTemplate",
        conv: Conv::Text { max: 300 },
    },
    Synced {
        key: "strava_rollup_title_template",
        field: "stravaRollupTitleTemplate",
        conv: Conv::Text { max: 300 },
    },
    Synced {
        key: "strava_description_template",
        field: "stravaDescriptionTemplate",
        conv: Conv::Text { max: 2000 },
    },
    // METABOLIC_BURN's body mass (#578): persistence.rs MIN_BODY_MASS_KG to
    // MAX_BODY_MASS_KG, 30 to 250 kg, the range the dashboard offers.
    Synced {
        key: "bodyMassKg",
        field: "bodyMassKg",
        conv: Conv::Number {
            min: 30.0,
            max: 250.0,
        },
    },
];

/// Per-treadmill keys that sync (`<prefix><treadmill id>`), and their
/// fields in `users/{uid}/treadmills/{id}`: the belt loop, GROUND_TRUTH's
/// points and the set START FRESH put aside, DECK_PROFILE, STRIDE_FIT and
/// the limits set in System -> Treadmill (#578, `TREADMILL_LIMITS`).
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

/// The treadmill limits' fields in the treadmill's document and how they
/// convert (#578). The ranges are the app's own (persistence.rs
/// `clamp_treadmill_ranges`) and the rules' (`cloud/firestore.rules`), so a
/// stored value outside them is left out instead of refusing the document.
pub const TREADMILL_LIMITS: &[(&str, Conv)] = &[
    // MIN_SPEED_SETTING_KMH to MAX_SPEED_SETTING_KMH, 0.1 to 25 km/h.
    (
        "minSpeedKmh",
        Conv::Number {
            min: 0.1,
            max: 25.0,
        },
    ),
    // MIN_TOP_SPEED_KMH to MAX_SPEED_SETTING_KMH, 1 to 25 km/h.
    (
        "maxSpeedKmh",
        Conv::Number {
            min: 1.0,
            max: 25.0,
        },
    ),
    // engine.rs INCLINE_LEVEL_LIMIT, levels 0 to 20.
    ("maxInclineLevel", Conv::Int { min: 0, max: 20 }),
    // MIN_TILT_MULTIPLIER to MAX_TILT_MULTIPLIER, 0.1 to 5 % a level.
    ("inclinePctPerLevel", Conv::Number { min: 0.1, max: 5.0 }),
    // MIN_INCLINE_OFFSET_PCT to MAX_INCLINE_OFFSET_PCT, -5 to 10 % at level 0.
    (
        "inclineOffsetPct",
        Conv::Number {
            min: -5.0,
            max: 10.0,
        },
    ),
];

/// How a treadmill limit's field converts, if `field` is one.
pub fn treadmill_limit(field: &str) -> Option<Conv> {
    TREADMILL_LIMITS
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, conv)| *conv)
}

/// Per-treadmill keys that stay on this device: the first-connect offer's
/// "Don't ask again", whether the step counter proved live, and DECK_GAIT's
/// walks (a stride the walks teach lands in the synced points).
pub const TREADMILL_LOCAL: &[&str] =
    &["calibrationOfferSkipped:", "deckStepsLive:", "strideTally:"];

/// Settings that never leave this device: the Strava sign-in and its
/// secrets, the device's own things (windows and the HUD, shortcuts, launch
/// at login and updates, Neural flow, LIGHTS_OUT and the desk features,
/// the saved treadmill and the heart rate sensor), Labs switches, DATA_HAVEN's
/// own bookkeeping, the safety stop, and state the app keeps for itself. The programs list syncs as programs, not
/// as this key.
pub const LOCAL: &[&str] = &[
    // Strava's sign-in and this device's own Strava state.
    "stravaClientId",
    "stravaClientSecret",
    "stravaAuth",
    "strava_auto_sync_since",
    "strava_gear_cache",
    "strava_saved_ids",
    // Windows, the HUD and shortcuts.
    "dashboard_position",
    "hud_anchor",
    "hud_idle_mode",
    "hud_minified",
    "hud_minify_hotkey",
    "hud_monitor",
    "hud_position",
    "is_pinned",
    "pinned_elements",
    "shortcuts",
    // Updates (launch at login is the OS's own setting, not a key).
    "update_auto_day",
    "update_auto_install",
    "update_dismissed",
    "update_hud_seen",
    "update_whats_new",
    // Neural flow, LIGHTS_OUT and the desk features.
    "neuralFloorPct",
    "neuralSensitivity",
    "focusStabilityEnabled",
    "lights_out_enabled",
    "calls_enabled",
    "calls_quiet_kmh",
    "desk_timers",
    "eye_break_enabled",
    "eye_break_fit_rests",
    "eye_break_minutes",
    "eye_break_pause_belt",
    "eye_break_seconds",
    "eye_break_sound",
    "presenting_hold_cards",
    "program_tones",
    "seated_enabled",
    "seated_minutes",
    "seated_program_ids",
    "walkaway_idle_enabled",
    "walkaway_idle_minutes",
    "walkaway_lock_enabled",
    "walkaway_steps_input",
    "labs_walkaway_steps",
    "weekly_summary_ack",
    "speed_drift_enabled",
    "speed_drift_every_minutes",
    "speed_drift_high_kmh",
    "speed_drift_low_kmh",
    // The saved treadmill, the safety stop (DEADMAN_SWITCH stays a choice
    // made at each treadmill) and the heart rate sensor.
    "lastDeviceId",
    // The phone's remembered treadmill name and its HARDWARE_LINK Labs switch (POCKET_DECK).
    "lastDeviceName",
    "labs_phone_link",
    "footfall_stop",
    "maintenance_last_service_ms",
    "heart_rate_sensor_id",
    "heart_rate_sensor_name",
    // The old app-wide keys the first treadmill adopts.
    "calibrationPoints",
    "deckProfile",
    // Labs switches.
    "ghost_pod_enabled",
    "ghost_pod_power",
    "labs_calibration_targets",
    "labs_data_haven",
    "labs_deck_sweep",
    "labs_typing_speed",
    "zone_incline_trim",
    // Programs: the list syncs program by program; these are this device's.
    "programs",
    "program_next_id",
    "program_last_run_id",
    "program_active_run",
    // DATA_HAVEN's own bookkeeping.
    "dataHavenLogin",
    "data_haven_backup_uid",
    "data_haven_device_id",
    "data_haven_device_name",
    "data_haven_device_pushed",
    "data_haven_history_total",
    "data_haven_items_uid",
    "data_haven_project",
    "data_haven_pull_devices",
    "data_haven_pull_programs",
    "data_haven_pull_treadmills",
    "data_haven_pull_walks",
    // The phone's BIO_FEED (#557): its switch and what waits for Health Connect.
    "bio_feed_enabled",
    "bio_feed_last",
    "bio_feed_queue",
    // The phone's THEME (#563): how each phone looks is its own.
    "phone_theme",
    // One-time markers.
    "session_averages_backfill_v1",
];

/// The cloud field for a stored value, or none when it is absent or outside
/// the range (left out rather than refused by the rules).
pub fn to_field(conv: Conv, raw: Option<&str>) -> Option<Value> {
    let raw = raw?.trim();
    let bare = raw.trim_matches('"');
    match conv {
        Conv::Bool => match bare {
            "true" => Some(json!(true)),
            "false" => Some(json!(false)),
            _ => None,
        },
        Conv::Int { min, max } => bare
            .parse::<f64>()
            .ok()
            .filter(|v| v.fract() == 0.0)
            .map(|v| v as i64)
            .filter(|v| (min..=max).contains(v))
            .map(|v| json!(v)),
        Conv::Number { min, max } => bare
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && (min..=max).contains(v))
            .map(|v| json!(v)),
        Conv::MinutesAsSeconds { min, max } => bare
            .parse::<f64>()
            .ok()
            .map(|v| v.round() as i64)
            .filter(|v| (min..=max).contains(v))
            .map(|v| json!(v * 60)),
        Conv::Text { max } => {
            (!raw.is_empty() && raw.chars().count() <= max).then(|| json!(raw.to_string()))
        }
        Conv::QuotedText { max } => {
            let text = serde_json::from_str::<String>(raw).unwrap_or_else(|_| bare.to_string());
            (!text.is_empty() && text.chars().count() <= max).then(|| json!(text))
        }
        Conv::Word(words) => words.contains(&bare).then(|| json!(bare)),
    }
}

/// The value to store for a cloud field, or none to delete the key (the
/// default). A field the rules let through always converts.
pub fn from_field(conv: Conv, v: Option<&Value>) -> Option<String> {
    let v = v?;
    match conv {
        Conv::Bool => v.as_bool().map(|b| b.to_string()),
        Conv::Int { .. } => v.as_i64().map(|i| i.to_string()),
        Conv::Number { .. } => v.as_f64().map(|f| f.to_string()),
        Conv::MinutesAsSeconds { .. } => v.as_i64().map(|s| (s / 60).to_string()),
        Conv::Text { .. } | Conv::Word(_) => v.as_str().map(str::to_string),
        Conv::QuotedText { .. } => v.as_str().and_then(|s| serde_json::to_string(s).ok()),
    }
}

/// The synced setting stored under `key`, if it is one.
pub fn synced(key: &str) -> Option<&'static Synced> {
    SYNCED.iter().find(|s| s.key == key)
}

/// `key` is a per-treadmill key that syncs.
pub fn treadmill_synced(key: &str) -> bool {
    TREADMILL_SYNCED.iter().any(|(p, _)| key.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// Every settings key the code names: `const ..KEY..: &str = "..."`, the
    /// scalar config keys, the secrets' keys and the per-treadmill prefixes
    /// (a `format!` of a word, a colon and the treadmill's id).
    fn keys_in_code() -> (BTreeSet<String>, BTreeSet<String>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        rust_files(&root.join("src"), &mut files);
        rust_files(&root.join("neon-core").join("src"), &mut files);
        let (mut keys, mut prefixes) = (BTreeSet::new(), BTreeSet::new());
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for line in text.lines() {
                let t = line.trim_start();
                let t = t
                    .strip_prefix("pub(crate) ")
                    .or_else(|| t.strip_prefix("pub(super) "))
                    .or_else(|| t.strip_prefix("pub "))
                    .unwrap_or(t);
                if let Some(rest) = t.strip_prefix("const ") {
                    let name = rest.split(':').next().unwrap_or("");
                    if name.contains("KEY") && rest.contains("&str = \"") {
                        let value = rest.split('"').nth(1).unwrap().to_string();
                        keys.insert(value);
                    }
                }
                // SCALAR_FIELDS: ("maxSpeed", |c| &mut c.max_speed),
                if t.starts_with("(\"") && t.contains("|c| &mut c.") {
                    keys.insert(t.split('"').nth(1).unwrap().to_string());
                }
                // Secret::...: Secret::Auth => "stravaAuth",
                if t.starts_with("Secret::") && t.contains("=> \"") {
                    keys.insert(t.split('"').nth(1).unwrap().to_string());
                }
                let mut rest = t;
                while let Some(at) = rest.find("format!(\"") {
                    rest = &rest[at + 9..];
                    let word: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_alphabetic())
                        .collect();
                    if rest[word.len()..].starts_with(":{") && !word.is_empty() {
                        prefixes.insert(format!("{word}:"));
                    }
                }
            }
        }
        // The tray menu's item ids, not settings.
        prefixes.remove("program:");
        // DECK_PROFILE's per-treadmill key is built from its old app-wide one,
        // and so are the treadmill limits' (`persistence::limit_key`, #578).
        prefixes.insert("deckProfile:".to_string());
        for name in crate::persistence::LIMIT_KEYS {
            prefixes.insert(format!("{name}:"));
        }
        (keys, prefixes)
    }

    fn docs() -> String {
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/cloud.md"))
            .unwrap()
    }

    /// The backquoted keys in docs/cloud.md between `heading` and the next heading.
    fn listed_in_docs(heading: &str) -> BTreeSet<String> {
        let docs = docs();
        let start = docs
            .find(heading)
            .unwrap_or_else(|| panic!("{heading} in docs/cloud.md"));
        let body = &docs[start + heading.len()..];
        let body = &body[..body.find("\n#").unwrap_or(body.len())];
        body.split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn every_setting_key_is_either_synced_or_local() {
        let (keys, prefixes) = keys_in_code();
        let synced: BTreeSet<&str> = SYNCED.iter().map(|s| s.key).collect();
        for key in &keys {
            let placed = synced.contains(key.as_str()) || LOCAL.contains(&key.as_str());
            assert!(
                placed,
                "setting {key} is in neither list: add it to SYNCED or LOCAL in data_haven/keys.rs and to docs/cloud.md"
            );
            assert!(
                !(synced.contains(key.as_str()) && LOCAL.contains(&key.as_str())),
                "{key} is in both lists"
            );
        }
        for prefix in &prefixes {
            let placed = treadmill_synced(prefix) || TREADMILL_LOCAL.contains(&prefix.as_str());
            assert!(placed, "per-treadmill key {prefix}<id> is in neither list");
        }
    }

    #[test]
    fn docs_list_the_same_keys() {
        let synced_docs = listed_in_docs("### Settings that sync");
        let local_docs = listed_in_docs("### Settings that stay on each device");
        for s in SYNCED {
            assert!(
                synced_docs.contains(s.key),
                "{} missing from docs' synced list",
                s.key
            );
            assert!(
                synced_docs.contains(s.field),
                "{} missing from docs' synced list",
                s.field
            );
        }
        for (prefix, field) in TREADMILL_SYNCED {
            assert!(
                synced_docs.contains(&format!("{prefix}<id>")),
                "{prefix}<id> missing from docs"
            );
            assert!(synced_docs.contains(*field), "{field} missing from docs");
        }
        for key in LOCAL {
            assert!(
                local_docs.contains(*key),
                "{key} missing from docs' local list"
            );
        }
        for prefix in TREADMILL_LOCAL {
            assert!(
                local_docs.contains(&format!("{prefix}<id>")),
                "{prefix}<id> missing from docs"
            );
        }
    }

    #[test]
    fn the_rules_take_every_synced_field() {
        let rules = include_str!("../../../cloud/firestore.rules");
        for s in SYNCED {
            assert!(
                rules.contains(&format!("'{}'", s.field)),
                "{} is not in the profile rule",
                s.field
            );
        }
        for (_, field) in TREADMILL_SYNCED {
            assert!(
                rules.contains(&format!("'{field}'")),
                "{field} is not in the treadmill rule"
            );
        }
        for (field, _) in TREADMILL_LIMITS {
            assert!(
                TREADMILL_SYNCED.iter().any(|(_, f)| f == field),
                "{field} has no per-treadmill key"
            );
        }
    }

    #[test]
    fn the_old_app_wide_limits_are_in_no_list() {
        // They are kept per treadmill now (#578), and `save_config` deletes them.
        for name in crate::persistence::LIMIT_KEYS {
            assert!(!LOCAL.contains(&name), "{name} is still listed as local");
            assert!(synced(name).is_none(), "{name} is listed as synced");
            assert!(treadmill_synced(&format!("{name}:AABB")));
        }
        assert!(synced("bodyMassKg").is_some());
    }

    #[test]
    fn limits_and_body_mass_convert_both_ways_and_out_of_range_ones_stay_home() {
        let limit = |f: &str| treadmill_limit(f).unwrap();
        assert_eq!(to_field(limit("maxSpeedKmh"), Some("4")), Some(json!(4.0)));
        assert_eq!(to_field(limit("maxSpeedKmh"), Some("40")), None);
        assert_eq!(
            to_field(limit("maxInclineLevel"), Some("\"12\"")),
            Some(json!(12))
        );
        assert_eq!(to_field(limit("maxInclineLevel"), Some("21")), None);
        assert_eq!(
            to_field(limit("inclineOffsetPct"), Some("-0.5")),
            Some(json!(-0.5))
        );
        assert_eq!(to_field(limit("inclinePctPerLevel"), Some("0")), None);
        assert_eq!(
            from_field(limit("maxInclineLevel"), Some(&json!(12))).as_deref(),
            Some("12")
        );
        assert!(treadmill_limit("beltLoopCm").is_none());
        let mass = synced("bodyMassKg").unwrap().conv;
        assert_eq!(to_field(mass, Some("82.5")), Some(json!(82.5)));
        assert_eq!(to_field(mass, Some("900")), None);
        assert_eq!(
            from_field(mass, Some(&json!(82.5))).as_deref(),
            Some("82.5")
        );
    }

    #[test]
    fn values_convert_both_ways_and_out_of_range_ones_stay_home() {
        let conv = |key: &str| synced(key).unwrap().conv;
        assert_eq!(
            to_field(conv("easy_start"), Some("true")),
            Some(json!(true))
        );
        assert_eq!(to_field(conv("easy_start"), Some("maybe")), None);
        assert_eq!(
            to_field(conv("max_heart_rate"), Some("190")),
            Some(json!(190))
        );
        assert_eq!(to_field(conv("max_heart_rate"), Some("300")), None);
        assert_eq!(
            to_field(conv("daily_quota_km"), Some("5.5")),
            Some(json!(5.5))
        );
        assert_eq!(to_field(conv("daily_quota_km"), None), None);
        let gap = conv("session_merge_threshold_minutes");
        assert_eq!(to_field(gap, Some("10")), Some(json!(600)));
        assert_eq!(from_field(gap, Some(&json!(600))).as_deref(), Some("10"));
        let shift = conv("shift_end_time");
        assert_eq!(to_field(shift, Some("\"17:30\"")), Some(json!("17:30")));
        assert_eq!(
            from_field(shift, Some(&json!("17:30"))).as_deref(),
            Some("\"17:30\"")
        );
        let mute = conv("strava_mute_mode");
        assert_eq!(to_field(mute, Some("short")), Some(json!("short")));
        assert_eq!(to_field(mute, Some("loud")), None);
        let title = conv("strava_title_template");
        assert_eq!(to_field(title, Some(&"x".repeat(301))), None);
        assert_eq!(
            from_field(title, Some(&json!("{km} km"))).as_deref(),
            Some("{km} km")
        );
        assert_eq!(from_field(conv("easy_stop"), None), None);
    }
}

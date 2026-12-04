//! Which Firebase project DATA_HAVEN talks to.
//!
//! The built-in project comes from build-time variables (names in
//! `.env.example`, docs/cloud.md), read when this crate compiles with
//! `option_env!`, never from the environment the app runs in. With them unset
//! the app builds and runs, and DATA_HAVEN says the built-in project is
//! missing. None of the values is a secret: each one ships inside the
//! installer, and Google treats a desktop OAuth client's secret as public.
//!
//! A project the user brings (#568) is a second `ConfigSource`: its web
//! config, pasted from the Firebase console, is read and checked here
//! (`OwnProject::parse`) and kept as a setting by the desktop. Everything
//! after the source (sign-in, token refresh, Firestore) takes a
//! `ProjectConfig` and does not care where it came from.

/// The "Desktop app" OAuth client Google sign-in uses.
#[derive(Clone, PartialEq, Eq)]
pub struct GoogleClient {
    pub client_id: String,
    pub client_secret: String,
}

/// Where a project's settings came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSource {
    /// Fresh Brewed Design's project, built into official releases.
    BuiltIn,
    /// A Firebase project of the user's own (#568), signed in to with email
    /// and password.
    Own,
}

/// One Firebase project.
#[derive(Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    pub source: ConfigSource,
    pub project_id: String,
    /// The web API key (Firebase Auth REST takes it as `?key=`).
    pub api_key: String,
    /// The Firestore database; `(default)` when none was given.
    pub database_id: String,
    /// Google sign-in's OAuth client, when the project has one.
    pub google: Option<GoogleClient>,
}

/// Firestore's name for a project's first database.
pub const DEFAULT_DATABASE: &str = "(default)";

/// The built-in project, if this build carries one.
pub fn built_in() -> Option<ProjectConfig> {
    from_values(
        ConfigSource::BuiltIn,
        option_env!("NEON_STRIDER_FIREBASE_PROJECT_ID"),
        option_env!("NEON_STRIDER_FIREBASE_API_KEY"),
        option_env!("NEON_STRIDER_FIRESTORE_DATABASE_ID"),
        option_env!("NEON_STRIDER_GOOGLE_CLIENT_ID"),
        option_env!("NEON_STRIDER_GOOGLE_CLIENT_SECRET"),
    )
}

fn value(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// A project from its values: none without a project ID and an API key; a
/// Google client only with both its ID and its secret.
pub fn from_values(
    source: ConfigSource,
    project_id: Option<&str>,
    api_key: Option<&str>,
    database_id: Option<&str>,
    client_id: Option<&str>,
    client_secret: Option<&str>,
) -> Option<ProjectConfig> {
    let google = match (value(client_id), value(client_secret)) {
        (Some(client_id), Some(client_secret)) => Some(GoogleClient {
            client_id,
            client_secret,
        }),
        _ => None,
    };
    Some(ProjectConfig {
        source,
        project_id: value(project_id)?,
        api_key: value(api_key)?,
        database_id: value(database_id).unwrap_or_else(|| DEFAULT_DATABASE.to_string()),
        google,
    })
}

/// A Firebase project of the user's own (#568): the public identifiers from
/// its web config. None is a secret: the same values ship in every web app
/// built on the project, and the rules guard the data.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct OwnProject {
    pub project_id: String,
    pub api_key: String,
    pub app_id: String,
    pub database_id: String,
}

/// Google project IDs: 6 to 30 characters, lower-case letters, digits and
/// hyphens, starting with a letter.
fn valid_project_id(id: &str) -> bool {
    (6..=30).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Google API keys are 39 characters starting with `AIza`.
fn valid_api_key(key: &str) -> bool {
    key.len() == 39
        && key.starts_with("AIza")
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A web app's ID: `1:<project number>:web:<hex>`.
fn valid_app_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split(':').collect();
    id.len() <= 100
        && parts.len() == 4
        && parts[0].chars().all(|c| c.is_ascii_digit())
        && !parts[1].is_empty()
        && parts[1].chars().all(|c| c.is_ascii_digit())
        && parts[2] == "web"
        && !parts[3].is_empty()
        && parts[3].chars().all(|c| c.is_ascii_hexdigit())
}

/// Firestore database IDs: `(default)`, or 4 to 63 lower-case letters,
/// digits and hyphens starting with a letter.
fn valid_database_id(id: &str) -> bool {
    id == DEFAULT_DATABASE
        || ((4..=63).contains(&id.len())
            && id.starts_with(|c: char| c.is_ascii_lowercase())
            && !id.ends_with('-')
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
}

/// The pasted config is at most this long: the console's snippet is under
/// 1 KB, and 8 KB takes it with comments and spacing to spare.
const MAX_CONFIG_CHARS: usize = 8 * 1024;

/// The quoted value after `name:` (or `"name":`) in a config snippet: the
/// console gives a JavaScript object (`apiKey: "..."`), a JSON file quotes
/// the names. None when it is missing.
fn snippet_value(text: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(at) = text[from..].find(name) {
        let start = from + at;
        from = start + name.len();
        // A whole name: not the end of a longer one.
        let before = text[..start].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let rest = text[from..].trim_start_matches(['"', '\'']).trim_start();
        let Some(rest) = rest.strip_prefix(':') else {
            continue;
        };
        let rest = rest.trim_start();
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' && quote != '`' {
            return None;
        }
        let body = &rest[1..];
        let end = body.find(quote)?;
        return Some(body[..end].trim().to_string());
    }
    None
}

impl OwnProject {
    /// Read and check a web config pasted from the Firebase console (Project
    /// settings, General, Your apps, the web app's `firebaseConfig`), as the
    /// JavaScript snippet or as JSON. The database is `(default)` unless the
    /// config names one (`databaseId`). The error is one sentence for the
    /// dashboard.
    pub fn parse(text: &str) -> Result<OwnProject, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Paste the web config from the Firebase console first.".to_string());
        }
        if text.chars().count() > MAX_CONFIG_CHARS {
            return Err("The config is too long to be a Firebase web config.".to_string());
        }
        let need =
            |name: &str| snippet_value(text, name).ok_or(format!("The config has no {name}."));
        let project_id = need("projectId")?;
        let api_key = need("apiKey")?;
        let app_id = need("appId")?;
        let database_id = snippet_value(text, "databaseId")
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| DEFAULT_DATABASE.to_string());
        if !valid_project_id(&project_id) {
            return Err(
                "The projectId should be 6 to 30 lower-case letters, digits or hyphens."
                    .to_string(),
            );
        }
        if !valid_api_key(&api_key) {
            return Err("The apiKey should be 39 characters starting with AIza.".to_string());
        }
        if !valid_app_id(&app_id) {
            return Err("The appId should be a web app's ID, like 1:1234:web:abc123.".to_string());
        }
        if !valid_database_id(&database_id) {
            return Err(
                "The databaseId should be (default) or lower-case letters, digits and hyphens."
                    .to_string(),
            );
        }
        Ok(OwnProject {
            project_id,
            api_key,
            app_id,
            database_id,
        })
    }

    /// As a `ProjectConfig`: email and password sign-in, no Google client.
    pub fn config(&self) -> ProjectConfig {
        ProjectConfig {
            source: ConfigSource::Own,
            project_id: self.project_id.clone(),
            api_key: self.api_key.clone(),
            database_id: self.database_id.clone(),
            google: None,
        }
    }

    /// What SHOW QR encodes for the phone to scan: the config only, never a
    /// password, a token or the email. Compact JSON with a marker the phone
    /// checks before it reads the rest.
    pub fn qr_payload(&self) -> String {
        serde_json::json!({
            "neonStrider": "firebase",
            "projectId": self.project_id,
            "apiKey": self.api_key,
            "appId": self.app_id,
            "databaseId": self.database_id,
        })
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(
        p: Option<&str>,
        k: Option<&str>,
        d: Option<&str>,
        id: Option<&str>,
        s: Option<&str>,
    ) -> Option<ProjectConfig> {
        from_values(ConfigSource::BuiltIn, p, k, d, id, s)
    }

    #[test]
    fn a_full_config_is_read_and_trimmed() {
        let c = make(
            Some(" proj "),
            Some("key"),
            Some("db1"),
            Some("cid"),
            Some("sec"),
        )
        .unwrap();
        assert_eq!(c.project_id, "proj");
        assert_eq!(c.api_key, "key");
        assert_eq!(c.database_id, "db1");
        let g = c.google.unwrap();
        assert_eq!(
            (g.client_id.as_str(), g.client_secret.as_str()),
            ("cid", "sec")
        );
    }

    #[test]
    fn an_absent_or_blank_project_or_key_means_no_config() {
        assert!(make(None, None, None, None, None).is_none());
        assert!(make(Some("p"), None, None, Some("c"), Some("s")).is_none());
        assert!(make(Some(""), Some("k"), None, None, None).is_none());
        assert!(make(Some("p"), Some("  "), None, None, None).is_none());
    }

    #[test]
    fn the_database_defaults_and_google_needs_both_halves() {
        let c = make(Some("p"), Some("k"), Some(""), Some("c"), None).unwrap();
        assert_eq!(c.database_id, DEFAULT_DATABASE);
        assert!(c.google.is_none());
        let c = make(Some("p"), Some("k"), None, None, Some("s")).unwrap();
        assert!(c.google.is_none());
    }

    #[test]
    fn a_build_without_the_variables_has_no_built_in_project() {
        // CI builds the tests without the variables.
        if option_env!("NEON_STRIDER_FIREBASE_PROJECT_ID").is_none_or(|v| v.trim().is_empty()) {
            assert!(built_in().is_none());
        }
    }

    const SNIPPET: &str = r#"// Import the functions you need from the SDKs you need
const firebaseConfig = {
  apiKey: "AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q",
  authDomain: "my-walks-1234.firebaseapp.com",
  projectId: "my-walks-1234",
  storageBucket: "my-walks-1234.firebasestorage.app",
  messagingSenderId: "123456789012",
  appId: "1:123456789012:web:0a1b2c3d4e5f6a7b",
  measurementId: "G-ABCDEFGHIJ"
};"#;

    #[test]
    fn the_consoles_snippet_and_json_both_read() {
        let p = OwnProject::parse(SNIPPET).unwrap();
        assert_eq!(p.project_id, "my-walks-1234");
        assert_eq!(p.api_key, "AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q");
        assert_eq!(p.app_id, "1:123456789012:web:0a1b2c3d4e5f6a7b");
        assert_eq!(p.database_id, DEFAULT_DATABASE);
        let json = r#"{"projectId":"my-walks-1234","apiKey":"AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q",
            "appId":"1:123456789012:web:0a1b2c3d4e5f6a7b","databaseId":"walks"}"#;
        let q = OwnProject::parse(json).unwrap();
        assert_eq!(q.database_id, "walks");
        let c = q.config();
        assert_eq!(c.source, ConfigSource::Own);
        assert!(c.google.is_none());
        // The stored setting reads back.
        let stored = serde_json::to_string(&q).unwrap();
        assert_eq!(serde_json::from_str::<OwnProject>(&stored).unwrap(), q);
    }

    #[test]
    fn a_bad_config_says_what_is_wrong_in_one_sentence() {
        let err = |t: &str| OwnProject::parse(t).unwrap_err();
        assert_eq!(
            err("  "),
            "Paste the web config from the Firebase console first."
        );
        assert_eq!(err("{ apiKey: 'x' }"), "The config has no projectId.");
        let with = |from: &str, to: &str| SNIPPET.replace(from, to);
        assert_eq!(
            err(&with("my-walks-1234\"", "My_Walks\"")),
            "The projectId should be 6 to 30 lower-case letters, digits or hyphens."
        );
        assert_eq!(
            err(&with("AIzaSyA1b2", "BIzaSyA1b2")),
            "The apiKey should be 39 characters starting with AIza."
        );
        assert_eq!(
            err(&with(":web:", ":ios:")),
            "The appId should be a web app's ID, like 1:1234:web:abc123."
        );
        assert_eq!(
            err(&format!("{SNIPPET} databaseId: \"Bad DB\"")),
            "The databaseId should be (default) or lower-case letters, digits and hyphens."
        );
        assert!(err(&"x".repeat(MAX_CONFIG_CHARS + 1)).contains("too long"));
        // A name inside a longer one is not the field.
        assert_eq!(
            err("{ myprojectId: 'abcdefg' }"),
            "The config has no projectId."
        );
    }

    #[test]
    fn the_qr_code_holds_the_config_and_nothing_secret() {
        let p = OwnProject::parse(SNIPPET).unwrap();
        let payload: serde_json::Value = serde_json::from_str(&p.qr_payload()).unwrap();
        let keys: Vec<&String> = payload.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            ["apiKey", "appId", "databaseId", "neonStrider", "projectId"]
        );
        let text = p.qr_payload().to_lowercase();
        for secret in ["password", "token", "refresh", "email", "secret"] {
            assert!(!text.contains(secret), "{secret}");
        }
    }
}

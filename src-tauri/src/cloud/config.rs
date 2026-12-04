//! Which Firebase project DATA_HAVEN talks to.
//!
//! The built-in project comes from build-time variables (names in
//! `.env.example`, docs/cloud.md), read when this crate compiles with
//! `option_env!`, never from the environment the app runs in. With them unset
//! the app builds and runs, and DATA_HAVEN says the built-in project is
//! missing. None of the values is a secret: each one ships inside the
//! installer, and Google treats a desktop OAuth client's secret as public.
//!
//! A project the user brings (#568) is a second `ConfigSource`; everything
//! after the source (sign-in, token refresh) takes a `ProjectConfig` and does
//! not care where it came from.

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
}

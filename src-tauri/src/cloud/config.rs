//! Which Firebase project DATA_HAVEN talks to: neon-core's
//! `cloud::config`, plus the built-in project this crate was built with.
//!
//! The built-in project comes from build-time variables (names in
//! `.env.example`, docs/cloud.md), read when this crate compiles with
//! `option_env!` (`build.rs` passes them on), never from the environment the
//! app runs in. With them unset the app builds and runs, and DATA_HAVEN says
//! the built-in project is missing.

pub use neon_core::cloud::config::*;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_without_the_variables_has_no_built_in_project() {
        // CI builds the tests without the variables.
        if option_env!("NEON_STRIDER_FIREBASE_PROJECT_ID").is_none_or(|v| v.trim().is_empty()) {
            assert!(built_in().is_none());
        }
    }
}

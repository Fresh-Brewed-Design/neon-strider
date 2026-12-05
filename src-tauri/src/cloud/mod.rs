//! DATA_HAVEN's cloud account. The parts the phone shares (which project,
//! Firebase Auth REST, Firestore's documents and REST calls, the walks pull)
//! are neon-core's `cloud` (#567), re-exported here under their old paths.
//! This crate adds the desktop-only parts: the built-in project from this
//! crate's build-time variables (`config::built_in`), the PKCE pieces of a
//! browser sign-in (`pkce`), Google's OAuth endpoints for an installed app
//! (`google`) and TEST (`check`). The sync's plan for programs and settings
//! (`items`) is neon-core's, shared with the phone.
//!
//! Nothing here touches Tauri, a window or an OS API: the desktop's
//! `data_haven.rs` opens the browser, catches the loopback callback and keeps
//! the refresh token in the credential store.

pub use neon_core::cloud::{
    device_name, error_code, firebase, firestore, http_client, items, AuthError, Login, Service,
    MAX_DEVICE_NAME_CHARS,
};

pub mod check;
pub mod config;
pub mod google;
pub mod pkce;

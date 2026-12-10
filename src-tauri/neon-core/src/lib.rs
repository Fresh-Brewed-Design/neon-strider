//! Neon Strider's core: what drives the belt, with no desktop or Bluetooth
//! code, so the desktop app and the Android app share one implementation.
//!
//! It holds the FitShow protocol, the engine and its state, programs,
//! calibration, heart rate decoding, the session lifecycle and the database.
//! The desktop crate (`src-tauri`) adds its windows, tray, HUD, input hooks,
//! `platform/` and the Bluetooth transport, and re-exports these modules
//! under their old paths. The deck is reached only through bytes: the
//! desktop's `bluetooth::DeckLink` writes the engine's packets and feeds its
//! notifications back; the Android app does the same through [`ffi`]
//! (`uniffi` feature).

pub mod calibration;
pub mod climb;
// DATA_HAVEN's cloud account, shared with the desktop (#567).
pub mod cloud;
pub mod deck_profile;
pub mod easy_start;
pub mod easy_stop;
pub mod engine;
#[cfg(feature = "uniffi")]
pub mod ffi;
pub mod footfall;
pub mod footfall_stop;
pub mod heart_rate;
pub mod link;
pub mod maintenance;
pub mod neural;
pub mod persistence;
// The phone's deck and link plan: the Android library's (`uniffi`) and the
// tests' (`sim.rs` drives it); the desktop app never uses it.
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket;
// The phone's DATA_HAVEN (#556) and BIO_FEED (#557), on the same terms.
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket_haven;
// The phone's GROUND_TRUTH (#561), on the same terms.
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket_calibration;
// The phone's THEME setting (#563), on the same terms.
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket_theme;
// The phone's HEART_LINK (#581), on the same terms.
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket_heart;
// The phone's Strava (#582), on the same terms.
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket_strava;
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket_walks;
// The phone's update check (#562), on the same terms.
#[cfg(any(feature = "uniffi", feature = "test-support", test))]
pub mod pocket_update;
pub mod profile_sweep;
pub mod program_tally;
pub mod programs;
pub mod protocol;
pub mod quiet;
pub mod release;
pub mod speed_drift;
pub mod strava_oauth;
pub mod strava_plan;
pub mod strava_status;
pub mod strava_template;
pub mod traffic;
pub mod trim_tail;
pub mod typing_speed;
pub mod util;

// The Kotlin bindings' scaffolding, for `ffi` (Android only).
#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

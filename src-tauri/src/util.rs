//! Small shared helpers: the wall clock and duration text (from neon-core),
//! and running blocking work off the async runtime.

pub use neon_core::util::*;

/// Run blocking work (SQLite, files, a listener) off the async runtime.
pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

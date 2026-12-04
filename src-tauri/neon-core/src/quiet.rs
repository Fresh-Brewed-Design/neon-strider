//! Whether the belt is held at the quiet speed, for a call or by Quiet now.
//! The desktop's call machine (`snapshot/calls.rs`) publishes it; Neural flow
//! and speed drift defer to it.

use std::sync::atomic::{AtomicBool, Ordering};

static QUIET_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Publish whether the belt is held quiet.
pub fn set_active(on: bool) {
    QUIET_ACTIVE.store(on, Ordering::Relaxed);
}

/// The belt is held at the quiet speed, for a call or by Quiet now.
pub fn active() -> bool {
    QUIET_ACTIVE.load(Ordering::Relaxed)
}

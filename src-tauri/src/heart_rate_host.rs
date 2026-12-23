//! HEART_LINK's desktop half: the decoder, zones and snapshot types are
//! neon-core's `heart_rate`, re-exported here; this adds the link errors in
//! the OS's words and `heart_rate/worker.rs`, which owns the setting, the scan
//! and the link, kept apart from the treadmill's.
//!
//! It only reads. Nothing here sends to the treadmill, so a heart rate can
//! never start or move the belt.

pub use neon_core::heart_rate::*;

#[path = "heart_rate/worker.rs"]
mod worker;

pub use worker::{
    current_bpm, forget_sensor, init, max_heart_rate, pick_sensor, scan, set_max_heart_rate,
    snapshot, spawn,
};

/// The step of making the link that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Find,
    Connect,
    DiscoverServices,
    Subscribe,
}

impl Step {
    /// The step's name in the log.
    pub fn name(self) -> &'static str {
        match self {
            Step::Find => "find",
            Step::Connect => "connect",
            Step::DiscoverServices => "discover services",
            Step::Subscribe => "subscribe",
        }
    }
}

/// A failed step, in plain English.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The sensor is not broadcasting yet: not a fault, and the retry links it.
    pub waiting: bool,
    /// The sentence the status shows.
    pub message: String,
    /// The log line: the step and the plain reason.
    pub log: String,
}

/// Turn a btleplug error from `step` into a [`Failure`]. A picked sensor that
/// cannot be found or connected is a watch that is not broadcasting, so that
/// is `waiting`; Bluetooth being off or missing, or a sensor that links but
/// will not share heart rate, is a real fault. Pure.
pub fn describe_failure(step: Step, raw: &str) -> Failure {
    use crate::link::LinkErrorKind as K;
    let described = crate::link::describe(raw);
    let (waiting, message, reason) = match described.kind {
        K::AdapterOff | K::AdapterMissing | K::Permission => {
            (false, described.message, "Bluetooth is not available")
        }
        _ if raw.to_lowercase().contains(NO_MEASUREMENT) => (
            false,
            "The device you picked has no heart rate measurement. Pick a different sensor."
                .to_string(),
            "the device has no heart rate measurement",
        ),
        kind => match step {
            Step::Find if kind == K::NotFound => (
                true,
                WAITING_MESSAGE.to_string(),
                "the sensor is not broadcasting",
            ),
            Step::Find => (
                false,
                "Could not scan for the heart rate sensor. Try again.".to_string(),
                "the scan failed",
            ),
            // Still waiting, not a fault: a strap that wants pairing links
            // once it is paired (`worker::connect` pairs on the next try).
            Step::Connect => (
                true,
                REFUSED_MESSAGE.to_string(),
                "the sensor did not accept the connection",
            ),
            Step::DiscoverServices => (
                false,
                format!("Could not read the sensor's services. {PAIR_HINT}"),
                "the sensor's services could not be read",
            ),
            Step::Subscribe => (
                false,
                format!("Could not start readings from the sensor. {PAIR_HINT}"),
                "the sensor would not start sending readings",
            ),
        },
    };
    Failure {
        waiting,
        message,
        log: format!("{} failed: {reason} ({raw})", step.name()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sensor_that_is_not_broadcasting_is_waiting_not_a_fault() {
        let missing = describe_failure(Step::Find, NOT_FOUND);
        assert!(missing.waiting);
        assert_eq!(missing.message, WAITING_MESSAGE);
        assert!(missing.log.starts_with("find failed: "));
        for raw in [
            "Not connected",
            "Device not found",
            "timed out",
            "Other error: x",
        ] {
            let f = describe_failure(Step::Connect, raw);
            assert!(f.waiting, "{raw}");
            assert_eq!(f.message, REFUSED_MESSAGE);
            assert!(f.log.starts_with("connect failed: "));
            assert!(f.log.contains(raw));
        }
        assert!(!status_label(HeartStatus::Waiting).contains("FAULT"));
    }

    #[test]
    fn bluetooth_problems_are_real_faults_at_every_step() {
        for step in [
            Step::Find,
            Step::Connect,
            Step::DiscoverServices,
            Step::Subscribe,
        ] {
            let off = describe_failure(step, "The Bluetooth radio is powered off");
            assert!(!off.waiting);
            let words = crate::platform::WORDS;
            assert_eq!(
                off.message,
                format!("Bluetooth is off. Turn on Bluetooth in {}.", words.settings)
            );
            let none = describe_failure(step, "No Bluetooth adapters found");
            assert!(!none.waiting);
            assert_eq!(
                none.message,
                format!("No Bluetooth adapter found on your {}.", words.computer)
            );
            assert!(none.log.starts_with(&format!("{} failed: ", step.name())));
        }
    }

    #[test]
    fn a_linked_sensor_that_will_not_share_heart_rate_is_a_fault() {
        let services = describe_failure(Step::DiscoverServices, "Other error: gatt");
        assert!(!services.waiting);
        assert!(services.message.contains("services"));
        assert!(services.log.starts_with("discover services failed: "));
        let sub = describe_failure(Step::Subscribe, "Other error: gatt");
        assert!(!sub.waiting);
        assert!(sub.log.starts_with("subscribe failed: "));
        let none = describe_failure(Step::DiscoverServices, NO_MEASUREMENT);
        assert!(!none.waiting);
        assert!(none.message.contains("no heart rate measurement"));
        let scan = describe_failure(Step::Find, "Other error: scan");
        assert!(!scan.waiting);
    }

    #[test]
    fn messages_are_short_and_have_no_dashes() {
        let msgs = [
            WAITING_MESSAGE.to_string(),
            describe_failure(Step::Connect, "x").message,
            describe_failure(Step::Find, "Other error: x").message,
            describe_failure(Step::DiscoverServices, "x").message,
            describe_failure(Step::Subscribe, "x").message,
            describe_failure(Step::Subscribe, NO_MEASUREMENT).message,
            zone_band(130.0, 150.0, Some(120)).message,
            zone_band(130.0, 150.0, Some(140)).message,
            zone_band(130.0, 150.0, Some(160)).message,
            zone_band(130.0, 150.0, None).message,
            zone_band(130.0, 150.0, Some(140)).settling(90).message,
            zone_band(130.0, 150.0, Some(120)).climbing().message,
        ];
        for m in msgs {
            assert!(!m.contains('\u{2014}') && !m.contains('\u{2013}'), "{m}");
            assert!(m.len() < 120, "{m}");
        }
    }
}

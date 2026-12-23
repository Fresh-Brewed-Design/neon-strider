//! HEART_LINK: read a heart rate from a standard Bluetooth heart rate sensor,
//! such as a Garmin watch with Broadcast Heart Rate on (roadmap #78).
//!
//! The sensor serves the Heart Rate service (0x180D) and notifies Heart Rate
//! Measurement (0x2A37). This file is the pure part: the measurement decoder,
//! the status text, the zones and the snapshot types. The desktop's
//! `heart_rate` adds its link errors and `heart_rate/worker.rs`, which owns
//! the setting, the scan and the link, kept apart from the treadmill's.
//!
//! Each second of a walk saves the fresh reading with its sample
//! (`current_bpm`), and the session row keeps the average and maximum.
//!
//! The PULSE_RATE spark chart reads `history` (`heart_rate/history.rs`): a
//! rolling 10 minutes of readings, and `zone`, the running step's heart rate
//! zone in bpm. VELOCITY's speed trace (`speed_trace.rs`) reuses the same
//! window for the belt's speed.
//!
//! It only reads. Nothing here sends to the treadmill, so a heart rate can
//! never start or move the belt.

#[path = "heart_rate/history.rs"]
pub mod history;

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Used for zones until the user sets their own: 220 minus age for a
/// 30-year-old, the common estimate, so zones are near right before it is set.
pub const DEFAULT_MAX_BPM: u16 = 190;

/// Heart Rate service.
pub const HR_SERVICE: u16 = 0x180D;
/// Heart Rate Measurement (notify).
pub const HR_MEASUREMENT: u16 = 0x2A37;

/// Flags bit 0: the value is a u16 rather than a u8.
const FLAG_U16: u8 = 0x01;
/// Flags bits 1 and 2: sensor contact. `0b10` is "supported, no contact".
const CONTACT_MASK: u8 = 0x06;
const CONTACT_LOST: u8 = 0x04;

/// Settings key: the picked sensor's id (none or empty: no sensor, the
/// feature off). The desktop's and the phone's, each kept on its device.
pub const KEY_SENSOR_ID: &str = "heart_rate_sensor_id";
/// Settings key: the picked sensor's name, as its scan gave it.
pub const KEY_SENSOR_NAME: &str = "heart_rate_sensor_name";
/// Settings key: the maximum heart rate zones are a percentage of. Synced
/// with the profile (`maxHeartRate`), so the phone takes the PC's.
pub const KEY_MAX_BPM: &str = "max_heart_rate";

/// A maximum heart rate outside 120 to 230 bpm is a typing slip: 220 minus
/// age gives about 120 at 100 years old, and measured maxima above 230 are
/// almost unheard of. HeartRateSection reads the range from `SettingLimits`.
pub const MIN_MAX_BPM: u16 = 120;
pub const MAX_MAX_BPM: u16 = 230;

/// A maximum heart rate in the range above.
pub fn valid_max(bpm: u16) -> bool {
    (MIN_MAX_BPM..=MAX_MAX_BPM).contains(&bpm)
}

/// How long the picker's scan listens: a sensor advertises about once a
/// second, and the treadmill scan uses the same 5 s.
pub const SCAN_TIME: Duration = Duration::from_secs(5);
/// How long a connect attempt looks for the picked sensor. Short, since it
/// holds the shared scan and a treadmill reconnect waits behind it.
pub const FIND_TIME: Duration = Duration::from_secs(5);
/// The first retry after a failure, doubling on each failure after that.
pub const RETRY_FIRST: Duration = Duration::from_secs(10);
/// The longest wait between attempts: a watch that is not broadcasting
/// (most of the day) costs one 5 s scan a minute, and one switched on
/// mid-walk links within about a minute.
pub const RETRY_MAX: Duration = Duration::from_secs(60);
/// A reading older than this no longer shows: sensors send about once a
/// second, so six missed readings mean the watch stopped broadcasting.
pub const STALE_AFTER: Duration = Duration::from_secs(6);
/// A sensor name is cut to this long, so a device can't put a huge string
/// in the settings store; real names are under 30 characters.
pub const NAME_MAX: usize = 100;
/// The name of a sensor that advertises none.
pub const UNNAMED: &str = "Heart rate sensor";

/// The wait before the next attempt after `failures` failures in a row.
pub fn retry_after(failures: u32) -> Duration {
    // Six doublings of 10 s pass `RETRY_MAX`; the cap only stops the overflow.
    let doublings = failures.saturating_sub(1).min(6);
    (RETRY_FIRST * 2u32.pow(doublings)).min(RETRY_MAX)
}

/// A sensor's name as kept: trimmed, cut to [`NAME_MAX`], or [`UNNAMED`].
pub fn sensor_name(raw: &str) -> String {
    let name: String = raw.trim().chars().take(NAME_MAX).collect();
    if name.is_empty() {
        UNNAMED.to_string()
    } else {
        name
    }
}

/// Readings outside this are noise (a u8 can say 255).
/// Above any measured human maximum; 251 to 255 is a sensor glitch.
const MAX_BPM: u16 = 250;

/// The beats per minute in one Heart Rate Measurement, or `None` when the
/// packet is short, the sensor says it has no skin contact, or the value is
/// 0 or implausible.
pub fn parse_measurement(bytes: &[u8]) -> Option<u16> {
    let flags = *bytes.first()?;
    if flags & CONTACT_MASK == CONTACT_LOST {
        return None;
    }
    let bpm = if flags & FLAG_U16 != 0 {
        u16::from_le_bytes([*bytes.get(1)?, *bytes.get(2)?])
    } else {
        u16::from(*bytes.get(1)?)
    };
    (1..=MAX_BPM).contains(&bpm).then_some(bpm)
}

/// A sensor from a scan, or the one picked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct HeartRateSensor {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ts_rs::TS)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum HeartStatus {
    /// No sensor picked (the default).
    #[default]
    Off,
    /// A sensor is picked and the link is being made.
    Searching,
    /// A sensor is picked but not broadcasting yet (a watch outside an
    /// activity); the retry links it as soon as it starts.
    Waiting,
    /// Linked and subscribed.
    Connected,
    /// A real failure, such as Bluetooth off or the adapter missing.
    Error,
}

/// The heart rate link as the windows see it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct HeartRateSnapshot {
    /// The picked sensor; none means the feature is off.
    pub sensor: Option<HeartRateSensor>,
    pub status: HeartStatus,
    /// The deck-voice word for the status (`HEART_LINK // LINKED`).
    pub label: String,
    /// One plain sentence for the status.
    pub message: String,
    /// Beats per minute now; none while there is no fresh reading.
    pub bpm: Option<u32>,
    /// The PULSE_RATE chart: the last 10 minutes, one point per 5 s, oldest
    /// first, always a full window; `None` is a step with no reading. Empty
    /// while no sensor is picked, so there is no chart.
    pub history: Vec<Option<u32>>,
    /// The running program step's heart rate zone, for the chart's band;
    /// none without a walking step that has a zone.
    pub zone: Option<ZoneBand>,
    /// The running cool-down step's pulse target (#233); none without a
    /// walking step that ends on heart rate.
    pub cool_down: Option<PulseTarget>,
    /// A scan is running.
    pub scanning: bool,
    /// What the last scan found.
    pub found: Vec<HeartRateSensor>,
    /// The maximum heart rate (bpm) that program zones are a percentage of.
    pub max_bpm: u32,
    /// False while `max_bpm` is still the default estimate.
    pub max_bpm_set: bool,
}

/// A heart rate zone in beats per minute, and where the pulse sits in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct ZoneBand {
    pub low_bpm: u32,
    pub high_bpm: u32,
    /// Under, in or over the zone; none without a fresh reading.
    pub position: Option<ZonePosition>,
    /// The deck-voice word for the position (`ZONE // LOCKED`).
    pub label: String,
    /// One plain sentence for the position.
    pub message: String,
    /// Seconds the step still waits for the pulse to settle before the zone
    /// trims the belt (`programs::ZONE_SETTLE_MIN`); none once it trims.
    pub settle_s: Option<u32>,
}

impl ZoneBand {
    /// The band while the step waits `left_s` more seconds for the pulse to
    /// settle: a reading shows `ZONE // SETTLING` (its position still
    /// colours it), and no reading stays `ZONE // WAIT`.
    pub fn settling(mut self, left_s: u32) -> Self {
        self.settle_s = Some(left_s);
        if self.position.is_some() {
            self.label = "ZONE // SETTLING".to_string();
            self.message = "Heart rate is settling before the zone trims.".to_string();
        }
        self
    }

    /// The band while a full-reach zone step's minutes wait for the pulse to
    /// get there (`programs::ZONE_CLIMB_MAX`): the sentence says why the
    /// step's countdown stands still.
    pub fn climbing(mut self) -> Self {
        self.message =
            "The program step's minutes start when heart rate reaches the zone.".to_string();
        self
    }
}

/// Where the pulse is against a heart rate zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub enum ZonePosition {
    Under,
    In,
    Over,
}

/// The zone `low`..=`high` (bpm, as the program's trim computes them) with
/// the reading `bpm` placed against it. The same rule as the trim: above
/// `high` is over, below `low` is under, so the HUD and the belt agree. The
/// whole bpm shown are the first and last readings that count as in (low
/// rounded up, high rounded down), so the range on screen matches. Pure.
pub fn zone_band(low: f32, high: f32, bpm: Option<u32>) -> ZoneBand {
    let position = bpm.map(|b| {
        let b = b as f32;
        if b > high {
            ZonePosition::Over
        } else if b < low {
            ZonePosition::Under
        } else {
            ZonePosition::In
        }
    });
    let (label, message) = match position {
        Some(ZonePosition::Under) => ("ZONE // UNDER", "Heart rate is below the zone."),
        Some(ZonePosition::In) => ("ZONE // LOCKED", "Heart rate is in the zone."),
        Some(ZonePosition::Over) => ("ZONE // OVER", "Heart rate is above the zone."),
        None => ("ZONE // WAIT", "Waiting for a heart rate reading."),
    };
    ZoneBand {
        low_bpm: low.ceil() as u32,
        high_bpm: high.floor() as u32,
        position,
        label: label.to_string(),
        message: message.to_string(),
        settle_s: None,
    }
}

/// A cool-down step's pulse target in beats per minute, and where the pulse
/// sits against it (#233).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../src/ipc/bindings/")]
pub struct PulseTarget {
    /// The step ends once the pulse stays at or under this.
    pub target_bpm: u32,
    /// The reading is at or under the target; none without a fresh reading.
    pub down: Option<bool>,
    /// The deck-voice word for where the pulse is (`PULSE // HIGH`,
    /// `PULSE // LOW 18 s`).
    pub label: String,
    /// One plain sentence for it.
    pub message: String,
    /// Seconds the pulse must still stay down (`programs::PULSE_END_HOLD`);
    /// none once it has, or while it isn't down.
    pub hold_s: Option<u32>,
}

/// The cool-down target `target` (whole bpm) with the reading `bpm` placed
/// against it: at or under is down, the same rule that ends the step.
/// `hold_s` is how long the pulse must still stay down, as the program
/// counts it. Pure.
pub fn pulse_target(target: u32, bpm: Option<u32>, hold_s: Option<u32>) -> PulseTarget {
    let down = bpm.map(|b| b <= target);
    let (label, message, hold_s) = match (down, hold_s) {
        (None, _) => (
            "PULSE // WAIT".to_string(),
            "With no heart rate reading, the cool-down step ends on its minutes.".to_string(),
            None,
        ),
        (Some(false), _) => (
            "PULSE // HIGH".to_string(),
            "The cool-down step walks on until heart rate drops to the pulse target.".to_string(),
            None,
        ),
        // The seconds left of the hold, counting down (`PULSE // LOW 18 s`).
        (Some(true), Some(left)) => (
            format!("PULSE // LOW {left}\u{a0}s"),
            hold_message(),
            Some(left),
        ),
        (Some(true), None) => (
            "PULSE // CLEAR".to_string(),
            "Heart rate is down, so the cool-down step ends on its minutes.".to_string(),
            None,
        ),
    };
    PulseTarget {
        target_bpm: target,
        down,
        label,
        message,
        hold_s,
    }
}

/// The sentence while the pulse is down but not yet for the whole hold.
fn hold_message() -> String {
    let hold = crate::programs::PULSE_END_HOLD.as_secs();
    format!("Heart rate is at the pulse target and needs to hold there for {hold} s.")
}

/// Shown while a picked sensor does not answer. A Garmin watch only
/// broadcasts during an activity or with Broadcast Heart Rate on.
pub const WAITING_MESSAGE: &str =
    "Waiting for heart rate. On a Garmin watch, start an activity or turn on Broadcast Heart Rate.";

/// Shown while a sensor that the scan sees will not take the link. A
/// Garmin HRM 600 links only with a device it is paired with, so outside
/// pairing mode it turns away a PC that has never paired with it; the
/// desktop pairs on the next try (`platform::ble_pair`).
pub const REFUSED_MESSAGE: &str = "The sensor would not link. On a Garmin HRM 600, hold its button until it flashes purple to pair it.";
/// How to pair a Garmin HRM 600: the last sentence of every refusal.
pub const PAIR_HINT: &str =
    "On a Garmin HRM 600, hold its button until it flashes purple to pair it.";

/// The raw reason when a linked device has no heart rate measurement.
pub const NO_MEASUREMENT: &str = "no heart rate measurement";
/// The raw reason when the picked sensor is not in range.
pub const NOT_FOUND: &str = "sensor not found";

/// The status word, in the deck's voice.
pub fn status_label(status: HeartStatus) -> &'static str {
    match status {
        HeartStatus::Off => "NO_CARRIER",
        HeartStatus::Searching => "SEEKING",
        HeartStatus::Waiting => "WAITING",
        HeartStatus::Connected => "LINKED",
        HeartStatus::Error => "FAULT",
    }
}

/// The sentence for a status; `error` is the reason when it failed or
/// waits for something other than a broadcast, and
/// `reading` says whether a fresh reading is arriving.
pub fn status_message(status: HeartStatus, error: Option<&str>, reading: bool) -> String {
    match status {
        HeartStatus::Off => {
            "Scan for a heart rate sensor and pick your watch to show heart rate.".to_string()
        }
        HeartStatus::Searching => {
            "Looking for the heart rate sensor. On a watch, switch on Broadcast Heart Rate."
                .to_string()
        }
        HeartStatus::Waiting => error.unwrap_or(WAITING_MESSAGE).to_string(),
        HeartStatus::Connected if reading => "Reading heart rate from the sensor.".to_string(),
        HeartStatus::Connected => {
            "Linked to the heart rate sensor, waiting for a reading.".to_string()
        }
        HeartStatus::Error => error.unwrap_or("The heart rate link stopped.").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_maximum_heart_rate_is_120_to_230_bpm() {
        assert!(valid_max(DEFAULT_MAX_BPM));
        for bpm in [120, 185, 230] {
            assert!(valid_max(bpm), "{}", bpm);
        }
        for bpm in [0, 119, 231, 300] {
            assert!(!valid_max(bpm), "{}", bpm);
        }
    }

    #[test]
    fn retries_back_off_to_a_minute() {
        assert_eq!(retry_after(0), Duration::from_secs(10));
        assert_eq!(retry_after(1), Duration::from_secs(10));
        assert_eq!(retry_after(2), Duration::from_secs(20));
        assert_eq!(retry_after(3), Duration::from_secs(40));
        assert_eq!(retry_after(4), RETRY_MAX);
        assert_eq!(retry_after(u32::MAX), RETRY_MAX);
    }

    #[test]
    fn a_sensor_name_is_trimmed_cut_or_named() {
        assert_eq!(sensor_name("  Forerunner 265 "), "Forerunner 265");
        assert_eq!(sensor_name(""), UNNAMED);
        assert_eq!(sensor_name(&"x".repeat(300)).len(), NAME_MAX);
    }

    #[test]
    fn reads_a_u8_value() {
        assert_eq!(parse_measurement(&[0x00, 72]), Some(72));
    }

    #[test]
    fn reads_a_u16_value_little_endian() {
        assert_eq!(parse_measurement(&[0x01, 0x2C, 0x00]), Some(44));
        assert_eq!(parse_measurement(&[0x01, 0xB4, 0x00]), Some(180));
    }

    #[test]
    fn ignores_the_fields_after_the_value() {
        // Energy expended (bit 3) and an RR interval (bit 4) follow.
        assert_eq!(
            parse_measurement(&[0x18, 95, 0x10, 0x00, 0x20, 0x03]),
            Some(95)
        );
    }

    #[test]
    fn short_packets_read_nothing() {
        assert_eq!(parse_measurement(&[]), None);
        assert_eq!(parse_measurement(&[0x00]), None);
        assert_eq!(parse_measurement(&[0x01, 0x50]), None);
    }

    #[test]
    fn no_skin_contact_reads_nothing() {
        // Contact supported but not detected: the value is stale.
        assert_eq!(parse_measurement(&[0x04, 70]), None);
        // Contact detected, or not supported, reads.
        assert_eq!(parse_measurement(&[0x06, 70]), Some(70));
        assert_eq!(parse_measurement(&[0x02, 70]), Some(70));
    }

    #[test]
    fn zero_and_implausible_values_read_nothing() {
        assert_eq!(parse_measurement(&[0x00, 0]), None);
        assert_eq!(parse_measurement(&[0x00, 255]), None);
        assert_eq!(parse_measurement(&[0x01, 0xE8, 0x03]), None);
    }

    #[test]
    fn off_is_the_default() {
        let s = HeartRateSnapshot::default();
        assert_eq!(s.status, HeartStatus::Off);
        assert!(s.sensor.is_none() && s.bpm.is_none());
    }

    #[test]
    fn every_status_has_a_label_and_a_sentence() {
        for s in [
            HeartStatus::Off,
            HeartStatus::Searching,
            HeartStatus::Waiting,
            HeartStatus::Connected,
            HeartStatus::Error,
        ] {
            assert!(!status_label(s).is_empty());
            assert!(!status_message(s, None, true).is_empty());
        }
        assert_eq!(
            status_message(HeartStatus::Error, Some("No adapter"), false),
            "No adapter"
        );
        assert_eq!(
            status_message(HeartStatus::Waiting, None, false),
            WAITING_MESSAGE
        );
        assert_eq!(
            status_message(HeartStatus::Waiting, Some(REFUSED_MESSAGE), false),
            REFUSED_MESSAGE
        );
        assert!(REFUSED_MESSAGE.ends_with(PAIR_HINT));
        assert!(!REFUSED_MESSAGE.contains('\u{2014}') && !REFUSED_MESSAGE.contains('\u{2013}'));
    }

    #[test]
    fn a_reading_sits_under_in_or_over_the_zone() {
        let band = |bpm| zone_band(133.0, 152.0, bpm);
        let under = band(Some(132));
        assert_eq!(under.position, Some(ZonePosition::Under));
        assert_eq!(under.label, "ZONE // UNDER");
        // The bounds themselves are in the zone.
        assert_eq!(band(Some(133)).position, Some(ZonePosition::In));
        assert_eq!(band(Some(152)).position, Some(ZonePosition::In));
        assert_eq!(band(Some(142)).label, "ZONE // LOCKED");
        let over = band(Some(153));
        assert_eq!(over.position, Some(ZonePosition::Over));
        assert_eq!(over.label, "ZONE // OVER");
        // No reading: the zone still shows, with no position.
        let none = band(None);
        assert_eq!(none.position, None);
        assert_eq!((none.low_bpm, none.high_bpm), (133, 152));
        assert_eq!(none.label, "ZONE // WAIT");
    }

    #[test]
    fn the_range_shown_is_the_readings_that_count_as_in() {
        // 85 to 95 % of 190 is 161.5 to 180.5: the screen says 162 to 180,
        // and 161 and 181 are outside it.
        let b = zone_band(161.5, 180.5, Some(161));
        assert_eq!(b.position, Some(ZonePosition::Under));
        assert_eq!((b.low_bpm, b.high_bpm), (162, 180));
        assert_eq!(
            zone_band(161.5, 180.5, Some(162)).position,
            Some(ZonePosition::In)
        );
        assert_eq!(
            zone_band(161.5, 180.5, Some(180)).position,
            Some(ZonePosition::In)
        );
        assert_eq!(
            zone_band(161.5, 180.5, Some(181)).position,
            Some(ZonePosition::Over)
        );
    }

    #[test]
    fn a_settling_zone_says_so_and_keeps_its_position() {
        let b = zone_band(130.0, 150.0, Some(120)).settling(75);
        assert_eq!(b.settle_s, Some(75));
        assert_eq!(b.position, Some(ZonePosition::Under));
        assert_eq!(b.label, "ZONE // SETTLING");
        // Without a reading it still waits for one.
        let b = zone_band(130.0, 150.0, None).settling(75);
        assert_eq!((b.label.as_str(), b.settle_s), ("ZONE // WAIT", Some(75)));
        assert_eq!(zone_band(130.0, 150.0, Some(140)).settle_s, None);
    }

    #[test]
    fn a_cool_down_target_places_the_pulse_at_or_under_it() {
        let wait = pulse_target(114, None, Some(30));
        assert_eq!(
            (wait.down, wait.label.as_str(), wait.hold_s),
            (None, "PULSE // WAIT", None)
        );
        let high = pulse_target(114, Some(115), Some(30));
        assert_eq!(
            (high.down, high.label.as_str()),
            (Some(false), "PULSE // HIGH")
        );
        // At the target counts as down, so the number shown is the one to reach.
        let holding = pulse_target(114, Some(114), Some(12));
        assert_eq!(
            (holding.down, holding.label.as_str(), holding.hold_s),
            (Some(true), "PULSE // LOW 12\u{a0}s", Some(12))
        );
        let clear = pulse_target(114, Some(100), None);
        assert_eq!(
            (clear.down, clear.label.as_str()),
            (Some(true), "PULSE // CLEAR")
        );
    }
}

//! HEART_LINK on the phone (#581): the plan for the heart rate sensor's link,
//! beside the treadmill's in `pocket.rs`.
//!
//! The Android app owns the radio: it scans for the Heart Rate service
//! (0x180D), finds the picked sensor, connects, subscribes to Heart Rate
//! Measurement (0x2A37) and hands each notification over. Everything that
//! decides is here and in `heart_rate.rs`: when to scan or try again (the
//! desktop's `heart_rate::retry_after`, 10 s doubling to a minute), the
//! decoding, when a reading is stale, and every word shown. The phone has no
//! copy of the rules.
//!
//! The sensor links while the app is on screen or the treadmill is linked:
//! a walk needs it then, and a watch that is not broadcasting costs no scans
//! the rest of the day. One scan at a time: `pocket.rs` holds a heart rate
//! scan or find while the treadmill's scan runs, and the treadmill's waits
//! for the sensor's.
//!
//! It only reads. Its reading goes into the walk's samples and the snapshot,
//! never into the engine's `heart_bpm`, so a program's heart rate zones on
//! the phone (#560) can't trim the belt: nothing from the sensor sends to
//! the treadmill.
//!
//! Behind its own Labs switch (HEART_LINK, [`KEY_LABS_PHONE_HEART`], off by
//! default). The picked sensor is the desktop's setting
//! (`heart_rate::KEY_SENSOR_ID`), kept in the phone's database; the maximum
//! heart rate is the profile's, which DATA_HAVEN brings from the PC.

use crate::heart_rate::{
    self, parse_measurement, retry_after, sensor_name, status_label, status_message,
    HeartRateSensor, HeartStatus, FIND_TIME, KEY_SENSOR_ID, KEY_SENSOR_NAME, PAIR_HINT,
    REFUSED_MESSAGE, SCAN_TIME, STALE_AFTER,
};
use crate::persistence::SettingsStore;
use crate::pocket::{failure_lines, sentences, LinkFailure, RadioState};
use std::time::{Duration, Instant};

/// Settings key: the phone's Labs switch for HEART_LINK, "true" when on. Off
/// by default.
pub const KEY_LABS_PHONE_HEART: &str = "labs_phone_heart";

/// A scan the transport never reported back on is over after this long
/// (three scans' worth), so a lost callback can't leave SCANNING up for good.
const SCAN_LIMIT: Duration = Duration::from_secs(15);
/// One try (find, connect, discover, subscribe) the transport never reported
/// back on is given up after this long. Longer than a try with every step at
/// the transport's own limit (find 5 s, connect 15 s, discovery 5 s,
/// subscribe 3 s, plus settles), so it only ends a try whose callback was lost.
const CONNECT_LIMIT: Duration = Duration::from_secs(40);

const LABS_OFF: &str = "Turn on HEART_LINK in LABS first.";
const NOTHING_FOUND: [&str; 2] = [
    "No heart rate sensor found.",
    "On a watch, switch on Broadcast Heart Rate.",
];
const NO_MEASUREMENT: &str =
    "The device you picked has no heart rate measurement. Pick a different sensor.";
const NO_READINGS: &str = "Could not start readings from the sensor.";
const SCAN_AGAIN: &str = "Scan again to find that sensor.";

/// What the transport should do for the sensor next.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
pub enum HeartStep {
    /// Nothing to do on the radio this beat.
    Wait,
    /// Scan for the Heart Rate service this long, report each sensor with
    /// `heart_scan_found`, then `heart_scan_finished`.
    Scan { millis: u32 },
    /// Look for the sensor `id` for up to `find_millis` (a scan filtered to
    /// it), then connect, discover and subscribe to Heart Rate Measurement,
    /// then `heart_link_up`; or `heart_link_down` with the reason
    /// (`NotFound` when it never showed).
    Connect { id: String, find_millis: u32 },
    /// Close the sensor's link (or the try under way), then `heart_link_down`.
    Disconnect,
}

/// HEART_LINK as the screens show it: Rust's words throughout.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct HeartLinkView {
    pub labs_on: bool,
    pub status: HeartStatus,
    /// The status codename: LINKED, SEEKING, WAITING, FAULT or NO_CARRIER.
    pub word: String,
    /// The status in plain words, one sentence a line.
    pub message: Vec<String>,
    /// The picked sensor; none means nothing is read.
    pub sensor: Option<HeartRateSensor>,
    /// The last scan's sensors, strongest first.
    pub found: Vec<HeartRateSensor>,
    /// What the last scan or press met, one short sentence a line.
    pub problem: Vec<String>,
    /// A scan or a connect try is under way: SCAN waits.
    pub busy: bool,
    /// The picker's scan is asked for or running.
    pub scanning: bool,
    /// Beats per minute now; none while there is no fresh reading.
    pub bpm: Option<u32>,
    /// The maximum heart rate, set on the phone or from the profile the PC
    /// syncs; none until set on either.
    pub max_bpm: Option<u32>,
}

/// Where a scan stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scan {
    Idle,
    /// SCAN pressed; a beat with the radio free starts it.
    Wanted,
    Running {
        since: Instant,
    },
}

/// What the treadmill's link and the app tell the sensor's plan each beat.
#[derive(Debug, Clone, Copy)]
pub struct Beat {
    pub radio: RadioState,
    /// The sensor should be linked: the app is on screen or the treadmill
    /// is linked.
    pub wanted: bool,
    /// The treadmill's scan holds the radio.
    pub radio_busy: bool,
}

/// The sensor's link plan and its latest reading.
pub struct HeartLink {
    labs_on: bool,
    sensor: Option<HeartRateSensor>,
    /// The last scan's sensors with their signal, strongest first.
    found: Vec<(i32, HeartRateSensor)>,
    scan: Scan,
    /// What the last scan or pick met, one sentence a line.
    problem: Vec<String>,
    status: HeartStatus,
    /// The sentence for an error status.
    error: Option<String>,
    connecting_since: Option<Instant>,
    connected: bool,
    /// The next try is due; none means at once.
    retry_at: Option<Instant>,
    /// Failed tries in a row, for the backoff; reset by a link or a pick.
    failures: u32,
    /// A Disconnect is owed to the transport.
    disconnect_wanted: bool,
    /// The plan let the link go itself (a forget, a new pick, the switch, the
    /// app gone with no treadmill): its link_down is no failure.
    released: bool,
    /// The try under way was given up by the plan: its link_down counts as a
    /// timeout.
    gave_up: bool,
    bpm: Option<u16>,
    bpm_at: Option<Instant>,
    max_bpm: Option<u16>,
}

impl HeartLink {
    /// The switch, the picked sensor and the maximum heart rate from `store`.
    pub fn load(store: &dyn SettingsStore) -> Self {
        let sensor = store
            .get(KEY_SENSOR_ID)
            .filter(|id| !id.trim().is_empty())
            .map(|id| HeartRateSensor {
                name: sensor_name(&store.get(KEY_SENSOR_NAME).unwrap_or_default()),
                id,
            });
        let mut link = Self {
            labs_on: store.get(KEY_LABS_PHONE_HEART).as_deref() == Some("true"),
            status: if sensor.is_some() {
                HeartStatus::Searching
            } else {
                HeartStatus::Off
            },
            sensor,
            found: Vec::new(),
            scan: Scan::Idle,
            problem: Vec::new(),
            error: None,
            connecting_since: None,
            connected: false,
            retry_at: None,
            failures: 0,
            disconnect_wanted: false,
            released: false,
            gave_up: false,
            bpm: None,
            bpm_at: None,
            max_bpm: None,
        };
        link.reload_max(store);
        link
    }

    /// Read the maximum heart rate again (DATA_HAVEN brought the profile).
    pub fn reload_max(&mut self, store: &dyn SettingsStore) {
        self.max_bpm = store
            .get(heart_rate::KEY_MAX_BPM)
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|b| heart_rate::valid_max(*b));
    }

    /// MAX set on the phone (#561): kept here and marked for DATA_HAVEN to
    /// send with the profile (`pocket_haven::KEY_MAX_BPM_DIRTY`), so the PC
    /// gets it too. Out of 120 to 230 bpm is refused.
    pub fn set_max(&mut self, bpm: u32, store: &dyn SettingsStore) -> Result<(), String> {
        let bpm = u16::try_from(bpm)
            .ok()
            .filter(|b| heart_rate::valid_max(*b))
            .ok_or_else(|| {
                format!(
                    "Pick a maximum heart rate from {} to {} bpm.",
                    heart_rate::MIN_MAX_BPM,
                    heart_rate::MAX_MAX_BPM
                )
            })?;
        store.put(heart_rate::KEY_MAX_BPM, &bpm.to_string())?;
        store.put(crate::pocket_haven::KEY_MAX_BPM_DIRTY, "true")?;
        self.max_bpm = Some(bpm);
        log::info!("HEART_LINK: maximum heart rate set on the phone");
        Ok(())
    }

    /// The HEART_LINK Labs switch. Off lets the sensor go and stops every try.
    pub fn set_labs(&mut self, on: bool, store: &dyn SettingsStore) -> Result<(), String> {
        store.put(KEY_LABS_PHONE_HEART, if on { "true" } else { "false" })?;
        self.labs_on = on;
        if !on {
            self.scan = Scan::Idle;
            self.found.clear();
            self.problem.clear();
            self.release();
        }
        self.retry_at = None;
        self.failures = 0;
        Ok(())
    }

    /// SCAN pressed. Refused in words while the switch is off or the radio
    /// can't be used.
    pub fn scan(&mut self, radio: RadioState) -> Result<(), String> {
        self.usable(radio)?;
        if self.scan == Scan::Idle {
            self.scan = Scan::Wanted;
            self.found.clear();
            self.problem.clear();
        }
        Ok(())
    }

    /// A sensor the scan heard.
    pub fn scan_found(&mut self, id: &str, name: &str, rssi: i32) {
        let sensor = HeartRateSensor {
            id: id.to_string(),
            name: sensor_name(name),
        };
        match self.found.iter_mut().find(|(_, s)| s.id == sensor.id) {
            Some(known) => *known = (rssi, sensor),
            None => self.found.push((rssi, sensor)),
        }
        // Strongest signal first, as the desktop lists them.
        self.found.sort_by_key(|(rssi, _)| std::cmp::Reverse(*rssi));
    }

    /// The scan ended, with what went wrong if it failed.
    pub fn scan_finished(&mut self, failure: Option<LinkFailure>) {
        self.scan = Scan::Idle;
        self.problem = match failure {
            Some(f) => failure_lines(f),
            None if self.found.is_empty() => NOTHING_FOUND.map(str::to_string).to_vec(),
            None => Vec::new(),
        };
    }

    /// PICK on a sensor the scan found: kept, and linked at the next beat.
    pub fn pick(&mut self, id: &str, store: &dyn SettingsStore) -> Result<(), String> {
        let sensor = self
            .found
            .iter()
            .map(|(_, s)| s)
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| SCAN_AGAIN.to_string())?;
        store.put(KEY_SENSOR_ID, &sensor.id)?;
        store.put(KEY_SENSOR_NAME, &sensor.name)?;
        log::info!("HEART_LINK: picked a sensor on the phone");
        self.release();
        self.sensor = Some(sensor);
        self.status = HeartStatus::Searching;
        self.retry_at = None;
        self.failures = 0;
        self.problem.clear();
        Ok(())
    }

    /// FORGET: stop reading and forget the sensor.
    pub fn forget(&mut self, store: &dyn SettingsStore) -> Result<(), String> {
        store.remove(KEY_SENSOR_ID)?;
        store.remove(KEY_SENSOR_NAME)?;
        log::info!("HEART_LINK: sensor forgotten on the phone");
        self.release();
        self.sensor = None;
        self.status = HeartStatus::Off;
        self.retry_at = None;
        self.failures = 0;
        self.problem.clear();
        Ok(())
    }

    /// The link came up (subscribed to Heart Rate Measurement).
    pub fn link_up(&mut self, id: &str) {
        if self.sensor.as_ref().map(|s| s.id.as_str()) != Some(id) {
            // A try for a sensor since forgotten or replaced.
            self.disconnect_wanted = true;
            self.released = true;
        }
        self.connected = true;
        self.connecting_since = None;
        self.gave_up = false;
        self.retry_at = None;
        self.failures = 0;
        self.status = HeartStatus::Connected;
        self.error = None;
        log::info!("HEART_LINK: linked on the phone");
    }

    /// The link went down, or a try failed (`failure` says why; none for a
    /// link the sensor or the transport closed).
    pub fn link_down(&mut self, failure: Option<LinkFailure>, now: Instant) {
        let was_linked = std::mem::take(&mut self.connected);
        let was_trying = self.connecting_since.take().is_some();
        let released = std::mem::take(&mut self.released);
        let gave_up = std::mem::take(&mut self.gave_up);
        self.bpm = None;
        self.bpm_at = None;
        if self.sensor.is_none() {
            self.status = HeartStatus::Off;
            return;
        }
        if released && !gave_up {
            // Let go on purpose: the next beat tries again if it is wanted.
            if self.status == HeartStatus::Connected {
                self.status = HeartStatus::Searching;
            }
            return;
        }
        if !was_linked && !was_trying {
            return;
        }
        let failure = failure.or(gave_up.then_some(LinkFailure::Timeout));
        let (status, error) = match failure {
            // The sensor went away, or never showed: a watch that stopped
            // broadcasting, not a fault.
            None | Some(LinkFailure::NotFound | LinkFailure::Timeout) => {
                (HeartStatus::Waiting, None)
            }
            // Seen but the link never took: still waiting, with the way to
            // pair a strap that links only once bonded (the transport bonds
            // on the next link it is let in on).
            Some(LinkFailure::Busy) => (HeartStatus::Waiting, Some(REFUSED_MESSAGE.to_string())),
            Some(LinkFailure::NoService) => (HeartStatus::Error, Some(NO_MEASUREMENT.to_string())),
            Some(LinkFailure::Other) => (
                HeartStatus::Error,
                Some(format!("{NO_READINGS} {PAIR_HINT}")),
            ),
            Some(f) => (HeartStatus::Error, Some(failure_lines(f).join(" "))),
        };
        if failure.is_some() || !was_linked {
            log::info!("HEART_LINK: try failed on the phone ({failure:?})");
        } else {
            log::info!("HEART_LINK: sensor went away");
        }
        self.status = status;
        self.error = error;
        // A lost link counts as one failure, as on the desktop: the first
        // retry comes after the shortest wait.
        self.failures = if was_linked {
            1
        } else {
            self.failures.saturating_add(1)
        };
        self.retry_at = Some(now + retry_after(self.failures));
    }

    /// One Heart Rate Measurement notification.
    pub fn on_measurement(&mut self, bytes: &[u8], now: Instant) {
        if !self.connected {
            return;
        }
        self.bpm = parse_measurement(bytes);
        self.bpm_at = self.bpm.map(|_| now);
    }

    /// The maximum heart rate the PC syncs, none until set there.
    pub fn max_bpm(&self) -> Option<u16> {
        self.max_bpm
    }

    /// The latest reading while it is fresh, in beats per minute.
    pub fn fresh_bpm(&self, now: Instant) -> Option<u16> {
        self.bpm
            .zip(self.bpm_at)
            .filter(|(_, at)| now.saturating_duration_since(*at) < STALE_AFTER)
            .map(|(b, _)| b)
    }

    /// A scan of the sensor's runs or is due, or a try (which starts with a
    /// find) is under way: the treadmill's scan waits.
    pub fn holds_radio(&self) -> bool {
        matches!(self.scan, Scan::Running { .. }) || self.connecting_since.is_some()
    }

    /// Linked, trying, owed a disconnect, scanning, or wanting the sensor:
    /// the phone keeps its foreground service going.
    pub fn keep_alive(&self, beat: &Beat) -> bool {
        self.connected
            || self.connecting_since.is_some()
            || self.disconnect_wanted
            || self.scan != Scan::Idle
            || (self.should_link(beat) && beat.radio == RadioState::Ready)
    }

    /// The transport's step for the sensor this beat.
    pub fn step(&mut self, beat: &Beat, now: Instant) -> HeartStep {
        let linked_or_trying = self.connected || self.connecting_since.is_some();
        if self.disconnect_wanted {
            self.disconnect_wanted = false;
            if linked_or_trying {
                return HeartStep::Disconnect;
            }
        }
        if self.connected {
            if !self.should_link(beat) {
                self.released = true;
                return HeartStep::Disconnect;
            }
            return HeartStep::Wait;
        }
        if let Some(since) = self.connecting_since {
            if now.saturating_duration_since(since) > CONNECT_LIMIT && !self.gave_up {
                self.gave_up = true;
                return HeartStep::Disconnect;
            }
            return HeartStep::Wait;
        }
        if !self.labs_on || beat.radio != RadioState::Ready {
            return HeartStep::Wait;
        }
        match self.scan {
            Scan::Wanted if !beat.radio_busy => {
                self.scan = Scan::Running { since: now };
                return HeartStep::Scan {
                    millis: SCAN_TIME.as_millis() as u32,
                };
            }
            Scan::Wanted => return HeartStep::Wait,
            Scan::Running { since } => {
                if now.saturating_duration_since(since) > SCAN_LIMIT {
                    self.scan = Scan::Idle;
                }
                return HeartStep::Wait;
            }
            Scan::Idle => {}
        }
        if !self.should_link(beat) || beat.radio_busy || self.retry_at.is_some_and(|at| at > now) {
            return HeartStep::Wait;
        }
        let Some(sensor) = &self.sensor else {
            return HeartStep::Wait;
        };
        self.connecting_since = Some(now);
        // A sensor that is not broadcasting keeps showing as waiting while
        // the retry looks, so the text does not flicker.
        if self.status != HeartStatus::Waiting {
            self.status = HeartStatus::Searching;
        }
        HeartStep::Connect {
            id: sensor.id.clone(),
            find_millis: FIND_TIME.as_millis() as u32,
        }
    }

    /// HEART_LINK for the screens.
    pub fn view(&self, radio: RadioState, now: Instant) -> HeartLinkView {
        let bpm = self.fresh_bpm(now).map(u32::from);
        let radio_problem = match radio {
            RadioState::Ready => None,
            RadioState::NoPermission => Some(LinkFailure::NoPermission),
            RadioState::BluetoothOff => Some(LinkFailure::BluetoothOff),
            RadioState::NoAdapter => Some(LinkFailure::NoAdapter),
        };
        let (status, error) = match (self.labs_on, &self.sensor, radio_problem) {
            (false, _, _) | (true, None, _) => (HeartStatus::Off, None),
            (true, Some(_), Some(f)) => (HeartStatus::Error, Some(failure_lines(f).join(" "))),
            (true, Some(_), None) => (self.status, self.error.clone()),
        };
        let message = status_message(status, error.as_deref(), bpm.is_some());
        HeartLinkView {
            labs_on: self.labs_on,
            status,
            word: status_label(status).to_string(),
            message: sentences(&message),
            sensor: self.sensor.clone(),
            found: self.found.iter().map(|(_, s)| s.clone()).collect(),
            problem: self.problem.clone(),
            busy: self.scan != Scan::Idle || self.connecting_since.is_some(),
            scanning: self.scan != Scan::Idle,
            bpm,
            max_bpm: self.max_bpm.map(u32::from),
        }
    }

    // ---- Inside ----

    fn usable(&self, radio: RadioState) -> Result<(), String> {
        if !self.labs_on {
            return Err(LABS_OFF.to_string());
        }
        match radio {
            RadioState::Ready => Ok(()),
            r => Err(failure_lines(match r {
                RadioState::NoPermission => LinkFailure::NoPermission,
                RadioState::BluetoothOff => LinkFailure::BluetoothOff,
                _ => LinkFailure::NoAdapter,
            })
            .remove(0)),
        }
    }

    /// The sensor should be linked now.
    fn should_link(&self, beat: &Beat) -> bool {
        self.labs_on && self.sensor.is_some() && beat.wanted
    }

    /// Let the link (or the try under way) go on purpose.
    fn release(&mut self) {
        if self.connected || self.connecting_since.is_some() {
            self.disconnect_wanted = true;
            self.released = true;
        }
        self.bpm = None;
        self.bpm_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heart_rate::WAITING_MESSAGE;
    use crate::pocket::MemoryStore;

    const WATCH: &str = "D1:5E:A5:E0:00:01";

    fn on_screen() -> Beat {
        Beat {
            radio: RadioState::Ready,
            wanted: true,
            radio_busy: false,
        }
    }

    /// The switch on, a scan that hears the watch, the watch picked.
    fn picked(store: &MemoryStore, t: Instant) -> HeartLink {
        let mut h = HeartLink::load(store);
        h.set_labs(true, store).unwrap();
        h.scan(RadioState::Ready).unwrap();
        assert_eq!(h.step(&on_screen(), t), HeartStep::Scan { millis: 5000 });
        h.scan_found(WATCH, "Forerunner 265", -55);
        h.scan_finished(None);
        h.pick(WATCH, store).unwrap();
        h
    }

    fn connect_step() -> HeartStep {
        HeartStep::Connect {
            id: WATCH.into(),
            find_millis: 5000,
        }
    }

    #[test]
    fn off_by_default_and_asks_for_nothing() {
        let store = MemoryStore::default();
        let mut h = HeartLink::load(&store);
        let t = Instant::now();
        assert_eq!(h.step(&on_screen(), t), HeartStep::Wait);
        assert!(!h.keep_alive(&on_screen()));
        let v = h.view(RadioState::Ready, t);
        assert_eq!((v.labs_on, v.status), (false, HeartStatus::Off));
        assert_eq!(h.scan(RadioState::Ready).unwrap_err(), LABS_OFF);
    }

    #[test]
    fn max_set_on_the_phone_is_kept_and_marked_for_data_haven() {
        let store = MemoryStore::default();
        let mut h = HeartLink::load(&store);
        assert_eq!(h.max_bpm(), None);
        assert!(h.set_max(300, &store).unwrap_err().contains("120 to 230"));
        assert_eq!(
            store.get(heart_rate::KEY_MAX_BPM),
            None,
            "a refused value is not kept"
        );
        h.set_max(182, &store).unwrap();
        assert_eq!(h.max_bpm(), Some(182));
        assert_eq!(store.get(heart_rate::KEY_MAX_BPM).as_deref(), Some("182"));
        assert_eq!(
            store.get(crate::pocket_haven::KEY_MAX_BPM_DIRTY).as_deref(),
            Some("true")
        );
        assert_eq!(
            HeartLink::load(&store).max_bpm(),
            Some(182),
            "kept across a restart"
        );
    }

    #[test]
    fn a_picked_sensor_is_kept_and_linked() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        assert_eq!(store.get(KEY_SENSOR_ID).as_deref(), Some(WATCH));
        assert_eq!(
            store.get(KEY_SENSOR_NAME).as_deref(),
            Some("Forerunner 265")
        );
        assert_eq!(h.step(&on_screen(), t), connect_step());
        assert!(h.view(RadioState::Ready, t).busy);
        h.link_up(WATCH);
        let v = h.view(RadioState::Ready, t);
        assert_eq!(
            (v.status, v.word.as_str()),
            (HeartStatus::Connected, "LINKED")
        );
        // A new process reads the same sensor.
        let again = HeartLink::load(&store);
        assert_eq!(again.sensor.map(|s| s.id).as_deref(), Some(WATCH));
    }

    #[test]
    fn readings_show_while_fresh() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        h.step(&on_screen(), t);
        h.on_measurement(&[0x00, 72], t);
        assert_eq!(h.fresh_bpm(t), None, "nothing before the link");
        h.link_up(WATCH);
        h.on_measurement(&[0x00, 72], t);
        assert_eq!(h.fresh_bpm(t + Duration::from_secs(5)), Some(72));
        assert_eq!(h.fresh_bpm(t + STALE_AFTER), None, "stale");
        h.on_measurement(&[0x04, 72], t);
        assert_eq!(h.fresh_bpm(t), None, "no skin contact");
        h.on_measurement(&[0x00, 95], t);
        let v = h.view(RadioState::Ready, t);
        assert_eq!(v.bpm, Some(95));
        assert_eq!(v.message, ["Reading heart rate from the sensor."]);
    }

    #[test]
    fn a_watch_not_broadcasting_waits_and_backs_off_to_a_minute() {
        let store = MemoryStore::default();
        let mut t = Instant::now();
        let mut h = picked(&store, t);
        let waits = [10, 20, 40, 60, 60];
        for wait in waits {
            assert_eq!(h.step(&on_screen(), t), connect_step());
            h.link_down(Some(LinkFailure::NotFound), t);
            let v = h.view(RadioState::Ready, t);
            assert_eq!(v.status, HeartStatus::Waiting);
            assert_eq!(v.message.join(" "), WAITING_MESSAGE);
            assert_eq!(v.message.len(), 2, "one sentence a line");
            assert!(!v.busy);
            t += Duration::from_secs(wait) - Duration::from_millis(1);
            assert_eq!(h.step(&on_screen(), t), HeartStep::Wait, "{wait} s");
            t += Duration::from_millis(1);
        }
        assert_eq!(h.step(&on_screen(), t), connect_step());
        h.link_up(WATCH);
        assert_eq!(h.failures, 0, "a link resets the backoff");
    }

    #[test]
    fn a_strap_that_turns_the_link_away_waits_with_the_way_to_pair_it() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        assert_eq!(h.step(&on_screen(), t), connect_step());
        h.link_down(Some(LinkFailure::Busy), t);
        let v = h.view(RadioState::Ready, t);
        assert_eq!(v.status, HeartStatus::Waiting);
        assert_eq!(v.message.join(" "), REFUSED_MESSAGE);
        // A try that fails later in the link names the pairing too.
        let later = t + Duration::from_secs(10);
        assert_eq!(h.step(&on_screen(), later), connect_step());
        h.link_down(Some(LinkFailure::Other), later);
        let v = h.view(RadioState::Ready, later);
        assert_eq!(v.status, HeartStatus::Error);
        assert!(v.message.join(" ").ends_with(PAIR_HINT));
    }

    #[test]
    fn a_sensor_that_goes_away_is_tried_again_after_ten_seconds() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        h.step(&on_screen(), t);
        h.link_up(WATCH);
        h.on_measurement(&[0x00, 120], t);
        h.link_down(None, t);
        assert_eq!(h.fresh_bpm(t), None);
        assert_eq!(h.view(RadioState::Ready, t).status, HeartStatus::Waiting);
        assert_eq!(
            h.step(&on_screen(), t + Duration::from_secs(9)),
            HeartStep::Wait
        );
        assert_eq!(
            h.step(&on_screen(), t + Duration::from_secs(10)),
            connect_step()
        );
    }

    #[test]
    fn a_device_without_heart_rate_is_a_fault_in_words() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        h.step(&on_screen(), t);
        h.link_down(Some(LinkFailure::NoService), t);
        let v = h.view(RadioState::Ready, t);
        assert_eq!((v.status, v.word.as_str()), (HeartStatus::Error, "FAULT"));
        assert_eq!(
            v.message,
            [
                "The device you picked has no heart rate measurement.",
                "Pick a different sensor."
            ]
        );
    }

    #[test]
    fn bluetooth_off_reads_in_words_and_tries_nothing() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        let off = Beat {
            radio: RadioState::BluetoothOff,
            ..on_screen()
        };
        assert_eq!(h.step(&off, t), HeartStep::Wait);
        let v = h.view(RadioState::BluetoothOff, t);
        assert_eq!(v.status, HeartStatus::Error);
        assert_eq!(
            v.message,
            [
                "Bluetooth is off.",
                "Turn on Bluetooth in Android settings."
            ]
        );
        assert!(h.scan(RadioState::BluetoothOff).is_err());
    }

    #[test]
    fn off_screen_with_no_treadmill_the_sensor_is_let_go() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        h.step(&on_screen(), t);
        h.link_up(WATCH);
        let away = Beat {
            wanted: false,
            ..on_screen()
        };
        assert_eq!(h.step(&away, t), HeartStep::Disconnect);
        h.link_down(None, t);
        assert_eq!(h.failures, 0, "no failure");
        assert_eq!(h.step(&away, t), HeartStep::Wait);
        assert!(!h.keep_alive(&away), "the service may stop");
        assert_eq!(h.step(&on_screen(), t), connect_step(), "back on screen");
    }

    #[test]
    fn one_scan_at_a_time() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = HeartLink::load(&store);
        h.set_labs(true, &store).unwrap();
        h.scan(RadioState::Ready).unwrap();
        let busy = Beat {
            radio_busy: true,
            ..on_screen()
        };
        assert_eq!(
            h.step(&busy, t),
            HeartStep::Wait,
            "the treadmill's scan first"
        );
        assert!(!h.holds_radio());
        assert_eq!(h.step(&on_screen(), t), HeartStep::Scan { millis: 5000 });
        assert!(h.holds_radio());
        h.scan_found(WATCH, "", -70);
        h.scan_finished(None);
        assert!(!h.holds_radio());
        h.pick(WATCH, &store).unwrap();
        assert_eq!(h.step(&busy, t), HeartStep::Wait, "a find waits too");
        assert_eq!(h.step(&on_screen(), t), connect_step());
        assert!(h.holds_radio(), "a find scans");
    }

    #[test]
    fn a_scan_lists_sensors_strongest_first_or_says_none_was_heard() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = HeartLink::load(&store);
        h.set_labs(true, &store).unwrap();
        h.scan(RadioState::Ready).unwrap();
        h.step(&on_screen(), t);
        h.scan_found("A", "Strap", -80);
        h.scan_found("B", "", -50);
        h.scan_finished(None);
        let v = h.view(RadioState::Ready, t);
        let names: Vec<_> = v.found.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Heart rate sensor", "Strap"]);
        assert!(v.problem.is_empty());
        h.scan(RadioState::Ready).unwrap();
        h.step(&on_screen(), t);
        h.scan_finished(None);
        assert_eq!(h.view(RadioState::Ready, t).problem, NOTHING_FOUND);
        assert_eq!(h.pick("A", &store).unwrap_err(), SCAN_AGAIN);
    }

    #[test]
    fn forget_lets_the_sensor_go_and_stops_trying() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        h.step(&on_screen(), t);
        h.link_up(WATCH);
        h.forget(&store).unwrap();
        assert_eq!(h.step(&on_screen(), t), HeartStep::Disconnect);
        h.link_down(None, t);
        assert_eq!(h.step(&on_screen(), t), HeartStep::Wait);
        assert!(store.get(KEY_SENSOR_ID).is_none());
        let v = h.view(RadioState::Ready, t);
        assert_eq!((v.status, v.sensor), (HeartStatus::Off, None));
    }

    #[test]
    fn the_switch_off_lets_the_sensor_go_and_keeps_it_picked() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        h.step(&on_screen(), t);
        h.link_up(WATCH);
        h.set_labs(false, &store).unwrap();
        assert_eq!(h.step(&on_screen(), t), HeartStep::Disconnect);
        h.link_down(None, t);
        assert_eq!(h.step(&on_screen(), t), HeartStep::Wait);
        assert_eq!(store.get(KEY_LABS_PHONE_HEART).as_deref(), Some("false"));
        assert!(h.sensor.is_some());
        assert!(!h.keep_alive(&on_screen()));
    }

    #[test]
    fn a_try_with_no_answer_is_given_up_as_waiting() {
        let store = MemoryStore::default();
        let t = Instant::now();
        let mut h = picked(&store, t);
        h.step(&on_screen(), t);
        assert_eq!(h.step(&on_screen(), t + CONNECT_LIMIT), HeartStep::Wait);
        let late = t + CONNECT_LIMIT + Duration::from_secs(1);
        assert_eq!(h.step(&on_screen(), late), HeartStep::Disconnect);
        h.link_down(None, late);
        assert_eq!(h.view(RadioState::Ready, late).status, HeartStatus::Waiting);
        assert_eq!(h.failures, 1);
    }

    #[test]
    fn the_maximum_comes_from_the_synced_setting() {
        let store = MemoryStore::default();
        assert_eq!(HeartLink::load(&store).max_bpm, None);
        store.put(heart_rate::KEY_MAX_BPM, "185").unwrap();
        let mut h = HeartLink::load(&store);
        assert_eq!(h.view(RadioState::Ready, Instant::now()).max_bpm, Some(185));
        store.put(heart_rate::KEY_MAX_BPM, "300").unwrap();
        h.reload_max(&store);
        assert_eq!(h.max_bpm, None, "out of range");
    }

    #[test]
    fn words_are_short_and_have_no_dashes() {
        for m in [
            LABS_OFF,
            NOTHING_FOUND[0],
            NOTHING_FOUND[1],
            NO_MEASUREMENT,
            NO_READINGS,
            SCAN_AGAIN,
        ] {
            assert!(!m.contains('\u{2014}') && !m.contains('\u{2013}'), "{m}");
            assert!(m.len() < 120, "{m}");
        }
    }
}

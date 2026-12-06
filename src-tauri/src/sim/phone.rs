//! The phone's lifecycle (POCKET_DECK, #558) against the simulated deck: the
//! Android app's `PocketDeck` (neon-core `pocket.rs`, the code behind its
//! UniFFI `Deck`) driven the way its Bluetooth transport and foreground
//! service drive it. The app sent to the background, its process killed and
//! started again (a fresh deck reading the same database), Bluetooth toggled,
//! the phone asleep, and a deck whose one link a PC holds. Its walks save to
//! the phone's database and wait in DATA_HAVEN's outbox (#559). A watch
//! broadcasting heart rate links beside the treadmill (HEART_LINK, #581).
//! Programs run from the phone (#560) across a backgrounded app and a killed
//! process, carrying on at the same step.
//!
//! Belt safety is the engine's: every new link holds the automatic start, so
//! a moving belt is adopted and a still one stays still.

use super::SimDeck;
use crate::engine::{Packet, PacketKind};
use crate::persistence::SettingsStore;
use crate::protocol::{Control, MachineStatus};
use neon_core::pocket::{
    DeckCommand, FoundDeck, LinkFailure, LinkStep, MemoryStore, PhoneLinkPhase, PocketDeck,
    RadioState, WallClock,
};
use neon_core::pocket_haven::Store;
use neon_core::pocket_heart::HeartStep;
use neon_core::pocket_walks::StoreWalks;
use neon_core::programs::{Program, ProgramStep, ProgramWait};
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The simulated treadmill's Bluetooth address.
const ID: &str = "C0:FF:EE:00:11:22";
/// The simulated watch's.
const WATCH: &str = "D1:5E:A5:E0:00:01";

/// The phone's database: shared, so a restarted process reads what the
/// killed one saved.
#[derive(Clone, Default)]
struct Db(Arc<MemoryStore>);

impl SettingsStore for Db {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key)
    }
    fn put(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.put(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), String> {
        self.0.remove(key)
    }
}

/// The phone's walks: neon-core's schema in memory, shared like [`Db`].
#[derive(Clone)]
struct Book(Arc<Mutex<Connection>>);

impl Default for Book {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(crate::persistence::memory_db())))
    }
}

impl Store for Book {
    fn db<T>(&self, f: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T, String> {
        f(&mut self.0.lock().unwrap()).map_err(|e| e.to_string())
    }
}

impl Book {
    fn count(&self, sql: &str) -> i64 {
        self.db(|c| c.query_row(sql, [], |r| r.get(0))).unwrap()
    }

    fn set(&self, key: &str, value: &str) {
        self.db(|c| {
            c.execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                [key, value],
            )
        })
        .unwrap();
    }
}

/// A phone and a deck on the test clock: the transport does what each beat's
/// step asks at once (a scan hears the deck while it advertises; a connect
/// links it unless it is off, held by another device or Bluetooth is off).
struct Phone {
    deck: SimDeck,
    pocket: PocketDeck,
    db: Db,
    book: Book,
    /// A link loads calibration's process-wide state: one phone at a time
    /// beside the calibration scenarios.
    _globals: std::sync::MutexGuard<'static, ()>,
    linked: bool,
    bluetooth: bool,
    t: Instant,
    /// The phone's clock on the test clock, so time with the process dead
    /// passes for the saved program too.
    wall: WallClock,
    sent: Vec<Packet>,
    connects: u32,
    /// The walk's speed once `walking` got the belt up to it.
    kmh: f32,
    /// The watch's heart rate while it broadcasts; none while it doesn't.
    watch: Option<u16>,
    watch_linked: bool,
    watch_links: u32,
}

impl Phone {
    /// HARDWARE_LINK on, a scan, CONNECT on the deck it found, linked.
    fn linked() -> Self {
        Self::linked_with(Book::default())
    }

    /// [`Phone::linked`], its walks saved in `book`.
    fn linked_with(book: Book) -> Self {
        let globals = crate::calibration::TEST_GLOBALS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let t = Instant::now();
        let wall = WallClock::Pinned {
            at: t,
            ms: 1_764_950_400_000,
        };
        let db = Db::default();
        let mut p = Self {
            deck: SimDeck::new(t),
            pocket: PocketDeck::with_walks_on(
                Box::new(db.clone()),
                Box::new(StoreWalks(book.clone())),
                t,
                wall,
            ),
            db,
            book,
            _globals: globals,
            linked: false,
            bluetooth: true,
            t,
            wall,
            sent: vec![],
            connects: 0,
            kmh: 0.0,
            watch: None,
            watch_linked: false,
            watch_links: 0,
        };
        p.pocket.set_labs(true, t).unwrap();
        p.pocket.set_radio(RadioState::Ready, t);
        p.pocket.scan().unwrap();
        p.run(1.0);
        assert_eq!(p.pocket.link_view(p.t).found.len(), 1);
        p.pocket.connect(ID, p.t).unwrap();
        p.run(2.0);
        assert!(p.linked);
        assert_eq!(p.phase(), PhoneLinkPhase::Linked);
        p
    }

    /// Linked and walking after ENGAGE, the belt up to its speed.
    fn walking() -> Self {
        let mut p = Self::linked();
        p.press(DeckCommand::ToggleStart);
        p.run(40.0);
        p.kmh = p.deck.speed_kmh();
        assert!(p.kmh > 0.0 && p.deck.running_at(p.kmh));
        assert!(p.walk().is_some());
        p
    }

    /// The belt runs at the walk's speed.
    fn walking_on(&self) -> bool {
        self.deck.running_at(self.kmh)
    }

    fn phase(&self) -> PhoneLinkPhase {
        self.pocket.link_view(self.t).phase
    }

    fn walk(&self) -> Option<i64> {
        self.pocket.state().session.active_session_id
    }

    fn press(&mut self, command: DeckCommand) {
        self.pocket.dispatch(&command, self.t).unwrap();
    }

    /// One beat at `self.t`; returns how long until the next.
    fn beat(&mut self) -> Duration {
        let t = self.t;
        self.deck.advance(t);
        if self.linked {
            for frame in self.deck.take_notifications(t) {
                self.pocket.on_notification(&frame, t);
            }
        }
        if self.watch_linked {
            match self.watch {
                Some(bpm) => self.pocket.heart_measurement(&[0x00, bpm as u8], t),
                // The watch stopped broadcasting: its link drops.
                None => {
                    self.watch_linked = false;
                    self.pocket.heart_link_down(None, t);
                }
            }
        }
        let (plan, packet) = self.pocket.tick(t);
        if let Some(packet) = packet {
            if self.linked && self.deck.write(&packet.bytes, t).is_ok() {
                self.pocket.note_written(&packet, t);
                self.sent.push(packet);
            }
        }
        match plan.step {
            LinkStep::Wait => {}
            LinkStep::Scan { .. } => {
                if self.bluetooth && self.deck.advertising() {
                    self.pocket.scan_found(FoundDeck {
                        id: ID.to_string(),
                        name: "FS-ARES".to_string(),
                        rssi: -60,
                    });
                }
                self.pocket.scan_finished(None);
            }
            LinkStep::Connect { id } => {
                assert_eq!(id, ID);
                if !self.bluetooth {
                    self.pocket.link_down(Some(LinkFailure::BluetoothOff), t);
                } else if self.deck.connect() {
                    self.linked = true;
                    self.connects += 1;
                    self.pocket.link_up(&id, t);
                } else {
                    self.pocket.link_down(Some(LinkFailure::Busy), t);
                }
            }
            LinkStep::Disconnect => {
                self.deck.drop_link();
                self.linked = false;
                self.pocket.link_down(None, t);
            }
        }
        let on_air = self.bluetooth && self.watch.is_some();
        match plan.heart {
            HeartStep::Wait => {}
            HeartStep::Scan { .. } => {
                if on_air {
                    self.pocket.heart_scan_found(WATCH, "Forerunner 265", -55);
                }
                self.pocket.heart_scan_finished(None);
            }
            HeartStep::Connect { id, .. } => {
                assert_eq!(id, WATCH);
                if on_air {
                    self.watch_linked = true;
                    self.watch_links += 1;
                    self.pocket.heart_link_up(&id);
                } else {
                    self.pocket.heart_link_down(Some(LinkFailure::NotFound), t);
                }
            }
            HeartStep::Disconnect => {
                self.watch_linked = false;
                self.pocket.heart_link_down(None, t);
            }
        }
        Duration::from_millis(plan.next_tick_ms.into())
    }

    fn run(&mut self, secs: f64) {
        let end = self.t + Duration::from_secs_f64(secs);
        while self.t < end {
            let next = self.beat();
            self.t += next;
        }
    }

    /// Android kills the process: its GATT link closes and the deck carries
    /// on. The app opens again: a fresh deck reads the same database, the
    /// permissions check out, and the first beats reconnect.
    fn kill_and_reopen(&mut self) {
        self.kill_and_reopen_after(5.0);
    }

    /// [`Phone::kill_and_reopen`] with the process dead for `secs`.
    fn kill_and_reopen_after(&mut self, secs: f64) {
        self.deck.drop_link();
        self.linked = false;
        self.run_deck_alone(secs);
        self.pocket = PocketDeck::with_walks_on(
            Box::new(self.db.clone()),
            Box::new(StoreWalks(self.book.clone())),
            self.t,
            self.wall,
        );
        self.pocket.set_radio(RadioState::Ready, self.t);
    }

    /// Time passes with no app running.
    fn run_deck_alone(&mut self, secs: f64) {
        self.t += Duration::from_secs_f64(secs);
        self.deck.advance(self.t);
    }

    /// Bluetooth switched off on the phone: the link drops at once.
    fn bluetooth_off(&mut self) {
        self.bluetooth = false;
        self.deck.drop_link();
        self.linked = false;
        self.pocket.set_radio(RadioState::BluetoothOff, self.t);
        self.pocket
            .link_down(Some(LinkFailure::BluetoothOff), self.t);
    }

    fn bluetooth_on(&mut self) {
        self.bluetooth = true;
        self.pocket.set_radio(RadioState::Ready, self.t);
    }

    /// HEART_LINK on, a scan that hears the watch, the watch picked and linked.
    fn with_watch(&mut self, bpm: u16) {
        self.watch = Some(bpm);
        self.pocket.heart_set_labs(true).unwrap();
        self.pocket.heart_scan().unwrap();
        self.run(1.0);
        self.pocket.heart_pick(WATCH).unwrap();
        self.run(1.0);
        assert!(self.watch_linked);
        assert_eq!(self.pocket.heart_view(self.t).bpm, Some(u32::from(bpm)));
    }

    fn mark(&self) -> usize {
        self.sent.len()
    }

    /// Everything sent since `mark` but status polls.
    fn commands_since(&self, mark: usize) -> Vec<PacketKind> {
        self.sent[mark..]
            .iter()
            .map(|p| p.kind)
            .filter(|k| *k != PacketKind::PollStatus)
            .collect()
    }

    /// Start, resume or target packets since `mark`: anything that could
    /// start the belt or change its speed.
    fn moved_belt_since(&self, mark: usize) -> bool {
        self.commands_since(mark).iter().any(|k| {
            matches!(
                k,
                PacketKind::HandshakeReady | PacketKind::HandshakeStart | PacketKind::ControlSet
            )
        })
    }

    fn stops_since(&self, mark: usize) -> usize {
        self.sent[mark..]
            .iter()
            .filter(|p| {
                p.bytes.len() == 15 && p.bytes[1] == 0x53 && p.bytes[2] == Control::Stop as u8
            })
            .count()
    }
}

#[test]
fn the_phone_links_and_engage_starts_the_belt() {
    let mut p = Phone::linked();
    assert!(
        p.pocket.state().hold_auto_start,
        "a new link holds the start"
    );
    p.run(30.0);
    assert!(p.deck.belt_still(), "linking starts nothing");
    p.press(DeckCommand::ToggleStart);
    p.run(30.0);
    assert!(!p.deck.belt_still(), "ENGAGE starts it");
    assert!(p.walk().is_some());
}

#[test]
fn backgrounded_mid_walk_the_link_holds_and_nothing_changes_the_belt() {
    let mut p = Phone::walking();
    let walk = p.walk();
    let mark = p.mark();
    p.pocket.set_foreground(false);
    p.run(300.0);
    assert_eq!(p.connects, 1, "the same link throughout");
    assert_eq!(p.commands_since(mark), vec![], "only polls");
    assert!(p.walking_on());
    assert_eq!(p.walk(), walk, "the same walk");
    assert!(p.pocket.state().session.duration_seconds >= 300);
}

#[test]
fn a_killed_process_adopts_the_moving_belt_and_never_starts_it() {
    let mut p = Phone::walking();
    p.kill_and_reopen();
    assert!(
        p.pocket.state().hold_auto_start,
        "a fresh deck holds the start"
    );
    let mark = p.mark();
    p.run(60.0);
    assert_eq!(p.connects, 2, "reconnected to the remembered treadmill");
    assert_eq!(p.phase(), PhoneLinkPhase::Linked);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert_eq!(p.stops_since(mark), 0);
    assert!(p.walking_on(), "the walk carries on");
    assert_eq!(p.pocket.state().last_status, MachineStatus::Running);
    assert!(p.walk().is_some(), "the moving belt is adopted as a walk");
    assert!(!p.pocket.state().hold_auto_start, "seen moving");
}

#[test]
fn a_killed_process_leaves_a_still_belt_still() {
    let mut p = Phone::linked();
    p.run(10.0);
    p.kill_and_reopen();
    let mark = p.mark();
    p.run(120.0);
    assert_eq!(p.connects, 2);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.deck.belt_still());
    assert!(p.pocket.state().hold_auto_start);
    assert!(p.walk().is_none());
}

#[test]
fn a_killed_process_leaves_a_paused_belt_paused() {
    let mut p = Phone::walking();
    p.press(DeckCommand::Pause);
    p.run(10.0);
    assert_eq!(p.deck.status_code(), 10, "paused");
    p.kill_and_reopen();
    let mark = p.mark();
    p.run(120.0);
    assert_eq!(p.connects, 2);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.deck.belt_still());
    assert!(p.pocket.state().hold_auto_start);
}

/// Bluetooth off and on again inside the engine's dropout grace (30 s): the
/// same walk carries on. A longer gap is adopted as a new walk, as on the
/// desktop before its database resumes the old one.
#[test]
fn bluetooth_off_and_on_mid_walk_carries_on_the_same_walk() {
    let mut p = Phone::walking();
    let walk = p.walk();
    p.bluetooth_off();
    p.run(10.0);
    assert!(!p.linked);
    assert_eq!(p.phase(), PhoneLinkPhase::BluetoothOff);
    assert!(p.walking_on(), "the belt carries on without the phone");
    p.bluetooth_on();
    let mark = p.mark();
    p.run(30.0);
    assert_eq!(p.connects, 2);
    assert_eq!(p.phase(), PhoneLinkPhase::Linked);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.walking_on());
    assert_eq!(p.walk(), walk, "the same walk");
}

#[test]
fn bluetooth_off_and_on_with_a_still_belt_starts_nothing() {
    let mut p = Phone::linked();
    p.bluetooth_off();
    p.run(10.0);
    p.bluetooth_on();
    let mark = p.mark();
    p.run(120.0);
    assert_eq!(p.connects, 2);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.deck.belt_still());
    assert!(p.pocket.state().hold_auto_start);
}

/// The phone asleep with a stale subscription: frames stop while the link
/// reads as up. Dropped after 10 s and linked again; the walk carries on.
#[test]
fn a_silent_link_while_the_phone_sleeps_is_relinked_and_the_walk_carries_on() {
    let mut p = Phone::walking();
    let walk = p.walk();
    p.pocket.set_foreground(false);
    p.deck.mute();
    let mark = p.mark();
    p.run(9.0);
    assert_eq!(p.connects, 1, "not before 10 s");
    p.run(20.0);
    assert_eq!(p.connects, 2);
    assert_eq!(p.phase(), PhoneLinkPhase::Linked);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.walking_on());
    assert_eq!(p.walk(), walk);
}

/// One link at a time: while the PC holds the deck the phone says so and
/// keeps trying; once the PC lets go the phone links, and a moving belt
/// (started from the PC) is adopted, never started or changed.
#[test]
fn a_deck_held_by_the_pc_says_so_and_links_once_it_is_free() {
    let mut p = Phone::walking();
    // The PC takes the link over while the phone's process is gone.
    p.deck.drop_link();
    p.linked = false;
    p.deck.hold_elsewhere(true);
    p.kill_and_reopen();
    p.run(10.0);
    let v = p.pocket.link_view(p.t);
    assert_eq!(v.phase, PhoneLinkPhase::Relink);
    assert!(v.word.starts_with("RELINK "), "{}", v.word);
    assert_eq!(
        v.problem,
        [
            "Your treadmill did not take the link.",
            "Your treadmill takes one link at a time.",
            "Close Neon Strider on your PC and try again."
        ]
    );
    p.pocket.scan().unwrap();
    p.run(1.0);
    assert!(
        p.pocket.link_view(p.t).found.is_empty(),
        "a held deck stays hidden from a scan"
    );
    // The PC lets go.
    p.deck.hold_elsewhere(false);
    let mark = p.mark();
    p.run(30.0);
    assert!(p.linked);
    assert_eq!(p.phase(), PhoneLinkPhase::Linked);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.walking_on());
    assert!(p.walk().is_some());
}

/// The notification's DUMP is a stop like any other, and FORGET lets the
/// link go without touching the belt.
#[test]
fn dump_stops_the_belt_and_forget_leaves_the_deck_alone() {
    let mut p = Phone::walking();
    p.press(DeckCommand::Stop);
    p.run(20.0);
    assert!(p.deck.belt_still());
    assert!(p.walk().is_none());
    let mark = p.mark();
    p.pocket.forget().unwrap();
    p.run(30.0);
    assert!(!p.linked);
    assert_eq!(p.connects, 1, "no reconnect after FORGET");
    assert_eq!(p.commands_since(mark), vec![]);
    assert_eq!(p.phase(), PhoneLinkPhase::Idle);
}

/// A whole walk on the phone (#559): ENGAGE, ten minutes, a pause, END. The
/// walk saves to the phone's database with its samples, with DATA_HAVEN on
/// it waits in the outbox, signed in or not, and the next sync sends it.
#[test]
fn a_phone_walk_saves_and_waits_in_the_outbox() {
    let book = Book::default();
    book.set("labs_data_haven", "true");
    let mut p = Phone::linked_with(book.clone());
    p.press(DeckCommand::ToggleStart);
    p.run(600.0);
    let walk = p.walk().expect("a walk");
    assert!(walk > 0, "a saved walk, not an in-memory one");
    p.press(DeckCommand::Pause);
    p.run(10.0);
    assert_eq!(p.walk(), Some(walk), "a pause keeps the walk");
    p.press(DeckCommand::Stop);
    p.run(20.0);
    assert!(p.deck.belt_still());
    assert!(p.walk().is_none());
    assert_eq!(p.pocket.saved_walks(), 1);
    assert_eq!(book.count("SELECT COUNT(*) FROM sessions"), 1);
    let metres: f64 = book
        .db(|c| c.query_row("SELECT distance_meters FROM sessions", [], |r| r.get(0)))
        .unwrap();
    assert!(
        metres > 50.0,
        "{metres} m in ten minutes at the start speed"
    );
    assert!(book.count("SELECT COUNT(*) FROM samples") >= 550);
    assert_eq!(
        book.count("SELECT COUNT(*) FROM cloud_outbox WHERE kind = 'walk'"),
        1
    );
    assert!(p.db.get(neon_core::pocket::KEY_OPEN_WALK).is_none());

    // The next sync pass sends it, as the PC's backup worker would, and the
    // walk counts as backed up.
    let fake = crate::cloud::firestore::test_support::FakeFirestore::default();
    let target = crate::cloud::firestore::Target {
        project_id: "demo-p".into(),
        database_id: "(default)".into(),
        uid: "u1".into(),
    };
    let sent = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(neon_core::pocket_haven::push_pass(
            &fake,
            &book,
            &target,
            "tok",
            neon_core::util::now_ms(),
        ))
        .unwrap();
    assert_eq!(sent, 1);
    assert!(
        fake.bodies().len() >= 2,
        "the session, then its sample chunks"
    );
    assert_eq!(book.count("SELECT COUNT(*) FROM cloud_outbox"), 0);
    assert_eq!(
        book.count("SELECT COUNT(*) FROM sessions WHERE cloud_synced_ms IS NOT NULL"),
        1
    );
}

/// With DATA_HAVEN off the walk is kept on the phone only.
#[test]
fn with_data_haven_off_a_phone_walk_stays_on_the_phone() {
    let mut p = Phone::walking();
    p.press(DeckCommand::Stop);
    p.run(20.0);
    assert_eq!(p.book.count("SELECT COUNT(*) FROM sessions"), 1);
    assert_eq!(p.book.count("SELECT COUNT(*) FROM cloud_outbox"), 0);
}

/// A process killed mid-walk leaves its walk saved as last flushed: the next
/// start ends it and queues it, and the adopted belt is a new walk.
#[test]
fn a_walk_left_open_by_a_killed_process_ends_at_the_next_start() {
    let book = Book::default();
    book.set("labs_data_haven", "true");
    let mut p = Phone::linked_with(book.clone());
    p.press(DeckCommand::ToggleStart);
    p.run(120.0);
    let first = p.walk().unwrap();
    p.kill_and_reopen();
    assert_eq!(
        book.count("SELECT COUNT(*) FROM cloud_outbox WHERE kind = 'walk'"),
        1,
        "the walk left open is queued"
    );
    p.run(30.0);
    let second = p.walk().expect("the moving belt is adopted");
    assert_ne!(second, first);
    assert_eq!(
        p.db.get(neon_core::pocket::KEY_OPEN_WALK),
        Some(second.to_string())
    );
}

/// DATA_HAVEN brings the PC's calibration for the treadmill mid-walk (#559):
/// the running belt keeps going untouched, and the points load once the walk
/// has ended and the belt is still.
#[test]
fn a_calibration_from_the_pc_waits_for_a_still_belt() {
    let mut p = Phone::walking();
    let before = p.pocket.state().calibration_points.len();
    p.db.put(
        "calibrationPoints:C0FFEE001122",
        r#"[{"speed":3.0,"stride_length_cm":62.0,"distance_scale":1.08}]"#,
    )
    .unwrap();
    neon_core::pocket_haven::note_treadmills_changed();
    let mark = p.mark();
    p.run(30.0);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.walking_on());
    assert_eq!(
        p.pocket.state().calibration_points.len(),
        before,
        "not while the belt runs"
    );
    p.press(DeckCommand::Stop);
    p.run(20.0);
    assert!(p.deck.belt_still());
    assert_eq!(p.pocket.state().calibration_points.len(), 1);
    let mark = p.mark();
    p.run(30.0);
    assert!(!p.moved_belt_since(mark), "loading it starts nothing");
}

/// GROUND_TRUTH on the phone (#561): BELT_LOOP, the guided walk's RUN on
/// the slowest speed, taps as the belt mark passes, the point saved under the
/// treadmill's key in the phone's database, and GAIT_SYNC offered next. Only
/// RUN moves the belt; the taps, UNDO and closing the run send nothing that
/// could, and the walk's own STOP is the one stop.
#[test]
fn ground_truth_on_the_phone_measures_and_saves_a_point() {
    use neon_core::pocket_calibration::CalibrationPress as Cal;
    let mut p = Phone::linked();
    neon_core::calibration::close_all();
    let at = p.t;
    p.pocket.calibrate(&Cal::SetBelt { cm: 300.0 }, at).unwrap();
    assert_eq!(p.db.get("beltLoop:C0FFEE001122").as_deref(), Some("300"));
    let view = p.pocket.calibration_view();
    assert_eq!(view.belt_cm, Some(300.0));
    assert!(view.guide_offered);

    let mark = p.mark();
    p.pocket
        .calibrate(&Cal::GuideStart { top_kmh: 4.0 }, at)
        .unwrap();
    p.run(5.0);
    assert!(!p.moved_belt_since(mark), "the walk plans, RUN moves");
    let guide = p.pocket.calibration_view().guide.expect("the walk is open");
    assert!(
        guide.buttons[0].label.starts_with("RUN "),
        "{:?}",
        guide.buttons
    );

    p.pocket.calibrate(&Cal::GuideRun, p.t).unwrap();
    p.run(25.0);
    let kmh = p.deck.speed_kmh();
    assert!(p.deck.running_at(kmh) && kmh > 0.0, "{kmh} km/h");
    let view = p.pocket.calibration_view();
    assert!(view.listening);
    assert_eq!(view.run.as_ref().unwrap().word, "SPIN_UP");

    // The belt really runs 5 % slower than the deck says.
    let mark = p.mark();
    for _ in 0..12 {
        let real_ms = p.pocket.state().hardware_speed / 1.05 / 3.6;
        p.pocket.calibrate(&Cal::Tap, p.t).unwrap();
        p.run(3.0 / f64::from(real_ms));
    }
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    let view = p.pocket.calibration_view();
    let run = view.run.expect("the run stays open on its result");
    assert_eq!(run.word, "MEASURED");
    assert!(run.lines[0].contains("slower"), "{:?}", run.lines);
    assert!(run.steps_offer.is_some(), "GAIT_SYNC is offered");
    assert_eq!(
        run.buttons[0].label, "COUNT STEPS",
        "the sim deck counts the walker"
    );
    assert!(!view.listening);
    let saved = p.db.get("calibrationPoints:C0FFEE001122").expect("saved");
    assert!(saved.contains("distance_scale"), "{saved}");
    assert_eq!(p.pocket.state().calibration_points.len(), 1);
    assert!(view
        .guide
        .unwrap()
        .chips
        .iter()
        .any(|c| c.mark == neon_core::pocket_calibration::ChipMark::Saved));

    // UNDO takes the point back, and nothing moves the belt.
    let mark = p.mark();
    p.pocket.calibrate(&Cal::Undo, p.t).unwrap();
    p.run(3.0);
    assert!(p.pocket.state().calibration_points.is_empty());
    assert_eq!(
        p.db.get("calibrationPoints:C0FFEE001122").as_deref(),
        Some("[]")
    );
    p.pocket.calibrate(&Cal::RunClose, p.t).unwrap();
    p.pocket.calibrate(&Cal::GuideEnd, p.t).unwrap();
    p.run(3.0);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    assert!(p.deck.running_at(kmh), "closing leaves the belt going");
    assert!(p.pocket.calibration_view().run.is_none());
    p.press(DeckCommand::Stop);
    p.run(15.0);
    assert!(p.deck.belt_still());
}

/// GAIT_SYNC on the phone: COUNT STEPS on a measured run, then the user
/// only walks; the deck's count settles the stride about a minute in and it
/// saves with the point, never moving the belt.
#[test]
fn gait_sync_on_the_phone_counts_the_decks_steps() {
    use neon_core::pocket_calibration::CalibrationPress as Cal;
    let mut p = Phone::linked();
    neon_core::calibration::close_all();
    p.pocket
        .calibrate(&Cal::SetBelt { cm: 300.0 }, p.t)
        .unwrap();
    p.pocket
        .calibrate(&Cal::GuideStart { top_kmh: 4.0 }, p.t)
        .unwrap();
    p.pocket.calibrate(&Cal::GuideRun, p.t).unwrap();
    p.run(25.0);
    for _ in 0..12 {
        let real_ms = p.pocket.state().hardware_speed / 0.95 / 3.6;
        p.pocket.calibrate(&Cal::Tap, p.t).unwrap();
        p.run(3.0 / f64::from(real_ms));
    }
    let stride_before = p.pocket.state().calibration_points[0].stride_length_cm;
    let mark = p.mark();
    p.pocket.calibrate(&Cal::StepsStart, p.t).unwrap();
    assert!(
        p.pocket.calibration_view().listening,
        "TAP INSTEAD stays open"
    );
    p.run(150.0);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    let view = p.pocket.calibration_view();
    let steps = view.run.unwrap().steps.expect("the footstep phase");
    assert!(
        steps.lines[0].contains("from your treadmill's count. Saved."),
        "{:?}",
        steps.lines
    );
    let point = &p.pocket.state().calibration_points[0];
    assert_eq!(point.stride_runs, 1);
    assert_ne!(point.stride_length_cm, stride_before);
    let saved = p.db.get("calibrationPoints:C0FFEE001122").unwrap();
    assert!(saved.contains("\"stride_runs\":1"), "{saved}");
    neon_core::calibration::close_all();
}

/// Unlinked, RUN is refused with a sentence and nothing is sent.
#[test]
fn ground_truth_needs_the_treadmill_linked_to_run() {
    use neon_core::pocket_calibration::CalibrationPress as Cal;
    let mut p = Phone::linked();
    neon_core::calibration::close_all();
    let at = p.t;
    p.pocket.calibrate(&Cal::SetBelt { cm: 300.0 }, at).unwrap();
    p.pocket
        .calibrate(&Cal::GuideStart { top_kmh: 4.0 }, at)
        .unwrap();
    p.pocket.forget().unwrap();
    p.run(3.0);
    assert!(!p.linked);
    assert_eq!(
        p.pocket.calibrate(&Cal::GuideRun, p.t).unwrap_err(),
        "Link your treadmill first."
    );
    let guide = p.pocket.calibration_view().guide.unwrap();
    assert!(guide.buttons.iter().all(|b| b.press != Cal::GuideRun));
    assert!(p.pocket.calibrate(&Cal::SetBelt { cm: 20.0 }, p.t).is_err());
    neon_core::calibration::close_all();
}

/// HEART_LINK on the phone (#581): a watch broadcasting heart rate links
/// beside the treadmill. Its reading saves with each sample and the walk's
/// average and maximum, and waits in the outbox with the walk. It only
/// reads: a pulse far above any zone, the watch going quiet and coming back,
/// none of it sends anything but polls.
#[test]
fn a_watch_links_beside_the_treadmill_and_its_heart_rate_saves_with_the_walk() {
    let book = Book::default();
    book.set("labs_data_haven", "true");
    let mut p = Phone::linked_with(book.clone());
    p.with_watch(110);
    assert_eq!(p.connects, 1, "the treadmill's link is untouched");
    p.press(DeckCommand::ToggleStart);
    p.run(40.0);
    p.kmh = p.deck.speed_kmh();
    let walk = p.walk().expect("a walk");
    let mark = p.mark();
    p.watch = Some(190);
    p.run(120.0);
    // The watch stops broadcasting for a while, then starts again.
    p.watch = None;
    p.run(30.0);
    assert_eq!(p.pocket.heart_view(p.t).bpm, None);
    p.watch = Some(130);
    p.pocket.set_foreground(false);
    p.run(90.0);
    assert!(p.watch_links >= 2, "linked again with the screen off");
    assert_eq!(p.pocket.heart_view(p.t).bpm, Some(130));
    // A pulse of 190 on a manual walk moves nothing: only a program's zone
    // step trims, and only a moving belt (#560).
    assert_eq!(p.commands_since(mark), vec![], "only polls");
    assert!(p.walking_on());
    assert_eq!(p.walk(), Some(walk), "the same walk");
    p.press(DeckCommand::Stop);
    p.run(20.0);
    let with_hr = book.count("SELECT COUNT(*) FROM samples WHERE heart_rate IS NOT NULL");
    let without = book.count("SELECT COUNT(*) FROM samples WHERE heart_rate IS NULL");
    assert!(with_hr > 200, "{with_hr} samples with a reading");
    assert!(without > 10, "the quiet spell is a gap: {without}");
    let (avg, max): (Option<i64>, Option<i64>) = book
        .db(|c| {
            c.query_row(
                "SELECT avg_heart_rate, max_heart_rate FROM sessions",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .unwrap();
    assert_eq!(max, Some(190));
    let avg = avg.expect("an average");
    assert!((110..190).contains(&avg), "{avg}");
    assert_eq!(
        book.count("SELECT COUNT(*) FROM cloud_outbox WHERE kind = 'walk'"),
        1
    );
}

/// The app off screen with no treadmill linked lets the watch go, so the
/// foreground service can stop; nothing reaches the deck either way.
#[test]
fn off_screen_with_no_treadmill_the_watch_is_let_go() {
    let mut p = Phone::linked();
    p.with_watch(100);
    let mark = p.mark();
    p.pocket.forget().unwrap();
    p.run(5.0);
    assert!(!p.linked);
    assert!(p.watch_linked, "on screen it stays");
    p.pocket.set_foreground(false);
    p.run(5.0);
    assert!(!p.watch_linked);
    let (plan, _) = p.pocket.tick(p.t);
    assert!(!plan.keep_alive, "nothing left to keep");
    assert_eq!(p.commands_since(mark), vec![]);
}

/// The phone's session documents in a fake Firestore's commits, newest last,
/// read back as the PC's pull reads them.
fn walks_sent(
    fake: &crate::cloud::firestore::test_support::FakeFirestore,
) -> Vec<neon_core::cloud::firestore::CloudWalk> {
    use neon_core::cloud::firestore;
    fake.bodies()
        .iter()
        .flat_map(|b| b["writes"].as_array().cloned().unwrap_or_default())
        .filter_map(|w| {
            let doc = firestore::parse_get(200, &w["update"].to_string()).ok()??;
            firestore::walk_from_doc(&doc)
        })
        .collect()
}

/// Strava from the phone (#582): a phone walk goes up once, from the phone;
/// its Strava id reaches the PC through DATA_HAVEN, so the PC shows it
/// uploaded and its auto-sync leaves it out; a PC walk pulled to the phone
/// is never sent from the phone.
#[test]
fn a_phone_walk_goes_to_strava_once_and_a_pc_walk_never_from_the_phone() {
    use neon_core::cloud::pull;
    use neon_core::pocket_haven::Secrets;
    use neon_core::pocket_strava::{
        self,
        test_support::{FakeStrava, Keys},
        PocketStrava,
    };
    use std::sync::atomic::Ordering;

    let book = Book::default();
    book.set("labs_data_haven", "true");
    book.set(pocket_strava::KEY_LABS, "true");
    book.set(pocket_strava::KEY_AUTO_SYNC, "true");
    book.set(
        pocket_strava::KEY_SINCE,
        &(neon_core::util::now_ms() - 60_000).to_string(),
    );
    book.set(pocket_strava::KEY_CLIENT_ID, "12345");
    let keys = Keys::default();
    keys.put(pocket_strava::SECRET_CLIENT_SECRET, "s3cret");
    keys.put(
        pocket_strava::SECRET_AUTH,
        r#"{"accessToken":"a","refreshToken":"r","expiresAt":9999999999,"scope":"read,activity:write"}"#,
    );

    // A walk on the phone, ended.
    let mut p = Phone::linked_with(book.clone());
    p.press(DeckCommand::ToggleStart);
    p.run(600.0);
    p.press(DeckCommand::Stop);
    p.run(20.0);
    assert_eq!(book.count("SELECT COUNT(*) FROM sessions"), 1);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let firestore = crate::cloud::firestore::test_support::FakeFirestore::default();
    let target = crate::cloud::firestore::Target {
        project_id: "demo-p".into(),
        database_id: "(default)".into(),
        uid: "u1".into(),
    };
    let push = |fake: &crate::cloud::firestore::test_support::FakeFirestore| {
        rt.block_on(neon_core::pocket_haven::push_pass(
            fake,
            &book,
            &target,
            "tok",
            neon_core::util::now_ms(),
        ))
        .unwrap()
    };
    assert_eq!(push(&firestore), 1, "the walk reaches the cloud");

    // Past the merge window and the watch grace, the phone's pass sends it once.
    let strava = FakeStrava::default();
    let live = std::sync::Mutex::new(PocketStrava::default());
    let later = || chrono::Local::now() + chrono::Duration::minutes(16);
    let sent = |manual| {
        rt.block_on(pocket_strava::pass(
            &strava, &live, &book, &keys, manual, later,
        ))
        .unwrap()
    };
    assert_eq!(sent(false), 1);
    assert_eq!(sent(false), 0);
    assert_eq!(sent(true), 0);
    assert_eq!(
        strava.uploads.load(Ordering::Relaxed),
        1,
        "one upload per walk"
    );

    // DATA_HAVEN sends the Strava id; the PC's pull takes it.
    let firestore2 = crate::cloud::firestore::test_support::FakeFirestore::default();
    assert_eq!(push(&firestore2), 1);
    let phone_walk = walks_sent(&firestore2)
        .pop()
        .expect("the totals with the Strava id");
    assert_eq!(phone_walk.totals.strava_id.as_deref(), Some("4242"));
    let mut pc = crate::persistence::memory_db();
    pull::store_walk(
        &mut pc,
        &phone_walk,
        &[],
        0,
        None,
        neon_core::util::now_ms(),
    )
    .unwrap();
    let pc_sessions: Vec<crate::persistence::Session> = {
        let mut stmt = pc
            .prepare(&format!(
                "SELECT {} FROM sessions",
                crate::persistence::SESSION_COLS
            ))
            .unwrap();
        let rows = stmt
            .query_map([], crate::persistence::session_from_row)
            .unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    };
    assert_eq!(pc_sessions.len(), 1);
    assert!(
        pc_sessions[0].from_device.is_some(),
        "recorded on the phone"
    );
    assert!(
        crate::strava_plan::is_uploaded(&pc_sessions[0].strava_id),
        "History shows it uploaded"
    );
    let far = neon_core::util::now_ms() + 3_600_000;
    assert!(
        crate::strava_plan::select_walks(&pc_sessions, None, 0, 10, far).is_empty(),
        "the PC's auto-sync never sends it"
    );
    // Even before its Strava id arrives, the PC leaves the phone's walk out.
    let mut not_yet = pc_sessions[0].clone();
    not_yet.strava_id = None;
    assert!(crate::strava_plan::select_walks(&[not_yet], None, 0, 10, far).is_empty());

    // A PC walk pulled to the phone stays the PC's to upload.
    let mut pc_walk = phone_walk.clone();
    pc_walk.cloud_id = "pc-walk-1".into();
    pc_walk.device_id = "pc-device".into();
    pc_walk.totals.strava_id = None;
    pc_walk.totals.end_ms = neon_core::util::now_ms() - 1_000;
    book.db(|c| pull::store_walk(c, &pc_walk, &[], 0, None, neon_core::util::now_ms()))
        .unwrap();
    let calls = strava.log.lock().unwrap().len();
    assert_eq!(sent(false), 0);
    assert_eq!(sent(true), 0);
    assert_eq!(
        strava.log.lock().unwrap().len(),
        calls,
        "no request for a PC walk"
    );
    assert_eq!(
        book.count("SELECT COUNT(*) FROM sessions WHERE source_device_id IS NOT NULL AND strava_id IS NULL"),
        1
    );
}

// ---- Programs from the phone (#560) ----

fn step(minutes: f32, kmh: f32) -> ProgramStep {
    ProgramStep {
        duration_minutes: Some(minutes),
        speed_kmh: kmh,
        incline_pct: 0.0,
        zone: None,
        kind: None,
        pulse_end: None,
    }
}

impl Phone {
    /// Save a program from the phone's editor and RUN it.
    fn run_program(&mut self, name: &str, steps: Vec<ProgramStep>) -> u32 {
        let id = self
            .pocket
            .save_program(Program {
                id: 0,
                name: name.into(),
                steps,
                repeat_every_minutes: None,
                note: None,
            })
            .unwrap();
        self.press(DeckCommand::ProgramRun { id, minutes: None });
        id
    }

    /// The running program's step (zero-based) and whether it waits for GO.
    fn program_step(&self) -> Option<(u32, Option<ProgramWait>)> {
        self.pocket
            .state()
            .active_program()
            .map(|a| (a.step_index, a.wait))
    }

    fn starts_since(&self, mark: usize) -> bool {
        self.commands_since(mark)
            .iter()
            .any(|k| matches!(k, PacketKind::HandshakeReady | PacketKind::HandshakeStart))
    }
}

/// An interval program: 2 minutes at 3.0, 2 at 4.0, 2 at 3.0 km/h.
fn intervals() -> Vec<ProgramStep> {
    vec![step(2.0, 3.0), step(2.0, 4.0), step(2.0, 3.0)]
}

#[test]
fn a_program_runs_its_steps_with_the_app_in_the_background() {
    let mut p = Phone::linked();
    p.run_program("Phone intervals", intervals());
    p.run(60.0);
    assert!(p.deck.running_at(3.0), "{} km/h", p.deck.speed_kmh());
    let walk = p.walk();
    p.pocket.set_foreground(false);
    let mark = p.mark();
    p.run(100.0);
    assert_eq!(p.program_step(), Some((1, None)), "on to the second step");
    assert!(p.deck.running_at(4.0), "{} km/h", p.deck.speed_kmh());
    assert!(
        !p.starts_since(mark),
        "a step between moving speeds starts nothing"
    );
    assert_eq!(p.stops_since(mark), 0);
    assert_eq!(p.walk(), walk, "the same walk");
    assert_eq!(p.connects, 1, "the same link");
}

#[test]
fn a_killed_process_carries_the_program_on_at_the_same_step() {
    let mut p = Phone::linked();
    let id = p.run_program("Phone intervals", intervals());
    p.run(150.0);
    assert_eq!(p.program_step(), Some((1, None)));
    assert!(p.deck.running_at(4.0));
    p.kill_and_reopen();
    let mark = p.mark();
    p.run(30.0);
    assert_eq!(p.connects, 2, "reconnected");
    let a = p
        .pocket
        .state()
        .active_program()
        .expect("the program carries on");
    assert_eq!((a.program_id, a.step_index, a.paused), (id, 1, false));
    assert!(p.deck.running_at(4.0), "{} km/h", p.deck.speed_kmh());
    assert!(!p.starts_since(mark), "{:?}", p.commands_since(mark));
    assert_eq!(p.stops_since(mark), 0);
    // And on to its next step on time.
    p.run(90.0);
    assert_eq!(p.program_step(), Some((2, None)));
    assert!(p.deck.running_at(3.0), "{} km/h", p.deck.speed_kmh());
}

#[test]
fn a_killed_process_counts_the_time_it_was_dead_in_the_step() {
    // Step 2 (4 km/h) runs from 2:00 to 4:00. The process dies 30 s into it
    // and is dead for 60 s with the belt running, so 30 s of the step are
    // left at the reopen, as on the wall clock (#611).
    let mut p = Phone::linked();
    p.run_program("Phone intervals", intervals());
    p.run(150.0);
    assert_eq!(p.program_step(), Some((1, None)));
    p.kill_and_reopen_after(60.0);
    p.run(20.0);
    assert_eq!(p.program_step(), Some((1, None)), "still the same step");
    assert!(p.deck.running_at(4.0), "{} km/h", p.deck.speed_kmh());
    p.run(15.0);
    assert_eq!(
        p.program_step(),
        Some((2, None)),
        "the dead minute counted in the step"
    );
    p.run(10.0);
    assert!(p.deck.running_at(3.0), "{} km/h", p.deck.speed_kmh());
}

#[test]
fn a_program_whose_belt_stopped_while_the_process_was_dead_waits_for_go() {
    let mut p = Phone::linked();
    p.run_program("Phone intervals", intervals());
    p.run(150.0);
    p.deck.drop_link();
    p.linked = false;
    let t = p.t;
    p.deck.press_stop(t);
    p.kill_and_reopen();
    let mark = p.mark();
    p.run(60.0);
    assert_eq!(p.program_step(), Some((1, Some(ProgramWait::BeltStill))));
    assert!(p.deck.belt_still());
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    p.press(DeckCommand::ProgramResume);
    p.run(40.0);
    assert!(
        p.deck.running_at(4.0),
        "GO starts the step: {} km/h",
        p.deck.speed_kmh()
    );
}

#[test]
fn a_rest_step_waits_for_go_and_go_walks_on() {
    let mut p = Phone::linked();
    p.run_program(
        "Rest then walk",
        vec![step(1.0, 3.0), step(1.0, 0.0), step(2.0, 3.0)],
    );
    p.run(70.0);
    assert_eq!(p.program_step().map(|s| s.0), Some(1));
    p.run(80.0);
    assert_eq!(
        p.program_step(),
        Some((2, Some(ProgramWait::HoldComplete))),
        "the walk after the rest waits"
    );
    let mark = p.mark();
    p.run(60.0);
    assert!(p.deck.belt_still());
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    p.press(DeckCommand::ProgramResume);
    p.run(40.0);
    assert!(p.deck.running_at(3.0), "{} km/h", p.deck.speed_kmh());
    assert_eq!(p.program_step(), Some((2, None)));
}

#[test]
fn a_heart_zone_on_the_phone_trims_a_moving_belt_and_never_starts_it() {
    let mut p = Phone::linked();
    p.with_watch(185);
    let mut zoned = step(10.0, 4.0);
    zoned.zone = Some(neon_core::programs::HeartZone {
        low_pct: 60.0,
        high_pct: 70.0,
        trim: None,
    });
    p.run_program("Zone walk", vec![zoned]);
    p.run(200.0);
    assert!(
        p.deck.speed_kmh() < 4.0 && p.deck.speed_kmh() >= 3.0,
        "a pulse over the zone eases the belt: {} km/h",
        p.deck.speed_kmh()
    );
    p.press(DeckCommand::ProgramPause);
    p.run(20.0);
    let mark = p.mark();
    p.run(200.0);
    assert!(p.deck.belt_still(), "a zone never resumes a paused belt");
    assert!(!p.starts_since(mark));
}

/// Diagnostics on the phone (#561): the traffic recorder writes the
/// desktop's JSON Lines format into the folder the app names, and only
/// listens: recording sends nothing to the deck.
#[test]
fn the_phones_traffic_recorder_writes_the_desktops_format() {
    let mut p = Phone::walking();
    let dir = std::env::temp_dir().join(format!("neon-phone-traffic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mark = p.mark();
    let sent_before = p.sent.len();
    p.pocket
        .traffic_record(true, dir.to_str().unwrap(), "9.9.9", p.t)
        .unwrap();
    p.run(5.0);
    let view = p.pocket.traffic_view(p.t);
    assert!(view.recording);
    assert!(view.packets > 0, "polls and frames counted");
    p.pocket.traffic_record(false, "", "", p.t).unwrap();
    let view = p.pocket.traffic_view(p.t);
    assert!(!view.recording);
    assert_eq!(view.stop_reason, None);
    assert!(!p.moved_belt_since(mark), "{:?}", p.commands_since(mark));
    let polls = p.sent.len() - sent_before;

    let path = std::path::PathBuf::from(view.file_path.unwrap());
    assert!(path.starts_with(dir.join("traffic")));
    let lines: Vec<neon_core::traffic::TrafficLine> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(matches!(
        &lines[0],
        neon_core::traffic::TrafficLine::Header { app_version, .. } if app_version == "9.9.9"
    ));
    let tx = lines
        .iter()
        .filter(|l| matches!(l, neon_core::traffic::TrafficLine::Tx { .. }))
        .count();
    assert_eq!(tx, polls, "every packet the phone wrote");
    assert!(lines.iter().any(|l| matches!(
        l,
        neon_core::traffic::TrafficLine::Rx { uuid, .. } if uuid == "0000fff1-0000-1000-8000-00805f9b34fb"
    )));
    assert!(matches!(
        lines.last(),
        Some(neon_core::traffic::TrafficLine::End { .. })
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// DECK_PROFILE on the phone (#561): what a walk taught is kept under the
/// treadmill's key once the belt is still (so DATA_HAVEN carries it), and
/// FORGET clears it there too.
#[test]
fn deck_profile_on_the_phone_is_kept_when_still_and_forgotten_on_forget() {
    let mut p = Phone::walking();
    let key = "deckProfile:C0FFEE001122";
    assert!(
        p.pocket.deck_profile_view().learned > 0,
        "the start taught a speed"
    );
    assert_eq!(p.db.get(key), None, "not saved under a moving belt");
    p.press(DeckCommand::Stop);
    p.run(30.0);
    assert!(p.walk().is_none());
    assert!(p.db.get(key).is_some(), "kept once the belt is still");

    let mark = p.mark();
    p.pocket.deck_profile_forget().unwrap();
    p.run(2.0);
    assert_eq!(p.pocket.deck_profile_view().learned, 0);
    assert_eq!(p.db.get(key), None);
    assert!(!p.moved_belt_since(mark));
}

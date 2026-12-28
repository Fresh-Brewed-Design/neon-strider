# Neon Strider

Desktop app for controlling a FitShow Bluetooth treadmill, with a neon/cyberpunk UI,
an always-on-top HUD overlay, saved programs, session history, and Strava export.

## Stack

- **Tauri 2** (Rust backend) + **React 19** + **TypeScript** + **Vite 7**
- **Tailwind CSS 4**, **framer-motion**, **lucide-react**, **sonner**; Orbitron bundled via `@fontsource/orbitron`
- **ts-rs** generates TypeScript types for the IPC layer into `src/ipc/bindings/` (run `cargo test`); the same test run writes `SETTING_LIMITS.ts` there from `limits.rs`, the one source for the ranges dashboard fields offer, and `DEFAULT_APP_CONFIG.ts` from `AppConfig::default()` (`defaults.rs`), the one source for the settings the dashboard shows before Rust's saved ones load. `TEMPLATE_FIELDS.ts` (from `strava_template.rs`) is the Strava template field list the template help text shows.
  They are marked generated in `.gitattributes`. Regenerate, don't hand-merge: on a conflict there,
  take either side and run `cargo test` in `src-tauri/`. CI exports them afresh and fails if the
  committed files differ (changed, missing or stale).
- **Zustand** for state, **Zod** for schema validation
- Rust crates under `src-tauri/` own all Bluetooth I/O and BLE packet parsing.
- `src-tauri/` is a Cargo workspace (one `Cargo.lock`, one `target/`). `neon-core/` is the shared
  core: `protocol`, `engine`, `programs`, `calibration`, `heart_rate` decoding, `link` state, the
  session lifecycle, `persistence` with its migrations, Strava's pure `strava_plan`,
  `strava_template`, `strava_status` and `strava_oauth`, DATA_HAVEN's shared `cloud` (config sources, Firebase Auth REST, Firestore,
  the walks pull), with no Tauri, Bluetooth or OS code, so the Android app builds the same
  engine. The desktop crate keeps every old module path: `lib.rs` re-exports a core module, or
  declares its `*_host.rs` desktop half, which re-exports the core module and adds what needs the
  app (`AppHandle` signatures over `persistence::AppDb`, windows, `platform::WORDS`, the async
  runtime). Core test helpers sit behind its `test-support` feature, which the desktop crate's
  tests turn on (`sim.rs` stays in the desktop crate: it also drives the desk features). ts-rs
  writes both crates' bindings from one base (`TS_RS_EXPORT_DIR` in `.cargo/config.toml`).
  Android: the `uniffi` feature adds `neon-core/src/ffi.rs` (a `Deck` with a `DeckWriter`
  callback for bytes to the deck, link events, notifications, `DeckCommand` dispatch and a
  snapshot subset); `scripts/build-android-core.sh` builds arm64-v8a and x86_64 with cargo-ndk
  and writes the Kotlin bindings; `.github/workflows/android-core.yml` runs it and the core's
  tests on Ubuntu when the core or the workspace manifests change.
- **Android app** (`android/`, docs/android.md): Kotlin, Jetpack Compose, Material 3, built with
  the committed Gradle wrapper. Screens talk only to `deck/DeckGateway.kt` (the app's own snapshot
  and press types). Flavor `mock` implements it with `MockDeckGateway` (fake snapshots, no native
  library; Compose previews use `SampleSnapshots`); flavor `real` with `CoreDeckGateway` over
  neon-core's `Deck`, loading `libneon_core.so` from the script's `jniLibs` (never committed).
  The treadmill link (#558, HARDWARE_LINK) is
  neon-core's `pocket.rs` (engine beat, link plan, backoff, words; scenarios in `sim/phone.rs`)
  driven by the real flavor's `link/` (`GattTransport`, `GattQueue`, the connectedDevice
  `LinkService`); Kotlin moves bytes only. A walk on the phone (#559) saves to the phone's
  database through `pocket_walks.rs` (`WalkBook`: a row at the start, a sample a second, the
  totals every 5 s, `pocket_open_walk` for a walk a killed process left open) and, at its end,
  joins the outbox (neon-core's `cloud/outbox.rs`) and BIO_FEED's
  queue; each phone sync sends the outbox first (`pocket_haven::push_pass`, the desktop's
  documents and backoff), then pulls, including the treadmill profiles (`cloud/treadmills.rs`),
  which every link loads by `deck_profile::device_key` (a copy that arrives mid-walk waits for a
  still belt). HEART_LINK on the phone (#581) is neon-core's
  `pocket_heart.rs` (the sensor's scan, find, link and backoff beside the treadmill's, one scan at
  a time, `TickPlan.heart`) driven by `link/HeartTransport.kt`; its reading saves with the samples
  and reaches the engine's `heart_bpm` once a second only for a running program's zone, and the
  max heart rate is set on HEART_LINK (MAX_HR) or comes from the synced profile; one set on the
  phone goes up as `maxHeartRate` alone (#561, `firestore::Write::Patch`). Programs on the phone (#560) are neon-core's:
  `pocket.rs` keeps the list, last run and running program under the PC's keys (a killed process
  carries on at the same step), `Deck::save_program`/`program_editor` back the editor
  (`ui/ProgramDraft.kt` ports `draft.ts`; one step per row, a bottom sheet per step), the zone trim
  choice (ZONE_TILT) is always offered, the notification carries HOLD or GO, NEXT and END while
  a program runs, and `pocket_haven::programs_pass` syncs them both ways with the desktop's plan
  and documents (`cloud/items.rs`, `cloud/programs.rs`, moved into neon-core). Strava
  from the phone (#582, its own auto-sync
  `phone_strava_auto_sync`) is neon-core's `pocket_strava.rs` (the desktop's `strava_plan` over
  the phone's own walks only, the PC's synced Strava settings, HTTP with rustls; `Strava` in
  `ffi.rs`); the OAuth pieces and `strava_status` are neon-core's, shared with the PC. The device
  that recorded a walk uploads it: the PC refuses a walk from another device and the phone never
  sends a pulled one, except in the daily roll-up of a day whose first walk it recorded, which
  takes the other device's walks of that day (#593, `strava_plan::select_rollup_days`). Kotlin opens Strava's mobile sign-in, gets the redirect
  (`StravaCallbackActivity`), keeps the client secret and tokens in `KeystoreSecrets` and runs a
  pass each minute on screen and once after a walk through WorkManager. GROUND_TRUTH on the phone (#561, part one) is neon-core's
  `pocket_calibration.rs` (`CalibrationView`, `Deck::calibrate`: the desktop's calibration calls, Rust's
  words and the buttons each moment offers) drawn by `GroundTruthPanel.kt` on System; volume down taps
  while a run listens, and the points save under the treadmill's keys in the phone's database. Diagnostics
  on the phone (`DiagnosticsPanel.kt`) shows DECK_PROFILE with FORGET and TRAFFIC_TAP, neon-core's
  `traffic.rs` recorder (the desktop's `traffic.rs` re-exports it) writing into the app's external
  files. Live docks
  the belt controls at the bottom for one thumb; LIGHTS_ON
  (`phone_keep_awake`, on by default) keeps the screen on while the belt runs
  (`DeckView.keep_screen_on`); the notification shows time, distance and speed with STASIS
  and DUMP, never a start on a manual walk. DATA_HAVEN on the phone (#556) and BIO_FEED (#557, `bio_feed_enabled`, off by
  default) are neon-core's `pocket_haven.rs` (the account, the pull into the phone's database,
  History's totals, the Health Connect queue) exposed as `Haven`, with rustls for its TLS; Kotlin
  gets the Google ID token from Credential Manager, reads the PC's SHOW QR with Google's code
  scanner, keeps the sign-in in `KeystoreSecrets` and writes Health Connect's records
  (`bio/HealthRecords.kt`, a pure function; ids `neon-strider:<cloud_id>:<kind>`, version the
  walk's `updatedAtMs` plus `RECORD_FORMAT`; a walking session with notes and pause segments, and
  where allowed speed, elevation gained per climb and intensity, `HealthExtra`), leaving a walk to
  another app that already has it but for the belt's speed and climb (`bio/SameWalk.kt`,
  half its time covered by a watch's session, the rule of `strava_plan::find_duplicate`). The built-in project comes from Gradle build config, never committed.
  The UniFFI Kotlin bindings are committed in `app/src/real/kotlin/.../core/neon_core.kt`;
  regenerate them after an `ffi.rs` change (`android/README.md`), never hand-edit. The same
  workflow also checks the bindings match, builds both debug APKs with their unit tests and
  uploads them, on changes under `android/` too. THEME (#563, `phone_theme` via
  `pocket_theme.rs`, NEON by default) picks NEON or MATERIAL_YOU (wallpaper colours, system light or
  dark); the colour roles stay fixed tones in both, pinned by `ThemeContrastTest` at 4.5:1. Home screen widgets (#564, docs/android.md) are
  Jetpack Glance's (`widget/Widgets.kt`, words in `WidgetWords.kt`): DAILY_TOTAL, LAST 7 DAYS, LIVE (the
  notification's buttons; ENGAGE and RE-JACK open Live) and the program quick start, which opens
  Programs with the program PICKED; none runs on a timer. The Quick Settings tile, app shortcuts and the
  Android 16 Live Update (#565, `widget/DeckTileService.kt`, `widget/AppShortcuts.kt`, `TileWords`,
  `NotificationWords.chip`/`progress`) never start the belt: the tile pauses or opens Live, and on
  the lock screen GO and NEXT need an unlock. Wide
  windows (600 dp and up) get a navigation rail and two-pane Live; `-Pscreenshots` renders the
  theme previews to `app/build/screenshots`. The phone has none of the desk features (HUD,
  Neural flow, LIGHTS_OUT, eye-break and sit cards, shortcuts, GHOST_POD).

## Architecture

Rust is the source of truth. It connects over BLE, decodes the FitShow protocol, applies
calibration, runs programs (`programs.rs`) and the session lifecycle, and owns HUD config.
`lib.rs` is wiring only (plugins, tray, startup, link watchdog, window lifecycle). The engine
(`engine.rs`) speaks in typed values: `DeckAction` (a control verb from a window, the HUD or a
shortcut), `TargetSource` (which intent won), `PacketKind` (what a packet is, for the log), and
`protocol::Control` (byte 2 of a control packet).
`snapshot.rs` builds one `AppSnapshot` and emits it as `app-state` (on change, 2 s heartbeat);
`dispatch` takes one typed `Command`. It is split into `snapshot/`: `types` (snapshot and command
types), `hud` (HUD config and display list), `commands` (what each command does), `emitter`
(collecting and pushing the snapshot) and `frame` (what each window is sent: the hot parts on
every send, the cold ones in `COLD_KEYS` only when they change or the window just showed, and
nothing to a hidden window; `src/state/mergeAppState.ts` keeps the cold parts between full frames). The tray icon opens the dashboard; its right-click menu
(`snapshot/tray_menu.rs`: a pure model built from the snapshot, updated in place by the emitter;
the saved programs sit at its top level, the belt and program controls in DECK CONTROLS)
sends the HUD's own `Command`s for the belt and programs, so it adds no path that moves the belt,
and Hide HUD hides the HUD window until shown again or a card appears; its update item sends
`update_install` for the version on offer (`Install update vX.Y.Z`, also after "Not now"), else
`update_check`, and is greyed out while one runs; the windows are created
and placed by `dashboard.rs` and `hud.rs` (the dashboard is built hidden 3 s after startup and
lives as long as the app, #523: a close hides it, the page unmounts while hidden, and an open
places it, has the page mount afresh (`src/dashboard/windowLife.ts`) and shows it once the page
sends `Command::DashboardReady`; the tray click rule is `dashboard::tray_click_opens`; each open
logs its time to shown and to first paint) (`display.rs` turns Tauri's monitors into `placement`
geometry); `hooks.rs` holds what the global input hooks record and the shortcuts they fire.
Shortcuts are a setting (`shortcuts.rs`, System -> Shortcuts, `snapshot.shortcuts`): each
`hooks::Shortcut` has up to two keys (`KeyCombo`: the `KeyboardEvent.code` plus modifiers) or
none, saved under `shortcuts` over each OS's defaults (`platform::keys`: the key table, labels,
the rules a key must pass on each OS, and the defaults; on Windows the minify key comes from the
older `hud_minify_hotkey` setting until the first save). `platform::set_shortcuts` applies them
(the Windows hook's atomic table, or macOS Carbon hot keys, where `taken_shortcuts` lists the ones
another app holds); `shortcuts_recording` pauses them while the dashboard records a key.
Strava is Rust-owned too (`strava.rs` plus its `strava/` submodules: `settings`, `live`, `auth`,
`api`, `upload`, `worker` for the background auto-sync, `fallback` for the manual-upload TCX, and `today` for UPLINK TODAY (the button; DAILY_UPLINK is the rollup's switch), `strava_upload_today`: today's walks not on Strava yet sent now as one activity by the daily rollup's rules, `strava_plan::plan_today`, `snapshot.strava.today`;
`strava_plan.rs` pure logic, `strava_template.rs` title/description templates, whose fields cover every walk stat and collapse with their label and one separator when a walk has no value; `sessions.program_name`, migration 15, holds the names of the programs a walk ran, for Strava; `program_runs` their ids):
windows dispatch `strava_*` commands and read `snapshot.strava`; tokens never reach JS. The client secret and
tokens live in Windows Credential Manager (the Keychain on macOS; `secrets.rs`): a save the store refuses fails with
`NOT_SAVED_SECURELY` instead of going to the database; an older build's plaintext DB copy migrates
at startup, keeps working while the store fails (`snapshot.strava.login_storage` says so) and is
stripped from every backup (`backup.rs`).
DATA_HAVEN, the cloud account (#551, `snapshot.data_haven`, System -> LINKS), is Rust-owned too: `cloud/` holds the parts with no Tauri or OS calls (the built-in Firebase project from build-time `option_env!` variables, PKCE, Google's installed-app OAuth, Firebase Auth REST `signInWithIdp` and token refresh); the parts the phone shares (config sources, Firebase Auth REST, the stored `Login`, `firestore`, the walks `pull`) are neon-core's `cloud/` (#567), re-exported under the old paths, and `data_haven.rs` opens the browser, catches Google's redirect on a one-time `127.0.0.1` port and keeps only the Firebase refresh token, through `secrets.rs`. The Firebase ID token stays in memory; no Firebase SDK runs in a WebView, no token reaches a window, and the CSP stays closed. Signed in, every walk saved at its end backs up to Firestore (#552): `cloud/firestore.rs` builds the session and `sampleChunks` documents to `cloud/firestore.rules` and sends `documents:commit` over REST; neon-core's `cloud/outbox.rs` (the phone's walks use it too, #559) keeps what waits in `cloud_outbox` (neon-core's migration 25 also adds `sessions.cloud_id`, `cloud_synced_ms`, `cloud_chunks`) with retry backoff, a Strava upload sends the new totals and a delete a tombstone (the desktop halves queue them: `engine_host`'s save, `persistence_host`'s `delete_session` inside its transaction and `db_mark_uploaded`); `data_haven/backup.rs` is the worker, off the belt's, save's and Strava's paths; BACK UP HISTORY (`data_haven_back_up_history`) sends older walks at 5,000 writes a day; `snapshot.data_haven.backup` and `Session.backed_up` (History's marker) show it. SIM_DECK walks never upload. `data_haven/sync.rs` pulls what other devices changed (#554): every 5 minutes it reads device names and the walks changed since its cursor (`runQuery` on `updatedAtMs`), and `data_haven/pull.rs` stores another device's walk with its samples, `source_device_id` and device name (migration 26: `cloud_devices`), deletes on a tombstone and lets a change waiting in the outbox win; History says where such a walk was recorded (`Session.from_device`), DESK_SYNC counts it only on a desk day (`counted_walk_days`), the odometer, resume and Strava's auto-sync leave it out, and the belt reminder counts it (one belt; its service date syncs as the profile's `beltServiceAtMs`, #561, and the pure maths is neon-core's `maintenance.rs`, which the phone's History shows as BELT_SERVICE with MARK SERVICED). The same pass syncs programs, treadmill profiles and personal settings both ways (#553): `cloud/items.rs` plans last-writer-wins per item from `cloud_items` (migration 26), `data_haven/items.rs` builds and applies the documents (a treadmill in use waits for a still belt, then `bluetooth::reload_treadmill`; a running program's tombstone waits), and `data_haven/keys.rs` lists which setting syncs and which stays, checked against every key in the code and against docs/cloud.md. A Firebase project of the user's own (#568) replaces the built-in one while set: `cloud::config::OwnProject` reads and checks the pasted web config (setting `data_haven_project`), email and password sign in through `signInWithPassword` (the `Password` command field never prints or serializes), `cloud/check.rs` is TEST, and SHOW QR's matrix comes from the `qrcode` crate (`snapshot.data_haven.project`). See docs/cloud.md and docs/cloud-setup.md.
Auto-update is Rust-owned too (`update.rs`, `tauri-plugin-updater`; no window has updater
permissions and the CSP stays closed): it checks `latest.json` on the newest GitHub release 30 s
after startup and hourly or on `update_check`, joins the notes of every
release since the installed one from GitHub's public releases list (falling back to
`latest.json`'s notes), and feeds `snapshot.update`. `update_install` downloads and verifies,
saves the notes for "What's new" and the running program, then runs the installer in passive
mode, which exits the app and reopens it. It sends nothing to the treadmill: the belt keeps
going while the app is closed (a few seconds, with no HUD or shortcuts), the reconnect adopts
it as the same session, and a running program carries on at the same step, its timer counting
the time the app was closed. Background check failures only show in System -> Updates.
With "Install automatically" on (default, `update_auto_install`), the scheduler (5 s tick) installs an
offered update by itself only when the belt has been still with no program (walking, resting,
paused or waiting for GO), start or countdown/stopping for 10 minutes, the PC has had no input
for 5 (`platform::input_idle_for`), and no app has used the microphone (`calls::mic`, a call) and
Windows hasn't said presenting (`presenting::presenting_now`, whatever the hold-cards switch) for 5;
at most once a local calendar day (`update_auto_day`, saved right before the installer runs, so it
survives the restart); an offer from a check over 5 minutes old is checked again first, so the
newest version goes in. `auto_install` is the pure rule, and it runs again right before the
installer starts. While it's on there is no HUD UPDATE READY card (`show_hud_card`; the dot on
System and the tray icon is the only sign) and "What's new" never opens the dashboard by itself:
it shows the next time the dashboard is opened, with any still-unread notes kept below the new
ones (`notes_with_unread`). Switched off, the card and the self-opening "What's new" work as before.
The installer is per-user NSIS; "launch at login" (`get/set_launch_at_login`, through `platform`: the autostart plugin on Windows, an SMAppService Login Item on macOS) and single-instance are Rust plugins.
`traffic.rs` is the Diagnostics traffic recorder: while switched on (`traffic_record`, off at every
start) `bluetooth.rs` hands it every packet written and every notification received, and it appends
them as JSON Lines to `logs/traffic/` (format in docs/protocol.md); it never sends anything.
POLL_RATE beside it (`traffic_poll_rate`, `OrchestratorState::poll_every`, `engine::POLL_CHOICES_MS`:
150, 100, 50, 300 or 600 ms, not saved, 150 at every start, `snapshot.traffic.poll_ms`) sets how often the
engine polls the deck while the belt moves (`poll_interval`; 150 ms by default, the fastest the deck keeps
up with, see docs/protocol.md "Poll rate"; a still belt stays at `POLL_STILL`, 600 ms), for recordings
that time the deck's own updates; each recording notes it. Commands keep `COMMAND_GAP` from each
other (`last_command_time`) at any rate, and a due command goes before a due poll. ADD POLL_TEST
under it (`traffic_poll_test_add`, `traffic::add_poll_test`) saves POLL_TEST to Programs once, never
started: a minute each at 2, 3 and 4 km/h (held to the deck and STRIDE_FIT), a 0 km/h minute, then
3 km/h after GO, the hardware run of the sim scenario `poll_test_runs_at_the_fastest_poll_rate`.
`sim.rs` (tests and dev builds, never release) is a simulated deck that answers the engine's bytes
like the real one, and runs scenario tests of the real engine and programs against it; add a
scenario there for any change to how the app drives the belt. In dev builds (`npm run tauri dev`)
the Bluetooth scan lists `SIM_DECK // simulated treadmill`: `sim_link.rs` puts the same deck behind
`bluetooth::DeckLink` (the seam the worker and status listener use for the real BLE deck), so the
whole app runs with no hardware; `connection.simulated` shows a SIM tag on the HUD and dashboard.
Its walks stay in memory (no History, odometer or Strava); connecting it saves it as the treadmill
to reconnect to, in the dev database. Both modules are behind
`cfg(debug_assertions)`, so release builds never list it and `simulated` is always false.
Dev builds run under their own identifier (`lib.rs` `DEV_IDENTIFIER`,
`com.freshbreweddesign.neonstrider.dev`, swapped into the Tauri context by `app_context`), so they
get their own data folder (database, backups), logs, WebView data, Credential Manager entries and
single-instance lock, and never open the release app's. While the release app runs, a dev build
passes every shortcut on to it (`hooks::shortcuts_left_to_release`, checked per press through
`platform::app_instance_running`, which looks for the release app's single-instance mutex); its
hooks stay installed for the idle time and the HUD's click-through. Release builds use `tauri.conf.json`
unchanged. Dev builds never launch at login (the autostart entry is named after the product).
Guided tasks (`guided_task.rs`): a window asks Rust to hold the dashboard open and on top while a task runs (`guided_task_start`/`_end`, UNLOCK on the LOCKED ON TOP card is `guided_task_cancel`, and the task's name there opens it); `dashboard.rs` keeps it through blurs, it ends by itself after 30 min and never survives a restart. The GROUND_TRUTH run pins it while a run or sweep is open (`useGuidedTask`), and while pinned the GROUND_TRUTH panel is outlined and scrolled into view.
GROUND_TRUTH (`calibration.rs`, always on in System, Calibration): RUN (a press) sets the belt to a target speed, then the user taps as the belt mark passes (`calibration_tap`, Space in the dashboard, or its shortcut (Alt+Space or ⌃⌥Space) through `hooks.rs` while a run listens, `calibration::tap_listening`). Rust timestamps each tap; `calibration/tap.rs` is the pure maths (median gap, outliers dropped against it, done once enough gaps agree). After a run is measured, GAIT_SYNC (`calibration/steps.rs`) measures the stride: on a deck whose step counter is live (`calibration.deck_counts`) the user just walks and the deck's steps are counted (doubles dropped, fed each frame by `calibration::on_footfalls`), ending by itself once the cadence settles (the steps span `DECK_SPAN`, 60 s, and the two newest `DECK_WINDOW`s, 30 s, agree within `DECK_AGREE`, 3 %; `DECK_QUIET`, 3 s with no step, starts the count over; a tap or the counter going unlive, as on a new link, falls back to tapping); on any other deck footsteps are tapped with the same inputs. The poll runs at `engine::FOOTSTEP_POLL` (150 ms) while the phase is open (`OrchestratorState::footstep_poll`), for the double-step rule. Stride is the measured belt speed over the cadence, saved by itself with the factor kept, through the same save and UNDO as a belt run. A point counts its footstep runs apart from its belt runs (`stride_runs`, 0 for a stride never measured), so the first measured stride replaces a borrowed or learned (DECK_GAIT) one. The guided walk (`calibration/guide.rs`) asks the top speed, times the deck's slowest speed and that one, then checks midpoints (the nearest speed the deck runs when DECK_PROFILE says it skips halfway) and splits a span only when the measured error there is over 2 %; every speed waits for RUN, and a point saved mid-run keeps the deck at the run's speed. The target list and RUN ALL are the advanced way in (TARGET_LIST, under the points); GROUND_TRUTH is the only calibration UI, and a row shows the factor Rust applies when a stored one is outside the limits. A treadmill that connects with no belt length and no points gets "Calibrate this treadmill" (`calibration.offer`); "Don't ask again" is kept per treadmill (NOT NOW only hides it until the app restarts) (`calibrationOfferSkipped:<id>`). Tapping only reads the deck. The belt loop length is a setting per treadmill (`beltLoop:<id>`, switched with DECK_PROFILE; the old app-wide `beltLength` is no longer read, and `save_config` deletes it), and so are the points (`calibrationPoints:<id>`, `calibration/fresh.rs`; migration 9 gave the old app-wide points to the treadmill saved then, and points saved with none known go to the first one to connect). So are the limits in System -> Treadmill (`maxSpeed:<id>`, `minSpeed:<id>`, `maxIncline:<id>`, `tiltMultiplier:<id>`, `inclineOffset:<id>`, `persistence::limit_key`, #578; migration 27 gave the app-wide ones to the saved treadmill, `save_config` deletes the app-wide keys once a treadmill is known, and with none known the first to connect adopts them), which DATA_HAVEN syncs in the treadmill's document. `AppConfig.calibration_treadmill` says whose points a config carries, and `sync_orchestrator_config` refuses another treadmill's. START FRESH (`calibration_start_fresh`) sets the treadmill's points aside (`calibrationPointsAside:<id>`) so the walk starts from none; while a set is aside (`calibration.aside_count`) RESTORE brings it back (ending any walk) and KEEP NEW deletes it. STRIDE_FIT (`calibration/stride_fit.rs`, `strideFit:<id>`, set by feel with `stride_fit_set`, held to the deck's speed range, `snapshot.deck.stride_fit_kmh`, none until set) is the fastest speed the user's stride still fits the deck; a running program runs each step above it at it with the incline FIT_TO_DECK's equal-effort rule gives (`OrchestratorState::fit_to_stride`, on the run's copy of the steps only, so the saved program and a seed's later updates stay as they are; a run restored or a STRIDE_FIT set mid-run is fitted on the next tick, `ProgramRun::stride_fit`), the program editor flags a step above it and says so, the Live speed slider marks it, and the HUD shows an ABOVE STRIDE_FIT line while the belt runs faster (`snapshot.deck.above_stride_fit`, `stride_fit::above`: running, and the lower of reading and target above it in tenths). FIT_TO_DECK (`programs/fit_to_deck.rs`, #225) offers a seeded program still as seeded (its note kept, steps and repeat equal to `seed_programs`, which migrations 4, 7 and 8 match) with a step above STRIDE_FIT (`snapshot.fit_to_deck`, Rust's words): after the user confirms, `program_fit_to_deck` sets those steps to the fit speed with the grade that keeps their ACSM walking VO2, held to the deck's top incline (the confirm text says what effort that costs); it never starts the program. FIT_TO_TIME (`programs/fit_to_time.rs`, #258, `snapshot.fit_to_time`) offers each program a length picker beside Run on the Programs page (5 to 180 min); `program_run { minutes }` runs a scaled copy (WARM_UP and COOL_DOWN keep their minutes and `pulse_end`, the steps between scale together, a repeat runs one cycle, an open last step takes what is left) and never changes the saved program; `ProgramRun.fit_minutes` refits a run restored after a restart. The preview mirrors the rules in `src/dev/scenarios/fittotime.ts`. The HUD and tray run programs as saved (fitted to STRIDE_FIT as above). No sourced rule ties deck length to stride (#223), so nothing works it out from the belt loop or strides.
ECHO (`echo.rs`, the History row's ECHO button) turns a saved walk into a program: `echo_steps` is the pure split of the samples into steady stretches (limits beside each constant), and the named command `program_from_session` (it returns the new program, so it is not a `Command`) saves it through `save_program` and `change_programs` as `ECHO // <date>`, never started.
PROGRAM_TALLY (#583) is a line on each Programs row with how often the program ran (`12 WALKS · 31 km · LAST 3 d AGO`): the read-only query `program_tally` (neon-core's `program_tally::tally_programs`, pure, re-exported from `history`; the phone's ROUTINE_LIBRARY widget reads it through `pocket_haven::program_picks`) folds every saved walk into joined walks by History's merge rule (walks from two devices never join, as in the list and History's totals, `history::GROUPS_SQL`, #604) and counts each by the ids of the programs it ran (`sessions.program_runs`, #603: `programs::ProgramRan`, id and name, JSON; migration 28 matched older walks' names to ids, and a walk pulled from another device gets this device's ids by name in `cloud::pull`, kept while its names stay the same), so a renamed program keeps its tally and two programs of one name have one each, with the joined walks' metres and the newest end; History's program filter and its row tags go by the same ids (`src/services/programRuns.ts`), named as the program is now, or as the walk saved it once deleted; `useProgramTally` reads it again on each History refresh, and a program never run shows no line. LAST_RUN stays the tag for the one program run last. No stored state, records or streaks.
Neural flow (typing-aware pace) is pure logic in `neural.rs`; key-press counting is switched by Rust (`neural_monitor_wanted`, 1 Hz tick), not by a window.
Speed drift (`speed_drift.rs`, #251, off by default, System -> Speed drift; settings `speed_drift_*`, `Command::SpeedDriftSetConfig`, `snapshot.speed_drift`) moves a manual walk's speed within a band the user sets: `SpeedDrift` is the pure machine (limits beside each constant), `tick_speed_drift` runs it once a second before Neural flow, and `drift_speed` puts its speed in place of the manual intent in `resolve_eased` (the manual intent itself never changes). It waits one interval of the belt running steadily at the user's speed inside the band, so a ramp after a start is never taken for a steady speed, then picks a speed at most 0.3 km/h away every interval and steps one deck speed at a time, each step only once the belt reached the one before. Only speeds the deck runs (DECK_PROFILE) inside the band and at or below STRIDE_FIT. It never starts, resumes or stops the belt; a program, a pause or stop, a call's quiet speed, DECK_SWEEP and a GROUND_TRUTH run take the belt from it, Neural flow easing holds it, and a speed set by hand (app or remote) ends it until the belt stops. The HUD's SPEED DRIFT line shows while it sets the speed, and its steps are not toasted.
Typing by speed (`typing_speed.rs`, #250, Labs switch `labs_typing_speed` off by default, `typing_speed_set`, `snapshot.typing_speed`) reuses that count: while on, `neural_monitor_wanted` counts keys with the belt running whether or not Neural flow is on, and each whole minute of walking in a session saves its count (never which keys, capped per second like Neural flow) on the sample that closes it (`samples.key_presses`, migration 13). The table in System -> Labs puts each minute with a key press in the 0.5 km/h band of its average speed over the newest 20 walks with counts, and shows a band with 5 such minutes, its median per minute. Off, nothing is counted or saved for it; it only reads the belt.
PC time walked (`pc_walk_share.rs`, declared from `snapshot.rs`; the `PC_WALK_SHARE` stat, DESK TIME WALKED in the stat lists and WALKED on the HUD, named for desk time so it reads right on any OS) counts each desk-loop second with input in the last minute (DESK_SYNC's `ACTIVE_INPUT`) as active PC time, and as walked while the connected belt is Running; the counts are per local day in `desk_days` (migration 12), saved at most once a minute and loaded at startup, and `snapshot.pc_walk_share` gives the share once there are 10 minutes of PC time. It only reads the belt; there are no bests or targets. The same seconds fill today's 5-minute slots (`SLOT_MIN`, saved with the counts in `desk_days.slots`, migration 14), and `snapshot.today_timeline` lays them out as runs (away, at the PC, walking) from the first slot with input to now, None on a day with no input; History draws it as the Today strip. A past day picked in History's calendar shows that day's strip under its date: the read-only query `desk_day_timeline` (`pc_walk_share::day_timeline`, the same `timeline` from the day's first slot with input to the end of its last) reads its saved slots, through `src/services/db/repositories/deskDayRepository.ts`; today picked stays the live snapshot's strip.
ALTITUDE_GAIN (`climb.rs`, the CLIMB stat) is metres climbed: each metre walked uphill rises by the calibrated incline, downhill never counts back. One rule for every use: `engine::integrate` adds it to `SessionState.climb_m` (`snapshot.session.climb_m`), each save writes `sessions.climb_m` (migration 23 worked it out from the samples of older walks, and a resumed walk carries on from it), History shows it per walk and in the totals, and Strava's `{climb_m}` goes through the same helper. On the Live page it sits under the walk's distance.
Status is visible, not silent. `link.rs` (treadmill link state, plain-English BLE errors) and
`strava_status.rs` (Strava activity/steps, `describe()` turns Strava's JSON errors into one
sentence) feed `snapshot.connection.link` and `snapshot.strava.activity`; countdowns are `*_s`
fields Rust recomputes each snapshot. Strava's no-API fallback is `strava_save.rs` (TCX file plus
the upload page). In the UI, every button that can fail or take time uses `useAction` /
`useBackendAction` (`src/components/useAction.ts`) and shows `<ActionStatus>` directly under
itself; `send()` toasts rejections as a backstop, the HUD uses `useHudSend` + `<HudNote>` on its cards, and on the panel one status row right under the controls (`StatusRow`): the panel's note while it shows (`NoteRow`, one line: the themed line, or its code where that does not fit, with the whole note as its tooltip and read out), else the offline line or the most pressing quiet line; the row takes no room while it has nothing to say, and moves only what is under the controls. A panel that grows upward (a bottom corner) keeps the row's room at the program block's foot (or as the panel's last line with no program block), so no belt control moves when a note, quiet line or the offline line comes or goes.
GHOST_POD (`ghost_pod.rs`: pure RSC foot-pod encoding, Labs switch off by default; `ghost_pod/worker.rs`) advertises the belt's speed and cadence to a watch as a Running Speed and Cadence sensor; the cadence is GAIT_TEMPO's while the deck's counter is live, else belt speed over the calibrated stride. Its power switch (`ghost_pod_power`, off by default) also serves the Cycling Power service with watts from METABOLIC_BURN's estimate (`engine::walking_kcal_per_min`). It only reports the belt; nothing from the watch moves it. See docs/watch-pod.md.
HEART_LINK (`heart_rate.rs`: pure Heart Rate Measurement decoding and snapshot types; `heart_rate/worker.rs`: the picked sensor, scan and link, apart from the treadmill's) reads a standard 0x180D sensor such as a watch with Broadcast Heart Rate, off until one is picked (`heart_rate_sensor_id`), and feeds `snapshot.heart_rate` and the `HEART_RATE` stat. It only reads; it never moves the belt. A sensor the scan finds that then turns the link away (a Garmin HRM 600 links only with devices it is paired with) shows `REFUSED_MESSAGE`, which says to put it in pairing mode, and the next try pairs first (`platform::ble_pair`: WinRT custom pairing that accepts the confirm-only ceremony itself; macOS pairs by itself). Its scans and the treadmill's share `bluetooth::SCAN_LOCK`, one at a time. Each second of a walk saves the fresh reading with its sample (`samples.heart_rate`, migration 6), and each session save writes `sessions.avg_heart_rate` and `max_heart_rate` from running totals (`SessionState.heart_rate`, `persistence::HeartRateTotals`, seeded from the samples once when a walk is resumed; #277, with the `(session_id, timestamp)` index of migration 16); History shows both, and ZONE_LEDGER (#656, `src/dashboard/history/zoneShares.ts`, GEAR_SPREAD's twin under a walk's chart) the moving time spent in each 10 % band of MAX_HR from 50 % (under 50 % its own share), shown once a walk has a minute of readings. SECTOR_TIMES (#663, `src/dashboard/history/sectorShares.ts`) sits under ZONE_LEDGER: each whole kilometre's moving time (GEAR_SPREAD's moving rule) and average speed, then the part-kilometre, from the samples' saved distance (`samples.distance`, from 0 again at each saved session of a joined row), shown once a walk has a whole kilometre. Strava uploads (auto-sync and the manual-upload TCX) carry it as `HeartRateBpm` on each trackpoint with a reading, plus the lap's average and maximum; a walk without heart rate builds the same TCX as before. A program step may carry a `zone` (`programs.rs`: `HeartZone`, `trim_speed_to_zone`): while the belt runs, the speed is trimmed within 1 km/h of the step's speed to hold the pulse in it, once the belt has run `ZONE_SETTLE_MIN` (45 s) into the step, counted again after a pause and GO (`ProgramRun::zone_settle_s`, the pulse lags a change in effort), and only while the pulse is out of the zone and its trend (`zone_projection`: the newest 30 s of readings since the belt last changed, projected one 58 s time constant ahead) says it is not heading back in; with too few readings for a trend the fixed `ZONE_SETTLE` (2 minutes) and 60 s incline wait apply; it never starts, resumes or stops the belt, and the engine never auto-resumes a paused belt for a program target (max heart rate: `HeartRateMaxSet`). The max heart rate is set in System, Heart rate (`snapshot.heart_rate.max_bpm`), zones are edited per step in the program editor (% of max or bpm, saved as %), and the seeded VO2 max holds its climbs at 85 to 95 % (migration 7 adds the zones to an unedited one). While a zone step runs with a sensor picked, `snapshot.heart_rate.zone` carries the zone in bpm and whether the reading is under, in or over it (`heart_rate::zone_band`, the trim's own bounds), with Rust's label and sentence (`ZONE // SETTLING` and `settle_s` while the step waits for the pulse); PULSE_RATE shows it on the HUD and the Live page. ZONE_TILT lets a zone also trim incline: each step's `HeartZone::trim` (`ZoneTrim`: speed, stored as none so older programs need no migration; incline; or both) is picked in the editor, where a new zone starts on both (`draft.ts` `ZONE_DEFAULT`, `ProgramDraft.kt`), and migration 29 gives the unedited seeded VO2 max's climbs both. The old Labs switch (`zone_incline_trim`, on the PC and the phone) is deleted at start-up. Incline moves one level the deck runs (DECK_PROFILE, up to the top level) at most every 30 s (`ZONE_INCLINE_TRIM_MIN`; 60 s with no trend), within 2 % of the step's incline; both moves the incline first away from the step and the speed first back to it. With STRIDE_FIT set (`OrchestratorState::stride_fit_kmh`, set each second), `programs::fit_lever` turns a trim that would take the speed above it into one incline level up (up to `ZONE_FIT_INCLINE_PCT`, 2 %, past the zone's own incline range, held to the top level), and easing off above it lowers the speed to the fit first, then that extra incline; unset, the zones behave as before. A zone may also have the full reach (`HeartZone::reach`, `ZoneReach::Full`, picked in the editors, stored as none for near; the seeded Zone 2, migration 30): every incline and speed within the treadmill's limits, with STRIDE_FIT the one speed cap (unset, the treadmill's top speed), and no faster than a near zone changes the belt; its step's minutes wait until the pulse first reaches the zone, at most `ZONE_CLIMB_MAX` (10 minutes, `ProgramRun::zone_entered`), and with no reading run at once. A step may also carry a `kind` (`StepKind`: WARM_UP, WALK, INTERVAL, REST, COOL_DOWN; none for steps saved before #235, which show as before); `ActiveProgram.kind` (`StepKindSpot`) is the walking step's kind counted within that kind, labelled `INTERVAL 3/5` by Rust for the HUD, the Live page and the tray. Migration 10 gave the kinds to unedited seeded programs. `ActiveProgram.steps` and `repeat_every_minutes` are the copy that runs (a save mid-run reaches the next run), which STEP_MAP draws (`src/dashboard/programs/stepMap.ts`, pure: the step list, the chart geometry and the HUD's THEN row). A running program reads as labelled rows, the same labels on the HUD panel, the Live card and the running strip (`READOUT` in `src/dashboard/programs/format.ts`): NOW (the step's code and its clock, the one countdown), THEN (the step after it, or the step GO starts) and DONE (the end on the PC's clock, then the time left as a length), under the program's name and a progress row (one segment a step, `step 6 of 11`, `cycle 3`); NEXT, PASS and END are only ever buttons: on the Live page it takes the stats' place while a program runs (MAP on the program card switches back, kept in `localPrefs`). A COOL_DOWN step may also carry `pulse_end` (`PulseEnd`, % of max like a zone, 50 to 76; #233; `PULSE_END_DEFAULT_PCT`, 60 %, for every cool-down: the editor ticks it when a step becomes COOL_DOWN, the seeded VO2 max carries it, and migration 11 gives it to an unedited one with its new note): its minutes run first, then it walks on until the pulse has stayed at or under the target for `PULSE_END_HOLD` (30 s), at most `PULSE_END_MAX_EXTRA` (10 minutes) past its minutes (SKIP and END still work); with no fresh reading it ends on its minutes. While it walks on, every `PULSE_EASE_EVERY` (2 minutes) a pulse still over the target that fell less than `PULSE_EASE_FALL_BPM` (5 bpm) eases the belt (`ease_cool_down`): 0.5 km/h down to the deck's slowest speed and one incline level down to the deck's lowest. Heart rate never starts, resumes or stops the belt, and the next step or the program end follows the timed-step rules. A program started from a still belt (no walk to go back to) stops the belt when its last step completes, so the walk ends and saves (eased when Easy stop is on), instead of pausing it. `snapshot.heart_rate.cool_down` (`PulseTarget`, `heart_rate::pulse_target`) carries the target and Rust's label for PULSE_RATE, and `ActiveProgram.pulse_to_bpm` is set while the step walks past its minutes (the program line reads `pulse to 114`).
DAILY_QUOTA (`daily_quota.rs`, #439; off by default, System, Desk, `daily_quota_set`, `snapshot.daily_quota`) is an optional daily km target: `daily_quota::quota` turns `session.daily_distance_m` into the bar's share, what is left and Rust's sentence, and DAILY_TOTAL (`StatWidget.quota`, `QuotaBar`) draws a thin bar out of the flow at the reading's foot, so no tile, cell or button moves. The target text (`/ 5.0`) drops where it would wrap (a narrow HUD cell, a strip row under 260px). No toast, card, streak or record: past the target the bar only stays full. TIME_LEFT (`time_left.rs`, #668) puts the minutes of walking left in the quota's and MARK_STOP's snapshots (`minutes_left`, `time_left`, and Rust's sentence): at the belt's speed while it runs, else at today's average (today's km over today's walking time), else none; the quota's show in the bar's tooltip, MARK_STOP's beside MARK on the HUD and on its Live plain line (`2.0 km in 5 min`). A readout only.
WEEK_SHAPE (`week_shape.rs`, declared from `snapshot.rs`, #584) is History's Mon to Fri strip under WALL_CLOCK: the read-only query `week_shape` averages the km walked on each weekday's desk days (DESK_SYNC's: recorded desk days plus days walked on this PC, `counted_walk_days`) over the last `WEEKS` (8) weeks, today and weekends left out, with each weekday's desk-day count; History reads it again on each history refresh. No best day, record or streak.
MARK_STOP (`mark_stop.rs`, declared from `snapshot.rs`, #585; `Command::MarkStopNudge`, `snapshot.mark_stop`) is an optional distance mark for one walk, in memory only (never a setting or goal): − and + beside ENGAGE and DUMP on the Live page step it by 0.5 km (0.5 to 60 km, from the first step past the walk's distance; − at the lowest clears it), and the HUD's MARK line (the status row and the running strip) reads the walk's km against it (`1.2 / 2.0 km`). The desk loop's tick sends DUMP's own `DeckAction::Stop` once when the walk reaches it, so the program ends and the walk saves as on DUMP; it clears when the walk's session closes (a mark set with no walk open waits for the next). It only ever stops; setting it sends nothing.
Program tones (`program_tones.rs`, declared from `snapshot.rs`; off by default, System, Desk, `program_tones_set`, `snapshot.program_tones`): the desk loop feeds `ProgramTones` the running program once a second and it picks the cue (a step change with the belt running, a wait for GO beginning, or `SPEED_UP_LEAD_S` before a faster step, once per step); each cue bumps `seq` and stamps `at_ms`, and the HUD (`src/hud/programTones.ts`, pitches from `src/hud/tones.ts` shared with the eye-break tones) only plays it, skipping the first snapshot and any cue over 5 s old. It only reads the program and the belt.
Hold cards while presenting (`presenting.rs`, declared from `snapshot.rs`; System -> Desk, Windows only, on by default, `presenting_set_config`, `snapshot.presenting`): the desk loop asks `platform::presenting` (`SHQueryUserNotificationState`: busy, Direct3D full screen or presentation mode) once a second; while on and presenting, `presenting::hold_cards` clears the HUD-only card flags in the snapshot (sit-too-long, eye-break heads-up, last-week, update offer, `maintenance.hud_card`), `hud::toast` drops every toast but a program's, and the eye-break machine begins no break (`eyebreak::Tick::held`). Walk-away, a break under way, the resume card and a program waiting for GO still show. It never touches the belt; the HUD shows PRESENTING // CARDS DELAYED meanwhile.
WHEEL_JOG (`wheel_steps.rs`, declared from `snapshot.rs`, #669; System -> Desk, on by default, setting `wheel_steps_enabled`, `wheel_steps_set`, `snapshot.wheel_steps`) is whether a mouse wheel notch over the VELOCITY or TILT reading on the HUD and Live steps the target (`src/hud/useWheelSteps.ts`); off, the wheel does nothing there and the readings' tooltips drop the scroll line. The + and − buttons and the shortcuts work either way.
HOLD_JACK (#676, `src/components/useHoldRepeat.ts`) makes a held VEL or TILT + or − on the HUD and Live keep stepping: the press steps at pointerdown as a click did (its click sends nothing; Enter and Space step once), then after `HOLD_DELAY_MS` (400) it repeats every `HOLD_EVERY_MS` (300, so every other `COMMAND_GAP` write slot stays a status poll; reasons beside the constants) as `Command::NudgeRepeat`, only while the belt runs (`holdRepeats`), and stops on release, leave, cancel, blur, disabled or a refused step. Rust takes a repeat only while `held_press_may_repeat` (running, no stop, pause or eased stop on its way, no program paused or waiting for GO), so on a still belt a hold is one press; a repeat is never a takeover of a safety stop (`takes_the_belt`). MARK_STOP's − and + stay one step a press.
Walk-away (`walkaway.rs`, declared from `snapshot.rs`, run by `desk.rs`; System -> Desk, `walkaway_set_config`, `snapshot.walkaway`) ends the walk when the user leaves the PC (#463): locking it stops the belt at once, and after the idle minutes (10 by default, 2 to 30) with no keyboard or mouse input the HUD warns `WALK-AWAY // STOPPING in 30 s` with STAY, then stops it. The stop is `OrchestratorState::safety_stop` (the deck's Stop at once, never eased by Easy stop, any program ended as END ends it, repeated while in flight, `hold_auto_start` set), never a pause: nothing is kept to resume. `desk::walkaway_stop` also sets `session_cut` from `WalkAway::empty_stretch`, so the walk's final save ends it where the walk-away began (the last input, STAY or counted step; nothing for a lock). The stopped card (`WALK-AWAY // STOPPING` until the deck reports the belt still, then `// BELT STOPPED`, the reason and OK, `walkaway_ok`) goes on OK or when the belt runs again, an ordinary new start, and stays through a lost link. A belt that runs again with the stop never seen to land (a lost link, a press that took it back) is decided again from the same times. The app has no standby command: the deck sleeps by itself about 14 minutes after a stop. Eye breaks and a program's own pauses are separate and unchanged.
FOOTFALL (`walkaway.rs`, #427 and #469; System -> Desk under the idle stop, on by default, `walkaway_steps_input` (the old Labs key `labs_walkaway_steps` is deleted unread at start-up, reason beside `KEY_OLD_LABS_STEPS`), `walkaway_steps_input_set`, `snapshot.walkaway.steps_input`): on a deck whose footfall sensor is live on this connection (`OrchestratorState::footfall`, the one live rule, read by `desk::deck_footfall`), each real step is input for walk-away's idle timer, with no time cap, so a hands-free walk never sets off the idle warning and the idle minutes count from the last step (the walk-away stop cuts there). A belt nobody stepped onto, a deck without a live counter, idle stops off or the switch off leave walk-away as it was. There is no "no steps" warning or reason: stepping off is DEADMAN_SWITCH's. `snapshot.walkaway.deck_steps` is the counter for System -> Diagnostics' step counter line and the switch's hint; the HUD's idle card names the steps while they count. It only ever stops.
Deck steps (`footfall.rs`, #467): the deck's step counter is a footfall sensor, and `FootfallTracker` (`OrchestratorState::footfall`, fed every status frame by `take_footfalls` from `bluetooth::apply_telemetry`) turns it into steps. A walk's deck count is the sum of the counter's increases; a fall or a jump over `RESET_JUMP` (5) is a reset that adds nothing. Double steps are dropped by `place_steps`: a count that cannot have come `DOUBLE_STEP_GAP` (0.3 s, settled against the recordings, numbers beside the constant and in docs/protocol.md) after the step before, judged from frame timing, so it needs the 150 ms poll. `Footfalls` is one frame's result (raw counts, real steps with estimated times, doubles, reset), and the tracker also gives the live rule (`live`, `LIVE_MOVES` counting frames with the belt running on this connection, shared with walk-away), the newest step's time and a ring of recent step times; build on that API instead of reading `deck_steps`; `apply_telemetry` returns each frame's `Footfalls` (GAIT_SYNC counts them). A walk's recorded `steps` (History, the CSV export, Strava's `{steps}`, the STEPS widget) follow the deck once its counter is live (`SessionState::deck_counted`, kept for the rest of the walk; the estimate made before that is swapped for the deck's count) and are the distance/stride estimate on a deck that counts nothing. `raw_steps` is the deck's own count with doubles kept and `estimated_steps` the estimate (migration 21, in `sessions` and `samples`; older rows have `raw_steps` 0). A treadmill whose counter went live once is remembered per treadmill (`footfall::KnownLive`, `OrchestratorState::deck_steps_known_live`, setting `deckStepsLive:<id>`, loaded with the belt loop in `bluetooth::switch_calibration` and saved by the protocol worker), so the first walk of a later connection is `deck_counted` from its first step, on trust (`SessionState::deck_on_trust`, until `live()` on this connection); a trusted counter still for `KNOWN_LIVE_FROZEN` (2 min) of running belt (`FootfallTracker::frozen_running`) before it goes live is forgotten and the walk swaps back to the estimate (#481). Known live never feeds `live()`: features that gate on a live counter still wait for `LIVE_MOVES` on each connection. A reconnect that adopts a running belt carries on from the saved walk's counts. The tracker only reads; it never moves the belt. The sim deck counts a walker's steps (`SimDeck::set_walker`, `double_every`, `reset_step_count`).
GAIT_TEMPO (#472, the `CADENCE` widget, CADENCE on the HUD): `FootfallTracker::cadence_spm` is steps a minute over the newest real steps of `CADENCE_WINDOW` (20 s; spread from the recordings beside the constant), the steps from the first to the newest over the time between them, counting only those since the last gap over `CADENCE_SILENCE` (3 s) and none under `CADENCE_MIN_SPAN` (10 s) of steps. `OrchestratorState::deck_cadence_spm` adds the belt running and puts it on the snapshot as `session.cadence_spm` (whole, none otherwise; never speed over stride). Each sample saves it (`samples.cadence`) and each walk its average (`sessions.avg_cadence`, migration 22, kept running in `SessionState.cadence` like the heart rate and seeded from the samples on a resume); History shows the average (also the CSV export's `avg_cadence_spm` and the Strava template field `{avg_cadence}`), and the Strava TCX (auto-sync and the manual-upload file) carries it on each trackpoint with one as `RunCadence` in the `TPX` extension, per foot (half of steps a minute, Garmin's and Strava's convention); a walk without cadence builds the same TCX as before. The Live page (#482) lists every stat on one panel under the controls (`LiveStats.tsx`), one row each (codename over its plain line, the number in white but today's green and the climb's magenta, its unit in lower case, the HUD pin), in two columns grouped by the time a stat covers: THIS WALK (the registry's `walk` stats), then TODAY AND ALL TIME and NOW; `statGroups.ts` holds the groups and its `UNGROUPED` must stay empty, so a new stat cannot go missing. PULSE_RATE's chart runs along its row and its zone or cool-down target takes a line under it; it ends its column, so that line moves no other stat. Nothing gives way: the eleven rows fit under a program card at 760x600 (31 px a row; 40 px with no program card), and at a larger Windows text size the columns stack and the page scrolls. The VELOCITY and TILT cards are four rows (name, reading with its steppers, target slider with the target at its end, presets).
DEADMAN_SWITCH (`footfall_stop.rs`, #468; the footfall safety stop, System -> Treadmill, on by default, `footfall_stop_set`, `snapshot.footfall_stop`) stops the belt soon after the walker steps off, from the deck's footfall sensor (the `footfall.rs` API). It arms at the first new real step seen while the belt runs after each start or resume (Engage, GO, RE-JACK, the treadmill's own buttons or remote), only on a counter that is live on this connection; any frame that is not Running disarms it, so a belt nobody steps onto is never armed (walk-away's idle timer covers it). It fires when the armed belt runs and `STEP_SILENCE` (3 s, the recordings' numbers beside the constant) passes since the frame that showed the newest step arrived, checked on every engine tick (`track_footfall_stop`), so frames that stop arriving count as no steps; a counter reset is not a step. The action is `OrchestratorState::safety_stop`, the one stop a safety rule makes (Lights out and walk-away use it too): the deck's Stop at once, never eased by Easy stop, the program ended as END ends it, every intent cleared, `hold_auto_start` set, repeated while in flight like any stop, the walk saved by the usual session end. A safety stop has no time limit (#480): past `STOP_TIMEOUT` (20 s) with the deck still reporting the belt running, it is marked ignored (`stop_ignored`) and keeps going out every `STOP_REISSUE_INTERVAL` until the deck reports the belt at rest, the link goes, or the user takes the belt back: a press that drives it (`snapshot::commands::takes_the_belt`: Engage, GO, RE-JACK, a speed or incline, a program press, QUIET, the eye-break card's RESUME, a GROUND_TRUTH RUN; the Alt shortcuts other than stop) ends it through `OrchestratorState::user_took_over` and the card goes, so a deck that obeys later can't stop the belt under a walker who carried on. A stop the user pressed (END, DUMP) still gives up at 20 s and is never ended by a press. If the link goes while it is armed (or fired with the deck not yet out of Running), the next connection's first frame decides (`footfall_stop_link_lost`): a running belt whose counter reads what it read at the drop is stopped at once, and one whose counter moved stays armed with the 3 s counted from that frame. It is disarmed while a GROUND_TRUTH belt-mark run is open (`calibration::belt_mark_run`, set by the worker before each tick; the GAIT_SYNC footstep phase arms again at its first step) and during DECK_SWEEP. The deck's own step-target stop is an ordinary stop. Its HUD card (`HudCard::FootfallStop`, first in `card_queue`'s rank, `FootfallStopCard` in `HudCards.tsx`: `DEADMAN_SWITCH // STOPPING` until the deck reports the belt out of Running, `// BELT RUNNING` once the stop is ignored (`card.ignored`: the treadmill has not stopped, stop the belt at the treadmill; kept across a reconnect that fires it again), then `// BELT STOPPED`, the reason and OK, `footfall_stop_ok`) goes on OK or when the belt runs again; a stop that only cut an easy stop ramp short shows no card. It only ever sends the Stop: nothing in it starts, resumes or speeds up the belt (tests in `footfall_stop.rs` and `sim.rs`). `OrchestratorState::footfall_stop_enabled` is off in `Default`, so other features' tests run without it; `footfall_stop::init` loads it on. The sim walker steps at least every 1.5 s on a slow belt (`sim::SLOWEST_STEP`).
DECK_GAIT (`calibration/learned.rs`, #470) learns strides from those steps: `SessionState::stride_tally` (`WalkTally`, fed by `take_footfalls`) adds up steady walking at one deck speed and incline with a live counter at the 150 ms poll (`FAST_POLL`, so doubles are dropped), from `SETTLE` (60 s) after the speed was reached until no step for `SILENCE` (3 s). `stop_session` hands the walk over (`OrchestratorState::stride_walk`) and `calibration::learn_after_walk` folds it into the treadmill's kept walks (`strideTally:<id>`, the newest `WALKS` (2) at each speed with at least `MIN_WALK_S`, 120 s) with the belt still: 2 walks more than `OFF_PCT` (5 %) off the curve's cadence the same way, within `AGREE_PCT` (5 %) of each other, set stride = real speed / cadence (numbers beside each constant and in docs/protocol.md). A point at that speed takes it (`learned_walks`, `stride_runs` stays 0 so GAIT_SYNC's first tapped stride replaces it; a tapped stride is never replaced); a speed with no point gets a stride-only one (`CalibrationPoint::stride_only`, runs 0), which `sorted_by_hw_speed` leaves off the speed curve and `stride_curve` places on the stride curve, so no speed or byte moves. The factor is never learned; a belt run on a stride-only point gives it one. No learning with no belt point or while START FRESH keeps a set aside. GROUND_TRUTH's rows show DECK_GAIT with plain lines (`guided.ts` `learnedLines`).
Easy start (`easy_start.rs`, System -> Treadmill, on by default, `easy_start_set`, `snapshot.easy_start`): once the belt runs after a start seen from still on this connection (Engage, GO, a program, a speed set by hand, a start at the treadmill), `control_packet` sends the target's byte held to a ramp from the slowest speed (`floor_hw_speed`; a start at the treadmill from the deck's own speed) up to it over `RAMP` (30 s) in `STEP`s (2 s), stepping down past bytes DECK_PROFILE says the deck skips. It only lowers the speed sent: it never starts, resumes or pauses the belt; a pause, stop, speed set by hand or DECK_SWEEP ends it, and a belt found moving is never eased again. Calibration runs are never eased: `calibration::begin_run` calls `measure_at_set_speed`, which holds off the ramp until a speed is set another way, a program runs or the belt is stopped. Program step timers and zone settling count from the start as before (`RAMP` < `ZONE_SETTLE`).
Easy stop (`easy_stop.rs`, System -> Treadmill, off by default, `easy_stop_set`, `snapshot.easy_stop`): `DeckAction::Stop` (DUMP, the tray's Stop, the stop shortcut) on a manual walk running above the slowest speed goes to `stop_pressed`, which eases the sent byte down from the deck's speed to `floor_hw_speed` over `RAMP` (20 s) in easy start's `STEP`s, then sends the Stop (`do_stop`). The bytes only fall and never exceed the target; the intents and session carry on, so the saved walk includes the ramp. A second STOP, Lights out (`stop_now`), a program's stop, the switch going off and any stop the deck makes are immediate; a pause wins and ends the ramp (the Stop waits while a pause is in flight), a speed set by hand ends it and the walk goes on, a lost link clears the intents as a STOP does (`easy_stop_link_lost`). Speed drift holds while the belt eases down. `snapshot.easy_stop` carries the countdown and Rust's sentence for the HUD's EASY STOP line and the Live page; DUMP reads "stop now" meanwhile.
Deck follow-up (`ProtocolEngine::notice_deck_changes`, `DeckWatch`): the deck's control characteristic takes writes without a response, so a target can be lost. A value that hasn't moved at all since the app sent a target (2 speed bytes or 1 incline level off, `DECK_SETTLED` later, not nacked: `target_refused`, not during DECK_SWEEP) gets the target sent again, `TARGET_RESENDS` (3) times, then the DECK_IGNORED target note, kept up while the deck stays put; only then is it the deck's own setting. A value the deck moves away from the target by itself (its remote or buttons) during a walking program becomes the step's target (`adopt_deck_setting`, as an app press does), and every new program step is sent even when its bytes match the last sent (`resend_target`).

Quiet now (`calls.rs`, #345; the HUD's QUIET in CONTROLS, the tray's QUIET NOW, `Command::QuietNow`, `snapshot.calls.quiet_now` and `quiet_now_back_kmh`) is the call slowdown pressed by hand: `CallMachine::press_quiet_now` eases a running belt to `calls_quiet_kmh` through the same `desk::apply_speed`, and a second press puts back the speed it had. It works with Slow down on calls off; one machine (`calls::with_machine`) serves the desk loop and the press, and `calls::quiet_active` (Neural flow, speed drift) covers both. It never starts a still belt and only ever lowers one: a belt at or under the quiet speed is refused with a sentence for the HUD note. A speed set by hand, a program step or a stop ends it with no restore; a pause keeps it, and the second press waits for the belt to run. A call during it neither slows nor restores; pressed during a call's quiet speed it takes the hold over, so the call's end leaves the belt quiet.

- **Windows**:
  - `main` → `index.html` → `src/main.tsx` → `src/dashboard/DashboardApp.tsx` (760×600 tray
    popup: nav rail with Live, Programs, History, HUD, System pages in `src/dashboard/pages/`).
    Each page's pieces live in a folder beside it: `system/` (with `calibration/`, `strava/` and
    `updates/` inside), `history/`, `live/`, `programs/`, `hud/` (the HUD page's quick programs
    picker, `seated.program_ids`: RUN PROGRAM and the sit-too-long card) and `link/` (Bluetooth
    scan and link control). History has two tabs (`HistoryPage.tsx`, not remembered, WALKS on every
    open): WALKS (the weeks, the Today strip, the totals and the walks) and PATTERNS (DESK_SYNC,
    WALL_CLOCK, WEEK_SHAPE and the calendar, whose pick opens WALKS on that day). A link inside one page opens another with `jumpToPage` (`pageJump.ts`,
    followed by `DashboardApp`; System, Desk's link to the HUD page's programs).
    System shows its sections on four group tabs, DECK, LINKS, AUTOMATION (id `routine`) and CORE
    (`system/systemTabs.ts`, the open one kept in `localPrefs`; Shortcuts is on CORE); a link from elsewhere calls
    `showSystemSection(<section id>)`, which opens the section's tab and scrolls to it
  - `hud` → `hud.html` → `src/hud/HudApp.tsx` (transparent, always-on-top, click-through except
    over its panel; separate small bundle). `HudApp` handles state and events; the panel is
    `HudPanel.tsx`, the cards `HudCards.tsx`, toasts `ToastCard.tsx`, notes `HudNote.tsx`, and
    status text in `status.ts`. While the belt is still, Rust may collapse the panel to a strip
    (`HudStrip.tsx`) or hide it (`hud.idle_mode`); a linked deck that is off (standby) hides it in
    every mode, a GO prompt and minify included, and a wait for GO gets its 30 s hold once the deck wakes; minified by the user (`hud.minified`, the
    panel's turned-down top-right corner, the size button in `HudHeader.tsx`, or its shortcut, `toggle_minified` in System -> Shortcuts) it shows the running strip instead of the whole panel
    until expanded (the stats pinned for the HUD, in pin order; PULSE_RATE gets its own row with its chart when pinned and a heart rate sensor is picked). Both are decided in `snapshot/stasis.rs` as `snapshot.hud_view`; cards and
    toasts always show (unless held while presenting, `presenting.rs`)
- **Shared**: `src/widgets/registry.ts` defines every stat once for the HUD and dashboard.
- **Live state**: Rust owns it. Every window reads one `AppSnapshot` via `src/state/useAppState.ts`
  (`useAppState`/`useAppSnapshot` in components, `getAppSnapshot`/`subscribeAppSnapshot` in services)
  and sends commands with `dispatch` from `src/ipc`.
- **Settings and small UI state**: `src/store/treadmillStore.ts` composed from slices in
  `src/store/slices/` (`settings`, `history`, `ui`). Types in `src/store/types.ts`.
- **Services** (`src/services/`): `startServices.ts` (main window only, once per app run since
  the window lives as long as the app; before each open it reloads the snapshot and the settings),
  `controlOrchestrator.ts`
  (`startSettingsSync`: hydrates settings from Rust config and pushes changes back; `loadSettings` loads again without pushing),
  `sessionCoordinator.ts` (`startHistoryRefresh`: history refresh),
  `sessionMergeSetting.ts` (persisted setting; Rust reads the same key for Strava grouping), and `db/repositories/*`
  (thin wrappers over Rust `invoke` DB commands; rows validated with Zod schemas in `db/schema.ts`).
- **Persistence** (`persistence.rs`): one shared SQLite connection (WAL, busy timeout,
  foreign keys). Schema changes go in as a new function appended to `MIGRATIONS`
  (`PRAGMA user_version` counts applied ones); never edit an existing migration. An existing
  database is copied to `backups/treadmill-pre-v<N>-*.db` before migrating; `backup.rs` also
  keeps 14 daily online backups.
- **Logging**: use the `log` crate (`log::info!` etc.), not `println!` (release builds have no
  console). Files rotate in the app log dir. Never log secrets, tokens, OAuth codes or keys
  pressed.
- **Shared helpers** (`util.rs`): the clock (`now_ms`), duration text and `blocking` (run blocking
  work off the async runtime); `persistence::parse_setting` / `setting_in` read typed settings.
- **Rust commands**: prefer adding a `Command` variant in `snapshot/types.rs` (handled in
  `snapshot/commands.rs`) over a new `#[tauri::command]`. Variants, their match arms and the
  `AppSnapshot` fields are grouped by feature under `// ---- ... ----` markers: add to the end of
  your feature's group, or start a new group; settings and sessions still use named commands via `invoke` (plus `strava_tcx_preview`, a query).
  Each window may call only the app commands its capability allows: `build.rs` declares every
  `#[tauri::command]` in `APP_COMMANDS` (add a new one there too), the dashboard's
  `capabilities/default.json` allows the ones it calls, and the HUD's `capabilities/hud.json`
  only `dispatch`, `get_snapshot` and `set_hud_hit_region`. `src/ipc/capabilities.test.ts`
  fails if a window invokes a command its capability does not allow.

## Platform

OS-specific code goes only in `src-tauri/src/platform/` (`mod.rs` is the interface, `windows.rs`
the Windows implementation, `macos.rs` the macOS one with its pure key tables in `macos_keys.rs`,
`other.rs` the stand-in for every other OS). It covers the input
hooks, whether another instance of the app runs (its single-instance mutex), session lock, display power (`display_off`, for `LIGHTS_OUT` in `snapshot/lights_out.rs`),
which apps use the microphone, the cursor and mouse button, the PC's idle time, telling WebView2 a hidden window is hidden (`set_webview_visible`, with a low memory target while hidden), and the BLE peripheral (the GHOST_POD running pod,
WinRT `GattServiceProvider`, one per service). The rest of
the code calls `platform::...` and never the OS directly; new code must not import `windows::`,
`objc2` (or other OS APIs) outside `platform/`. macOS (docs/macos.md, #33) is a menu bar app:
call detection reads Core Audio's input processes (macOS 14.2+; the default input device on 13),
no Dock icon (`platform::app_started`, `LSUIElement` in `src-tauri/Info.plist`), a template tray
icon (`tray_art::template`), the dashboard dropping down from the icon (`platform::MENU_BAR_APP`,
`placement::below_menu_bar_icon`), ⌃⌥ Carbon hot keys, and the Keychain. Desktop units are
physical px on Windows and points on macOS (`platform::DESKTOP_IN_POINTS`): `display.rs`
converts at Tauri's edge, so placement and the HUD's hit rect never use Tauri's raw positions.
`snapshot.platform` (the OS, its words from `platform::WORDS`, OS-only features such as
`microphone`, and the OS permissions with their state, `platform::permissions`, shown in System ->
Permissions with OPEN SETTINGS through `open_permission_settings`) lets the UI word things the OS's
way and hide what it lacks;
user-facing Rust text that names the OS uses `platform::WORDS`. macOS builds use
`src-tauri/tauri.macos.conf.json` on top of `tauri.conf.json`; CI runs the Rust tests and clippy
on a Mac too (`ci.yml` `macos`).

## Commands

```
npm run dev       # Vite dev server (frontend only)
npm run tauri dev # Full desktop app (Rust + frontend)
npm run build     # tsc + vite build
npm run lint      # eslint (repo is clean: 0 problems)
npx tsc --noEmit  # typecheck
npx vitest run    # unit tests (vitest + jsdom)
node scripts/feature-inventory.mjs [word]   # what the app already has (toasts, cards, snapshot fields, settings), from the code
npm run lint:css  # stylelint: the layout rules for the stylesheets (CI runs it)
python scripts/text-scale-check.py [url] [shots] [sizes]   # with a Vite server: no text clipped, overlapping or sideways scroll at each Windows text size
python scripts/layout-diff.py <main url> <branch url> <out> [sizes]   # every screen from main and a branch, side by side where they differ; look before showing UI work
cargo test        # in src-tauri/: Rust tests (app and neon-core), and regenerates src/ipc/bindings
cargo fmt --check # in src-tauri/: formatting
cargo clippy --all-targets -- -D warnings   # in src-tauri/: lints, no warnings allowed
npm run tauri build   # installer; its beforeBuildCommand already runs npm run build
```

Before a PR, run what CI runs, once each: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`
and `cargo test` (only when the branch changes `src-tauri/` or `src/ipc/bindings/`), then
`npx tsc --noEmit`, `npx eslint .`, `npx vitest run`, and last `npm run tauri build`. Clippy
covers `cargo check`, and `tauri build` covers `npm run build`, so neither runs separately.
Skip `tauri build` when only tests or docs change.

In a worktree under `.claude/worktrees/`, a release build with `RUSTC_WRAPPER` set to sccache can fail with
`sccache: ... failed to spawn ... rustc.exe ... The filename or extension is too long. (os error 206)`:
the long target path pushes a crate's rustc command line past the 32,767-character Windows limit. Clear the
wrapper for that command: `$env:RUSTC_WRAPPER=''; npm run tauri build` (PowerShell). Debug builds (clippy, tests) have not hit it so far.

Design without a treadmill: with a Vite server running, open `/hud-preview.html` or
`/dashboard-preview.html`. Both run on a mocked backend (`src/dev/mockBackend.ts`, with the
shared snapshot in `src/dev/mockState.ts`). Each feature's URL flags, commands and queries are one
file in `src/dev/scenarios/`, listed in `scenarios/index.ts`; a new feature adds its own file
there. URL flags pick scenarios (one per line, sorted by flag name; add a new flag in its place):

- `?anchor=top_left` (or any corner): the HUD's corner
- `?autoinstall=off`: "Install automatically" switched off (with `?update=...`)
- `?blink=squeeze|open`: the guided blink step during an eye-break cooldown (CLOSE by default)
- `?call`: on a call, the belt held at the quiet speed, 3.5 km/h back after it (QUIET lit and its QUIET // DAMPED line; the HUD preview also shows the toast)
- `?cadence`: GAIT_TEMPO pinned on the HUD after STEPS at 104 steps a minute from the deck's steps, and in History every walk has an average cadence and its chart a dashed GAIT_TEMPO line with a short gap; `=none` pinned with no live step counter (`--`), History without cadence
- `?caloffer`: a connected treadmill with no calibration, so the first-connect "Calibrate this treadmill" card shows (outside System; on Live under the program card, in the place of the stats or STEP_MAP)
- `?calwizard`: GROUND_TRUTH with a 280 cm belt loop, two saved points and the top speed question; `=belt` the BELT_LOOP step, `=tapping|dropped` a tap run five passes in or with a dropped tap and a restart note, `=measured` the plain-words result with the point already saved (UNDO, TAP AGAIN), `=sweep|sweeprun` RUN ALL between speeds or tapping, `=oldpoint` a point stored below the factor limit, `=targets` an added 3.5 km/h and a stored 14.0 km/h outside the range, `=steps` GAIT_SYNC tapping footsteps after a measured run, `=stepsaved` the stride measured and saved by itself, with UNDO, `=stepsdeckready` a measured run on a deck whose step counter is live (COUNT STEPS), `=stepsdeck` the deck counting footsteps 38 s in (the count goes on and settles a minute in), `=stepsdeckspread` 74 s in with the last two 30 s spans 4.6 % apart, `=stepsdecksaved` the counted stride saved, with UNDO and COUNT AGAIN, `=guiderun` the guided walk from 0.6 to 5.0 km/h tapping at 5.0, `=guidecheck` both ends saved and the midpoint check up next, `=guidesplit` the check 3.2 % off and split, `=guidedone` the walk done with its summary, `=guideskip` both ends saved on a deck that skips 2.8 km/h, so the check moved to 2.7, `=guideran` the 2.8 check the deck ran at 2.9 (chip, line and note show 2.9), `=aside` START FRESH with the two points set aside (POINTS_ASIDE, RESTORE, KEEP NEW), `=asidedone` the new walk done with the old set still aside, `=learned` DECK_GAIT strides learned from the deck's steps on a stride-only point at 1.0 km/h and on the 4.5 km/h point (open GROUND_TRUTH details)
- `?climb`: ALTITUDE_GAIN (CLIMB) pinned on the HUD after TILT at 61 m, with Neural flow off (unless `?neural=...`); `=short` 4.3 m, `=long` 1234 m
- `?connect=fail`: connecting from the connect dialog fails
- `?custom`: the HUD sits where it was dragged
- `?daily=12.34`: today's km (DAILY_TOTAL)
- `?dailytime=659`: today's walking time beside DAILY_TOTAL, in minutes (659 is 10h 59m)
- `?datahaven=signedout|signingin|signedin|older|syncing|waiting|syncerror|backfill|pulled|conflict|own|ownsignedin|owntest|error|notallowed|unconfigured`: System -> Labs DATA_HAVEN on, with its section on the LINKS tab signed out, waiting for Google in the browser, signed in (account, device name, SIGN OUT), after a sign-in that timed out, after Google refused the account (the built-in cloud project is private), or in a build without the built-in project; signed in, the walk backup: `=signedin` every walk backed up (History marks each), `=older` 312 walks only on the PC with BACK UP HISTORY offered (pressing it counts up a walk a second), `=syncing` a walk uploading, `=waiting` two walks waiting, `=syncerror` two waiting after Firestore could not be reached, `=backfill` BACK UP HISTORY 12 of 340 in; `=pulled` four walks recorded on other devices in History (three on PIXEL-8, one whose device name hasn't arrived) and the sync line, `=conflict` the note after another device's newer copy of Workday won; USE YOUR OWN PROJECT (#568): `=own` a project of one's own in use and signed out (the email sign-in; `wrong@example.com` is refused), `=ownsignedin` signed in to it, `=owntest` signed in with TEST's result (one check failed); `=notallowed` also shows the line into USE YOUR OWN PROJECT, and SHOW QR draws a stand-in code
- `?daystrip`: History's strip for a past day picked in the calendar: every past day has saved slots, 08:40 to 16:15 with two walks; `=none` no past day has saved slots (the one-line note), `=fail` reading the slots fails; without the flag no past day has slots
- `?deadman=stopped|stopping|ignored|link|armed|off`: DEADMAN_SWITCH, the footfall safety stop: the HUD card after 3 s with no steps stopped the belt (also `?deadman` alone), the card while the treadmill has not confirmed the stop, the card once the treadmill ignored the stop past 20 s with the belt still running, the card after a reconnect found the belt running empty, a walk with the step counter counting and the stop armed (System -> Treadmill says so), or the switch off
- `?deck=paused`: with `?stasis=...`, the belt is paused (Engage reads RE-JACK)
- `?decknote=refused|adjusted`: the HUD note after the deck refuses or changes a target
- `?deckprofile`: DECK_PROFILE learned (floor 0.6, ceiling 4.0, 1.5 skipped, top incline level 12, level 7 skipped; Diagnostics shows FORGET); `=sweep` a DECK_SWEEP speed sweep running, `=inclinesweep` an incline sweep running
- `?desksync=open|new|few|counted`: History's DESK_SYNC card; `=counted` today open, then 3 s after load today counts and its light pulses on
- `?distance=12.34`: this walk's km (DIST)
- `?due`: the belt reminder well past its interval
- `?easystart=off`: Easy start switched off in System -> Treadmill (every belt start runs straight to its target)
- `?easystop=on|easing`: Easy stop switched on in System -> Treadmill; `=easing` a manual walk easing down after DUMP, 12 s before the Stop (EASY STOP on the HUD, DUMP reads "stop now")
- `?echo=short`: ECHO on a History walk is refused as too short, with Rust's message
- `?engage=go`: the deck's screen is off with a program waiting for GO (`?program=ready` unless another is given), so the last GO's failure shows under GO, not Engage, and GO waits and fails there
- `?engage=timeout`: the deck's screen is off, so Engage waits and fails
- `?eyebreak=upcoming|rest|moved|waiting|break|still|silent|resume`: the OCULAR_IMPLANT cards: heads-up, heads-up set for a program rest, heads-up for a break moved earlier to fit the rest (with `?program=resting`), DEFERRED (due mid-walk, waiting for the belt to stop, 8:12 before the pause), cooldown with the belt paused or left alone, cooldown during a call (no tones), RE-JACK card
- `?footfall`: FOOTFALL with the deck's step count moving about once a second (System -> Desk says the counter counts, Diagnostics shows the line moving; with `?walkaway=warning|idle` the card names the steps); `=frozen` the count still for 38 s with the belt running, `=none` the deck sending 0 the whole walk, `=off` the switch off with the count moving
- `?ghostpod=advertising|connected|error`: System -> Labs GHOST_POD
- `?ghostpower=waiting|linked`: GHOST_POD's power switch on, with no watch or a watch reading 135 W
- `?guided`: a guided task (GROUND_TRUTH) holding the dashboard open and on top, with UNLOCK (System, DECK shows GROUND_TRUTH outlined)
- `?heart=on|waiting`: System -> Heart rate with a watch picked and reading, or not broadcasting yet; in History every other walk has an average and maximum heart rate, and a pulse that crosses zones, so its ZONE_LEDGER shows (the walks between have none, so theirs stays hidden)
- `?hours`: the belt reminder counts belt hours
- `?hrcool=high|holding|clear|wait`: a COOL_DOWN step that ends at or under 114 bpm (60 % of 190), with a watch reading: past its minutes at 126 bpm (`pulse to 114`), past its minutes at 111 bpm with 18 s of the hold left, 1:35 of its minutes left with the pulse already down, or no reading (the minutes end the step)
- `?hrspark=steady|climb|gap`: PULSE_RATE's spark chart with a watch reading: a steady walk, a climb into a heart rate zone step (its band shows), or a minute with no reading
- `?hrzone=under|in|over|wait|settling`: a heart rate zone step (133 to 152 bpm) with a watch reading below, inside or above it, or not reading yet; `=settling` below it while the step waits for the pulse to settle
- `?idle`: the belt stopped
- `?lightsout`: LIGHTS_OUT on; on the HUD preview its toast
- `?link=scanning|connecting|reconnecting|nodata|bt-off|failed`: each treadmill link state
- `?linkup`: the treadmill links 3 s after load, then drops and links again every 8 s, so the HUD logo runs its LINK UP decode each time
- `?loginstorage`: the Strava login kept in the database because Windows Credential Manager failed, with its note under the account
- `?longhistory`: three walks a day for 14 months, so History lists the newest three months and offers Load older walks
- `?mac`: running on macOS: its words ("this Mac", System Settings), ⌃⌥ shortcuts, and System -> Permissions with Input Monitoring not asked yet; `=denied` with it turned off (the note under Neural flow)
- `?maxhr=178`: a max heart rate of 178 bpm set in System -> Heart rate (program heart zones use it)
- `?mark=2`: MARK_STOP set to stop the mock walk (1.72 km) at 2.0 km (any km in 0.5 steps), so Live shows the mark beside ENGAGE and DUMP and the HUD its MARK line (with `?minified` on the running strip); `=reached` the walk just reached its 2.0 km mark and is stopping; the minutes to the mark follow the belt's 3.2 km/h, or today's average with `?program=paused`
- `?minified`: the running strip; with `?program=resting|paused`, `?noprogram` or `?idle`; with `?hrspark=...`, `?hrzone=...` or `?heart=on|waiting` it shows PULSE_RATE
- `?minifykey=off|pause|scroll_lock`: the minify shortcut switched off, or on Alt+Pause or Alt+Scroll Lock (Windows)
- `?neural=active`: Neural flow easing the belt off while typing
- `?nohistory`: History empty: no walks, an empty week, DESK_SYNC and WALL_CLOCK
- `?noprogram`: no program running (Programs tags Workday LAST_RUN)
- `?noprograms`: no saved programs (Programs shows its empty state)
- `?nostrava`: no Strava credentials or account
- `?offline`: no treadmill saved yet
- `?onemonitor`: a single display
- `?pcwalk`: the WALKED stat pinned on the HUD at 38 % (2h 10m of 5h 40m); `=early` 6 minutes of PC time (`--`), `=long` 10h 05m of 11h 50m, `=none` no PC time today
- `?presenting`: Windows says a presentation or full-screen app is in front, so the HUD holds its non-urgent cards (with `?seated`, `?eyebreak=upcoming`, `?weekly`, `?due` or `?update=available&autoinstall=off`) and shows PRESENTING // CARDS DELAYED; `=off` the switch off in System -> Desk
- `?pins=CONTROLS,PROGRAMS,TIMER`: the HUD's pinned widgets, in that order
- `?program=ready|hold|still|resting|paused|interval|unanswered|passed|onestep`: a program waiting for GO after a rest, after a 0 km/h step (its steps have no kind), or after a reconnect found the belt still; mid-rest; paused by the user; or Interval walk on its 3rd brisk round (`INTERVAL 3/5`, 17:08 to its end); `unanswered` is `ready` past its 30 s hold (the strip, GO its main button); `passed` Workday resting after PASS on cycle 4 (CYCLE 4 PASSED on the HUD, the note on the Live card); `onestep` Post-meal in its only step, so NEXT reads `end walk`; each shows STEP_MAP on the Live page and the next step on the HUD
- `?programtones`: Program tones switched on (System, Desk); 3 s after load a cue fires: `=step` (or no value) the running program moves to its next step, `=wait` it waits for GO after a rest, `=speedup` its next, faster step starts in 5 s; SKIP fires the step cue while the belt runs
- `?quietnow`: Quiet now holds the belt at the 2.0 km/h quiet speed (the HUD's QUIET lit, its QUIET // DAMPED line, the tray's END QUIET); `=slow` the belt already at 1.8 km/h, so QUIET changes nothing and the HUD says why
- `?quota=5`: DAILY_QUOTA set to a 5 km daily target (System, Desk), so TODAY on the Live tile, the HUD panel and strip and STEP_MAP's readout shows today's km against it with its bar; any km from 0.5 to 60, and with `?daily=7.25` past the target the bar stays full
- `?reconnect`: the Strava login needs a fresh grant
- `?reject`: every command fails
- `?saved`: a walk saved for a manual Strava upload
- `?savefail`: saving a walk for Strava fails
- `?scan=empty|error|bt-off`: the connect dialog's Bluetooth scan
- `?seated`: the sit-too-long card (ATROPHY_WARNING); comma-separated variants `off`, `queued`, `long`, `none`, `one`, `many`, `folded` (the card folded into the strip's seated-time readout), `snoozed` (two snoozes taken, so SNOOZE 60 MIN)
- `?shortcuts=changed|taken`: System -> Shortcuts with Start or pause moved to Ctrl+Alt+S (RESET shows), or on a Mac (with `?mac`) ⌃⌥P held by another app
- `?sim`: the SIM tag
- `?speeddrift=drifting|held|waiting|outside|ended`: System -> Speed drift on (3.2 to 3.8 km/h, every 5 minutes) on a manual walk: setting the belt at 3.6 km/h (the HUD's SPEED DRIFT line), holding while Neural flow eases off, counting to the first change, the speed set outside the band, or ended by a speed set by hand; `?speeddrift` alone is the switch on with the belt still
- `?speedspark=steady|dips|gap`: VELOCITY's speed trace under VEL on the HUD and in Velocity's title row on the Live page: a steady 3.5 km/h walk, Neural flow easing off and then a call's quiet speed, or a minute with the link down; with the belt paused (`?program=paused`, `?deck=paused`) it ends in 3:20 at 0 km/h
- `?stasisclock=3909`: with the belt paused (`?program=paused`, or `?deck=paused` with `?stasis=...`), the STASIS clock starts at that many seconds instead of 3:20
- `?stasis=strip|hidden`: "When the belt is still" set to that, with the belt stopped (with `?program=resting` the strip shows the program's rest)
- `?status=9|countdown|stopping|standby`: an unknown status byte, the 3-2-1, the belt winding down, or the deck asleep (the HUD hides its panel; with `?program=...` the program stays and its GO is refused under GO)
- `?stepmap=closed|open`: the Live page shows the stats under a running program's card (as after STATS), or STEP_MAP again; kept like that press, in the preview's own storage. With `?program=interval&neural=active&hrspark=steady&quota=5&cadence&pcwalk` it is the fullest Live page
- `?stepsweep`: the running program moves to its next step 3 s after load and every 6 s after, so the HUD scanline sweeps with the step's name; with `?program=interval` Interval walk's names (WARM_UP, INTERVAL 3/5)
- `?strava=authorizing|uploading|processing|checking|backoff|error|paused`: each Strava state
- `?stravatoday=ready|mixed|running|none|fail`: UPLINK TODAY (System -> Strava, and History's Today heading) with two walks of today to send, one more already on Strava (its note), a walk running, no walk today, or the upload failing; no flag follows the mock History (today already on Strava)
- `?stridefit=4.5`: STRIDE_FIT set to 4.5 km/h in System, Calibration, so the program editor flags Brisk's 5.0 km/h step and Interval walk's 6.0 km/h steps; the belt runs at 5.0 km/h, so the Live speed slider shows the FIT mark and the HUD its ABOVE STRIDE_FIT line; Programs offers FIT_TO_DECK on Brisk, VO2 max and Interval walk
- `?swapglitch`: the belt (or the running program) pauses 3 s after load and goes on again every 3 s, so the header status, Engage, DUMP's line and HOLD/GO decode their new words (#459); with `?eyebreak=break` the SHUTTER step moves on too
- `?tally`: PROGRAM_TALLY on Programs: Workday 12 walks, 31 km, 2 h ago; Brisk 3 walks, 3 d ago; VO2 max one walk, 41 d ago; the other programs never ran, so their rows show no tally; `=long` four-digit counts on every program, `=fail` the read fails (no tally lines)
- `?textscale=121`: the Windows text size setting, any whole percent from 100 to 225, as the page zoom WebView2 applies for it (dev previews only; size the HUD preview window to 340 px wide)
- `?toasts`: the HUD toasts; `=deck` for the deck-start GO toast
- `?today=early|long`: History's Today timeline for 08:02 to 14:25 with a walk after lunch; `=early` 20 minutes in, `=long` 06:40 to 21:30
- `?traffic=recording|fast|saved`: the Diagnostics traffic recorder (`=fast` recording with POLL_RATE at 50 ms)
- `?typingspeed`: System -> Labs typing by speed on, with a table of five speed bands from 12 walks; `=empty` on with no walks counted yet
- `?update=available|downloading|failed|tomorrow|whatsnew`: auto-update states (`=tomorrow` on offer after today's automatic install; the HUD's UPDATE READY card needs `?autoinstall=off`)
- `?walkaway=warning|stopped|idle|stopping`: the walk-away cards: the idle warning counting down to the stop, the stopped card after a lock (also `=lock`), after no input, or with the stop on its way (OK only)
- `?weekly`: the last-week HUD card; `=long|new|down` variants
- `?wallclock=new|late|none`: History's WALL_CLOCK card with no desk days, a walk at 21:00 widening the row, or desk days with no walks
- `?weekshape=thin|new|fail`: History's WEEK_SHAPE card (`week_shape`) with three weeks of data and Monday never at the desk, with no weekday desk days (the card stays out of an empty History), or reading the averages failing; without the flag eight weeks with Thursday the low day
- `?wheel=off`: WHEEL_JOG switched off in System -> Desk, so the mouse wheel over the speed and incline readings on the HUD and Live does nothing and their tooltips drop the scroll line

Tests stub the Tauri APIs (`@tauri-apps/api/event|core|window`) in `src/test/setup.ts`,
since there's no Tauri runtime under jsdom.

## Releases

Every push to `main` (a merged PR) releases everything merged since the last `v*` tag as one
version (`.github/workflows/auto-release.yml`, logic in `scripts/release-version.mjs`). The bump
is the largest `release:major|minor|patch` label among those PRs (no label = patch;
`release:none` PRs don't count). Never bump versions, tag, or edit CHANGELOG.md by hand: each
PR adds a release note file `changes/<new|changed|fixed>-<slug>.md` (see `changes/README.md`),
which the release folds into CHANGELOG.md. All work goes to `main` through PRs. CI runs on
PRs and on `main` after each merge; the run on `main` saves the compiled Rust dependencies
(`shared-key: ci`) and PR runs restore them, so a PR compiles only this crate.
`ci-runner-retry.yml` re-runs a CI run's jobs, up to twice, when GitHub found no runner for them
(the `macos` job's "not acquired by Runner" cancel); a run where a job ran and failed is never retried.
`audit.yml` runs `cargo audit` and `npm audit` weekly (ignores, with reasons, in `src-tauri/.cargo/audit.toml`).
`build-roadmap-issue.yml` builds a roadmap issue when Fresh Brewed Design labels one of its own issues
`roadmap:next`: Claude opens a PR that closes it (secret `CLAUDE_CODE_OAUTH_TOKEN`). Only its
account (user ID 3596382) can start it, as both the issue's author and whoever added the label.
`pr-followup.yml` is how he asks for changes afterwards: a comment or review of his on a PR that
says `@claude ...` starts a run that changes that PR's branch and replies there (again only his
account; PRs from forks are refused). Neither run appears in the desktop app. Both install
Claude Code from npm first, because the action's own installer does not run on Windows.

The GitHub release body is the version's CHANGELOG section (`release-version.mjs` writes it to
a file and auto-release passes it on; a hand-pushed `v*` tag reads it from CHANGELOG.md), then
the download notes (Windows SmartScreen, Mac Gatekeeper) below an `<!-- installer-note -->`
marker, which the app cuts off. The Windows job publishes the release; the `macos` job runs
after it and adds a universal `.dmg` and the signed `.app.tar.gz` updater bundle to the same
release, with tauri-action adding `darwin-aarch64` and `darwin-x86_64` to the `latest.json` the
Windows job wrote (after it, so the two never write it at once; it reuses the Windows job's body,
since `latest.json`'s notes are the body). The
release build signs the installer with the updater key and tauri-action uploads `latest.json`
plus the `.sig`: `release.yml` turns on `createUpdaterArtifacts` with
`--config src-tauri/tauri.release.conf.json` and reads the key from the
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` secrets of the `release`
environment (deployments limited to `main` and `v*` tags, so no other branch's workflow can read them). The public key is in `tauri.conf.json`
(`plugins.updater.pubkey`); the private key never goes in the repo. Local builds need no key.
The `android` job (#562) runs after the Windows job too, beside `macos`: it builds neon-core and
the real flavor's release APK through `scripts/build-android-release.sh` (version `-PneonVersion`
from the tag, versionCode major·1,000,000 + minor·1,000 + patch), signs it with the upload key
from the `release` environment's `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEY_ALIAS` and
`ANDROID_KEY_PASSWORD`, and uploads `neon-strider-<version>.apk` to the release; the phone
installs and updates it through Obtainium (docs/android.md). `android-core.yml` runs the same
script with a throwaway key on every Android change, so a broken release build fails its PR.

## Voice

The neon/cyberpunk theme is part of the product, including text the app writes elsewhere
(Strava titles and descriptions, HUD messages, toasts). One name per thing (#392, names chosen
by Fresh Brewed Design): each reading has one codename, the name on Live tiles and the HUD page
(`DECK_CYCLES`, `DISPLACEMENT`, `DAILY_TOTAL`, `LOCOMOTION_INC`, `METABOLIC_BURN`,
`NEURAL_FLUIDITY`, `LIFETIME_ODOMETER`, `PULSE_RATE`); speed is `VELOCITY` and incline `TILT`
everywhere in the UI. The HUD panel keeps its short labels (VEL, TILT, TIME, DIST, TODAY, STEPS,
BURN, FLOW, ODO, HR). Each codename's plain meaning is in `src/names.ts` (`PLAIN`): a small grey
line under the codename on Live tiles and cards (`PlainLine`, `.hud-plain`), `plain meaning ·
HUD: SHORT` on the HUD page's rows; `CODENAME: Plain phrase` in System labels
(`systemLabel`). Add a codename there before giving it a plain line. The treadmill link reads
LINKED, RELINK 11S or NO_CARRIER (plain line: treadmill offline) on the HUD chip and the
dashboard rail and banner; the HEART_LINK and GHOST_POD chips say NO_CARRIER too. The HUD chip
stays on one line. The sit-too-long card and its setting are ATROPHY_WARNING; STASIS is only the paused
belt. The footfall safety stop, its card and its setting are DEADMAN_SWITCH (plain line: empty-belt stop). The Strava templates' default text keeps its own codenames, ALTITUDE_BIAS included. New names (2026-12-15): don't coin SCREAMING_SNAKE compounds of two ordinary
words (`HOLD_JACK`, `TIME_LEFT`); they read as noise, not as cyberpunk. A real term from the genre
that a fan would recognise and whose meaning fits (ICE, flatline, jack in, simstim, daemon) is
welcome; otherwise give the new thing a short plain name. The codenames above and the ones already
in the app stay as they are. Use the
`NEON STRIDER // ...` style; keep explanations in plain sentence-case English so they stay
readable. Units: the user's stats are metric (km, km/h, kg); a manufacturer's spec is quoted in
its own unit. The belt reminder is km: the sticker on the deck gives 200 km (125 miles), which is
the default.

Lines that sit together as a set take one grammatical shape: the plain lines of a button row,
the options of a list, the rows of a table, the bullets under a heading. A button's plain line
says what the press does as a verb and its object (NEXT `skip step`, or `end walk` on a program's last step, PASS `skip cycle`, END
`pause belt`). A consequence worth saying takes the same shape or goes in the tooltip; one item
never switches grammar to carry it.

## Conventions

- **The belt never starts moving without a user action in that moment** (Engage, GO, RE-JACK,
  starting a program, a speed set by hand, a HUD or shortcut press, or a start at the treadmill
  with its own buttons or remote). The app never starts or
  resumes the belt by itself after a restart, a reconnect, an update, an unlock or a call
  ending; carrying on with a belt that never stopped is fine. The engine enforces it with
  `hold_auto_start` (set on each new connection, released once the deck is seen moving on it or
  the user asks for a start): while it holds, the automatic start and resume and the programs'
  `kick_resume` stay off, and a program that wants the belt moving waits, paused, for GO. A
  program never starts a still belt by itself either: running it is the press for its first
  step, but a later step that would take a still belt to moving (the next cycle after a rest, a
  walking step after a 0 km/h step) pauses it with `ActiveProgram.wait` set (`ProgramWait`) and
  sets the hold again until GO (or Engage, which is GO on a paused program). A start at the
  treadmill is a press too: on a paused or waiting program it is GO (`watch_for_deck_start`:
  the deck reported the belt still since the pause, then moving for `DECK_GO_DEBOUNCE`, with
  no app start in flight), and during a rest it becomes a manual walk. The app's own main start
  control during a rest on a still belt (`toggle_start`: the HUD's main button, GO with "next
  cycle" there, the Alt start shortcut, the tray's Engage) ends the rest instead: it is SKIP REST
  (`skip_program`), so the next cycle starts at its first step's speed; on a moving belt it
  pauses as ever, and Start (the cards' RESUME) is unchanged. A pause at the treadmill on a
  walking program pauses the program with it (`notice_deck_pause`), so GO resumes the step. A
  start the user asked for that a paused deck lets go by is sent again while its start watch
  waits (`start_requested_at`, `control_packet`'s Paused arm, up to `link::START_TIMEOUT`), as a
  stopped deck gets it again. NEXT (`program_skip`) is a press and
  may start the belt; a step between two moving speeds stays automatic. PASS (`pass_program`,
  `Command::ProgramPass`, #428) sits out one cycle of a repeating program and rests until the next
  cycle's usual time (`ProgramRun::cycle_s`, wall-clock seconds since the cycle was due); it never
  starts the belt, and the next cycle on a still belt waits for GO. A program that ends
  (END, NEXT on its last step, or into a rest) while the belt isn't moving leaves it still: the
  speed from before waits in `engage_speed` for the next Engage or RE-JACK. New calibration
  points (a settings sync, a point saved or deleted) never move a running belt: the deck keeps
  its byte (`CurveHold`) until the next speed change or step. Tests in `engine.rs`,
  `programs.rs` and `sim.rs` pin it.
- Before building a feature, run `node scripts/feature-inventory.mjs <word>` and grep the code for the behaviour itself (toast and card text, snapshot fields, settings); improve what exists instead of adding a near-duplicate.
- After a batch of Rust edits, run `cargo clippy --all-targets` in `src-tauri/` (it checks the test code too), not `cargo check` after every edit.
- The Rust version is pinned in `rust-toolchain.toml`; bump it there and in the workflows together, and fix any new clippy lints in the same PR.
- Packet decoding and speed/calibration scaling belong in **Rust**, not JS.
- UI text is never smaller than 11px.
- Text that changes in place (a live number, a countdown, a state word, a button's busy label) goes
  through `Swap` (`src/components/Swap.tsx`, CSS in `swap.css`): it keeps the room of its longest
  wording, from the same formatter or lookup as the shown text, and puts digits in cells as wide as
  the font's widest digit (Orbitron has no tabular figures). Stats give their longest form as
  `hold` in the widget registry. No set widths for it.
- Siblings in a row share the row's grid lines (subgrid); never centre each sibling's content
  independently. A row of buttons with plain lines, steppers, tiles or stat cells is a
  `.lineup` and each sibling a `.lineup-item` (`src/components/lineup.css`; on the dashboard
  through `src/dashboard/lineup.tsx`, and lists and stat columns as one grid whose rows are
  `grid-cols-subgrid`): names sit on
  one line and plain lines on the next by construction, so a line that wraps in one sibling makes
  that line taller for all of them, and no blank line, min-height or tuned size is needed to keep
  them level. A lineup item can't be a size container (containment cuts it off the row's lines):
  put `container-type` on a child.
- Layout is structural: the lineup, the wrap row (buttons that wrap by themselves, in pairs) and
  the side row (text with its controls beside it or under it at the full width), all in
  `src/components/lineup.css` (header: the rules) and `src/dashboard/lineup.tsx`, plus intrinsic
  grid and flex. No breakpoint, container or media query whose number comes from measuring labels,
  no per-row special case; px only for hairline borders, drawn shapes and sizes the window fixes.
- No native dialogs (`alert`, `confirm`, `prompt`, or OS message boxes): confirmations use the
  store's `confirm` (`ConfirmDialog`) and results show under the control via `<ActionStatus>`;
  eslint enforces it.
- Prefer precise types; the repo passes `eslint` with no `no-explicit-any` and no lint
  suppressions.
- For Zustand effects that only *call* actions, read them via `useTreadmillStore.getState()`
  or select the stable action — don't depend on the whole store object.

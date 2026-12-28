# Android (POCKET_DECK)

An early Android app lives in `android/`
([#555](https://github.com/Fresh-Brewed-Design/neon-strider/issues/555)): Kotlin, Jetpack Compose
and Material 3, on the desktop's engine (`src-tauri/neon-core`) through UniFFI. It builds and
opens with the Live, Programs, History and System tabs. It links to the treadmill over Bluetooth
([#558](https://github.com/Fresh-Brewed-Design/neon-strider/issues/558),
see "Treadmill link" below). It signs in to DATA_HAVEN and shows every
walk in History ([#556](https://github.com/Fresh-Brewed-Design/neon-strider/issues/556)), and
BIO_FEED sends those walks to Health Connect
([#557](https://github.com/Fresh-Brewed-Design/neon-strider/issues/557)). A whole walk runs from
the phone, saves there and goes through DATA_HAVEN to the PC
([#559](https://github.com/Fresh-Brewed-Design/neon-strider/issues/559), see "Walks on the
phone" below), and HEART_LINK reads a watch's heart rate into it
([#581](https://github.com/Fresh-Brewed-Design/neon-strider/issues/581), see "Heart rate on the
phone" below). Strava auto-sync sends the phone's walks from the phone
([#582](https://github.com/Fresh-Brewed-Design/neon-strider/issues/582), see "Strava from the
phone" below). Programs are picked, edited and run from the phone and sync with the PC
([#560](https://github.com/Fresh-Brewed-Design/neon-strider/issues/560), see "Programs on the
phone" below). There is no store listing: each release carries a signed APK, installed and kept
up to date with Obtainium ([#562](https://github.com/Fresh-Brewed-Design/neon-strider/issues/562),
see "Release APK" below).

## Layout

- `android/app/src/main`: the UI, the theme and `deck/DeckGateway.kt`, the one interface between
  the screens and the engine. Its types (`DeckSnapshot`, `DeckPress`, `ProgramEntry`) are the
  app's own copy of neon-core's `CoreSnapshot` and `DeckCommand`, so the screens never touch the
  generated bindings. `deck/SampleSnapshots.kt` holds the fake snapshots the previews and the mock
  use (a walk in progress, idle, a program running, a program waiting for GO, no treadmill).
- `android/app/src/mock`: `MockDeckGateway`, a Kotlin stand-in for neon-core.
- `android/app/src/real`: `CoreDeckGateway` over neon-core's `Deck`, the generated bindings
  in `core/neon_core.kt`, and the treadmill link in `link/` (`CoreRuntime`, `GattTransport`,
  `GattQueue`, `LinkService`) with its permissions and service in the flavor's manifest.
  `link/HeartTransport.kt` is HEART_LINK's second GATT client, on the same service's beat.
- Each flavor has a `createDeckGateway()` in `deck/FlavorDeck.kt`; `DeckViewModel` calls it.
- DATA_HAVEN and BIO_FEED: `haven/HavenGateway.kt` is their door (the app's own types),
  `haven/HavenViewModel.kt` runs the sync timer and BIO_FEED's sends, and `bio/` holds the Health
  Connect records (`HealthRecords`, a pure function), the store and port interfaces and the
  permissions-rationale activity. The real flavor's `haven/CoreHavenGateway.kt` wraps neon-core's
  `Haven` and `haven/KeystoreSecrets.kt` keeps the sign-in; the mock's `MockHavenGateway` and
  `FakeHealthPort` fake the account, the walks and Health Connect.

## Flavors

| Flavor | Engine | Needs |
| --- | --- | --- |
| `mock` | `MockDeckGateway`: fake snapshots, presses move them roughly as the engine would; `MockHavenGateway` and `FakeHealthPort`: a fake account, walks and Health Connect | nothing native |
| `real` | neon-core's `Deck` and `Haven` through UniFFI, with the Bluetooth link, Firebase and Health Connect | `libneon_core.so` per ABI |

The mock installs beside the real app (application id suffix `.mock`, launcher name "Neon
Strider mock"). It is what Compose previews and tools that can't build Rust (AI Studio) use. Belt
safety and calibration exist only in neon-core, never in the mock.

## Treadmill link

HARDWARE_LINK on the System tab connects the phone to the FitShow deck. With no treadmill
remembered and no scan or link under way, nothing runs in the background. Nothing on the phone
is behind a Labs switch: the switches the first builds had (`labs_phone_link`,
`labs_phone_heart`, `labs_data_haven`, `labs_phone_strava`, `zone_incline_trim`) are deleted at
the first start of a build without them. One saved off also forgets what would have linked or
signed in by itself: the remembered treadmill, the picked sensor, the DATA_HAVEN sign-in or the
Strava login.

- **One engine.** The phone has no protocol, belt or link rules of its own. neon-core's
  `pocket.rs` runs the engine on the transport's beat and plans the link: a scan, up to three
  connect tries, then the desktop watchdog's backoff (15 s while the app is on screen, then 30 s,
  1 min and 2 min), and a link with no status frame for 10 s dropped and tried again. Its words
  (LINKED, SCANNING, LINKING 1/3, RELINK 15S, NO SIGNAL, BT OFF, NO_CARRIER) and the problem
  sentences are the desktop's, with the phone's names. `ffi.rs` hands it to Kotlin as `Deck`.
- **Transport.** `GattTransport` does what each tick asks: a scan filtered to the FitShow service
  (0xFFF0), then connect, a larger MTU (64; FitShow packets fit the default too), discovery, the
  status subscription (0xFFF1) and the engine's writes to 0xFFF2, one GATT operation at a time
  (`GattQueue`). It writes only the engine's packets.
- **Foreground service.** `LinkService` (type connectedDevice) drives the tick with the screen
  off and holds a partial wake lock while linked, because the deck answers only polls. Its
  notification shows the link and, during a walk, the time, distance and belt speed. Its buttons
  are HOLD or STASIS and DUMP: they pause or stop the belt and never start it. The service stops once nothing
  is linked, under way or remembered. Android doesn't restart it after the process is killed: the
  next app start reconnects.
- **Permissions.** Nearby devices (BLUETOOTH_SCAN, `neverForLocation`, and BLUETOOTH_CONNECT) on
  Android 12 and later, location on Android 11 and older, and notifications on Android 13 and
  later. Each is explained in one sentence before Android asks; a refusal shows in place, with
  SETTINGS once Android won't ask again.
- **Belt safety.** Unchanged and enforced in neon-core: every new link holds the automatic
  start. A reconnect after the phone sleeps, Bluetooth toggled, or a killed and restarted process
  (a fresh deck) adopts a moving belt and never starts a still or paused one. `src-tauri/src/sim/phone.rs`
  runs those scenarios against the simulated deck on the desktop's CI.
- **One link at a time.** A FitShow deck takes one link. One held by the PC doesn't advertise, so
  a scan says a treadmill linked to the PC stays hidden from the phone, and a connect it never
  takes says the treadmill takes one link at a time.
- **Stored.** The remembered treadmill and the walks are in neon-core's database
  (`treadmill.db`, the desktop's schema) in the app's private files. A walk adopted after the
  process was killed, or after a link down for over 30 s, starts a new walk; the one left open
  ends as last saved.

### Try on hardware

- [ ] Connect to the Ares 11 Elite.
- [ ] Lock the phone mid-walk: the link is held.
- [ ] Kill the app with the belt moving: the walk is adopted on reopen.
- [ ] The belt never starts by itself.

## DATA_HAVEN on the phone (#556)

DATA_HAVEN on the System tab signs the phone in to the same cloud account as the PC.

- **One implementation.** The phone runs the desktop's cloud code, which lives in neon-core's
  `cloud/`: the project config sources, Firebase Auth REST (`signInWithIdp` for a Google ID token,
  `signInWithPassword`), the token refresh, the Firestore reads and the walks pull and merge
  (`cloud/pull.rs`). `pocket_haven.rs` holds the phone's state and pass, and `ffi.rs` hands it to
  Kotlin as `Haven`. Kotlin gets the Google ID token, keeps the stored sign-in and shows words.
- **Built-in project.** SIGN IN opens Credential Manager (`androidx.credentials` with `googleid`)
  for the built-in project's Web OAuth client, and neon-core trades the Google ID token for a
  Firebase sign-in. The Google account must be allowed on the project, as on the PC.
- **Your own project (#568).** SCAN QR reads the PC's SHOW QR with Google's code scanner
  (`play-services-code-scanner`: Play services shows the camera, so the app has no camera
  permission). The config is checked as a pasted one is, kept as `data_haven_project`, and then
  email and password sign in. The password goes to Firebase once and is never kept or logged.
- **Tokens.** Only the Firebase refresh token is kept, with the account's uid, email and project,
  as the desktop keeps it (`dataHavenLogin`). `KeystoreSecrets` encrypts it with AES-256-GCM under
  an Android Keystore key and keeps only the ciphertext in the app's private preferences; backups
  are off. The ID token stays in memory. No token is logged or shown.
- **History.** Each pass first sends the phone's own walks (see "Walks on the phone"), then reads
  device names, the walks changed since the last pass, 100 to a page, and the treadmill profiles
  into neon-core's database in the app's files, with the desktop's merge rules. History lists
  every walk with the device that recorded it (the phone's own say so), under DAILY_TOTAL and this
  week's totals, all read from that database. A pass runs at sign-in, on SYNC, after a walk ends,
  and every 5 minutes while the app is on screen. The phone stops at 12,500 reads a day, a
  quarter of the free plan (the PC takes half).
- **TLS.** The Android library uses rustls with ring and Mozilla's root certificates
  (`webpki-root-certs`), handed to reqwest as a finished configuration: no OpenSSL to cross-compile
  with cargo-ndk, and no Java component to read Android's certificate store. The desktop keeps its
  native TLS.

### Setup for the built-in project

The build reads these from a Gradle property (`-P` or `~/.gradle/gradle.properties`), then
`android/local.properties`, then the environment. None is a secret; none is ever committed. With
`NEON_STRIDER_FIREBASE_PROJECT_ID` or `NEON_STRIDER_FIREBASE_API_KEY` missing, DATA_HAVEN offers
only your own project; with the Web client missing, SIGN IN is hidden.

- `NEON_STRIDER_FIREBASE_PROJECT_ID`, `NEON_STRIDER_FIREBASE_API_KEY`,
  `NEON_STRIDER_FIRESTORE_DATABASE_ID`: the desktop's values (docs/cloud.md).
- `NEON_STRIDER_GOOGLE_WEB_CLIENT_ID`: the project's OAuth client of type "Web application" (Google
  Cloud console, APIs & Services, Credentials; Firebase made one as "Web client (auto created by
  Google Service)"). Credential Manager asks Google for an ID token with this audience.

Owner steps, once:

1. **Add an Android OAuth client.** Google Cloud console, APIs & Services, Credentials, Create
   credentials, OAuth client ID, type Android: package name `com.freshbreweddesign.neonstrider`
   and the SHA-1 of the key that signs the APK (`keytool -list -v -keystore <keystore>`; for a
   debug build, `~/.android/debug.keystore` with password `android`). Google checks the app's
   signature against it before Credential Manager hands out a token. Add one for each signing key.
2. **Keep the consent screen in testing**, with only the owner's account, as for the desktop.
3. **Put the four values in `android/local.properties`** (ignored by git) for a local build.

CI builds without them, so its APKs offer only your own project.

### Try on hardware: #556

- [ ] SIGN IN with the owner's Google account on a phone with Google Play services.
- [ ] A walk from the PC shows in History within 5 minutes, with "Recorded on" and the PC's name.
- [ ] DAILY_TOTAL and this week match the PC's History.
- [ ] SCAN QR reads the PC's SHOW QR, and email sign-in to that project works.
- [ ] SIGN OUT, then open the app again: still signed out.

## BIO_FEED: Health Connect (#557)

BIO_FEED on the System tab (shown while DATA_HAVEN is on) writes each walk that reaches the phone
to Health Connect, so Google Fit, Fitbit and other apps see it. Its switch is a setting in the
phone's database (`bio_feed_enabled`), off by default.

- **Availability.** `HealthConnectClient.getSdkStatus`: not installed or out of date offers
  INSTALL (the Play Store, Android 13 and older); Android 14 and later carry Health Connect.
- **Permissions.** Write exercise sessions, distance, steps, total calories and heart rate, and
  read exercise sessions (`HealthPermissions.NEEDED`; the read is only for the same-walk check
  below). ALLOW also asks for the optional kinds (`HealthExtra`: speed, elevation gained, and
  activity intensity where Health Connect has it) and for reading in the background where it has
  that (`HealthPermissions.toAsk`). BIO_FEED sends the rest without them; while one is not held,
  ALLOW MORE offers them again (`HealthPort.optionalMissing`). ALLOW opens Health Connect's own screen. `bio/PermissionsRationaleActivity` says what
  BIO_FEED writes and reads; the real flavor's manifest offers it for `ACTION_SHOW_PERMISSIONS_RATIONALE` and, on
  Android 14 and later, as `VIEW_PERMISSION_USAGE` (the privacy policy Health Connect links).
- **Per walk** (`HealthRecords.build`, from neon-core's `WalkExport`): an `ExerciseSessionRecord`
  (walking: Health Connect has no treadmill walking type, and a treadmill run would be wrong;
  titled from the Strava title template through neon-core's `strava_plan`, the template the PC
  syncs to the profile; notes naming the programs run and the climb, `pocket_haven::walk_notes`;
  walking and pause segments, a pause being the belt still for 10 s or more,
  `pocket_haven::walk_segments`), `DistanceRecord`, `StepsRecord`, `TotalCaloriesBurnedRecord`
  (METABOLIC_BURN) and `HeartRateRecord`s from the samples with a reading, an hour to a record.
  Where allowed: `ActivityIntensityRecord`s (each moderate or vigorous stretch by the ACSM
  equation), `SpeedRecord`s (the calibrated belt speed each second, an hour to a record) and
  `ElevationGainedRecord`s (ALTITUDE_GAIN's metres for each run of climbing minutes,
  `pocket_haven::climb_spans`), so an app such as Cadence can work out each minute's effort from
  speed and grade. A value the walk lacks makes no record.
- **IDs.** Every record's clientRecordId is `neon-strider:<cloud_id>:<kind>` (the parted kinds'
  `:heart:<hour>`, `:speed:<hour>`, `:active:<n>`, `:climb:<n>`), and its clientRecordVersion the
  walk's `updatedAtMs` in the cloud plus `HealthRecords.RECORD_FORMAT` (raised when unchanged walks
  gain records, so SEND HISTORY replaces them). Sending a walk again replaces it when it changed and
  adds nothing when it did not.
- **When.** After each pass that brought new or changed walks (neon-core queues them while
  BIO_FEED is on, `bio_feed_queue`), and SEND HISTORY for a date range, with its progress under the
  button. A walk another device deleted is deleted from Health Connect too.
- **History** says under the totals whether today's walks are in Health Connect, how many wait, or
  why BIO_FEED can't send them (`HistoryWords.health`, the DAILY_TOTAL widget's rule).
- **With the app closed** (#614). A walk from the PC has to reach Health Connect before local
  midnight to count in Cadence that day, so a WorkManager job runs the same pass every 15 minutes
  on a network (`haven/BioFeedWorker.kt`, unique work `bio-feed-background`, KEEP): a sync, then
  a BIO_FEED round. `HavenViewModel` schedules it while signed in with BIO_FEED on and the
  permissions held (`BioFeedScheduler.wanted`), and cancels it on sign-out or BIO_FEED off. The
  worker also cancels itself when it finds either. WorkManager keeps it across a reboot and an
  update; the app has to be opened once to sign in and allow. The same-walk check reads other apps'
  workouts, which Health Connect refuses off screen without `READ_HEALTH_DATA_IN_BACKGROUND`.
  Without that permission, or on a Health Connect that lacks the feature, the job only syncs and
  the walks wait for the app on screen. Writing needs no extra permission. With the permissions
  revoked, the job ends quietly and the reason shows under BIO_FEED the next time the app opens.
  The screens and the job share one `Haven` per process (`createHavenGateway`) and one BIO_FEED
  lock (`BioFeedRound.lock`), so the queue's bookkeeping never races. The on-screen 5-minute timer
  is unchanged, and there's no foreground service.
- **Same walk from a watch** (`bio/SameWalk.kt`). A watch that recorded the walk too (Garmin
  Connect writes its activities to Health Connect) would make two sessions of the same minutes.
  Before each send, BIO_FEED reads the exercise sessions around the walk; another app's walking,
  running, treadmill, hiking or other-workout session covering at least half the walk's time
  means the walk is left to that app (our session, totals, heart rate and intensity are deleted,
  and the walk counts as done). The belt's speed and climb still go in beside the other app's
  session (`HealthRecords.details`), since a watch on a treadmill records neither and neither adds
  to a daily total the watch counts. After each pass, walks BIO_FEED sent in the last 3 days that
  another app has sent since are taken back the same way. Health Connect refuses reading other apps' data with the app off
  screen; then nothing is sent and the walk waits for the next pass, with its sentence under the
  switch. The Strava side has the same rule (`strava_plan::find_duplicate`).
- **Status.** The last walk sent, and any problem in one sentence under the switch.

### Try on hardware: #557

- [ ] A PC walk appears in Health Connect with its distance, steps and calories.
- [ ] Editing the walk updates it.
- [ ] Deleting it removes it.
- [ ] SEND HISTORY twice leaves no duplicates.
- [ ] A treadmill walk recorded on the watch too shows once in Health Connect (the watch's),
  whichever reaches Health Connect first.

### Try on hardware: #614

- [ ] ALLOW asks for reading in the background (Android 15 or a recent Health Connect).
- [ ] With BIO_FEED on, close the phone app. Walk on the PC: within about 15 minutes, the walk
  appears in Health Connect without opening the app.
- [ ] Reboot the phone without opening the app, walk on the PC: it still arrives.
- [ ] With Cadence's "ignore walking" off, a 20-minute PC walk links to a matching Cadence
  movement task the same day, without opening Neon Strider.
- [ ] Turn BIO_FEED off: nothing more is sent in the background.

## Walks on the phone (#559)

A whole walk runs from the phone with HARDWARE_LINK on, and saves there like a PC walk.

- **Live.** The walk's stats scroll at the top (DECK_CYCLES, DISPLACEMENT, LOCOMOTION_INC,
  PULSE_RATE, and a running program's card); the belt controls are docked at the bottom for one
  thumb: VELOCITY and TILT with their values and minus and plus, then ENGAGE (STASIS while the
  belt moves, RE-JACK when paused, HOLD and GO for a program) and DUMP to end the walk. The belt
  starts only from a press there or at the treadmill.
- **Saved.** neon-core's `pocket_walks.rs` writes the walk to the phone's database as the desktop
  writes a PC walk: a row when the belt starts it, a sample a second, the totals every 5 seconds
  and after a 5-minute pause, and the end at the stop. History shows it at once.
- **To the PC.** Every walk that ends joins the outbox
  (`cloud/outbox.rs`, the desktop's rows and retry backoff), signed in or not. Each sync pass sends
  it before it pulls, with the desktop's session and sample documents and the phone's own device
  id, so the PC's next pass (5 minutes at most) shows it in History, recorded on the phone. While
  BIO_FEED is on it also waits for Health Connect. Offline, it waits; nothing waits on the network.
- **Calibration and DECK_PROFILE.** Each pass reads the treadmill profiles the PC syncs (#553): the
  belt loop, GROUND_TRUTH's points, STRIDE_FIT, DECK_PROFILE and the limits set in System ->
  Treadmill (#578), kept by the treadmill's Bluetooth
  address (`deck_profile::device_key`, the same on both). Each link loads them; a copy that arrives
  during a walk waits until the belt is still. Since #561 they sync both ways with the desktop's
  plan (`cloud::items`, newest change kept), so a point GROUND_TRUTH saves on the phone reaches
  the PC. A phone that only took them before reads every profile again once and takes the PC's
  copy before it sends anything.
- **LIGHTS_ON.** On System with HARDWARE_LINK on, a setting in the phone's database
  (`phone_keep_awake`), on by default: the screen stays on while the belt runs, and may sleep while
  it is paused or still.
- **Notification.** Time, distance and belt speed, with STASIS and DUMP. There is no start
  button on a manual walk; a running program's buttons are its own (see "Programs on the phone").
- **Strava.** With STRAVA on, the phone sends the walk itself (see "Strava from the phone").

### Try on hardware: #559

- [ ] A 10-minute walk from the phone only: ENGAGE, a speed and incline change, STASIS, RE-JACK, DUMP.
- [ ] It shows in History on the PC within minutes, recorded on the phone.
- [ ] It shows in Health Connect with BIO_FEED on.
- [ ] STASIS and DUMP work from the notification with the screen off.
- [ ] The screen stays on while the belt runs, and sleeps with LIGHTS_ON off.
- [ ] The phone's distance matches the PC's for the same speed after a sync (the PC's calibration).

## Heart rate on the phone (#581)

HEART_LINK on the System tab reads the heart rate a watch broadcasts (the standard Heart Rate
service, 0x180D, such as a Garmin with Broadcast Heart Rate on) and saves it with the walk, as the
PC does. Nothing is read until a sensor is picked.

- **One engine.** neon-core's `pocket_heart.rs` plans the sensor's link beside the treadmill's in
  `pocket.rs`: each beat's `TickPlan.heart` says scan, find and connect, or let go, and
  `heart_rate.rs` decodes the Heart Rate Measurement bytes (0x2A37) and holds the rules the PC
  uses: retries 10 s apart, doubling to a minute while the watch isn't broadcasting, and a
  reading older than 6 s dropped. Its words (LINKED, SEEKING, WAITING, FAULT, NO_CARRIER) and
  sentences are the PC's.
- **Transport.** `HeartTransport` scans filtered to the Heart Rate service for SCAN, finds the
  picked sensor with a scan filtered to its address before each connect (Android then knows the
  watch's address type), connects, discovers and subscribes. It hands every notification to
  neon-core and writes nothing but the subscription.
- **Both links at once.** The treadmill and the sensor are two GATT clients, linked together.
  Scans run one at a time: the sensor's scan or find waits for the treadmill's scan, and the
  other way round. The sensor links while the app is on screen or the treadmill is linked, so a
  watch that isn't broadcasting costs no scans the rest of the day; with the app in the
  background and no treadmill, the sensor is let go and the service can stop.
- **Saved.** Each second of a walk saves the fresh reading with its sample
  (`samples.heart_rate`), and the walk's average and maximum come from those, as on the PC, so
  they reach the PC through DATA_HAVEN and Health Connect through BIO_FEED.
- **Settings.** The picked sensor is the PC's setting (`heart_rate_sensor_id`,
  `heart_rate_sensor_name`), kept in the phone's database on its own. MAX_HR on HEART_LINK sets
  the maximum heart rate on the phone (#561, 120 to 230 bpm, `max_heart_rate`); each DATA_HAVEN
  pass takes `maxHeartRate` from the profile the PC syncs, and one set on the phone goes up first
  as that field alone (an update mask, `phone_max_heart_rate_dirty` until it is sent), waiting for
  the PC's first profile when the cloud has none, so the PC's other settings never read as cleared. Heart rate zones on the phone come with programs
  (#560).
- **It only reads.** The reading goes to the samples and the screens, and once a second to the
  engine's `heart_bpm` for a running program's heart zone (#560), which only trims a moving belt
  as on the PC. `sim/phone.rs` runs a manual walk with a watch that climbs, goes quiet and comes
  back, and checks the deck hears only polls.
- **Live.** PULSE_RATE shows the reading, a dash without one.

### Try on hardware: #581

- [ ] SCAN finds the watch with Broadcast Heart Rate on; USE links it and the System panel reads LINKED with the bpm.
- [ ] A Garmin HRM 600 out of pairing mode shows the "hold until it flashes purple" line; holding its button until purple bonds it (Android may ask to pair), and after that it links without pairing mode.
- [ ] PULSE_RATE shows on Live during a walk from the phone, with the treadmill linked at the same time.
- [ ] Lock the phone mid-walk: heart rate keeps arriving (the saved walk has no long gap).
- [ ] Stop broadcasting on the watch: WAITING, and the reading returns within about a minute of starting again.
- [ ] The saved walk carries heart rate on the PC after a sync, with its average and maximum.
- [ ] With BIO_FEED on, Health Connect shows the walk's heart rate.
- [ ] A max heart rate set on the PC shows on the HEART_LINK panel after a sync.

## Programs on the phone (#560)

The Programs tab picks, edits and runs the same programs as the PC. Running one needs the
treadmill linked (HARDWARE_LINK); editing works any time.

- **One engine.** neon-core's `programs.rs` runs them, as on the PC: running a program is the
  press for its first step, a later step that would start a still belt (after a rest or a 0 km/h
  step) waits for GO, and a heart zone trims only a moving belt. `pocket.rs` keeps the list, the
  last run and the running program in the phone's database under the PC's keys (`programs`,
  `program_last_run_id`, `program_active_run`).
- **Editor.** NEW or EDIT opens the program: its name, one program step per row (kind, minutes,
  speed, tilt, heart zone or pulse target), and its repeat. Tapping a row opens the step in a
  bottom sheet. Errors show under their fields as on the PC (`ProgramDraft.kt`, the desktop's
  `draft.ts`), SAVE runs the engine's checks, a step faster than STRIDE_FIT is flagged, and
  FIT_TO_DECK is offered on an unedited seed, as on the PC. Zones are a share of the maximum heart
  rate the PC syncs.
- **ZONE_TILT.** Each zone step picks SPEED, INCLINE or BOTH to trim; a new zone starts on BOTH,
  as on the PC.
- **RUN** on Programs opens Live once the engine takes it (`jumpAfter`); a refused RUN stays on
  Programs with its reason under the button.
- **Live and the notification.** The program card shows the step's kind (`INTERVAL 3/5`), its
  progress, the time left, the heart zone and NEXT, PASS (a repeating program) and END (a one-step
  program shows its time once, and NEXT on a last step reads `finish program`); the main
  button is HOLD or GO. While a program runs the notification's buttons are HOLD or GO, NEXT and
  END. GO there is the user's tap, as GO on Live.
- **Screen off and a killed process.** The engine ticks on the link service's beat, so a program
  runs on with the screen off. The running program is saved at each step change and every 5 s;
  a process Android kills carries on at the same step once the belt is found running, and waits
  for GO when the belt was stopped meanwhile (`sim/phone.rs`).
- **Sync.** With DATA_HAVEN on, each pass syncs the programs both ways with the PC's documents
  and its last-writer-wins plan (`cloud/items.rs`, `cloud/programs.rs`, now in neon-core): a
  program edited on the PC shows on the phone, and one edited on the phone on the PC. A seed the
  phone never edited stays on the phone until the PC has a copy of that name, so a seed deleted on
  the PC is not sent back. A deletion of the program running on the phone waits until it ends.

### Try on hardware: #560

- [ ] Interval walk with the screen locked: the steps change speed on time.
- [ ] A rest step waits for GO, from Live and from the notification.
- [ ] A program edited on the PC shows on the phone after a sync.
- [ ] A program made on the phone shows on the PC after a sync.
- [ ] Swipe the app away mid-program: on opening it again the program carries on at the same step.

## GROUND_TRUTH on the phone (#561)

System shows GROUND_TRUTH under HARDWARE_LINK: the PC's belt calibration, run from the phone at
the treadmill. neon-core's `calibration.rs` does it all, as on the PC; `pocket_calibration.rs`
turns a press into the calibration's call and its state into the phone's card, with Rust's
words and the buttons each moment offers (`CalibrationView`, `Deck::calibrate`), so the Compose
panel (`GroundTruthPanel.kt`) only draws it.

- **BELT_LOOP**, then **the guided walk.** The belt loop is kept per treadmill once one is linked.
  "What's the fastest you'll walk?" picks the top speed; RUN sets the belt to each speed in turn
  (the deck's slowest, the top, then the midpoint checks), and NEXT skips one. Only RUN moves the
  belt; END WALK, END RUN, UNDO and the taps leave it as it is.
- **Tapping.** A big TAP target takes a pass on the press, and volume down taps too while a run
  listens (`MainActivity.onKeyDown`), so a pass can be tapped without looking. Rust times the tap
  as it arrives (`Deck::calibrate`). The run ends by itself once the times agree and saves its
  point, with UNDO and TAP AGAIN.
- **GAIT_SYNC.** On a measured run, COUNT STEPS (a deck whose counter is live: just walk) or TAP
  STEPS (tap each footstep) measures the stride and saves it with the point.
- **Points, START FRESH, DECK_GAIT.** Each saved point has ADD RUN. START FRESH sets the points
  aside for a new walk; RESTORE and KEEP NEW settle them. Walks on the phone teach DECK_GAIT as
  on the PC (`calibration::learn_after_walk` after each walk).
- **Where it saves.** The phone's database, under the treadmill's keys (`beltLoop:<id>`,
  `calibrationPoints:<id>`, `calibrationPointsAside:<id>`, `strideTally:<id>`). DATA_HAVEN sends
  the treadmill's profile up at the next pass (`pocket_haven::treadmills_pass`), so the PC gets the
  points; DECK_GAIT's walks (`strideTally`) stay on the phone, as they stay on the PC.

- **Diagnostics.** With HARDWARE_LINK on, System shows DECK_PROFILE (what the linked treadmill
  taught about the speeds and incline levels it runs, with FORGET) and TRAFFIC_TAP, the
  desktop's traffic recorder (neon-core's `traffic.rs`, the same JSON Lines format): every packet
  the phone writes and every status frame it reads, into
  `Android/data/com.freshbreweddesign.neonstrider/files/traffic/`, which a computer reads over USB.
  It only listens. The phone keeps what DECK_PROFILE learns under the treadmill's key once the belt
  is still (`deckProfile:<id>`), so DATA_HAVEN carries it to the PC, and FORGET there clears the
  PC's copy too.

- **BELT_SERVICE.** History shows the PC's belt reminder once DATA_HAVEN has
  brought its service date (`beltServiceAtMs`) and intervals from the profile: what counts
  against what (`pocket_haven::belt_reminder`, neon-core's `maintenance.rs`, the PC's maths), over
  every walk on the phone, the PC's included, since the PC counts the phone's too. MARK SERVICED
  sets the date to now on the phone and sends it at the next pass as that field alone
  (`phone_belt_service_dirty` until sent), so the PC resets too. It sits under the totals, over the walks,
  while due, while MARK SERVICED waits for the sync or with a refusal to read; otherwise it goes
  under the walks, so the newest walk is right under the totals.

### Try on hardware: #561

- [ ] Enter the belt loop, START a walk to 5 km/h and tap the mark with the TAP target: the run
      measures and saves.
- [ ] Tap a run with volume down only.
- [ ] COUNT STEPS on a measured run: the stride saves about a minute in.
- [ ] SET a max heart rate on the phone: the PC's System -> Heart rate shows it within 5 minutes.
- [ ] History on the phone shows BELT_SERVICE with the same km as the PC's System -> Belt
      maintenance. MARK SERVICED on the phone: the PC's count starts over within 5 minutes.
- [ ] With DATA_HAVEN on, save a point on the phone: within 5 minutes it shows in the PC's
      GROUND_TRUTH, and one saved on the PC reaches the phone once its belt is still.
- [ ] END WALK mid-walk: the belt keeps its speed.
- [ ] RECORD on TRAFFIC_TAP, walk a minute, STOP: the file opens on a computer over USB and reads
      like a PC recording.

## Strava from the phone (#582)

STRAVA on the System tab sends the walks recorded on the phone to Strava with the phone's own
sign-in. It uploads only while its AUTO_SYNC switch is on
(`phone_strava_auto_sync`, the phone's own: the PC's `stravaAutoSync` stays the PC's).

- **One upload per walk.** The device that recorded a walk uploads it. The phone considers only
  its own walks (`source_device_id` empty); a walk DATA_HAVEN pulled from the PC is the PC's,
  and its Strava id comes with it. A phone walk uploaded from the phone gets its Strava id, the
  outbox sends the new totals, and the PC's next pull shows it uploaded. The PC leaves walks
  from another device out of its auto-sync, UPLINK TODAY and its upload button (History says
  the device that recorded the walk sends it). No Firestore rules change: the session document
  already carries `sourceDeviceId`, `stravaUploadState` and `stravaActivityId`.
- **One roll-up a day** (#593). With the daily roll-up on, a day with walks on both devices goes
  to Strava once, from the device that recorded the day's first walk (`strava_plan::
  select_rollup_days`, which counts every walk of the day, pulled and already uploaded ones
  too, so both devices agree). That device's roll-up takes the other device's walks of the day
  that aren't on Strava yet, and marks them uploaded, so the outbox sends their Strava id back.
  The other device skips the day. A walk the other device records after the owner's roll-up went
  up stays out of Strava; a walk that reaches the owner only after its roll-up (DATA_HAVEN was
  off on one side, say) can make a second activity. UPLINK TODAY still sends only the PC's own
  walks.
- **The PC's rules.** neon-core's `pocket_strava.rs` runs the desktop's plan: `strava_plan`'s
  walk selection (or the daily roll-up), the merge window, the TCX, the duplicate check, the
  shoe and the mute, with Strava's errors in `strava_status`'s sentences. The phone takes the
  PC's Strava settings from the synced profile at each DATA_HAVEN pass: the title, roll-up
  title and description templates, the shoe, the mute, the daily roll-up and its shift end, and
  the merge gap. With DATA_HAVEN off the phone uses the defaults.
- **When.** A walk goes once its merge window (10 min by default), and at least 15 minutes
  (`strava_plan::WATCH_GRACE_MINUTES`, so a watch's copy of the walk gets to Strava first and
  the duplicate check links to it), has passed after it ends, as on the PC: each minute while the app is on screen, and once through WorkManager after a walk
  ends with the app closed (a network connection required). UPLOAD NOW sends what waits at once
  and clears a back-off. A failure waits 15 minutes (Strava's rate window); one retrying can't
  fix (an API app Strava turned off) waits for UPLOAD NOW. Only walks that end after AUTO_SYNC
  was switched on go.
- **Sign-in.** Strava's token endpoint needs the API app's client secret (it has no PKCE), so as
  on the PC you enter your own Strava API app's client ID and secret (SAVE APP). CONNECT opens
  Strava's mobile sign-in (the Strava app when installed, else the browser) with the redirect
  `neonstrider://localhost/strava`, which only this app opens (`StravaCallbackActivity`).
  neon-core checks the redirect's `state` before it trades the code (`strava_oauth.rs`, shared
  with the PC).
- **Tokens.** The client secret and the token set are kept by `KeystoreSecrets` (AES-256-GCM
  under an Android Keystore key, `stravaClientSecret` and `stravaAuth`), never in the database,
  never synced and never logged. DISCONNECT forgets them and asks Strava to revoke the token.
- **History.** Each walk says "On Strava." or, for a phone walk the phone will send, "Waits for
  Strava."
- **Mock.** The mock flavor signs in at once as a sample athlete and sends one waiting walk.

### Owner step: the callback domain

Strava checks the redirect's host against the API app's **Authorization Callback Domain**
(strava.com/settings/api). `localhost` is always allowed, and the PC's sign-in already uses a
local address, so most API apps need nothing. If Strava answers the phone's CONNECT with a
redirect error, set the callback domain to `localhost`.

### Try on hardware: #582

- [ ] SAVE APP with your Strava API app, then CONNECT: Strava signs in and the phone reads "Connected as" your name.
- [ ] With AUTO_SYNC on, a phone walk shows on Strava once, about 10 minutes after DUMP, with the app closed.
- [ ] The PC shows the walk as uploaded after a sync and doesn't upload it again.
- [ ] A PC walk in the phone's History never goes to Strava from the phone.
- [ ] DISCONNECT, then open the app again: still disconnected.

### Try on hardware: #573

- [ ] At font size 2.0 every tab label reads whole, "Programs" over two lines.

## Look and feel (#563)

- **THEME.** System, THEME picks NEON (the default) or MATERIAL_YOU. neon-core keeps it in the
  phone's database (`phone_theme`, `pocket_theme.rs`, `phone_theme` and `set_phone_theme` in
  `ffi.rs`); the mock keeps it in memory. NEON is always dark. MATERIAL_YOU takes Android's
  wallpaper scheme (`dynamicLightColorScheme` and `dynamicDarkColorScheme`, Android 12 and later,
  a cyan-led Material scheme before that) and follows the system's light or dark.
- **Splash screen.** Android draws it before any app code runs, from the app's night mode as last
  set, so `applyNightMode` (`ThemeChrome.kt`) pins night for NEON and follows the phone for
  MATERIAL_YOU (Android 12 and later; older versions follow the phone). `launch_background` in
  `values`, `values-v31` and `values-night` colours the splash and the window behind Compose. The
  activities share `ThemeSystemBars` for the system bar icons. The splash follows a new THEME from
  the next launch.
- **Colour roles.** Cyan (on, selected, speed), magenta (incline, destructive) and yellow
  (programs, warnings) keep their meaning in both themes. In MATERIAL_YOU they are fixed hues at a
  fixed tone (about 35 in light, 80 in dark), never the wallpaper's. `ThemeContrastTest` checks
  every role and the scheme's text colours at 4.5:1 on each surface text sits on, in NEON and in
  MATERIAL_YOU light and dark over sample wallpaper schemes.
- **Material 3 Expressive.** `MaterialExpressiveTheme` with the expressive motion scheme, a
  rounder shape scale and Material's type scale in the phone's sans-serif. Orbitron stays for
  codenames, headings and big stats. NEON's plain text is the bundled Cascadia Mono (SIL OFL 1.1). Buttons square their corners while pressed; tabs fade.
- **Icon and splash.** An adaptive icon (two slashes, the `//` of NEON STRIDER //) with a
  monochrome layer for themed icons, and the Android 12 splash screen through
  `androidx.core:core-splashscreen`.
- **Navigation.** Edge to edge, with the bars, cut-outs and rail clear of the system insets.
  Predictive back (`enableOnBackInvokedCallback`): from another tab, back returns to Live.
- **Haptics.** Only the user's own taps on ENGAGE, STASIS, GO and END (and GROUND_TRUTH's, should
  the phone get it) are felt (`ui/PressHaptics.kt`).
- **Large screens.** At Material's medium width (600 dp: a tablet, an unfolded foldable, a phone
  on its side) a navigation rail replaces the bottom bar and Live shows its stats beside the
  controls.
- **Previews and screenshots.** `ui/ThemePreviews.kt` has the app in each theme, light and dark,
  on a phone, a tablet and a foldable. `./gradlew testMockDebugUnitTest -Pscreenshots` renders
  them to `app/build/screenshots` with Robolectric and Roborazzi (test-only); without
  `-Pscreenshots` those tests skip. The PNGs are never committed.

### Try on hardware: #563

- [ ] MATERIAL_YOU takes the wallpaper's colours and switches with the system's dark mode.
- [ ] The themed icon follows the launcher's colours (Android 13 and later).
- [ ] Back from Programs, History or System shows the predictive animation and lands on Live.
- [ ] ENGAGE, STASIS, GO and END tap the phone; other buttons don't.
- [ ] A tablet or unfolded foldable shows the rail and Live in two panes.

## Home screen widgets (#564)

Four Jetpack Glance widgets (`widget/Widgets.kt`), in THEME's colours (NEON's own, or Material
You's wallpaper colours through Glance's default). What each shows is a pure function in
`widget/WidgetWords.kt`, tested on the JVM.

- **DAILY_TOTAL** (small): today's km and walking time, with DAILY_QUOTA's bar when the PC set a
  target (`dailyQuotaKm`, taken from the profile), and with BIO_FEED on, whether Health Connect (so
  Cadence) has the walks: `BIO_FEED // 2 WAITING`, or `BIO_FEED // SENT` once today has a walk and
  none waits (`WidgetWords.feed`; the line shows from 120 dp tall). A tap opens History. From 250 dp
  wide it grows into TODAY: the program run last (LAST_RUN) beside it, with its length and tally and
  PICK, which opens Programs with it PICKED; nothing starts from the home screen.
- **LAST 7 DAYS** (medium): a bar a day, today last, and their total
  (`HavenTotals.days_m`), with DAILY_QUOTA's target as a line across the bars (the scale reaches it,
  so it always shows). A screen reader reads each bar as its day and km ("Monday, 2.41 km"). A tap
  opens History.
- **LIVE** (medium): during a walk TIME, DIST, VEL and TILT (VEL and TILT once it is wide enough)
  with the link notification's buttons: STASIS and DUMP, or a program's HOLD or GO, NEXT and END.
  A running program adds a bar of its steps done and `step 2 of 5 · program ends in 24:10`; a
  one-step program has neither, its line already says the time left.
  With no walk, the link, today's km and the program run last, with ENGAGE and that program's name;
  on a paused manual walk, RE-JACK. ENGAGE and RE-JACK open Live and the program's button opens
  Programs with it PICKED: the belt only starts from inside the app. A press goes to the deck's `dispatch`, and a refusal
  shows on the widget.
- **ROUTINE_LIBRARY** (program quick start): up to three programs, the one run last first
  (`Haven::program_picks`), each with its length and PROGRAM_TALLY where the widget is tall enough
  (`45 min · 12 WALKS · LAST 3 d AGO`: neon-core's `program_tally`, the PC's count over the phone's
  walks with the PC's merge threshold; the last run in whole days, which the midnight redraw keeps
  true). A tap opens Programs with that program outlined and PICKED; RUN there starts it. Nothing
  runs from the home screen.

None runs on a timer. DAILY_TOTAL, the week and the programs redraw when the app's totals, program
list or theme change, after a sync in the background and again after its BIO_FEED round
(`BioFeedWorker`), when the link service sees a walk saved, and a minute past local midnight or when
the clock or time zone changes (`widget/MidnightRedraw.kt`: one inexact alarm, set again by each
widget load, so the new day starts at 0); LIVE redraws when its words change on the link service's beat (about once a
second during a walk). The widgets read the app's deck only once the app made it
(`CoreRuntime.current`), so a widget never opens a Bluetooth link. Each is resizable and drawn at its
exact size (`SizeMode.Exact`: LIVE redraws each second, so it never draws sizes it isn't shown at);
DAILY_TOTAL goes down to one cell, where it shows only the km (with its unit from 100 dp wide and
DAILY_QUOTA's bar from 64 dp tall). On Android 15 and later the picker shows each widget drawn from the
phone's own numbers (`providePreview`, set by `widget/WidgetPreviews.kt` at most every 6 hours, as
Android limits how often an app may set them); earlier versions keep the preview layouts
(`res/layout/widget_preview_*.xml`).

### Try on hardware: #564

- [ ] Add the four widgets.
- [ ] Walk 5 minutes: LIVE updates and STASIS works; DUMP ends the walk.
- [ ] Run a program with several steps: LIVE shows its step bar and `step 1 of N`; with no walk, LIVE shows today's km and the last program, whose button opens Programs with it PICKED.
- [ ] After the walk, DAILY_TOTAL and LAST 7 DAYS show the new km.
- [ ] Tap a program on ROUTINE_LIBRARY: Programs opens with it PICKED.
- [ ] With DAILY_QUOTA set on the PC, LAST 7 DAYS draws its line across the bars; TalkBack reads each bar's day and km.
- [ ] Widen DAILY_TOTAL to 4×2: TODAY shows the last program beside the km, and PICK opens Programs with it PICKED.
- [ ] Shrink DAILY_TOTAL to 1×1 and 2×1: the km alone; DAILY_QUOTA's bar where it fits.
- [ ] Android 15+: the widget picker's previews show your own km, week and programs.
- [ ] Make ROUTINE_LIBRARY tall: each program shows its length and how often it ran, matching the PC's Programs page.
- [ ] Switch THEME to MATERIAL_YOU: the widgets take the wallpaper's colours.
- [ ] With BIO_FEED on, after a walk DAILY_TOTAL reads `BIO_FEED // 1 WAITING`, then `BIO_FEED // SENT` once the walk reaches Health Connect.
- [ ] After midnight, with no walk yet, DAILY_TOTAL reads 0 and LAST 7 DAYS has moved on a day (within a few minutes).

## Tile, shortcuts and the Live Update (#565)

The system's own surfaces. Their words are pure functions (`ui/TileWords.kt`, `ui/NotificationWords.kt`,
`AppShortcuts.entries`), tested on the JVM. None of them starts the belt.

- **Quick Settings tile** (`widget/DeckTileService.kt`): the link's codename (LINKED, NO_CARRIER) with
  the treadmill's name, or during a walk its km. While the belt moves a tap pauses it (STASIS, or HOLD
  on a program), which works on the lock screen; otherwise a tap opens Live, after an unlock. It reads
  the deck the app made, as the widgets do, so it never opens a link.
- **App shortcuts** (`widget/AppShortcuts.kt`, a long press on the launcher icon): LIVE, the program
  run last (Programs with it PICKED; RUN starts it) and HISTORY. They follow the program list as the
  widgets do.
- **Live Update** (Android 16): the link notification asks to be promoted
  (`POST_PROMOTED_NOTIFICATIONS`, `setRequestPromotedOngoing`). Its status bar chip reads the walk's
  km, STASIS on a paused belt or GO while a program waits; its bar is the running program's steps,
  one segment each, or, on a one-step program or a manual walk, today's km against DAILY_QUOTA
  (today's total is read as the walk begins).
  Earlier versions keep the plain ongoing notification. The user can turn Live Updates off in the
  app's notification settings.
- **Lock screen**: the notification shows in full there. STASIS, HOLD, DUMP and END work without an
  unlock; GO and NEXT, which may start the belt, ask for one (`setAuthenticationRequired`). A widget's
  GO or NEXT pressed while the phone is locked is refused with a note to unlock first.

### Try on hardware: #565

- [ ] Add the tile: it reads LINKED and the treadmill's name; during a walk, the km.
- [ ] Lock the phone mid-walk: the tile and the notification's STASIS pause the belt without an unlock.
- [ ] On the lock screen, GO on a waiting program asks for an unlock first.
- [ ] Long-press the launcher icon: LIVE, the last program and HISTORY open the right page.
- [ ] Android 16: run a program; the Live Update shows its steps and the chip shows the km.

## Release APK

Every GitHub release after v2.24.0 carries `neon-strider-<version>.apk`: the real flavor's
release build, signed with the same upload key each time, at the release's own version. No Play
Store listing, no fee.

### Install and update with Obtainium

[Obtainium](https://github.com/ImranR98/Obtainium) is an open-source app that installs apps from
their GitHub releases and checks them for updates.

1. Install Obtainium from its GitHub releases (or F-Droid).
2. In Obtainium, Add App, and paste `https://github.com/Fresh-Brewed-Design/neon-strider`.
3. Install. Android asks once to allow installs from Obtainium.
4. Obtainium checks the releases in the background and offers each new version. An update keeps
   the app's data, because every release is signed with the same key.

### UPDATES on System

The app checks GitHub's newest release once each time it starts, and on CHECK in System ->
UPDATES (neon-core's `pocket_update.rs` through `check_phone_update`; the version rule is
`release.rs`, the desktop updater's). When the release is newer than the installed APK, it shows
UPDATE READY with DOWNLOAD (the release's `neon-strider-<version>.apk` in the browser) and NOTES
(the release page). Opening the downloaded APK installs it over this one. The app never installs
anything by itself. A debug build's suffix (`-mock`) compares as its release. The mock flavor
answers from memory with a sample release.

To install one APK by hand, download it from the release's assets and open it on the phone, or
`adb install -r neon-strider-<version>.apk`. A debug build (signed with a debug key) and a release
build can't update each other: uninstall one before installing the other. The mock flavor's
application id differs, so it installs beside either.

### Android developer verification

Google is rolling out developer verification for apps installed outside the Play Store (as of
December 2026; see Google's
[Understanding Android developer verification](https://support.google.com/android-developer-console/answer/16561738)).
It started on 30 September 2026 in a few countries (Indonesia, Singapore and Thailand among them)
and reaches every certified Android device in 2027.

- **`adb install` is exempt.** Installing over USB debugging on your own phone always works.
- **The owner's phone:** a free limited-distribution developer account (no fee, no government ID,
  up to 50 devices) registers the package name and the upload key. The owner registers it, and
  the phone, before enforcement reaches their country, so Obtainium installs keep working.
- **Anyone else** installs over `adb`, through Android's one-time flow for unverified apps, or
  builds their own APK (below).

### How it's built

`release.yml`'s `android` job runs on Ubuntu after the Windows job creates the release, beside the
Mac job. It builds neon-core for arm64-v8a and x86_64 (`scripts/build-android-core.sh`), then
`scripts/build-android-release.sh`, which runs `assembleRealRelease` with `-PneonVersion` (the tag
without its `v`), checks the APK (signed, and not with a debug key; its `versionName` and package;
`libneon_core.so` for both ABIs) and names it. `gh release upload` adds it to the release. A failed
Android build leaves the Windows and Mac release as it is; re-run the failed job to add the APK.

- **Version.** `versionName` is the release's version, the same tag the desktop uses
  (`release-version.mjs` is untouched). `versionCode` is major × 1,000,000 + minor × 1,000 + patch
  (v2.25.0 is 2025000), so every release is newer than the one before. Local builds without
  `-PneonVersion` stay 0.1.0 (1).
- **Signing.** `android/app/build.gradle.kts` signs release builds when `NEON_STRIDER_KEYSTORE`
  names a keystore, with `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD` (and
  `ANDROID_KEYSTORE_PASSWORD` only when the store's password differs; a PKCS12 keystore has one
  password for both). Like the build values it reads them from a Gradle property,
  `android/local.properties` or the environment. Without a keystore a release build comes out
  unsigned (`app-real-release-unsigned.apk`).
- **Secrets.** The job reads the keystore (`ANDROID_KEYSTORE_BASE64`, the `.jks` in base64),
  `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD` in the `release` environment, which only `main`
  and `v*` tags may use, writes the keystore to the runner's temp folder and deletes it after the
  build. The four DATA_HAVEN build values come from the repository's Actions variables
  (`NEON_STRIDER_FIREBASE_PROJECT_ID`, `NEON_STRIDER_FIREBASE_API_KEY`,
  `NEON_STRIDER_FIRESTORE_DATABASE_ID`, `NEON_STRIDER_GOOGLE_WEB_CLIENT_ID`). No keystore, password
  or Firebase config is ever committed.
- **The key's SHA-1.** The job's log prints the signing certificate's SHA-1 and SHA-256. The SHA-1
  must be listed on the built-in project's Android OAuth client (see "Setup for the built-in
  project"), or Google sign-in refuses the release APK.
- **Keep a backup of the keystore.** Android only installs an update signed with the same key.
  Losing it means a new key, a new SHA-1 on the OAuth client, and uninstalling the app (and its
  data on the phone) before the first APK signed with the new one installs.
- **Dry run.** `android-core.yml` runs the same script with a key it makes and throws away, on
  every Android change, and keeps that APK for 7 days as `neon-strider-android-release-dry-run`.
  It proves R8, the release signing and the checks without the upload key; it can't update an
  installed release.

### Building your own

Someone building their own APK uses their own keystore and package name:

1. Change `applicationId` (and `namespace` only if you also move the code) in
   `android/app/build.gradle.kts` to a package of your own.
2. Make a keystore: `keytool -genkeypair -keystore upload.jks -storetype PKCS12 -alias upload
   -keyalg RSA -keysize 2048 -validity 10000`. Back it up.
3. Build the library (`bash scripts/build-android-core.sh`), then with `NEON_STRIDER_KEYSTORE`,
   `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD` in the environment:
   `NEON_STRIDER_APPLICATION_ID=<your package> bash scripts/build-android-release.sh 1.0.0
   src-tauri/target/android/jniLibs out`.
4. Use your own Firebase project for DATA_HAVEN ([#568](https://github.com/Fresh-Brewed-Design/neon-strider/issues/568)):
   SCAN QR from the PC's SHOW QR, then email and password. Google sign-in to the built-in project
   is the owner's only.

## Building

Needs JDK 17 or later and the Android SDK (`sdk.dir` in `android/local.properties`, or
`ANDROID_HOME`). The Gradle wrapper fetches Gradle itself; AGP installs the SDK platform it
compiles against when its licence is accepted.

```
cd android
./gradlew assembleMockDebug            # no native library needed
./gradlew testMockDebugUnitTest testRealDebugUnitTest
```

The real flavor's Kotlin compiles without the native library, but the app stops at launch without
it. Build the library first (Linux or macOS, with the NDK and cargo-ndk; see the script's
header), then the APK:

```
bash scripts/build-android-core.sh       # writes src-tauri/target/android/jniLibs/<abi>/libneon_core.so
cd android
./gradlew assembleRealDebug
```

Pass `-PneonCoreJniLibs=<dir>` to take the libraries from another folder (CI does). `.so` files
are never committed.

## Regenerating the Kotlin bindings

`android/app/src/real/kotlin/com/freshbreweddesign/neonstrider/core/neon_core.kt` is generated
and committed. After changing `neon-core/src/ffi.rs`, write it again as `android/README.md`
shows: build neon-core as a cdylib for this machine with the `uniffi` feature, then run its own
`uniffi-bindgen` (same UniFFI version) with `--library` on that file. CI builds the Android
libraries, generates the bindings afresh and fails when they differ from the committed file.

## CI

`.github/workflows/android-core.yml` runs on Ubuntu when `android/`, neon-core, the workspace
manifests, the script or the workflow change: the core's tests and clippy with the `uniffi`
feature, the arm64-v8a and x86_64 libraries, the bindings check, then
`assembleRealDebug assembleMockDebug` and both flavors' unit tests, then the release APK's dry run
(see "Release APK"). The two debug APKs are kept for 7 days as the `neon-strider-android-debug`
artifact.

## Sideloading a debug APK

1. Open the workflow run on GitHub and download `neon-strider-android-debug`, or build one
   yourself. It holds `app-real-debug.apk` and `app-mock-debug.apk`.
2. With USB debugging on: `adb install -r app/build/outputs/apk/mock/debug/app-mock-debug.apk`.
   Without a computer, copy the APK to the phone, open it, and allow installs from that source when
   Android asks.
3. Debug builds are signed with a debug key, so an APK from another machine replaces an installed
   one only after uninstalling it first.

Android 9 (API 28) or later, which Health Connect needs. Google sign-in and SCAN QR need Google
Play services.

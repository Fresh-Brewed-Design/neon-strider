# Cloud (DATA_HAVEN)

DATA_HAVEN is the cloud account behind sync between the desktop app and the Android app (#148).
It runs on Firebase: Authentication and Firestore, on the free Spark plan. This page covers the
first step (#550): the Firestore rules, the data model, the build-time settings and what the
owner of the official project sets up; the second (#551): signing in with Google on the
desktop; the third (#552): backing up every walk; and the sync between devices: walks from
other devices in History (#554), programs, treadmill profiles and personal settings (#553),
and a Firebase project of the user's own (#568; the setup guide is docs/cloud-setup.md).

The rules for every DATA_HAVEN step:

- **Offline first.** The desktop app and belt control never wait on the cloud.
- **Labs.** Each new step started behind a Labs switch, off by default; DATA_HAVEN has since
  left Labs on the PC and the phone.
- **Free plan.** Nothing costs beyond Firebase's free plan.
- **Tokens** live only in the OS credential store: never in the WebView, never logged.
- **Rust owns cloud I/O and state.** The desktop's Content Security Policy stays closed.
- **Public repo.** No Firebase config, keystore or token is committed (see `.gitignore`).

## Files

- `cloud/firebase.json`: points the Firebase CLI at the rules and indexes, and sets up the
  Firestore emulator for the tests.
- `cloud/firestore.rules`: who may read and write what, and the shape of every document.
- `cloud/firestore.indexes.json`: no composite indexes yet; every query the sync needs is on
  one field, which Firestore indexes by itself.
- `cloud/test/rules.test.ts`: the rules tests (below).

## Data model

Everything a user has lives under their own `users/{uid}`, where `uid` is their Firebase Auth
user ID. Only that signed-in user can read or write it; nothing outside `users/` can be read or
written at all, and no one can list the users. Every document has an `updatedAtMs` (Unix epoch
milliseconds) so two devices can tell which copy is newer. Programs and sessions also carry
`deleted`, so a deletion reaches the other devices as an update before the document goes.

Each document must have its required fields, may have only the listed fields, and every value
has a type and a size or range. Where the app already limits a value (`src-tauri/src/limits.rs`,
`programs.rs`, `strava_template.rs`) the rules use the same limit, and the tests read
`SETTING_LIMITS` to check the edges, so a limit change in the app shows up as a failing rules
test. Every limit's reason is written beside it in `cloud/firestore.rules`.

### `users/{uid}`: profile and synced settings

| Field | Type | App setting |
| --- | --- | --- |
| `uid` | string, the document's own uid | |
| `displayName`, `email` | string, optional | from the sign-in |
| `dailyQuotaKm` | number, 0.5 to 60, absent when off | DAILY_QUOTA |
| `easyStart`, `easyStop` | bool | Easy start, Easy stop |
| `footfallStop` | bool | DEADMAN_SWITCH |
| `sessionMergeGapS` | int, 60 to 3600 | walks merged for Strava when this close |
| `stravaAutoSync`, `stravaDailyRollup` | bool | Strava auto-sync, daily roll-up |
| `stravaShiftEnd` | `HH:MM` | the roll-up's end of the work day |
| `stravaGearId` | string | the Strava shoe |
| `stravaMuteMode` | `none`, `short`, `all` | which uploads stay off the Strava feed |
| `stravaMuteUnderMinutes` | int, 1 to 240 | what counts as short |
| `stravaTitleTemplate`, `stravaRollupTitleTemplate` | string, up to 300 | Strava title templates |
| `stravaDescriptionTemplate` | string, up to 2000 | Strava description template |
| `maxHeartRate` | int, 120 to 230 | HEART_LINK's maximum heart rate |
| `beltReminderKm`, `beltReminderDays`, `beltReminderHours` | 50 to 5000 km, 0 to 730 days, 5 to 1000 hours | the belt reminder's intervals |
| `beltReminderBasis` | `distance`, `hours` | what the belt reminder counts |
| `beltServiceAtMs` | int, epoch ms from 2020 | the belt reminder's last service, shared by every device (#561) |
| `bodyMassKg` | number, 30 to 250 | METABOLIC_BURN's body mass (#578) |
| `updatedAtMs` | int | |

These are the personal settings: the same on every device the user walks from. The desktop
writes no `footfallStop`: DEADMAN_SWITCH stays a choice made at each treadmill. The lists below
say which key goes where.

### `users/{uid}/programs/{id}`

A saved program: `name` (up to 40 characters), `steps` (1 to 20 step maps, as the app stores
them), optional `note`, `repeatEveryMinutes` and `localId` (the desktop's program id), plus
`ownerUid`, `updatedAtMs` and `deleted`.

### `users/{uid}/treadmills/{id}`

One treadmill, keyed by its Bluetooth device id (`treadmillKey`, fixed once written) with a
`label`. It carries what the app keeps per treadmill:

- the belt loop (`beltLoopCm`) and GROUND_TRUTH's calibration points (`calibrationPoints`, up
  to 32), and the set START FRESH put aside (`calibrationPointsAside`, up to 32);
- DECK_PROFILE as the app stores it (`deckProfile`: `bytes` and `levels`, at most 256 each);
- the limits set in System -> Treadmill (#578): `minSpeedKmh`, `maxSpeedKmh`,
  `maxInclineLevel`, `inclinePctPerLevel` and `inclineOffsetPct`;
- STRIDE_FIT (`strideFitKmh`);
- the belt reminder's odometer (`odometerKm`, `odometerHours`, `maintenanceLastServiceMs`).

### `users/{uid}/sessions/{id}`

One walk's totals: start and end, duration (under a day), distance, steps, calories, average
speed and incline, climb, heart rate, cadence, the program it ran, the device that recorded it
(`sourceDeviceId`) and its Strava state (`stravaUploadState`: `none`, `queued`, `uploaded`,
`failed` or `skipped`, and `stravaActivityId`). The owner, start time and recording device are
fixed once written, so another device can't upload the same walk to Strava twice. The device
that recorded a walk is the one that uploads it (#582): the PC and the phone each send only
their own walks, and the other takes the Strava id from this document at its next pull.

### `users/{uid}/devices/{deviceId}`

One device the user syncs from, keyed by its random install id (the sessions'
`sourceDeviceId`): `name` (1 to 40 characters, the device name set in DATA_HAVEN), `ownerUid`
and `updatedAtMs`. Another device's History names where a walk was recorded from it.

### `users/{uid}/sessions/{id}/sampleChunks/{n}`

The walk's one-a-second samples, 600 seconds to a chunk: `timestamps`, `speeds`, `inclines`
and `distances` (one value per sample, the same length), and optional `heartRates` and
`cadences`. The document id is the chunk's index, 0 to 143 (a day's walk), and a chunk can only
be written once its session exists. 600 samples a chunk keeps an hour's walk to 6 writes, well
inside the free plan's 20,000 writes a day.

## Changes from the prototype

The rules and model started from an AI Studio prototype. What changed:

- **No `email_verified` requirement.** Owning the uid is the check that matters, and email and
  password accounts on someone's own project (#568) aren't verified.
- **Limits match the app.** The prototype's limits were guesses; some would have refused what
  the app saves (300-character title templates against its 200, 2000-character descriptions
  against its 500). Each limit now matches the app's or has its own reason beside it.
- **No connection-test document.** The prototype read `test/connection`; nothing outside
  `users/` is readable now.
- **Chunk ids are their index**, so the same chunk can't be stored twice.
- **Lists need only ownership of the path.** Every document under `users/{uid}` can only be
  written by that user, so a list query needs no extra `ownerUid` filter.
- **The owner can delete their own profile**, so deleting your cloud data can remove all of it.
- **`inclineOffsetPct` added** to treadmills: DECK_PROFILE's incline at level 0.

## Rules tests

`cloud/test/rules.test.ts` runs the rules in the Firestore emulator with
`@firebase/rules-unit-testing`. It checks the owner's own reads and writes and the prototype's
twelve attack cases: reading and listing another user's data, writes that aren't the owner's,
extra fields, another user's id in a document, changing the owner or fixed fields, a chunk with
no session, bad document ids, oversized arrays and strings, bad enum values and ranges, and
anything outside `users/`.

```
npm install -g firebase-tools   # once; or put npx firebase-tools in front of each command
npm run test:rules              # needs Java 21
```

The tests use a `demo-` project ID, so they need no Firebase project or sign-in. The main
`npx vitest run` leaves them out. The **Cloud rules** workflow
(`.github/workflows/cloud-rules.yml`) runs them on Ubuntu when `cloud/` changes.

## Build-time settings

Official builds carry Fresh Brewed Design's Firebase project; anyone else can use their own
project (#568). The app reads the official project from build-time variables, listed by name in
`.env.example`:

- `NEON_STRIDER_FIREBASE_PROJECT_ID`
- `NEON_STRIDER_FIREBASE_API_KEY`
- `NEON_STRIDER_FIRESTORE_DATABASE_ID` (empty for `(default)`)
- `NEON_STRIDER_GOOGLE_CLIENT_ID` and `NEON_STRIDER_GOOGLE_CLIENT_SECRET` (the "Desktop app"
  OAuth client)

Rust does the cloud I/O, so the names have the `NEON_STRIDER_` prefix and the WebView gets none
of them. Release builds set them from GitHub Actions *variables*, not secrets: every one ends up
inside the installer anyway. Access is protected by the rules, the API key's restrictions and the
OAuth consent screen. Without them the app builds and runs, and DATA_HAVEN offers only "use your
own project". For a local build, copy `.env.example` to `.env.local` (ignored by git) and fill
it in.

Never commit `firebase-applet-config.json`, `android/app/google-services.json`, a keystore or
`android/keystore.properties`; `.gitignore` covers them.

## Sign-in on the desktop (#551)

System's LINKS tab has a DATA_HAVEN section. (It started behind a Labs switch, `labs_data_haven`;
the first start of a build without it deletes the key, and a switch saved off also drops the kept
sign-in, so nobody who had it off is signed in by the change.)
**SIGN IN WITH GOOGLE** signs in to the built-in project. All of it runs in Rust:

1. `data_haven.rs` opens a one-time listener on `127.0.0.1` (a port the OS picks; Google accepts
   any loopback port for a Desktop app client) and opens Google's sign-in page in the browser
   with a PKCE S256 challenge and a random `state` (`cloud/pkce.rs`, `cloud/google.rs`).
2. Google redirects to the listener. Only a redirect with the same `state` is taken; anything
   else gets a short page and the wait goes on, for up to 5 minutes or until CANCEL.
3. The code and the PKCE verifier go to Google's token endpoint for a Google ID token. The app
   asks for no offline access, so there is no Google refresh token to keep.
4. Firebase Auth REST `accounts:signInWithIdp` swaps the Google ID token for a Firebase ID token
   and refresh token (`cloud/firebase.rs`).
5. Only the Firebase refresh token is kept, with the account's uid, email and project ID, in
   Windows Credential Manager or the Keychain (`secrets.rs`, entry `dataHavenLogin`). The
   Firebase ID token stays in memory and is refreshed through `securetoken.googleapis.com`
   5 minutes before it expires. A refresh token Firebase no longer takes signs DATA_HAVEN out;
   a failed request keeps the sign-in.

SIGN OUT deletes the stored sign-in. Tokens, codes and the email are never logged, never in an
error sentence and never sent to a window; the WebView runs no Firebase SDK and the Content
Security Policy is unchanged.

The parts the phone shares live in neon-core's `cloud/` (#567): the project config sources, the
Firebase Auth REST calls (`signInWithIdp`, `signInWithPassword`, the token refresh), the stored
sign-in's shape (`Login`), the Firestore documents and REST calls, and the walks pull (`pull.rs`).
The desktop crate's `cloud/` re-exports them under their old paths and keeps its own parts: the
built-in project from its build-time variables, PKCE and Google's installed-app OAuth, TEST and the
settings sync. The programs' documents and the items plan (`cloud/items.rs`, `cloud/programs.rs`)
are neon-core's, since the phone syncs programs too (#560). The browser, the listener and the credential store are desktop code;
the phone's side is in docs/android.md. A project the user brings (#568) is a
second `cloud::config::ConfigSource`: the stored sign-in records its project ID and is only used
with the same project.

The device name is a local setting for now (`data_haven_device_name`, the computer's name until
changed). Writing it to Firestore as `users/{uid}/devices/{deviceId}` needs a `devices` match in
`cloud/firestore.rules` and its tests first, then a device ID made once per install; that is
left for the sync step.

A local build reads the values from the environment, or from `.env.local` in the repo root
(`src-tauri/build.rs` passes them to the compiler; a variable in the environment wins). The
release workflow passes the Actions variables to both builds.

## Walk backup (#552)

While the account is signed in, every walk saved at its end
uploads to `users/{uid}/sessions/{cloud_id}` with its samples in `sampleChunks/{n}`. What leaves
the PC: the walk's totals (start, end, duration, distance, steps, calories, average speed and
incline, climb, heart rate, cadence, the programs it ran, its Strava activity id and state), its
one-a-second speed, incline, distance, heart rate and cadence, and this install's random device
id. Nothing else: no Strava tokens, no email, no keys pressed (the settings that sync go up
on their own, #553). Walks on the dev
builds' simulated treadmill never upload (they never reach the database).

**Walk IDs.** Migration 25 (neon-core's `persistence`, shared with Android) adds `sessions.cloud_id`, a UUID: every older walk got one in the
migration and a trigger gives each new row one as it is written. `cloud_synced_ms` (when the walk
last reached the cloud; History's marker) and `cloud_chunks` (how many chunks the cloud holds)
sit beside it. `sourceDeviceId` is a UUID made once per install (setting `data_haven_device_id`).

**The documents.** `cloud/firestore.rs` builds them, ported from the prototype's `cloudSync.ts`
(`buildSessionPayload`, `buildSampleChunks`) and held to `cloud/firestore.rules`: values outside
a rule's range are held to it, and a heart rate or cadence beyond any human one is left out. A
chunk lists one value per sample; a second without a heart rate or cadence reading is 0 there.
The tests check every built document's keys and value types against the rules file itself.

**REST.** Each upload is `POST .../databases/{database}/documents:commit` with the Firebase ID
token as a bearer token; the database is the build's `NEON_STRIDER_FIRESTORE_DATABASE_ID`, or
`(default)`. Each write replaces the whole document. The session goes in a commit of its own,
since a chunk's rule calls `exists()` on its session and sees the database as it was before
the commit; the chunks follow, 10 to a commit (Firestore allows 20 `exists()` calls in one
batched request). A walk that got shorter (cut after a walk-away) deletes the chunks it no
longer has in its last commit. An hour's walk is 7 writes in 2 requests.

**Outbox.** `cloud_outbox` (neon-core's `cloud/outbox.rs`) keeps one row per walk waiting, so nothing
is lost to a closed app or a dropped network. A row sends the walk's totals only (its Strava
state changed), the whole walk, or a tombstone; a change while it waits folds into the same row.
New walks, edits and deletes go first, then BACK UP HISTORY's walks, oldest queued first. The
desktop halves of the shared core queue them: the walk's save in `engine_host.rs`, and in
`persistence_host.rs` a delete (its tombstone in the same transaction as the delete) and a Strava
upload's mark. The worker (`data_haven/backup.rs`) runs on its own task: a save only adds a row, so the belt, the
save and Strava never wait on the cloud. A failed row waits 30 s, then twice as long after each
further failure, up to an hour. A failure every row would hit (no network, an expired sign-in,
the day's quota used up, Firestore down) holds the whole outbox until that time; a refusal of
one walk's documents only holds that walk.

**Edits and deletes.** A Strava upload of a walk the cloud has sends its new totals. Deleting a
walk the cloud has (or is about to get) leaves a tombstone row: the session document is written
again with `deleted: true` and only the required fields, and its chunks are deleted, so another
device sees the deletion. A walk never backed up just goes. Signing in to another account starts
the marks over.

**BACK UP HISTORY** queues every saved walk the cloud doesn't have, newest first, and sends them
at a pace: after an older walk of `n` writes the next waits `n` x 17.28 s. That is 5,000 writes a
day, a quarter of the free plan's 20,000, leaving the rest for new walks, the Android app and
later sync steps. A year of three half-hour walks a day is about 4,400 writes, under a day.

## Programs, treadmills and settings (#553)

Each pass of the sync worker also brings programs, treadmill profiles and the personal settings
level, both ways (`cloud/items.rs` decides, `data_haven/items.rs` reads and writes). The phone
syncs programs the same way (#560, `pocket_haven::programs_pass`), with one difference: a seed
the phone never edited is not sent up as a new program, so a seed deleted on the PC stays
deleted.

- **Programs** go to `users/{uid}/programs/{cloud id}`, a random id per program, since the
  desktop's program ids differ from device to device. A deleted program leaves a tombstone
  (`deleted: true`, with the name `DELETED` and one empty step, as the rules still want them). A
  tombstone for the program running here waits until it ends.
- **Treadmills** go to `users/{uid}/treadmills/{id}`, keyed by the treadmill's id: its belt
  loop, calibration points and the set put aside, DECK_PROFILE, STRIDE_FIT and the limits set
  in System -> Treadmill (#578). Another device's copy of the treadmill in use waits while the
  belt runs, a walk is open or GROUND_TRUTH measures, so a sync never moves a running belt or
  changes its limits under it; once it is taken the engine keeps the deck's
  byte (`CurveHold`) until the next speed change. DECK_PROFILE is saved first, so the cloud gets
  what the deck taught on this connection. The phone syncs them the same way (#561,
  `pocket_haven::treadmills_pass`, the same documents and plan), so GROUND_TRUTH's points from
  either reach the other.
- **Personal settings** go to `users/{uid}`, one field each. Another device's copy writes the
  settings table and reloads each feature as its own setter would (Strava's auto-sync switched
  on that way only uploads walks that end from then on).

**Last writer wins, per item.** A change made here is dated when the sync first sees it, a few
seconds after the change (a synced setting wakes the sync). When the same item changed on two
devices since the last sync, the later change stays and the other is dropped, and the DATA_HAVEN
section says so in one line. On first contact the cloud's copy wins, so a new device takes the
programs, settings and calibration the others already share; a program already here with the
same name becomes that program. `cloud_items` (migration 26) keeps what each item held at its
last sync.

### Settings that sync

Personal settings, in `users/{uid}`: `daily_quota_km` (`dailyQuotaKm`), `max_heart_rate`
(`maxHeartRate`), `maintenance_interval_km` (`beltReminderKm`), `maintenance_interval_days`
(`beltReminderDays`), `maintenance_basis` (`beltReminderBasis`), `maintenance_interval_hours`
(`beltReminderHours`), `maintenance_last_service_ms` (`beltServiceAtMs`), `easy_start` (`easyStart`), `easy_stop` (`easyStop`),
`session_merge_threshold_minutes` (`sessionMergeGapS`), `stravaAutoSync` (`stravaAutoSync`),
`strava_daily_rollup_enabled` (`stravaDailyRollup`), `shift_end_time` (`stravaShiftEnd`),
`strava_gear_id` (`stravaGearId`), `strava_mute_mode` (`stravaMuteMode`),
`strava_mute_under_minutes` (`stravaMuteUnderMinutes`), `strava_title_template`
(`stravaTitleTemplate`), `strava_rollup_title_template` (`stravaRollupTitleTemplate`),
`strava_description_template` (`stravaDescriptionTemplate`), `bodyMassKg` (`bodyMassKg`).

Per treadmill, in `users/{uid}/treadmills/{id}`: `beltLoop:<id>` (`beltLoopCm`),
`calibrationPoints:<id>` (`calibrationPoints`), `calibrationPointsAside:<id>`
(`calibrationPointsAside`), `deckProfile:<id>` (`deckProfile`), `strideFit:<id>`
(`strideFitKmh`), and the limits set in System -> Treadmill (#578): `minSpeed:<id>`
(`minSpeedKmh`), `maxSpeed:<id>` (`maxSpeedKmh`), `maxIncline:<id>` (`maxInclineLevel`),
`tiltMultiplier:<id>` (`inclinePctPerLevel`), `inclineOffset:<id>` (`inclineOffsetPct`).

The limits were app-wide keys (`maxSpeed` and the rest) until #578. Migration 27 gave them to
the saved treadmill, and `save_config` deletes the app-wide keys once a treadmill is known; with
none known they stay app-wide until the first treadmill connects and adopts them. A treadmill
with no limits of its own starts from the defaults. A treadmill document from a build before
#578 has no limits, so taking it keeps the ones set here. A stored limit or body mass outside
the rules' range stays on this device instead of refusing the whole document.

Programs sync one by one as documents, not as the `programs` key.

### Settings that stay on each device

Never synced. The Strava sign-in and this device's Strava state: `stravaClientId`,
`stravaClientSecret`, `stravaAuth`, `strava_auto_sync_since`, `strava_gear_cache`,
`strava_saved_ids`. Windows, the HUD and shortcuts: `dashboard_position`, `hud_anchor`,
`hud_idle_mode`, `hud_minified`, `hud_minify_hotkey`, `hud_monitor`, `hud_position`, `is_pinned`,
`pinned_elements`, `shortcuts`. Updates: `update_auto_day`, `update_auto_install`,
`update_dismissed`, `update_hud_seen`, `update_whats_new` (launch at login is the OS's own
setting). Neural flow, LIGHTS_OUT and the desk features: `neuralFloorPct`, `neuralSensitivity`,
`focusStabilityEnabled`, `lights_out_enabled`, `calls_enabled`, `calls_quiet_kmh`,
`desk_timers`, `eye_break_enabled`, `eye_break_fit_rests`, `eye_break_minutes`,
`eye_break_pause_belt`, `eye_break_seconds`, `eye_break_sound`, `presenting_hold_cards`,
`program_tones`, `seated_enabled`, `seated_minutes`, `seated_program_ids`,
`walkaway_idle_enabled`, `walkaway_idle_minutes`, `walkaway_lock_enabled`,
`walkaway_steps_input`, `labs_walkaway_steps`, `weekly_summary_ack`, `wheel_steps_enabled`, `speed_drift_enabled`,
`speed_drift_every_minutes`, `speed_drift_high_kmh`, `speed_drift_low_kmh`. The saved
treadmill, DEADMAN_SWITCH and the heart rate sensor:
`lastDeviceId`, `lastDeviceName`, `footfall_stop`,
`heart_rate_sensor_id`, `heart_rate_sensor_name`. The old
app-wide keys the first treadmill adopts: `calibrationPoints`, `deckProfile`. Labs switches:
`ghost_pod_enabled`, `ghost_pod_power`, `labs_calibration_targets`, `labs_typing_speed`.
Switches that left Labs, deleted at start-up: `labs_data_haven`, `labs_deck_sweep`,
`labs_phone_heart`, `labs_phone_link`, `labs_phone_strava`, `zone_incline_trim`. This device's program list and
runs: `programs`, `program_next_id`, `program_last_run_id`, `program_active_run`. DATA_HAVEN's
own bookkeeping: `dataHavenLogin`, `data_haven_backup_uid`, `data_haven_device_id`,
`data_haven_device_name`, `data_haven_device_pushed`, `data_haven_history_total`,
`data_haven_items_uid`, `data_haven_project`, `data_haven_pull_devices`,
`data_haven_pull_programs`, `data_haven_pull_treadmills`, `data_haven_pull_walks`. The phone's
BIO_FEED: `bio_feed_enabled`, `bio_feed_last`, `bio_feed_queue`. The phone's THEME: `phone_theme`. A maximum heart rate set on the phone waiting to go up: `phone_max_heart_rate_dirty`. MARK SERVICED pressed on the phone waiting to go up: `phone_belt_service_dirty`. The
phone's walk being recorded and its screen-awake setting: `pocket_open_walk`, `phone_keep_awake`. The
phone's own Strava auto-sync (#582), apart from the PC's `stravaAutoSync`: `phone_strava_auto_sync`,
`phone_strava_since`. One-time markers:
`session_averages_backfill_v1`.

Per treadmill: `calibrationOfferSkipped:<id>` (the first-connect offer's "Don't ask again"),
`deckStepsLive:<id>` (the step counter proved live) and `strideTally:<id>` (DECK_GAIT's walks;
a stride they teach lands in the synced points).

`data_haven/keys.rs` holds the same two lists. Its tests read every settings key the code names
and fail when one is in neither list, or when this page and the code disagree.

## Walks from other devices (#554)

The sync worker (`data_haven/sync.rs`) runs on its own task, beside the backup worker: at
sign-in, 40 s after startup, every 5 minutes, and soon after a synced setting changes here. Each
pass:

1. Writes this device's name to `users/{uid}/devices/{deviceId}` when it changed.
2. Reads the device names changed since the last pass into `cloud_devices` (migration 26).
3. Reads the walks changed since the last pass: a `runQuery` on `users/{uid}/sessions` with
   `updatedAtMs` greater than the newest one already read, 100 to a page. Never the whole
   collection. The query looks 10 minutes further back than that, so a device whose clock runs
   a little behind is still caught.

What a walk does here (`data_haven/pull.rs`):

- **A walk from another device** is read with its sample chunks into `sessions` and `samples`,
  with its `cloud_id` and `source_device_id` (migration 26). History shows "Recorded on" and
  the device's name under it. DAILY_TOTAL, the weekly card and WALL_CLOCK count it.
- **DESK_SYNC** counts only days this PC was used. A walk from another device makes its day a
  walked day only when the PC had input that day; on any other day it counts toward the totals
  alone.
- **The odometer** stays per device: it counts only walks recorded here. A walk from another
  device is never resumed as this one's either.
- **The belt reminder** counts every walk, whichever device recorded it (#561): the PC and the
  phone walk on one belt, so they share one service date (`beltServiceAtMs` in the profile).
  MARK SERVICED on either resets it on both after the next sync; a profile from a build before
  #561, which has no service date, leaves the one here as it is.
- **Strava.** Its `stravaActivityId` comes with it. Auto-sync and UPLINK TODAY only ever upload
  walks recorded here (`strava_plan`'s `candidates` and `plan_today`), so a phone walk is never
  uploaded twice.
- **A newer copy** of a walk already here takes its totals and Strava id (a walk recorded here
  takes only the Strava id: its totals are its own). A copy that got longer brings its samples
  again.
- **A tombstone** from another device deletes the walk here with no tombstone of its own, unless
  it is the walk being recorded.
- **A change waiting in the outbox** here wins: the cloud copy waits until the upload brings the
  two level. A Strava upload of a walk from another device goes up under that device's id, since
  the rules never let a walk's device change.

**Reads.** The free plan allows 50,000 document reads a day for the whole project. A query that
finds nothing costs one read, so an idle pass costs 5 (devices, walks, programs, treadmills,
the profile): 288 passes a day make 1,440 reads, under 3 % of the plan. A pulled walk costs one
read and one more per 10 minutes of samples. Each device stops at 25,000 reads a day, half the
plan, and carries on the next day.

## A project of your own (#568)

The official build's built-in project only accepts the owner's account (its OAuth consent
screen is in testing). Anyone else uses a Firebase project of their own, set up in about 10
minutes with docs/cloud-setup.md, and signs in with email and password.

**The config.** System -> LINKS -> DATA_HAVEN -> USE YOUR OWN PROJECT takes the web config from
the Firebase console, pasted or from a file, as the console's JavaScript snippet or as JSON.
`cloud::config::OwnProject::parse` reads `projectId`, `apiKey`, `appId` and an optional
`databaseId` (`(default)` without one) and checks each, with one sentence for what is wrong. It
is saved as the setting `data_haven_project` (Rust-owned, public identifiers only) and becomes
the project in use (`ConfigSource::Own`) for sign-in, the backup and the sync. USE BUILT-IN
deletes it. Switching projects signs DATA_HAVEN out, since a sign-in belongs to one project.

**Sign-in.** Email and password go to Firebase Auth REST `accounts:signInWithPassword` from Rust
(`cloud/firebase.rs`), once: the password is never stored, logged or sent back to a window (the
command's `Password` type prints and serializes as nothing). Only the Firebase refresh token is
kept, through `secrets.rs`, as with Google. Firebase's refusals get their own sentences (wrong
email or password, Email/Password off, too many tries, account switched off). Google sign-in on
your own project needs a build with your own Desktop OAuth client (docs/cloud-setup.md).

**TEST** (`cloud/check.rs`) sends three requests and writes nothing:

1. `signInWithPassword` with an address on the reserved `.invalid` domain: an "email not found"
   answer means the project answers and Email/Password is on; a refused API key, Authentication
   not set up or the provider off each get their sentence.
2. A read of `users/neon-strider-test-other-user`, signed in if DATA_HAVEN is: refused means
   the database exists and someone else's data is refused; "database does not exist" and an
   allowed read (test-mode rules) each get their sentence.
3. Signed in, a read of the user's own `users/{uid}`: allowed means the rules are Neon
   Strider's.

Each result is one sentence under the button (`data_haven.project.test`).

**SHOW QR** draws the config as a QR code for the phone (`qrcode` crate, MIT or Apache-2.0, no
dependencies without its default features; the dashboard draws the modules as SVG). The code
holds `projectId`, `apiKey`, `appId`, `databaseId` and a marker, never a password, token or
email.

## Owner setup

For the official project (the one made for the prototype), once:

1. **Deploy the rules.** From the repo root:

   ```
   firebase login
   firebase deploy --only firestore:rules,firestore:indexes --config cloud/firebase.json --project <project-id>
   ```

   Deploy again after any change to `cloud/firestore.rules`. In the Firebase console, Firestore,
   Rules, check the deployed rules match the file. #578 added `bodyMassKg` to the profile rule:
   publish the rules again after it merges, or every profile push with a body mass is refused.
   #561 added `beltServiceAtMs` (the belt reminder's service date, shared by every device):
   publish the rules before updating the app to a version that writes it, or every profile
   push is refused.
2. **Restrict the web API key.** Google Cloud console, APIs & Services, Credentials, the
   project's browser key: under API restrictions pick "Restrict key" and allow only the
   Firebase APIs DATA_HAVEN uses: Identity Toolkit API, Token Service API and Cloud Firestore
   API. Leave application restrictions off, since a desktop app sends no referrer.
3. **Keep the OAuth consent screen in testing.** Google Cloud console, APIs & Services, OAuth
   consent screen (Google Auth Platform, Audience): publishing status **Testing**, with only
   the owner's Google account as a test user. Google sign-in to the official project then works
   for that account and no other; everyone else uses their own project.
4. **Add the Actions variables.** GitHub, the repository's Settings, Secrets and variables,
   Actions, **Variables** tab: add each name from `.env.example` with its value from the
   Firebase console (Project settings, General) and the Google Cloud console (Credentials, the
   Desktop app OAuth client).

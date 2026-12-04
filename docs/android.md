# Android (POCKET_DECK)

An early Android app lives in `android/`
([#555](https://github.com/Fresh-Brewed-Design/neon-strider/issues/555)): Kotlin, Jetpack Compose
and Material 3, on the desktop's engine (`src-tauri/neon-core`) through UniFFI. It builds and
opens with the Live, Programs, History and System tabs. It links to the treadmill over Bluetooth
behind a Labs switch ([#558](https://github.com/Fresh-Brewed-Design/neon-strider/issues/558),
see "Treadmill link" below) and has no cloud account yet. There is no store listing: debug builds
are sideloaded.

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
- Each flavor has a `createDeckGateway()` in `deck/FlavorDeck.kt`; `DeckViewModel` calls it.

## Flavors

| Flavor | Engine | Needs |
| --- | --- | --- |
| `mock` | `MockDeckGateway`: fake snapshots, presses move them roughly as the engine would | nothing native |
| `real` | neon-core's `Deck` through UniFFI, with the Bluetooth link | `libneon_core.so` per ABI |

The mock installs beside the real app (application id suffix `.mock`, launcher name "Neon
Strider mock"). It is what Compose previews and tools that can't build Rust (AI Studio) use. Belt
safety and calibration exist only in neon-core, never in the mock.

## Treadmill link

HARDWARE_LINK on the System tab connects the phone to the FitShow deck. It sits behind its LABS
switch (System, LABS), off by default; off, the phone links nothing and nothing runs in the
background.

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
  notification shows the link and, during a walk, the time and distance. Its buttons are HOLD or
  STASIS and DUMP: they pause or stop the belt and never start it. The service stops once nothing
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
- **Stored.** The Labs switch and the remembered treadmill are settings in neon-core's database
  (`treadmill.db`, the desktop's schema) in the app's private files. Walks still stay in memory, so
  a walk adopted after the process was killed, or after a link down for over 30 s, starts a new
  walk.

### Try on hardware

- [ ] Connect to the Ares 11 Elite.
- [ ] Lock the phone mid-walk: the link is held.
- [ ] Kill the app with the belt moving: the walk is adopted on reopen.
- [ ] The belt never starts by itself.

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
`assembleRealDebug assembleMockDebug` and both flavors' unit tests. The two debug APKs are kept
for 7 days as the `neon-strider-android-debug` artifact.

## Sideloading a debug APK

1. Open the workflow run on GitHub and download `neon-strider-android-debug`, or build one
   yourself. It holds `app-real-debug.apk` and `app-mock-debug.apk`.
2. With USB debugging on: `adb install -r app/build/outputs/apk/mock/debug/app-mock-debug.apk`.
   Without a computer, copy the APK to the phone, open it, and allow installs from that source when
   Android asks.
3. Debug builds are signed with a debug key, so an APK from another machine replaces an installed
   one only after uninstalling it first.

Android 9 (API 28) or later; Health Connect, a later step, needs it.

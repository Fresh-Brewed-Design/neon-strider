# Android (POCKET_DECK)

An early Android app lives in `android/`
([#555](https://github.com/Fresh-Brewed-Design/neon-strider/issues/555)): Kotlin, Jetpack Compose
and Material 3, on the desktop's engine (`src-tauri/neon-core`) through UniFFI. It builds and
opens with the Live, Programs, History and System tabs. It has no treadmill link yet (Bluetooth
comes in [#558](https://github.com/Fresh-Brewed-Design/neon-strider/issues/558)) and no cloud
account. There is no store listing: debug builds are sideloaded.

## Layout

- `android/app/src/main`: the UI, the theme and `deck/DeckGateway.kt`, the one interface between
  the screens and the engine. Its types (`DeckSnapshot`, `DeckPress`, `ProgramEntry`) are the
  app's own copy of neon-core's `CoreSnapshot` and `DeckCommand`, so the screens never touch the
  generated bindings. `deck/SampleSnapshots.kt` holds the fake snapshots the previews and the mock
  use (a walk in progress, idle, a program running, a program waiting for GO, no treadmill).
- `android/app/src/mock`: `MockDeckGateway`, a Kotlin stand-in for neon-core.
- `android/app/src/real`: `CoreDeckGateway` over neon-core's `Deck`, and the generated bindings
  in `core/neon_core.kt`.
- Each flavor has a `createDeckGateway()` in `deck/FlavorDeck.kt`; `DeckViewModel` calls it.

## Flavors

| Flavor | Engine | Needs |
| --- | --- | --- |
| `mock` | `MockDeckGateway`: fake snapshots, presses move them roughly as the engine would | nothing native |
| `real` | neon-core's `Deck` through UniFFI, link down, no transport | `libneon_core.so` per ABI |

The mock installs beside the real app (application id suffix `.mock`, launcher name "Neon
Strider mock"). It is what Compose previews and tools that can't build Rust (AI Studio) use. Belt
safety and calibration exist only in neon-core, never in the mock.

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

# Neon Strider for Android

The phone app (POCKET_DECK): Kotlin, Jetpack Compose and Material 3 on the
desktop's engine, `neon-core`, through UniFFI. Building, flavors,
sideloading and the treadmill link (HARDWARE_LINK, a Labs switch) are in
[docs/android.md](../docs/android.md).

The Bluetooth transport (`app/src/real/.../link/`) only moves bytes and
reports link events: what to scan, connect or drop, how often to retry and
every word shown come from neon-core's `pocket.rs`. Add link rules there,
with a scenario in `src-tauri/src/sim/phone.rs`, never in Kotlin.

DATA_HAVEN and BIO_FEED (`haven/`, `bio/`) work the same way: the account,
the push of the phone's walks and the pull with its merge rules, History's
totals and which walks wait for Health Connect are neon-core's
(`pocket_haven.rs`, `pocket_walks.rs` and `cloud/`). Kotlin gets
the Google ID token, keeps the stored sign-in and writes Health Connect's
records.

## Regenerating the Kotlin bindings

`app/src/real/kotlin/com/freshbreweddesign/neonstrider/core/neon_core.kt` is
generated from `src-tauri/neon-core` and committed, so `android/` builds on its
own. After a change to `neon-core/src/ffi.rs`, write it again from
`src-tauri/`:

```
cargo rustc -p neon-core --lib --crate-type cdylib --features uniffi
cargo run -p neon-core --features uniffi-cli --bin uniffi-bindgen -- \
  generate --library target/debug/<library> --language kotlin \
  --out-dir ../android/app/src/real/kotlin --no-format
```

`<library>` is the library that build wrote: `neon_core.dll` on Windows,
`libneon_core.so` on Linux, `libneon_core.dylib` on macOS. The bindings are
the same from any of them. CI fails when the committed file differs from a
fresh one.

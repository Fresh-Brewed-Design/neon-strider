//! UniFFI's bindings generator, built from the same UniFFI version as the
//! library: `cargo run -p neon-core --features uniffi-cli --bin uniffi-bindgen -- generate ...`
//! (scripts/build-android-core.sh runs it for the Kotlin bindings).

fn main() {
    uniffi::uniffi_bindgen_main()
}

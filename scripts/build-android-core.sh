#!/usr/bin/env bash
# Build neon-core (src-tauri/neon-core) as the Android app's native library,
# for arm64-v8a (phones) and x86_64 (the emulator), and write its Kotlin
# bindings.
#
#   bash scripts/build-android-core.sh [out-dir]
#
# Writes <out-dir>/jniLibs/<abi>/libneon_core.so and the Kotlin under
# <out-dir>/kotlin (package com.freshbreweddesign.neonstrider.core, set in
# neon-core/uniffi.toml). The default out-dir is src-tauri/target/android.
#
# Needs:
#   rustup target add aarch64-linux-android x86_64-linux-android
#   cargo install cargo-ndk
#   the Android NDK, with ANDROID_NDK_HOME pointing at it
#
# The library is asked for as a cdylib here (`cargo rustc --crate-type
# cdylib`) rather than in neon-core's manifest, so desktop builds don't link a
# shared library they never use. CI runs this script (.github/workflows/android-core.yml).

set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:-$root/src-tauri/target/android}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

cd "$root/src-tauri"

for abi in arm64-v8a x86_64; do
  case "$abi" in
    arm64-v8a) triple=aarch64-linux-android ;;
    x86_64) triple=x86_64-linux-android ;;
  esac
  cargo ndk -t "$abi" rustc -p neon-core --lib --crate-type cdylib --features uniffi --release
  mkdir -p "$out/jniLibs/$abi"
  cp "target/$triple/release/libneon_core.so" "$out/jniLibs/$abi/"
done

# The bindings come from the library's own metadata (UniFFI library mode),
# read with the bindgen of the same UniFFI version, built for this machine.
# --no-format: leaves out ktlint, which the build machines lack.
cargo run -p neon-core --features uniffi-cli --bin uniffi-bindgen -- \
  generate --library "$out/jniLibs/arm64-v8a/libneon_core.so" \
  --language kotlin --out-dir "$out/kotlin" --no-format

echo "Android core written to $out"

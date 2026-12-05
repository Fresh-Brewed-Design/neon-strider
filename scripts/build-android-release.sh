#!/usr/bin/env bash
# Build the phone app's signed release APK (the real flavor) for a version and
# check it, as release.yml's `android` job attaches it to each release (#562).
#
#   bash scripts/build-android-release.sh <version> <jniLibs-dir> <out-dir>
#
# <version> is the release's MAJOR.MINOR.PATCH (the tag without its v); it
# becomes versionName, and versionCode comes from it (android/app/build.gradle.kts).
# <jniLibs-dir> is what scripts/build-android-core.sh wrote under jniLibs.
# Writes <out-dir>/neon-strider-<version>.apk.
#
# The upload key comes from the environment, never the command line:
#   NEON_STRIDER_KEYSTORE      path to the keystore
#   ANDROID_KEY_ALIAS          the key's alias
#   ANDROID_KEY_PASSWORD       the key's password (and the store's)
#   ANDROID_KEYSTORE_PASSWORD  only when the store's password differs
# NEON_STRIDER_APPLICATION_ID is the package the APK must have, for a build
# under your own package name (com.freshbreweddesign.neonstrider by default).
# The built-in project's NEON_STRIDER_* build values are read from the
# environment too (docs/android.md); without them DATA_HAVEN offers only your
# own project.
#
# Needs JDK 17 or later and the Android SDK (ANDROID_HOME) with build-tools,
# for apksigner and aapt2. CI's dry run (android-core.yml) runs it with a
# throwaway key on every Android change.

set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: $0 <version> <jniLibs-dir> <out-dir>" >&2
  exit 2
fi
version="$1"
jnilibs="$(cd "$2" && pwd)"
out="$3"

if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "error: version must be MAJOR.MINOR.PATCH, not '$version'" >&2
  exit 1
fi
if [ -z "${NEON_STRIDER_KEYSTORE:-}" ] || [ ! -s "$NEON_STRIDER_KEYSTORE" ]; then
  echo "error: NEON_STRIDER_KEYSTORE must name the upload keystore" >&2
  exit 1
fi
if [ -z "${ANDROID_KEY_ALIAS:-}" ] || [ -z "${ANDROID_KEY_PASSWORD:-}" ]; then
  echo "error: ANDROID_KEY_ALIAS and ANDROID_KEY_PASSWORD must be set" >&2
  exit 1
fi
for abi in arm64-v8a x86_64; do
  if [ ! -f "$jnilibs/$abi/libneon_core.so" ]; then
    echo "error: no $abi/libneon_core.so under $jnilibs (run scripts/build-android-core.sh)" >&2
    exit 1
  fi
done

sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [ -z "$sdk" ]; then
  echo "error: set ANDROID_HOME to the Android SDK" >&2
  exit 1
fi
build_tools="$(find "$sdk/build-tools" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n1)"
if [ -z "$build_tools" ] || [ ! -x "$build_tools/apksigner" ]; then
  echo "error: no build-tools with apksigner under $sdk" >&2
  exit 1
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root/android"
./gradlew --console=plain assembleRealRelease \
  -PneonVersion="$version" \
  -PneonCoreJniLibs="$jnilibs"

apk="app/build/outputs/apk/real/release/app-real-release.apk"
if [ ! -f "$apk" ]; then
  echo "error: $apk is missing (an unsigned build is named app-real-release-unsigned.apk)" >&2
  exit 1
fi

# Signed, and not with a debug key. apksigner's output is kept whole (some
# versions print the certificates on stderr) and must name the signer.
certs="$("$build_tools/apksigner" verify --verbose --print-certs "$apk" 2>&1)"
# The SHA-1 is the one the built-in project's Android OAuth client must list.
if ! echo "$certs" | grep -E 'certificate (DN|SHA-1 digest|SHA-256 digest):'; then
  echo "$certs" >&2
  echo "error: apksigner printed no signer certificate" >&2
  exit 1
fi
if echo "$certs" | grep -q 'CN=Android Debug'; then
  echo "error: the APK is signed with a debug key" >&2
  exit 1
fi

# The version the phone sees, and the engine for each ABI.
badging="$("$build_tools/aapt2" dump badging "$apk" | head -n1)"
echo "$badging"
if ! echo "$badging" | grep -q "versionName='$version'"; then
  echo "error: the APK's versionName is not $version" >&2
  exit 1
fi
package="${NEON_STRIDER_APPLICATION_ID:-com.freshbreweddesign.neonstrider}"
if ! echo "$badging" | grep -q "name='$package'"; then
  echo "error: the APK's package is not $package" >&2
  exit 1
fi
listing="$(unzip -l "$apk")"
for abi in arm64-v8a x86_64; do
  if ! echo "$listing" | grep -q "lib/$abi/libneon_core.so"; then
    echo "error: the APK has no lib/$abi/libneon_core.so" >&2
    exit 1
  fi
done

mkdir -p "$out"
cp "$apk" "$out/neon-strider-$version.apk"
(cd "$out" && sha256sum "neon-strider-$version.apk")
echo "Release APK written to $out/neon-strider-$version.apk"

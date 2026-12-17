#!/usr/bin/env bash
# Compiles this plugin's Android library (its Kotlin, with Compose) the way a
# Tauri app's Gradle build would, and runs its JVM unit tests.
#
# Needs: a JDK 17 or newer, the Android SDK (ANDROID_HOME) and cargo. Anything
# else it fetches: platform 36 through `sdkmanager`, Gradle 8.14.3 from
# services.gradle.org, and the `tauri` crate (its `mobile/android` is the
# `:tauri-android` project the plugin builds against) through cargo.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
plugin="$(cd "$here/.." && pwd)"
gradle_version="8.14.3"

# Gradle 8.14's Kotlin DSL cannot read the version string of the newest JDKs
# ("25.0.5.1"), so a runner's JDK 17 is used when it offers one.
for candidate in "${JAVA_HOME_17_X64:-}" "${JAVA_HOME_17_ARM64:-}"; do
	if [ -n "$candidate" ] && [ -d "$candidate" ]; then
		export JAVA_HOME="$candidate"
		export PATH="$JAVA_HOME/bin:$PATH"
		break
	fi
done

: "${ANDROID_HOME:=${ANDROID_SDK_ROOT:-}}"
if [ -z "$ANDROID_HOME" ] || [ ! -d "$ANDROID_HOME" ]; then
	echo "compile-tauri-android: ANDROID_HOME is not set to an Android SDK" >&2
	exit 1
fi
export ANDROID_HOME
echo "sdk.dir=$ANDROID_HOME" >"$here/local.properties"

sdkmanager="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
if [ ! -d "$ANDROID_HOME/platforms/android-36" ]; then
	yes | "$sdkmanager" --licenses >/dev/null || true
	"$sdkmanager" "platforms;android-36" >/dev/null
fi

if ! gradle --version 2>/dev/null | grep -q "^Gradle $gradle_version"; then
	dest="${RUNNER_TEMP:-/tmp}/gradle-$gradle_version"
	if [ ! -x "$dest/bin/gradle" ]; then
		curl -fsSL "https://services.gradle.org/distributions/gradle-$gradle_version-bin.zip" -o "$dest.zip"
		unzip -q "$dest.zip" -d "$(dirname "$dest")"
	fi
	export PATH="$dest/bin:$PATH"
fi

cargo fetch --manifest-path "$plugin/Cargo.toml"
tauri_dir="$(cargo metadata --format-version 1 --manifest-path "$plugin/Cargo.toml" |
	python3 -c 'import json,sys; m=json.load(sys.stdin); print(next(p["manifest_path"] for p in m["packages"] if p["name"]=="tauri"))')"
tauri_android="$(dirname "$tauri_dir")/mobile/android"
[ -d "$tauri_android" ] || {
	echo "compile-tauri-android: $tauri_android is missing" >&2
	exit 1
}

# The Kotlin copy of the wire types is not in version control: the module's
# `generateWireTypes` task writes it before Kotlin compiles. Remove any copy
# first, so a green build proves the build wrote it itself.
wire_types="$plugin/android/build/generated/wire-types/kotlin/dev/vpay/tauri/checkout/WireTypes.kt"
rm -f "$wire_types"

cd "$here"
gradle --no-daemon --console=plain "-Ptauri.android.dir=$tauri_android" \
	:tauri-plugin-vpay-checkout:assembleRelease \
	:tauri-plugin-vpay-checkout:testReleaseUnitTest "$@"

[ -s "$wire_types" ] || {
	echo "compile-tauri-android: the build did not generate $wire_types" >&2
	exit 1
}
echo "compile-tauri-android: generated $wire_types"

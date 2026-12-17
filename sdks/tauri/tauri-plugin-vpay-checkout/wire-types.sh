#!/usr/bin/env bash
# The wire types of this plugin are written once, in Rust (`core/src/wire.rs`,
# `flow.rs`, `wizard.rs`), and specta writes the Kotlin, Swift and TypeScript
# copies. The copies are NOT in version control: every build that needs one
# writes it first (see README.md, "Types are generated"):
#
#   Android  the Gradle task `generateWireTypes` of `android/build.gradle.kts`
#   iOS      `build.rs`, before the Swift package is compiled
#   guest-js the `prebuild`, `pretypecheck`, `pretest` and `prelint` scripts
#
# `generate` writes all three to the paths below, for a developer or a CI job
# that wants them without a full build. `check` fails when a generated file is
# tracked by git or is not ignored by it. `just gen-tauri-wire-types` and
# `just check-tauri-wire-types` call this; CI runs the second.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

# The generated files, relative to this directory. The Kotlin copy is written
# under `android/build/` by Gradle, which `android/.gitignore` already ignores;
# the others sit where SwiftPM and the TypeScript compiler need them.
kotlin="android/build/generated/wire-types/kotlin/dev/vpay/tauri/checkout/WireTypes.kt"
swift="ios/Sources/VpayCheckoutPlugin/Generated/WireTypes.swift"
typescript="guest-js/generated/wire-types.ts"
# The paths the earlier, committed layout used. They must not come back.
legacy_kotlin="android/src/main/java/dev/vpay/tauri/checkout/generated/WireTypes.kt"

case "${1:-}" in
generate)
	cd "$here/core"
	cargo run --quiet --example wire_types --no-default-features --features wire-types -- kotlin "$here/$kotlin"
	cargo run --quiet --example wire_types --no-default-features --features wire-types -- swift "$here/$swift"
	cargo run --quiet --example wire_types --no-default-features --features wire-types -- typescript "$here/$typescript"
	;;
check)
	cd "$here"
	status=0
	tracked="$(git ls-files -- "$kotlin" "$swift" "$typescript" "$legacy_kotlin" guest-js/generated android/src/main/java/dev/vpay/tauri/checkout/generated ios/Sources/VpayCheckoutPlugin/Generated)"
	if [ -n "$tracked" ]; then
		echo "wire types: generated files are tracked by git (they are written at build time):" >&2
		while IFS= read -r line; do echo "  $line" >&2; done <<<"$tracked"
		status=1
	fi
	for path in "$kotlin" "$swift" "$typescript"; do
		if ! git check-ignore -q -- "$path"; then
			echo "wire types: $path is not ignored by git" >&2
			status=1
		fi
	done
	exit "$status"
	;;
*)
	echo "usage: wire-types.sh generate|check" >&2
	exit 2
	;;
esac

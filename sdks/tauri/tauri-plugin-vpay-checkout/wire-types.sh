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
# that wants them without a full build. `just gen-tauri-wire-types` calls it.
# That none of them is tracked by git, and that each is ignored, is
# `cargo xtask verify-generated` (`just check-generated`), which CI runs.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

# The generated files, relative to this directory. The Kotlin copy is written
# under `android/build/` by Gradle, which `android/.gitignore` already ignores;
# the others sit where SwiftPM and the TypeScript compiler need them.
kotlin="android/build/generated/wire-types/kotlin/dev/vpay/tauri/checkout/WireTypes.kt"
swift="ios/Sources/VpayCheckoutPlugin/Generated/WireTypes.swift"
typescript="guest-js/generated/wire-types.ts"

case "${1:-}" in
generate)
	cd "$here/core"
	cargo run --quiet --example wire_types --no-default-features --features wire-types -- kotlin "$here/$kotlin"
	cargo run --quiet --example wire_types --no-default-features --features wire-types -- swift "$here/$swift"
	cargo run --quiet --example wire_types --no-default-features --features wire-types -- typescript "$here/$typescript"
	;;
*)
	echo "usage: wire-types.sh generate" >&2
	exit 2
	;;
esac

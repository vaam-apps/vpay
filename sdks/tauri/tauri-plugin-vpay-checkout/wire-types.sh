#!/usr/bin/env bash
# The wire types of this plugin are written once, in Rust (`core/src/wire.rs`,
# `flow.rs`, `wizard.rs`), and specta writes the Kotlin, Swift and TypeScript
# copies. `generate` rewrites them; `check` fails when a committed copy differs
# from what the Rust types generate now. `just gen-tauri-wire-types` and `just
# check-tauri-wire-types` call this; CI runs the second.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
mode="${1:-}"
case "$mode" in
generate) args=() ;;
check) args=(--check) ;;
*)
	echo "usage: wire-types.sh generate|check" >&2
	exit 2
	;;
esac

exec cargo run --quiet --manifest-path "$here/core/Cargo.toml" \
	--no-default-features --features wire-types --example wire_types -- ${args[@]+"${args[@]}"}

#!/usr/bin/env bash
# Compiles this plugin's Swift package for the iOS simulator, on macOS with
# Xcode. The package depends on Tauri's own Swift package at
# `.tauri/tauri-api`, which `tauri-plugin`'s build script writes into the plugin
# directory for an app build; here it is copied from the `tauri` crate by hand.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
plugin="$(cd "$here/.." && pwd)"

# The Swift copy of the wire types is not in version control: the plugin crate's
# build script writes it when it builds for iOS, before it compiles the Swift
# package. Remove any copy and run that build script for real (`cargo check`
# runs it), so a green job proves the hook, not a leftover file.
wire_types="$plugin/ios/Sources/VpayCheckoutPlugin/Generated/WireTypes.swift"
rm -f "$wire_types"
rustup target add aarch64-apple-ios
# swift-rs compiles the package at IPHONEOS_DEPLOYMENT_TARGET, not at the
# `platforms:` of Package.swift (13.0 when unset), and the Tauri CLI sets that
# variable from `bundle > iOS > minimumSystemVersion`. Use the package's own
# minimum, so this job builds it the way an app that meets that minimum does;
# build.rs refuses a lower one.
ios_minimum="$(sed -n 's/.*\.iOS(\.v\([0-9]*\)).*/\1/p' "$plugin/ios/Package.swift" | head -n 1)"
[ -n "$ios_minimum" ] || {
	echo "compile-tauri-ios: no .iOS(.vNN) in ios/Package.swift" >&2
	exit 1
}
export IPHONEOS_DEPLOYMENT_TARGET="$ios_minimum.0"
cargo check --manifest-path "$plugin/Cargo.toml" --target aarch64-apple-ios
[ -s "$wire_types" ] || {
	echo "compile-tauri-ios: build.rs did not generate $wire_types" >&2
	exit 1
}
echo "compile-tauri-ios: generated $wire_types"

cargo fetch --manifest-path "$plugin/Cargo.toml"
tauri_manifest="$(cargo metadata --format-version 1 --manifest-path "$plugin/Cargo.toml" |
	python3 -c 'import json,sys; m=json.load(sys.stdin); print(next(p["manifest_path"] for p in m["packages"] if p["name"]=="tauri"))')"
ios_api="$(dirname "$tauri_manifest")/mobile/ios-api"
[ -d "$ios_api" ] || {
	echo "compile-tauri-ios: $ios_api is missing" >&2
	exit 1
}

rm -rf "$plugin/.tauri/tauri-api"
mkdir -p "$plugin/.tauri"
cp -R "$ios_api" "$plugin/.tauri/tauri-api"
chmod -R u+w "$plugin/.tauri/tauri-api"

cd "$plugin/ios"
xcodebuild build \
	-scheme tauri-plugin-vpay-checkout \
	-destination 'generic/platform=iOS Simulator' \
	-skipPackagePluginValidation \
	CODE_SIGNING_ALLOWED=NO

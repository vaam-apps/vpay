#!/usr/bin/env bash
# Compiles this plugin's Swift package for the iOS simulator, on macOS with
# Xcode. The package depends on Tauri's own Swift package at
# `.tauri/tauri-api`, which `tauri-plugin`'s build script writes into the plugin
# directory for an app build; here it is copied from the `tauri` crate by hand.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
plugin="$(cd "$here/.." && pwd)"

cargo fetch --manifest-path "$plugin/Cargo.toml"
tauri_manifest="$(cargo metadata --format-version 1 --manifest-path "$plugin/Cargo.toml" |
  python3 -c 'import json,sys; m=json.load(sys.stdin); print(next(p["manifest_path"] for p in m["packages"] if p["name"]=="tauri"))')"
ios_api="$(dirname "$tauri_manifest")/mobile/ios-api"
[ -d "$ios_api" ] || { echo "compile-tauri-ios: $ios_api is missing" >&2; exit 1; }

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

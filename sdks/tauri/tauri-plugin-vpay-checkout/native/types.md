# Generated types and proof

## Generated types

Pages, taps, outcome and request are written once in Rust (`core/src/wire.rs`, `flow.rs`, `wizard.rs`), and specta writes
`WireTypes.kt`, `WireTypes.swift` and `guest-js/generated/wire-types.ts` at build. None is committed or edited by hand
(`cargo xtask verify-generated` fails on a tracked one). To write them without a build:

```sh
sdks/tauri/tauri-plugin-vpay-checkout/wire-types.sh generate   # or: cargo xtask gen-tauri-wire-types
```

By hand stays a thin layer: the Compose and SwiftUI views, Kotlin's `Screen.key` and `order`, the Jackson `@InvokeArg`
classes and Intent extras of Android's `show`. The exporters are release candidates (`specta =2.0.0-rc.29`, pinned in
`core/Cargo.toml`), so a bump is reviewed as a diff.

## Proof without a device

CI compiles the Kotlin (with Compose) and, on macOS, the Swift. The core emits one JSON file per page
(`core/tests/screens`); its test fails on drift, and `VPAY_WRITE_SCREENS=1 cargo test --test screens` rewrites them. Kotlin
tests parse each, and a Roborazzi test on Robolectric draws each into `android/src/test/screenshots`
(`android-ci/compile.sh -Proborazzi.record=true` rewrites them). A second test dispatches the keyboard inset to a sheet
in two hosts, and the field and Continue end above the keyboard in both.

No sheet has run on a physical screen from this repository, and the Swift has never run. Walk the pages in the example
app on both once.

Back to [the sheet](../NATIVE.md).

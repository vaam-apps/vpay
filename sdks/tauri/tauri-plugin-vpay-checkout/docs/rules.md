# Errors, credentials and generated types

Two rules are gated by tests in this package, not by review:

- **No `console.*` in shipping source.** `guest-js/no-logging.test.ts` fails on one.
- **No error message interpolates a URL, a secret or a thrown value.** Messages are fixed strings; the only values are a public `cs_…` session id and an HTTP status. A host rejection becomes the fixed `platform_window_failed`, because a host's message can quote the URL, and the URL's fragment is the session secret.

`redacted(value)` is exported for your own logging: it renders `[N chars redacted]`, and `null` for an absent value.

## Types are generated

The wire types are written once, in Rust (`core/src/wire.rs`). The Kotlin, Swift and TypeScript copies are not in the
repository: each build writes them with specta (`core/examples/wire_types.rs`), using `cargo`.

- Android: the `generateWireTypes` task in `android/build.gradle.kts`, into `android/build/generated/wire-types/`.
- iOS: `build.rs` when the target is iOS, into `ios/Sources/VpayCheckoutPlugin/Generated/`.
- guest-js: the `generate` script, run by `build`, `typecheck`, `test` and `lint`, into `guest-js/generated/`.

To look at them without a build, run `cargo xtask gen-tauri-wire-types` from this directory. Git ignores all three paths,
and `cargo xtask verify-generated` fails when one is tracked.

Back to the [plugin](../README.md).

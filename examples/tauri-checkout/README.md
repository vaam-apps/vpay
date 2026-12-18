# `examples/tauri-checkout`

The smallest real Tauri v2 app that consumes [`tauri-plugin-vpay-checkout`](../../sdks/tauri/tauri-plugin-vpay-checkout/)
and its guest-JS half, `@vaam-apps/vpay-tauri-checkout`.

One screen, plain DOM, one TypeScript file: three fields (API base URL, publishable key, checkout session URL), an "allow
insecure base" opt-in, a **Pay** button that calls `new VpayCheckout({ … }).start(sessionUrl)` and renders the result's
`kind` and ids, and a **Dismiss** button.

**Its purpose is evidence.** Nothing inside `sdks/tauri/` can compile the plugin's Kotlin (it needs a consuming Gradle
project), its Swift (an Xcode project) or link its Rust `staticlib`/`cdylib`. This app is that consumer, and since
2026-09-22 the only thing that has driven the plugin against a running vpay, on an iOS Simulator and an Android emulator, to
two real `succeeded` results. What was run and what was not: the plugin's
[status](../../sdks/tauri/tauri-plugin-vpay-checkout/docs/status.md). Read it before trusting anything here.

- [Run it](docs/run.md): desktop, Android, iOS; or [a plain browser](docs/browser.md)
- [Environment variables](docs/env.md): quote the session URL
- [Configuration traps](docs/config.md)
- [The `Cargo.lock` trap](docs/lock.md)
- [What CI covers](docs/ci.md)

There is no `test` script, on purpose: the plugin's own 71 vitest cases and 19 Rust unit tests assert the state machine,
and what this app adds is a compile and a link on three platforms, which a unit test cannot express.

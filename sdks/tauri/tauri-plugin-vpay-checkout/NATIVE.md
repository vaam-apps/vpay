# The native checkout sheet

On Android and iOS the checkout is a native sheet, not a browser: the payer types their mobile-money number, approves
the prompt on their phone and sees the result, in a sheet Kotlin or Swift draws from views a shared Rust core produces.
No Custom Tab, no `SFSafariViewController`, no hosted page (unless the deployment asks for one). The core uses only the
publishable key and the session's client secret, so no merchant key reaches the device.

The sheet's logic is `vpay-checkout-core` (`./core`), a crate with no `tauri` dependency: number rules, config rules, API
calls, wording (en and fr, overridable per call with `strings`) and the wait. Kotlin and Swift draw what it emits and
forward taps. `cargo test --manifest-path core/Cargo.toml` runs the core without tauri or webkit.

- [The pages](native/pages.md) and [input rules](native/input.md)
- [The bank's page (3-D Secure)](native/bank.md)
- [Outcomes, icons, theme](native/outcomes.md), [the network loop and hosts](native/hosts.md)
- [What the deployment chooses](native/deployment.md)
- [Build the libraries](native/build.md), [generated types and proof](native/types.md)

Back to the [plugin](README.md).

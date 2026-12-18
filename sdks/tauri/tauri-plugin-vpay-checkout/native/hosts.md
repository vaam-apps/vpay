# The network loop and hosts

While the payer waits, the core reads the payment intent with jittered spacing (2 seconds, 3 minute budget) and stops when
the sheet closes. Nothing reads the network at launch or in the background, so "no timer uses the network" holds.

## Hosts

- Android and iOS: the native sheet.
- Web: a `window.open` pop-up or new tab speaking the origin-and-source-pinned `vpay:complete` protocol of `@vaam-apps/vpay-stripe-js`.
- Desktop: the system browser (a loopback return is not built).

From the app's own Rust, `tauri_plugin_vpay_checkout::start_native(&app, NativeCheckout { .. }, |view| ..)` resolves with
the `NativeOutcome`. On `UseInApp` show the session URL with `app.vpay_checkout().show(..)`. Desktop answers
`Error::NativeUnavailable`.

A redirect rail (Orange Money today) finishes on the rail's own page, so the sheet lists it as unsupported. A
deployment that needs it on phones sets `presentation.mobile: in_app`.

Back to [outcomes](outcomes.md).

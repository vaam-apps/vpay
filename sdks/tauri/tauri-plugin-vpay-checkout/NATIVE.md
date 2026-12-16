# The native checkout sheet

**On Android and iOS the checkout is a native sheet, not a browser.** The payer
types their mobile-money number, approves the prompt on their phone and sees the
result, all in a sheet drawn by Kotlin or Swift from views a shared Rust core
produces. No Custom Tab, no `SFSafariViewController`, no WebView and no hosted
page (unless the deployment asks for one; see below). The core uses only the
publishable key and the session's client secret, so no merchant key reaches the
device.

**The deployment chooses the presentation.** The sheet downloads
`GET {checkout}/.well-known/vpay-checkout` and adapts to it. The checkout's
config (Helm value `checkout.config.presentation`) sets:

| Key                   | Values             | Default  | Effect                                                                                                                      |
| --------------------- | ------------------ | -------- | --------------------------------------------------------------------------------------------------------------------------- |
| `presentation.mobile` | `native`, `in_app` | `native` | `native` draws the sheet; `in_app` opens the hosted page in the in-app browser sheet (Custom Tab, `SFSafariViewController`) |
| `presentation.web`    | `popup`, `new_tab` | `popup`  | how the web host opens the hosted page (needs `checkoutBaseUrl`)                                                            |

The calling app's `presentation` option (`sheet` or `fullScreen`) only picks the
sheet's size within the native UI; it cannot override the deployment. Desktop is
not configurable: it opens the system browser.

What else the document drives, and what is not used:

| Field                           | Honoured as                                                                                                                                                         |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `branding.display_name`         | the heading when the session names no merchant                                                                                                                      |
| `branding.logo_url`             | the logo (PNG or JPEG, at most 128 KiB, https; SVG refused)                                                                                                         |
| `branding.primary_color`        | the accent (`#RRGGBB`; anything else is ignored)                                                                                                                    |
| `branding.support_contact`      | shown on the sheet and on a failure                                                                                                                                 |
| `checkout.allowed_methods`      | an operator floor; the call's `allowedMethods` can narrow it, never widen it                                                                                        |
| `checkout.features.page_memory` | offers "remember this number on this device" (90 days, written only after the server accepts the number)                                                            |
| `checkout.public_base_url`      | not used: the document is already fetched from the checkout origin, and trusting a second origin named inside it would let a poisoned document redirect later reads |

The document is cached for 24 hours. A failed fetch changes how the sheet
looks, never whether a payment can happen.

**What the sheet cannot pay.** A redirect rail (Orange Money today) finishes on
the rail's own web page, so the sheet lists it as unsupported and never opens a
browser. A deployment that needs it on phones sets `presentation.mobile: in_app`.

**The one network loop.** While the payer waits, the core reads the payment
intent with jittered spacing (2 seconds, a 3 minute budget) and stops the moment
the payer closes the sheet. Nothing reads the network at launch or in the
background, so the host app's "no timer uses the network" rule holds. vpay has
no client-readable status stream today; a client-secret-authorised stream would
let this be one connection (see ADR 0040).

**From the app's own Rust.** An app whose logic lives in Rust starts the same
sheet without JavaScript: `tauri_plugin_vpay_checkout::start_native(&app,
NativeCheckout { .. }, |view| ..)` resolves with the `NativeOutcome`.
`NativeCheckout` is the struct `native_start` reads, so the two entry points
take the same fields. On `NativeOutcome::UseInApp` the deployment chose the
in-app browser sheet: show the session URL with `app.vpay_checkout().show(..)`.
Desktop answers `Error::NativeUnavailable`.

**Hosts.** Android and iOS: the native sheet. Web: the same package falls back
to a `window.open` pop-up (or a new tab) speaking the origin-and-source-pinned
`vpay:complete` protocol `@vaam-apps/vpay-stripe-js` implements. Desktop: the
system browser (a loopback return is not built yet).

The sheet's logic is `vpay-checkout-core` (`./core`), a crate with no `tauri`
dependency: the number rules, the config rules, the API calls, the wording (en
and fr, overridable per call with `strings`) and the wait. Kotlin and Swift draw
what it emits and forward taps. A web host can reuse the core by supplying its
own `Transport`, `Clock` and `Store`; a WebAssembly build is not made yet.

```bash
cargo test --manifest-path core/Cargo.toml   # the core, no tauri, no webkit
```

**Not run on a device.** The Kotlin and Swift sheets were written without a
compiler for either and have never been shown on a screen. The first thing a
maintainer should do is build the example app for both and pay once.

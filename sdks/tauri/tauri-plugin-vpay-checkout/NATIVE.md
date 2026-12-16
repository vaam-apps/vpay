# The native checkout sheet

**On Android and iOS the checkout is a native sheet, not a browser.** The payer
types their mobile-money number, approves the prompt on their phone and sees the
result, all in a sheet drawn by Kotlin or Swift from views a shared Rust core
produces. No Custom Tab, no `SFSafariViewController`, no WebView and no hosted
page (unless the deployment asks for one; see below). The core uses only the
publishable key and the session's client secret, so no merchant key reaches the
device.

**The pages.** One decision per page, all driven by the core:

1. **Choose a method**: a large card per method with its icon and name. Skipped
   when the session offers only one method.
2. **One page per field** of the chosen method, with the keyboard its kind needs.
   A mobile-money rail asks for one (the phone number); a card rail would ask for
   the number, the expiry and the security code, one page each. The kinds are
   `phone`, `text`, `email`, `card_number`, `expiry` and `cvc`; an unknown kind
   is drawn as text. Each is checked in Rust before Next moves on.
3. **Review**: the amount, the merchant, the method and the details, with a
   phone number masked (`+237 6 71 •• •• 67`) and a card shown as `•••• 4242`.
4. **Waiting**: the request is on the phone; Cancel is allowed.
5. **Result**: confirmed, failed (with the operator's reason) or canceled.

Back goes one page back and, on the first page, closes. The system back gesture,
the close icon, a tap outside and a swipe down are Back or Cancel, never an
outcome. Card details are never kept, never remembered and never put back into a
view; only a phone number can be remembered, and only when the deployment's
`page_memory` is on.

The core's inputs are `selectMethod`, `setField`, `setRemember`, `next`, `back`,
`pay`, `cancel` and `close`; its views are `loading`, `chooseMethod`, `field`,
`review`, `confirming`, `waiting` and `done`. Both are in `core/src/wizard.rs`
and `core/src/flow.rs`.

**Icons.** vpay serves them: each rail of the session carries an `icon_url`, a
PNG on the API's public origin (or the operator's own URL, set with
`checkout.rail_icons`). Nothing is bundled in the plugin. The sheet loads them
with a small in-memory loader (https only; `allowInsecure` opens `http` for demo
stacks) and draws the method's initial until one arrives.

**Theme.** Android draws with Jetpack Compose and Material 3 Expressive, iOS with
SwiftUI. The seed colour is the app's `theme.primary` (`#RRGGBB`), else the
deployment's `branding.primary_color`, else a default; `theme.dark` forces dark
or light, else the system decides:

```ts
new VpayCheckout({ /* ... */ theme: { primary: "#1F6FEB", dark: false } });
```

From Rust, set `NativeCheckout::theme` (`SheetTheme { primary, dark }`).

**Building the Android library.** The sheet needs Kotlin 2.0 or newer in the
app's Gradle build (the plugin adds the Compose compiler plugin at the app's
Kotlin version), `compileSdk` 36 and Android Gradle Plugin 8.x. The Compose set
is pinned in `android/build.gradle.kts`: BOM 2025.10.00 and
`material3:1.5.0-alpha16`. The Material 3 Expressive APIs are public only in the
1.5 alphas; 1.5.0 stable needs `compileSdk` 37 and AGP 9.1, so the pin moves when
apps do. CI compiles the library with `just compile-tauri-android` (a Gradle
build in `android-ci/`) and the Swift package with `just compile-tauri-ios` on
macOS.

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

**Not run on a device.** CI compiles the Kotlin (with Compose) and, on macOS,
the Swift, and a JVM test reads every view the core emits. Neither sheet has been
shown on a screen from this repository. The first thing a maintainer should do is
build the example app for both and walk the pages once.

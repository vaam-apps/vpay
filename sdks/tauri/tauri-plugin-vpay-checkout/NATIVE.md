# The native checkout sheet

**On Android and iOS the checkout is a native sheet, not a browser.** The payer
types their mobile-money number, approves the prompt on their phone and sees the
result, all in a sheet drawn by Kotlin or Swift from views a shared Rust core
produces. No Custom Tab, no `SFSafariViewController`, no hosted
page (unless the deployment asks for one; see below). The core uses only the
publishable key and the session's client secret, so no merchant key reaches the
device.

**The pages.** One decision per page, all driven by the core. Every page is one
frame: a drag handle, a top bar (a Back circle only when a previous page
exists, and Close), the order strip (the merchant's initial, its name, the item
and the amount), a heading (an optional 72dp status tile, the title, a
supporting line), the content, a flexible gap and the bottom actions (one 64dp
pill and an optional text button). There are no step bars, no labels above
inputs, no fee row and no test-mode notice: the step is in the supporting line
("Step 1 of 3. ...").

1. **Choose a method**: a segmented list, a tile, a name and a line for each
   method. Skipped when the session offers only one method.
2. **One page per field** of the chosen method, the number keypad open:
   - the phone number is one field. At its start a country button (flag, dial
     code and, when more than one country is on offer, an arrow) opens the
     **country page**: a search box and the countries the rail takes, the
     current one checked. The number is grouped as it is typed, by the
     country's own grouping (`6 70 12 34 00`). Today vpay charges Cameroon
     only (`core/src/msisdn.rs`), so the button shows the flag and code and
     opens nothing. A country is one entry in `core/src/phone.rs`
     (`COUNTRIES`): its code, grouping, mobile prefixes and flag. A rail can
     list its `countries`; with none, the sheet offers the table.
   - the card number is one field: a card icon at its start, the brand at its
     end once the first digits name it, grouped by the brand (Visa and
     Mastercard 4-4-4-4, Amex 4-6-5);
   - the expiry is two cells with a slash; the security code is one masked
     cell per digit (three, or four for an Amex).
     The kinds are `phone`, `text`, `email`, `card_number`, `expiry` and `cvc`; an
     unknown kind is drawn as text. Each is checked in Rust before Continue moves on.
3. **Review**: a segmented list with a Change on each row. "Remember this
   number" is a switch row here, not on the number page. A phone number is
   shown whole; a card as `Visa ···· 4242` and its expiry, never its code.
4. **Approve** (waiting): the request is on the phone. A time-left row (a local
   tick, no network) and, only when vpay sends the rail's `ussd` fallback, a
   "No prompt?" row. Cancel payment opens **Stop waiting?**: "Stop waiting"
   (text) or "Keep waiting" (filled).
5. **Result**: Paid ("You paid {amount} to {merchant}.", or the host's own line: `paidMessage` on the call, `paid_message` on `NativeCheckout`), or Not paid with Try again and Use another method. A card
   is typed again on Try again; a phone number goes back to its review.

The country list, the digit grouping, the brand, the helper line under a field,
the cells and every word come from the core. Kotlin and Swift draw them.

Back goes one page back. The close circle, the system back gesture, a tap
outside and a swipe down are one `cancel`: before Pay it ends the sheet; once
the request is on the phone the core asks "Stop waiting?" first. Card details
are never kept: a card page is cleared when the payer goes back to it, and
only a phone number can be remembered, and only when the deployment's
`page_memory` is on. A card number is in the view of its own page while it is
typed (the payer sees it), in no other view, and a security code in none.

The core's inputs are `selectMethod`, `setField`, `setRemember`, `openCountries`,
`searchCountries`, `pickCountry`, `change`, `next`, `back`, `pay`, `cancel`,
`close`, `tick`, `keepWaiting`, `stopWaiting`, `tryAgain` and `otherMethod`; its
views are `loading`, `chooseMethod`, `field`, `country`, `review`, `confirming`,
`waiting`, `bankCheck` and `done`. Both are in `core/src/wizard.rs` and
`core/src/flow.rs`. `bankCheck` is the bank's own page for a card; see
[The bank's page](#the-banks-page).

## The bank's page

When a card needs the bank's check (3-D Secure), the confirm answers
`next_action.redirect_to_url` with the bank's `url` and a `return_url`. The sheet
opens the bank's page in a web view **inside the sheet**: never in an external
browser, a Custom Tab or `SFSafariViewController`. It is the only web view in the
payment path. The page shows a bar (a lock, the bank's host and path, a reload
button) and, under it, "The page stays inside the app: it cannot leave the
payment or open other sites, and the result comes back here by itself."

What the page may do is decided by the core (`core/src/bank.rs`, `BankGate`), for
every navigation:

| Navigation                                                                                                                                                 | Answer                                                         |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| The bank's own origin, or an origin the bank redirects to (3xx) from a page it allowed                                                                     | allow                                                          |
| The return URL: same origin and path, any query                                                                                                            | done: stop loading, close the page, the core reads the payment |
| A link or script to any other origin, `http` when `https` was given, `javascript:`, `data:`, `intent:`, `file:`, a look-alike host, a URL with a user name | refuse: never opened, never handed to the system browser       |
| A frame inside the page, on the page's scheme                                                                                                              | allow (a frame cannot take the payer anywhere)                 |

A redirect that the core cannot hold (an `http` page, no `return_url`, any rail
that is not a card check) still ends `unavailable`. A web view asks synchronously,
so Kotlin (`BankGate.kt`) and Swift (`VpayBankGate.swift`) carry the same rules;
`core/tests/bank_gate.json` is the table of cases the Rust test and the Android
test both run.

The page is held down: JavaScript on (banks need it) and first-party cookies for
the bank's session; third-party cookies, DOM storage, file and content access,
geolocation, camera, microphone, form saving, mixed content, new windows,
downloads and file choosers off. No script interface: nothing of the host app is
reachable from the page. On Android the page's cookies are removed when it closes
(the cookie jar is shared with the host's own web view); on iOS the data store is
non-persistent. The page runs in the app's own process, so the code the payer types into it is
reachable to the app that embeds the plugin; the hosted page in a browser is not.
Back goes back in the page first and leaves the screen at its
start. Nothing is read from the network while the page is open: the payment's
outcome is read when it returns.

**The types are generated at build time.** The pages, the taps, the outcome and the request are
written once, in Rust (`core/src/wire.rs`, `flow.rs`, `wizard.rs`), and
[specta](https://github.com/specta-rs/specta) writes the other three copies when you build:
`WireTypes.kt` (Gradle's `generateWireTypes` task, under `android/build/`),
`ios/Sources/VpayCheckoutPlugin/Generated/WireTypes.swift` (the plugin crate's `build.rs`, on an
iOS target, before the Swift package compiles) and `guest-js/generated/wire-types.ts` (the npm
package's `generate` script). None is committed and git ignores them; never edit one. After you
change a wire type, build; to write them without a build, run

```sh
sdks/tauri/tauri-plugin-vpay-checkout/wire-types.sh generate   # or: just gen-tauri-wire-types
```

CI fails (`just check-generated`) when one is tracked. What stays by hand is a thin layer over the generated types: the
Compose and SwiftUI views, Kotlin's `Screen.key` and `order`, the Jackson
`@InvokeArg` classes and Intent extras of the `show` command on Android. The
exporters are release candidates (`specta =2.0.0-rc.29` and its exporters, pinned
exactly in `core/Cargo.toml`), so a bump regenerates and is reviewed as a diff.

**How it ends.** `NativeOutcome` tells the cases apart:

| Outcome                                                                  | Meaning                                                                          | What a host does                              |
| ------------------------------------------------------------------------ | -------------------------------------------------------------------------------- | --------------------------------------------- |
| `dismissed`, `stage: "beforePay"` (`confirmSent: false`)                 | closed before Pay: nothing was sent                                              | cancel the order                              |
| `dismissed`, `stage: "waiting"` (`confirmSent: true`)                    | stopped waiting after Pay: the request is on the phone and may still be approved | show a pending state, fulfil from the webhook |
| `succeeded`, `failed`, `canceled`, `timedOut`, `useInApp`, `unavailable` | as before                                                                        | as before                                     |

`stage` is new and additive (`confirmSent` stays). A `failed` outcome now comes
when the payer leaves the Not paid page: Try again keeps the sheet open, so the
promise resolves later than it did.

**Icons.** vpay serves them: each rail of the session carries an `icon_url`, a
PNG on the API's public origin (or the operator's own URL, set with
`checkout.rail_icons`). Nothing is bundled in the plugin. The sheet loads them
with a small in-memory loader (https only; `allowInsecure` opens `http` for demo
stacks). Until one arrives, or when it fails to load, the core's tile is drawn:
the brand's colours and name for MTN Mobile Money and Orange Money (by rail
code, `mtn_momo` or `mtn_wallet`, `orange_money` or `orange_wallet`), so an
older server that sends no `icon_url` still shows them; any other method gets
its initial.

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
Kotlin version), `compileSdk` 36 and Android Gradle Plugin 8.x. `minSdk` is 23: material3 1.5 declares it. The Compose set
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

**Proof without a device.** CI compiles the Kotlin (with Compose) and, on macOS,
the Swift. The core emits one JSON file per page of the design
(`core/tests/screens`; its test fails when the output drifts, and
`VPAY_WRITE_SCREENS=1 cargo test --test screens` rewrites them). The Kotlin
tests parse every one, and a Roborazzi screenshot test on Robolectric draws each
into `android/src/test/screenshots`, where a build compares against it
(`android-ci/compile.sh -Proborazzi.record=true` rewrites the PNGs). Robolectric
has no keyboard, so the field pages are drawn with the mockups' keypad stand-in,
and a second test dispatches the keyboard's inset by hand to a sheet in a host
that already sits above it and in one that does not: the field and Continue end
above the keyboard in both.
No sheet has been run on a physical screen from this repository, and the Swift
has not been run at all: walk the pages in the example app on both once.

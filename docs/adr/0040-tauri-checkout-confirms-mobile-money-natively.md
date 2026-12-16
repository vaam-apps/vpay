# 0040. The Tauri checkout confirms mobile money natively on Android and iOS, with no browser

- Status: Proposed
- Date: 2026-12-16
- Deciders: the maintainer (this ADR is not accepted until they accept it)
- Supersedes, in part: ADR 0023 ("A Tauri v2 checkout plugin: one state machine, three hosts"), its decision D5 for Android and iOS only

## Context and problem statement

ADR 0023 sends every Tauri payer to vpay's hosted checkout page in a browser: a
partial Custom Tab on Android, a detented `SFSafariViewController` on iOS, a
pop-up on the web, the default browser on desktop. Two facts make that wrong on
a phone. The payer of a mobile-money push needs a phone number and nothing else,
so a hosted page adds a browser, cookies and a context switch for no gain. And
the owner's direction for the SDK is native UI on mobile, with the deployment
(not the calling app) choosing how a checkout is presented.

vpay's browser surface already lets a client without any merchant credential do
what the hosted page does: read a checkout session, confirm its payment intent
with a mobile-money rail and a phone number, and read the intent's status. Each
call carries the publishable key and a client secret
(`backends/crates/vpay-api/src/browser/mod.rs`).

## Decision

1. On **Android and iOS** the plugin draws a native sheet. The Rust core
   (`sdks/tauri/tauri-plugin-vpay-checkout/core`) reads the session, validates
   and normalises the number, confirms with the chosen push rail and follows the
   intent to a terminal state. Kotlin and Swift draw views the core produces and
   forward taps. They hold no logic and no wording.
2. The sheet adapts to the deployment's public document,
   `GET {checkout}/.well-known/vpay-checkout`: branding (display name, logo,
   primary colour, support contact), `allowed_methods` (an operator floor the
   caller can narrow, never widen), `features.page_memory`, and the new
   `presentation` block. The document is cached for 24 hours and never blocks a
   payment.
3. **The presentation is set by the deployment.** The document gains
   `presentation.mobile` (`native` | `in_app`, default `native`) and
   `presentation.web` (`popup` | `new_tab`, default `popup`), set from the
   checkout's `config.yaml` and so from Helm values
   (`checkout.config.presentation`). `in_app` keeps the Custom Tab and
   `SFSafariViewController` paths for deployments that want them. The calling
   app's `presentation` option only chooses sheet or full screen within the
   native UI; it cannot override the deployment.
4. A **redirect rail** (Orange Money today) cannot be paid in a native sheet,
   because it finishes on the rail's own web page. The sheet lists it as
   unsupported and never opens a browser. A deployment that needs it on mobile
   sets `presentation.mobile: in_app`.
5. Web and desktop are unchanged in mechanism: web opens the hosted page in a
   pop-up or a new tab (as the document says); desktop uses the system browser.
6. **The one network loop.** The core reads the intent only while the sheet is
   open and the payer is waiting, with jittered spacing and a 3 minute budget,
   and stops when the payer closes the sheet. The host application forbids
   timers that use the network; nothing starts at launch or in the background.

## Consequences

- Good: no browser, cookie or page on mobile; one set of rules (number,
  operators, wording, outcomes) in Rust for every host; the fleet is switched
  by a Helm value, not an app release.
- Good: the sheet needs only the publishable key and the session's client
  secret, the same two values the hosted page uses. No merchant key reaches the
  device.
- Bad: Orange Money (redirect flow) is not payable natively until vpay offers
  it as a push rail. This is a server decision, not an SDK one.
- Bad: the wait is repeated reads, not a push. vpay has no stream a client can
  subscribe to (no SSE, WebSocket or long-poll route exists today). A
  client-secret-authorised stream on the payment intent would cut the payer's
  data use; it is a separate server change.
- Bad: the Kotlin and Swift sheets, and desktop's loopback return, are not
  driven on a device in this change. See `schemas/sdk-parity.md`.

## Not decided here

- Desktop's loopback server and redirect (the owner's "server + web + redirect").
- A status stream for clients (SSE or WebSocket) on the browser surface.
- A WebAssembly build of the core for the web host.

## Amendment (2026-12): the sheet is paged and drawn with Compose and SwiftUI

The product owner rejected the first sheet: one form, plain views, no icons.
What changes, and what does not:

- The core now emits one page per decision: choose a method, one page per field
  of that method, a review, the wait and the result (`core/src/wizard.rs`). All
  validation and wording stay in Rust; the field kinds are `phone`, `text`,
  `email`, `card_number`, `expiry` and `cvc`.
- Android draws with Jetpack Compose and Material 3 Expressive, iOS with
  SwiftUI. Neither owns logic. The seed colour comes from the app's `theme`,
  then the deployment's `branding.primary_color`.
- vpay serves the method icons: each rail of a browser session carries an
  `icon_url`, a default PNG vpay serves itself or the operator's override
  (`checkout.rail_icons`). The plugin bundles none.
- Unchanged: the config document, `presentation.mobile`, the bounded reads, the
  outcome contract and the no-secret-in-logs rule.
- Cost: the Android library now needs Kotlin 2 and pins a Compose pre-release
  (`material3:1.5.0-alpha16`), because the Expressive APIs are public only
  there while the apps this serves are on AGP 8.x and `compileSdk` 36.

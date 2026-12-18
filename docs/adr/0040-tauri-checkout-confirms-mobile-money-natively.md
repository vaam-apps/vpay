# 0040. The Tauri checkout confirms mobile money natively on Android and iOS, with no browser

- Status: Proposed
- Date: 2026-12-16
- Deciders: the maintainer (this ADR is not accepted until they accept it)
- Supersedes, in part: ADR 0023 ("A Tauri v2 checkout plugin: one state machine, three hosts"), its decision D5 for Android and iOS only

## Decision

1. On **Android and iOS** the plugin draws a native sheet. The Rust core (`.../tauri-plugin-vpay-checkout/core`) reads the session, validates the number, confirms on the chosen push rail and follows the intent to the end. Kotlin and Swift only draw its views.
2. The sheet adapts to the deployment's public document `GET {checkout}/.well-known/vpay-checkout`, cached 24 hours, never blocking a payment ([fields](0040-presentation.md)).
3. **The deployment sets the presentation**: `presentation.mobile` (`native` | `in_app`, default `native`) and `presentation.web` (`popup` | `new_tab`, default `popup`), from Helm `checkout.config.presentation`. The app's `presentation` option only picks sheet or full screen.
4. A **redirect rail** (Orange Money today) is listed as unsupported and never opens a browser; a deployment that needs it sets `presentation.mobile: in_app`.
5. Web (pop-up or new tab) and desktop (system browser) are unchanged.
6. **The one network loop.** The core reads the intent only while the payer waits, with jittered spacing and a 3 minute budget, and stops when the sheet closes.

More: [context](0040-context-and-consequences.md), [consequences](0040-consequences.md), [the 2026-12 amendment](0040-amendment.md).

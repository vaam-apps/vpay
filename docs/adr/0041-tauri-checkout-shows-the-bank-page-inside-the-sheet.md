# 0041. The Tauri checkout shows the bank's 3-D Secure page inside the sheet

- Status: Proposed
- Date: 2026-12-17
- Deciders: the maintainer (this ADR is not accepted until they accept it)
- Supersedes, in part: ADR 0023 D5, for the 3-D Secure bank page on Android and iOS only

## Context and problem statement

ADR 0023 D5 keeps every payment page out of a web view: the payer's browser
shows it, so the app that embeds the plugin cannot read it. ADR 0040 made the
mobile sheet native. A card that the bank asks to confirm (3-D Secure) still
needs the bank's own page. The owner's request: that page opens in an in-app
browser inside the sheet, never in an external browser.

## Decision

On Android and iOS the sheet shows the bank's page in a web view inside the
sheet. It is the only web view in the payment path.

1. The Rust core decides every navigation (`core/src/bank.rs`, `BankGate`).
   It allows the bank's origin and the origins the bank redirects to. It ends
   the page at the return URL and reads the payment. It refuses everything
   else: another origin, `http` when `https` was given, `javascript:`,
   `data:`, `intent:`, look-alike hosts. A refused URL never opens and never
   goes to the system browser.
2. Kotlin and Swift carry the same rules, because a web view asks
   synchronously. One table of cases, `core/tests/bank_gate.json`, is run by
   the Rust and Android tests.
3. The page has no script interface. File, content and DOM storage access,
   geolocation, camera, microphone, mixed content, new windows, downloads and
   third-party cookies are off. iOS uses a non-persistent data store. Android
   clears the page's cookies when it closes.
4. Everything else in ADR 0023 D5 stands: the hosted page opens in a browser,
   and desktop and web are unchanged.

## Consequences

- Bad: the one-time code the payer types into the bank's page now lives in the
  app's process. The embedding app could reach it; a Custom Tab or
  `SFSafariViewController` page it could not. The gate limits where the page
  can go, not who can read it.
- Bad: Android's cookie jar is shared with the host's web view, so cleanup is
  best effort.
- Bad: Kotlin, Swift and Rust hold the same rules, kept together only by the
  shared table. The Swift copy has no test yet.
- Good: the payer never leaves the sheet, and the result returns by itself.

## Alternatives considered

- **Custom Tabs and `SFSafariViewController`.** They keep the page out of the
  app's process, but they leave the sheet, give the app no way to see the
  return URL except a deep link, and cannot show the sheet's own bar and note.
  The owner chose the in-app page.
- **Leave a redirect `unavailable`.** Safe, and no card payment that needs a
  bank check completes.

# 0041. The Tauri checkout shows the bank's 3-D Secure page inside the sheet

- Status: Accepted (by the maintainer, 2026-12-18)
- Date: 2026-12-17
- Deciders: the maintainer
- Supersedes, in part: ADR 0023 D5, for the 3-D Secure bank page on Android and iOS only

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

More: [consequences and alternatives](0041-consequences-and-alternatives.md).

# The bank's page (3-D Secure)

When a card needs the bank's check, the confirm answers `next_action.redirect_to_url` with the bank's `url` and a
`return_url`. The sheet opens it in a web view **inside the sheet**, never an external browser
([ADR 0041](../../../../docs/adr/0041-tauri-checkout-shows-the-bank-page-inside-the-sheet.md)). It is the only web view in the
payment path. A bar shows a lock, the bank's host and path, and reload.

The core (`core/src/bank.rs`, `BankGate`) decides every navigation:

- **allow**: the bank's origin, an origin the bank redirects (3xx) to, and a frame on the page's scheme.
- **done**: the return URL (same origin and path, any query). The page closes and the core reads the payment.
- **refuse**: everything else (another origin, `http` when `https` was given, `javascript:`, `data:`, `intent:`, a look-alike host, a user name in the URL). Never opened, never sent to the system browser.

Any other redirect ends `unavailable`. `BankGate.kt` and `VpayBankGate.swift` carry the same rules; `core/tests/bank_gate.json` holds shared test cases.

JavaScript and first-party cookies are on. Third-party cookies, DOM storage, file access, geolocation, camera,
microphone, mixed content, new windows, downloads and file choosers are off. The page has no script interface. Android
clears its cookies on close; iOS uses a non-persistent store. Back goes back in the page first. The page runs in the app's process, so the embedding app could reach the code the payer types.

Back to [the sheet](../NATIVE.md).

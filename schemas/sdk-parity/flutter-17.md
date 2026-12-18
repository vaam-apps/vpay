# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (17/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| The test-mode banner renders on every session screen when `!livemode`, and only then | ✅ `shows the test-mode banner when the session is not livemode`, `shows no test-mode banner when the session is livemode` |
| No countdown timer on the outcome screen — one button, no timer widget | ✅ `an already-succeeded session renders the outcome screen with no countdown control` |
| The accessible live region is mounted on the very first frame and never unmounted | ✅ `the live region is present on the very first frame` |
| Confirm through `BrowserClient` (`POST .../payment_intents/{id}/confirm`, form-encoded, bracket-nested `payment_method_data`), no rail code in the request-building code | ✅ `POSTs form-encoded key, client_secret, payment_method_data[type] and the nested field` |
| `SheetController` polls with Lane 1's jittered delay after a push confirm, reaching the outcome only after the poll decides (poll-then-outcome) | ✅ `select_rail is skipped for one supported rail; submit confirms, polls with jitter, then completes exactly once` |
| A `flow: "redirect"` rail hands off to the existing `VpayCheckoutPlatform` browser host; the redirect is recorded (`CheckoutRedirecting`) before the host is ever shown | ✅ `records redirecting before the platform host is shown, then resumes waiting/poll on stopUrlReached` |

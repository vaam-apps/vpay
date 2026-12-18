# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (5/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| Stop-URL substitution (`{CHECKOUT_SESSION_ID}`) and matching — scheme+host+port+path, query/fragment ignored (D2) | ✅ `{CHECKOUT_SESSION_ID} is substituted before a URL becomes a stop rule`, `matching is scheme+host+port+path — query and fragment are ignored`, `a different path does not match`, `a different host or scheme does not match`, `an implicit default port matches an explicit one and vice versa`, `a null configured URL yields no stop rule at all` |
| `CheckoutController.preflight` — the intent credential, derived stop URLs, and the embedded refusal (D2) | ✅ `an embedded session is refused here, before any window opens, with a typed error`, `a hosted session buys the intent id, its client_secret, and derives the stop URLs from the session`, `a bad or expired link — the uniform 404 — fails the pre-flight with the same typed error` |
| `VpayCheckout.start` — the whole flow (parse, pre-flight, open, watch, resolve), end to end | ✅ `a reached stop URL resolves through the poll, not off the URL`, `a dismissal with a still-processing intent resolves to pending`, `never calls the platform host at all`, `is refused without any network call` |

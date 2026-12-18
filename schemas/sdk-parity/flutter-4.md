# The Flutter checkout plugin — `sdks/flutter/vpay_checkout_flutter` (4/18)

| Capability | `sdks/flutter/vpay_checkout_flutter` |
| --- | --- |
| Error factories never echo a value they were not handed a fixed string for | ✅ `connection() carries no code and a fixed message`, `unexpectedResponse(status) carries the status and nothing else`, `embeddedSessionNotSupported names the session id and the reason` |
| **D1 — the outcome is never read off a URL** (the property this plugin exists for) | ✅ `reaching success_url with an intent that is processing yields pending, not succeeded`, `reaching success_url with an intent that has actually succeeded reports succeeded`, `resolveAfterStopUrlReached takes no URL argument at all — the signature itself is the proof` |
| **D4 — dismissal polls before it reports** | ✅ `a dismissal with a succeeded intent reports succeeded, not canceled`, `a dismissal with an intent still in flight after the short poll reports pending, not canceled`, `a dismissal with a genuinely canceled intent reports canceled` |
| `resolve` — the failed/unresolved mapping a reached stop URL and a dismissal share | ✅ `requires_payment_method with a last_payment_error reports failed with the rail code`, `a poll that itself errors resolves unresolved with the typed error`, `a succeeded intent with a different id is unresolved, never succeeded` |

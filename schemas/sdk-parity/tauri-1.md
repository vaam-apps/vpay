# The Tauri checkout plugin — `sdks/tauri/tauri-plugin-vpay-checkout` (1/19)

| Capability | `sdks/tauri/tauri-plugin-vpay-checkout` |
| --- | --- |
| Constructor validation — the base URL is validated, not trusted, and D6's insecure opt-in is named rather than inferred | ✅ `a non-https baseUrl is refused by the constructor unless the opt-in is named`, `a blank publishable key or base URL is refused by the constructor` |
| The session URL is parsed before anything else, and never echoed back | ✅ `is refused without any network call`, `an empty fragment is refused too, and the URL is never echoed back`, `invalidSessionUrlError names the parameter and never echoes the URL` |
| One pre-flight read buys the intent id, its own credential and the stop rules; the embedded refusal happens before any window opens (D2) | ✅ `a hosted session buys the intent id, its client_secret, and derives the stop URLs from the session`, `the polling credential is the intent's client_secret, never the session's`, `an embedded session is refused here, before any window opens, with a typed error`, `never calls the host at all`, `a bad or expired link — the uniform 404 — fails the pre-flight with the same typed error`, `a session with neither success_url nor cancel_url yields no stop rules at all` |

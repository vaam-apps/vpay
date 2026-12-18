# Diagnostics and redaction (2/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| A checkout session's `client_secret` — **and the `url` fragment carrying the same value** — are redacted from diagnostic output | ✅ `a_checkout_sessions_debug_output_never_contains_its_client_secret_or_its_url_fragment`, `a_checkout_session_without_a_secret_or_a_fragment_renders_no_redaction_marker` | ✅ `redacts a checkout session's client_secret from util.inspect, and leaves JSON faithful`, `redacts a list item's url fragment too, though it has no client_secret to redact`, `leaves a session whose url has no fragment untouched` |
| Public option types are safe under `exactOptionalPropertyTypes` | ⛔ 2026-09-03 — not applicable to Rust and recorded as such rather than left blank: `Option<T>` has no equivalent hazard, so there is nothing here to build or to test. Owner: n/a | ✅ `accepts an explicitly undefined value for every optional property` |

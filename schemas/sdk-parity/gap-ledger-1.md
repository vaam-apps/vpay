# Gap ledger (1/6)

| Gap | Where | Found | Owner |
| --- | --- | --- | --- |
| No automatic retry policy (5xx, timeout, backoff); a refusal is never retried | both | 2026-09-03 | SDK maintainers |
| A repeated trailing slash on `base_url` is unproven, and the two differ | both | 2026-09-03 | SDK maintainers |
| No test makes a request timeout fire | `sdks/rust` | 2026-09-03 | SDK maintainers |
| No TLS trust-root control, and no TLS test | `sdks/nodejs` | 2026-09-03 | SDK maintainers |
| `events.retrieve` is served and neither SDK calls it | both | 2026-09-03 | SDK maintainers |
| `request-id` is not surfaced | both | 2026-09-03 | SDK maintainers |
| `stripe-should-retry` is not read | both | 2026-09-03 | SDK maintainers |
| `client_secret` is not redacted from `PaymentIntent` diagnostics | `sdks/nodejs` | 2026-09-03 | SDK maintainers |
| `exactOptionalPropertyTypes` has no Rust analogue | `sdks/rust` | 2026-09-03 | n/a |
| A verified-but-undecodable body is not a distinct error | `sdks/nodejs` | 2026-09-03 | SDK maintainers |
| No `async-stripe` sealing transport (three rows) | `sdks/rust` | 2026-09-03 | SDK maintainers |
| The browser package has never run against a live stack | `sdks/stripe-js` | 2026-09-03 | SDK maintainers |
| The popup surface has never been driven by a real browser | `sdks/stripe-js` | 2026-09-06 | SDK maintainers |
| Checkout Sessions have never run against a live stack | both | 2026-09-04 | SDK maintainers |
| `account_holders.retrieve` has never run against a live stack | both | 2026-09-05 | SDK maintainers |

# Interoperability with the official Stripe SDK (2/2)

| Capability | `sdks/rust` | `sdks/nodejs` |
| --- | --- | --- |
| A retried write is re-sealed with the same `Idempotency-Key` and a new message, and a refusal reaches the caller once, as a Stripe error | ⛔ 2026-09-03 — no `httpClient` exists to retry through. Owner: SDK maintainers | ✅ `re-seals a retried write with the same Idempotency-Key and a new message`, `surfaces a refused key once, as StripeAuthenticationError, even with stripe-node's default retries on`, `surfaces an answer sealed under another key once, as StripeAPIError, with retries on` |

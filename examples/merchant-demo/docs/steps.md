# The six steps

1. **A signed read.** A COSE_Sign1 request under the demo merchant's key; the answer is signed by vpay and opened under the pinned response keys.
2. **A bearer token buys nothing.** The same path with `Authorization: Bearer` and no signature is refused.
3. **The `401`.** The same `/v1` path unsigned gets vpay's coarse `401`, so the boundary is visibly real.
4. **The outcome table**: [six payments](outcomes.md).
5. **One hosted and one embedded Checkout Session**, read back and printed as a merchant would use them. This program has no browser, so it stops there.
6. **`GET /v1/account_holders`**: the three-way answer of a name lookup.

Steps 2 and 3 depend on `auth.methods` ([ADR-0037](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0037-authentication-methods-are-deployment-configuration.md)). The demo
stack runs keypair-only (`[keypair, hmac_webhooks]`, written into `.e2e/application-demo.yml`), where a bearer token is not a
credential. A deployment that also permits `machine_tokens` (what an absent `auth.methods` means) answers both from the
token path, and these two steps fail saying so.

Back to the [demo](../README.md).

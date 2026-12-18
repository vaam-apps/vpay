# The browser surface — `@vaam-apps/vpay-stripe-js` (10/10)

| Capability | `sdks/stripe-js` |
| --- | --- |
| Exercised against a running vpay | ⛔ 2026-09-03 — every server in this package's suite is `src/testing/browser-stub.ts`. The `/v1/browser` routes are proven server-side by `backends/tests/integration/tests/browser_checkout.rs`, and `examples/checkout-browser` vendors the built package, but no test drives this package against a live stack. Still true on 2026-09-04 for the Checkout rows added that day: `initEmbeddedCheckout` runs against a real `iframe` in jsdom and `retrieveCheckoutSession` against the `node:http` stub, and the checkout app and its browser route are lanes 3 and 1 of the same step. Owner: SDK maintainers |

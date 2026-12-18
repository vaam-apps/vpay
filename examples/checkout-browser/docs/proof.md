# Files, and what is proven

## Proven

- `frontends/tests/e2e/cypress/e2e/checkout.cy.ts` drives this page (served by `serve.mjs`) against the real compose stack. It passes locally and runs in the CI `e2e` job; it has not yet been seen green in a GitHub Actions run ([browser-checkout](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/browser-checkout.md)).
- A tester confirmed seven successful MTN sandbox payments on 2026-09-15; the [live-sandbox runbook](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/live-sandbox-test.md) records this example's use that day. That evidence is separate from the compose tests and establishes no production payment.

## Not proven

- This page is **push-only** (decision D4): `confirmPayment` and redirect rails are not exercised here.
- Both rails in the compose tests are WireMock stubs. No real money moved.

## Files

- `index.html`: the page (error region, status summary `dl#summary` with `data-status` on `dd#status`, MSISDN form).
- `checkout.js`: all the logic (`loadStripe`, `retrievePaymentIntent`, `confirmMobileMoneyPayment`, `waitForPaymentIntent`), plain ESM importing `./dist/stripe-js/index.js`.
- `serve.mjs`: a zero-dependency static server for this directory.
- `mint.mjs`: the "merchant server" half, plain JavaScript like `merchant-node` (no build step; `PaymentIntent.client_secret?` is typed, so it is not working around a typing gap).
- `dist/stripe-js/`: generated and gitignored, a copy of `sdks/stripe-js/dist/`.

Back to the [example](../README.md).

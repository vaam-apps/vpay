# Run it against the demo stack

1. `cargo xtask demo`: boots the compose stack and registers the `shop-merchant` keypair `mint.mjs` needs. Leave it running.
2. `cargo xtask build-checkout-browser`: builds `@vaam-apps/vpay-stripe-js` and vendors `dist/` into the gitignored `dist/stripe-js/`.
3. `pnpm install`, once.
4. `node examples/checkout-browser/mint.mjs`: mints a 50.00 EUR `mtn_momo` intent through `shop-merchant` (the tenant the demo dashboard is bound to, so you can find the payment there) and prints `http://localhost:4180/?pk=...&client_secret=...&api=http://localhost:8080`. To mint as the other merchant set `VPAY_MERCHANT_CLIENT_ID`, `VPAY_MERCHANT_PRIVATE_KEY_PATH` and `CHECKOUT_PUBLISHABLE_KEY` together.
5. `node examples/checkout-browser/serve.mjs`, in a second terminal: serves this directory on `:4180`.
6. Open the URL. It shows `requires_payment_method` and an MSISDN form.
7. Enter the MTN sandbox number from [merchant-demo](../../merchant-demo/docs/outcomes.md) (it selects the WireMock scenario `mtn-e2e-poll`: `PENDING` once, then `SUCCESSFUL`) and submit. The page shows "waiting…" and, once `vpay-worker` settles the charge, `succeeded`.

`cargo xtask demo-down` tears down. If the ports are taken, run `VPAY_DEMO_PORT=18084 cargo xtask demo` and `VPAY_BASE_URL=http://localhost:18084 node mint.mjs`.

Back to the [example](../README.md).

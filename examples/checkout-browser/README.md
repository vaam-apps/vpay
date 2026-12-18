# `examples/checkout-browser`

A plain HTML and JavaScript payer page on [`@vaam-apps/vpay-stripe-js`](../../sdks/stripe-js/), with no framework or
bundler. It reads a publishable key and a payment intent's `client_secret` from its own URL, confirms an MTN MoMo push,
and polls until the intent settles.

It is Stripe's server/browser split: a merchant **server** creates the PaymentIntent with a credential a browser must
never hold, and renders `pk` + `client_secret` into the page. `mint.mjs` plays the merchant server here.

- [Run it against the demo stack](docs/run.md)
- [Files, and what is proven](docs/proof.md)

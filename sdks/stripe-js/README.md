# `@vaam-apps/vpay-stripe-js`

A Stripe.js-shaped browser client for vpay's payer surface. Zero runtime dependencies, ESM, TypeScript strict.

```bash
pnpm add @vaam-apps/vpay-stripe-js
```

Inside this workspace it is a `workspace:*` dependency, built with `pnpm --filter @vaam-apps/vpay-stripe-js build`.

The integration is Stripe's own: the **server** creates the PaymentIntent with the merchant SDK and renders the
publishable key and `client_secret` into the page. The **browser** never holds a merchant API key.

## Pages

- [Confirm a payment](docs/confirm.md) and [redirect rails](docs/redirect.md)
- [Embedded checkout](docs/embedded.md)
- [The frame and its messages](docs/frame.md), [Referrer-Policy](docs/referrer.md)
- [The popup](docs/popup.md)
- [Checkout sessions](docs/sessions.md)
- [Errors](docs/errors.md) and [what rejects](docs/rejects.md)

What each SDK supports: [parity](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/sdks/parity.md). The guide for people is at
[vpay-oss.vaam.store](https://vpay-oss.vaam.store).

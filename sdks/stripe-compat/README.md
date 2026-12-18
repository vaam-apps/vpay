# @vaam-apps/vpay-stripe-compat

The **official `stripe` package**, driven against a **real vpay stack**, asserting that a merchant's existing Stripe
integration works once [`createStripeHttpClient`](../nodejs/) is plugged into `config.httpClient`.

It is a conformance suite, not a library: it ships nothing and is `private: true`.

```bash
VPAY_DEMO_PORT=18080 cargo xtask stripe-compat
```

That recipe generates the demo merchant's seed, vpay's response keys and the overlay, brings up Postgres, both WireMock
rails, the WireMock webhook receiver, `vpay-server` and `vpay-worker`, waits for `/healthz` and runs the suite.
`cargo xtask demo-down` tears it down. The worker drives a confirmed intent to `succeeded`, and the receiver records the
delivery the suite hands to `stripe`, so neither is optional.

- [Run it against a running stack](docs/run.md)
- [What each test file covers](docs/layout.md)

See also [why it cannot skip and why out of process](docs/design.md).

## What it does not prove

Full list under "Status" in [stripe-sdk-compat](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/stripe-sdk-compat.md). In short: both the rail and the receiver
are WireMock hosts (MTN never called, no money moved); the `stripe-should-retry: true` direction cannot be staged without a
test double; `stripe.events.list()` against `/v1/events` is untested; nothing pins vpay against a future `stripe` release.

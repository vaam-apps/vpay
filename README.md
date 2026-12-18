<!-- The page opens with inline HTML (the hero card), so there is no H1 line
     and the file starts with a picture. Both are intentional. -->
<!-- markdownlint-disable MD033 MD041 -->
<p>
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)"
          srcset="docs/brand/hero-narrow-dark.svg">
  <source media="(max-width: 600px) and (prefers-color-scheme: light)"
          srcset="docs/brand/hero-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)"
          srcset="docs/brand/hero-dark.svg">
  <img alt="vpay: a provider-agnostic payment gateway for Central Africa, with a
       Stripe-shaped API. Three rails, Ed25519 signed messages, two merchant
       SDKs, Apache-2.0."
       src="docs/brand/hero-light.svg" width="100%">
</picture>
</p>

vpay is a payment gateway with a Stripe-shaped API for Central Africa. MTN MoMo,
Orange Money and Notch Pay plug in as adapters. Every request is a signed
message (COSE_Sign1, Ed25519), with no API key. It is in live testing.

Try it: `cargo xtask install && cargo xtask demo`
([get started](docs/get-started.md)).

<p>
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)"
          srcset="docs/brand/arch-narrow-dark.svg">
  <source media="(max-width: 600px) and (prefers-color-scheme: light)"
          srcset="docs/brand/arch-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)"
          srcset="docs/brand/arch-dark.svg">
  <img alt="Figure 1. A merchant backend with SDKs, the checkout page and the
       dashboard send signed messages to vpay-server, which holds a serve
       process and a worker process and talks SQL to PostgreSQL. Below it,
       the provider port connects three adapter crates: MTN MoMo (push),
       Orange Money (redirect) and Notch Pay (push)."
       src="docs/brand/arch-light.svg" width="100%">
</picture>
</p>

<p>
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)"
          srcset="docs/brand/flow-narrow-dark.svg">
  <source media="(max-width: 600px) and (prefers-color-scheme: light)"
          srcset="docs/brand/flow-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)"
          srcset="docs/brand/flow-dark.svg">
  <img alt="Figure 2. How a payment settles, in ten steps. The merchant creates
       and confirms an intent. vpay commits the charge, then submits it to
       the rail. A callback only brings the next poll forward. The worker
       reads the status, one transaction settles, and a signed webhook tells
       the merchant."
       src="docs/brand/flow-light.svg" width="100%">
</picture>
</p>

- [Get started](docs/get-started.md) · [Signed requests](docs/authentication.md) ·
  [Rails compared](docs/rail-matrix.md) · [Status](docs/status.md)
- [Architecture](docs/architecture/README.md) · [Payments](docs/payments.md) ·
  [Rails](docs/rails.md) · [API](docs/api/README.md) · [All docs](docs/README.md)
- [Contributing](CONTRIBUTING.md) · [Roadmap](ROADMAP.md) · Apache-2.0
  ([LICENSE](LICENSE))

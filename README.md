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

vpay is a payment gateway with a Stripe-shaped API. MTN MoMo and Orange Money
are the first two adapters; Notch Pay is a third. Neither is the architecture.

vpay is in live testing, not generally available. Merchants integrate it the
way they integrate Stripe: the same object model, the same idempotency rules
and the same webhook signatures. Underneath, it talks to mobile-money rails.

Authentication is where vpay differs from Stripe. `/v1` accepts no API key and
no token. Every request is a signed message (COSE_Sign1, Ed25519), and vpay
signs every answer.

[`schemas/not-implemented.md`](schemas/not-implemented.md) lists what is not
built yet. The build fails when that list and the code disagree.

## Install

You need Docker with Compose v2.24 or later, the Rust toolchain that
`rust-toolchain.toml` pins, `cargo xtask`, `jq`, `curl` and `openssl`. You need
`pnpm` only to work on the web packages.

```bash
cargo xtask install          # toolchains + pnpm deps
cargo xtask up               # Postgres + a WireMock host per rail
```

`cargo xtask jobs` lists every task.

## Use it

To run a whole payment on your machine, run:

```bash
cargo xtask demo
```

It starts the server, the worker, the checkout page, a demo shop and the
dashboard, with a WireMock stub for each rail. Then it walks payments on both
rails to every outcome each rail documents. `cargo xtask demo-down` removes the
stack.

Before you open a pull request, run `cargo xtask ci`. It runs CI's self-checks and
its `rust`, `web` and supply-chain steps, in CI's order.

## How it works

One server binary, one database, one port that every rail plugs into. The core
reads what an adapter declares and never reads the rail's name.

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

vpay writes first and calls the network second. Only the status read moves
money. A callback carries identifiers and never a status.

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

Rails differ in how the payer acts. They agree on the rules.

<p>
<picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)"
          srcset="docs/brand/matrix-narrow-dark.svg">
  <source media="(max-width: 600px) and (prefers-color-scheme: light)"
          srcset="docs/brand/matrix-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)"
          srcset="docs/brand/matrix-dark.svg">
  <img alt="Table 1. MTN MoMo and Notch Pay are push rails: status processing
       after confirm, and the payer can act before vpay writes. Orange Money
       is a redirect rail: status requires_action, and the payer cannot. For
       all three, a callback moves no money, the status read is the truth,
       one conformance suite applies and webhooks use the Stripe scheme.
       Refunds are built for MTN MoMo only."
       src="docs/brand/matrix-light.svg" width="100%">
</picture>
</p>

- [Architecture](docs/architecture/README.md): the parts, the context and the
  decisions.
- [How a payment works](docs/payments.md) and
  [how a rail plugs in](docs/rails.md).
- [Documentation index](docs/README.md): which page answers which question.
- [API](docs/api/README.md): the HTTP surfaces.
- [SDK parity](schemas/sdk-parity.md): what each merchant SDK supports.
- [Roadmap](ROADMAP.md): what is not built yet, and the open decisions.
- The guide for people, one release at a time:
  [vpay-oss.vaam.store](https://vpay-oss.vaam.store)
  ([vaam-apps/vpay-docs](https://github.com/vaam-apps/vpay-docs)).

## Contributing · Security · License

- [CONTRIBUTING.md](CONTRIBUTING.md): the smallest safe first change, and the
  rules that always apply. [AGENTS.md](AGENTS.md) adds the rules for coding
  agents.
- Apache-2.0. See [LICENSE](LICENSE). That file holds the Apache-2.0 notice and
  a link to the full text, not the full text itself, so GitHub's licence
  detector shows "Other".

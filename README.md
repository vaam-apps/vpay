<!-- The header below is deliberately centered, so the H1 is not the first
     line and the file opens with inline HTML. Both are intentional. -->
<!-- markdownlint-disable MD033 MD041 -->
<div align="center">

# vpay

**A provider-agnostic payment gateway for Central Africa, with a Stripe-shaped API.**

MTN MoMo and Orange Money are the first two adapters. Neither is the architecture.

</div>

---

vpay is in live testing, not generally available. Merchants integrate it the
way they integrate Stripe: the same object model, the same idempotency rules
and the same webhook signatures. Underneath, it talks to mobile-money rails.

Authentication is where vpay differs from Stripe. `/v1` accepts no API key and
no token. Every request is a signed message (COSE_Sign1, Ed25519), and vpay
signs every answer.

[`schemas/not-implemented.md`](schemas/not-implemented.md) lists what is not
built yet. The build fails
when that list and the code disagree.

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
- Apache-2.0. See [LICENSE](LICENSE).

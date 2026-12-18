# Get started

You need Docker with Compose v2.24 or later, the Rust toolchain that
`rust-toolchain.toml` pins, `jq`, `curl` and `openssl`. Add `pnpm` only to work
on the web packages.

```bash
cargo xtask install   # toolchains + pnpm deps
cargo xtask up        # Postgres + a WireMock host per rail
cargo xtask demo      # server, worker, checkout, demo shop, dashboard
cargo xtask demo-down # remove the stack
```

`cargo xtask jobs` lists every task.

The demo walks payments on both original rails to every outcome each rail
documents. Each rail runs against a WireMock stub.

Before you open a pull request, run `cargo xtask ci`. It runs CI's
self-checks and its `rust`, `web` and supply-chain steps, in CI's order. See
[the checks](checks.md).

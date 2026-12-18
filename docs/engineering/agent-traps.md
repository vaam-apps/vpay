# Toolchain and schema traps

- `rust-toolchain.toml` pins `1.98.0`, the version `backends/Dockerfile` builds with; CI reads the pin from the file. The musl target needs `rustup target add x86_64-unknown-linux-musl`.
- Cypress needs `pnpm exec cypress install` on a network that reaches its CDN; `CYPRESS_INSTALL_BINARY=0` skips it.
- `clippy.toml` exempts tests from the `unwrap`/`expect`/`panic` deny. If clippy complains about `expect` in a test, you are outside a `#[cfg(test)]` module.

## `schemas/vpay.cstack` is in the build

A syntax error in it is a `cargo build` failure: `cargo xtask check-schema` verifies the syntax, and `vpay-db`'s private
`mod schema` compiles it.

- The CLI and the library stay on one version: the xtask jobs' `cratestack_version` and `Cargo.toml`'s `cratestack = "=0.20.4"` (with `cratestack-cose`, `cratestack-core` and `vpay-db`'s `cratestack-codec-json`). Bump them together.
- The generated module is private to `vpay-db` on purpose. `cargo xtask verify-repositories` fails if `mod schema` is made `pub` or re-exported, because the macro creates it in no source file and nothing else would object.
- A new `model` must match the live table. `postgres_smoke.rs`'s drift test pins the exact gap.
- See `docs/reference/vpay-db/cratestack.md`. `vpay-db.md`'s "CrateStack" heading is a pointer to it and stays, because four doc comments in `backends/crates/vpay-db/src/` link to `vpay-db.md#cratestack`.

Back to the [agent page](../engineering-rules.agent.md).

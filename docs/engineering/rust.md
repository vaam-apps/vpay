# Rust conventions

- Edition 2024, resolver 3. MSRV in `Cargo.toml`; toolchain pinned in `rust-toolchain.toml`.
- `unwrap`, `expect`, `panic`, `todo`, `unimplemented` and float arithmetic are denied in production code; tests are exempt via `clippy.toml`. `unsafe` is forbidden. ([ADR-0007](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0007-lint-policy.md))
- Errors are typed at the leaves, composed per layer, classified once ([ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0011-error-modelling.md), [errors](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/errors.md)). Status, retry policy, log severity and exit code derive from `Category`, never from a call site. `cargo xtask verify-errors` fails on a `pub` `…Error`/`…Rejection` in `backends/crates` with no `impl Classify`, or a library crate listing `anyhow` under `[dependencies]`.
- TLS is rustls only. `openssl`, `openssl-sys` and `native-tls` are banned in `deny.toml`; a dependency that needs them needs a new ADR.
- Doc comments on every public item, explaining _why_. An example in one is compiled and run by `cargo xtask test-doc` (`cargo nextest` runs no doctests). Do not use `ignore` or `no_run` to make one compile: use `text` if it is not Rust, otherwise make it real.
- Reasoning goes in `docs/reference/<crate>.md`, not an 80-line module header: one paragraph of what and why plus a link. `# Errors`, `# Panics` and `# Examples` stay in the source.

Back to the [rules](../engineering-rules.md).

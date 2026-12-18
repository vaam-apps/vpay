# Install the Rust SDK

Inside this workspace it is a member crate: `vpay-sdk = { path = "sdks/rust" }`. From outside, as a git dependency (the crate
is `publish = false`):

```toml
vpay-sdk = { git = "https://github.com/vaam-apps/vpay", tag = "vX.Y.Z" }
```

The SDK is on CrateStack `=0.20.4`, and every `cratestack-*` crate requires its siblings exactly, so a workspace that also
uses CrateStack must match or its lock holds two trees.

```bash
cargo nextest run -p vpay-sdk    # or: cargo xtask test-sdk-rust
```

It needs a `tokio` runtime and the Rust in `rust-toolchain.toml`.

TLS is rustls with **vendored** roots, never `openssl` ([ADR-0005](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0005-rustls-only.md)).
The crate builds the `ClientConfig` itself (`rustls_client_config` in `src/client.rs`) because `reqwest`'s own builder
panics without a process-wide provider. Because the roots are vendored, a merchant behind a TLS-intercepting proxy with a
private CA is not trusted, and there is no setting for that.

Back to the [SDK](../README.md).

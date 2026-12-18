# @vaam-apps/vpay-sdk

The Node.js merchant SDK for vpay's `/v1` API. Every call is a COSE_Sign1 message signed with your Ed25519 key. Every
answer is opened under vpay's pinned response keys. The signing is the Rust SDK's own, compiled to WebAssembly
(`sdks/rust/wasm`). Requires Node.js `>=22.11.0`.

Install from the registry (the package ships the compiled `.wasm`):

```bash
pnpm add @vaam-apps/vpay-sdk
```

Inside this workspace you need Rust, the `wasm32-unknown-unknown` target and the `wasm-bindgen-cli` version
`Cargo.lock` pins (`cargo xtask wasm-build` says which). Then:

```bash
pnpm --filter @vaam-apps/vpay-sdk build
```

## Pages

- [How a call is signed](docs/signing.md)
- [Usage](docs/usage.md) and [checkout sessions](docs/checkout.md)
- [Configuration](docs/configuration.md) and [`baseUrl` against `audience`](docs/audience.md)
- [Error handling](docs/errors.md)
- [Webhook verification](docs/webhooks.md)
- [`vpay-call.mjs`](docs/vpay-call.md): one signed call from a shell

The wire contract is [signed-transport](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/signed-transport.md). Resource calls and webhooks are in
[merchant-auth](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/merchant-auth.md). What each SDK supports is in [parity](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/sdks/parity.md). The guide for
people is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store).

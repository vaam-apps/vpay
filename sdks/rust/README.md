# vpay-sdk

The Rust merchant SDK for vpay's `/v1` API. Every request is sealed (COSE_Sign1, your Ed25519 key), every answer opened
against the server keys you pinned, and webhooks are verified. No access tokens. The wire contract
is [merchant-auth](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/merchant-auth.md). Its sibling [`sdks/nodejs`](../nodejs) implements the same contract and is held to
**byte-identical** request bodies.

## Install

A member crate in this workspace (`vpay-sdk = { path = "sdks/rust" }`), or a git dependency with a tag. See [install](docs/install.md).

## Pages

- [Usage](docs/usage.md), [confirm](docs/confirm.md), [the other calls](docs/calls.md) and [checkout sessions](docs/checkout.md)
- [Configuration](docs/configuration.md) and [reaching vpay by an internal URL](docs/audience.md)
- [Webhook verification](docs/webhooks.md)

The `create_and_confirm` example in [`examples/`](examples) creates and confirms an intent against a real deployment. What each SDK supports: [parity](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/sdks/parity.md).
The guide for people is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store).

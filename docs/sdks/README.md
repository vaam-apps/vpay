# SDKs

[sdk-parity.md](../../schemas/sdk-parity.md) is the cross-SDK capability matrix ([ADR-0015](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0015-sdk-parity.md)): one row per
capability, one column per merchant SDK (`sdks/rust`, `sdks/nodejs`), a `✅` naming the proving tests or a dated `⛔` gap.
Three more tables cover the payer surfaces, each with its own rows: `@vaam-apps/vpay-stripe-js`,
`sdks/flutter/vpay_checkout_flutter` and `sdks/tauri/tauri-plugin-vpay-checkout`. `cargo xtask verify-sdk-parity` checks it
on every `cargo xtask verify`.

The SDKs: [`sdks/rust`](../../sdks/rust/), [`sdks/nodejs`](../../sdks/nodejs/), [`sdks/stripe-js`](../../sdks/stripe-js/). The wire
contract is [merchant-auth](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/merchant-auth.md).

[`sdks/stripe-compat`](../../sdks/stripe-compat/) drives the real `stripe` package against a live stack. It is evidence, not
an SDK, so it has no rows.

The Tauri plugin ([ADR-0023](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0023-tauri-checkout-plugin.md), [tauri-checkout](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/tauri-checkout.md)) opens the hosted
checkout in the payer's own browser from a Tauri v2 app, with a `window.open` fallback outside Tauri. Its `✅` cells cover the Rust crate and guest-JS only; the Kotlin and Swift hosts are dated `⛔` rows.

"Merchant SDKs" in [status](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/status.md) says what is proven against a deployed vpay. The matrix only asks whether the two merchant SDKs agree.

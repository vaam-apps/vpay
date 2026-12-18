# Examples

Runnable merchant-side integrations. No money has moved in any: every rail is a WireMock host
([status](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/status.md)).

- [merchant-demo](merchant-demo/): the one the [demo runbook](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/demo.md) runs (`cargo xtask demo`).
- [merchant-curl](merchant-curl/): the raw HTTP shape over `sdks/nodejs/scripts/vpay-call.mjs`.
- [merchant-node](merchant-node/): the Node SDK.
- [merchant-stripe-node](merchant-stripe-node/): the official `stripe` package over the SDK's sealing `httpClient`.
- [`sdks/rust/examples`](../sdks/rust/examples/): the Rust SDK.
- [webhook-receiver](webhook-receiver/): verifying `Vpay-Signature`.
- [checkout-browser](checkout-browser/): the payer-facing one, on [`@vaam-apps/vpay-stripe-js`](../sdks/stripe-js/).
- [shop](shop/): a merchant site (Next.js). Never yet run against a real vpay.
- [tauri-checkout](tauri-checkout/): the native app on [`tauri-plugin-vpay-checkout`](../sdks/tauri/tauri-plugin-vpay-checkout/).

`merchant-demo`, `merchant-stripe-node` and `checkout-browser` run against the compose stack, by a human or CI.
`tauri-checkout` drove two payments to `succeeded` from a simulator and an emulator; no CI job runs it
([caveats](tauri-checkout/README.md)).

`GET /v1/balance` answers `404 unknown_route`: it is not mounted. `POST /v1/refunds` creates a `pending` refund and
instructs the rail; nothing settles it.

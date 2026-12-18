# What each payment does

- **Create and retrieve.** A real row under the demo merchant's tenant, discarded by `cargo xtask demo-down`. The retrieve proves the create persisted.
- **Confirm.** vpay resolves the adapter, commits the charge row with the reference it will submit under, calls the rail over HTTP, and commits the result before answering ([crash-safety](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/crash-safety.md)). A push rail answers `processing`; a redirect rail answers `requires_action` and the demo prints the `redirect_to_url`. The demo re-reads the intent and requires it to equal the confirm's response (bar `client_secret`, which `confirm` omits).
- **Settlement.** The demo polls `GET /v1/payment_intents/{id}` until the intent leaves its post-confirm status. `vpay-worker` claims the `poll_charge` job committed with the charge, asks the stub, and commits the charge, intent and one event together. The demo asserts the exact `last_payment_error.code` ([failures](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/failures.md)), which shows the adapter's mapping table working.

See [the webhook check](webhook.md). Back to the [demo](../README.md).

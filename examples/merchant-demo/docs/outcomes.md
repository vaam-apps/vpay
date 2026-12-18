# The outcome table

Each row ends in the exact status, `failure_code` and event type shown.

- **MTN, payer approves.** MSISDN `237670000900`. `processing`, then `succeeded`, event `payment_intent.succeeded`.
- **MTN, no balance.** MSISDN `237670000101`. `processing`, then `requires_payment_method`, `insufficient_funds`, `payment_intent.payment_failed`.
- **MTN, prompt expires.** MSISDN `237670000102`. Same, `payer_timeout`.
- **Orange, payer completes the page.** 5000 XAF. `requires_action`, then `succeeded`, `payment_intent.succeeded`.
- **Orange, page expires.** 5001 XAF. `requires_action`, then `requires_payment_method`, `payer_timeout`, `payment_intent.payment_failed`.
- **Orange, rail refuses with no reason.** 5002 XAF. Same, `provider_error`.

There is no `failed` status: a rail failure returns the intent to `requires_payment_method` with `last_payment_error`
([payment-lifecycle](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/payment-lifecycle.md)).

See [how the outcomes are steered](steering.md). Back to the [demo](../README.md).

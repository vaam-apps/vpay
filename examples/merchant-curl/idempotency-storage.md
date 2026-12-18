# What an idempotency key stores

- `2xx` and most `4xx` are stored: a `4xx` is your request's own outcome, and a retry gets it again.
- A validation failure on `POST /v1/payment_intents` releases the key, because what is valid can change: configure the
  currency, retry under the same key, and you get the intent.
- `5xx` is not stored and releases the key, including a confirm's `502`. The retry re-executes, which is safe: the unique index behind "one charge per intent" answers a repeated confirm with `409`.

Back to [idempotency](idempotency.md).

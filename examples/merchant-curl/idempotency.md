# Idempotency

Every `POST` under `/v1` **must** carry an `Idempotency-Key`: `--key 5f0d5e4c-…`. The signature binds it. The server never
defaults one; a `POST` without it is a `400` naming `idempotency_key`, and nothing is created.

The SDKs and the CLI default to a fresh UUIDv4 per call (the CLI prints it to stderr for a retry). Override it (`with_idempotency_key("…")` in Rust, `{ idempotencyKey: "…" }` in Node) when the thing you must not do twice is
bigger than one HTTP call. A key derived from your order id (`order_1234_create`) makes the whole operation idempotent
across restarts and duplicate queue messages. Derive one key per logical operation (`order_1234_create`, `order_1234_confirm`),
never one for both. Keys are scoped to your merchant and kept 24 hours.

## What the server does

- Same key, same body: the stored response replays byte for byte. Nothing is created twice.
- Same key, different body: `400`, `idempotency_key_in_use`. Retrying cannot help.
- Same key, first request running: `400`, `idempotency_key_in_flight`. Retry the same call shortly. Do not take a new key until you know how the first ended: a new key is a new operation.
- Missing or empty: `400`, `param: idempotency_key`.

Branch on `error.code`, not on the status or sentence.

See [what is stored](idempotency-storage.md). Back to [raw HTTP](README.md).

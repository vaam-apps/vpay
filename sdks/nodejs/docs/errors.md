# Error handling

Every error extends `VpayError`. Narrow with `instanceof`.

- `VpayApiError`: a non-2xx from a `/v1` route. Fields `status`, `type`, `code`, `message`, `param`.
- `VpayUnsignedResponseError`: vpay refused the call (unregistered or disabled key, replay, wrong audience: all the same bytes) or a proxy answered. Field `status`. Never retried.
- `VpayUnverifiedResponseError`: the answer claims a seal that does not verify under `serverKeys`. A stale pin after a rotation, or the wrong deployment.
- `VpayUnexpectedResponseError`: a verified answer of an unexpected shape. Fields `status`, `bodyPrefix` (first 500 bytes).
- `VpayTransportError`: DNS, TLS, refused, timeout. Field `cause` (a `TimeoutError` on timeout).
- `VpayConfigError`: misconfiguration, caught at construction where possible.
- `VpayInvalidParamsError`: a parameter refused before sending: an amount outside `0..=2^53-1`, a non-safe integer, `Date` or `Map`, an empty or all-dots path `id`. Fields `param`, `message`.
- `WebhookSignatureError`: `verifyWebhook` rejected a signature.

`VpayApiError` covers every error envelope: `type` is a field, not a subclass. Branch on `code`. Two idempotency errors
share status `400` and type `idempotency_error` and mean opposite things:

- `idempotency_key_in_flight`: the first request has not finished. Wait, then send the same call again with the same key.
- `idempotency_key_in_use`: the key was used with a different body. Retrying cannot help.

Back to the [SDK](../README.md).

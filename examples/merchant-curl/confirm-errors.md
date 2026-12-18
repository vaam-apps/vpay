# Confirm: the other answers

- `409 charge_declined`: the rail decided. The charge is `failed` and the intent carries `last_payment_error`; read its `code` against [failures](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/failures.md). A retry is a **new** PaymentIntent.
- `502 provider_unavailable`: the rail could not be reached and vpay does not know whether it saw the request. The charge is still `submitting`. Retry the same call with the same `Idempotency-Key`.
- `409` "is being resolved with the rail": the charge is live (`submitting`, `submitted`, `pending`, `unresolved`), for example after a `502` retry raced a submit the rail did receive. Do not open a second intent; poll the `GET`.
- `409` "One charge per intent, forever": the charge is terminal (`succeeded`, `failed`). Create a new intent.

Back to [confirm](confirm.md).

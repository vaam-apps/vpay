# Errors

Nothing on the `Stripe` object rejects. Every failure is `{ error: { type, code?, message?, param? } }`: vpay's envelope, or a code this package originates (client).

- `invalid_request_error` / `resource_missing`: the uniform 404 for every credential failure.
- `invalid_request_error` / `invalid_state`: already confirmed. Retry means a new PaymentIntent.
- `invalid_request_error` / `checkout_session_expired`: the session is over (24-hour horizon or expired). `confirmPayment` is refused; a retry needs a new session.
- `invalid_request_error` / `checkout_session_complete`: the session finished and its intent `succeeded`. Read the session and show the outcome.
- `invalid_request_error` / `charge_declined`: the rail refused. The charge is terminal and `last_payment_error` is set; retry means a new PaymentIntent.
- `invalid_request_error` / `invalid_request`: refused before sending: a malformed `clientSecret` (`param: 'clientSecret'`) or unencodable `payment_method_data`.
- `api_error` / `provider_unavailable`: the rail. Retryable.
- `api_error` / `polling_timeout` (client): `waitForPaymentIntent` ran out of budget.
- `api_error` / `redirect_unavailable` (client): a redirect was needed and there is no `window`.
- `api_error` / `unexpected_response` (client): not vpay's envelope, such as a proxy's HTML 502. Carries the status, never the body.
- `api_connection_error`, no code (client): the request never landed.

See [what rejects](rejects.md). Back to the [package](../README.md).

# Redirect rails

`confirmPayment` follows Stripe.js. When the rail answers `next_action.redirect_to_url` and `redirect` is not
`'if_required'`, the browser goes to the URL and **the returned promise never settles**, so no "payment failed" state paints
during the unload. Pass `redirect: 'if_required'` to get the intent back and render the hand-off yourself. With no
`window` the result is `{ error: { type: 'api_error', code: 'redirect_unavailable' } }`.

**vpay appends nothing to your `return_url`** (D3): Stripe's `payment_intent`, `payment_intent_client_secret` and
`redirect_status` parameters are absent. Carry your own state (the `client_secret` or your order id in the `return_url`),
then call `retrievePaymentIntent`. Never infer the outcome from the payer coming back.

Back to the [package](../README.md).

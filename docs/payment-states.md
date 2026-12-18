# PaymentIntent states

![PaymentIntent states](figures/states.svg)

- A timer never fails a payment: one pending at minute 15 can succeed at hour 30.
- Only a failure the rail reports fails a payment. The intent returns to `requires_payment_method` with `last_payment_error` set. That is final in practice, because an intent has only one charge.
- `canceled` is reachable only before the rail has the request.
- Money is integer minor units. XAF has no decimals: `5000` is 5,000 FCFA.
- A retry is a new PaymentIntent, never a second charge on the same one.
- [schemas/not-implemented.md](../schemas/not-implemented.md) lists what is not built yet.

Back to [how a payment works](payments.md).

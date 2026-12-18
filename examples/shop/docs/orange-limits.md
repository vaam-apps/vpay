# Orange: what the rail cannot express

- `payer_declined`: Cancel arrives as `EXPIRED`, so as `payer_timeout`. See `237670000103` on MTN.
- `insufficient_funds`: Orange documents `INITIATED`, `PENDING`, `SUCCESS`, `EXPIRED`, `FAILED` and no sub-reason for `FAILED`.
- `invalid_payer`: the number never reaches vpay on a redirect rail.
- `provider_unavailable`: on Orange that is a transport failure, retried by the poll ladder for hours, not a status.

`cancelled` is reachable from no number: it is not a rail outcome. The order becomes `cancelled` when the shop cancels
its PaymentIntent from the order page and vpay delivers `payment_intent.canceled`.

Back to [Orange](orange.md).

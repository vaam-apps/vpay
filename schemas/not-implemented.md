# Unimplemented items: the data

`cargo xtask verify-status` reads the list below. It holds every
`ProviderError::NotImplemented("<token>")` that shipping code carries, and
nothing else: the gate fails in both directions.

## The list

### Unimplemented items tracked by `verify-status`

- `orange_money::refund`: added 2026-09-15 by RFC-0003 § 5. An Orange refund is
  an outbound transfer, and no Orange transfer API is documented here.
- `notchpay::refund`: added 2026-10-20 by RFC-0012 § 7. Notch Pay's refund
  request carries no idempotency key, so a re-sent refund could pay twice.

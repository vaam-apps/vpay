# Create, retrieve, list and cancel

## Create

```bash
vpay-call POST /payment_intents \
  --key order_1234_attempt_1 \
  --data 'amount=5000&currency=xaf&payment_method_types[]=mtn_momo&metadata[order_id]=1234&description=Order %231234'
```

The answer starts at `status` `requires_payment_method`.
`amount=5000` is 5,000 FCFA, because XAF is zero-decimal.

- `amount`: required. Integer minor units, `1..=2^53-1`.
- `currency`: required. Case-insensitive in, lowercase out. Must be configured on the deployment.
- `payment_method_types[]`: required, at least one rail code. Each must be enabled, or the create is refused.
- `metadata[k]`: at most 50 keys, key up to 40 chars, value up to 500.
- `description`: up to 1000 chars. Shown to you, never to the payer.

## Retrieve and list

```bash
vpay-call GET /payment_intents/pi_xxx
vpay-call GET /payment_intents --query 'limit=10&starting_after=pi_xxx'
```

Newest first. `limit` defaults to 10, capped at 100. Use `ending_before` for the previous page. The answer is
`{ "object": "list", "data": [...], "has_more": true, "url": "/v1/payment_intents" }`.

## Cancel

```bash
vpay-call POST /payment_intents/pi_xxx/cancel --key order_1234_cancel_1
```

Legal only while the intent is `requires_payment_method`. After a confirm hands a charge to a rail, cancelling would
claim a withdrawal while the payer's handset still prompts. Otherwise `409`.

## Retry a failed payment

Create a new PaymentIntent. An intent gets exactly one charge for its whole life, which makes double charging
structurally impossible.

Back to [raw HTTP](README.md).

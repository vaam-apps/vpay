# How a payment works

A merchant creates a PaymentIntent and confirms it on a rail. Then vpay
submits one charge and polls the rail until it gives a final answer. It writes
the result to a double-entry ledger and tells the merchant by a signed webhook.
The parts are in the
[building block view](architecture/05-building-block-view.md).

## The flow

```mermaid
sequenceDiagram
  participant M as Merchant backend
  participant A as vpay-server serve
  participant DB as PostgreSQL
  participant W as vpay-server worker
  participant R as Rail
  M->>A: create PaymentIntent (signed /v1)
  M->>A: confirm on a rail
  A->>DB: commit the charge and its reference
  A->>R: submit the charge
  Note over R: the payer enters a PIN, or pays on the rail's page
  R-->>A: callback (identifiers only)
  A-->>W: bring the next poll forward
  W->>R: status read
  R-->>W: final answer
  W->>DB: settle the intent, post the ledger, write the event (one transaction)
  W->>M: signed webhook, retried until delivered
```

1. **Write first, network second.** vpay commits the charge and its reference
   before it calls the rail. On a push rail the payer's handset rings before
   the rail answers. A crash after the call must still leave a charge vpay can
   name.
2. **Only the status read moves money.** A callback carries identifiers and
   never a status. At most, it brings the next poll forward.
3. **The worker polls on a ladder**: every 10 to 120 seconds at first, then
   every 15 minutes, out to 24 hours. A charge still pending after 24 hours
   becomes `unresolved`: still polled hourly, and alerting a person.
4. **One transaction settles.** The charge, the intent, the ledger posting and
   the webhook event commit together.
5. **Webhooks use Stripe's scheme and event types**, so a merchant's Stripe
   verification code works. Delivery is at least once.

## The states

```mermaid
stateDiagram-v2
    direction TB
    [*] --> requires_payment_method : create
    requires_payment_method --> canceled : cancel
    requires_payment_method --> processing : confirm on a push rail
    requires_payment_method --> requires_action : confirm on a redirect rail
    requires_action --> succeeded : rail says succeeded
    requires_action --> failed : rail says failed
    processing --> succeeded : rail says succeeded
    processing --> failed : rail says failed
    state "requires_payment_method + last_payment_error" as failed
    succeeded --> [*]
    canceled --> [*]
    failed --> [*]
```

- A timer never fails a payment. A payment still pending at minute 15 can
  succeed at hour 30.
- Only a failure the rail reports fails a payment. The intent returns to
  `requires_payment_method` with `last_payment_error` set. It is final in
  practice, because an intent has only one charge.
- `canceled` is reachable only before the rail has the request.

## Limits and gotchas

- Money is integer minor units. XAF has no decimals: `5000` is 5,000 FCFA.
- A retry is a new PaymentIntent, never a second charge on the same one.
- [schemas/not-implemented.md](../schemas/not-implemented.md) lists what is not
  built yet.

## Related

- [How a rail plugs in](rails.md)
- [Outbound webhooks](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/webhooks.md)
- [Architecture](architecture/README.md)

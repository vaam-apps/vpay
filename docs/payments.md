# How a payment works

A merchant creates a PaymentIntent and confirms it on a rail. vpay submits one charge and polls the rail until it gives a
final answer, writes the result to a double-entry ledger, and tells the merchant by a signed webhook. The parts are in the
[building block view](architecture/05-building-block-view.md).

![How a payment moves from create to webhook](figures/payment-flow.svg)

1. **Write first, network second.** vpay commits the charge and its reference before it calls the rail. On a push rail the handset rings before the rail answers, and a crash after the call must still leave a charge vpay can name.
2. **Only the status read moves money.** A callback carries identifiers, never a status. At most it brings the next poll forward.
3. **The worker polls on a ladder:** every 10 to 120 seconds at first, then every 15 minutes, out to 24 hours. A charge still pending after 24 hours becomes `unresolved`: polled hourly, and alerting a person.
4. **One transaction settles.** The charge, the intent, the ledger posting and the webhook event commit together.
5. **Webhooks use Stripe's scheme and event types**, so a merchant's Stripe verification code works. Delivery is at least once.

The [states](payment-states.md) and the limits are on the next page. How a rail plugs in: [rails](rails.md).
Outbound webhooks: [webhooks](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/webhooks.md).

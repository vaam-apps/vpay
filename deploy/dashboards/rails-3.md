# vpay: rails, charges and webhooks (3 of 4)

- `Provider callbacks by verdict`: Callbacks received for a charge vpay holds, by what the rail's check said. invalid is a wrong signature (a misconfigured secret, or a forgery); no_secret is a rail that signs and a deployment with no secret set; not_checked is a rail whose callbacks vpay does not check.
- `Webhook backlog`: Deliveries owed an attempt (state pending). It includes deliveries waiting for a retry rung that is not due yet, so it is a size, not a lateness: read it with the overdue age beside it. Orange at 1,000, red at 10,000.
- `Oldest overdue delivery`: How long the most overdue pending delivery is past its next attempt; zero when none is due. A value that keeps growing is a worker that is not delivering. Orange at 5 minutes, red at 30.
- `Webhook backlog over time`: The two backlog numbers together: a burst rises and falls, a stalled worker rises with the overdue age.
- `Webhook delivery attempts by outcome`: Delivery attempts per second as succeeded, retry (the ladder has a rung left) or exhausted (parked for a human, docs/runbooks/webhook-delivery-failures.md).

Next: [rails-4.md](rails-4.md). Back to the [dashboards](README.md).

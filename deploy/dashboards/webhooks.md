# Dashboard: callbacks and webhooks

The second half of `vpay-rails.json`, from `tools/dashboards/rails.py`.

- `Provider callbacks by verdict`: `invalid` is a wrong signature (bad secret or a forgery). `no_secret` is a rail that signs and a deployment with no secret set. `not_checked` is a rail whose callbacks vpay does not check.
- `Webhook backlog`: deliveries owed an attempt. It is a size, not a lateness; read it with the overdue age. Orange at 1,000, red at 10,000.
- `Oldest overdue delivery`: orange at 5 minutes, red at 30. A growing value is a worker not delivering.
- `Webhook backlog over time`: a burst rises and falls; a stalled worker rises with the overdue age.
- `Webhook delivery attempts by outcome`: succeeded, retry, or exhausted (parked for a human; see the webhook-delivery-failures runbook).
- `Deliveries exhausted in the range`: a merchant missed an event. Orange at one.
- `Account-holder lookups by outcome`: found, not_found, unsupported, error. No label carries the number or the name.
- `Callback endpoint checks by state`: `present` is healthy. Created more than once means something deletes the endpoint. `drifted`, `foreign` and `missing` need a person.

Back to the [dashboards](README.md).

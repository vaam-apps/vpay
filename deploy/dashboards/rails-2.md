# vpay: rails, charges and webhooks (2 of 4)

- `Rail call latency by provider (p50, p95, p99)`: Wall-clock time of one call to a rail, per provider. Mobile-money rails are slow in a way an HTTP route is not.
- `Charge transitions by new state`: Charges entering each state per second, by rail. A charge is the unit that moves through submitting, submitted, pending, unresolved, succeeded and failed; the payment intent's own status is not exported (it has no index to count by).
- `Charge transitions (from, to)`: Each edge of the charge state machine per second. The edge is the alertable quantity: submitted to failed is a decline, pending to unresolved is a poll ladder that ran out.
- `Charges that went unresolved in the range`: Charges whose poll ladder ended with no answer from the rail. Each one needs a human: orange at one.
- `Charges that failed in the range`: Charges that ended failed: a rail declining or an error. Read with the error panels above; a payer who declines is not an incident.

Next: [rails-3.md](rails-3.md). Back to the [dashboards](README.md).

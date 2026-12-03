# Runbook: unresolved charges

## Alert

**`VpayUnresolvedChargesRising`** — `deploy/helm/vpay/templates/prometheusrule.yaml`,
group `vpay.rules`, `severity: warning`, label `provisional: "true"`,
`runbook_url` pointing here.

```promql
increase(vpay_charge_transitions_total{to="unresolved"}[1h]) > 0
```

`for: 5m`. `vpay_charge_transitions_total` carries `{provider, from, to}`;
`to="unresolved"` is where a charge lands when the 24-hour escalation gives up
on it.

The threshold is "more than none", and it is the one number in the whole
`PrometheusRule` that is not really a guess: a charge reaching `unresolved` is
a human's problem by definition — money whose disposition is unknown until
somebody reconciles it by hand.

> **Read the rule literally, because it is not quite what this page used to
> say.** The prose below described "a charge has been in `unresolved` for more
> than one hour". The rule fires on any _transition into_ `unresolved` in the
> last hour, held for 5 minutes. Those are close but not identical: the rule
> pages on arrival, not on dwell time. Arrival is the actionable event, and no
> metric measures dwell time — but if you are reconciling an alert against
> this text, the rule is the arrival.
>
> **`vpay_charge_transitions_total` is emitted, and has never been scraped.**
> As of 2026-09-03 (step 6, block C) all six statements that move
> `charges.state` are counted — the three in `vpay_db::charges` and the three
> in `vpay_db::settlement` — so an arrival at `unresolved` does produce the
> series this rule reads.
>
> Each is counted **after the transaction that made it commits**, never
> inside it, so this alert cannot fire for a charge that was rolled back.
> Where that recording happens differs by write, and the difference is
> deliberate: `vpay_db::settlement`'s three own their transaction and record
> after their own `COMMIT`, while `vpay_db::charges`' three run inside a
> _caller's_ transaction and hand the recording to that caller
> (`charges::record_opened` / `record_left_submitting`, called after
> `tx.commit()`). `unresolved` itself is reached through
> `vpay_db::Settlement::set_live_state`, a single `UPDATE` on the pool, so it
> is committed by the time it is counted.
>
> What has never happened is a scrape: no Prometheus has polled a vpay
> process, so this rule has never been evaluated against real series, and
> `metrics.prometheusRule.enabled` is `false` by default.

The query below stays the primary tool regardless, and not only as a
fallback: the metric reports _arrivals_, and reconciling money needs the rows
themselves.

```sql
SELECT id, payment_intent_id, provider_code, provider_reference_id, amount,
       currency_code, created_at, updated_at
FROM charges WHERE state = 'unresolved' ORDER BY updated_at;
```

## What it means

**The payment is not lost.** It is escalated. The charge is still being polled,
hourly. The intent is still `processing`, which merchants are told means "not
yet, don't ship".

**It is not always 24 hours old.** Since 2026-10-23 (vaam-apps/vpay#313) a
charge can also arrive here within a minute or two of its confirm. That
happens when the rail's adapter has said only a person can settle it, with
`error_kind = 'charge_needs_reconciliation'` on its latest `provider_requests`
row. Today only `notchpay` does that, for three cases:

- **a `complete` read for a sum that is not the charge's.** This is Notch
  Pay's sandbox "insufficient funds" read: `amounts.total` short of `amount`.
  Money may have moved, but not this charge's amount. Find the payment in
  Notch Pay's dashboard by its `trx.…` reference (the charge's
  `provider_ref_extra.notchpay_reference`).
- **an initialize `409` for a charge that holds no `trx.…`.** A confirm or
  resubmit reached Notch Pay and lost its answer, and Notch Pay cannot find a
  payment by our reference. Search the dashboard by amount, payer number and
  time. Exactly one initialize was sent for it.
- **a charge with no `trx.…` to read by.** The same lost answer, met by the
  poll rather than the resubmit. `orange_money`'s missing `pay_token` is the
  same case.

What it does _not_ mean: that the payer was not debited. That is the question
you are here to answer.

## Steps

1. Open the charge in the dashboard. Note `provider_reference_id`, amount,
   `created_at` and the rail.
2. Read the `provider_requests` timeline. Did we ever get a response to submit?
   Read it off `status_code`, which has **three** meanings — the pairing is
   enforced by the `response_is_paired` CHECK and documented on the column
   itself (migrations `0016` and `0020`). **Read the `operation` column
   first: the same `error_kind` means different things on a `submit` row and
   on a `query_status` row** (since 2026-10-21; before it, both were `NULL`).
   - **`status_code IS NULL`** (with `responded_at IS NULL`) → **on a
     `submit` row, the outcome is unknown.** `error_kind` says what went wrong:
     `provider_unavailable` (transport — connection refused, TLS failure,
     deadline expired, or a `5xx` the rail did send) or `provider_error` (an
     answer came back and the adapter would not act on it — deliberately
     left unresolved on a submit, because the charge's fate is unknown). On a
     redirect rail the payer was never given a URL, so no payment can have
     occurred; on a **push** rail this is exactly the ambiguous case — the
     rail may be holding the request. Do not fail the charge on this evidence
     alone; go to step 3. On a **`query_status`** row `NULL` still means "no
     answer is known to have been received" (`provider_unavailable`), and the
     port cannot tell a `503` the rail sent from a rail that was never reached.
   - **`status_code = 0`** → the rail **answered**, but the provider port
     carries no HTTP status for that answer. This is a sentinel, not an HTTP
     code. It appears for an accepted submit (`error_kind IS NULL`), for a
     decline (`error_kind = 'charge_declined'`), for a status read that was
     answered (`error_kind` is the read's own label — `pending`, `succeeded`,
     `failed` …), and, on a **`query_status`** row only, for an answer the
     adapter refused (`error_kind = 'provider_error'` — for example a
     `complete` whose `amounts.total` is not the charge's amount: the rail
     spoke, and vpay would not act on it). On a `submit` row it means the rail
     **declined** (`charge_declined`) and the charge is `failed`: both the
     worker's resubmit and `vpay-api`'s confirm fail the charge first and record
     the row second. A `submitting` charge beside a `0` row is therefore not a
     declined charge — recovery reads it as "the rail accepted it" and advances
     it. (Before 2026-10-21 `vpay-api`'s confirm recorded the row first, so on a
     charge that old that pair can be a decline whose settlement was lost; check
     the rail.) It is never written for a `submit` that ended in any other
     error.
   - **A real HTTP status** → the rail answered with it.

   The `error_kind` vocabulary is `vpay_core::Classify::code` on the
   adapter's error, i.e. the same tokens a merchant sees in the error
   envelope: `provider_unavailable`, `provider_error`, `charge_declined`,
   `misconfigured`, `operation_unsupported_by_rail`, `not_implemented`, and
   since 2026-10-23 `charge_needs_reconciliation`.
   `misconfigured` is the one that means _stop and fix the deployment_ — the
   adapter refused before or because of a bad credential, header or
   `base_url` — not a rail problem. `charge_needs_reconciliation` is the one
   that means _this charge, and only a person_. On a `submit` row it stays
   `NULL`, outcome unknown. On a `query_status` row it is `0`, the rail
   answered, except for the "no `trx.…` to read by" case above, where no
   request left (`docs/reference/vpay-worker.md`).

   **`provider_requests` stores no request or response body.** Columns are
   the charge and provider, the operation, the reference, the attempt
   number, `status_code`, `error_kind`, `sent_at` and `responded_at` — by
   design, so a rail's payload can never end up in a table an operator
   browses. If you need the body, you need the application logs for that
   request, and even there the raw failure reason is truncated.

3. Query the rail directly with the reference (MTN: `GET
/collection/v1_0/requesttopay/{ref}`; Orange: `transactionstatus` with
   `order_id` + `amount` + `pay_token`).
4. Reconcile against the rail's settlement statement for that day, by amount and
   timestamp.
5. ~~Record the finding in the charge's annotation field. **Always** — the
   next person needs your reasoning, not just your conclusion.~~ **Corrected
   2026-09-20:** there is no annotation field. `grep -rn annotation
backends/migrations/*.sql` finds nothing — the `charges` table has no such
   column, and no other mechanism records a finding against a charge.
   [`docs/runbooks/demo/dashboard-sign-in.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/demo/dashboard-sign-in.md)
   already says so: "there is no re-poll, no replay, no refund and no
   annotation". Record your reasoning wherever your team actually keeps
   investigation notes today — the next person still needs it; this repository
   just has nowhere to put it yet.

## Escalate when

- The rail's statement shows a debit that its API denies. Contact the
  subsidiary; do not resolve the charge from the API alone.
- More than a handful appear at once. That is a rail incident, not a
  transaction problem — check the rail-health view first.

## Do not

- Do not force the charge terminal because it is old. Age is not evidence.
- Do not create a replacement charge on the same intent. The database will
  refuse it, and the reason it refuses is exactly this scenario.

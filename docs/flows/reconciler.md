# Reconciler

Payer prompts expire. Callbacks may never arrive. So a worker drives every
payment to a terminal state — or to a human.

## Poll ladder

Implemented in `vpay_worker::poll_delay`, tested for monotonicity.

| Attempt | Delay                        |
| ------- | ---------------------------- |
| 0–5     | 10s, 20s, 30s, 45s, 60s, 90s |
| 6–19    | 120s                         |
| 20+     | 15 min, out to 24 hours      |

## Timers assert nothing

**At `prompt_ttl_seconds` (default 900) still pending.** The _prompt_ expired;
the _transaction_ did not. Set `prompt_expired_at`, clear the intent's
`next_action`, emit `payment_intent.processing` with `expired: true` so the
merchant's UI can stop saying "check your phone". **The intent stays
`processing`. The charge stays live and stays polled.**

The TTL is config data, so a stub profile drives this path in seconds instead of
a quarter of an hour — same code, no test hook.

**At 24 hours still pending.** The charge moves to `unresolved`: still polled,
once an hour, and now raising an alert for a human to reconcile against the
rail's settlement statement. The intent remains `processing`. **The payment is
not lost, it is escalated.**

**Sooner, when the rail's answer can only be settled by a person.** Since
2026-10-23 (vaam-apps/vpay#313) an adapter that has understood the rail, and
knows asking again cannot change the answer, says so with
`ProviderError::NeedsReconciliation`. The worker then takes the same
escalation on the **first** poll or resubmit that gets it, at any age:

- `unresolved`;
- polled hourly;
- alerting;
- never parked and never terminal, so a later terminal answer still settles
  it.

`notchpay` is the only rail that raises it. It does so for a `complete` for a
sum that is not the charge's, which is Notch Pay's sandbox "insufficient
funds" read. It also does so for an initialize `409` on a charge that lost the
`trx.…`, and for a charge with no `trx.…` to read by. _(Since ADR-0032, the
same day, the `409` is `NeedsReconciliation` only when a `submit` row exists
for the charge. With none, nobody was prompted, and the `409` fails the charge
cleanly instead — [crash-safety.md](crash-safety.md) § "Two-step push rails".)_
Until then these were
`Malformed`, which rode the ladder at `Warn` for the whole 24 hours, or `Config`,
which parked the poll job. An answer the adapter merely could not read stays
`Malformed` and stays on the ladder.

**A late success** — minute 40, or hour 30 from `unresolved` — is the normal
transition. The intent was `processing` throughout, so it moves to `succeeded`
and emits a plain `payment_intent.succeeded`. No special event type, no special
case. This is the payoff for not lying about finality at minute 15.

## Callbacks are hints

A callback never changes state. It only enqueues a status query.

```text
POST /provider/{code}/callback
  → no adapter for {code}                     → 404, the router's own fallback
  → adapter.parse_callback() extracts identifiers ONLY
      not a notification this rail could send → 400
  → the reference names no charge here        → 202, nothing enqueued
  → adapter.verify_callback() (RFC-0014)
      Invalid or Unavailable                  → 202, nothing enqueued, warn
  → one transaction: INSERT job (poll_charge, dedupe_key='poll:<ref>')
      ON CONFLICT DO NOTHING, then pull that poll forward unless it is
      already due within PULL_FORWARD_FLOOR
  → 202 Accepted
```

_(Corrected 2026-09-23. The sketch ended `→ 200 OK` and showed one path.
`vpay_api::provider_callback`, mounted in Step 8 (2026-09-04), has answered
`202` since that day, and answers `202` for an unknown reference too. The two
are indistinguishable on purpose: an unauthenticated route must not say which
references exist. Its module docs, "The four answers", are the authority.)_

_(That note also said "a rail retries anything that is not a 2xx" until
2026-10-21. MTN's own callback documentation
(<https://momodeveloper.mtn.com/api-documentation/callback>, read 2026-10-20)
says MTN sends a callback once, has no retry mechanism, and recommends
polling; no official Orange source says either way
([adapter-orange-money.md](adapter-orange-money.md) is a reconstruction). The
`202` for an unknown reference stands on the oracle argument alone (RFC-0013
§ 11, item 1). Of the rails linked today, only Notch Pay's reference mentions
retrying, and it asks for a `200` (RFC-0013 § 12, item 12, which is open). A callback
MTN sends and vpay misses is not resent, which costs latency and nothing
else: the poll ladder above reads every charge whether or not one arrives.)_
_(That sentence said "settles every charge" until 2026-10-22: a charge whose
reads the adapter refuses as `Malformed` is read and never settled, and reaches
`unresolved` at the horizon instead. See
[adapter-notchpay.md](adapter-notchpay.md) § "The calls".)_

Mobile-money callbacks are typically unauthenticated and unsigned, unreliable,
and sometimes duplicated. The authenticated status query is the only thing that
moves money in the ledger. `parse_callback` returns identifiers only, so the
port makes it _impossible_ for an adapter to hand the core a status it read off
an unauthenticated request.

The `dedupe_key` is what stops duplicate callbacks becoming a job storm.

**A rail that signs its callbacks has them checked** (RFC-0014, 2026-10-23).
Between finding the charge and moving its poll, the route asks the rail's
adapter (`verify_callback`), with the headers and the raw body. Today only
`notchpay` checks (`x-notch-signature`, where its Hash Key is configured);
MTN and Orange answer `NotChecked`. A refused callback is answered the same
`202` and moves nothing; the ladder still asks the rail at its next rung. A
verified one is still a hint, and moves no money: what the check buys is that
an anonymous POST stops pulling a signing rail's polls forward. Proven
against WireMock and a real Postgres
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-webhook-signatures.md)),
and on 2026-10-24 offline against four real Notch Pay webhooks a capture
endpoint recorded, all `Verified`; none has reached a running vpay
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). _(This said "Stub-proven; never verified against a
real Notch Pay delivery" until 2026-10-24.)_

### Where a rail sends its callbacks

A rail learns the URL one of two ways, and `Capabilities::callback_url_mode`
says which ([provider-port.md](provider-port.md#capabilities)). `mtn_momo`
and `orange_money` are told it on every submit (`PerRequest`). `notchpay` holds
it registered with the account (`Registered`). The worker's `ensure_callbacks`
singleton can keep it there: on a rail whose `callbacks.register` is `ensure`
it lists the account's endpoints at every worker start and hourly and creates
vpay's when it is missing, and on `check` it only lists and reports
([RFC-0013](../rfc/0013-vpay-registers-its-own-callbacks.md),
[vpay-worker.md](../reference/vpay-worker.md#registering-callback-endpoints)).
**On `notchpay` it does neither unless told to:** with `register` unset the
rail is `off` (since 2026-10-23, the adapter's
`default_callback_registration`), vpay asks the account nothing, and the
operator registers vpay's URL in Notch Pay's dashboard
([adapter-notchpay.md](adapter-notchpay.md) § "Callbacks"). None of this
changes what a callback can do. A rail with no endpoint
registered sends nothing, and its charges settle by polling, as above.

## Status

**Changed 2026-09-03 (Step 4): the loop exists, and it settles payments.
Extended 2026-09-12 (issue #100) with the queue's own claim latency, measured
and bounded — see the fourth bullet below; nothing in the loop changed,
because the bound was met. Amended 2026-09-23: every job is scheduled on the
database's clock (ADR-0026, the bullet after the claim latency's). Corrected
2026-10-21, with nothing in the loop changed: § "Callbacks are hints" no longer
says a rail retries a callback that is not answered with a 2xx, because MTN
documents that it does not. Corrected 2026-10-22, with nothing changed either:
the `scan:live` backstop runs every ten minutes, not hourly. Extended
2026-10-22: a sixth singleton, `ensure_callbacks`, registers Notch Pay's
callback endpoint (§ "Where a rail sends its callbacks"); nothing in the poll
ladder changed. Extended 2026-10-23 (vaam-apps/vpay#313): a rail answer only a
person can act on escalates the charge to `unresolved` at once, not at the
horizon (§ "Timers assert nothing", and the bullet after the 24-hour
escalation's). Extended 2026-10-23
([ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md)):
on a two-step rail the resubmit calls `prepare` before `submit`, and a
`prepare` refused for a charge no submit ever prompted fails the charge
through the declined path; the poll ladder and the recovery table are
unchanged ([crash-safety.md](crash-safety.md) § "Two-step push rails").
Corrected 2026-10-24, with nothing in the loop changed: § "Where a rail sends
its callbacks" said that since 2026-10-22 vpay keeps Notch Pay's endpoint
registered, which stopped being true on 2026-10-23, when `off` became that
rail's default; found by vpay-docs' re-read for v0.12.0. Updated the same
day, with nothing in the loop changed: § "Callbacks are hints" no longer
calls Notch Pay's signature check "never verified against a real Notch Pay
delivery"; four real webhooks, recorded by a dashboard-registered capture
endpoint, were checked offline and all verified
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)).
Fixed 2026-10-25, with nothing in the poll ladder changed: an
`ensure_callbacks` check the rail refused or did not answer held the
registration lock until sqlx's deferred `ROLLBACK` ran, so a pass started
straight afterwards could report `locked`; the lock is now released before
the check returns
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-25-callback-lock-release.md)).**

**Fixed 2026-09-16: the claim latency the bullet below measures was not the
whole latency a payment saw.** A fresh `poll_charge` job was committed at
`run_at = now()`, so a claim task that was _not_ idling — which, as that bullet
says, is the fast case — took it during the confirm's own rail call, read a
`submitting` charge, and answered `RecoveryAction::Wait`: no status query, and
the job rescheduled to `created_at + 60 s`. The charge reached `submitted`
milliseconds later and its first poll was still a minute away. The loop is
unchanged and the recovery table is unchanged; `vpay-api` now commits that job
a `POLL_AFTER_CONFIRM_GRACE` out and pulls it forward inside the
`submitting → submitted` compare-and-swap. Measured before and after against a
real stack in
[../status/verification/2026-09-16-confirm-poll-job-latency.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-16-confirm-poll-job-latency.md).
The poll ladder, the recovery table and the 24-hour escalation all run —
against a real Postgres and a real WireMock rail, in
`backends/tests/integration/tests/worker_{recovery,e2e}.rs`. What is still
unbuilt is named at the end. The callback endpoint left that list on 2026-09-04
(Step 8, lane C).

**What is built.**

- **A durable queue.** `jobs` (migration `0021`), claimed with
  `UPDATE … WHERE id = (SELECT … FOR UPDATE SKIP LOCKED LIMIT 1)`, leased on
  `locked_by`, completed by `DELETE … WHERE id AND locked_by`. Every write
  that ends a lease is guarded on `locked_by`, so a worker whose lease was
  reaped mid-run discards its answer instead of stamping it over whoever holds
  the job now (`two_workers_claiming_together_never_take_the_same_job`).
- **The job is enqueued in the same transaction as the charge**
  (`vpay_api::v1::payment_intents`'s confirm path calls
  `vpay_db::TxRepositories::enqueue_in_tx` inside the charge insert's transaction), so
  every kill point in [crash-safety.md](crash-safety.md) leaves work behind.
  The `scan:live` job, every ten minutes (`SCAN_INTERVAL` in
  `vpay_worker::handlers`), is a **backstop only** — it re-enqueues a live
  charge nothing has touched for ten minutes, and in a healthy deployment it
  finds nothing. _(This said "the hourly `scan:live` job" until 2026-10-22.
  The interval has been ten minutes since the job was written, in Step 4
  (2026-09-03); RFC-0013 § 11, item 4.)_
- **The ladder above, wired.** `vpay_worker::poll_delay(attempt)` is indexed by
  `jobs.attempts - 1` (the claim increments the counter), and a rung is one
  `UPDATE jobs SET run_at = now() + delay`.
- **And the queue's own latency is measured, not assumed (2026-09-12, issue
  #100).** A rung says when a job _becomes_ claimable; what a worker then adds
  before claiming it is `IDLE_SLEEP` (1 s) and nothing else. Measured with one
  worker at `--worker-concurrency 1`, a backlog of eight, ten rounds, the
  shipping housekeeping live: the last of the eight is claimed **1.028 s** after
  the backlog commits at worst, **11.7 ms** at best, and all eight are walked
  first-to-last in **under 30 ms** — because after a non-empty claim the loop
  returns straight to `Jobs::claim` with no sleep at all. Two claim tasks
  measure the same. `worker_claim_latency.rs` pins **3 s** for the claim and
  **1 s** for the walk, and goes red both for a slower `IDLE_SLEEP` and for a
  loop that sleeps per claimed job. The loop was not changed; the numbers, the
  mutations and the one thing this leaves open (a single task runs one job at a
  time, so a slow handler ahead of an arrival delays it by its whole duration)
  are in
  [../status/verification/2026-09-12-worker-claim-latency.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-12-worker-claim-latency.md).
- **One clock for the queue: Postgres' (2026-09-23,
  [ADR-0026](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0026-the-database-clock-schedules-jobs.md)).** The rung
  above was always on the database's clock; the _first_ `run_at` of most jobs
  was not. The confirm's poll, every poll the `scan:live` backstop
  re-enqueues, the `resubmit_charge` job and the poll a resubmission commits,
  every fan-out's and the delivery backstop's `deliver_webhook` jobs, the five
  singletons a worker seeds at boot, and the callback route's enqueue all
  stamped `run_at` with their own host's `now_utc()` while `Jobs::claim`
  judged it with `now()`, so every one of them ran early or late by the skew
  between the two. `TxRepositories::enqueue_in_tx` now takes a delay, and
  the statement computes `now() + delay`; the backstop's "stale for ten
  minutes" is measured back from `now()` too
  (`Settlement::live_charges_stale_since`), because `charges.updated_at` is
  written by it. The queue-age gauge is subtracted in SQL
  (`Jobs::oldest_runnable_age`). No rung, interval or ordering changed.
  `a_job_is_due_at_the_databases_now_plus_its_delay_and_a_zero_delay_claims_at_once`
  (`vpay-db`) and the housekeeping case in `worker_recovery.rs` are the
  evidence; what they cannot show — a genuinely skewed host — is in
  [the verification page](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-23-single-clock-scheduling.md).
- **The callback endpoint exists.** `POST /provider/{code}/callback`
  (`vpay_api::provider_callback`) is the route the section above describes,
  built 2026-09-04. It never changes state: it enqueues the charge's
  `poll:<charge id>` job if it is missing and brings it forward to `now()` if it
  is parked **further out than the ladder's first rung**, refusing a leased or
  dead-lettered one, and refusing one already due within that rung so that an
  unauthenticated caller cannot spend a rail request on a poll the queue was
  about to make anyway. The `dedupe_key` really is what stops duplicate
  callbacks becoming a job storm, and it is now that on a live path rather than
  in a design. What it does **not** do is bound a caller who repeats against a
  charge parked further out; there is no rate limit, and
  [reference/vpay-api.md](../reference/vpay-api.md) states the true bound.
  **Two statements, in one transaction** (`enqueue_in_tx`, `ON CONFLICT DO
NOTHING`, then `TxRepositories::pull_forward_in_tx`), and **the floor has a
  behavioural cost, stated 2026-09-04 (Step 8, lane H): a rail calling back
  while the charge sits on the ladder's first rung no longer settles it early —
  it settles at that rung, up to ten seconds later than before.** Eleven cases
  in `backends/tests/integration/tests/provider_callback.rs`: ten
  container-backed over both rails, plus
  `the_pull_forward_floor_is_the_poll_ladders_first_rung`, which needs no
  container because it is the join between
  `vpay_api::provider_callback::PULL_FORWARD_FLOOR` and
  `vpay_worker::poll_delay(0)` and fails if either moves.
- **The state table.** `vpay_core::settlement::settle(StatusKind, ChargeState)`
  is a `const fn`, total and wildcard-free in both dimensions; its 28-pair
  table (24 until 2026-11-17, when `requires_review` became the seventh
  `ChargeState`) is transcribed as a test, and a second test proves the
  transcription covers every pair exactly once. A terminal charge answers
  `None`: no rail answer moves one, in either direction. `requires_review`
  is terminal in this sense. It is where `vpay_db::settlement` parks a charge
  the rail reported paid after its intent was canceled (issue #96, see
  [payment-lifecycle.md](payment-lifecycle.md)), so the poll ladder never
  touches it again and a second delivery of the rail's answer is a no-op.
- **The 24-hour escalation, and it does not stop the polling.**
  `RecoveryPolicy::unresolved_after` (default 24 h, measured from
  `charges.created_at`, which is written before the rail is called) moves the
  charge to `unresolved` and fails the job with `JobError::Exhausted` →
  `RetryAfter { delay: 1 h, alert: true }`: an hourly re-poll _and_ an alert,
  never a dead letter
  (`a_charge_past_the_horizon_is_unresolved_polled_hourly_and_alerted_never_parked`).
  **The escalation does not depend on the rail answering.** A status query that
  fails — a rail whose endpoint is down, or misconfigured — used to keep the
  charge off the horizon entirely, riding the ladder quietly forever, because
  the horizon was only reached after a successful answer
  (`a_rail_that_never_answers_is_still_escalated_at_the_horizon`; a review
  finding, not a design property). Past the horizon every outcome short of a
  settlement leaves the charge `unresolved` — **and the worker keeps asking the
  rail, once an hour.** A terminal answer at hour 30 settles the payment
  through the ordinary path, exactly as "a late success is the normal
  transition" above requires, whether it is a success or a decline
  (`a_late_success_past_the_horizon_still_settles`,
  `a_decline_past_the_horizon_settles_an_unresolved_charge_and_clears_the_alert`
  — the second one is what pins `unresolved` inside
  `vpay_db::payment_intents::LIVE_CHARGE_STATES`, without which an escalated
  charge could never be settled at all). A **rail** failure, another
  non-terminal answer, or a `submitting` charge the recovery table wants to
  resubmit each leave the charge `unresolved` and raise the hourly alert again
  (`a_resubmit_past_the_horizon_still_escalates` — that last one also a review
  finding: the resubmit arm returned a ladder rung and never escalated). The
  re-escalation writes nothing once the charge is already there, so
  `charges.updated_at` keeps naming the last real change
  (`a_second_hourly_poll_of_an_unresolved_charge_re_alerts_without_writing_it_again`).
  A rail failure and nothing else: a poisoned job row or a Postgres error past
  the horizon keeps its own classification and is parked or retried as itself,
  because a composite re-deciding a leaf's category is precisely what ADR-0011
  forbids (`a_poisoned_job_past_the_horizon_is_parked_rather_than_rescheduled_hourly`).
- **What the horizon does _not_ guarantee: that a 25-hour-old charge is
  resent.** When the recovery table wants to resubmit a charge that is already
  past the horizon, the resubmit row commits first and the escalation second,
  in two transactions — and the escalation moves the charge to `unresolved`, so
  the resubmit job usually finds it outside `submitting` and returns without
  calling the rail. A concurrent worker that claims the resubmit between the
  two commits does send it, under the charge's existing reference. Both orders
  are safe (the reference never changes and the escalation is idempotent), but
  the non-determinism is real and deliberate: past the horizon what is
  guaranteed is the alert and the hourly poll. Once a human is reconciling a
  charge against the rail's settlement statement, whether to push another
  submission at it is their call, not a queue's.
- **An answer only a person can act on does not wait for the horizon
  (2026-10-23, vaam-apps/vpay#313).** `ProviderError::NeedsReconciliation`
  from `query_status` escalates through the same `escalate_to_unresolved`, at
  any age. So does the same variant from a resubmit, which escalates from
  `submitting`: one alert on arrival, then the hourly poll; the resubmit job's
  hourly re-run finds the charge outside `submitting` and finishes, so the
  rail is never sent the charge again. Four cases in `worker_recovery.rs`
  prove it against WireMock's Notch Pay and a real Postgres, at the production
  24-hour horizon:
  - `a_short_collection_is_unresolved_on_the_first_poll_and_an_unreadable_answer_is_not`,
    in which a `Malformed` beside it stays on the ladder;
  - `a_short_collection_the_worker_escalated_still_settles_on_a_later_answer`;
  - `a_one_call_charge_whose_resubmit_lost_its_answer_is_escalated_and_never_prompted`;
  - `a_one_call_charge_whose_submit_lost_its_answer_is_escalated_by_its_poll`.

  _(The third was
  `a_duplicate_no_submit_can_resolve_is_unresolved_by_its_resubmit_and_never_resent`
  until 2026-10-23, when ADR-0032 narrowed the escalation it pinned to charges
  a one-call build submitted. The `409` with no `submit` row behind it is
  `a_prepare_whose_answer_was_lost_fails_the_charge_and_never_prompts` now.)_

  Not proven: a real Notch Pay short collection reaching `unresolved`, which
  needs another sandbox run on the maintainer's approval.

- **A late success settles normally.** `succeeded` from any live state is one
  transaction: charge `succeeded` (plus `provider_txn_id`), intent `succeeded`
  with `amount_received = amount`, and one `payment_intent.succeeded` event —
  no special type, no special case.
- **Housekeeping is on a timer at last.** `sweep:expired` (hourly) deletes
  expired idempotency keys and client-assertion `jti`s and reaps expired job
  leases; both deletes used to run once at `vpay-server` boot and nowhere else.
  Lease reaping additionally runs at worker boot and every `lease / 2`, because
  the sweep is itself a row in `jobs` and a worker that died holding it would
  leave the only reaper unclaimable.

**What is not built.**

- **Nothing compares Orange's `notif_token` against the stored one.** The
  callback route discards `CallbackRef::ref_extra` rather than trusting it, so a
  callback still cannot repair a charge whose key material was lost. See
  [adapter-orange-money.md](adapter-orange-money.md).
- **No rail has ever called the callback route.** Every body it has parsed was
  transcribed from `docs/flows/adapter-*.md` by this repository's own tests, so
  a document that is wrong about MTN or Orange would pass every one of them.
- **`prompt_ttl_seconds` / `prompt_expired_at` are not implemented** — the
  whole of "Timers assert nothing" above except the 24-hour rung. There is no
  `charges.prompt_expired_at` column, no config key, and no
  `payment_intent.processing` event with `expired: true`, so a merchant's
  "check your phone" UI has nothing to turn off. Deferred deliberately in Step
  4 (decision 6 of `docs/plans/2026-09-03-step4-worker.md`); it is a coherent
  unit with the fan-out in Step 5.
- ~~**No fan-out.** The `events` rows this document's late success writes are
  inserted with `fanout_state = 'pending'` and nothing reads them —
  see [webhooks.md](webhooks.md).~~ **Corrected 2026-09-23:** wrong since
  Step 5 (2026-09-03). The worker fans each `pending` event out to the
  merchant's endpoints and delivers it on the seven-rung ladder
  (`vpay_worker::webhooks`); [webhooks.md](webhooks.md) is the whole of it.
- **The `contradiction` classifier is wired but its call sites are untested.**
  A rail that reports the opposite of a settled charge raises
  `error!(alert = true, …)` and changes nothing; the classifier's table is unit
  tested over the whole cartesian product, and neither call site is reached by
  any test (one is unreachable behind the terminal guard, the other needs a
  real multi-worker race). Why the worker's code is shaped the way it is — the orderings inside one poll,
  the two lease reapers, the bounded drain — is
  [../reference/vpay-worker.md](../reference/vpay-worker.md); the queue's own
  schema reasoning is [../reference/vpay-db.md](../reference/vpay-db.md).

See [../status.md](../status.md).

The loop's error contract is unchanged and now has a consumer:
`vpay_worker::JobError::decision(attempt)` turns any job failure into
`RetryAfter { delay, alert }`, `Terminal` or `DeadLetter`, derived only from
the error's classification ([errors.md](errors.md)), and
`vpay_worker::run_loop` is the one place those three answers become the three
writes that end a lease.

`JobError::decision()` is charge polling only; webhook delivery uses
`delivery_delay` (`vpay_worker::delivery_delay`, the seven-rung ladder in
[webhooks.md](webhooks.md)) and never consults `Classify::retry` — a
merchant's `500` is not a `ProviderError`, and giving a webhook receiver the
rail's 24-hour horizon and hourly `unresolved` escalation would be a policy
nobody chose.

See [../status.md](../status.md).

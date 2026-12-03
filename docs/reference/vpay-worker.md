# `vpay-worker` reference

Why the code in `backends/crates/vpay-worker` looks the way it does. The
crate's own doc comments say _what_ each item is and link here; this page
carries the reasoning, the orderings and the history that a reader needs once —
not on every `cargo doc` build.

Tier: an [ADR](../adr/) records a decision, a [flow](../flows/) describes a
process, and a reference page like this one explains why a particular piece of
code is shaped the way it is. The processes this page supports are
[reconciler.md](../flows/reconciler.md),
[crash-safety.md](../flows/crash-safety.md) and
[webhooks.md](../flows/webhooks.md); what follows is the code's side of them.
[../status.md](../status.md) is the record of what is actually wired up — this
crate holds _handlers_, and a handler no loop calls is not a running worker.

- [Reading order](#reading-order)
- [The job loop](#the-job-loop)
  - [What the loop costs a job that is waiting for it](#what-the-loop-costs-a-job-that-is-waiting-for-it)
  - [Why the loop owns the row and the handler does not](#why-the-loop-owns-the-row-and-the-handler-does-not)
  - [Why `run_loop` and `run_once` are public](#why-run_loop-and-run_once-are-public)
  - [The drain](#the-drain)
  - [Two lease reapers, on purpose](#two-lease-reapers-on-purpose)
  - [Where a job failure is logged, and how often](#where-a-job-failure-is-logged-and-how-often)
- [One poll](#one-poll)
  - [The horizon is evaluated above the crash-recovery block](#the-horizon-is-evaluated-above-the-crash-recovery-block)
  - [The one place a composite replaces a leaf's classification](#the-one-place-a-composite-replaces-a-leafs-classification)
  - [Resubmit and escalate is a real non-determinism](#resubmit-and-escalate-is-a-real-non-determinism)
- [Recovering a `submitting` charge](#recovering-a-submitting-charge)
- [The outbox drain](#the-outbox-drain)
- [Delivering one webhook](#delivering-one-webhook)
  - [What is not checked here](#what-is-not-checked-here)
  - [Two retry ladders, and why they do not share](#two-retry-ladders-and-why-they-do-not-share)
- [Signing](#signing)
- [Registering callback endpoints](#registering-callback-endpoints)
- [How this crate is tested](#how-this-crate-is-tested)

---

## Reading order

`run_loop` owns the `jobs` row (claim, settle, drain); `handlers::handle` does
the work of one job; `recovery`, `vpay_core::settlement` and `webhooks` are the
decision tables it consults; `error` is the retry policy all of it derives from
`Classify` (ADR-0011).

Everything that touches the network happens in this crate, never in the API
process.

## The job loop

`run_once` is the whole claim/settle protocol:

1. `vpay_db::Jobs::claim` — one row, `FOR UPDATE SKIP LOCKED`, `attempts`
   incremented by the claim itself so a job that kills its worker still counts
   up;
2. `handlers::handle` — the work, which may call a rail and may commit;
3. exactly one of `finish` / `reschedule` / `dead_letter`, chosen from the
   `Outcome` or from `JobError::decision`, each guarded on this worker's
   `locked_by`.

There is no step between 2 and 3. A job whose handler committed a settlement
and then failed to write to `jobs` is re-run, and every handler is a
compare-and-swap for that reason — the second run matches no rows and answers
`Outcome::Done`.

### What the loop costs a job that is waiting for it

`IDLE_SLEEP` (1 s), once, and nothing else. A task that finds the queue empty
sleeps for it; a task that claimed something goes straight back to
`Jobs::claim` with no sleep at all, so a backlog is walked as fast as its jobs
run rather than one job per tick.

**Measured 2026-09-12, on the shipping loop against a real Postgres, with the
housekeeping singletons live** (`worker_claim_latency.rs`; issue #100 asked for
the number rather than the argument). Eight jobs enqueued in one transaction,
ten rounds, the claimable set sampled every 5 ms, the zero being the enqueue's
commit:

| Concurrency | last of eight claimed (min / median / max) | first claim → last claim |
| ----------- | ------------------------------------------ | ------------------------ |
| 1           | 11.7 ms / 1.015 s / 1.028 s                | 0 / 18.5 ms / 27.4 ms    |
| 2           | 13.1 ms / 1.005 s / 1.017 s                | 0 / 12.9 ms / 19.5 ms    |

The median second is the idle sleep being waited out; the millisecond figures
are a backlog that arrived while the task was awake. The two rows are the same
because the claim path is the same — the second concurrency is there because
the exp38 review's fixture passed with two workers and failed with one, and
somebody had to check whether the loop was the difference. It is not.

That is also what the singletons cost, counted rather than estimated: 86 claims
for 80 probe jobs, i.e. six housekeeping claims in about nine seconds, since in
steady state only the outbox drain (`FAN_OUT_IDLE`, 5 s) recurs — the two scans
are ten minutes apart and the two sweeps an hour.

The suite pins **3 s** for the claim and **1 s** for the walk, as literals:
a bound written in terms of `IDLE_SLEEP` would widen itself against the very
change it exists to catch. Raising `IDLE_SLEEP` to 5 s fails it, and so does an
`idle()` after every claimed job — that one with the starvation curve in the
failure message, one second per job.

**What this does not bound.** A worker at `concurrency = 1` runs one job at a
time, so a handler that takes six seconds delays everything behind it by six
seconds. That is the concurrency a deployment chooses (`--worker-concurrency`,
and the `vpay_jobs_oldest_claimable_age_seconds` gauge is what says it is too
low), not a property of the cadence.

### Why the loop owns the row and the handler does not

`handlers::handle` returns an `Outcome` instead of writing to `jobs` itself. A
handler that could delete its own row could delete one it had not finished, and
a handler that could park a row could dead-letter a charge by returning `Ok`.
Everything that ends a lease is in `run_loop.rs`, and every one of those writes
is guarded on `locked_by`, so a worker whose lease was reaped mid-run discards
its answer instead of stamping it over whoever holds the job now — that is what
`Disposition::Lost` counts, and any non-zero value of it in a `LoopReport` is a
lease shorter than a handler.

The retry policy is not decided here either. It is `JobError::decision`, derived
from `Classify`, so the worker and the API cannot disagree about whether a
Postgres failure is transient (ADR-0011). Not the poll ladder — that is
`poll_delay`. Not what a rail's answer means — that is `vpay_core::settle`.
This module maps a `Decision` onto one of three writes and counts how often
each happened.

### Why `run_loop` and `run_once` are public

`vpay-server worker` calls `run_loop` (in
`backends/apps/vpay-server/src/worker.rs`; it was `vpay-worker-bin`'s `main`
until issue #77, 2026-09-07) and so does
`backends/tests/integration/tests/worker_e2e.rs`. There is no second
implementation, no `#[cfg(test)]` variant and no injected clock: the integration
suite drives _this_ loop, against a real Postgres and a real WireMock rail,
which is the only way a claim/settle protocol can be proven at all — `SKIP
LOCKED`, the `locked_by` guard and the drain are properties of Postgres and of
concurrency, not of Rust types.

`run_once` is public for the same reason and is **not** a seam: it is the
loop's own body, called by `run_loop` N times per task. A test that wants to
observe exactly one job's disposition calls it directly rather than racing a
background loop and scraping logs for the answer.

### The drain

On shutdown the tasks stop _claiming_; each finishes the job it is on. That is
the whole of a clean drain, and it is why `LoopReport::released` is zero on one:
a task only re-checks shutdown between jobs, so a claimed job is always settled
before its task exits, and there is no lease left to hand back.

When the grace period elapses first the remaining tasks are aborted and
`vpay_db::Jobs::release_all` clears every lease this worker still holds. Without
that call those rows stay leased until a reaper frees them — at best half a
lease, and only if a worker is running at all — of a live charge going undriven
for no reason other than that a pod was rolled. The release is safe against the
aborted tasks rather than racing them: every write that ends a lease is guarded
on `locked_by`, so an abort that lands mid-flight either committed before the
release (and its guarded write matched) or after it (and matched nothing,
leaving the job for another worker to re-run — which every handler is a
compare-and-swap to make safe).

**The grace clock starts when the shutdown signal arrives, not at boot.**
Waiting for the signal before racing the drain against `grace` is the whole
difference between a bounded drain and a worker that aborts every in-flight job
`grace` seconds after it started, forever. The shape mirrors `vpay-server`'s
`grace_clock`, which waits for draining to have _begun_ before it sleeps.

`run_loop` returns a `LoopReport` and not a `Result`, because after the seed
there is nothing left whose failure should stop a worker. A claim that fails is
logged and retried after `IDLE_SLEEP` — Postgres being briefly unreachable is
the case the retry exists for, and exiting the process instead would turn a blip
into a restart loop. A seed that fails is logged with `alert` and the loop
starts anyway: the deployment loses its sweeps, which matters, but the charges
it is driving matter more.

### Two lease reapers, on purpose

`run_loop` reaps **before** it seeds, unconditionally, and then again on its own
timer at half a lease. The hourly `sweep_expired` job also reaps. That is not
redundancy: a worker that was SIGKILLed leaves every job it held with
`locked_at` set, `Jobs::claim` matches only `locked_at IS NULL`, and if the dead
worker was holding `sweep:expired` then the job that used to be the only reaper
is itself among the stranded leases — a deadlock the queue cannot leave on its
own. A job cannot recover the lease on itself.

Half a lease is the period, floored at `IDLE_SLEEP`: the reaper can only free a
lease already older than `lease`, so a period of `lease` would put the worst
case at two. Anything finer buys nothing — the thing being recovered from is a
dead process, and the charge behind it is on a ladder whose fastest rung is ten
seconds. The floor exists so that a deployment (or a test) with a very short
lease does not turn the reaper into a hot loop against Postgres.

### The housekeeping sweep retires a fourth thing, and tells someone about it

`sweep_expired` runs three independent statements, each its own transaction so
one failing does not roll back the others — expired idempotency records,
expired client-assertion `jti`s, dead job leases — and then a fourth thing that
is not a statement: checkout sessions past D10's 24-hour horizon, since Step
9's lane 1b. Their count joins the same log line, as `checkout_sessions`.

The fourth is **not** a delete. It moves `open` to `expired` and leaves
`payment_status` exactly as it stands, because a merchant asking a finished
session what happened must still be told; only the label "is this still
payable?" changes. A session whose intent has a live charge is skipped by a
`NOT EXISTS` inside the `UPDATE` — see
[vpay-db.md](vpay-db/payment-intents-and-checkout-sessions.md#expire_due-is-the-same-guard-on-a-clock-and-it-emits-the-event)
for why the guard has to be in the statement.

It is here rather than in a job of its own because it runs on the same schedule
as the other three and its healthy answer is zero too — and a fifth `jobs.kind`
would have needed a migration to say nothing this one does not. Before it
existed, `expires_at` was a column written by `create` and read by nothing.

**Since 2026-09-04 it emits `checkout.session.expired`**, and that is what
turned one unconditional `UPDATE` into `expire_due_sessions`: a page of due
sessions read through `vpay_db::CheckoutSessions::due_for_expiry`, each
rendered through `vpay_api::model::CheckoutSessionObject::expired_snapshot`,
each flipped and evented in its own transaction by
`vpay_db::CheckoutSessions::expire_due`. The render has to happen _before_ the
write because `events.data` is the wire object and the write takes it as an
input — the shape `intent_snapshot` and `Settlement::apply_succeeded` have had
since Step 4.

Three properties, and each is the fan-out drain's, for the fan-out drain's
reasons:

- **A page, not the table.** `EXPIRY_PAGE` is 100 — `webhooks::FAN_OUT_PAGE`'s
  number rather than `SCAN_BATCH`'s 500, because each of these rows costs a
  render and a transaction and produces an event the drain will turn into one
  delivery per endpoint, where a `scan_live_charges` row costs one
  `INSERT … ON CONFLICT DO NOTHING`. The bound is new: the statement it
  replaced returned nothing and cost one number however many rows it touched.
- **A full page reschedules immediately**, and only when something moved —
  `handle_fan_out`'s exact condition, for its exact reason. Without it a
  backlog would drain at a hundred an hour; conditional on progress, because a
  full page that expired nothing is a page every row of which lost its
  compare-and-swap, and rescheduling on that is a tight loop against Postgres.
  The other three statements run again with it, which is three bounded deletes
  whose healthy answer is zero — cheaper than a second job kind.
- **One session's failure does not stop the page.** It is logged at `WARN`
  naming the session, its merchant and no credential, and the pass moves on;
  the session keeps `status = 'open'`, so the next pass retries it. There is
  deliberately no attempt counter here, unlike `events.fanout_attempts` — and
  a failing session does **not** get out of the way, because `due_for_expiry`
  orders by `expires_at` and that session keeps both its `status` and its
  horizon, so it heads every subsequent page. What bounds it is that the pass
  moves on: one poisoned session costs one `WARN` an hour and one of a hundred
  slots. A hundred of them fill the page and stall the healthy sessions behind
  them, because the immediate reschedule is conditional on progress; nothing
  today makes a deterministic per-session failure reachable, and if one is
  found the fix is `events.fanout_attempts`' shape. Only a failure to read the
  page is returned as a `JobError`.

The event's `data.object` renders `url` as `null` and carries no
`client_secret` — `expired_snapshot`, not `from_row`, is what decides that,
and its own doc comment says why a webhook body is the wrong place for a
credential.

### Where a job failure is logged, and how often

Twice, deliberately, and the two lines say different things.

`handlers::log_failure` reports the _error_ at `Classify::severity`, sets
`alert = true` for `Severity::Page` and nothing else, and is where a job failure
reaches `vpay_error_events_total` and `vpay_alert_events_total` through
`vpay_core::metrics::record_error_event`. It is the frame that still knows which
job and which charge failed.

`run_loop::log_disposition` reports the _disposition_ and carries `alert` from
`Decision::RetryAfter`, which fires at `Severity::Error` and above — a wider net,
and the one the 24-hour `unresolved` escalation needs (`JobError::Exhausted` is
`Severity::Error`, not `Page`, so the handler's line does not flag it and this
one must). It deliberately does **not** increment the counters: it would
double-count the first line and add others that carry no classification to
label.

So a `Page`-severity failure produces two events carrying `alert = true` — "the
rail refused our credentials" and "so this job is parked forever". An alerting
rule that deduplicates on `job_id` sees one incident either way.

Both are written as four `match` arms rather than a `Level` variable because
`alert` is an event _field_ and has to be written at the macro call site; see
`error::tracing_level`.

The queue's own failures — a `claim` that could not run — are counted in
`claim_loop` as well as logged. That `DbError` never reaches `log_failure`, it
is not a job's failure, so without that call a queue nobody can read would page
in the JSON logs and be invisible to `VpayPageableErrorEvents`.

## One poll

`handlers::poll_charge` is six steps: the terminal guard, the horizon, the
crash-recovery block, the rail, `vpay_core::settle`'s answer, and what to do
with it. Two of the orderings are load-bearing.

**The attempt row is written before the call and answered after it.** That is
`docs/flows/crash-safety.md`'s requirement, and it is the single fact the
recovery table branches on: an attempt that got no answer
(`provider_requests.status_code IS NULL`) is distinguishable from one that was
never made.

### The horizon is evaluated above the crash-recovery block

`past_the_horizon` is a property of the charge and the clock alone, so it is
evaluated once and carried down to the two frames that can conclude "this charge
is still live and still unanswered" — `keep_polling` and
`resubmit_then_escalate_if_late`. Two evaluations of a predicate over a clock
that has moved between them can disagree, and this one decides whether a human
is told about a charge.

It does **not** decide whether to ask the rail. Past the horizon the charge is
still polled — hourly rather than on the ladder — because "a late success —
minute 40, or hour 30 from `unresolved` — is the normal transition"
([reconciler.md](../flows/reconciler.md)), and a poll that stopped asking would
be the thing that lost it. What the horizon decides is what happens to every
answer _short of_ a terminal one: escalate, instead of taking another rung.

Its placement _above_ the crash-recovery block is the part that is easy to get
wrong. That block can return without ever reaching the horizon line — and one of
its arms, `Resubmit`, returns a rung of the ladder. A `submitting` charge whose
resubmit job is dead-lettered comes back to it on every poll
(`SubmitAttempt::Never` → `Resubmit`, forever), so a horizon evaluated
afterwards would never be evaluated at all for exactly the charge that has been
stuck longest.

Escalation is measured from `charges.created_at`, which is written _before_ the
rail is called by construction — so it is the age of the payer's exposure and
not of our bookkeeping.

### The one place a composite replaces a leaf's classification

When the rail will not answer a charge that is already past the horizon,
`rail_did_not_answer` logs the rail's error and escalates with
`JobError::Exhausted` instead of returning it. ADR-0011 permits it here for one
reason: `Exhausted` says something _truer_ about a rail that will not answer a
day-old charge than the rail's own transient error does. Nothing else the
composite wraps is like that.

The guard is `JobError::Provider` and nothing else, and that is a fix rather
than a style choice. Written as a wildcard, the arm swallowed `Poisoned` — a row
this build cannot interpret, `Retry::Never`, a bug — and re-published it as
`Category::Rail`, retried hourly with an alert, forever, on work no retry can
complete; and it swallowed `Db`, whose own retry policy exists so the worker and
the API cannot disagree about whether Postgres is transient. Both now propagate
untouched.

Without the escalation at all, `ProviderError::Unavailable` is only
`Severity::Warn`, so a status endpoint answering `503` on every rung rode the
ladder quietly past the horizon forever: no `unresolved`, no alert, nobody
reconciling a charge a payer may have paid.

**The same exception, at any age, for an answer only a person can act on**
(vaam-apps/vpay#313, ADR-0011's 2026-10-23 amendment). An adapter raises
`ProviderError::NeedsReconciliation` when it has understood the rail and asking
again cannot change the answer. Today that is `notchpay`, for three cases:

- a `complete` for a sum that is not the charge's;
- an initialize `409` for a charge that lost Notch Pay's `trx.…`;
- a charge with no `trx.…` to read by. `orange_money`'s missing `pay_token`
  is the same case.

`rail_did_not_answer` escalates on it before the horizon arm is consulted.
`resubmit_charge` escalates on it from `submitting` too, through the shared
`needs_an_operator`: the adapter's sentence is logged at `WARN` by charge,
then `escalate_to_unresolved` runs. The arm matches the leaf's **variant** and
nothing else. A worker reading the leaf's text, or its code, would be a second
oracle beside `Classify`, which is what ADR-0011 exists to prevent.

Three consequences are easy to miss:

- **The resubmit job escalates once and then finishes.** Its `Exhausted` brings
  it back in an hour. On that run it finds the charge outside `submitting` and
  returns `Done` without calling the rail, so exactly one initialize was ever
  sent. The poll job carries the hourly alert from there.
- **A submit's attempt row stays unanswered.** `submit_again` records
  `NeedsReconciliation` with `record_unresolved_submit`, `status_code` `NULL`,
  because an answered `submit` row beside a live charge is what
  `recovery_step` reads as `Advance`.
- **A read's attempt row says "answered".** `read_failure_status` writes the
  sentinel `0`, because the short `complete` _was_ answered (#314). This
  over-claims in one place: a charge with no rail key material is refused
  before any request.

`backends/tests/integration/tests/worker_recovery.rs` proves the path:

- `a_short_collection_is_unresolved_on_the_first_poll_and_an_unreadable_answer_is_not`
  runs at the production 24-hour horizon, and keeps a `Malformed` beside the
  escalated charge to show it stays on the ladder;
- `a_short_collection_the_worker_escalated_still_settles_on_a_later_answer`;
- `a_one_call_charge_whose_resubmit_lost_its_answer_is_escalated_and_never_prompted`,
  which replaced
  `a_duplicate_no_submit_can_resolve_is_unresolved_by_its_resubmit_and_never_resent`
  on 2026-10-23, when ADR-0032 made a Notch Pay `409` with no `submit` row
  behind it a clean decline (§ "A two-step rail's resubmit prepares first").
  The escalation it pins now reaches only a charge a one-call build
  submitted, and the attempt row that stays unanswered is the `prepare` row.

`escalate_to_unresolved` never returns `Ok`. Its `Result<Outcome, _>` return
type exists so a caller can `return escalate_to_unresolved(…).await;` from a
function that otherwise produces outcomes, and so the state write can propagate
a real `DbError` with `?` instead of being swallowed into the exhaustion — a
database failure here is a database failure, not an escalation. The write is
skipped when the charge is already `unresolved`, which is what makes the hourly
re-escalation idempotent: the alert repeats, the row does not move, and
`charges.updated_at` keeps naming the last time anything actually changed.
`a_second_hourly_poll_of_an_unresolved_charge_re_alerts_without_writing_it_again`
asserts the timestamp _and_ the alert — a no-op that also stopped alerting would
satisfy half of that sentence.

### Resubmit and escalate is a real non-determinism

Both `Resubmit` arms — the one in the crash-recovery block and the one in
`recover` — go through `resubmit_then_escalate_if_late`, because they are the
same decision reached from different evidence and only one of them used to know
about the horizon. Neither did the right thing at 24 hours: a `submitting`
charge whose rail answers `404` forever cycled resubmit → ladder → resubmit,
never `unresolved` and never alerting, which is the one outcome
[reconciler.md](../flows/reconciler.md) rules out for a charge that has been
live for a day.

The resubmit row is committed first and the escalation second, in two
transactions, and the escalation moves the charge to `unresolved`. So the
resubmit job usually finds the charge outside `submitting` and returns
`Outcome::Done` without calling the rail: past the horizon the escalation
ordinarily _supersedes_ the resubmit rather than running alongside it. A
concurrent worker that claims the resubmit between the two commits does send it,
under the charge's existing reference. Both orders are safe — the reference
never changes, and `escalate_to_unresolved` is idempotent — but this is a real
non-determinism and not a detail: what the horizon guarantees is the alert and
the hourly poll, not that a 25-hour-old charge is resent. That is deliberate.
Once a human is reconciling a charge against the rail's settlement statement,
whether to push another submission at it is their call, not a queue's.

### What a refused answer is recorded as

`provider_requests.status_code` has three encodings — `NULL`, the `0` sentinel
(`STATUS_CODE_NOT_CARRIED_BY_THE_PORT`), a real HTTP status — and the worker
chooses between the first two for an attempt that **ended in an error**, in two
different functions, by operation. The row means different things to its
readers: `recovery_step` branches on a `submit` row and on nothing else, and no
reader looks at a `query_status` row at all
(`vpay_db::provider_requests`, § "What reads these rows").

```mermaid
sequenceDiagram
    participant W as worker (handlers.rs)
    participant A as adapter
    participant P as provider_requests
    participant C as charge and intent
    participant R as recovery_step

    Note over W,P: a status read the adapter refuses
    W->>P: insert_pending(query_status), status NULL
    W->>A: query_status
    A-->>W: Err(Malformed) — the rail answered, the adapter will not act on it
    W->>P: record_read_failure: status 0, responded_at now, error_kind provider_error
    Note over P,R: nothing reads a query_status row

    Note over W,P: a resubmit the adapter refuses
    W->>P: insert_pending(submit), status NULL
    W->>A: submit
    A-->>W: Err(Malformed) — fate unknown
    W->>P: record_unresolved_submit: status stays NULL, error_kind provider_error
    R->>P: latest_submit_attempt
    P-->>R: status NULL, so Unanswered
    R-->>W: Poll, never Advance

    Note over W,P: a resubmit the rail declines
    W->>P: insert_pending(submit), status NULL
    W->>A: submit
    A-->>W: Err(Rejected) — a decision
    W->>C: settle_failed_with: charge failed, intent back to the payer, payment_failed event
    W->>P: record_declined_submit: status 0, error_kind charge_declined
    Note over C,R: a failed charge is not polled
```

```mermaid
stateDiagram-v2
    [*] --> Pending: insert_pending, before the call
    Pending --> Accepted: adapter Ok, status 0
    Pending --> Declined: adapter Err Rejected, charge failed first, then status 0 plus charge_declined
    Pending --> Unresolved: any other adapter Err, status NULL plus error_kind
    Declined --> [*]: the charge is terminal, nothing reads the row
    Accepted --> Advance: recovery_step reads Answered, charge leaves submitting
    Unresolved --> PollOrResubmit: recovery_step reads Unanswered
    note right of Pending
        Only a decline is written answered,
        and only after the charge is failed.
        Recovery reads an answered row on a
        submitting charge as: the rail took it.
    end note
```

| `ProviderError`                 | `submit` row | `query_status` row                  | Why                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------------------- | ------------ | ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Malformed`                     | `NULL`       | `0` + `provider_error`              | A read: "the rail answered something this adapter cannot act on". A submit: fail-closed, the charge's fate is unknown — MTN's unfollowed `307` is `Malformed` for exactly that reason.                                                                                                                                                                               |
| `NeedsReconciliation`           | `NULL`       | `0` + `charge_needs_reconciliation` | A read: the rail answered and the adapter refused it for good (Notch Pay's short `complete`), with one over-claim — a charge with no rail key material is refused before any request. A submit: fail-closed — Notch Pay's unresolvable `409` (`Malformed` until 2026-10-23, vaam-apps/vpay#313). Either way the worker escalates the charge to `unresolved` at once. |
| `Rejected`                      | `NULL`       | `0` + `charge_declined`             | A read: the rail decided. A submit: a decline — the worker fails the charge first, then records the row answered; recorded before that, recovery would read it as acceptance.                                                                                                                                                                                        |
| `Transport`                     | `NULL`       | `NULL`                              | A union the port cannot split: "never reached the rail" and "the rail answered `5xx`/`408`/`429`".                                                                                                                                                                                                                                                                   |
| `Config`                        | `NULL`       | `NULL`                              | Also a union: refused before any request, or a `4xx` the adapter reads as our own misconfiguration (Orange's `404`, MTN's `500` with a configuration code).                                                                                                                                                                                                          |
| `Unsupported`, `NotImplemented` | `NULL`       | `NULL`                              | Raised before a socket opens — the `NULL` encoding's own example.                                                                                                                                                                                                                                                                                                    |

**Why a read may say "answered" where a submit may not.** A read moves no
money, so `NULL` on one is not evidence of anything in flight; the only thing it
can still do is send an operator, or a future sweep, looking for money that is
not there. A `submit` row is recovery's input: any status becomes
`RecoveryAction::Advance`, "the rail accepted the submit and only our
bookkeeping is behind", and that is false of every error a submit can end in.
`vpay-api`'s `finish_confirm` and the refund path make the same choice for
`Malformed` and `Transport` on the first submit and on a refund.

**Why there is a row at all for `Config`.** The row is written _before_ the
call, so an adapter that refuses before it opens a socket has already left one.
Deleting it would erase the evidence the write-before-network ordering exists to
keep, and would need a repository operation that does not exist; `NULL` plus
`misconfigured` already reads as "refused before or because of a bad credential"
([unresolved-charges.md](../runbooks/unresolved-charges.md)).

**What is not exact, and why it stays that way.** A `ProviderError` does not say
whether anything was sent, and ADR-0002 keeps the rail's status line out of the
port. So the read column under-claims for `Transport` and `Config` (a `5xx` the
rail did send is `NULL`), and over-claims in one formally reachable case:
`vpay_provider::http::path_segment` raises `Malformed` "for a request that never
left the process" for a `trx.…` reference made only of dots, reachable only if
Notch Pay returned one. Both cost an audit row's precision on a read; making
either exact means the port carrying what was sent, which is its own decision.
It is tempting to say `Malformed` "by construction means the rail did answer".
That is true of every response-parsing site on these two paths and not of the
two documented uses for a request that never left the process —
`path_segment` above, and `parse_destination` (a refund's destination), which
`query_status` and `submit` never reach.

**A declined resubmit fails the charge, and only then is its row answered.**
This section called that an open gap until 2026-10-21: `vpay-api`'s confirm path
fails the charge in the handler that records a decline, and the worker's
resubmit did not — `Rejected` is `Retry::NewAttempt`, the loop finished the job,
and the charge stayed `submitting`. Measured the same day against a rail that
declines every submit and answers `404` to every read: the charge was resubmitted
after every third poll (submits 1, 2, 3, 4 at steps 2, 6, 10 and 14 of sixteen,
eleven status reads between them), and the intent stayed
`requires_payment_method` with no reason, for as long as the charge lived — the
24-hour horizon was the only end to it, and it ends in `unresolved` and an alert
about a charge the rail had declined. Now `submit_again` calls
`settle_failed_with` — one transaction: charge `failed`, intent back to
`requires_payment_method` with the failure pair, one `payment_intent.payment_failed`
event — and then marks the row answered, and raises the error unchanged so
`log_failure` still counts it, a blocked partner account still pages, and
`Classify::retry` still decides `Terminal`. The order matters: settle first, so
the crash window leaves a terminal charge beside an unanswered row (nothing
reads it) and not a `submitting` charge beside an answered one (which
`recovery_step` reads as `Advance`).

**Why a decline of a resubmit can be trusted.** A resubmit happens only when the
table says nothing was ever sent, or after three consecutive `NotFound` reads
over the window, so the rail has no record of the reference; and the port's
contract is that a duplicate is reported as `Submitted`, never as an error. A
`Rejected` is the rail declining _this_ request. The assumption is the same one
`vpay-api` makes for a first submit, and the same weakness: a rail that declines
a duplicate instead of reporting `Submitted` breaks the contract, and a terminal
charge is not polled, so vpay would not see a payment that rail then took. All
three shipped adapters answer a duplicate as `Submitted` (MTN's `409`, Notch
Pay's "already processed"; Orange is never resubmitted). _(This said "Notch
Pay's `AlreadyExists`" until 2026-10-23. Since ADR-0032 Notch Pay's `submit` is
process alone, and its initialize `409` is answered by `prepare`, where it is
a decline only when no `submit` row exists — a decline vpay proves from its
own rows rather than takes on the port's contract.)_

**The API's confirm has the same order now.** This section said the ordering was
the worker's alone: `vpay-api`'s `finish_confirm` recorded the row answered and
_then_ called `persist_decline`, two commits, so a crash — or a refused
settlement, which needs no crash — left a `submitting` charge beside an answered
row, the pair `recovery_step` reads as `Advance`. It was pointed out in review of
#316 and measured the same day: with the settlement refused by the database, the
confirm answered `503` and left `0` + `charge_declined` beside a `submitting`
charge, and against a rail that declines and then has no record, that pair was
advanced to `submitted` on the first poll and read at every rung after, never
failed and never resubmitted. `finish_confirm` now fails the charge first, so a
refused settlement leaves `submitting` and unanswered — the state a crash before
the answer leaves — and the worker resubmits into the same decline and fails it
(`a_declined_submit_whose_settlement_was_lost_is_failed_by_the_worker`). The
other direction, a row that cannot be completed _after_ a settled decline, no
longer fails the request: the charge is terminal and the merchant's answer is the
decline, so it is logged and the row stays pending. The _accepted_ arm keeps its
order — row first — because there the pair is `Advance`'s own input.

**What stays as it was.** A `Rejected` on a status _read_ does not fail the
charge: Notch Pay raises it "only for our own refused keys", which is a fact
about our credentials and not about the payment. Only the resubmit's `Rejected`
is a decision about the charge.

Seen on 2026-10-21 against Notch Pay's real sandbox (RFC-0012 step 5): eleven
reads of one charge, each a `complete` whose `amounts.total` the adapter
refused, written as `NULL` — "no answer" for reads Notch Pay had answered.
Since 2026-10-23 that answer is `NeedsReconciliation` and the charge is
escalated on the first such read, so there is one such row and then one an
hour (vaam-apps/vpay#313).
[verification/2026-10-21-provider-requests-refused-answers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-provider-requests-refused-answers.md)
is the measurement.

## Recovering a `submitting` charge

`recovery::recovery_step` is
[crash-safety.md](../flows/crash-safety.md)'s "Recovering a `submitting`
charge" table as one pure function. The whole of it is a disambiguation:
`submitting` covers two physically different situations — "we crashed before the
POST" and "the POST went out and the answer was lost" — and `provider_requests`
is the only evidence that tells them apart.

**The flow shape decides first.** On a redirect rail the payer cannot act until
they are handed a URL, and the URL is handed over only _after_ the rail's key
material is committed ("the commit is the gate on the redirect"). So a redirect
charge still in `submitting` is one nobody could have paid, and — because the
`pay_token` needed to ask the rail about it was in the response we lost — one
nobody can ever ask about either. That reference is dead: fail it and let the
merchant open a new PaymentIntent. Polling it instead produces
`ProviderError::Config` on every rung of the ladder forever, which is a dead
letter dressed up as an outage. The branch is on `ProviderFlow`, a capability
_value_, never on a rail code (ADR-0002).

**The precondition is that the charge is in `submitting`**, and it is
`RecoveryAction::FailDeadOrder` that makes it a precondition rather than a
preference: on a redirect rail that answer is correct only while the payer has
not been handed a URL. Once the charge is `submitted` the URL has been handed
over, the payer may have paid, and failing the charge would discard a live
payment. A `NotFound` on a `submitted` charge is therefore handled as an
ordinary pending answer by the caller (`vpay_core::settle` answers
`Settlement::Stay` for the states past this one).

### Nothing younger than the window is recovered

`submitting` is not only the state a crash leaves behind. It is also the
ordinary state of a **confirm that is still running**: `vpay-api`'s
`insert_charge` commits the charge and its `poll_charge` job in one transaction,
calls the rail, and only then compare-and-swaps `submitting → submitted`
(`vpay_db::charges::mark_submitted`). A worker that claims that job in between
reads exactly the rows a crash leaves, and every branch of the table would then
move a charge out from under a live confirm, whose own compare-and-swap matches
no row and answers the merchant `500` `write_matched_no_row`.

That job was committed with `run_at = now()` until 2026-09-16. It is now
`now() + POLL_AFTER_CONFIRM_GRACE` (`vpay_provider::DEFAULT_REQUEST_TIMEOUT`,
twenty seconds), and `persist_submitted` pulls it forward to `now()` in the
same transaction as the compare-and-swap. The guard below did its job
throughout — no charge was ever moved out from under a confirm — but the
_cost_ of the guard firing was not paid attention to: a worker that claimed a
fresh poll job inside the confirm's rail call answered `Wait`, which asks the
rail nothing and parks the job for the rest of the sixty-second window, so a
charge that reached `submitted` five seconds later sat settleable and unasked
about for another fifty-six. Measured against a real stack on 2026-09-16 from
`sdks/rust/tests/live_refunds.rs`, whose sixty-second settlement ceiling is
what caught it; see `docs/status/verification/`.

That is not hypothetical. Step 8's demo hit it in four walkthrough runs out of
six on a loaded machine, with the confirm's rail call taking 3.7 seconds: on the
push rail the merchant was told the confirm failed and was then delivered a
`payment_intent.succeeded` webhook; on the redirect rail `FailDeadOrder` killed
a live order as `provider_unavailable`, with `failure_raw` saying the payer
"was never handed a redirect URL" while the confirm held exactly that URL
(`docs/plans/step8-notes/lane-a.md` §3, `lane-g.md`).

So the first question the table asks is not what the evidence says but whether
the charge is old enough for the evidence to mean anything, and the answer is
`RecoveryPolicy::not_found_window` — the same sixty seconds the `Unanswered`
row already waits before concluding a rail never received a charge, and three
times `vpay_provider::DEFAULT_REQUEST_TIMEOUT`, which bounds how long a confirm
can be inside its rail call. Younger than that, every branch answers
`RecoveryAction::Wait`: the poll writes nothing, does not ask the rail, and
comes back **once**, when the charge is old enough.

That "once" is the whole of the arm's arithmetic. `Wait` carries
`not_found_window - charge_age` (clamped into `[0, window]`, so a row whose
`created_at` leads the database's `now()` waits one window rather than one
skew), and the handler reschedules at that plus a one-second margin. It used
to reschedule at `poll_delay(0)` — ten seconds — and that was not free:
`vpay_db::Jobs::claim` increments `jobs.attempts` and `poll_delay` is indexed
by that count, so a genuinely crashed charge spent **six** claims waiting the
window out and began its real recovery at `poll_delay(6)`, two minutes a rung,
with the fast end of the ladder already gone. With one wait it costs one
claim: the second claim is the first real recovery pass, and the rung after it
is `poll_delay(1)` — twenty seconds. The cost of the guard to a crashed charge
is therefore the window itself and one rung of the ladder, not six.

That "one claim" is what the worker does on its own. A parked `Wait` is still
a future job, and the callback route's pull-forward (`PULL_FORWARD_FLOOR`, ten
seconds) applies to any job more than ten seconds out — a sixty-second wait
qualifies. So a rail's duplicate notifications, or anyone holding the
reference, can force extra claims inside the window; each asks the rail
nothing and moves no state (the `Wait` arm is the one that touches neither),
but each spends an attempt, and the rung after the window is then later than
twenty seconds. Nothing is lost — the 24 h horizon still escalates and no
attempt count dead-letters — and it is recorded here rather than clamped
(review of lane H, 2026-09-04). The same review noted that `run_loop`'s
`queue_age` gauge subtracts Postgres-written `run_at`s from the host clock:
observability only, decides nothing, and a drifted fleet would report a false
backlog on exactly the metric an operator would use to notice the drift.
_(Fixed 2026-09-23, ADR-0026: the subtraction moved into SQL,
`vpay_db::Jobs::oldest_runnable_age`, and `queue_age` no longer takes a
`now`. The same change put every job's first `run_at` on the database's
clock — the seeds, the backstop scans' re-enqueues, a resubmission's poll and
job, every fan-out's delivery jobs, and a delivery's `next_attempt_at` — so
no decision in this crate reads this host's clock against a
Postgres-written instant any more. `docs/adr/0026-the-database-clock-schedules-jobs.md`
§ D6 names the instants that deliberately stay on it, and why.)_

Three things about that shape are deliberate:

- **It is one predicate, in the pure function**, not a test at each call site.
  `recovery_step` is reached from both the crash-recovery block and `recover`
  through the same `recovery_action` helper, and a guard written twice is a
  guard one caller can lose — which is how the `Unanswered` row came to have a
  window and the other two rows none.
- **The clock is `charges.created_at`**, not the first
  `provider_requests.sent_at`. The branch this most has to protect is
  `SubmitAttempt::Never`, where there is no attempt row at all, so a clock read
  from `provider_requests` is `None` exactly when it is needed. `created_at` is
  written by Postgres' own `now()` inside the confirm's first transaction,
  before any network call by construction (`vpay_db::NewCharge`), so it dates
  the window from the moment the race opens; it is the same column
  `past_the_horizon` measures the 24-hour escalation from.
- **And it is Postgres' clock at _both_ ends.** The guard shipped comparing
  `created_at` against `OffsetDateTime::now_utc()` on the worker host, which is
  a different machine: a worker sixty seconds ahead of the database measured
  every charge as a minute older than it was, so every live confirm passed the
  guard and the whole thing was a silent no-op — on precisely the deployment
  whose fleet clocks had drifted, and with nothing in the data looking wrong.
  The age now comes from `vpay_db::Charges::get_by_id_as_of`, which selects
  `now()` on the same statement that reads the row
  ([vpay-db.md](vpay-db/charges-and-settlement.md#the-charge-read-carries-postgres-clock)), and
  `recovery_step` takes **durations** rather than instants, so there is no
  parameter left for a caller to read off the wrong clock. `past_the_horizon`
  takes the same age; its skew was the milder direction (escalating early,
  waking an operator) but it was the same subtraction. `first_not_found_at` is
  stamped from that clock too, so the streak's own window is on it as well.
- **The cost is stated rather than hidden.** A charge orphaned by a genuine
  crash now waits up to a minute for its first recovery pass. It is live and
  queued either way, and a payment nobody can double-charge loses nothing by
  being asked about a minute later — whereas the alternative reading loses a
  live order. The deferral cannot swallow the horizon: a charge younger than
  sixty seconds is not twenty-four hours old.

The alternatives were a delayed first rung (`run_at = now + first_rung`, which
weakens crash recovery by the same delay _and_ leaves the race open for any
confirm slower than the rung) and a lease the confirm holds on the charge
(more correct, and a schema change plus a second failure mode when the holder
dies). The age guard is the smallest change that closes it and reuses a number
the table already carries.

**A count alone is not enough** for the "the rail never received it" conclusion.
Three polls can happen in under a second on the first rungs of the ladder, and a
rail that is merely slow to index a new charge would look identical to one that
never got it. `RecoveryPolicy::not_found_streak` and `not_found_window` are both
required, never either.

`RecoveryPolicy` is a plain struct with a `Default`, deliberately not a
`#[cfg(test)]` seam: AGENTS.md's first rule is that no test double may be
reachable from a shipping binary, and "the tests override the policy" is only
honest if the tests override the _same_ value production uses. An integration
test asking for `not_found_window: 50 ms` exercises the identical code path a
deployment runs at 60 s, with no sleeps.

### A two-step rail's resubmit prepares first

**Added 2026-10-23
([ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md)).**
On a rail declaring `SubmitSteps::PrepareThenSubmit` — `notchpay` —
`resubmit_charge` calls `prepare` before `submit` when the charge holds no key
material (`needs_prepare`: `provider_ref_extra IS NULL`, which only
`Charges::record_prepared` writes while a charge is `submitting`).
`prepare_again` has `submit_again`'s shape: a `prepare` row first, then the
call; on success `record_prepared` commits the reference and only then is the
row answered, and the `submit` that follows reads the reference from the
charge. A charge that already holds it goes straight to `submit`: a previous
run prepared it and crashed before the prompt.

`next_submit_attempt` returns the attempt number and `PriorSubmits` from the
same read, `latest_submit_attempt`: no `submit` row is `PriorSubmits::None`,
proof that nothing ever asked the rail to prompt this charge, because every
build writes that row before every submit call. The `prepare` carries the
attempt number of the `submit` it precedes.

| `prepare` answered    | `prepare_again` does                                                                                                                              |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| the reference         | commits it, answers the row, and the resubmit goes on to `submit`                                                                                 |
| `Rejected`            | `settle_failed_with`, then the row answered `charge_declined` — the declined-resubmit order. On Notch Pay: a `409` with no `submit` row behind it |
| `NeedsReconciliation` | the row left unanswered with its `error_kind`; `resubmit_charge` escalates through `needs_an_operator`. On Notch Pay: a `409` with a `submit` row |
| anything else         | the row left unanswered with its `error_kind` (`record_unresolved_submit`); the ladder retries                                                    |

A one-call rail never reaches `prepare_again`, and its resubmit writes the
same rows it always did. `worker_recovery.rs` proves the two-step paths
against WireMock's Notch Pay and a real Postgres, with the stub's request
journal asserted in each:

- `a_prepare_whose_answer_was_lost_fails_the_charge_and_never_prompts` — no
  process call in the journal;
- `a_prepared_charge_whose_prompt_never_left_is_prompted_without_initializing_again`;
- `a_prepared_charge_whose_prompt_lost_its_answer_is_read_by_the_reference_it_holds`;
- `a_never_sent_two_step_charge_is_prepared_committed_and_then_prompted`;
- `a_one_call_charge_whose_resubmit_lost_its_answer_is_escalated_and_never_prompted`;
- `a_one_call_charge_whose_submit_lost_its_answer_is_escalated_by_its_poll`.

## The customer retention sweep

`sweep_idle_customers` (S4a, migration `0034`) — a singleton on the dedupe key
`sweep:customers`, seeded at boot with the other four (five since 2026-10-22) and rescheduling itself
hourly. What it deletes and why is
[`../flows/customers.md`](../flows/customers.md); this is why it is a job of
its own and how it is shaped.

### Why it is not a fifth statement inside `sweep_expired`

It runs on the same hourly schedule and its healthy answer is zero too, which
is exactly the argument that put _checkout-session expiry_ inside that job.
What separates this one is what a failure means. `sweep_expired`'s three
statements are bounded deletes of vpay's own bookkeeping — idempotency
records, client-assertion `jti`s, dead workers' leases. This one erases a
merchant's personal-data records and emits a merchant-visible event for each.

Sharing a job would report a failing customer sweep as "the housekeeping sweep
is unhealthy", with an idempotency-key count it has nothing to do with in the
same log line, and would put a merchant-visible event behind the same lease as
an internal delete.

### The shape is `expire_due_sessions`', for its reasons

A page (`CUSTOMER_PAGE`, a hundred), then a transaction per row: the event's
`data` is the **rendered** wire object, and only `vpay-api` knows that shape,
so the row has to be read and rendered before the write that describes it. One
customer's failure is logged at `WARN` and the pass moves on; the customer
stays, so the next pass retries it. The `WARN` names the customer id and its
merchant and **no identifier of the payer's** — `CustomerRow`'s `Debug`
redacts all three, which is why the log line takes `%row.id` rather than
`?row`.

The guard is re-evaluated inside the delete's own transaction rather than
trusted from the page: a merchant can create an intent for the customer
between the read and the write, and a customer a payment was just taken from
must not be erased on the strength of a read taken before it.

Progress-conditional immediate rescheduling, exactly as `sweep_expired` and
`handle_fan_out` do — otherwise a deployment with more than one page of idle
customers drains at a hundred an hour.

### `CUSTOMER_IDLE_AFTER` is not configurable, deliberately

Twelve months, expressed as 365 days. A retention period is a promise vpay
makes to a **payer**, and a deployment that could shorten it from a YAML file
would be one where that promise depends on an operator nobody audits. ADR-0003
draws the same line for the checkout session's 24 hours.

The 365-day approximation of "twelve months" is deliberate too: a calendar
year needs month arithmetic to be exact across leap years, and the difference
is at most a day at the end of a twelve-month horizon, while the thing that
actually decides whether a customer survives is whether a merchant used it —
measured in weeks.

### `JobKind::from_wire` had a hand-maintained list, and this job found it

Recorded because it is the failure mode this crate is most exposed to and it
was live for exactly one commit. `JobKind::as_wire_str` is an exhaustive
`match`, so a variant added to the enum without a wire spelling does not
compile. `from_wire` held a **private copy** of the same list, and
`SweepIdleCustomers` was missing from it.

The result was silent and total: the row was written, claimed, and
dead-lettered as _"`sweep_idle_customers` is not a job kind this build knows;
the row was written by a different version"_, with `alert = true`, for a kind
this build ships. The sweep never ran and every log line blamed a phantom
deployment skew. `cargo build`, `just clippy` and all ten `verify` gates were
green.

The list is now `JobKind::EVERY`, a `pub const` that
`the_kinds_are_exactly_the_check_constraints` compares against migration
`0034`'s own `kind_is_known` — so the omission is a four-millisecond unit-test
failure. The test's own `KINDS` array _was a second copy_ of the same list,
which is precisely why it could not have caught this; it now aliases the
shipped constant. **There is no construction at 1.98.0 that makes a
string→enum parse exhaustive**, so the honest statement is that this is
test-enforced and not compiler-enforced, and `EVERY`'s doc says so.

What caught it in the first place was the integration suite driving
`vpay_worker::run_once` rather than calling the repository, and asserting the
job's **disposition** rather than only its effect: "the row survived" reports
a dead letter only by accident.

## The outbox drain

The process — the two transactions, the abandonment after five passes, the
alert-once property, the backstop and what it does not recover — is
[webhooks.md](../flows/webhooks.md), which states all of it in operator terms.
What belongs here is the code's own shape.

**One transaction per event, never one for the page.** A crash mid-page loses
nothing and duplicates nothing: the events already committed are `done`, the one
in flight rolls back whole, and the rest are still `pending`. The replay that
follows is absorbed by two database objects — the unique index
`webhook_deliveries_event_endpoint` means a re-run creates no second row, and
`jobs_dedupe_key` with `jobs::webhook_dedupe_key` means it enqueues no second
job — and both are absorbed _inside_ that transaction together with
`mark_fanned_out_in_tx`. Nothing here compensates, retries by hand, or
reads-then-writes.

The closing compare-and-swap is what makes the whole transaction safe to
replay. `mark_fanned_out_in_tx` answering `false` means another drain claimed
this event while we were building ours, so everything above it was computed
against a backlog entry that is no longer ours to claim: the transaction is
abandoned (`TxOutcome::Abandon`), and that is not a failure.

**Each event is attempted independently**, and its failure is counted in a
_separate_ statement — the transaction whose failure is being counted has rolled
back, so a counter inside it would roll back too and the event would be retried
forever at zero. A failure to _count_ a failure is logged at `warn` and
swallowed: the pass has already decided to continue, and it must not become the
thing that stops the drain.

`FanOutDisposition` has three values rather than a `bool`, because the third one
is real: a concurrent drain can fan the event out between this pass failing on
it and this pass counting the failure, and that is neither a retry nor an
abandonment. Splitting the disposition out of the handler is what makes "an
alert happens only on the transition to `failed`, and a row that was no longer
`pending` produces no alert at all" pinnable without a database — and those two
properties together are what make "99 poisoned events cost 99 alerts, not 99 per
pass" true.

**The immediate reschedule is conditional on progress**, not only on a full
page: a page of 100 events that all fail is not a backlog draining at full
speed, it is a tight loop against Postgres.

**The backstop's page has no per-row failure mode to isolate**, unlike the
drain's, and that is why it shares one transaction across its page. The read is
one statement, and every enqueue writes the same three fixed shapes — a `kind`
from `JobKind`, a `dedupe_key` built from a `Uuid` (and `jobs.dedupe_key`
carries no length CHECK), and a two-field payload. There is no operator-authored
value in any of them, so there is no equivalent of the 65-character
`endpoint_id` that made one merchant's configuration a total outage for the
fan-out. If a row-shaped CHECK is ever added to `jobs`, that argument stops
holding and this pass needs the fan-out's per-row isolation.

`handle_scan_deliveries` wraps its own pass only so that every one of the pass's
`?`s reaches the `alert = true` line — an early return added later cannot bypass
it. The loop's own disposition line reports the _job_; that one reports what the
failure means: the backstop behind every webhook delivery is not running, and a
backstop nobody notices has stopped is a backstop that is not there.

The parked-key `warn` names at most twenty deliveries; the count is always
exact and only the list is cut. A pass can read 500 rows, and 500 UUIDs on one
line is a log record most collectors truncate in the middle — losing the count
as well as the tail. The runbook's query enumerates the rest.

## Delivering one webhook

The order is what makes an attempt auditable: the body is rendered and hashed
_before_ the request, the digest is compared against the one the first attempt
that rendered and signed a body stored, and the outcome is written whether the
receiver answered or not.

`webhook_deliveries.payload_sha256` is written on the first attempt that
**rendered and signed** a body and `COALESCE`d thereafter. The body itself is
deliberately not stored: this is what makes "we sent exactly what we signed, on
every attempt" an observable invariant rather than a hope, at the cost of one
64-character column instead of a copy of every event body per endpoint. The
consequence for the code is the split between the two failure recorders —
`record_unsigned` stores no digest because nothing was signed, while
`record_no_response` stores one because the bytes _were_ signed and only the
answer is missing. Stamping the column on an attempt that never left the process
would make every later mismatch check run against a body no receiver ever saw.

A transport failure is recorded with `status_code = NULL`, which is how the row
says "the request went out and nothing came back" — distinct from a heard
refusal, and the one distinction this row must never blur. Since Step 7 the
excerpt carries the `reqwest` error's whole `source()` chain, exactly as
`jobs.last_error` does (ADR-0011's amendment): without it the column repeated a
URL the operator already had and omitted "connection refused". `vpay-db`'s own
`bounded_excerpt` keeps it inside migration `0022`'s `excerpt_length` CHECK.

An endpoint configuration no longer describes, or describes without a secret, is
recorded as an ordinary failed attempt rather than exhausted on the spot: a
rollout that briefly serves an older configuration then heals, and a removal
that is permanent exhausts through the ladder anyway. Sending unsigned is not an
option — an unsigned webhook is one no receiver may act on.

The event is rendered through `vpay_api::model::EventObject`, which is also what
`GET /v1/events` serves. That sharing is the point and not an economy: a
merchant who missed a webhook is told to re-read the event from the API, and two
renderers would let the fallback answer a different question from the one the
webhook asked.

`Endpoint`'s and `EndpointRegistry`'s `Debug` redact every secret down to a
count. The registry is held by the job loop for the process's whole life, so it
lands in any `{:?}` of the loop's state; a webhook secret in a log is a forged
webhook, because anyone holding it can sign a `payment_intent.succeeded` the
merchant's handler will believe. The count is kept because "is this endpoint
mid-rotation?" is a real question a runbook asks, and answering it needs no
secret.

The registry is keyed on `events.merchant_id` and **not** on `client_id`, which
is the key `vpay_api::v1::ResourceConfig` uses: `merchant_id` is the fan-out
key, one merchant may hold several OAuth clients, and a registry keyed the other
way would silently fan out to the endpoints of whichever client happened to be
looked up. Within a merchant the endpoints are sorted by id and duplicates
dropped, keeping the first — defence in depth, not the guard (boot-time
validation refuses a duplicate `id`), and it matters only because the
alternative is worse: two endpoints sharing an id collide on
`webhook_deliveries_event_endpoint`, so exactly one of them would be delivered
to and _which one_ would depend on iteration order.

### What is not checked here

**The URL, at boot.** `vpay_config::validate_webhook_url` is https-only under
livemode plus four stub markers (`wiremock`, `stub`, `mock`, `localhost`), and
it never inspects an address — it never could, because an address is not a
property of a configuration file.

~~There is **no runtime private/link-local filtering**, so a livemode operator
who configures `https://169.254.169.254/…` gets exactly that. A
resolve-then-connect check is TOCTOU unless `reqwest` is given a custom
connector, so the honest options were "nothing" or "a custom connector", and
the second is out of scope (decision 4 of the Step 5 plan).~~ **Since
2026-09-04 (Step 8, lane B) the address is checked at delivery instead**:
`vpay_worker::ssrf::vet` resolves the host once, classifies every answered
address in both families, refuses the delivery permanently if any is
non-public, and `pinned_client` pins reqwest to exactly those addresses with
`resolve_to_addrs` — the third answer the Step 5 plan's decision 4 did not
consider, needing no custom connector. Three residuals stand and are named in
[webhooks.md](../flows/webhooks.md): the guard is on webhook delivery only,
NAT64 (`64:ff9b::/96`) is refused fail-closed, and the pin cost the shared
connection pool.

**Redirects** are refused by the client, not by this code
(`vpay_provider::http`): a 3xx therefore arrives as an ordinary non-2xx and
becomes a failed attempt, instead of replaying a signed event body at a host the
operator never configured.

### Two retry ladders, and why they do not share

`delivery_delay`, not `JobError::decision`. Polling asks a _rail_ what happened
to money; delivering tells a _merchant_ what already happened. The two have no
failure vocabulary in common: a merchant's `500` is not a `ProviderError`,
nothing about it is classified by ADR-0011's table, and pushing it through the
poll ladder's decision table would give a webhook receiver the rail's 24-hour
horizon and its hourly `unresolved` escalation. So delivery keeps its own ladder
and never consults `Classify::retry`.

`delivery_delay` returns `Option` rather than a final rung because "the ladder
ran out" is the `exhausted` transition of a `webhook_deliveries` row and must
not be expressible as another delay: a `Duration` return would make the seventh
failure and the eighth indistinguishable at the type level, and a delivery that
keeps rescheduling forever is a queue that never drains.

The exhaustion is `Severity::Error` with `alert = true` and **not** a
`JobError`: a merchant will never be told about this transition by vpay, so a
human has to tell them — but nothing is broken here, the receiver is, and the
_job_ did exactly what it was asked to. The row is the durable record
(`state = 'exhausted'`); the log line is what gets someone to look at it.

The budget constants (`WEBHOOK_CONNECT_TIMEOUT`, `WEBHOOK_REQUEST_TIMEOUT`) live
beside the handler that spends them rather than in the binary that builds the
client. They were once spelled in three places — the binary and the integration
suite's two helpers — and a change to the binary's pair would have left every
test exercising a client that no longer ships, with the suite staying green
saying so.

## Signing

`signing::signature_header` is the _sending_ half of the scheme
[webhooks.md](../flows/webhooks.md) names; the two SDK verifiers
(`sdks/rust/src/webhooks.rs`, `sdks/nodejs/src/webhooks.ts`) are the
specification it is held to, and it is the only place in the workspace that
produces the header.

**The signed payload is `t_text || "." || body`, and `t_text` is the literal
text written into the header** — not a number re-rendered on either side. The
verifiers pin this deliberately
(`the_hmac_covers_the_literal_t_text_not_a_re_rendered_number`), because a
sender whose `t` does not round-trip through an integer would otherwise produce
genuine deliveries that every merchant silently rejects. The module writes the
decimal rendering of `now.unix_timestamp()` once and signs that same `String`,
so the two cannot diverge here even in principle.

**`body` is the bytes that go on the wire**, hence `&[u8]`: the caller renders
once, signs those bytes, and sends those bytes. A signature computed over a
re-serialisation of the same JSON is a signature over different bytes the moment
a key order or a float rendering differs.

**One `v1=` per configured secret, in configuration order.** Rotation is "add
the new secret, wait, remove the old one"; during the overlap a receiver holding
_either_ secret verifies, because both verifiers try every `v1=` value. Emitting
only the newest would make rotation a flag-day.

Two things it deliberately does not do. **No constant-time anything**: signing
produces a value and never compares one, so there is nothing here for `subtle`
to protect — which is why this crate does not depend on it while the SDK does.
**No tolerance and no replay window**: those are the receiver's checks, and a
sender that tried to enforce them would only be describing its own clock.

Two edge cases are answers rather than defects. An empty `secrets` produces
`t=…` alone, which every verifier calls a _malformed header_ — there is no such
thing as an unsigned delivery a receiver should accept, so that is exactly the
refusal an endpoint configured with no secret deserves (and `handle_deliver`
records a failed attempt instead of reaching here). A pre-epoch clock writes
`t=-…`, which fails both verifiers' `^\d+$` rule; clamping to zero would be
worse, because the delivery would then be signed with a timestamp that is not
the one the sender believes and would fail the _tolerance_ check instead — the
same rejection, reported as something the merchant could plausibly debug.

`sign`'s error arm returns an empty string. `Hmac::new_from_slice` is infallible
for HMAC (it accepts a key of any length), but its signature is fallible for the
`KeyInit` trait's sake, `unwrap` is denied in this crate (ADR-0007), and an
empty signature cannot match any 32-byte HMAC and is dropped by both verifiers
as an empty `v1=` rather than treated as a candidate. Unreachable in practice;
the arm exists so the impossible case cannot become a panic in a payment path.

## Registering callback endpoints

`ensure_callbacks` (RFC-0013, migration `0051`) — the sixth singleton, on
dedupe key `ensure:callbacks`, seeded at every worker start with the other
five and due at once. `crate::callbacks` holds the plan, the pass and the
handler; the decision about one rail's endpoint list is the adapter's
(`ProviderAdapter::ensure_callback_endpoint`), and the schedule, the lock and
the marker are this crate's. [RFC-0013](../rfc/0013-vpay-registers-its-own-callbacks.md)
§ "As built" has the design and where it moved.

**The plan is projected, never read.** `CallbackPlan { deployment, rails }`
is built by `vpay-server` from `deployment.name` and each **enabled**
provider's `callbacks.register`, as `RailConfigs` and the endpoint registry
are: no handler reads a configuration document (ADR-0003). Where `register`
is unset, the binary takes the adapter's
`ProviderAdapter::default_callback_registration` through
`From<CallbackRegistrationDefault> for Registration`: `ensure`, except
`notchpay`, which is `off` since 2026-10-23
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-defaults-and-wrong-network.md)).
_(This said "defaulting to `ensure`" until then.)_ A rail absent from the plan
is not asked — absence means "not configured here", never "use the default",
because the default was applied where the YAML was read. `CallbackPlan::none()` is what the integration
suites pass, whose stub rails all declare `PerRequest`.

**Which rails a pass asks** is the adapter's capability, never a list here:
`Capabilities::callback_url_mode == Registered`, in the plan, and with a rail
configuration. Today that is `notchpay` alone. The marker is
`vpay:{deployment}:{rail}:default`; `default` is the one provider account
each rail has until RFC-0009 phase B.

**One transaction per rail, holding the lock.** `run_pass` opens a
transaction, tries `pg_try_advisory_xact_lock(vpaycbk)`
(`TxRepositories::try_lock_callback_registration`), and on `false` reports
`locked` and asks nothing. On `true` it calls the adapter inside the
transaction, so the lock is held across the rail's list and create and
released by the commit, a rollback, or a dropped connection. A rail's
failure leaves the transaction through `TxOutcome::Abandon`, whose rollback
is awaited, and not as the closure's error, which `UnitOfWork::transaction`
drops: sqlx sends a dropped transaction's `ROLLBACK` from the spawned task
that returns its connection to the pool, so a pass started straight after a
refused or unanswered one could find the lock still held and report
`locked` (2026-10-25, the `rust` job of vaam-apps/vpay#368). Per rail rather
than per pass, so a rail that spends its whole request budget holds one
pooled connection for itself only. The cost: two passes at once may split
the rails between them, each `locked` on the other's. The next pass catches
up, and no rail is ever checked by two at once, which is what Notch Pay's
non-idempotent create needs. `two_racing_passes_create_one_endpoint` makes
two creates with the lock removed.

**The handler never answers `Err`.** A dead-lettered singleton is parked at
`run_at = 'infinity'` with its dedupe key held, and `seed_singletons`' `ON
CONFLICT DO NOTHING` would never revive it. So every outcome is a
reschedule: `RETRY_SOON` (five minutes) when a rail answered `Transport` or
the database failed, `ENSURE_INTERVAL` (an hour) otherwise, a refusal
included — a revoked key is a person's to fix, and asking every five minutes
repeats the alert. What a failure changes is the log line:

| The pass found                               | Logged                                             |
| -------------------------------------------- | -------------------------------------------------- |
| `present`, `created`, `locked`, `off`        | `info`                                             |
| `drifted`, `foreign`, `missing`, `retirable` | `warn`, naming the endpoint ids                    |
| keys refused (`ProviderAccountBlocked`)      | `error`, `alert = true`                            |
| `Config` (a wrong base URL, a refused URL)   | `error`, `alert = true`                            |
| `Transport`                                  | `warn`; the pass comes back in five minutes        |
| `Malformed`, another `Rejected`              | `error`                                            |
| `Unsupported`, `NotImplemented`              | `warn`: the endpoint is the operator's to register |

Each rail checked is also one increment of
`vpay_callback_endpoint_checks_total{provider,state}` (`off` is not counted).

**The command shares the pass.** `vpay-server callbacks ensure [--check]`
calls the same `run_pass` under the same lock, with `check_only` forcing
`check` on every rail. Its exit status is `RailPass::has_endpoint`: non-zero
for `missing`, `locked` or `failed`, because a command that exits `0` on "did
not look" is one an operator stops reading.

## How this crate is tested

The **handlers are not unit-tested**, and that is deliberate. Every one of them
is a sequence of writes against real Postgres and a real rail; the only way to
test one in-process would be to introduce a fake pool or a fake
`ProviderAdapter`, and AGENTS.md's first rule forbids a test double reachable
from a shipping binary (ADR-0006 — the stub rail and the stub receiver are hosts
in configuration, reached over HTTP exactly as the real ones are). So the proofs
live in `backends/tests/integration/tests/`, which drives _these functions_
against a Postgres container and a WireMock container, reproduces kill point 1
by writing the state a crash leaves behind and kill point 2 and the mid-poll
crash by really killing the shipping binaries (`worker_kill9.rs`), and reads
the deliveries back from the receiver's own `GET /__admin/requests`.

The **pure parts are unit-tested and doctested here**, which is why they are
separate modules at all: the two ladders, the recovery table, the settlement
table (in `vpay-core`), the payload encoding, the signature, the rendering and
digest, `EndpointRegistry`, `fan_out_disposition`, `past_the_horizon` and
`read_failure_status` — whose one-line effect, the row it writes, and the decline
that fails a charge are four cases in `worker_recovery.rs` against Postgres and
WireMock:
`a_status_read_the_adapter_refused_is_recorded_as_answered_and_a_503_is_not`,
`a_resubmit_the_adapter_refuses_as_malformed_stays_unanswered_for_recovery`,
`a_resubmit_the_rail_declines_fails_the_charge_and_is_recorded_as_answered` and
`a_declined_resubmit_is_not_resent_by_the_poll_that_follows`
(§ "What a refused answer is recorded as").

The one place those two meet is the confirm/worker race: the age guard's
decision is a unit table (`nothing_younger_than_the_window_is_recovered`,
`a_young_charge_is_left_alone_on_every_shape_of_evidence`), and its effect is
three cases in `worker_recovery.rs` —
`a_young_push_charge_is_not_advanced_until_it_is_older_than_the_window`,
`a_young_redirect_charge_is_not_failed_as_a_dead_order_until_it_is_older` and
`a_confirms_compare_and_swap_wins_against_the_worker_that_claimed_its_poll_job`,
the last of which runs the shipping `run_loop` against the confirm's own
`mark_submitted` and asserts the confirm wins. Deleting the guard fails all
three, the last with the merchant-visible message itself: "no row in charges
matched ch_…, or it was no longer in the required state".

`vpay-worker` has **no `sqlx` dependency and cannot grow one**. Every statement
lives behind a `vpay_db` repository trait reached through `&dyn Repositories`,
and where two writes must commit together the handler calls
`UnitOfWork::transaction` and writes through the `&mut dyn TxRepositories` the
closure receives — so no `sqlx` type is nameable: the pool never leaves
`vpay-db` and the open transaction is opaque. See
[vpay-db.md](vpay-db.md#the-repository-seam).

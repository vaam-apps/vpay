# Ledger

Double-entry. Convention: `balance(account) = SUM(credit) - SUM(debit)`.
`merchant_payable` is credit-normal — a positive balance is money the merchant
received.

## Postings

**Capture of 5,000 XAF, no fee**

| Account            | Direction | Amount |
| ------------------ | --------- | ------ |
| `payer_clearing`   | debit     | 5000   |
| `merchant_payable` | credit    | 5000   |

**Capture with a 100 XAF platform fee**

| Account                | Direction | Amount |
| ---------------------- | --------- | ------ |
| `payer_clearing`       | debit     | 5000   |
| `merchant_payable`     | credit    | 4900   |
| `platform_fee_revenue` | credit    | 100    |

**Refund of 2,000 XAF** (fee not refunded — Stripe's default)

| Account            | Direction | Amount |
| ------------------ | --------- | ------ |
| `merchant_payable` | debit     | 2000   |
| `payer_clearing`   | credit    | 2000   |

## When refunds post

A refund is asynchronous, so:

- **On creation:** increment `amount_refund_pending` under a row lock. This
  must not be an application read-then-check, which races on two concurrent
  over-refunds. **Correction of the correction:** an earlier pass through
  this doc said a database CHECK claim was false, because at the time there
  was neither a database schema nor `schemas/vpay.cstack`'s grammar could
  express a cross-column constraint. The schema has since been implemented
  in raw SQL. `payment_intents` now carries `CONSTRAINT no_over_refund CHECK
(amount_refunded + amount_refund_pending <= amount)`
  (`backends/migrations/0003_create-payment-intents.sql:73`), proven to fire
  by `over_refund_is_rejected_by_the_database` in
  `backends/tests/integration/tests/postgres_smoke.rs` against a real
  Postgres 16.

  **Be precise about what this does and does not guarantee** (mirroring the
  comment block on the constraint itself in the migration). It **does**
  guarantee, unconditionally and including under concurrency, that no
  _committed_ row can ever end up over-refunded: two concurrent `UPDATE`s
  racing to increment `amount_refund_pending` still serialize at the
  database — the second writer blocks on the row lock Postgres's MVCC
  already takes for any `UPDATE`, then re-evaluates the CHECK against the
  first writer's committed value, so the second racing writer fails the
  CHECK instead of silently over-committing. It does **not** mean an
  application-level `SELECT ... FOR UPDATE` (or equivalent explicit locking)
  exists anywhere in this repo — nothing persists refunds yet, so there is
  no application code path that could even reach this constraint outside of
  a test issuing raw SQL directly. The row-lock-and-recheck semantics above
  are a property of the CHECK plus Postgres's own MVCC, not of anything vpay
  has written.

  **That last paragraph stopped being true on 2026-09-15 (RFC-0003 section 3),
  and the half that changed is precisely the half about application code.**
  `vpay_db::Refunds::create` writes the `refunds` row and increments
  `amount_refund_pending` in **one transaction**, so there is now an
  application path that reaches the constraint. It is still not a
  `SELECT ... FOR UPDATE`: there is no application read of the balance at all,
  which is stronger rather than weaker, because the increment is an expression
  over the row's own column and the row lock is the one any `UPDATE` already
  takes. What remains exactly as described is the guarantee and its mechanism.

  The refusal is `vpay_db::DbError::OverRefund`, its own variant rather than
  the `DbError::Query` an unclassified CHECK violation becomes:
  `Category::Conflict`, `409`, never retried. `Query` is `Category::Storage`,
  which on a refund would tell a merchant to re-send a request that can never
  succeed. `two_concurrent_refunds_race_and_the_database_refuses_the_second`
  in `backends/tests/integration/tests/postgres_smoke.rs` issues two 3,000
  refunds against a 5,000 capture with `tokio::join!` and asserts exactly one
  commits, the kind of the refusal, and the stored figures afterwards. **The
  mutation it exists for**: delete the `amount_refund_pending` increment from
  `payment_intents::reserve_refund_in_tx` and both commit, 6,000 pending
  against a 5,000 capture — measured on 2026-09-15 and reverted
  ([../status/verification/2026-09-15-refunds-write-path.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-refunds-write-path.md)).

  Separately, the only over-refund guard that exists in Rust today remains
  narrower and non-concurrent: `Money::checked_sub` in
  `backends/crates/vpay-core/src/money.rs` rejects an arithmetic result that
  would go negative (tested by `refunding_more_than_captured_is_rejected`),
  which stops a single refund larger than what remains captured but says
  nothing about two refunds racing each other.

  ~~**No ledger posting yet** — no capture and no refund has ever produced a
  `ledger_transactions` or `ledger_entries` row in any deployment.~~
  **Retired on 2026-09-15 (RFC-0003 sections 3-4).** That sentence had already
  been narrowed once, from "nothing in the application writes to the ledger
  tables today" to "a writer exists and nothing calls it"; two call sites call
  it now. `Settlement::apply_succeeded` posts the capture and
  `apply_refund_succeeded` posts the refund, each inside the transaction that
  settles the thing it records. What is true instead, and is narrower, is in
  section Status: a ledger row has still never been produced in any
  **deployment**, because no deployment has ever taken a payment.

- **On success:** in one transaction, decrement pending, increment refunded,
  write the ledger transaction. `vpay_db::Settlement::apply_refund_succeeded`
  does all three since 2026-09-15, plus the `invoices.amount_refunded` update
  it already did (issue #91's D5). Before that it did **only** the invoice
  half, so a refund moved the document and left the intent claiming the whole
  amount was still kept — which is why invariant 3 below had no code
  maintaining its left-hand side.
- **On failure:** decrement pending only. Nothing was posted, so **no reversal
  entry is needed** — which is why the reservation column exists rather than
  posting optimistically and unwinding.
  `vpay_db::Settlement::apply_refund_failed` is that path, and
  `a_failed_refund_releases_the_reservation_and_posts_nothing` asserts the
  ledger tables are untouched rather than holding a pair of legs that net to
  zero. A netting pair would satisfy invariants 1 and 2 and still be a ledger
  claiming money moved twice when it never moved at all.
- **On cancellation:** the same release, with the refund moving `pending` to
  `canceled` (`vpay_db::Refunds::cancel`). Nothing was posted, so nothing is
  reversed. **A cancel is only reachable for a refund no rail was given**
  (2026-09-16): releasing the reservation for one whose transfer is with the
  rail would let the same money be refunded twice, and the reservation is the
  only thing standing between a merchant and that second transfer.

## A rail-charged refund fee is reported, not posted

**Decided 2026-09-05 ([issue #46](https://github.com/vaam-apps/vpay/issues/46)),
and stated here because "it does not post" is a decision, not an omission.**

The `refund` object carries a `fee` — what the rail charged _us_ to move the
money back ([merchant-auth.md](merchant-auth.md)). It is **reported to the
merchant and posted nowhere.** None of the three postings above gains an
entry, `platform_fee_revenue` is untouched, and the refund posting stays the
two lines it is today.

Why not post it. A posting rule has to answer _who pays_, and that answer is
not vpay's: the integrator whose report opened the issue needs the fee to
follow fault (their platform eats it on a platform error, the merchant on
theirs), which is a marketplace judgement about a specific order, not
something a rail's response contains. Writing a rule now would mean choosing
one of those answers for every deployment. And there is a plainer reason:
**no rail reports a refund fee to this repository today**, so any posting rule
would be written against a number that has never existed and tested against a
fixture — see [../status.md](../status.md).

**The invariant that changes when it does post** is invariant 2 below,
`balance(merchant_payable) = Σ captures − Σ fees − Σ refunds`. `Σ fees` is
capture-time `platform_fee_revenue` today. A merchant-borne refund fee adds a
second kind of term to it, and the invariant would have to say which — at
which point invariant 2 also finally needs the per-merchant dimension
`AccountKind` still does not have (see below). Nothing in this repository may
start posting a refund fee without changing that line and the `AccountKind`
gap in the same commit; a fee that debits `merchant_payable` while invariant 2
still reads only capture fees is an invariant that quietly stops holding.

**What is deliberately not on the object either**, and belongs to the
integrator rather than to vpay: `fee_borne_by` and `fee_settlement_ref`. vpay
reports what the movement cost; who eats it is a marketplace decision.

## Invariants (intended to be asserted nightly — **none of them is**)

1. Per transaction: `SUM(debit) = SUM(credit)`, per currency.
2. Per merchant: `balance(merchant_payable) = Σ captures − Σ fees − Σ refunds`.
3. `amount_refunded` equals the sum of succeeded refunds for that intent.
4. Every succeeded charge has exactly one capture transaction.

_(This heading read "Invariants (asserted nightly)" until 2026-09-16. Nothing
schedules any of the four — there is no nightly job in this repository and
`vpay_db::Ledger::merchant_payable_balance`, which is what invariant 2 would be
read through, has no caller outside tests. Each one is asserted by cases that
run in CI, which is a different claim, and § Status below says which. The
heading is kept as the design's intent rather than deleted because the four
numbered statements are still what the ledger is for.)_

**Invariant 1 is deliberately not a database constraint, and won't become
one.** `SUM(debit) = SUM(credit)` is an aggregate over every `LedgerEntry`
row sharing a `transaction_id` — a row-level SQL `CHECK` evaluates one row
at a time and cannot see its siblings, so no schema grammar (raw SQL
included, not just `schemas/vpay.cstack`'s CrateStack subset) can express it
that way without a trigger. This invariant stays application-enforced, in
`vpay_ledger::Transaction::validate()`, tested by
`a_capture_with_a_fee_balances`, `an_unbalanced_transaction_is_rejected` and
— for the "per currency" clause — `a_mixed_currency_transaction_does_not_balance`
and `each_currency_balances_on_its_own_book`. The `LedgerTransaction` model's
own `GAP` comment in `schemas/vpay.cstack` says the same thing.

**"Per currency" is part of the check, and became so on 2026-09-15 because
the first writer made the gap reachable.** `validate()` used to sum minor
units across every leg whatever currency it was in, so 100 XAF debited
against 100 EUR credited balanced. While nothing wrote the ledger that was a
statement about an unreachable function; the writer takes a `Transaction`
whose `entries` field is `pub`, so a hand-built mixed-currency posting reached
`ledger_entries` — measured, by running
`a_mixed_currency_posting_is_refused_and_writes_nothing` (then in
`postgres_smoke.rs`, now in `vpay_db::ledger`'s own test module) against the
code before the fix and watching it commit. It was reachable from _any_
consumer at the time, through a `pub` trait method that no longer exists; it
is reachable only from inside `vpay-db` now, which narrows who could make the
mistake and not whether the guard is needed. `validate()` now balances each
currency in `Currency::ALL` on its own book and `LedgerError::Unbalanced`
names the currency that is short. Nothing in the schema could have caught
this: `currency_code` is per row, and per the paragraph above invariant 1 is
not a database constraint, so this function is the only guard there is.

**~~Invariant 2 has a modelling gap, surfaced while writing the design-sketch
schema in `schemas/vpay.cstack`.~~ Closed on 2026-09-15 by RFC-0003 § 4.**
The paragraph that stood here said, in full:

> `vpay_ledger::AccountKind` has exactly three variants — `MerchantPayable`,
> `PayerClearing`, `PlatformFeeRevenue` — with no per-merchant dimension.
> "Per merchant: `balance(merchant_payable) = …`" cannot actually be computed
> from that type as modelled: nothing says _which_ merchant a given
> `MerchantPayable` posting belongs to. Fixing this needs a new field on the
> Rust type (and the table that mirrors it), not a schema-only patch — adding
> a `merchant_id` column to the design sketch without a corresponding Rust
> field would be inventing structure the code doesn't have.

It was fixed in the order that paragraph demanded, and the order is the point.
`AccountKind::MerchantPayable { merchant_id: String }` is the new field;
migration `0045` is the table mirroring it; `model LedgerEntry` in
`schemas/vpay.cstack` declares the column only because the Rust field now
exists behind it.

**It is a variant payload, not a field on `Entry`**, because the two are
different claims. A field would admit a `payer_clearing` posting carrying a
merchant — meaningless, the clearing account is vpay's and pooled across
tenants — and a `merchant_payable` posting carrying none, which is the gap
reintroduced. `ledger_entries` mirrors the sum type with the CHECK
`ledger_entries_merchant_id_iff_merchant_payable`:
`(account = 'merchant_payable') = (merchant_id IS NOT NULL)`. That constraint
is multi-column, so `cratestack migrate baseline` is blind to it in both
directions, which is why `a_merchant_payable_entry_must_name_its_merchant` and
`a_pooled_account_entry_must_not_name_a_merchant` in `postgres_smoke.rs` write
both rows it refuses.

Invariant 2 is therefore computable for the first time, in two independent
implementations that the same test checks against each other:
`vpay_ledger::balance(entries, account, currency)` in memory and
`vpay_db::Ledger::merchant_payable_balance(merchant_id, currency_code)` in SQL.
**Computable is not the same as asserted nightly** — nothing schedules it, and
nothing posts to the ledger in the first place; see § Status.

## Status

**The refund `fee` posts nothing, and nothing posts it** — see the section
above. The column (`refunds.fee`, migration `0031`) and the wire field
(`vpay_api::model::RefundObject::fee`) exist and are asserted; ~~no application
code writes a `refunds` row at all~~ **— corrected 2026-09-16: `POST
/v1/refunds` writes one (RFC-0003 § 2). It does not write the `fee` column,
and logs a warning if an adapter ever hands it one, because filling that
column is a settlement-path change** — and no adapter can produce a fee to
write in the first place.

**Updated 2026-09-16: the reservation has a live producer, and it is what the
over-refund CHECK now refuses under real traffic.** `POST /v1/refunds`
increments `amount_refund_pending` in the same transaction as the row, so
migration `0003`'s `no_over_refund` is reached by a merchant request rather
than only by a test; the rail-failure path releases it, and the cancel does
too but only for a refund no rail was ever given — which is no refund this
route produces, because the attempt row is written before the transfer; and
nothing else moves, because a `pending` refund posts no ledger entries and has
nothing to reverse. **No refund has ever reached `succeeded` through this
route**, so the refund postings in `Settlement::apply_refund_succeeded` are
still reached by nothing a merchant can cause: the port has no refund status
read and there is no refund poll ladder (RFC-0003 open question 8).

Invariant 1 is implemented and tested in `vpay-ledger`
(`a_capture_with_a_fee_balances`, `an_unbalanced_transaction_is_rejected`),
and is intentionally application-only — see above. The over-refund guard
(not one of the four numbered invariants above, but the other constraint
this doc covers) now has a real database CHECK in addition to `Money`'s
Rust-level guard — see "When refunds post" above.

**Persistence: the writer exists and two settlement call sites call it
(2026-09-15, RFC-0003 sections 3-4).** This section said "persistence and
invariants 2-4 are not started" until 2026-09-15, then "the writer exists and
nothing calls it" for the half-day between wave 1 and wave 2. Both are
superseded:

- `vpay_db::ledger::post_in_tx` is the first statement in this repository's
  history to write `ledger_transactions` / `ledger_entries`.
  It runs inside the caller's transaction — there is deliberately no pooled
  variant, because a posting that committed apart from the settlement that
  caused it would be a ledger disagreeing with the charge.
- **It is `pub(crate)` and on no public trait.** It was briefly reachable
  from outside `vpay-db` through `TxRepositories::post_ledger_transaction_in_tx`,
  which let any consumer holding a `PendingTransaction` post an arbitrary
  balanced transaction against an arbitrary `charge_id` under an id of its
  choosing, with no settlement anywhere near it — while that trait's own doc
  claimed the opposite. The method is gone; the shape is
  `vpay_db::refunds::settle_in_tx`'s, and what a consumer can name is the
  business operation and never the raw double entry. The six cases that drive
  the raw writer moved into `vpay_db::ledger`'s own `#[cfg(test)]` module with
  it, because giving a test a public door is publishing a capability vpay does
  not have.
- **`Settlement::apply_succeeded` posts the capture and
  `apply_refund_succeeded` posts the refund**, each in the transaction that
  settles the thing it records. The capture posting is **two legs, not three**:
  no column in this schema holds a capture-time platform fee and no
  configuration computes one, so the call site passes `None` and
  `platform_fee_revenue` is never credited. That is a fact about this
  repository rather than a simplification, and
  `a_settled_charge_posts_its_capture_in_the_same_transaction` asserts the
  two-leg shape so that a fee model cannot land silently.
- **A ledger transaction id is minted.** `vpay_core::ids::ledger_transaction_id`
  (`lt_`) was added with migration `0046`'s
  `CHECK (char_length(id) BETWEEN 1 AND 64)` on both ledger tables — the two
  halves of the gap migration `0045`'s header recorded and left open.
- **`Transaction::validate()` is finally called by something that writes.** It
  runs before the first statement, and its failure is `DbError::Ledger` — an
  error the caller must handle, never an `expect`. That is what makes
  "invariant 1 stays application-enforced" a property of the write path rather
  than of a function nothing called; proven by
  `an_unbalanced_posting_is_refused_and_writes_nothing`, which asserts
  both the error **and** that neither table gained a row.
- Invariant 2 is computable — see the two implementations named above —
  and `two_merchants_payable_balances_do_not_mix` asserts it
  against a real Postgres for two merchants at once.
- **The caller's `transaction_id` is the idempotency key, and the duplicate
  it raises must not be swallowed inside the transaction that raised it.**
  `a_replayed_transaction_id_is_refused_and_adds_no_legs` pins the
  first half: a replay is a `UniqueViolation` on `ledger_transactions_pkey`
  and adds no legs, and a _different_ posting reusing a spent id is refused
  by the same key.
  `swallowing_a_duplicate_posting_inside_a_transaction_discards_the_whole_transaction`
  pins the trap in the second: Postgres aborts a
  transaction at the first failed statement and turns the following
  `COMMIT` into a `ROLLBACK` without raising, so a call site that catches the
  duplicate and commits anyway is handed `TxOutcome::Commit` while its
  charge, its event and its posting are all discarded. A settlement that may
  run twice has to abandon and re-read, or take a `SAVEPOINT` — not treat
  the violation as "already done, carry on". **It is a property of every write
  in `vpay-db`, not of the ledger**, which is why
  `swallowing_a_duplicate_write_inside_a_transaction_discards_the_whole_transaction`
  in `postgres_smoke.rs` pins the same thing for a duplicate `event_id`
  through the real `UnitOfWork` seam. The two posting call sites let the
  duplicate propagate; neither can raise one, because both mint a fresh id.

**Invariant 3 is maintained, and invariant 4 has one guard rather than two
(2026-09-15, RFC-0003 section 3).**

- Invariant 3 (`amount_refunded` = the sum of succeeded refunds for that
  intent) has code on both sides for the first time:
  `Settlement::apply_refund_succeeded` moves `amount_refunded` up and
  `amount_refund_pending` down in one statement, and
  `apply_refund_failed` / `Refunds::cancel` release the reservation without
  touching `amount_refunded`.
  `amount_refunded_is_the_sum_of_succeeded_refunds_after_two_partials`
  asserts the counter against a `SUM` over the rows, after two partials **and
  a failure** — the failure being what tells an implementation that adds every
  refund it sees apart from one that adds only the succeeded ones.
- Invariant 4 (one capture transaction per succeeded charge) is upheld by
  `apply_succeeded`'s compare-and-swap on the charge still being live, which
  is what stops a settlement running twice at all. It is **not** upheld by
  `ledger_transactions_pkey`: the transaction id is minted afresh, so the
  primary key cannot be a second, independent guard. A deterministic id, or a
  `kind` column and a partial unique index on `charge_id` (a bare
  `UNIQUE (charge_id)` is wrong — refunds post against the same charge), would
  add one. Which of those, if any, is a maintainer decision and is recorded in
  `vpay_core::ids::ledger_transaction_id`'s own doc rather than taken by the
  branch that wired the first call site.

  **That guard is asserted under concurrency, and "one guard" needs one
  correction (2026-09-15, money review).**
  `a_settled_charge_posts_its_capture_in_the_same_transaction` settles twice in
  sequence, which is not the shape production makes: a poll job and a rail
  callback reach `apply_succeeded` for one charge at the same moment, neither
  able to see the other's uncommitted write.
  `two_settlements_racing_one_charge_post_exactly_one_capture` in
  `postgres_smoke.rs` is that shape — its two `event_id`s differ on purpose, so
  `events_pkey` cannot stand in for the charge guard — and it holds: one
  `Ok(Some(_))`, one `Ok(None)`, one transaction, two legs.
  The correction is that widening the charge compare-and-swap to
  `WHERE id = $1` does **not** produce a second capture posting. The loser is
  refused by `payment_intents::succeed_after_submission`'s
  `status IN (SETTLEABLE_STATUSES)`, which does not contain `succeeded`, and
  the transaction aborts. What the widening destroys is the _answer_: the loser
  gets `DbError::WriteMatchedNoRow` where it should get `Ok(None)`, which a
  worker retries forever. The charge compare-and-swap is what makes the
  settlement **idempotent**; the intent guard is what makes it **safe**.

- **A refund settlement is one transaction, and that is asserted again
  (2026-09-15, money review).** `apply_refund_succeeded` flips the refund,
  moves both intent counters, touches the invoice and posts two legs; a partial
  commit of that is a refund a merchant is told succeeded with nothing
  recording the money leaving, or a ledger permanently short one refund. The
  claim used to ride on
  `two_refunds_against_one_invoice_add_up_and_an_over_refund_is_refused`, whose
  over-refund aborted the settlement from inside — and moving the guard forward
  to `Refunds::create` took the provocation away and the rider with it, while
  the same change made the transaction two statements longer. Measured: split
  `apply_refund_succeeded` into two commits and every refund and ledger case on
  that branch still passed, 11 in `vpay-db` and 14 in `postgres_smoke`.
  `a_refund_settlement_that_cannot_finish_rolls_back_the_flip_the_counters_and_the_posting`
  provokes migration `0042`'s backstop by hand and asserts the flip, both
  counters, the ledger and `merchant_payable_balance` are all where they were.
  Migration `0042`'s ceiling really is unreachable from the write path — it is
  `amount_paid = amount_due`, and `vpay_api::v1::invoices::intent_for` mints
  the intent with `amount = invoice.amount_remaining`, so the two ceilings are
  the same number and the intent's is checked first — but that is a property of
  how the intent is minted, not a constraint, so the case reaches it
  deliberately and says so.

- **The refund posting's currency is the refund's own, and a disagreement with
  the intent is refused (2026-09-16).** `settlement::post_refund` built its
  legs from `intent.currency_code`, because `SettledRefund` carried no currency
  — and `refunds.currency_code` is a real column whose only constraint is the
  foreign key onto `currencies` (migration `0017`). **Nothing in the schema
  ties it to the intent's**; the two agree only because `Refunds::create` is
  the sole writer. A divergent writer would render one currency on the refund
  object and post the legs in another, and `Transaction::validate` would not
  say a word — it balances each currency on its own book (see "Invariants"
  above), and every leg in the same _wrong_ currency balances perfectly. That
  is the same "no caller can reach it" reasoning that produced the
  mixed-currency defect this branch fixed earlier, and it was true right up
  until the same branch added the writer.

  `SettledRefund` now carries `currency_code`, read off the row being settled
  in `settle_in_tx`/`fail_in_tx`'s `RETURNING`. **Reading it is not on its own
  enough**, which is why the mismatch is refused rather than posted:
  `apply_refund_succeeded` adds the refund's `amount` to
  `payment_intents.amount_refunded` and to `invoices.amount_refunded` — both
  denominated in the _intent's_ currency, neither looking at a currency — two
  statements before the posting is built. On a mismatch there is therefore no
  correct posting in **either** code, so `DbError::RefundCurrencyMismatch`
  (`Category::Internal`) aborts the settlement whole and the refund stays
  `pending`.
  `a_refund_whose_currency_disagrees_with_its_intent_is_refused_and_posts_nothing`
  in `postgres_smoke.rs` writes the divergent row with raw SQL — `NewRefund`
  has no `currency_code` field, which is also why no merchant can cause this —
  and asserts the refusal, that no leg was written in either currency, that the
  flip to `succeeded` rolled back, and that neither intent counter moved.

  **The cost, stated:** with the guard in place the two codes are provably
  equal on the `money_from_row` line, so swapping the argument back to the
  intent's is unobservable and no test catches it. What the case pins is the
  guard and the `RETURNING` clause — reading the currency off the intent there
  instead makes it fail. See the evidence page.

**What has NOT moved, and no reading of the above should suggest otherwise:**

- **No ledger row has ever been produced in any deployment.** The call sites
  are wired and proven against a real Postgres 16 in CI; no deployment has ever
  taken a payment, so every deployment's ledger is empty for the same reason
  every deployment's `charges` table is.
- **No rail has ever executed a refund, and neither answers `Unsupported`.**
  `mtn_momo::refund` is written — MTN's Disbursements `transfer`, since
  2026-09-15 — but no REAL MTN Disbursements credential exists in this project
  (the e2e/demo stack's is a stub aimed at a WireMock container) and that
  product has never been called; `orange_money::refund` is a `NotImplemented`
  token from the same day. ~~`POST /v1/refunds` is unrouted until wave 3~~ —
  **corrected 2026-09-16: all five refund routes are mounted (RFC-0003 § 2),
  so the write path above is reachable from `/v1` too. What this bullet is
  about did not move: no rail has ever executed a refund, and nothing settles
  a `pending` one.** The write path above was reachable from tests and from
  nothing else. `../status.md` carries the gap.
- Invariant 2 is computable, **not asserted nightly** — nothing schedules it.
  Neither are 1, 3 or 4.
- **The refund posting still emits no event, and this is the half wave 3 did
  not close.** ~~`charge.refunded` and `charge.refund.updated` are documented
  types nothing emits~~ — **corrected 2026-09-16: both have writers.**
  `vpay_api::v1::refunds` emits `charge.refunded` when it writes the row and
  `charge.refund.updated` on the failure, the update and the cancel, each in
  the transaction of the write it reports. The gap that is left is narrower
  and is on this page's own subject: `Settlement::apply_refund_succeeded`
  takes a `refund_id` and nothing else — no `event_id`, no wire object — so
  the settlement that posts the two legs writes **no** event, where
  `apply_succeeded` takes an `InvoicePaidEvent` and does. A merchant told
  `pending` at creation would therefore learn nothing when the refund
  succeeded. Nothing provokes it today, because nothing settles a `pending`
  refund at all; the bullet is left here so that whoever builds the refund
  poll ladder (RFC-0003 open question 8) finds it.
- **NOT A GAP, retracted 2026-09-15: `{transaction_id}_{index}` is injective.**
  This list carried an entry saying the derivation was "not injective in
  general", that `x` and `x_0` both derive `x_0_0`, and that closing it at
  `post_in_tx` needed a shape check and a new `DbError` variant. That was
  wrong, and it was wrong in the amendment it came from before it was wrong
  here. `x` derives `x_0, x_1, …`; `x_0` derives `x_0_0, x_0_1, …`. The two
  families are disjoint, and they are disjoint for **every** pair of
  transaction ids, minted or hand-built, because the index is a `usize`
  rendered in decimal and decimal contains no `_` — so the last `_` of an
  entry id recovers exactly one `(transaction_id, index)` pair.
  `vpay_db::ledger::entry_id` carries the argument,
  `vpay_db::ledger::tests::the_entry_id_derivation_is_injective` asserts it
  over all 340 ids of length 1-4 over the alphabet `{_, 0, 1, p}` — the only
  characters that could produce a collision — crossed with 13 leg indices, and
  it fails naming a colliding pair if the separator is removed; and
  `entry_ids_do_not_collide_between_ids_that_share_a_prefix` ties it to the
  real `ledger_entries_pkey`. Migration `0046`'s header still carries the
  false sentence and cannot be edited — migrations here are forward-only
  (issue #76); this bullet and `entry_id`'s doc are the correction of record.
  The entry is left in place rather than deleted so that the next reader of
  0046's header finds the retraction.
- **Nothing in the schema checks that a posting's `merchant_id` is the merchant
  the charge belongs to, and nothing can.** `ledger_entries.merchant_id` is a
  bare `TEXT` with a length CHECK and the pair CHECK; the merchant is three
  tables away (`ledger_entries -> ledger_transactions -> charges ->
payment_intents.merchant_id`) and a row-level CHECK sees one row. The
  denormalisation is deliberate — a ledger must not change when an operational
  row does (migration `0045` section "Why a column at all").

  **This is a call-site obligation, and since 2026-09-15 it is discharged
  rather than merely stated.** `settlement::post_capture` and
  `settlement::post_refund` build the `AccountKind::MerchantPayable` from the
  `merchant_id` of the intent row _that same transaction_ wrote, and from
  nothing a caller passed — `apply_succeeded` and `apply_refund_succeeded`
  take no merchant argument at all, so threading one through would be a change
  to those signatures rather than a value someone could quietly pass.
  `a_posting_is_attributed_to_the_intents_own_merchant_and_not_to_a_caller`
  captures and refunds for two merchants in one database and joins **every**
  `merchant_payable` row back through `ledger_transactions -> charges ->
payment_intents`, asserting no row disagrees. The balances alone would not
  catch a consistent mix-up; the join is what does.

Evidence:
[../status/verification/2026-09-15-ledger-merchant-dimension.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-ledger-merchant-dimension.md),
[../status/verification/2026-09-16-refund-currency-source.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-16-refund-currency-source.md),
and the row in [../status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md) — see
[../status.md](../status.md).

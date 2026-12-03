# STATUS

**What actually works today.** This page is the contract behind the repo's
second rule: _never advertise a feature as done when it clearly is not._

The rest of this page moved out of the repository on 2026-12-03: the overall
table, where things stand, how the page is checked, the legend, the
verification history and where a new row goes. Read it as it was in
[commit 1deb287](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status.md). The
list below stays here because `cargo xtask verify-status` reads it.

## The gate's list

### Unimplemented items tracked by `verify-status`

Every token below appears verbatim in shipping source. Removing an item here
without removing it from the code fails CI, and — since 2026-09-03 — so does
leaving an item here that no shipping code carries any more; both halves of
that are read off the gate's own output by
`verify_status_reports_both_directions_from_the_gate_itself`. The scanner
counts only occurrences in code, so a token quoted in a comment of any kind,
in a `#[doc = "…"]` attribute or in a string literal neither declares
anything nor counts as one — you never have to strip an honest sentence from
a doc comment to keep this gate green
(`a_token_quoted_in_a_comment_is_not_a_shipping_claim`,
`a_token_outside_code_is_never_a_shipping_claim`,
`a_token_in_a_doc_attribute_is_not_a_shipping_claim` and
`the_lexer_tells_the_four_states_apart` in `xtask`).

**There are two since 2026-10-20, when `notchpay::refund` joined; it was
exactly one from 2026-09-15, down from eight on 2026-09-03 (Step 3) and from
two partway through 2026-09-15 — and the list has moved in both directions,
which is the distinction it exists to keep visible.** All eight of the original
tokens have left it at some point, for two different reasons, and one of the
eight came back.

Seven left because the code was _written_:
`{mtn_momo,orange_money}::{submit, query_status, parse_callback}` are real
HTTP calls now, and `mtn_momo::refund` joined them on 2026-09-15 when the
Disbursements `transfer` call landed. The paragraph after the bullet below,
and the section after that, are the warning that goes with that seventh.

The eighth, `orange_money::refund`, left and came back, and it is the same
token meaning two different things. It left on 2026-09-03 because it was
**not unbuilt work in the first place**: Orange's Web Payment product
documents no refund API, so
the adapter inherited the port's `ProviderError::Unsupported` — a permanent
capability answer the core branches on. It returned on **2026-09-15**, when
the maintainer decided what an Orange refund _is_ (RFC-0003 § 5): an outbound
**transfer** back to a payee. Orange makes transfers, so `supports_refunds` is
`true` and the refusal stopped being a fact about the rail. What is missing is
vpay's call, and that is a token. A rail that will never support an operation
must not be described with the same token as work someone still owes — which
is also why re-listing it took a decision about Orange rather than a decision
about this list.

- `orange_money::refund` — added 2026-09-15 by RFC-0003 § 5. An Orange refund
  is an outbound **transfer** back to the payee: there is no "back the way it
  came" on a redirect rail, where `payer_ref` is `None` and vpay never learns
  who paid, which is why this rail declares
  `RefundDestination::Required`. **No Orange transfer API is documented in
  this repository — not even reconstructed.** The three calls the adapter does
  make were built from Orange Developer's public overview plus community SDKs
  that agree with each other; for transfers no such source exists here, so an
  endpoint path and a request body would be _invented_, in the money path, on
  a rail nobody has ever called. It stays a token until item 5 of
  [flows/adapter-orange-money.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/adapter-orange-money.md)'s "To confirm
  with Orange Cameroun" list has an answer.
  `supports_refunds` is **`true`** — the rail refunds; answering `Unsupported`
  would now be a lie about Orange rather than an admission about us — while
  `supports_partial_refunds` stays **`false`**, decided and not merely left
  over: nothing here knows an Orange transfer's amount semantics, and
  withdrawing a partial-refund capability a merchant had already integrated
  against is a breaking change, where adding one later is not.
  (`refund_is_a_token_about_vpay_not_an_answer_about_orange` in the adapter,
  `a_rail_without_the_refund_capability_answers_unsupported` in the
  conformance suite.)
- `notchpay::refund` — added 2026-10-20 by RFC-0012 § 7, with the `notchpay`
  adapter. Notch Pay documents `POST /refunds` in a guide and nowhere else:
  not in `openapi.yaml` 2.1.0, not in the API reference. And the guide's
  request carries no reference of vpay's and no idempotency key, so a refund
  re-sent after a lost answer would pay twice — what
  `a_duplicate_refund_reference_is_accepted_and_never_paid_twice` exists to
  refuse. `supports_refunds` and `supports_partial_refunds` are `true` and
  `refund_destination` is `Origin`, because that is what Notch Pay documents.
  Answering `Unsupported` would be a claim about Notch Pay rather than an
  admission about vpay. It becomes a call when Notch Pay confirms a
  replay-safe refund in writing and its sandbox answers `POST /refunds`
  (RFC-0012 § 10 item 6). The `Origin` arm that would carry it has landed in
  the core since 2026-10-17, so a refund here fails at the token with its
  reservation released, as Orange's does.
  (`refund_is_a_token_about_vpay_not_an_answer_about_notch_pay` in the
  adapter, and the `notchpay` row of
  `a_rail_without_the_refund_capability_answers_unsupported`.)

**Declared and unpopulated, beside those tokens: the refund `fee`.** Added
2026-09-05 for [issue #46](https://github.com/vaam-apps/vpay/issues/46), which
an integrator filed because vpay's `refund` object never said what the
movement cost and their own type had no way to spell "unknown", so they were
shipping a hardcoded `0`. It is **not** a `NotImplemented` token and does not
belong in the list above — nothing about it is unbuilt. What exists, and is
asserted:

- the column `refunds.fee` (migration `0031`), nullable, no `DEFAULT`, with a
  `fee_non_negative` CHECK — `an_unreported_refund_fee_stays_null_and_never_becomes_zero`
  and `a_negative_refund_fee_is_rejected_by_the_database` in `postgres_smoke`;
- the wire field `vpay_api::model::RefundObject::fee` and the ten-key
  tripwire on that object — `the_refund_object_is_the_documented_ten_keys`,
  `an_unreported_refund_fee_renders_null_and_a_reported_zero_renders_zero`,
  `a_refund_delivered_as_either_refund_event_carries_fee_present_and_null`
  (which renders through **both** refund event types, since `data.object` is
  this object), and `a_reported_fee_never_moves_the_payers_amount`, which
  holds the one invariant the field exists to protect: `amount` is the
  payer's money and is never net of the fee. That last case was added on
  review — until it existed, `amount: row.amount - row.fee.unwrap_or(0)`
  passed all 244 of `vpay-api`'s tests
  ([plans/issue-46-notes/review.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/plans/issue-46-notes/review.md), F1). That
  244 is a dated measurement of the pre-rebase tree and is deliberately not
  restated: what matters is that the same mutation was **re-run on 2026-09-06
  after the rebase onto issue #45's merge and still fails that case**, on
  `left: 1750, right: 2000`
  ([plans/issue-46-notes/impl.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/plans/issue-46-notes/impl.md) § 11);
- the port's own `vpay_provider::Refunded::fee` (`Option<Money>`), the only
  thing that could ever fill it;
- both merchant SDKs' `Refund.fee`, with the parity row and its five tests.

None of those four bullets _begins_ with a backticked path, and none may:
`verify-status` reads exactly that shape — a `-`, a space, then a backtick —
as a declared `NotImplemented` token, and the docs→code half of the gate would
then fail because no shipping code carries one. That is the gate working
rather than a trap, and it is why each bullet above opens with a noun.

**What has to exist before it is ever anything but `null`.** For MTN, two of
the three landed on 2026-09-15 and the one that matters did not. The
Disbursements keys are in `config/application.yml` (unpopulated in every
deployment but the e2e/demo stack, whose three values are stubs aimed at a
`wiremock/wiremock` container) and `mtn_momo::refund` is written. What is
still missing is **a real Disbursements response that actually carries a
fee**: MTN's documented
transfer response has no fee field, `vpay_adapter_mtn_momo::wire::Transfer`'s
202 carries an empty body, the adapter therefore answers `fee: None`
(asserted by `an_accepted_transfer_reports_no_fee_and_no_key_material` and by
the conformance case), and whether that product reports a fee at all has
never been verified against MTN — **the Disbursements API has never been
called from this repository.** For Orange, since 2026-09-15: an Orange
transfer specification of any kind — this repository has none, so whether that
product reports a fee is not merely unverified, it is unasked. (This paragraph
read "For Orange: nothing, ever — the Web Payment product documents no refund
API … and there is no refund to charge a fee for" until RFC-0003 § 5 decided
that an Orange refund is a transfer back.) **An adapter must not invent one**: `None`
is "the rail did not report a fee" and `Some(0)` is "the rail said it was
free", and collapsing them is the exact defect the issue reports one layer up.

`mtn_momo::refund` left this list on 2026-09-15 for the first reason — the
Disbursements `transfer` call is written (RFC-0003 § 5) — and **a short list
here is the weakest claim this page makes, not the strongest.** A
`NotImplemented` token is one narrow kind of gap: "this function has no body".
A token's absence says nothing about whether a written call has ever been
made, and in the case that just left, it has not. Read the section below and
the **Adapters** row in "Where things stand" before reading this list as good
news.

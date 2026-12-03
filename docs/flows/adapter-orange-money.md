# Adapter: Orange Money Cameroun

**Flow: redirect.** `supports_refunds: true` since 2026-09-15 — the rail can
refund, vpay has not built it. `supports_partial_refunds: false`.

> **Sourcing caveat.** Orange's full technical specification sits behind Orange
> Partner and a signed merchant agreement. What follows is reconstructed from
> Orange Developer's public overview and from several independently-written
> community SDKs that agree with each other. Treat it as a strong prior to
> verify at onboarding, not as gospel.

## Preconditions

| Precondition                                         | Orange                                                                |
| ---------------------------------------------------- | --------------------------------------------------------------------- |
| Submit response persistable before the payer can act | **Yes, by construction** — the payer's only route in is `payment_url` |
| Status queryable by material held after that persist | **Yes** — `order_id` + `amount` + `pay_token`                         |

Orange fails the _literal_ push precondition ("queryable by a reference you
generated") and is still safe. That is exactly why preconditions are stated per
flow shape. See [crash-safety.md](crash-safety.md).

## The calls

```http
POST https://api.orange.com/oauth/v2/token
Authorization: Basic <base64(client_id:client_secret)>
grant_type=client_credentials
→ { "access_token": "…", "expires_in": … }
```

```http
POST https://api.orange.com/orange-money-webpay/{env}/v1/webpayment
{ "merchant_key": "…", "currency": "XAF", "order_id": "<reference>",
  "amount": 5000, "return_url": "…", "cancel_url": "…",
  "notif_url": "https://…/provider/orange_money/callback", "lang": "fr" }
→ { "pay_token": "…", "payment_url": "https://webpayment.orange-money.com/payment/pay_token/…",
    "notif_token": "…", "status": 201 }
```

```http
POST https://api.orange.com/orange-money-webpay/{env}/v1/transactionstatus
{ "order_id": "…", "amount": 5000, "pay_token": "…" }
→ { "status": "INITIATED|PENDING|EXPIRED|SUCCESS|FAILED", "order_id": "…", "txnid": "…" }
```

The payer obtains a one-time code by USSD and enters it on Orange's page.

**`{env}` is `dev` in sandbox** and country-specific in production — the
environment sits in the **URL path**, not only the host. So the configured
`base_url` must include the path prefix.

### Where the payer comes back to

`return_url` and `cancel_url` are **per charge**, filled by the core and
carried on `vpay_provider::ChargeRef::return_url` (Step 9, D2). Both fields
get the same value: Orange's page distinguishes "paid" from "cancelled" and
vpay cannot — the outcome comes from the authenticated `transactionstatus`
read, and a charge the payer abandoned is `Pending` until it expires — so two
URLs would encode a distinction nothing checks. A charge with no `return_url`
is `ProviderError::Config` before the call; this adapter will not invent one.

Until 2026-09-04 both fields came from **deployment** settings
(`settings.return_url` / `settings.cancel_url`, falling back to `notif_url`),
which was one answer per deployment to a per-charge question. Those two
settings keys are gone; nothing shipped set them.

Where that value comes from is the core's business and not this adapter's: the
merchant's own `return_url` for a direct confirm, and vpay's own return page
when a Checkout Session drives the charge ([hosted-checkout.md](hosted-checkout.md)).

`lang` is unchanged and is still the one defaulted field in the request body.

## Status mapping

| Orange                 | Core                                          |
| ---------------------- | --------------------------------------------- |
| `INITIATED`, `PENDING` | `Pending`                                     |
| `SUCCESS`              | `Succeeded`                                   |
| `EXPIRED`              | `Failed(payer_timeout)`                       |
| `FAILED`               | `Failed(…)`; `provider_error` if unrecognised |

`INITIATED` deserves care: the token exists but the payer has not started. It is
`Pending`, not a failure — it is the state a charge sits in if the merchant
never redirects.

### What this rail therefore cannot say

Two of the five statuses are failures, so this adapter can produce exactly
three of the core's eleven codes — `payer_timeout`, `provider_error` and
`provider_account_blocked` (the last from HTTP 401/403, which has no status
string at all). The list is
`vpay_adapter_orange_money::PRODUCED_FAILURE_CODES`, and it is machine-read
by `examples/shop`'s test-number panel so a demo cannot promise an outcome
this rail cannot reach.

The other **eight are unreachable, not merely unmapped**, and the distinction
matters: there is no row to add here, because Orange's protocol has no word
for "not enough funds" or "no such payer". `payer_declined` is the one worth
naming, because MTN _can_ produce it (issue #59): a payer who clicks **Cancel**
on Orange's hosted page ends the payment, and what the rail reports is
`EXPIRED` — the same thing an abandoned page reports. So "said no" and "never
answered" are one outcome here. Inventing a `CANCELLED` to give this rail a
`payer_declined` would be this repository writing Orange's documentation for
it; `the_codes_orange_cannot_express_are_unreachable_and_not_merely_unmapped`
pins the eight, and
[failures.md](failures.md#which-rail-can-produce-which-code) is the table
across both rails.

If Orange turns out to document sub-reasons for `FAILED` at onboarding, they
become rows in `STATUS_TABLE` and nothing else changes — that is item 10 below.
_(This said "item 9" until 2026-10-21; item 9 is the hosted page's window.)_

## Why refunds are unbuilt

_This section was headed "Why refunds are off" and said: "No refund API is
documented for Web Payment. `supports_refunds: false` means the core refuses
`POST /v1/refunds` on this rail with a Stripe-shaped 400, and **no core code
special-cases Orange to produce that**." That was a claim about **Orange**, and
on 2026-09-15 the maintainer decided it was the wrong claim (RFC-0003 § 5). It
is kept here verbatim because it is what this page told readers for twelve
days._

**An Orange refund is an outbound transfer back to the payee.** There is no
"back the way it came" on a redirect rail: the payer authenticates with Orange,
`payer_ref` is `None`, and vpay never learns who paid. So a refund here is
_addressed_ — which is why this adapter declares
`RefundDestination::Required` and implements `parse_destination` — or it is
nowhere.

Orange makes transfers. The rail is therefore not the thing standing in the
way, and `supports_refunds` is **`true`**. What stands in the way is that
**this repository has no Orange transfer specification of any kind — not even
reconstructed.** The sourcing caveat at the top of this page applies to the
three calls that _are_ implemented: they came from Orange Developer's public
overview plus several community SDKs that agree with each other. For transfers
there is no such source here. Writing one would mean inventing an endpoint path
and a request body, in the money path, on a rail nobody has ever called — the
failure mode [CLAUDE.md](../../CLAUDE.md) names first.

So `refund` is a declared token,
`ProviderError::NotImplemented("orange_money::refund")`, listed in
[../status.md](../status.md) where `cargo xtask verify-status` tracks it in
both directions. `Unsupported` would say "Orange has no refund API" and that is
no longer what anyone believes. **Item 5 below is what unblocks it** — an
answer from Orange Cameroun, not more reading.

`supports_partial_refunds` stays **`false`**, and that is a decision rather
than a leftover. The `true` above rests on one known thing, that an Orange
refund is a transfer; nothing else about Orange transfers is known here — no
amount semantics, no minimum, no per-transfer limit. Declaring `false` refuses
a merchant's part-refund and tells them so; declaring `true` and being wrong
means **withdrawing** a capability merchants have integrated against, which is
breaking, where turning it on later is not.

## To confirm with Orange Cameroun

1. Exact `notif_url` payload, and whether it carries `pay_token` — this decides
   whether `parse_callback` can _repair_ a charge whose `ref_extra` write failed.
   [Issue #331](https://github.com/vaam-apps/vpay/issues/331) records it
   (item 11 below).
2. Whether callbacks are verifiable beyond `notif_token`.
3. Production `{env}` path segment and host for Cameroon.
4. Whether `transactionstatus` stays queryable indefinitely, or ages out. If it
   ages out, the 24-hour escalation carries more weight here than on MTN.
5. **The transfer product: which one, on what endpoint, with what request body,
   under which credential, and with what amount rules** (rewritten 2026-09-15).
   This item used to read "Refund/disbursement availability", which was a
   question about whether Orange refunds at all. RFC-0003 § 5 settled that —
   an Orange refund is a transfer back — so what is open is the _specification_,
   and it is now **the one item that blocks a shipping token**:
   `orange_money::refund` stays `NotImplemented` until this is answered. It is
   not answerable from anything in this repository, which is the whole point of
   leaving it here rather than guessing. Two sub-answers matter beyond the wire
   shape: whether a transfer may carry an arbitrary amount (which is what
   `supports_partial_refunds` waits on) and whether it reports a fee (which is
   what `Refunded::fee` waits on — `None` and `Some(0)` must not be collapsed,
   [issue #46](https://github.com/vaam-apps/vpay/issues/46)).
6. Pass-through settlement, or forced aggregation (a regulatory question).
7. Transaction and daily limits for XAF.
8. **Whether Orange exposes an account-holder name lookup at all, and under
   which product and credential** (issue #47, added 2026-09-05). MTN Collections
   has `GET /v1_0/accountholder/msisdn/{msisdn}/basicuserinfo` under the same
   subscription key `submit` already uses; Orange has a KYC/customer product,
   and **its route is not confirmed from this repository and is not being
   claimed**. Until it is, `orange_money` declares
   `supports_account_holder_lookup: false` and inherits the port's
   `ProviderError::Unsupported` — a permanent capability answer the core
   branches on, _not_ a `NotImplemented` token, because nothing here is unbuilt
   work someone owes. All **five** account-holder cases in the conformance
   suite run on this rail's parameterisation and assert exactly that
   (`an_account_holder_lookup_returns_a_name_and_nothing_else`,
   `a_number_the_rail_has_no_record_of_is_not_an_error`,
   `a_lookup_that_cannot_reach_the_rail_is_never_reported_as_a_missing_holder`,
   `an_oversized_account_holder_body_is_refused_at_the_cap`,
   `an_account_holder_body_of_personal_data_yields_a_name_and_leaks_nothing`). If the answer to this item turns out to be "yes, here", the flag
   becomes `true`, this adapter overrides
   `ProviderAdapter::account_holder_name` with its own `NotImplemented` token
   until it is written, and `docs/status.md` grows a row.
9. **How long the real hosted page gives a payer, and what
   `transactionstatus` answers while they are on it** (added 2026-09-10 with
   issue #58). The adapter needs no answer to this — `INITIATED` and
   `PENDING` both map to `Pending` and the poll ladder is indifferent to how
   many rungs it spends there — so nothing is blocked on it. It is written
   down because the _stub_ now has an answer (one unconditional `PENDING`,
   four more while a payer is on the page, then `EXPIRED`) and a reader must
   not mistake it for a measurement of Orange. If the real page's window turns
   out to be minutes rather than seconds, the thing that changes is the
   escalation in [reconciler.md](reconciler.md), not this adapter.
10. **Whether `FAILED` carries a sub-reason, under any field name** (added
    2026-09-10 with [issue
    #59](https://github.com/vaam-apps/vpay/issues/59)). This is the item that
    decides whether the eight codes under "What this rail therefore cannot
    say" stay unreachable. MTN's equivalent question has a published answer —
    a seventeen-value `ErrorReason.code` enum — and comparing this adapter's
    table against it is what closed `payer_declined` on that rail. Orange's
    documentation in this repository is a reconstruction, so the honest
    answer here is "we have never seen a `FAILED` body from Orange", and the
    adapter maps the status alone. If sub-reasons exist, they become rows in
    `STATUS_TABLE`, `PRODUCED_FAILURE_CODES` grows, and the shop's
    `cannotExpress` list shrinks — all three checked against each other.
11. **Whether the notification carries `order_id` at all** (added
    2026-10-21, from [RFC-0013](../rfc/0013-vpay-registers-its-own-callbacks.md)
    § 11, item 3; § 12, item 17 asks Orange). `parse_callback`
    (`vpay-adapter-orange-money/src/lib.rs`, its `order_id` check) requires
    one and answers `Malformed` without it, which the callback route turns
    into a `400` and a `warn`. RFC-0013 names two third-party sources that
    describe the body as `status`, `notif_token` and `txnid`, with no
    `order_id`:
    - [SamK107/hayaflash#33](https://github.com/SamK107/hayaflash/pull/33),
      a Mali integration, quotes the three-field body it received from a
      real payment on 2026-09-27 (re-read 2026-10-21);
    - [Paynote's integration guide](https://www.paynote.africa/comment-deployer-lapi-orange-money/),
      which could not be fetched on 2026-10-21, so this repository has only
      RFC-0013's reading of it and does not know which country it describes.

    A third agrees and was re-read on 2026-10-21:
    [pretix-orange-money-mdg's `notify` view](https://github.com/mikaoelitiana/pretix-orange-money-mdg/blob/e9d206d58c97b08a4b3203e00f6a27b5fc1f8d4c/pretix_orange_money_mdg/views.py)
    (Madagascar) shows the same body in a comment citing Orange's own
    "Transaction Notification" section, on a page
    (`developer.orange.com/apis/om-webpay-dev/getting-started`) that answered
    `404` on 2026-10-21. One machine-generated spec registry (afrotools,
    Orange Mali) lists `order_id` and cites no source. **None that was read
    is Orange Cameroun, and none is Orange's specification**, so nothing here is
    changed on their word. If the three-field body is what Orange Cameroun
    sends, **every real Orange callback is refused**. That costs latency
    only: a callback is a hint, and the worker's poll resolves the charge
    through `transactionstatus` at its next rung either way. The repair is
    not a one-line relaxation: `parse_callback` would have to name the charge
    some other way. The `notif_token` that `submit` already keeps in the
    charge's `ref_extra` (`mapping.rs`) is one candidate, but no read in
    `vpay-db` finds a charge by it today; a reference carried in `notif_url`
    itself is another. Item 1 above asks the narrower version of this
    question. Whether Orange resends a notification that is refused is not
    documented in any official source found by 2026-10-21, and the
    third-party claims contradict each other. All three questions are
    [issue #331](https://github.com/vaam-apps/vpay/issues/331), a human test
    filed 2026-10-22: three payments in Orange's `dev` environment whose
    notifications land on a request inspector. **It is blocked** until
    someone holds Orange Cameroun Web Payment credentials for `dev`; nobody
    on the project held them on 2026-10-22.

## Status

All three wire calls are implemented in `vpay-adapter-orange-money`
(`submit`, `query_status`, `parse_callback`). `refund` is **not** implemented,
and since 2026-09-15 it says so in the form that admits it: the adapter
overrides the port with `ProviderError::NotImplemented("orange_money::refund")`,
the one `orange_money::*` token in the tree, declared in
[../status.md](../status.md). _(This paragraph read "`refund` is **not**
implemented and never will be on this rail … There is no `orange_money::*`
`NotImplemented` token left" until RFC-0003 § 5. "Never will be" was the part
that turned out to be a decision nobody had made.)_

**Updated 2026-09-16 (RFC-0003 § 2, wave 3): the token is reachable by a
merchant for the first time, and that is the only thing that moved.** Until
2026-09-16 `orange_money::refund` could be provoked only by a test —
`POST /v1/refunds` was mounted nowhere. It is mounted now, so a merchant with
an `orange_money` charge gets a **`501`**: `vpay_api::v1::refunds` writes the
`pending` row, calls this adapter, takes the token, moves the refund to
`failed`, releases the reservation it took on the intent and emits
`charge.refund.updated`. `an_unbuilt_rail_refund_fails_and_releases_its_reservation`
in `backends/tests/integration/tests/refunds.rs` asserts the `501`, the
`failed` status, the `provider_error` failure code and the released
reservation — and, per [errors.md](errors.md), it is the **first** `501` any
`/v1` caller in this repository's history can provoke. **No Orange transfer
was written**, nothing about this rail's behaviour changed, item 5 of "To
confirm with Orange Cameroun" is still what unblocks it, and Orange's rail has
still never been called for anything.

**Updated 2026-09-15 (RFC-0003 § 5, wave 2).** Nothing about this rail's
behaviour changed and no refund got closer to working; what changed is what
the refusal is a claim about. `supports_refunds` is `true`,
`supports_partial_refunds` is `false` by decision, `refund_destination` was
already `Required` and did not move. `parse_destination` did not move either —
it was built in wave 1b while the flag was still `false`, which is why the
flip was a declaration and not a design.

One thing was lost and is not hidden: `orange_money` was this workspace's only
rail declaring `supports_refunds: false`, so the conformance case
`a_rail_without_the_refund_capability_answers_unsupported` has no rail left for
its `Unsupported` arm. The arm was kept rather than deleted — its `if` arm runs
on both rails and asserts — and the property moved to
`a_rail_with_no_refund_api_takes_the_default_and_answers_unsupported` in
`vpay-provider`. [provider-port.md](provider-port.md) § Status carries the full
account.

**Reviewed the same day**
([verification/2026-09-15-refunds-w2-orange-review.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-refunds-w2-orange-review.md)).
Three things moved. Eleven live pages and doc comments still said this rail
answers `Unsupported` or declares `supports_refunds: false`, and were
corrected — `verify-links` checks that a link resolves, never that the sentence
around it is true. `cargo xtask verify-status` gained a **third direction**: it
compared token _strings_ and could not tell which rail carried one, so a
`mtn_momo::refund` pasted into this adapter went green once the Orange bullet
was deleted, which is the repair its first error message invites. And a
_different_ conformance case, `refund_is_refused_when_the_capability_is_absent`,
whose **entire** body sat behind an `if !supports_refunds` guard, was deleted:
`every_adapter_declares_coherent_capabilities` holds the same implication
unconditionally on every rail, so no rule was retired.

**Updated 2026-09-10 (exp48, [issue
#59](https://github.com/vaam-apps/vpay/issues/59)).** Nothing about this
rail's behaviour changed; what changed is that the _limits_ of its vocabulary
are now stated and machine-checked. `PRODUCED_FAILURE_CODES` names the three
codes it can emit, the eight it cannot are pinned by
`the_codes_orange_cannot_express_are_unreachable_and_not_merely_unmapped`, and
its one unmapped failure status (`FAILED` → `provider_error`) gained the
conformance case it had never had. The `payer_declined` this rail cannot
produce is produced by MTN as of the same day, which is what makes the gap
worth stating rather than a property of the whole system.

**What is proven, and by what.** The pure halves — token-URL derivation, the
status table, the request body's shape (`amount` as a JSON _number_), callback
parsing, `ref_extra`'s shape, payment-URL validation — are **57 unit tests in
the crate, 57 passed, 0 skipped** (`cargo nextest run -p
vpay-adapter-orange-money`, measured 2026-09-03). The wire behaviour is proven
by `backends/tests/conformance` against a real `wiremock/wiremock` host reached
over HTTP exactly as the rail is (ADR-0006); the mappings live in
`backends/tests/conformance/wiremock/orange/mappings/`, which is the same
directory `compose.yml` bind-mounts, so a mapping fixed for one is fixed for
both.

**All 13 conformance port cases now pass for this rail** — 51 tests in the
suite, 51 passed, 0 skipped, measured 2026-09-10 with `cargo nextest run
-p vpay-tests-conformance` (47 before issue #58 added the four hosted-page
window cases named below; 33 on 2026-09-04, 26 on 2026-09-03; `the_submit_tells_the_rail_where_to_call_back`
was added by Step 8 lane C and `the_submit_tells_the_rail_where_to_send_the_payer_back`
by Step 9 lane 2, and Step 9 lane 2b added three MTN-only cases that do not
parameterise over this rail). _(An earlier draft of this section said five of
nine passed and four failed on `query_status` for want of a `pay_token` in
the suite's `ChargeRef`. That was fixed in the suite, where it belonged: a
`ProviderFlow::Redirect` rail is now seeded with the `pay_token` its previous
`submit` returned, mirroring how a `Push` rail is seeded with `payer_ref`.
The adapter's behaviour did not change — a `query_status` with no `pay_token`
is still `ProviderError::Config` and never `NotFound`, because "the rail has
no record" is what tells a reconciler nothing has happened yet, and a charge
whose `pay_token` we lost is the opposite case.)_

**The payer's window on the stub's hosted page** (2026-09-10, issue #58) is
four more cases in that suite, and they are cases about the _stub_, not about
this adapter — the adapter's `Pending`/`Succeeded`/`Failed(payer_timeout)`
mapping did not change a line. They exist because the stub's old timing made
the demo's Orange test numbers unreachable from a browser, which was a false
green on the shop's own checkout panel:
`a_charge_no_payer_has_looked_at_is_pending_once_and_then_settles`,
`the_hosted_pages_pending_chain_is_bounded_and_ends_in_an_expiry`, and
`the_payers_exit_from_the_hosted_page_decides_the_charge` (two cases: `#pay` →
`SUCCESS`, `#cancel` → `EXPIRED`, each following the link the _page_ rendered
rather than one the test built, so a link pointed back at the merchant fails
them). How many seconds the chain is worth against the worker's own ladder is
`the_pending_chain_gives_a_payer_at_least_thirty_seconds` in
`backends/tests/integration`, which reads the mapping file and
`vpay_worker::poll_delay` and multiplies.

**Two follow-ups to that window** (2026-11-17, issue #106), again about the
stub and not this adapter. The page's test-number form writes its hidden
inputs percent-encoded, as its links always were, so a `return_url` carrying a
`"` can no longer close the attribute and inject into the page — `/v1`'s
`checked_return_url` would accept one — and the form's arm of `/pay` decodes
the extra layer a GET form adds on submit:
`a_hostile_return_url_survives_the_form_on_the_rails_page` submits a URL with
`"`, `<`, `&` and a space through the page's own form and links and asserts
each `302` lands on it byte for byte. And every payer action — `/pay`,
`/cancel` and the answers they arm — now sits at priority 5, below every
mapping in `demo-outcomes.json`, so a click on one charge's page no longer
pays or expires a charge whose amount the demo steers:
`the_payers_actions_on_the_hosted_page_sit_below_every_demo_mapping` reads
both files and pins the ladder, and
`a_click_on_one_charges_page_does_not_decide_a_demo_amounts_charge` drives the
overlap against a container. A charge steered by a test number typed on its
own page is still exposed to another page's click: that is one shared
scenario, which no priority can key per charge.

**What the transport refuses.** Every call goes through
`vpay_provider::http`: redirects are returned rather than followed
(`redirects_are_refused_and_never_followed`), proxies are ignored, and bodies
are capped at 256 KiB (`an_oversized_rail_body_is_refused_at_the_cap`,
`a_long_rail_body_is_bounded_before_it_reaches_a_log_line`). Each request
carries `ProviderConfig::request_timeout` explicitly. **It did not, until the
Step 3 security review** — MTN applied the deadline per request and Orange
silently did not, so a black-holed Orange host held a worker task for as long
as the shared client allowed. The `payment_url` the rail returns is validated
as `http(s)` and ≤2048 characters before it can reach a browser or the
`charges.redirect_url` column, and a refusal never quotes the URL
(`a_payment_url_that_is_not_an_http_url_is_refused`,
`a_payment_url_over_the_column_limit_is_refused`,
`refusing_a_payment_url_does_not_quote_it`). The bearer is cached behind a
length-prefixed SHA-256 fingerprint of `client_id` + `client_secret`, so
rotating only the secret evicts it (`rotating_only_the_secret_evicts_the_cached_bearer`,
`a_field_boundary_cannot_be_shifted_into_a_collision`), and its lifetime is
measured from the _send_, not the answer
(`the_lifetime_is_measured_from_the_send_not_from_the_answer`).

**Still unverified against the real rail**, and each blocks something concrete:

- The error-body vocabulary for `webpayment`. Orange documents none, so a 4xx
  that is not a 401/404 becomes `Rejected{provider_error}` carrying the raw
  body. That is the "unmapped, alert on it" bucket of
  [failures.md](failures.md), not a settled mapping.
- The sub-reasons of `FAILED`. Same bucket, same reason.
- Whether a repeated `order_id` really is idempotent. The stub returns the same
  `pay_token`, and the port requires a duplicate to be `Submitted` rather than
  an error, but this is an assumption about Orange, not an observation.
- Item 1 of the list above (does the notification carry `pay_token`?). The
  adapter carries it through _when present_ and never requires it.
- Item 11 of the list above (does the notification carry `order_id` at all?),
  added 2026-10-21. The adapter **requires** it, and two third-party sources
  say Orange's notification has none, which would refuse every real Orange
  callback; the poll ladder still settles the charge.
- `notif_token` equality is **not** performed by the adapter — it holds no
  state — and, since Step 8 (2026-09-04), ~~comparing it with the stored one is
  the callback route's job, and that route is not built yet~~ **not by the
  callback route either**. `parse_callback` returns the received `notif_token`
  in `ref_extra` and fails closed when there is none;
  `vpay_api::provider_callback` **discards that `ref_extra`** rather than
  merging unverified rail material onto the charge, so the comparison is still
  unbuilt and `ref_extra` repair from a callback is still unavailable. The
  adapter's fail-closed check is now load-bearing in production, not only in
  tests: it is the only thing between an unauthenticated POST and a queued poll
  ([../reference/rails.md](../reference/rails.md)).
- The hosted page's `lang` defaults to `fr` when a deployment configures none.
  It is the one defaulted field in the request body.
- **The 401 → re-mint → retry path is unproven.** No mapping returns 401 from
  `webpayment` or `transactionstatus` _after_ a good token, so only the 401 on
  the token endpoint itself is covered
  (`bad_credentials_are_not_reported_as_a_payer_problem`).
- **The stub's hosted page is not Orange's.**
  `backends/tests/conformance/wiremock/orange/mappings/stub-hosted-page.json`
  serves `/stub-hosted-page/{pay_token}` with a Pay link and a Cancel link so
  a browser can finish the redirect leg — and since Step 9 a browser does
  (`shop-hosted.cy.ts`). The real rail _stores_ `return_url` and `cancel_url`
  against the `pay_token` at submit and renders them from its own state;
  WireMock can only template from the current request, so the submit's
  `payment_url` carries the two URLs as query parameters and the page templates
  them back. The pairing is real — those are the bytes that submit sent — but
  nothing here shows Orange would accept a `return_url` it had not been told
  about, and nothing claims it would.

  **The page also has a _timing_ now, and it is the stub's invention, not
  Orange's** (2026-09-10, issue #58). Until then the stub answered the first
  `transactionstatus` `SUCCESS`, which on the demo stack landed 449 ms after
  the submit against the ~12 s a payer took to act, so a charge was decided
  before its payer had read anything; the documented Orange test numbers did
  not work from a browser at all. The stub now answers `PENDING` once from the
  submit, and four more times once a payer has loaded the page — about 105 s
  on `vpay_worker::poll_delay`'s rungs — and then `EXPIRED`. **None of those
  numbers is a fact about Orange.** What the real rail does while a payer is
  on its page, and how long it gives them, is item 9 of "To confirm" below.

  The stub's _cancel_ semantics are its own invention too, and are the
  smallest one available: its Cancel link now routes through the container
  (so the stub can learn the payer clicked it) and arms `EXPIRED`, because
  Orange's five documented statuses contain no `CANCELLED` and this repository
  will not add one to a rail's vocabulary. Step 9's Cypress proof of the
  merchant-side cancel path is still a **decline** forwarding to `cancel_url`;
  the payer-abandons-the-page case is a second Cypress case beside it.

- **Nothing here has ever called Orange.** Every wire assertion above is
  against WireMock; a mapping faithful to this document but not to Orange
  would pass. All **eleven** "to confirm" items above still stand — the
  eighth, Orange's account-holder route, was added on 2026-09-05 with issue
  #47 and is the reason `supports_account_holder_lookup` is `false` for this
  rail rather than unbuilt; the ninth, how long the real hosted page gives a
  payer, was added on 2026-09-10 with issue #58 because the stub now has an
  answer of its own and nothing must read it as a measurement of Orange; and
  the tenth, whether `FAILED` carries a sub-reason, was added the same day
  with issue #59 and is what decides whether eight failure codes stay
  unreachable on this rail; and the eleventh, whether the notification carries
  `order_id` at all, was added on 2026-10-21 with
  [#319](https://github.com/vaam-apps/vpay/pull/319) and decides whether
  every real Orange callback is a `400`.

  _(This said "All **nine**" until 2026-09-16 and had been wrong since
  2026-09-10, when item 10 was added above without the summary being
  re-counted. Nothing in `just ci` counts a list.)_

  _(It said "All **ten**" until 2026-10-22 and had been wrong since
  2026-10-21, when item 11 was added the same way.)_

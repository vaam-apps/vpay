# API

vpay exposes three authenticated HTTP surfaces (four where a deployment
names `mcp`, ADR-0033, § `/mcp/v1` below) plus one public, stateless
callback path, and conflating any of them is a security bug: `/v1` (a
merchant's own backend), `/v1/browser` (a payer's browser, added Step 5c —
see below), and `/dash/v1` (a logged-in staff member). Each has its own
credential model and its own section below.

## `/v1` — the merchant API (Stripe-shaped object model, not Stripe-shaped auth)

Every request and every answer is a **signed message** (COSE_Sign1,
Ed25519) — **not** an API key, and not a token. Each merchant is a statically
registered client, configured directly in vpay's YAML config
([ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0003-yaml-configuration.md)), holding its own private key;
vpay stores only the merchant's **public** key (`cose_keys`). There is no
`sk_live_`/`sk_test_` key, no database-stored secret, no access token, no
refresh token, and no other way to authenticate **this** surface —
`/v1/browser` below is a deliberately different surface, for a different
caller, with its own credential model; it is not a second way in through this
one. The mechanism, what a signature binds and how the SDKs seal is
[../flows/signed-transport.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/signed-transport.md); the decision is
[ADR-0035](../adr/0035-v1-is-a-signed-message-not-a-token.md), which supersedes
[ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md) for `/v1` (ADR-0010
had superseded the scope-boundary paragraph of
[ADR-0009](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0009-dashboard-oidc-provider.md) that had kept `/v1` on
Stripe-shaped API keys).

**The body is a COSE message in both directions, even for a `GET`.** The
request carries the sealed bytes as its body (a `GET` has a body, because the
signature has to travel somewhere and `Authorization` is not read); a success
or an error from a handler comes back sealed under vpay's response key. The
**Stripe-shaped** part is what is inside the seal: form-encoded request fields
in, JSON out.

**An unsigned request is not Stripe-shaped, on purpose.** Whatever the cause —
no signature, a bearer token, an unknown key, a disabled client, a signature
that does not verify for this audience, route, query or digest, a replay — the
answer is the same coarse `401` with an unsigned body (`{"code":"UNAUTHORIZED"}`
as JSON, or the same code in CBOR if the caller asked for a sealed answer). It
is not the `{ "error": { … } }` envelope below, because the envelope is an
answer to a request vpay has opened and understood, and an answer that names a
cause is an oracle for the cause. A client that gets one learns that it was
refused, and nothing else.

Everything else about `/v1` is still Stripe-shaped: form-encoded bodies,
Stripe's object model, Stripe's error envelope, Stripe's idempotency
semantics.

**Errors.** Every non-2xx response is the Stripe envelope
`{ "error": { "type", "code", "message", "param"? } }`, and the status,
`type` and `code` are _derived_ from the failing error's classification
(`vpay_core::error::Classify` → `vpay_api::ApiError`), never chosen per
handler — so the same failure always gets the same answer. The full
category → status/type/code table is in
[../flows/errors.md](../flows/errors.md); the decision is
[ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md). `message` is the error's
public message and never contains hosts, tables, library text or
credentials; the full chain goes to the server log.

**Status: `/v1` is signed (VP-3, 2026-10-26).** `vpay-server` applies
cratestack's `EnvelopeLayer` (`Required`, `mount_prefix("/v1")`) to the `/v1`
router before nesting it, so every operation of the contract is behind a
signature. The OP is **not** behind it: `/v1/oauth/token`, `/v1/oauth/jwks.json`
and the discovery document are nested beside the `/v1` router
(`router.nest("/v1/oauth", …)`), are still served until VP-4 removes them, and
need no signature to reach, which is the point of a token endpoint. Nothing a
merchant integration does touches them, and a token they mint opens nothing: it
is refused on `/v1` (see [../flows/merchant-auth.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/merchant-auth.md),
which now describes a door that is closing).

| What a `/v1` request is            | What it gets                                                                                   |
| ---------------------------------- | ---------------------------------------------------------------------------------------------- |
| Signed, known key, first sight     | The handler's answer, sealed under the server key                                              |
| Signed, a path no operation serves | A sealed `404 unknown_route` (it was verified before it was routed)                            |
| Anything else, for any reason      | The coarse unsigned `401` above, byte for byte the same whatever the cause                     |
| A foreign tenant's resource id     | The same sealed `404 resource_missing` as one that never existed                               |
| A replay inside its window         | The coarse `401`; the handler did not run a second time                                        |
| Bare `/v1`, `/v1//payment_intents` | Not an operation of the contract: the router's own `404`/`401`, not a signature check's result |

A client's scopes are the registered key's: `payments:write` for any non-read
method, `payments:read` **or** `payments:write` for `GET`/`HEAD`, else a sealed
`403` `forbidden`
(`a_client_registered_for_no_scopes_is_forbidden_while_a_scoped_one_is_not`).
`every_route_refuses_an_unsigned_request_with_the_coarse_401`
(`backends/tests/integration/tests/signed_transport.rs`) walks the router's own
route table, `vpay_api::v1::V1_ROUTES`, so a route cannot exist without being
covered.

### Served today

`vpay_api::v1::V1_ROUTES` is the router's source, not a copy of it.
**Thirty-seven methods across twenty-three paths**, re-counted from every
`methods:` field in `V1_ROUTES` on 2026-09-16, after RFC-0003 § 2 mounted the
refund create, update, list and cancel: `/v1/refunds` and
`/v1/refunds/{id}/cancel` are new paths, and `/v1/refunds/{id}` — a lone `GET`
since issue #45 — gained a `POST`. `HEAD` is not counted, because no entry
lists it, although axum answers it from the same `get(..)` handler and
`required_scopes` treats it as a read.

The earlier figures are kept as they were recorded at the time and have not
been re-counted here: eleven across nine after Step 9, twelve across ten with
issue #47, thirteen across eleven with issue #45, eighteen across thirteen
with S4a's customers, and S4b's `/v1/invoices` (five paths, nine methods) plus
`/v1/invoice_items` (two paths, five methods). Each change was written against
a tree without the others, which is why this is re-counted rather than
incremented.

_(This said "**thirty-one methods across twenty paths**, re-counted from
`V1_ROUTES` on 2026-09-07" until 2026-09-16. Two things were wrong with it.
The refund routes moved the number and nobody re-counted — and the 2026-09-07
figure was already wrong on the day it was written: running the same count
over `V1_ROUTES` at that very commit gives thirty-three across twenty-one,
because Step 9's `GET /v1/checkout/sessions` and
`POST /v1/checkout/sessions/{id}/expire` had been mounted since 2026-09-04.
No gate checks a count in this repository, which is why a stated one needs a
date and a method beside it.)_

`/v1/invoices/{id}` and `/v1/invoice_items/{id}` are the only paths answering
**four** methods, and the only ones answering `PATCH` — mounted beside `POST`
on the same handler, because Stripe's API has no `PATCH` (so `POST` is the one
a merchant's existing client sends) but a partial update is what the verb
means. `DELETE` appears on three paths: those two and
`/v1/customers/{id}`.

| Method      | Path                                   | Request params                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Answer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ----------- | -------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| POST        | `/v1/payment_intents`                  | `amount` (integer minor units, `1 ..= 2^53-1`), `currency` (lowercase, must be one this deployment configures), `payment_method_types[]` (rail codes, each enabled here, and/or payment-method types `mtn_wallet`, `orange_wallet`, each takeable by an enabled rail in this currency — see "Payment-method types" below), `metadata[…]` (≤50 keys, ≤40-char keys, ≤500-char values), `description` (≤1000 chars)                                                                                                                                                                                                             | `200` + `payment_intent` in `requires_payment_method` (`create_then_retrieve_round_trips_through_the_sdk`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| GET         | `/v1/payment_intents/{id}`             |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `payment_intent`, or `404 resource_missing` — **including for another merchant's id**, byte for byte (`merchant_b_cannot_read_merchant_as_intent`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| GET         | `/v1/payment_intents`                  | `limit` (default 10, capped at 100), `starting_after`, `ending_before` (ids; not both), `customer` (a `cus_…`, the intent's own; see the note below the table)                                                                                                                                                                                                                                                                                                                                                                                                                                                                | `200` + `list` envelope (`list_pages_forward_and_backward_with_cursors`); `customer` pages inside the filtered set (`the_customer_filter_pages_inside_its_set_and_is_not_an_oracle`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| POST        | `/v1/payment_intents/{id}/confirm`     | `payment_method_data[type]`, `payment_method_data[<type>][msisdn]` (push), `return_url` (redirect), `payment_method_options[<type>][rail]` (a method-type confirm only: pins one rail)                                                                                                                                                                                                                                                                                                                                                                                                                                        | `200` + `payment_intent` in **`processing`** (push) or **`requires_action`** with `next_action.redirect_to_url` (redirect); `409 charge_declined`; `409 checkout_session_expired` / `checkout_session_complete` when a checkout session drives this intent and is no longer `open` — **before any charge is opened** (Step 9); `502 provider_unavailable`; `400` (see below)                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| POST        | `/v1/payment_intents/{id}/cancel`      |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `payment_intent` in `canceled`, or `409 invalid_state` (`cancel_is_legal_only_from_requires_payment_method`, `a_confirmed_intent_cannot_be_canceled`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| GET         | `/v1/events`                           | `limit` (default 10, capped at 100), `starting_after`, `ending_before` (`evt_…` ids; not both)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | `200` + `list` envelope of `event` objects, newest first, scoped to your merchant (`events_are_listed_newest_first_scoped_to_the_merchant`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| GET         | `/v1/events/{id}`                      |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `event`, or `404 resource_missing` — **including for another merchant's id**, byte for byte (same test)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| POST        | `/v1/refunds`                          | `payment_intent` (**required**, a `pi_…` of yours that captured money), `amount` (minor units; **omit for a full refund**, which is all of what is left), `reason` (free text, ≤512 chars), `destination[<rail code>][…]` (the payee, under the code of the **rail** the charge was made on or, since 2026-10-24, under the payment-method type the charge records, never another type and never both — **required** on a rail whose `RefundDestination` is `Required`, which `mtn_momo` and `orange_money` are, and **refused** on one that returns money to the instrument that paid, which `notchpay` does), `metadata[…]` | `201` + `refund`, always `pending`. `400` naming `destination` for a missing, misplaced or malformed payee — including one the rail has no registered account for, checked through `account_holder_name` where the rail has one. `409` `over_refund` from the database's own `no_over_refund` CHECK. `404` for an intent that is not yours. **A `201` is not a settlement** — see "Not served" below                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| POST        | `/v1/refunds/{id}`                     | `metadata[…]` **only**, merged key-wise; a key sent empty is removed. `amount`, `reason`, `payment_intent` and `destination` are each a `400` naming themselves, because a refund's money is fixed at creation                                                                                                                                                                                                                                                                                                                                                                                                                | `200` + `refund`; a bodiless update writes nothing and emits nothing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| GET         | `/v1/refunds`                          | `limit` (default 10, capped at 100), `starting_after`, `ending_before` (`re_…` ids; not both), `payment_intent` (a `pi_…`; an id that is not yours is an empty page, never a `404`), `customer` (a `cus_…`, through the refund's intent; see the note below the table)                                                                                                                                                                                                                                                                                                                                                        | `200` + a list of `refund`, newest first (`the_customer_filter_goes_through_the_intent_and_is_not_an_oracle`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| POST        | `/v1/refunds/{id}/cancel`              |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `refund` with `status: "canceled"` and its reservation released — **only for a refund no rail has been given**. `409` if it is no longer `pending`, if vpay has already handed the rail the transfer, or if it was created within the last minute and its create may still be running; `404` if it is not yours. **In practice this route refuses every refund `POST /v1/refunds` creates**: the attempt row is written before the transfer, so by the time you hold the `re_…` there is one. Canceling a refund the rail already has would promise that no money will move when it may already have, and hand back the reservation `no_over_refund` is computed from (measured: one 5 000 charge became two 5 000 transfers). A stuck `pending` refund is reconciled against the rail by its `provider_reference_id`, not canceled |
| GET         | `/v1/refunds/{id}`                     |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `refund`, or `404 resource_missing` — **including for another merchant's id**, byte for byte (`merchant_b_cannot_read_merchant_as_refund`). The scope is a join onto the owning intent: `refunds` has no `merchant_id`. `POST /v1/refunds` **is** served since 2026-09-16 — this sentence said there was none, and the row two above it is the one to read                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| POST        | `/v1/checkout/sessions`                | `payment_intent` (**required**, a `pi_…` of yours in `requires_payment_method` with no charge and no other open session), `ui_mode` (`hosted` \| `embedded`, default `hosted`), `success_url` + `cancel_url` (**required** for `hosted`, refused for `embedded`), `return_url` (**required** for `embedded`, refused for `hosted`) — all http(s), ≤ 2048 chars, `https` only under livemode, and each may carry the literal `{CHECKOUT_SESSION_ID}`                                                                                                                                                                           | `201` + `checkout.session` **with `client_secret`**, and `url` when hosted; `400` naming the field; `500 checkout_not_configured` when this deployment serves no checkout page (Step 9)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| GET         | `/v1/checkout/sessions/{id}`           |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `checkout.session` **with `client_secret`**, or the uniform `404` (Step 9)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| GET         | `/v1/checkout/sessions`                | `limit`, `starting_after`, `ending_before`, `payment_intent`, `customer` (a `cus_…`, the **session's own**; see the note below the table)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | `200` + `list` envelope, **no secrets** (Step 9) (`the_customer_filter_reads_the_sessions_own_customer_and_is_not_an_oracle`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| POST        | `/v1/checkout/sessions/{id}/expire`    |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + the session in `expired`, or `409` when its intent has a charge a rail may still act on (Step 9)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| GET         | `/v1/account_holders`                  | `msisdn` (**required**, a Cameroon mobile number as `+2376XXXXXXXX`, `2376XXXXXXXX` or the national `6XXXXXXXX`), `payment_method_type` (**required**, a rail code this deployment offers _and_ whose rail exposes an account-holder API)                                                                                                                                                                                                                                                                                                                                                                                     | `200` + `account_holder`; `400` naming `msisdn` or `payment_method_type`; `502 provider_unavailable` when the rail could not be asked — **never a `200` with a null name** (issue #47)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| POST        | `/v1/customers`                        | `name` (≤256), `email` (≤512), `phone` (a Cameroon mobile number in any of the three spellings above), `address[line1]`/`address[line2]`/`address[city]`/`address[state]` (≤256 each), `address[postal_code]` (≤64), `address[country]` (ISO 3166-1 alpha-2, upper-cased on the way in), `address[latitude_microdeg]`/`address[longitude_microdeg]` (whole microdegrees, both or neither), `metadata[…]` — **at least one of `name`/`email`/`phone` is required, and `phone` alone is enough**; an address alone is not a customer, a coordinate included                                                                     | `201` + `customer`; `400` naming all three when none was sent; `400` naming `address` for a country that is not two letters, an over-long component, a scalar `address=Douala`, a coordinate that is not a whole number or is outside its axis, or half a coordinate (S4a, #67)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| GET         | `/v1/customers/{id}`                   |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `customer`, or `404 resource_missing` — **including for another merchant's id**, byte for byte (`a_foreign_customer_and_a_missing_one_are_the_identical_404`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| POST        | `/v1/customers/{id}`                   | as `POST /v1/customers`, plus: a field sent **empty** is _cleared_, which is a different request from omitting it. `address[…]` **replaces** the address whole rather than merging into it, and `address=` clears it                                                                                                                                                                                                                                                                                                                                                                                                          | `200` + `customer`; `400` naming `name` when the patch would clear the customer's last identifier; `409` when the customer has been erased; the uniform `404` (S4a)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| GET         | `/v1/customers`                        | `limit`, `starting_after`, `ending_before` (`cus_…` ids; not both)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | `200` + `list` envelope of `customer`, newest first, **erased customers included**. **No `email` filter**, deliberately — see [../flows/customers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/customers.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| DELETE      | `/v1/customers/{id}`                   |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `{"id", "object": "customer", "deleted": true}`, or the uniform `404`. **Never a `409` since 2026-09-10**: a customer nothing references is hard-deleted and a later `GET` is a `404`; one a payment intent, a checkout session or an invoice references is **anonymised** in place — every identifier `[redacted]`, the payment record intact, and a later `GET` a `200` carrying `deleted: true` (S4a, #68)                                                                                                                                                                                                                                                                                                                                                                                                                       |
| POST        | `/v1/invoices`                         | `customer` (**required**, a `cus_…` of yours), `currency` (as on an intent), `description` (≤1000), `due_date` (unix **seconds**, advisory — nothing reads it), `metadata[…]`                                                                                                                                                                                                                                                                                                                                                                                                                                                 | `201` + `invoice` in `draft` with no `number` and zero amounts; `400` naming `customer` when it is absent or not yours (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| GET         | `/v1/invoices/{id}`                    |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `invoice` with its `lines` expanded, or `404 resource_missing` — **including for another merchant's id**, byte for byte (`another_merchants_invoice_is_byte_identical_to_one_that_never_existed`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| POST, PATCH | `/v1/invoices/{id}`                    | `description`, `due_date`, `metadata[…]` — a field sent **empty** is _cleared_; `customer` and `currency` are **not** patchable                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `invoice`; `409` naming the status when the invoice is no longer a `draft`; the uniform `404` (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| GET         | `/v1/invoices`                         | `limit`, `starting_after`, `ending_before` (`in_…` ids; not both), `customer` (a `cus_…`), `status` (one of the five)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | `200` + `list` envelope of `invoice`, newest first; `400` naming `status` for a label vpay does not have — never an empty page (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| DELETE      | `/v1/invoices/{id}`                    |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `{"id", "object": "invoice", "deleted": true}`, and its lines go with it; `409` for anything but a `draft` — an issued invoice is **voided**, never deleted; the uniform `404` (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| POST        | `/v1/invoices/{id}/finalize`           |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + the invoice in `open` with its `number` assigned and `amount_due` frozen; `400` naming `invoice` when it has no lines; `409` when it is not a `draft` (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| POST        | `/v1/invoices/{id}/void`               |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + the invoice in `void`, **keeping its number**; `409` when it is not `open`, or when its payment intent has not been canceled (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| POST        | `/v1/invoices/{id}/mark_uncollectible` |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + the invoice in `uncollectible`, still owed and never expected; `409` as for `void`. **Emits no event** — see [../flows/webhooks.md](../flows/webhooks.md) (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| POST        | `/v1/invoices/{id}/pay`                | `success_url`, `cancel_url` (same rules as a checkout session's; each may be omitted when `merchant_clients[].invoices` configures it — D2) — **or**, to record a payment made outside vpay, `paid_out_of_band=true` with `out_of_band[method]` (`cash`, `cheque`, `bank_transfer` or `other`; **optional**, default `other`, so Stripe's bare flag works), `out_of_band[reference]` (≤500) and `out_of_band[received_at]` (unix **seconds**, default now, not in the future past 30 s, not before the second `finalized_at` falls in), and **no** URL                                                                        | `200` + the invoice with `payment_intent` and `hosted_invoice_url` set — a `pi_…` for `amount_remaining` and a hosted checkout session for it; `409` when it is not `open` or an intent is already live; `500 checkout_not_configured` when this deployment serves no checkout page (S4b). **With `paid_out_of_band=true`** (2026-09-23, RFC-0004 § 6): `200` + the invoice `paid`, `paid_out_of_band: true` and `out_of_band_payment` set, `invoice.paid` emitted, no intent, nothing posted to any ledger and **nothing verified**; `400` naming the parameter for every malformed field, for a URL sent with the flag and for `out_of_band[…]` sent without it; the same `409`s; no configured URL or publishable key needed                                                                                                             |
| POST        | `/v1/invoice_items`                    | `invoice` (**required**, an `in_…` of yours **in `draft`**), `description` (**required**, ≤1000), `quantity` (≥1, default 1), `unit_amount` (**required**, integer minor units)                                                                                                                                                                                                                                                                                                                                                                                                                                               | `201` + `line_item`, and the invoice's `amount_due` moves with it; `400` naming `invoice` when it is not one of your drafts (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| GET         | `/v1/invoice_items/{id}`               |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `line_item` whatever the parent's status, or the uniform `404` (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| POST, PATCH | `/v1/invoice_items/{id}`               | `description`, `quantity`, `unit_amount` — `amount` is **not** a parameter, ever                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | `200` + `line_item` with `amount` recomputed; `409` when the parent is no longer a `draft`; the uniform `404` (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| DELETE      | `/v1/invoice_items/{id}`               |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `200` + `{"id", "object": "line_item", "deleted": true}`, and the invoice re-totals; `409`/`404` as above (S4b)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

**The `customer` filter** on `GET /v1/payment_intents`,
`GET /v1/checkout/sessions` and `GET /v1/refunds` (2026-09-23, RFC-0004 § 5).
It is checked for shape only. Another merchant's `cus_…`, an unknown one and
one of yours with no rows are the same `200` empty page, never a `404`. A
malformed value is the `400` naming `customer` that `GET /v1/invoices` has
always answered. It is compared in the same `WHERE` as `merchant_id`, and the
cursors page inside the filtered set; a cursor on a row outside the filter
pages from that row's position. What each list compares is accepted in
ADR-0024 (D12 for sessions):

- **intents:** their own `customer`;
- **sessions:** their **own** `customer`, the one they render;
- **refunds:** their intent's `customer`, because a refund has none.

**For sessions created from 2026-09-23 on, the three lists agree
([ADR-0025](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0025-session-customer-onto-intent.md)).** A session created
with `customer=X` on an intent that has no customer now writes `X` onto the
intent, in the same transaction as the session. So the payment it collects is
listed by all three filters. A later session on that intent that names
another customer gets the `400` naming `customer`. Of two sessions created at
once for one such intent that name two customers, exactly one is created.

**Historical rows can still be in one list and not the others.** Intents whose
session named a customer before this change were not backfilled. They keep no
customer, so their payment is listed by
`GET /v1/checkout/sessions?customer=X` and **not** by
`GET /v1/payment_intents?customer=X` or `GET /v1/refunds?customer=X`.
ADR-0025 § No backfill says why: a backfill would have to choose between
sessions that named different customers.

_(Until ADR-0025 on 2026-09-23 this paragraph read: "**So one payment can be
in one list and not the others.** A session created with `customer=X` on an
intent that has no customer stores `X` on the session only. The payment that
session collects is listed by `GET /v1/checkout/sessions?customer=X` and
**not** by `GET /v1/payment_intents?customer=X` or
`GET /v1/refunds?customer=X`. Whether a session's customer should be written
onto such an intent is ADR-0024's **open question 3**." That is still true of
historical rows, as above.)_

A server at vpay 0.5.0 or older ignores `customer` and answers the whole
list. `GET /dash/v1/payment_intents` refuses it with a `400`.

**`GET /v1/events` renders an event through the same code the webhook
deliverer signs** (`vpay_api::model::EventObject`). That is deliberate: this
list is the documented fallback when a webhook is missed, and two renderers
would let it answer a different question from the one the webhook asked. The
`event` object is six keys, and the delivered webhook body is these same bytes:

```json
{
  "id": "evt_…",
  "object": "event",
  "type": "payment_intent.succeeded",
  "created": 1753401600,
  "livemode": false,
  "data": { "object": { "…": "the payment_intent, verbatim" } }
}
```

`created` is unix **seconds**, like every other `created` on this surface.
`type` is one of the fifteen in [../flows/webhooks.md](../flows/webhooks.md),
and thirteen of them have a writer: every type except
`payment_intent.created` and `payment_intent.processing`, which nothing emits
([../flows/webhooks.md](../flows/webhooks.md) § "Which of them is written, and
by what" names each writer). The CHECK `type_is_a_documented_event`
(migrations `0018`, `0029`, `0034`, `0036` and `0039`) closes the vocabulary
at the database. _(This read "one of the thirteen", named eight types as the
only ones ever written, and listed the CHECK's migrations up to `0036` until
2026-09-23. It had been wrong since 2026-09-10, when `payment_intent.canceled`
gained a writer and migration `0039` added `customer.created` and
`customer.updated` with theirs. The two refund types gained writers on
2026-09-16.)_ `livemode` comes off the stored row, not from
configuration read at render time, so redeploying does not change what a
delivered event says about itself.

**`data.object` is the same 14-key `payment_intent`
`GET /v1/payment_intents/{id}` returns** — `id`, `object`, `amount`, `currency`,
`status`, `payment_method_types`, `payment_method_details`, `next_action`,
`last_payment_error`, `metadata`, `description`, `customer`, `created`,
`livemode` — twelve until 2026-09-06, when S4a's `customer` made thirteen, and
thirteen until 2026-10-24, when `payment_method_details` made fourteen (an
event written before then has thirteen); rendered by
`vpay_api::model::PaymentIntentObject` at the moment the transition happened and
stored verbatim. It is a **snapshot, not a re-read**: an intent that changed
afterwards still shows what was true when the event was emitted. Neither the
delivered body nor this endpoint re-validates it against a payment-intent shape,
so an SDK version that predates a future object type can still receive the
event rather than failing to decode it.

**Except on `checkout.session.expired`, whose `data.object` is a
`checkout.session`; `customer.deleted`, whose `data.object` is a `customer`;
and the four `invoice.*` types, whose `data.object` is an `invoice` with
`lines.data` **empty** ([../flows/invoices.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/invoices.md) says
why — the body is rendered inside the transition's own transaction, and the
`/v1` object always carries the lines).** These are the types whose payload is
not a `payment_intent` or a refund. The session is the 14-key object documented below, with `status` already
`expired`, `payment_status` whatever the money did, and **`url` always
`null`**: a hosted session's `url` carries its `client_secret` in the fragment,
and a webhook body is stored, delivered at-least-once and replayed. So `url:
null` here does **not** mean the session was embedded — read `ui_mode`.
`client_secret` is absent entirely. The event is emitted when vpay's hourly
sweep expires a session past its horizon, and **only** then: a session the
settlement finished already produced a `payment_intent.*` event for the same
thing, and `POST /v1/checkout/sessions/{id}/expire` emits nothing because you
asked for it.

**`customer.deleted`'s `data.object` is the customer with every identifier
already `[redacted]`**, and it is emitted by **both** the twelve-month
retention sweep and `DELETE /v1/customers/{id}` — in the same transaction as
the erasure either way.

Both halves of that sentence reverse what this page said until 2026-09-10
([#68](https://github.com/vaam-apps/vpay/issues/68),
[#96](https://github.com/vaam-apps/vpay/issues/96) item 2), and the arguments
are worth knowing. The body used to carry the payer's `name`, `email` and
`phone`, on the grounds that a hard delete is unobservable by polling and this
was the only record of who was erased; vpay stores that body in `events` for
ever, and between the merchant's convenience in identifying the payer and the
payer's erasure being real, the erasure wins. `DELETE` used to emit nothing,
on `POST /v1/checkout/sessions/{id}/expire`'s "you asked for it" reasoning;
that reasoning holds for the caller and not for the merchant's _other_
systems, which is what a webhook is for.

**So the event tells you `id`, `created`, `livemode`, your own `metadata` and
`deleted: true`, and nothing about the person.** If you need to know which of
your users a `cus_…` was, that mapping is yours to keep — you received it in
`customer.created` and in every `customer.updated`. See
[../flows/customers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/customers.md).

**`customer.created` and `customer.updated` joined the vocabulary on
2026-09-10** ([#66](https://github.com/vaam-apps/vpay/issues/66)); this
paragraph said neither was in it, and that was true while nothing wrote them.
Both carry the same seven-key `customer` object below. `customer.updated`
carries the **merged** `metadata` as committed — vpay computes the key-wise
merge under the row's lock, so two concurrent updates produce two events
describing the two committed states rather than one describing a merge that
was lost. A `POST /v1/customers/{id}` with **no body** is Stripe's no-op and
emits nothing, because nothing changed. See
[../flows/customers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/customers.md), "Events".

### Payment-method types (2026-10-23)

`payment_method_types[]` takes two kinds of value, and one intent may mix
them ([ADR-0029](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0029-card-and-bank-adapters-and-payment-method-routing.md)
D6):

- **A rail code** (`mtn_momo`, `orange_money`, `notchpay`) means that rail,
  pinned. Exactly what it meant before method types existed.
- **A payment-method type** (`mtn_wallet`, `orange_wallet`) means the payer's
  wallet network. A create accepts one only when an enabled rail here serves
  it in the intent's currency, else `400` naming `payment_method_types`.
  `card` and `bank_transfer` are reserved and refused with a message saying
  so.

A confirm whose `payment_method_data[type]` is a method type is **routed**:
vpay ranks every rail that serves the type, is enabled and settles the
currency, and charges the first. The payer's fields sit under the type,
`payment_method_data[mtn_wallet][msisdn]`. `payment_method_options[<type>][rail]`
pins one rail; a pin that cannot take the payment is a `400` naming that
parameter, never a fallback to another rail. The ranking's formula is
**provisional** (`provisional-1`: a configured weight per rail, equal by
default, ties to the lower rail code) until
[RFC-0008](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/rfc/0008-payment-method-routing.md)'s 2026-10-23 revision is
decided.

**Two things a merchant should know.** `orange_wallet` is served by a
redirect rail (`orange_money`, which needs `return_url`) and a push rail
(`notchpay`, which needs `msisdn`), so a server-side confirm has to pin to
know which fields to send. The checkout session's browser answer carries
the ranked rail's flow and fields under the type's own entry; the checkout
page rendering it is slice 2 of
[the plan](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/plans/2026-10-23-method-type-routing.md), unverified. The
rail chosen and the method type are on the intent since 2026-10-24, as
`payment_method_details` (below); the ranking that chose the rail is
recorded in vpay's database (`routing_decisions`) and is on no `/v1` object.
Neither SDK can send a method-type confirm or a pin
([../sdks/parity.md](../sdks/parity.md), dated 2026-10-23). _(Until
2026-10-24 this said the rail and the type were "not on the `/v1` object: a
merchant cannot read them from the API yet".)_

**A routed charge is refunded under its method type or its rail's code.**
Since 2026-10-24 `POST /v1/refunds` accepts the charge's method type as the
key, `destination[<method type>][…]` (`destination[mtn_wallet][msisdn]`),
beside `destination[<rail code>][…]`, so a merchant refunding a routed `mtn_wallet`
or `orange_wallet` charge on a rail that needs a payee no longer has to know
which rail won. The type is the one the charge records (`charges.method_type`,
migration `0053`): set on every routed charge and on a rail-code charge whose
rail serves one type, absent on a rail-code charge on a rail serving several
and on charges written before `0053`. Another type, a type on a charge that
records none, or both keys at once, is a `400` naming `destination`
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-refund-by-method-type.md)).
The rail itself is on the intent since the same day, the second half of the
maintainer's "Both": `payment_method_details.rail`. _(Until then this said
"the rail itself is still on no `/v1` object … it is not built".)_

**`payment_method_details`: what the intent's charge was made with.** Since
2026-10-24 (migration `0054`, the maintainer's "Go with A") every
`payment_intent` carries it — `null` until the intent has a charge, then:

```json
"payment_method_details": { "type": "mtn_wallet", "rail": "mtn_momo" }
"payment_method_details": { "type": null, "rail": "notchpay" }
```

- `rail` is the code of the rail the charge was made on, and is never `null`
  inside the object. One charge per intent, forever, so it is one rail.
- `type` is the method type the charge records — the same value a refund's
  `destination[<method type>]` must name — or `null` where it records none:
  a confirm by the code of a rail serving several types (`notchpay`), or a
  charge made before migration `0053`. It is never inferred from the rail,
  so an old `mtn_momo` charge says `null`, not `mtn_wallet`.
- It is the **outcome** of routing, never the decision: the candidates,
  scores, exclusions and configuration version stay in `routing_decisions`
  ([ADR-0029](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0029-card-and-bank-adapters-and-payment-method-routing.md)
  D10, amended that day).
- Every surface that renders the intent carries it — the `/v1` routes, the
  payer's `/v1/browser` routes (so the payer sees the rail too) and every
  `payment_intent.*` event written since. An event written before
  2026-10-24 is the snapshot it was and has no such key; nothing rewrites
  `events.data`.
- The name is Stripe's, from its `Charge` object; Stripe puts no such key
  on a PaymentIntent, so stripe-node passes it through untyped. Both vpay
  SDKs model it as optional, because an older vpay omits it.

Evidence: [verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-rail-on-v1.md);
the plan: [../plans/2026-10-24-rail-on-v1.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/plans/2026-10-24-rail-on-v1.md).

### The `customer` object (S4a)

The merchant-owned record of a payer you expect to see again. **Nine keys**,
and a tenth only on an erased one — the object whose _rules_ matter more than
its shape; [../flows/customers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/customers.md) is the whole of
them.

```json
{
  "id": "cus_…", "object": "customer",
  "name": null, "email": null, "phone": "237600000200",
  "address": null,
  "metadata": { "order_id": "1234" },
  "created": 1753401600, "livemode": false
}
```

**At least one of `name`, `email` and `phone` is always present, and `phone`
alone is enough** — the example above is a complete customer, and that is the
maintainer's decision of 2026-09-05 rather than an accident of the sample.
On a mobile money rail the phone number _is_ the payer.

`phone` is echoed back **canonicalised** — `2376XXXXXXXX`, twelve digits, no
`+` — whatever spelling was sent, because it is the value a rail is given.
`+237 6 00 00 02 00` and `600000200` both read back as the number above.

**`address` is one nested object of eight nullable components** — Stripe's
`line1`, `line2`, `city`, `state`, `postal_code`, `country`, **plus**
`latitude_microdeg` and `longitude_microdeg` — or `null` when the customer has
none ([#67](https://github.com/vaam-apps/vpay/issues/67), 2026-09-10; this
paragraph called it a gap until then, and said _six_ until 2026-09-11). Send
it as `address[line1]=…` and so on; `country` is ISO 3166-1 alpha-2 and is
upper-cased on the way in, as `phone` is canonicalised and for the same
reason. An update **replaces** the address whole rather than merging into it,
so correcting a street means sending the city again — and `address=` removes
it. There is no `address[city]=` clearing one component: an address is one
fact, not eight, and a component-wise merge would assemble an address that was
never anybody's out of two.

**The two coordinate keys are vpay's own, and Stripe has no equivalent.** An
address in vpay means both the formal address and the GPS point: formal
addressing is unreliable across the markets vpay serves, and a coordinate is
how a place is actually found. A Stripe-shaped decoder meets two keys it does
not know, which is additive and safe; code ported the other way loses them.

They are **integers in microdegrees** — millionths of a degree — and the unit
is in the field name for the reason it has to be: 4.061°N is `4061000`, and
`4.061` is a `400` naming `address` rather than a value vpay rounds. No
floating-point number appears anywhere on this API, on this object or on any
other.

```json
"address": {
  "line1": "12 Rue Njo-Njo", "line2": null,
  "city": "Douala", "state": null, "postal_code": null, "country": "CM",
  "latitude_microdeg": 4061000, "longitude_microdeg": 9786000
}
```

Send **both halves or neither**: half a coordinate is a line right round the
planet, and one on its own is a `400` naming `address`. The ranges are the
definition of the units — `latitude_microdeg` in −90000000…90000000 and
`longitude_microdeg` in −180000000…180000000 — and anything outside is a `400`
too. On an **erased** customer both come back `null` while the six formal
components come back `[redacted]`: there is no integer that is not a possible
place, so the marker is not a value they can take.

There is still no `last_used_at`, and that one is deliberate — it is the
twelve-month retention sweep's clock, vpay moves it for its own reasons, and
putting it on the wire would invite an integration to build on it.

**A customer is erased, not flagged**, and since 2026-09-10 `DELETE` always
succeeds or answers the uniform `404`. Which erasure you get depends on
whether anything references the customer, and the difference is visible:

- **nothing references it** → the row is gone and a later `GET` is a `404`;
- **a payment intent, a checkout session or an invoice does** → the row stays,
  every identifier on it becomes the literal `[redacted]`, your `metadata`
  is untouched, and a later `GET` answers `200` with `deleted: true`. The
  payment record keeps its amounts, its status and its `customer`; what it no
  longer has is a payer on it.

That asymmetry is Stripe's, and it is what keeps a `cus_…` you stored
resolving for the customers vpay actually took money from. `deleted: true` is
the key to branch on; it is **absent** on a live customer rather than `false`,
so "the server said nothing" and "the server said no" stay apart.

An erased customer is still returned by `GET /v1/customers`, and it cannot be
updated or attached to a new payment — both are a `409`.

### The `invoice` object (S4b)

A merchant's bill to one customer. **Twenty-one keys** since 2026-09-23, when
migration `0049` added `paid_out_of_band` and `out_of_band_payment` (RFC-0004
§ 6), counted from the rendering rather than from this list and pinned by
`the_invoice_object_is_the_documented_twenty_one_keys` (which was
`…_nineteen_keys` until that day) — it said _seventeen_
until the S4b review on 2026-09-07, when the count was measured and no test of
any name existed to hold it. _(And it said **eighteen**, naming the test
`…_documented_eighteen_keys`, until 2026-09-23. It had been wrong since
2026-09-10, when migration `0042` added `amount_refunded` and the test was
renamed with it; see [../flows/invoices.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/invoices.md). The
example below gained that key the same day this was corrected.)_ Like the customer, this is the object whose
_rules_ matter more than its shape;
[../flows/invoices.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/invoices.md) is the whole of them.

```json
{
  "id": "in_…", "object": "invoice",
  "customer": "cus_…", "currency": "xaf",
  "status": "open", "number": "A7K3M9QP-000001",
  "amount_due": 11000, "amount_paid": 0, "amount_remaining": 11000,
  "amount_refunded": 0,
  "paid_out_of_band": false, "out_of_band_payment": null,
  "due_date": null, "description": "September hosting",
  "metadata": { "order_id": "1234" },
  "payment_intent": null, "hosted_invoice_url": null,
  "lines": {
    "object": "list", "has_more": false, "url": "/v1/invoice_items",
    "data": [
      { "id": "ii_…", "object": "line_item", "description": "Hosting",
        "quantity": 1, "unit_amount": 5000, "amount": 5000,
        "currency": "xaf", "livemode": false }
    ]
  },
  "status_transitions": {
    "finalized_at": 1753401600, "paid_at": null,
    "voided_at": null, "marked_uncollectible_at": null
  },
  "created": 1753401600, "livemode": false
}
```

**`customer` is never `null`**, unlike a payment intent's: an invoice is a bill
to somebody, and one that names no payer is one nobody can be asked to pay.

**`lines` is always expanded**, and `has_more` is always `false`. vpay does not
implement Stripe's `expand[]` at all, and an invoice without its lines is a
total with no explanation. The list is not paged; `url` points at
`/v1/invoice_items`, a route that exists, rather than Stripe's
`/v1/invoices/{id}/lines`, which vpay does not serve.

**A line's `object` is `line_item` and its route is `/v1/invoice_items`.**
Stripe has two objects where vpay has one — see the flow doc. The same `ii_…`
is addressed on one and rendered as the other.

**`number` is `null` exactly while the invoice is a `draft`.** It is
`{prefix}-{000001}` from that merchant's own sequence, assigned at finalize,
never reused, and **kept** by a voided invoice — a number that vanished is a
hole an accountant reads as a destroyed document.

**All three amounts are integer minor units**, and `amount_paid` is `0` or
`amount_due` — partial payments are out of scope, enforced by the database.

**`due_date` is advisory.** Nothing in vpay reads it: there is no dunning, no
reminder and no automatic transition.

**`hosted_invoice_url` is a checkout session, not an invoice page.** vpay has
no invoice page; a payer following it sees the existing hosted checkout. It is
`null` until `POST /v1/invoices/{id}/pay`.

**Inside an `invoice.*` webhook body, `lines.data` is empty.** The event is
rendered inside the transition's own transaction; this endpoint always carries
the lines. See [../flows/webhooks.md](../flows/webhooks.md).

**`paid_out_of_band` and `out_of_band_payment` (2026-09-23).** `true` and a
record exactly when the merchant recorded that the invoice was settled outside
vpay; `false` and `null` otherwise, including on every bill a payer paid
through a rail. The record is four keys and no `object`:

```json
"out_of_band_payment": {
  "id": "mp_…", "method": "cash | cheque | bank_transfer | other",
  "reference": "Cheque 0042", "received_at": 1753401900
}
```

**Nothing in vpay verified it** — it is the merchant's statement, echoed — and
`reference` reads `[redacted]` once the invoice's customer has been erased,
because a reference routinely names the payer.

### The `account_holder` object (issue #47)

Whose mobile-money account a number is. **A stateless read of the rail** —
vpay creates nothing, stores nothing and has no `id` for it.

```json
{ "object": "account_holder", "payment_method_type": "mtn_momo",
  "name": "David Mbarga", "verified": true }
```

Four keys, always all four.

| Field                 | Type               | Notes                                                                                                                                              |
| --------------------- | ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| `object`              | `"account_holder"` | a resource of its own, not an overloaded `customer` — a Stripe `customer` is a stored, merchant-owned object with a lifecycle, and this is a query |
| `payment_method_type` | string             | the rail the question was put to, echoed back                                                                                                      |
| `name`                | string or **null** | the registered holder's name. `null` means **the rail answered and has no record of this number**                                                  |
| `verified`            | boolean            | `true` exactly when `name` is present. Not a claim that anything was cryptographically verified                                                    |

**`name: null` and an error are two different answers, and a caller must not
collapse them.** `null` is a fact about the _number_: the rail was asked and
does not know it. A rail that could not be _asked_ — down, refusing our
credentials, misconfigured — is a `502`/`500`, never a `200` with a null
name, because reporting a lookup that never happened as "not registered"
would tell a caller a real person's account does not exist. A rail with no
account-holder API at all is a `400` naming `payment_method_type`.

**A name, and nothing else.** MTN's underlying response carries a birthdate,
a locale and a gender; vpay projects them away before anything can log or
store them. Nothing about the query is persisted — not the number, not the
name, not the fact that it was asked. There is **no rate limit** on this
route today, which means a merchant credential can turn a list of numbers
into a list of names; that, and the audit-log and dedicated-scope questions,
are reserved decisions written down in
[../flows/account-holder-lookup.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/account-holder-lookup.md).

**No `livemode` key**, unlike every other object here — there is no row for
it to be read off, and reading it from configuration at render time would be
a weaker guarantee wearing the same field name. Also recorded in the flow
doc.

### The `checkout.session` object (Step 9)

A session references a PaymentIntent you already created; it never creates one.
Amount, currency and the rails on offer stay on the intent.

```json
{
  "id": "cs_…", "object": "checkout.session", "livemode": false,
  "payment_intent": "pi_…", "ui_mode": "hosted",
  "status": "open", "payment_status": "unpaid",
  "success_url": "https://shop/ok?sid={CHECKOUT_SESSION_ID}",
  "cancel_url": "https://shop/cancel", "return_url": null,
  "url": "https://checkout.example/c/cs_…?key=pk_…#cs_…_secret_…",
  "customer": null,
  "expires_at": 1757000000, "created": 1756913600,
  "client_secret": "cs_…_secret_…"
}
```

`status` is `open`, `complete` (the intent reached `succeeded`) or `expired`
(24 hours from create, or the intent reached a terminal non-success state —
reported as `expired` with `payment_status: failed`). `payment_status` is
`unpaid` / `paid` / `failed`. There is no `line_items`, no `mode`, no
`amount_total` and no refunds; field names mirror Stripe's **only** where the
semantics match, and `sdks/stripe-compat` gets no row for any of it.

**`url` carries a live payer credential in its `#fragment`** — do not log it,
and do not move it into a query string. `client_secret` is rendered by
`create` and `retrieve` and never by `list`; both merchant SDKs redact it, and
the `url`'s fragment with it, from `Debug`/`util.inspect` while leaving
`JSON.stringify` faithful.

`{CHECKOUT_SESSION_ID}` in any of the three URLs is a **literal placeholder**
vpay substitutes when it forwards the payer. It is the only thing vpay ever
writes into a URL you supplied ([../flows/browser-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/browser-checkout.md)'s
D3 and D5); a URL without it gets a return with no correlation.

Creating a session requires `checkout.public_base_url` in the deployment's
configuration. Without it there is no page for a `url` to point at, and the
answer is `checkout_not_configured` — **status `500`, not `503`**, because
[ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md) derives the status from the error's
category and never from a call site. That is a known wart with an owner; see
[../flows/hosted-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md).

**`?type=` is NOT implemented.** A `type` filter interacts with the cursor —
`has_more` and the `seq` window both have to be computed over the filtered set,
or paging silently skips rows — and half of that is worse than none. `?type=…`
is **ignored**, not refused, exactly as every other handler on this surface
ignores unknown query parameters, so a caller who sends it gets an unfiltered
page. See [../status.md](../status.md).

### What a webhook receiver sees

The delivered body is byte-for-byte the `event` object above. Four headers
accompany it (`vpay_worker::webhooks::handle_deliver`):

| Header             | Value                                                                                                    |
| ------------------ | -------------------------------------------------------------------------------------------------------- |
| `Content-Type`     | `application/json`                                                                                       |
| `Vpay-Signature`   | `t=<unix seconds>,v1=<hex>` — one `v1=` per configured secret, so **two** during a rotation              |
| `Stripe-Signature` | the **same string**, byte for byte, so `stripe.webhooks.constructEvent` verifies it with the vpay secret |
| `Vpay-Event-Id`    | the `evt_…` this delivery carries                                                                        |

There is no custom user agent: the request goes out on
`vpay_provider::http::client_with_timeouts`, which sets none, so a receiver sees
reqwest's default. Do not filter on it.

`Vpay-Event-Id` is a **convenience for an access log, not evidence** — only the
body is signed, so a receiver must read `event.id` out of the verified body and
dedupe on that. **Delivery is at-least-once and unordered:** concurrent worker
tasks and the retry ladder can deliver two of your events out of the order they
happened, so do not decide state from arrival order — reason from
`event.created` and the object's own `status`. A failing delivery is retried
**8 times over about 31 hours** and then abandoned, and every non-2xx walks that
whole ladder, `4xx` included: answering `410 Gone` does not stop it. Verify the raw bytes as received: a framework that parses the
JSON and re-serialises it before verifying breaks every delivery. Both SDKs ship
the verifier (`vpay_sdk::webhooks::verify`, `@vaam-apps/vpay-sdk`'s `verifyWebhook`), both
reject a `t` more than 5 minutes from the receiver's clock, and both try every
`v1=`. The request deadline is **10 seconds end to end** (5 to connect), so
acknowledge with any `2xx` first and do the work afterwards; a `3xx` is a failed
attempt, because the client refuses redirects. Diagnosis and replay are
[../runbooks/webhook-delivery-failures.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/webhook-delivery-failures.md).

**A webhook that is never delivered leaves nothing on this surface to say
so.** A delivery that exhausts its retry ladder is recorded in
`webhook_deliveries` and logged with `alert = true`; the merchant is not told.
`GET /v1/events` is how they find out, by polling.

**`confirm` reaches a rail, and has four outcomes.** It performs every write
the lifecycle requires — a `submitting` charge row committed with its
`provider_reference_id` (and, on a redirect rail, the merchant's
`return_url`), then a `provider_requests` row with no status — _before_
calling the adapter. Which outcome you get is decided by the rail's answer,
never by anything the handler knows about rails:

| Outcome                       | Answer                                                             | What moved                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| ----------------------------- | ------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Push rail accepted            | `200`, intent **`processing`**, `next_action: null`                | charge `submitted`; the payer's handset is prompting (`a_push_confirm_the_rail_accepts_moves_the_intent_to_processing`)                                                                                                                                                                                                                                                                                                                                                                                                      |
| Redirect rail accepted        | `200`, intent **`requires_action`**, `next_action.redirect_to_url` | charge `submitted` with the rail's token **and** URL, committed before this response was built (`redirect_confirm_commits_the_rails_material_before_it_answers`)                                                                                                                                                                                                                                                                                                                                                             |
| Rail declined                 | `409` `charge_declined`                                            | charge **`failed`** with its `failure_code`; the intent keeps `requires_payment_method` and carries `last_payment_error`; **one `payment_intent.payment_failed`**, in the same transaction (since 2026-09-10, [#57](https://github.com/vaam-apps/vpay/issues/57) — the same type the poll path emits, and you cannot receive both for one intent). A retry is a **new** PaymentIntent (`a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read`, `credentials_the_rail_refuses_are_a_page_and_a_terminal_charge`) |
| Rail unreachable / unreadable | `502` `provider_unavailable`                                       | **nothing.** The charge stays `submitting` because we do not know what the rail did (`an_unreachable_rail_leaves_the_charge_where_recovery_expects_it`)                                                                                                                                                                                                                                                                                                                                                                      |

**After a `502`, retry the same call under the same `Idempotency-Key`.** If
the first attempt did reach the rail, that retry gets a `409` whose message
is _"A charge for this PaymentIntent is being resolved with the rail; poll
`GET /v1/payment_intents/{id}` — do not create a new PaymentIntent."_ Do
what it says: on a push rail, opening a second intent prompts the payer's
handset a second time for the same money. Only once the charge is
**terminal** does the `409` say "create a new payment intent to try again".

**Two `400`s happen before any charge exists**, so the intent is still
confirmable on another rail afterwards:

- the intent's `currency` is not the one the chosen rail settles in — `400`
  naming `payment_method_data[type]`
  (`a_rail_that_settles_in_another_currency_is_refused_before_any_charge`);
- `return_url` is missing on a redirect rail, is not `http`/`https`, or is
  over **2048** characters — `400` naming `return_url`
  (`a_return_url_that_is_not_a_bounded_web_url_is_refused_before_any_charge`).

A second confirm is `409` because the first one's charge row is still there
(`a_second_confirm_cannot_produce_a_second_charge`), and a cancel after a
confirm is `409` too, because the rail may hold a live payment. See
[../flows/crash-safety.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md).

`next_action` is `null` on every intent except one in `requires_action`,
where it is a `redirect_to_url` carrying the rail's `url` and your
`return_url` — and the **same** `next_action` comes back from
`GET /v1/payment_intents/{id}`, so losing the confirm's response does not
strand the payment. There is no other `next_action` type.

**Every outcome above has been observed against a WireMock host.** Separately,
the 2026-09-15 MTN Collections tests settled **over seven payments against
MTN's real sandbox**, as confirmed on 2026-10-20 by Valantine Suh (@Valsuh45), who performed them. This corrects the former claim that neither MTN nor Orange had been
contacted; Orange remains untested.
([Verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15.md).)

_(The second half of this paragraph said "nothing polls a
`submitted` charge yet … `succeeded` has never happened" until 2026-09-03; Step
4's worker retired it. A `processing` intent is now driven to `succeeded` by
`vpay_worker`, and Step 5 delivers the webhook that follows — against WireMock
hosts, on a developer machine and in CI. That earlier evidence predates the
separate MTN sandbox tests.)_ See
[../status.md](../status.md).

### Bodies, and the `Idempotency-Key` header

Request bodies are `application/x-www-form-urlencoded`, bracket-nested
Stripe-style, decoded by `vpay_api::form` (both `k[0]=v` and `k[]=v` array
spellings; `both_array_spellings_produce_the_same_array`). A JSON body is
refused with a 400 telling the caller to send a form
(`a_json_body_is_told_to_send_a_form`). Bodies over **64 KiB** are refused by
a layer on the whole `/v1` nest (`a_body_over_the_limit_is_refused_by_the_layer`).

**`Idempotency-Key` is required on every `POST`** — not optional as it is at
Stripe. A request without one is `400`
`invalid_request_error`/`invalid_request` naming `idempotency_key`
(`a_post_without_an_idempotency_key_is_the_documented_400`). Keys are 1–255
printable-ASCII bytes and live for 24 hours.

| Situation                                | Answer                                                | Test                                                                       |
| ---------------------------------------- | ----------------------------------------------------- | -------------------------------------------------------------------------- |
| Same key, same body, first call finished | the **stored response, byte for byte**                | `a_replayed_idempotency_key_returns_the_same_object_and_no_second_row`     |
| Same key, different body                 | `400` `idempotency_error`/`idempotency_key_in_use`    | `a_reused_key_with_a_different_body_is_the_400_envelope`                   |
| Same key, first call still running       | `400` `idempotency_error`/`idempotency_key_in_flight` | `a_key_whose_first_request_is_still_running_is_answered_with_its_own_code` |
| First call answered `5xx`                | key released; the retry re-executes                   | `a_5xx_releases_its_idempotency_key_so_the_retry_re_executes`              |
| Deployment changed under a replay        | the replay still answers what the original did        | `a_replay_survives_the_rail_being_disabled`                                |

**Stripe answers `409` for a key still in flight; vpay answers `400`.**
[ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md) derives the status from the error's
`Category`, and `Category::Idempotency` is `400`/`idempotency_error` for both
idempotency codes. Splitting one `type` across two statuses is an ADR-level
change and is left as a maintainer decision; the `code` is what an SDK should
branch on. Recorded in `ApiError::IdempotencyKeyInFlight`'s own doc comment.

### Error codes a `/v1` caller can actually receive

`invalid_request` (400), `idempotency_key_in_use` (400),
`idempotency_key_in_flight` (400), `forbidden` (403),
`resource_missing` (404), `unknown_route` (404), `invalid_state` (409),
`resource_conflict` (409, a database uniqueness refusal),
`charge_declined` (409), `checkout_session_expired` (409),
`checkout_session_complete` (409), `provider_unavailable` (502),
`service_unavailable` (503), `checkout_not_configured` (500),
`internal_error` (500). _(`not_implemented`
(501) was on this list until 2026-09-03. The last `NotImplemented` token,
`mtn_momo::refund`, was retired on 2026-09-15 when the Disbursements
`transfer` call was written, so `cargo xtask verify-status` now prints **zero**
and **no shipping code can produce a `501` at all**. That says nothing about
whether MTN refunds work — the call has never been made; see
[../status.md](../status.md).)_ _(~~Zero~~ and ~~no `501` at all~~ were wrong
from the day they were written, 2026-09-16, and are struck 2026-09-23.
`orange_money::refund` had become a `NotImplemented` token on 2026-09-15
(RFC-0003 § 5), so `verify-status` prints **1**, and an Orange refund answers
the merchant `not_implemented` (**501**), as "Not served — the honest 404 stands" below says
(`an_unbuilt_rail_refund_fails_and_releases_its_reservation`,
`backends/tests/integration/tests/refunds.rs`). That makes
`not_implemented` (501) a code a `/v1` caller can receive again, from
`POST /v1/refunds` on Orange and nowhere else.)_ _(And on Notch Pay since
2026-10-20: `notchpay::refund` is a declared token too (RFC-0012 § 7), so
`verify-status` prints **2** and `POST /v1/refunds` answers `501` on either
rail. Notch Pay is the first shipping rail that refunds to the instrument
that paid (`RefundDestination::Origin`), so a `destination` sent to it is a
`400` naming `destination` before the token is reached.)_
Every one is derived from a `Category`; see
[../flows/errors.md](../flows/errors.md). `Category::Conflict` now carries
three codes rather than its default alone — `invalid_state`,
`checkout_session_expired` and `checkout_session_complete` — for the reason
`Category::Idempotency` carries two: the status comes from the category and
the `code` is what an SDK branches on, and a merchant must be able to tell
"this intent is already processing" from "your payer's checkout is over".

### Using the official Stripe SDKs

A merchant with an existing Stripe integration can point `stripe-node` at
vpay: build it with an empty key and the sealing `httpClient`, which signs each
request and opens each answer on `stripe-node`'s behalf.

```js
import Stripe from "stripe";
import { createStripeHttpClient } from "@vaam-apps/vpay-sdk/stripe";

const stripe = new Stripe("", {
  httpClient: createStripeHttpClient({
    baseUrl: "https://api.vpay.example",
    clientId: "acme-cameroon",
    privateKey: readFileSync("./merchant.seed", "utf8"),
    serverKeys: { current: process.env.VPAY_SERVER_KEY_CURRENT, next: process.env.VPAY_SERVER_KEY_NEXT },
  }),
  host: "api.vpay.example",
  port: "443",
  protocol: "https",
});
```

An `authenticator` can no longer do this: the signature is the request body, so
the thing that signs has to own the transport. The adapter and its limits are
[../flows/stripe-sdk-compat.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/stripe-sdk-compat.md).

Two response headers exist for those clients specifically. Every response
carries the request id under **`request-id`** as well as `x-request-id`, with
one value, because `request-id` is the only spelling stripe-node reads when
it populates `err.requestId`. Every response the error renderer produces also
carries **`stripe-should-retry`**, derived from the error's
[`Classify::retry`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md) — `false` on a `409`,
which stripe-node would otherwise retry unconditionally, and `true` on an
in-flight idempotency key, which it would otherwise never retry. `405` and
`413` are produced above that renderer and carry neither the envelope nor the
header.

`Stripe-Version`, `Stripe-Account`, `Stripe-Context` and the
`X-Stripe-Client-*` headers are accepted and ignored; vpay advertises no
dated API version and echoes none.

**A request field is refused only when ignoring it would change where or when
money moves.** `confirm: true` on create is refused with `param: "confirm"`
rather than dropped, and so are `capture_method` with any value other than
`automatic`, `application_fee_amount`, `transfer_data` and `on_behalf_of` —
each a `400` naming the field, on both POST bodies. vpay has no authorise-now
/ capture-later split and no Connect, so silently dropping one of those would
settle a merchant's money at a time, or to an account, they neither asked for
nor can see in the response. Everything else Stripe sends and vpay does not
implement — `setup_future_usage`, `confirmation_method`, `receipt_email`,
`statement_descriptor`, `expand` — is accepted and ignored,
because none of it changes the payment that results. `metadata` is accepted
on both bodies too, but it is not on that list: `metadata` is stored; the
rest are dropped — it is persisted on the intent and comes back on every
read.

**`customer` left the dropped list on 2026-09-06** (S4a) and joined
`metadata`: it is accepted, **stored**, and rendered on every read of the
intent. It was on that list honestly for as long as there was nothing to
point at — a merchant who sent one got the payment they asked for, from the
payer they asked, for the amount they asked — and migration `0034` is what
gave it somewhere to point. The consequence for a client is worth stating:
a `cus_…` that is not this account's is now a `400` naming `customer`, where
an older vpay answered `200` and dropped it.

**A replayed response carries the advisory the original carried.** Migration
`0025` stores the header's own value beside the status and body
(`idempotency_keys.response_retry`), written from the rendered response's
`HeaderMap` and re-emitted unchanged — never re-derived from the stored
status, which is what ADR-0011 forbids and what would make the replay
disagree with the response it replays. A stored `2xx` carries `NULL` there and
its replay emits no header, because a `2xx` never reaches the error renderer.

[../flows/stripe-sdk-compat.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/stripe-sdk-compat.md) is the full
list of what carries over and what does not, and what has actually been
proven — `sdks/stripe-compat` drives the real `stripe` package against a real
stack, and CI runs it.

### Not served — the honest 404 stands

| Method | Path          | Why                 |
| ------ | ------------- | ------------------- |
| GET    | `/v1/balance` | no ledger read path |

`POST /v1/refunds` **left this table on 2026-09-16** (RFC-0003 § 2, Wave 3),
together with `POST /v1/refunds/{id}`, `GET /v1/refunds` and
`POST /v1/refunds/{id}/cancel`, which are now served. The entry it left
behind is kept verbatim below, because what it says about the **rails** is
still true and is the thing a reader of a newly-served route most needs. One
clause in it has since been narrowed and is quoted here unedited: "no
deployment holds a Disbursements subscription key" became imprecise on
2026-09-16, when the e2e/demo stack was given a stub one aimed at a WireMock
container so the SDKs' live refund suites could run. No **real** MTN
Disbursements credential exists in this project, and that product has still
never been called:

> | POST | `/v1/refunds` | nothing routes to a writer: `vpay_db::Refunds` gained `create` and `cancel` on 2026-09-15 (RFC-0003 § 3, this column read "exposes one read and no write" until then), and nothing in a shipping binary calls either, because this method is the only way in and it is not routed. Neither rail answers `Unsupported`, and neither has ever executed a refund: `mtn_momo::refund` makes MTN's Disbursements `transfer` call since 2026-09-15, but **no deployment holds a Disbursements subscription key and that product has never been called from this repository**, while `orange_money::refund` is a `NotImplemented` token since the same day (an Orange refund is an outbound transfer and this repository has no Orange transfer specification — RFC-0003 § 5; this column said Orange answered `Unsupported` until that date). `GET /v1/refunds/{id}` **is** served, and renders the ten-key object — issue #46's `fee` included, `null` on every refund this deployment can produce

What the four routes do **not** mean, and the paragraph above is why this is
spelled out: a `201` from `POST /v1/refunds` says vpay wrote the refund,
reserved its amount against the intent, emitted `charge.refunded` and
instructed the rail. It does **not** say money moved. The refund is `pending`
and **nothing in this repository settles it** — the port has no refund status
read, so there is no refund poll ladder (RFC-0003 open question 8) — no
**real** MTN Disbursements credential exists in this project, so on every
deployment but the e2e/demo stack (whose stub is aimed at a WireMock container)
a transfer reaches `ProviderError::Config`, and on Orange the call is a
declared `NotImplemented` token, which fails the refund, gives its reservation
back and answers the merchant `501`.

The one row left, `GET /v1/balance`, is callable by both SDKs and returns the
`404` envelope to an authenticated caller, because a `200` would mean someone
invented a resource.

`GET /v1/events` was on this list until 2026-09-03 and is now served — see
"Served today" above.

**`GET /v1/refunds/{id}` was never on this list**, because until 2026-09-05
it was not in the contract at all: issue #45 asked the maintainer to decide
whether it should be, and the decision was that it is part of `/v1` **and is
served**. Reading a refund and creating one are separate questions — a refund
is asynchronous and non-terminal (`pending`), `charge.refunded` and
`charge.refund.updated` are emitted by nothing, and delivery is at-least-once
and unordered, so a merchant holding a `re_…` had no authoritative read of
any kind. It has one now; it still cannot make one.

See [../status.md](../status.md) for the tests behind each claim above and
for the state of the evidence.

**Client-side, two SDKs implement this surface** — [`sdks/rust`](../../sdks/rust)
(`vpay-sdk`) and [`sdks/nodejs`](../../sdks/nodejs) (`@vaam-apps/vpay-sdk`). They
seal each call, open each answer, make the form-encoded resource calls in the
table below and verify webhooks. The Node SDK does not reimplement the
envelope: it calls the Rust sealing path compiled to WebAssembly
(`sdks/rust/wasm`). The mechanism they implement, and the server serves, is
[../flows/signed-transport.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/signed-transport.md); the resource
contract is [../flows/merchant-auth/resource-contract.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/merchant-auth/resource-contract.md).
Since VP-5 the Rust SDK drives the served payment-intent methods above
against a real `vpay_api::router` and a real Postgres in
`backends/tests/integration/tests/payment_intents.rs`, its
`client.events().list()` against the same in
`backends/tests/integration/tests/webhooks.rs`, and
`client.refunds().retrieve()` in
`backends/tests/integration/tests/refunds.rs`; the other suites in that
directory seal through `support::sealed::SealedHttp`, a second implementation
built on cratestack's client and the vendored operation table, so no suite
trusts the SDK to be its own verifier.

~~Two of its eight resource methods still have no route to call~~
**— corrected 2026-09-05 by counting them, and re-counted 2026-09-06 on the
rebased tree.** `vpay_sdk` exposes **fourteen** resource methods, not eight:
the figure predated `checkout.sessions.{create,retrieve,list,expire}` (Step
9, 2026-09-04), `refunds.retrieve` (issue #45) and
`account_holders.retrieve` (issue #47). **Two of the fourteen have no route
to call**, and they are the same two the old sentence named:
`refunds().create()` and `balance().retrieve()` — so **twelve of the fourteen
are routed**. The count is
`payment_intents.{create,retrieve,confirm,cancel,list}` (5) +
`checkout.sessions.{create,retrieve,list,expire}` (4) +
`refunds.{create,retrieve}` (2) + `events.list` (1) +
`account_holders.retrieve` (1) + `balance.retrieve` (1);
`@vaam-apps/vpay-sdk` is at parity on all fourteen
([../sdks/parity.md](../sdks/parity.md)). The "thirteen" this paragraph read
until the rebase was measured on a tree without issue #47's resource.

**That whole paragraph is a 2026-09-06 measurement and is kept as one.**
Re-measured 2026-09-20: `vpay_sdk` exposes **35** <!-- count:pub-async-fn sdks/rust/src/resources.rs --> resource methods, across nine
resources — the `customers`, `invoices` and `invoice_items` resources and
`refunds.{update,cancel}` all landed after the count above — and
`verify-sdk-parity` enumerates the same 35 across 39 rows of
[../sdks/parity.md](../sdks/parity.md) independently. That figure is gated by
`cargo xtask verify-doc-counts` from 2026-09-20. **How many of the 35 are
routed is deliberately not re-derived here**: "twelve of the fourteen" was
measured against a fourteen-method SDK, and nobody has taken the equivalent
measurement since. The enumeration above is left intact as the record of what
was counted on 2026-09-06, not as a description of the SDK today.

**The Node SDK has now spoken to a vpay, in exactly one respect.** Its
`verifyWebhook` verifies a `Vpay-Signature` this server emitted, in a
subprocess, in `backends/tests/integration/tests/webhooks.rs`
(`the_delivered_signature_verifies_with_the_shipping_node_sdk`) — the header
comes off a real WireMock receiver's request journal, and the same test
asserts the wrong secret is refused. That test **fails** rather than skips
when `node` is missing; CI's `rust` job sets `VPAY_REQUIRE_NODE=1`. Nothing
else in the Node SDK — the handshake, the resource calls — has ever reached a
vpay.

Everything not listed under "Served today" returns a Stripe-shaped 404 naming
vpay honestly, rather than pretending the route exists.

## `/v1/browser` — the payer's browser (Step 5c)

**Five** routes since Step 9, unauthenticated by a bearer token of any kind
and **not** part of `/v1`'s route table (`vpay_api::V1_ROUTES`) or its 401
boundary — its own table is `BROWSER_ROUTES`, its own `.nest`, its own
`.fallback(not_found)`. The property the route table's test pins is not the
count but that **exactly one entry answers a non-`GET` method**: the confirm
that has been there since Step 5c. Step 9 added three reads and no second way
to move money. This is the surface `@vaam-apps/vpay-stripe-js`
(`sdks/stripe-js/`) speaks, because `@stripe/stripe-js` cannot be pointed at
vpay (verified directly — see that package's own README).

| Method | Path                                        | Auth                                              | What it does                                                                                                                                                                                                                                                                                                                                                |
| ------ | ------------------------------------------- | ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| GET    | `/v1/browser/payment_intents/{id}`          | `key` + `client_secret` (query)                   | The polling endpoint — `waitForPaymentIntent` calls it.                                                                                                                                                                                                                                                                                                     |
| POST   | `/v1/browser/payment_intents/{id}/confirm`  | `key` + `client_secret` (form)                    | Reaches the same `confirm_once` `/v1` calls, scoped to the one intent the credential names. **Since Step 9 a confirm on an intent an open Checkout Session drives needs no `return_url`** — vpay substitutes the session's own return page, and a `return_url` sent anyway is ignored. With no session the rule is unchanged: a redirect rail requires one. |
| GET    | `/v1/browser/checkout/sessions/{id}`        | `key` + the **session's** `client_secret` (query) | The `checkout.session` with `payment_intent` **expanded and carrying the intent's own `client_secret`** — what vpay's page reads before it can paint, and only while the session is `open`. Step 9.                                                                                                                                                         |
| GET    | `/v1/browser/checkout/sessions/{id}/return` | `key` + `t` (the session's `return_token`, query) | The same, with `payment_intent` expanded **without** the intent's secret. Where a redirect rail sends the payer back; it must be a query parameter, because a fragment does not survive a rail's redirect. Step 9.                                                                                                                                          |
| GET    | `/v1/browser/checkout/origins`              | `key` (query)                                     | `{"origins": [...]}` for the key's tenant, **with no secret at all** — an origin is the merchant's own public website. The checkout app calls it server-side to build `frame-ancestors`. Step 9.                                                                                                                                                            |

**The credential model is not `/v1`'s.** A **publishable key** (`pk_test_…`/
`pk_live_…`, `merchant_clients[].publishable_keys` — explicit YAML, never
derived from `merchant_id`) names a tenant and authorises nothing; the
intent's own **`client_secret`** (`pi_…_secret_…`, 160 bits from the OS
CSPRNG, minted once at `create`) is what authorises the one request it is
presented with. Neither is a bearer token and neither can be exchanged for
one. Every credential failure — unknown key, wrong secret, another
merchant's key, unknown intent — answers the byte-identical `404`; a
distinct answer for any one of them would let a caller enumerate merchants
or separate "wrong secret" from "no such intent", which is half of a
guessing attack. `client_secret` itself is rendered only by `create`,
`retrieve`, and these two routes (`PaymentIntentWithSecret`) — never by
`list` or by a webhook body, which keep the same 12-key object every other
`/v1` reader sees. CORS (`allow_origin: Any`, no credentials) is mounted on
this nest and on no other — the merchant `/v1` nest carries none, so a
stolen bearer token cannot even be _attempted_ cross-origin. Full detail,
the decisions (D1–D5), the redirect gap, and a Node/Rust SDK typing gap this
step found and did not fix: [../flows/browser-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/browser-checkout.md).

**The checkout session reads have their own uniform 404** — unknown key,
session not found, wrong tenant, wrong credential, missing credential, and
**past the session's 24-hour `expires_at` whatever its `status`** — all one
byte-identical `ApiError::NotFound { resource: "checkout session" }`. Neither
read renders the session's `url`: it carries the stronger credential in its
fragment, and echoing it to the holder of the weaker one would be an
escalation. Both carry `merchant: { name }` when the deployment configured a
`display_name` for that merchant, and **omit the member entirely** when it did
not.

**Status: served**, as of Step 5c and extended by Step 9 — see
`docs/status.md` for the machine-checked test counts. **Rate limiting is not in
this process, deliberately (D5)** — an ingress in front of it is an operational
requirement this repository does not enforce, and Step 9 added a second
unauthenticated surface (the checkout page itself) under the same unmet
requirement.

**The page these routes exist for is `frontends/apps/checkout`**, served on
`checkout.public_base_url` and not by `vpay-server`:
[../flows/hosted-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md) is its design and
[../runbooks/checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/checkout.md) is how a merchant integrates
it.

## `/dash/v1` — the dashboard API

Authenticated with **OIDC sessions** (authorization code + PKCE), never a
merchant credential of any kind. Called server-side from Next.js only.

Keeping these separate from `/v1` is deliberate, even though both surfaces
are signed or session-bound now: a merchant's signing key authenticates
a _backend service_ with standing payment authority over its own account,
while a dashboard session authenticates a _human_, scoped to one read-only
capability, for as long as they stay logged in. Conflating the two would let
a browser-held credential reach payment-authority endpoints, or a merchant
integration reach staff-only state. See
[ADR-0008](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0008-dashboard-scope.md) and
[ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md).

~~**Status: not implemented.** No `/dash/v1` route, no `/login`, no
`/authorize`, no session store — `authkestra-engine` is pinned without its
`sql-postgres` feature, so none is compiled in. The signing keys and the
JWKS endpoint that landed on 2026-09-02 serve `/v1` and are not a step
toward this surface being reachable; there is also an unresolved audience
problem in the authorization-code grant that must be settled first.~~
**Corrected 2026-09-20: built, mounted and tested.** ~~`/dash/v1/staff`
(sign-in, TOTP, PKCE token exchange — [ADR-0017](../adr/0017-staff-authentication.md))
and the `/dash/v1` read surface behind `require_dashboard_token`.~~
**Changed 2026-10-26 (VP-6a,
[ADR-0036](../adr/0036-the-console-is-a-signed-message-under-a-paired-key.md)):
there is no sign-in, TOTP, token exchange or `require_dashboard_token`.**
`/dash/v1` (the read surface and CrateStack's procedure transport under it) is
a COSE_Sign1 message under a paired P-256 console key, and `/svc/v1` is where
vaam pairs one. Mounting is conditional: the management surface is mounted
only on a deployment that registers a `dashboard:` and loads the envelope keys
(ADR-0022's `deployment.surfaces`), and a deployment that omits it gets the
honest `404`, not a `500` claiming the router is broken. Three integration
suites exercise it against a real Postgres: `console_pairing.rs`,
`dashboard_read_surface.rs` and `dashboard_procedure_transport.rs`
(`backends/tests/integration/tests/`). **Implemented and tested is not
deployed**: per `docs/status.md`, no cluster run of vpay is on record, so
this surface is not recorded as running anywhere today, and **the dashboard
application cannot sign in until VP-6b**. See
[../flows/dashboard-auth.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard-auth.md) for the mechanism and
[docs/status.md](../status.md) for the deployment picture.

## `/mcp/v1` — the merchant MCP endpoint (ADR-0033)

A fourth authenticated surface, for a merchant's **agent**: MCP revision
`2026-07-28` over Streamable HTTP, mounted only when `deployment.surfaces`
names `mcp`. It takes a bearer token from vpay's own OP whose audience is
`{public_base_url}/mcp/v1`; a merchant opts in by listing that in its
`allowed_audiences`. A `vpay:v1` token is refused here. On `/v1`, which is
signed since VP-3, every bearer token is refused, an MCP token included.

Each tool runs the `/v1` route it stands for. Which routes have a tool is
[mcp-parity.md](mcp-parity.md), and `cargo xtask verify-mcp-parity` keeps that
table complete. The process is [../flows/mcp.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/mcp.md).

## `/provider/{code}/callback` — rail callbacks

Public and unauthenticated by necessity. A callback **never changes state** — it
only enqueues a status query. See [../flows/reconciler.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/reconciler.md).

~~**Status: not implemented.**~~ **Status: implemented 2026-09-04 (Step 8, lane
C), and never called by a rail.** `POST` only: it resolves the adapter by
`code`, `parse_callback`s the body, finds the charge by its rail reference and
pulls that charge's poll job forward. ~~That is one `UPDATE jobs SET run_at =
now()` and no other write.~~ **Corrected 2026-09-04: two statements, in one
transaction** — `enqueue_in_tx` (`ON CONFLICT DO NOTHING`, a no-op in the
ordinary case, but it inserts a fresh poll job when the charge's job was deleted
or already finished) and `pull_forward_in_tx`, an `UPDATE jobs SET run_at =
now()`. **It writes no charge or intent state.** Unknown rail code → `404` (byte-identical to the router's
fallback); unparseable body → `400`; unknown reference → `202` (a different
answer would be an oracle for which references exist); accepted → `202`. _(The
unknown-reference reason also read "a rail must not be told to retry forever"
until 2026-10-21. MTN documents that it sends a callback once and never
retries it — <https://momodeveloper.mtn.com/api-documentation/callback>, read
2026-10-20 — and no Orange source says either way, so the oracle is the
reason.)_ Body bounded at 16 KiB. **A `GET` on this path is axum's bare `405`, not
the Stripe error envelope** — the same precedent `GET /v1/oauth/token` already
sets. Neither rail signs a callback, so it is a hint on both, and every body the
route has parsed was transcribed from `docs/flows/adapter-*.md` by this
repository's own tests.

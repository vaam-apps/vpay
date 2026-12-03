# The provider port

The core decides what a payment _means_. An adapter decides how to say it on the
wire.

> If `if provider == "mtn_momo"` appears anywhere outside `adapters/`, the port
> is wrong. Fix the port, not the caller.

## The interface

`backends/crates/vpay-provider/src/lib.rs`

| Method                           | Contract                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `async prepare`                  | Optional; called only on a rail declaring `submit_steps: PrepareThenSubmit`, before `submit`, with `PriorSubmits` — whether any `submit` row exists for the charge. Creates the payment on the rail **without prompting anyone** and returns the `RefExtra` the rail will be addressed by, which the core commits on the charge before it writes the `submit` row ([ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md)). The trait's **default** is `ProviderError::Unsupported`, the honest answer on a `One` rail; `prepare_is_unsupported_exactly_on_a_one_step_rail` holds the two together. `notchpay` overrides it (initialize). Since 2026-10-23                                                                                                                                                                          |
| `async submit`                   | Idempotent on `reference_id`. A duplicate submission MUST report `Submitted`, never an error. Redirect rails also return `redirect_url` and `ref_extra` — **in the same value**, so a caller physically cannot hold a URL without the key material it will need to query the charge                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `async query_status`             | The authoritative read. Takes the whole charge, because some rails need the amount and their own token. Must work indefinitely                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `parse_callback`                 | Identifiers **only** — never a status. **Stays synchronous on purpose:** it parses bytes that already arrived and must not be able to make a network call, so an adapter cannot smuggle a status out of an unauthenticated request                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `async verify_callback`          | Optional; `NotChecked` by default. Whether a callback the route has parsed, and matched to a charge, is the rail's: handed the headers and the **raw** body (`CallbackRequest`), the charge and the rail's config, after `parse_callback` and before the poll is pulled forward ([RFC-0014](../rfc/0014-verifying-rail-callbacks.md), 2026-10-23). Answers a `CallbackVerdict`, never an error: `Verified`, `VerifiedPrevious` (the previous signing secret matched), `Invalid(reason)`, `NotChecked`, `NoSecret` or `Unavailable(reason)`, the reasons fixed sentences that quote nothing. A rail that declares a check and keeps the default `NotChecked` is answered `Unavailable` by the route (fails closed). It decides **only** whether the poll is pulled forward; even `Verified` moves no money. `async` for a check that must fetch something (PayPal's certificate); Notch Pay's is an HMAC over the signing secret in `credentials` |
| `parse_destination`              | Optional; the adapter's own `destination[<rail_code>][…]` sub-map → `RefundTarget`. Symmetric with `parse_callback`, and synchronous for the same reason — it reads a merchant's parameters and must not be able to call a rail. The core strips the rail code (its own envelope) and interprets nothing inside. The trait's **default** is `ProviderError::Unsupported`, which is the honest permanent answer for a rail declaring `RefundDestination::Origin`: it has no destination to parse. A `Required` rail overrides it, and `a_required_rail_parses_its_own_destination` in the conformance suite fails if one does not. A missing key, a non-string value or a blank one is `Malformed`, and the message names the parameter and never the number in it (RFC-0003 open question 4, decided 2026-09-15)                                                                                                                                 |
| `async refund`                   | Optional; gated by `supports_refunds`. Answers `Refunded`, **not** `Submitted`: a refund has no payer's browser, so `redirect_url` was a question no adapter could ever answer, and `Refunded` carries instead the one thing a refund has that a charge does not — `fee: Option<Money>`, what the rail charged us to move the money. The trait's **default** is `ProviderError::Unsupported` — a permanent capability answer. An adapter whose rail _does_ refund but whose refund is unbuilt overrides it with its own `NotImplemented` token so `verify-status` can see it                                                                                                                                                                                                                                                                                                                                                                     |
| `async account_holder_name`      | Optional; gated by `supports_account_holder_lookup`. The registered holder's name for an MSISDN — a stateless read that touches no charge and writes nothing (policy: [account-holder-lookup.md](account-holder-lookup.md)). `Ok(None)` means **the rail has no record** and nothing else; every "could not ask" is an `Err`. The trait's **default** is `ProviderError::Unsupported`, on `refund`'s terms. Since 2026-09-06                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `async ensure_callback_endpoint` | Optional; called only on a rail declaring `callback_url_mode: Registered`, by the worker's `ensure_callbacks` pass and `vpay-server callbacks ensure`, under the registration lock ([RFC-0013](../rfc/0013-vpay-registers-its-own-callbacks.md)). Lists the account's endpoints whole, answers `EndpointReport { state, retirable }`, and creates vpay's endpoint at most once when `write` is true. **It never modifies or deletes an endpoint it did not create.** The trait's **default** is `ProviderError::Unsupported`, the honest answer on a `PerRequest` rail; `the_endpoint_check_is_unsupported_exactly_on_a_per_request_rail` holds the two together. `notchpay` overrides it (2026-10-22)                                                                                                                                                                                                                                           |
| `default_callback_registration`  | Optional; `CallbackRegistrationDefault::Ensure` by default. What the registration pass does on this rail when the deployment's `providers[].callbacks.register` is unset: `Ensure` or `Off`. Read only for a rail declaring `callback_url_mode: Registered`, by the binary's plan. An explicit setting always wins. `Measured` forwards it (`the_default_callback_registration_is_forwarded_not_defaulted`). `notchpay` overrides it with `Off`, the maintainer's decision after its sandbox stored an API-created endpoint with no URL ([RFC-0013](../rfc/0013-vpay-registers-its-own-callbacks.md) § "As built"). Since 2026-10-23                                                                                                                                                                                                                                                                                                             |
| `payer_fields`                   | Optional; what a payer must fill in before this rail can be confirmed against, as a `&'static [PayerField]`. The one declaration drives both the payer-facing rail spec (`vpay_api::model::RailSpec`, served by the browser checkout session) and the confirm-time validation of `payment_method_data[<code>][…]` (`vpay_api::v1::payer_fields::resolve_payer_fields`), so the two cannot drift: a key no field names is refused, not dropped. Synchronous and never read from `ProviderConfig` — a payer field is a fact about the rail's product, not a deployment. The trait's **default** is the empty slice, which is also the right answer for a redirect rail (`orange_money` collects nothing); `mtn_momo` declares its MSISDN. Since 2026-09-16 (#186)                                                                                                                                                                                  |
| `code`                           | The stable rail code, equal to its `payment_method_types` value                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `capabilities`                   | Static declaration the core reads instead of special-casing                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `accepted_exposure`              | Optional; `None` by default. What the key a rail's status read accepts lets someone other than vpay do, on a rail admitted on [ADR-0031](../adr/0031-a-status-read-authenticated-by-a-server-side-key.md)'s second limb (a key the provider calls public). Boot logs it at `WARN` for every configured rail that declares one (`vpay_api::boot::warn_about_accepted_exposures`). Names the credential by its key, never its value. Only `notchpay` declares one. Since 2026-10-20                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

_The table has ten methods since 2026-10-20, when `accepted_exposure` landed
with its first consumer (ADR-0031), eleven since 2026-10-22, when
`ensure_callback_endpoint` landed with its first, `notchpay` (RFC-0013), and
twelve since 2026-10-23, when `prepare` landed with its first, `notchpay`
(ADR-0032), thirteen later the same day, when
`default_callback_registration` landed with its first, `notchpay`
(RFC-0013's amendment), and fourteen when `verify_callback` landed after it
with its first, `notchpay` (RFC-0014). On a two-step rail `submit` is the prompt alone, sent
by the key material `prepare` returned and the charge now holds._

_Corrected 2026-09-23: this table listed six of the trait's nine methods.
`account_holder_name` (2026-09-06), `payer_fields` (2026-09-16) and `code`
were missing, and the sentence below said "three network methods" where
`account_holder_name` makes four._

The six network methods are `async` (five until `prepare`, 2026-10-23), and so
is `verify_callback`, which reaches no rail today, via `#[async_trait]` rather than a
native `async fn`: a trait with a native `async fn` is not dyn-safe, and this
port is only ever held as `Box<dyn ProviderAdapter>` — which is what keeps
`if provider == "mtn_momo"` structurally impossible outside an adapter crate
(the HTTP layer holds trait objects whose concrete types it cannot name).
The cost is one boxed future per rail call, against a network round trip.
Implementors write `#[async_trait]` too.

`ProviderConfig` carries `base_url`, `callback_url`, `currency`, `settings`,
`credentials` and the two deadlines (`connect_timeout`, `request_timeout`).
The deadlines are on the _config_, not on the client, because one
`reqwest::Client` is shared by every rail — a client-level timeout could only
ever be one rail's. `vpay_config::ProviderHost::to_provider_config` is the
only place a `ProviderConfig` is built from YAML.

`ChargeRef` carries `reference_id`, `amount`, `payer_ref`, `ref_extra` and —
since Step 9 — `return_url`: where a redirect rail must send the payer when
its own page is done with them. It is **the core's** answer, never an
adapter's (`docs/reference/rails.md`), and an adapter on a push rail must
ignore it.

**`ChargeRef::method_type` since 2026-10-23**: the payment-method type the
payer chose (`vpay_core::routing::MethodType`), or `None` on a charge confirmed
by the code of a rail serving several types, and on every charge written before
migration `0053`. An adapter serving one type may ignore it. `notchpay` reads
it: `cm.mtn` for `mtn_wallet`, `cm.orange` for `orange_wallet`, and its
configured `channel` (`cm.mobile`) when it is `None`
([adapter-notchpay.md](adapter-notchpay.md), RFC-0012 step 8).

## Capabilities

`flow`, `supports_refunds`, `supports_partial_refunds`, `delivers_callbacks`,
`requires_ip_allowlist`, `supports_account_holder_lookup`,
`refund_destination`, `callback_url_mode`, `submit_steps`, `method_types`,
`callback_check`.

| Capability                       | `mtn_momo`   | `orange_money`  | `notchpay`          | What the core does with it                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| -------------------------------- | ------------ | --------------- | ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `flow`                           | `Push`       | `Redirect`      | `Push`              | decides whether a confirm needs a `payer_ref` or a `return_url`, and whether `submit` may answer a `redirect_url`                                                                                                                                                                                                                                                                                                                                                      |
| `supports_refunds`               | `true`       | `true`          | `true`              | refuses a refund on a rail with no refund API, with no rail-specific branch. **No rail in this workspace declares it `false` since 2026-09-15** — see the paragraph below                                                                                                                                                                                                                                                                                              |
| `supports_partial_refunds`       | `true`       | `false`         | `true`              | implies `supports_refunds`; a CHECK constraint in migration `0002` says so too. Orange's `false` is now a _decision_ rather than an implication — see below                                                                                                                                                                                                                                                                                                            |
| `delivers_callbacks`             | `true`       | `true`          | `true`              | whether to expect a notification at all. Callbacks are hints either way                                                                                                                                                                                                                                                                                                                                                                                                |
| `requires_ip_allowlist`          | `true`       | `false`         | `false`             | an operational fact for a deployment, not a code path                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `supports_account_holder_lookup` | `true`       | `false`         | `false`             | refuses `GET /v1/account_holders` on a rail with no such API, with a `400` naming the parameter ([account-holder-lookup.md](account-holder-lookup.md), issue #47)                                                                                                                                                                                                                                                                                                      |
| `refund_destination`             | `Required`   | `Required`      | `Origin`            | whether a refund needs an explicit payee. **Read by the core since 2026-09-16**, when wave 3 of [RFC-0003](../rfc/0003-refunds-destinations-and-the-first-ledger-postings.md) mounted `POST /v1/refunds`: `vpay_api::v1::refunds::resolve_target` branches on this and on no rail code (ADR-0002). _(This cell read "Declared only; no core code reads it yet … and is not built" until then.)_                                                                        |
| `callback_url_mode`              | `PerRequest` | `PerRequest`    | `Registered`        | whether the rail is told its callback URL on every submit (`X-Callback-Url`, `notif_url`) or holds it registered with the account, which the worker's `ensure_callbacks` pass then keeps there. `Registered` requires `delivers_callbacks` (`Capabilities::callbacks_are_coherent`, refused at boot), and a `providers[].callbacks` block on a `PerRequest` rail refuses to boot. Not persisted. **New 2026-10-22** (RFC-0013)                                         |
| `submit_steps`                   | `One`        | `One`           | `PrepareThenSubmit` | whether a charge is one call that prompts, or `prepare` then `submit` with the rail-issued key material committed between them, by the confirm path and the resubmit alike ([crash-safety.md](crash-safety.md) § "Two-step push rails"). No coherence rule and not persisted. **New 2026-10-23** ([ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md)) |
| `method_types`                   | `mtn_wallet` | `orange_wallet` | both                | which payment-method types the rail serves: the router's eligibility filter reads this and nothing else, so a rail is a candidate for a type it declares and never for one it does not. At least one on an enabled rail (`Capabilities::method_types_are_coherent`, refused at boot); the conformance suite pins every rail's set. Not persisted. **New 2026-10-23** ([RFC-0008](../rfc/0008-payment-method-routing.md)'s revision, ADR-0029 D6)                       |
| `callback_check`                 | `None`       | `None`          | `Signature`         | what vpay's adapter checks on a callback, not what the rail sends (RFC-0014): boot reads it to decide whether a missing `callback_signing_secret` refuses a livemode deployment, and that a signing setting on a rail that checks none is refused. Coherent only with `delivers_callbacks` (`callback_check_is_coherent`). Not persisted                                                                                                                               |

**`orange_money` declared `supports_refunds: false` until 2026-09-15**, and
that flag — not a rail-specific branch — was what made the core refuse a refund
on that rail. It was this page's example of the capability system earning its
keep on day one, and it is now the example of what such a flag is a claim
_about_. The maintainer decided (RFC-0003 § 5) that an Orange refund **is** an
outbound transfer back to a payee. Orange makes transfers, so the rail can
refund, and answering `Unsupported` would have been a lie about Orange rather
than an admission about vpay. The flag is `true`; `orange_money::refund` is a
declared `NotImplemented` token; and **no rail in this workspace declares
`supports_refunds: false` any more**, which costs the conformance case
`a_rail_without_the_refund_capability_answers_unsupported` the arm it used to
run on. That arm is kept and the property it proved moved to
`a_rail_with_no_refund_api_takes_the_default_and_answers_unsupported` in
`vpay-provider`; the case's own doc comment is the full account.

**`orange_money`'s `supports_partial_refunds` stays `false`, and it is a
decision.** `partial_refunds_imply_refunds` (migration `0002`) and
`Capabilities::is_coherent` both permit `true` now, and permitted is not
decided. The `true` above rests on one known thing — that an Orange refund is
a transfer — and nothing else about Orange transfers is known here: no
endpoint, no body, no amount semantics, no minimum, no limit. "Any amount up
to the charge" is a property of a transfer product this repository has never
seen. The merchant-visible direction settles it: `false` refuses a part-refund
and says so, while a `true` that later turns out to be wrong has to be
_withdrawn_ from merchants who integrated against it. `false` → `true` is
additive; the reverse is a breaking change made on a guess. Flipping it
belongs to whoever writes the transfer call against a real specification.

**`mtn_momo`'s `supports_partial_refunds: true` has never been examined, and
this sentence is the whole of the record.** It has been `true` since the
capability existed, from a time when `mtn_momo::refund` was a
`NotImplemented` token and the flag could not be acted on. It is now acted on:
`vpay_api::v1::refunds` refuses a part-refund on a rail that declares `false`,
so this flag decides what a merchant may ask MTN for. It is defensible —
Disbursements is a documented transfer product and a transfer takes an amount
— but it rests on the same kind of reading of a product this repository has
never called that Orange's `false` was written to avoid, and **nobody has
checked whether MTN's Disbursements product accepts an amount below the
original collection, or what it does with one.** Orange's flag got a paragraph
of justification on review; MTN's got none, and the asymmetry is the finding
rather than the answer. **Left `true` deliberately and not silently:** changing
it is the breaking direction (`true` → `false` withdraws a capability a
merchant may have integrated against), so it is a maintainer's call and not a
seam-owner's. Recorded 2026-09-16, undecided.

**The last two rows are the newest and the only ones that are not
persisted.** The five above them are columns on `providers` (migration
`0002`), seeded at boot from the adapter's own declaration;
`supports_account_holder_lookup` and `refund_destination` have no column and
no `ProviderSeed` field, because nothing reads a capability _out of_ that
table — `vpay_api` resolves an adapter in-process and asks it — so a column
would be a second copy of an answer the linked code already owns. The flow
doc records the decision.

`refund_destination` is also the only capability with **no coherence rule**,
and that is deliberate rather than an omission. `orange_money` declared
`Required` while `supports_refunds` was still `false` — the rail's refunds are
outbound transfers, and it was vpay that had not built them (RFC-0003 § 5) — so
the obvious rule "a rail that cannot refund declares `Origin`" would have
forced a live declaration to lie. The flip of 2026-09-15 removed that
particular pair from the workspace but not the reason: the next rail to be
added can reach the same state, and a rule written to be true only of today's
two rails is not a rule. And there is nothing to mirror a Rust-only rule with:
`Capabilities::is_coherent` is one half of a pair whose other half is a CHECK
on `providers`, which this field has no column in.
`a_refund_destination_is_inert_to_coherence` in `vpay-provider` pins the
decision and says what would have to change first.

**A rail that _has_ the API but has not written the call declares `true`
anyway**, and overrides the port method with its own
`ProviderError::NotImplemented` token, exactly as `orange_money::refund` has
done since 2026-09-15. `Unsupported` is a claim about the _rail_; a token is an
admission about _us_, and `verify-status` only sees the second one.
`mtn_momo::refund` was in that state too until the same day, when its
Disbursements `transfer` call was written and its token retired — so
`docs/status.md`'s list has one entry, and a rail leaving that list says
nothing about whether its written call has ever been made. MTN's has not.

## Preconditions, per flow shape

**A push rail must satisfy both:** you can supply your own idempotent reference
on submit; and you can query final status by it, indefinitely. Both are
load-bearing because the payer's phone starts buzzing before you learn whether
your request succeeded.

**A redirect rail must satisfy:** the submit response is persistable before the
payer can act (guaranteed by construction); and status is queryable by material
you hold after that persist.

**A push rail that issues the reference it is addressed by** — Notch Pay's
`trx.…` — satisfies the first push precondition only in two steps: the call
that issues the reference must prompt nobody, so the reference can be
committed before the call that does. It declares `submit_steps:
PrepareThenSubmit`. A rail that issues its reference only in the answer to the
call that prompts fails both push preconditions, and no port change admits
it. _(Added 2026-10-23,
[ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md).)_

Ask these **during commercial negotiation**, not after signing.

## Adding a rail

1. Answer the preconditions above. If either fails for a push rail, **stop and
   renegotiate** before writing code.
2. `INSERT INTO providers` with capability flags. _No schema migration._
   **Corrected 2026-09-06:** in a running deployment nobody writes this table
   by hand — `providers` is reconciled from `config.yaml` at boot step 4 by
   `vpay_db::ConfigReconcile::reconcile`, which is the only writer, so the
   real step 2 is a `providers[]` entry in the deployment's YAML plus the
   adapter of step 4. The sentence still holds where it matters (adding a
   rail needs no migration), and a hand-written `INSERT` at a psql prompt is
   still possible — but since migration 0033 it must name **all eight**
   columns: the five capability booleans have no column default, so an
   omitted one is a `23502` rather than an invented capability.
3. ~~`INSERT INTO provider_hosts` for sandbox, production and stub hosts.~~
   **Corrected 2026-09-06: there is no `provider_hosts` table and there never
   has been** — no migration under `backends/migrations` creates one, and the
   only other mention in the tree is a `vpay-testkit` doc comment that
   inherited the error from here. A rail's hosts are _configuration_:
   `providers[].host.{url,label}` in the deployment's YAML
   (`vpay_config::ProviderHost`), one entry per deployment, which is what
   makes a sandbox, a production and a WireMock stub three profiles rather
   than three rows. See [configuration.md](configuration.md).
4. New `backends/crates/vpay-adapter-<rail>/` implementing the trait.
5. A mapping table into the [failure taxonomy](failures.md).
6. WireMock mappings under `backends/tests/conformance/wiremock/<rail>/mappings/`,
   reusing the shared conformance suite unchanged. (Since 2026-09-03 this step
   has a referent: the suite starts a real `wiremock/wiremock` container per
   rail and drives it over HTTP.)
7. Add the code to the documented `payment_method_types` values.
8. A flow doc recording its quirks.

**Nothing in the core changes.** If step 9 is "and also patch the reconciler",
the port leaked.

## The conformance suite

One suite, parameterised over every adapter
(`backends/tests/conformance/tests/adapter_conformance.rs`). **Adding a rail
means making this pass — not writing a new suite.** That is the real test of
whether this is a port or just a folder.

## Status

**Updated 2026-10-23: `verify_callback` and `callback_check`**
([RFC-0014](../rfc/0014-verifying-rail-callbacks.md)). The route's new step
asks the adapter whether a callback is the rail's, through
`vpay_provider::callback`: `CallbackRequest`, `CallbackVerdict`, the
port-fixed credential names `callback_signing_secret` and
`callback_signing_secret_previous`, and the one constant-time HMAC
comparison. `Measured` forwards it and counts nothing; the route counts the
verdict on `vpay_provider_callbacks_total`. `notchpay` is the only adapter
that checks (`Signature`). Proven by the conformance suite's
`a_forged_callback_is_refused_by_a_rail_that_checks`, branched on the
capability, and against WireMock and a real Postgres
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-webhook-signatures.md));
on 2026-10-24 `notchpay`'s check also answered `Verified` for four real
Notch Pay webhooks, recorded by a capture endpoint and checked offline, never
through a running vpay's route ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). _(This said
"stub-proven; never verified against a real Notch Pay delivery" until
2026-10-24.)_
The same day's security review added `CallbackVerdict::VerifiedPrevious` and
`vpay_provider::SigningKey` (which configured secret a value is), and made a
declared check that is not performed fail closed at the route.

**Updated 2026-10-23: a rail declares its own callback-registration
default.** `ProviderAdapter::default_callback_registration` answers
`CallbackRegistrationDefault::{Ensure, Off}`, `Ensure` unless overridden,
and `Measured` forwards it. `notchpay` declares `Off`, so with
`providers[].callbacks.register` unset vpay asks a Notch Pay account nothing;
before, every `Registered` rail was `ensure`. It is a method, not a
`Capabilities` field, on `accepted_exposure`'s precedent: nothing persists
it, the core never branches on it, and only the binary's plan reads it. The
answer is what the binary would otherwise have to decide by matching on
`"notchpay"`, which ADR-0002 forbids outside an adapter crate. Proven by
`the_default_callback_registration_is_forwarded_not_defaulted`,
`the_callback_registration_default_is_off` (the adapter),
`the_plan_reads_each_rails_setting_else_its_adapters_default` (the binary)
and `an_unset_register_leaves_a_notch_pay_account_alone` against WireMock
and a real Postgres
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-defaults-and-wrong-network.md)).

**Updated 2026-10-23: `prepare` and `submit_steps`**
([ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md)).
A rail declaring `PrepareThenSubmit` is called twice per charge, with the
answer of the first committed on the charge (`Charges::record_prepared`)
and a `prepare` row in `provider_requests` (migration `0052`) before the
`submit` row. `Measured` forwards and counts `prepare` under the operation
`prepare`. The port's error table gains a `prepare` column: `Rejected` there
also covers a rail holding a payment no submit ever prompted for
(`PriorSubmits::None`), and `NeedsReconciliation` a duplicate a submit may
have prompted (`PriorSubmits::Some`). Proven by the conformance suite
(`prepare_is_unsupported_exactly_on_a_one_step_rail`, and every submit case
driven through `prepare` on `notchpay`) and against WireMock and a real
Postgres; never against Notch Pay
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-two-step-submit.md)).

**Updated 2026-10-23: the port learns which payment-method types a rail
serves.** `Capabilities::method_types` (`mtn_momo` serves `mtn_wallet`,
`orange_money` `orange_wallet`, `notchpay` both) and `ChargeRef::method_type`
(the payer's choice, carried to the adapter). The router in
`vpay_core::routing` reads the first as its eligibility filter and names no
rail; boot refuses an enabled rail declaring none
(`ConfigError::RailServesNoMethodType`); the conformance suite's
`every_adapter_declares_the_method_types_it_serves` pins each rail's set; and
`notchpay` is the first adapter to read the second. This change adds no
`ProviderAdapter` method. See [RFC-0008](../rfc/0008-payment-method-routing.md)'s
2026-10-23 revision and
[verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-method-type-routing.md).

**Updated 2026-10-23: a seventh `ProviderError` variant,
`NeedsReconciliation { context }`** (vaam-apps/vpay#313, ADR-0011's
amendment). It means: the adapter understood where the charge stands, and
asking the rail again cannot change it, so only a person can settle it. It is
`Category::Rail`, so the API answers it as a `Malformed` (`502`); its code is
`charge_needs_reconciliation` and its severity `Error`. The port's error table
(`vpay_provider::ProviderAdapter`'s doc) gives it to `submit` and
`query_status` only. `notchpay` raises it for three cases, which were
`Malformed` or `Config` until then:

- a `complete` for a sum that is not the charge's;
- an initialize `409` on a charge that lost its `trx.…`;
- a charge with no `trx.…`.

`orange_money` raises it for a charge with no `pay_token`. The worker
escalates the charge to `unresolved` on the first one ([reconciler.md](reconciler.md)).
`Malformed` keeps its other meaning, an answer the adapter could not read,
and stays on the poll ladder.
[verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-needs-reconciliation.md).

**Updated 2026-10-22: the port learns where a rail's callback URL lives
(RFC-0013).** `Capabilities::callback_url_mode` (`PerRequest` on `mtn_momo`
and `orange_money`, `Registered` on `notchpay`), the coherence rule
`callbacks_are_coherent`, and `ensure_callback_endpoint`, defaulting to
`Unsupported` and forwarded and counted by `Measured` under the operation
`ensure_callback_endpoint`. Notch Pay's override lists every page of its
webhook endpoints and creates vpay's when it is missing; the worker's
`ensure_callbacks` job calls it. Proven against a WireMock Notch Pay and a
real Postgres; never against a real account.
[verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-22-rfc-0013-callback-registration.md).

**Updated 2026-10-20: `http::path_segment` refuses a dot segment.** The port's
one helper for putting a caller's value into a rail's URL path now returns
`Result<String, ProviderError>`, and refuses an empty or all-dots input as
`Malformed` before anything is sent, with a fixed message that never quotes
the input. `.`, `..` and the empty segment move a request to another endpoint
under our own credentials, and escaping could not stop them, because URL
parsing reads `%2E%2E` as `..`. `...` is refused as well, by decision. No
unchecked variant was kept, so a caller that ignores the refusal does not
compile. It has two shipping callers. `mtn_momo`'s account-holder lookup
refuses before its token fetch. `vpay-notchpay`'s client, through which the
`notchpay` rail reads and processes payments, lost its private copy of the
guard and calls this one. No route reaches the refusal today: `/v1` admits
digits only for MTN's number, and the `notchpay` rail addresses a payment by
vpay's own UUID reference. Not changed: the merchant SDKs' own escaping, which passes dot
segments too
([../reference/rails.md § "A path segment the caller chose"](../reference/rails.md#a-path-segment-the-caller-chose)).
Evidence:
[verification/2026-10-20-path-segment-dot-segments.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-20-path-segment-dot-segments.md).

**Updated 2026-10-20 (RFC-0012, ADR-0031): a third rail, the first shipping
`Origin` rail, and one new port method.**

- **`notchpay`** joins `mtn_momo` and `orange_money` in `vpay-server`'s
  `adapters()`. It is a `Push` rail like MTN and declares `Origin`, so it is
  the first shipping rail on which the core refuses a refund `destination`
  rather than demanding one. Its `refund` is a declared token
  (`notchpay::refund`), so the `Origin` arm still moves no money.
  [adapter-notchpay.md](adapter-notchpay.md) is the rail's page.
- **`accepted_exposure`** is the trait's tenth method, `None` by default,
  forwarded by `Measured`
  (`the_accepted_exposure_is_forwarded_not_defaulted`). It exists because
  ADR-0031 admits a provider whose status read takes a key the provider calls
  public only if the process says so at boot. Nothing branches on it except
  the boot warning.
- **The conformance suite's `notchpay` row proves nothing against Notch Pay.**
  It runs against a stub transcribed from Notch Pay's specification. The
  adapter has met Notch Pay's real sandbox, on 2026-10-21, in
  [RFC-0012 step 5](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-step5.md).
  _(This bullet said "Nothing about Notch Pay is proven against Notch Pay"
  until then.)_

**Updated 2026-10-17 (RFC-0010 § 7, delivery step 1): the `Origin` arm has an
integration guard, and a refund's `ChargeRef` names the payment it unwinds.**
No rail changed, no shipping rail declares `Origin`, and no rail has refunded
anything.

- **`refund_at_rail` fills `ref_extra`.** Until today it was empty on every
  refund, "because a refund carries no key material from a submit" — true of
  a transfer to a payee, false of a refund to the instrument that paid, which
  a card or wallet rail makes by naming the original payment to the rail. The
  core now puts the charge's `provider_txn_id` under
  `vpay_api::v1::refunds::REFUND_PROVIDER_TXN_ID_KEY` (the string
  `provider_txn_id`), or nothing when the charge recorded none — the column
  is nullable, and a `Required` rail never needs it. `Required` rails ignore
  the key; both shipping adapters do. An `Origin` adapter that finds it
  missing answers `ProviderError::Config`, the port's settled answer for a
  broken invariant, and the port's `refund` docs now carry that rule. Two
  pure unit cases pin the two shapes:
  `a_refund_names_the_payment_it_unwinds` and
  `a_refund_of_an_unnamed_payment_carries_no_key`.
- **`an_origin_rail_refuses_a_destination` is no longer the whole guard.**
  Two cases in `backends/tests/integration/tests/refunds.rs` drive the real
  handler through `POST /v1/refunds`, against a migrated Postgres, on an
  `Origin` rail that exists only in that test binary — ADR-0006 permits a
  double there, and `cargo xtask verify-no-mocks` is what proves it reaches
  no shipping process. `an_origin_rail_refuses_a_destination_through_the_route`
  asserts the `400` naming `destination` with no payee echoed, no `refunds`
  row, nothing reserved and the rail never called;
  `a_refund_without_a_destination_succeeds_on_an_origin_rail_and_names_the_payment`
  asserts a `201` `pending`, the amount reserved, and exactly one rail call
  carrying `destination: None`, the **refund's** own reference and the
  charge's `provider_txn_id` as the only `ref_extra` entry. The harness
  gained `serve_with_adapters` and `reconcile_from_config_with` for it; every
  other suite still boots through the unchanged `serve`. The unit case stays
  as the cheapest thing that fails when the arm is merged.
- **The conformance premise guard became a rule.**
  `no_shipping_rail_returns_a_refund_to_the_paying_instrument`, which asserted
  that every shipping rail declares `Required` and listed three debts as the
  price of relaxing it, is
  `every_shipping_rails_refund_destination_agrees_with_its_parser`: a
  `Required` rail must override `parse_destination`, an `Origin` rail must
  not. The two cases above and RFC-0003 § 1's dated amendment are what paid
  for it.
- **Not run where this was written, stated plainly.** The two integration
  cases need Docker (testcontainers Postgres) and the sandbox that wrote them
  had none. They compiled under `cargo build --tests` and
  `cargo clippy --all-targets -D warnings`; CI's `rust` job is the run that
  proves them, and the verification page lists which commands ran and which
  did not.
- Evidence:
  [verification/2026-10-17-origin-refund-core.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-17-origin-refund-core.md).

**Updated 2026-09-16 (RFC-0003 § 2, wave 3): the port's `refund` has a
shipping caller for the first time, and no rail has executed one.** This
section had no entry for the day the routes landed; the three below it each
end with a "not built by this change" list that wave 3 is what moved.

- **`ProviderAdapter::refund` is called from `vpay_api::v1::refunds::create`.**
  Until 2026-09-16 the only callers were tests and the conformance suite. What
  a call answers has not changed: on `mtn_momo` it is a real Disbursements
  `transfer`, WireMock-proven and **rail-unproven** — MTN's Disbursements
  product has never been called from this repository and no REAL credential
  for it exists in this project — and on `orange_money` it is the
  `NotImplemented("orange_money::refund")` token, which the handler turns into
  a `failed` refund with its reservation released and a `501`. **Neither rail
  answers `Unsupported`, and no rail has ever refunded anything.**
- **`refund_destination` is read by core code**, which is what the
  Capabilities table said was missing: `resolve_target` branches on the
  capability and on no rail code (ADR-0002), and
  `an_origin_rail_refuses_a_destination` is the only case in `vpay-api` that
  fails when the branch is deleted — this workspace carries no `Origin` rail
  for an integration suite to drive, so that one unit case is the whole guard.
  _(Until 2026-10-17: the entry above.)_
- **`parse_destination` has a caller, and the wave-1b obligation on it was
  discharged.** The rail code is stripped before the adapter sees the map, and
  a refusal is translated to `ApiError::invalid_param("destination", …)`
  rather than forwarded — a `ProviderError::Malformed` would otherwise have
  classified to `Category::Rail` and told a merchant their own typo was a rail
  outage.
- **Not moved by wave 3, and it is the whole of what is left:** nothing settles
  a `pending` refund. The port has **no refund status read** — there is no
  `query_refund_status` on this trait — so there is no refund poll ladder to
  build one out of (RFC-0003 open question 8, open). Every refund these routes
  create stays `pending`, and `invoices.amount_refunded` therefore never moves
  in any deployment.
- Evidence:
  [verification/2026-09-16-w3-refund-routes.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-16-w3-refund-routes.md),
  [verification/2026-09-16-w3-merge.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-16-w3-merge.md)
  and [verification/2026-09-16-w3-seam.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-16-w3-seam.md).

**Updated 2026-09-15 (RFC-0003 § 5, wave 2): `orange_money` declares
`supports_refunds: true`, and no rail in this workspace declares it `false`.**

- Nothing about Orange's behaviour changed and **no refund got closer to
  working**. What changed is what the refusal _means_: the maintainer decided
  an Orange refund **is** an outbound transfer back to a payee, so the rail can
  refund and it is vpay that has not built the call. The adapter overrides the
  port with `ProviderError::NotImplemented("orange_money::refund")`;
  `verify-status` counted two tokens for the rest of that day. _(It prints
  **1** again, and has since later on 2026-09-15: a different branch retired
  `NotImplemented("mtn_momo::refund")` by writing the Disbursements
  `transfer`. This bullet said "now, not one" until 2026-09-16.)_
- **No Orange transfer wire call was written, deliberately.** No Orange
  transfer API is documented in this repository, not even reconstructed, so an
  endpoint and a body would be invented in the money path. Item 5 of
  [adapter-orange-money.md](adapter-orange-money.md)'s "To confirm with Orange
  Cameroun" list is what unblocks it.
- `supports_partial_refunds` stays `false` **as a decision**, not as a leftover
  — the Capabilities section above argues it.
- **The cost, stated because it is the only thing this change took away.**
  `a_rail_without_the_refund_capability_answers_unsupported` ran its
  `Unsupported` arm on Orange, the workspace's one rail declaring the
  capability off. There is no such rail now. The arm was **kept** — a rail
  added or flipped tomorrow is checked rather than silently skipped, the same
  pattern as that suite's `Origin` arm — and the property moved to
  `a_rail_with_no_refund_api_takes_the_default_and_answers_unsupported` in
  `vpay-provider`, on a stub that overrides nothing. What did not move is the
  configured-rail half: that case reached a real adapter through a real
  container and no adapter is left to reach. A fixture rail inside the
  conformance suite was rejected, and the reason is `adapters()` rather than
  ADR-0006 — _(corrected on review, 2026-09-15: ADR-0006 forbids a double
  reachable from `vpay-server` or `vpay-worker-bin`, and a dev-only fixture in
  a `tests/` package is reachable from neither; `verify-no-mocks` walks
  non-dev edges from the binaries and would not object either)_. The real
  reason is that `adapters()` is the shipping registry **every** case in that
  file iterates, so a fixture rail would also have to satisfy the wire-level
  cases, `adapter_codes_are_unique` and the destination cases — a rail invented
  to keep one arm running would have to be built out until it was a rail, and
  it is still one nobody ships.
- The tripwire `a_refund_on_this_rail_would_need_a_payee` fired as designed and
  its checklist was worked; the checklist is now recorded in the case's own doc
  comment so that a deleted tripwire leaves a trace.
- Evidence:
  [verification/2026-09-15-refunds-w2-orange-flip.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-refunds-w2-orange-flip.md)
  and its review,
  [verification/2026-09-15-refunds-w2-orange-review.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-refunds-w2-orange-review.md).
- **Review, same day:** `refund_is_refused_when_the_capability_is_absent` was
  **deleted** from the conformance suite. Its whole body sat behind an
  `if !supports_refunds` guard no rail entered after this flip, and
  `every_adapter_declares_coherent_capabilities` — forty lines above it, over
  every rail, unguarded — holds the same implication, with
  `partial_refunds_imply_refunds` (`vpay-provider`) and
  `partial_refunds_without_refunds_is_rejected_by_the_database`
  (`postgres_smoke.rs`) behind it. No rule was retired; the deleted case was a
  strict subset of those three. `verify-status` gained a third direction in the
  same pass, because it compared token _strings_ and could not tell which rail
  carried one.

**Decided and built 2026-09-15: `RefundTarget::mobile_money` canonicalises,
and refuses.** The constructor is fallible —
`Result<RefundTarget, InvalidMsisdn>` — and the rule lives in `vpay-provider`,
next to the type it guards and private to it, so no adapter can construct an
invalid destination and none re-spells the rule. The asymmetry that decides it:
a mistyped **payer** number fails a charge, a mistyped **payee** number sends
real money to whoever owns that number and it does not come back. The arm had
applied the confirm path's rule (`payer_instrument`: any non-whitespace string,
passed on as written) on the grounds of symmetry with a payer, and those two
cases are not symmetric.

What that costs, stated rather than buried: **`vpay-provider` requires a full
international number with its `+`**, because a market-agnostic crate has no
country to attach to a bare national form and must not acquire one —
`CM_COUNTRY_CODE` stays in `vpay-api`. So `600000200` is accepted by
`GET /v1/account_holders`, which knows it is in Cameroon, and **refused** as a
refund destination. Read as an international number it is country code `6`,
which is Malaysia; accepting it would be a different subscriber in a different
country receiving the money. The asymmetry runs in the safe direction and is
recorded in [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md). What is shared with
`canonical_msisdn` is the _specification_ — the separator set, the input bound,
and the digits-only `237600000200` output a rail's `partyId` takes — and not the
code, which is what would have moved the market rule down a crate.
`InvalidMsisdn`'s variants are all **unit** variants, so a refusal structurally
cannot carry the number it refused.

**Reviewed 2026-09-15 (adversarial review of wave 1b).** Every number the arm
reported reproduced exactly — 216 run / 216 passed / 0 skipped / 0 ignored
against real containers, 13 doctests, clippy and fmt clean. Three holes its own
tests could not see were closed, and one obligation on wave 3 was recorded:

- **A forwarded `parse_destination` refusal is a 502, and wave 3 must not
  forward it.** `ProviderError::Malformed` is the honest variant, but
  `Classify` derives `Category::Rail` from it — so a merchant's typo in
  `destination[<rail_code>][msisdn]` becomes HTTP 502, `Retry::AfterBackoff`,
  and the envelope sentence "The payment rail is temporarily unavailable. The
  charge will be retried.", while the parameter name the adapter put in
  `context` reaches only the log. `POST /v1/refunds` must translate it to
  `ApiError::invalid_param("destination", …)`, as `payer_instrument` already
  answers for `payment_method_data`.
  `a_malformed_destination_is_classified_as_a_rail_fault` pins the
  classification.
- **The `raw` boundary now fails safe, and only that.** Nothing connects the
  two sides of "the rail-scoped inner map" until wave 3 writes the caller;
  `the_outer_destination_map_is_refused_rather_than_misread` pins that handing
  over the _un-stripped_ map is `Malformed`, never an `Ok` carrying a payee
  nobody nominated.
- **The impl probe covers three more leak routes.** Measured: with
  `impl Deref for RefundTarget { type Target = str; }`, `to_string()` printed
  the number in full while the case passed. `Deref`, `AsRef<str>` and
  `Into<String>` now have constants of their own.
- **The conformance no-echo assertion was unfalsifiable** — it ran against the
  empty-map refusal, which never held a number — and now refuses a map that
  carries one.
- Evidence:
  [verification/2026-09-15-refunds-w1b-parse-destination-review.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-refunds-w1b-parse-destination-review.md).

**Updated 2026-09-15 (RFC-0003 wave 1b): the adapter parses the destination,
not the core.**

- `ProviderAdapter::parse_destination` — a `&serde_json::Map<String, Value>`
  in, a `Result<RefundTarget, ProviderError>` out — implements RFC-0003 open
  question 4, which the maintainer decided on 2026-09-15. Wave 1 had assumed the core
  would build a `RefundTarget` out of `destination[<rail_code>][msisdn]` the
  way the confirm path reads `payment_method_data[<code>]["msisdn"]`; the
  decision went the other way, so that a bank-account upstream costs **no**
  core change rather than a core that has learned a second set of wire keys.
  Both shapes satisfy ADR-0002; neither adds a rail-code branch.
- The default body is `ProviderError::Unsupported` — the honest permanent
  answer for an `Origin` rail, which has no destination to parse at all, and
  the same shape `refund` and `account_holder_name` already have. Both rails
  vpay carries declare `Required` and both override it.
- **`Measured` forwards it.** That is the dangerous half of a defaulted
  method: a missing forward compiles, leaves every adapter's own tests green
  because they hold the adapter unwrapped, and answers "this rail has no such
  API" for every refund in production, because
  `vpay_api::v1::boot::adapters_by_code` wraps every shipping adapter.
  `a_defaulted_method_is_not_silently_answered_by_the_wrapper` fails if the
  forward is deleted.
- ~~**MSISDN validation did not move and was not copied — a named gap.**~~
  **Decided by the maintainer on 2026-09-15 and closed the same day** (see the
  next section). The arm was right to leave it rather than guess, and right
  about the reasoning; the decision went the other way from the rule it had
  applied.
- **Not built by this change:** still no `POST /v1/refunds` (wave 3), no core
  code reading `refund_destination`, no MTN Disbursements call, no Orange
  transfer, no ledger posting. Nothing calls `parse_destination` outside
  tests.
- Evidence:
  [verification/2026-09-15-refunds-w1b-parse-destination.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-refunds-w1b-parse-destination.md).

**Updated 2026-09-15 (RFC-0003 wave 1): the port can express a refund
destination, and nothing calls it yet.**

- `Capabilities` gained `refund_destination: RefundDestination`
  (`Origin` | `Required`), and `ProviderAdapter::refund` gained
  `destination: Option<&RefundTarget>` between `amount` and `config`. The
  default body is still `ProviderError::Unsupported` and `mtn_momo::refund`
  is still its `NotImplemented` token — **no refund got closer to working**;
  what changed is that "does this rail need a payee?" is now a capability the
  core will branch on instead of a rail code (ADR-0002).
  _(Superseded in part later the same day by wave 2 and RFC-0003 § 5:
  `mtn_momo::refund` is now MTN's Disbursements `transfer` call and its token
  is retired. The sentence in bold did not move — no REAL MTN Disbursements
  credential exists in this project, and that product has never been called.
  `POST /v1/refunds` **is** routed since 2026-09-16 (RFC-0003 § 2); this note
  said it was still unrouted, and "no refund got closer to working" survives
  that anyway, because nothing settles a `pending` refund.)_
- Both rails declare `Required`. On `orange_money` that sits beside
  `supports_refunds: false` on purpose — see the Capabilities section above.
  _(Superseded by wave 2 above on the same day: the flag is `true`, and the
  pair is no longer the interesting one. `Required` did not move.)_
- `RefundTarget` carries a canonical MSISDN, keeps it private behind
  `msisdn()`, and its `Debug` renders `[redacted]`: a payee's number is the
  data RFC-0003 refused to put in `metadata`, and its retention is that
  RFC's open question 2, undecided. _(Superseded in part by wave 1b above:
  "canonical" is weaker than it sounds — see the MSISDN gap there. Wave 1
  also expected `vpay_api` to construct one; the adapter does.)_
- **Not built by this change:** `POST /v1/refunds` (wave 3), any MTN
  Disbursements call (RFC-0003 § 5), any Orange transfer call, any ledger
  posting. The core does not yet check a destination against this capability,
  because there is no core path that creates a refund at all.
- **Three claims on this page are time-limited, and only one of them has a
  test.** `orange_money`'s `false` in the `supports_refunds` row, and the
  paragraph under the table that reads that `false` as the capability system
  earning its keep, both stop being true when RFC-0003 § 5 flips the flag; the
  `refund_destination` row's "no core code reads it yet" stops being true when
  § 2's `POST /v1/refunds` lands. The one guard is
  `a_refund_on_this_rail_would_need_a_payee` in `vpay-adapter-orange-money`,
  whose failure message names this page. Nothing guards the third — the arm
  that builds the route has to come back here. _(Two of the three came due the
  same day: wave 2 above flipped the flag, the tripwire fired, and the row and
  the paragraph were rewritten with it. The third — "no core code reads it
  yet" — is still standing and still unguarded.)_
- **The destination is proven to survive the decorator.** `Measured` is what
  `vpay_api::v1::boot::adapters_by_code` wraps every shipping adapter in, and
  until the correctness review of the same day nothing observed what it
  forwarded: dropping the destination there left 199 tests green, because no
  adapter reads the argument yet.
  `the_destination_reaches_the_inner_adapter_and_never_a_metric` is what fails
  now, and it also asserts the payee's number reaches no metric label. The
  conformance suite asserts the other half — a payee is supplied exactly when
  the rail declares `Required`, read off the adapter's own capability. See
  [verification/2026-09-15-refunds-w1-provider-port.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15-refunds-w1-provider-port.md).

**Updated 2026-09-06 (review of exp20): "Adding a rail" steps 2 and 3 above
were both wrong about where a rail is written down.** Step 2 said `INSERT INTO
providers`; `ConfigReconcile::reconcile` is the only writer of that table and
takes its rows from `config.yaml` at boot step 4, and since migration 0033 a
hand-written `INSERT` must name all eight columns. Step 3 named a
`provider_hosts` table that does not exist and never has — hosts are
`providers[].host` in the YAML. Both are corrected in place rather than
deleted, because the wrong version is what a reader of an older checkout has.

**Updated 2026-09-03 (Step 3). The port is implemented, and two rails now
speak over it to a real HTTP host.**

- The trait is `#[async_trait]`; `submit`, `query_status` and `refund` are
  `async`, `parse_callback` is not. `ProviderConfig` gained
  `connect_timeout`/`request_timeout` (`DEFAULT_CONNECT_TIMEOUT` 5 s,
  `DEFAULT_REQUEST_TIMEOUT` 20 s).
- **Updated 2026-09-05 (issue #46): `refund` answers `Refunded`, not
  `Submitted`.** The new type carries `ref_extra` exactly as before plus
  `fee: Option<Money>` — what the rail charged us to move the money, in the
  refund's own currency. **No adapter populates it**, and none can: Orange
  had no refund API and `mtn_momo::refund` is still `NotImplemented`.
  _(Superseded in part on 2026-09-15, on both rails: Orange's refusal is now
  its own `NotImplemented("orange_money::refund")` token — see the
  Capabilities section above — and `mtn_momo::refund` is written. The
  conclusion did not move: no adapter populates `fee`. MTN's transfer answers
  `202 ACCEPTED` with an empty body and no documented fee field, so the
  adapter reports `None`, asserted by
  `an_accepted_transfer_reports_no_fee_and_no_key_material`.)_ `None`
  means "the rail did not report a fee" and `Some(zero)` means "the movement
  was free"; an adapter that collapsed the two would put an invented number
  in a merchant's settlement statement. See [../status.md](../status.md).
- The outbound HTTP client moved here from `vpay-api` as
  `vpay_provider::http` — vendored Mozilla roots, redirects refused, proxies
  ignored, and `bounded_body` capping any rail response at
  `MAX_RAIL_BODY_BYTES` (256 KiB). `vpay_api::http_client` is now a
  re-export, so no call site changed. **The cost, stated plainly: this crate
  is no longer a pure interface** — it links reqwest, rustls and
  webpki-roots, so a future non-HTTP rail (a USSD gateway, a file drop)
  compiles a TLS stack it never uses. No binary grew; both already resolved
  all three (Step 3 design, decision 2).
- 11 unit tests in `vpay-provider` (`cargo nextest run -p vpay-provider`,
  measured 2026-09-03), including
  `a_redirect_is_returned_rather_than_followed` and
  `a_request_timeout_actually_fires_against_a_silent_peer`.

**The conformance suite is the proof that this is a port and not a folder.**
33 tests — 4 capability cases plus 13 port cases parameterised over both
rails, and 3 MTN-only cases — run live against a real `wiremock/wiremock`
container started by `vpay_testkit::containers::start_wiremock`. **33 passed,
0 skipped, 0 ignored**, measured on 2026-09-04 (26 on 2026-09-03; Step 8 lane C
added `the_submit_tells_the_rail_where_to_call_back`, Step 9 lane 2 added
`the_submit_tells_the_rail_where_to_send_the_payer_back`, and Step 9 lane 2b
added `a_digits_only_msisdn_reaches_the_same_walk_as_its_hex_twin` with three
cases on the push rail alone). The 11 port cases are
`submit_returns_a_reference_and_a_flow_shaped_result`,
`duplicate_submit_reports_submitted_not_an_error`,
`not_found_is_never_on_its_own_a_failure`,
`a_declined_charge_maps_to_the_documented_failure_code`,
`an_unavailable_rail_is_a_transport_error_never_a_decline`,
`bad_credentials_are_not_reported_as_a_payer_problem`,
`a_callback_body_round_trips_to_identifiers_only`,
`a_rail_without_the_refund_capability_answers_unsupported`,
`pending_then_successful_walks_the_scenario`,
`redirects_are_refused_and_never_followed` and
`an_oversized_rail_body_is_refused_at_the_cap`.

**What the suite does not prove.** Every one of those cases talks to
WireMock, so a mapping that is faithful to the flow doc but not to the rail
would pass. **Corrected 2026-10-20:** the former claim that neither real
sandbox had ever been called was stale. Valantine Suh (@Valsuh45), who performed the 2026-09-15 MTN Collections tests, confirmed **over seven successful payments**
against MTN's real sandbox
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15.md)); Orange remains untested.
The 401-after-a-good-token re-mint path has no mapping in the
suite and is unproven on both rails. ~~No callback route exists, so
`parse_callback`'s output is verified by tests and by nothing in production.~~
**Corrected 2026-09-04 (Step 8, lane C): since Step 8 `parse_callback`'s output
_is_ consumed in production**, by `vpay_api::provider_callback` — but only to
name a charge and pull its poll job forward, and only from a body no rail has
ever actually sent to this deployment. **The route is still a hint that never
moves state**, and since 2026-09-04 (Step 8, lane H) what it costs is measured
rather than asserted. It runs **two statements in one transaction** —
`TxRepositories::enqueue_in_tx` (`ON CONFLICT DO NOTHING`, so nothing in the
ordinary case) and `TxRepositories::pull_forward_in_tx` — and the pull-forward
now takes a **floor**: `vpay_api::provider_callback::PULL_FORWARD_FLOOR`, ten
seconds, the poll ladder's own fastest rung, below which a job already due is
left exactly where the ladder put it. **The true bound, stated because the
module used to overstate it:** a charge the queue was about to ask about anyway
costs a caller nothing, but the ladder's rungs grow (20 s, 30 s, 45 s …) while
the floor stays at ten, so a charge parked further out is still brought forward
by every callback and a caller repeating against one live charge can hold it at
roughly one authenticated `query_status` per worker claim. **There is no rate
limit**, per charge or per source. **And the floor has a behavioural cost:** a
rail calling back while the charge sits on the ladder's _first_ rung no longer
settles it early — it settles at that rung, up to ten seconds later than before
(`a_callback_does_not_accelerate_a_poll_that_is_already_about_to_run`).
See [../status.md](../status.md).

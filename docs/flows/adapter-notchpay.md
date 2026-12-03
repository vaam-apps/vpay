# Adapter: Notch Pay (mobile money through an aggregator)

`notchpay` is a **push** rail: the payer is prompted on their own handset, the
payment is addressed on Notch Pay by **Notch Pay's own reference** (`trx.…`,
held in `ref_extra` as `notchpay_reference`), and the authenticated read is
what moves money. Notch Pay is an aggregator, so one
merchant account collects MTN MoMo and Orange Money in Cameroon: through
`cm.mtn` or `cm.orange` when the payer chose a network (2026-10-23), else the
`cm.mobile` channel. Design: [RFC-0012](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/rfc/0012-notchpay-adapter.md).
Code: `backends/crates/vpay-adapter-notchpay` on the client
`backends/crates/vpay-notchpay` ([reference](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/reference/vpay-notchpay.md)).

> **The adapter has called Notch Pay's real sandbox, and only its sandbox.**
> Its calls were transcribed from Notch Pay's documentation and `openapi.yaml`
> **2.1.0** (read 2026-10-20). On 2026-10-21 Notch Pay's sandbox answered
> RFC-0012 § 10's sandbox items through `vpay-notchpay`'s probe (step 1)
> ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-sandbox-run.md)).
> **It contradicted the adapter's addressing:** process and read take Notch
> Pay's `trx.…` reference, and ours is a `404`. Fixed on 2026-10-21: the
> adapter keeps the `trx.…` from the initialize answer and addresses both by
> it. The same day, step 5 took three test-mode payments through the adapter
> itself, from the maintainer's machine: one succeeded, one failed, and one
> read `complete` for less than its amount and was refused, never a success,
> and the `trx.…` addressing worked on all three
> ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-step5.md)).
> On 2026-10-22 runbook B3b took the other three outcome numbers through it:
> the MTN timeout number failed `payer_timeout`, the MTN canceled number
> `payer_declined`, and the Orange success number succeeded
> ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-22-notchpay-b3b.md)).
> Production has never been called, no webhook has reached a running vpay,
> and `refund` is a token. On 2026-10-24 the sandbox delivered four webhooks
> to a capture endpoint registered in its dashboard: signed over the raw body
> as this adapter checks, named under `event` rather than the documented
> `type`, which the adapter could not parse until that day's fix
> ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). _(This said "no webhook has been received" until
> 2026-10-24.)_ Read § "To confirm with Notch Pay" before trusting
> any row.
>
> _(This banner opened "The adapter has never called Notch Pay" and said
> "That fix has never met Notch Pay either (step 5)" until 2026-10-21, when
> step 5 ran.)_

## Preconditions

- A Notch Pay account per merchant (model A, the merchant's own keys). Until
  [RFC-0009](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/rfc/0009-provider-accounts-per-merchant.md) lands, a
  deployment serves one merchant. _(2026-10-22: one legal entity, not one
  `merchant_id`. Several projects of one company may share the company's
  account, as RFC-0009's revision (phase A, unbuilt) describes. Whether a
  company may hold a Notch Pay account at all is RFC-0012 § 10 item 10.)_
- Both of the account's keys: the **public** key and the **private** key.
  Boot refuses a `notchpay` block without either.
- The webhook endpoint `{public_base_url}/provider/notchpay/callback`,
  registered with the account for the five payment events. **The operator
  registers it, in Notch Pay's dashboard**, since 2026-10-23: with
  `callbacks` unset, vpay asks a Notch Pay account nothing (§ Callbacks).
  `register: ensure` still has the worker's `ensure_callbacks` job create
  vpay's own ([RFC-0013](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/rfc/0013-vpay-registers-its-own-callbacks.md)),
  but the endpoint the sandbox created that way delivered nothing. An endpoint
  registered in the dashboard does deliver (2026-10-24, § Callbacks).
  _(This said "registered by hand in Notch Pay's dashboard (Settings ›
  Webhooks) … until RFC-0013 registers it" until 2026-10-22, and "vpay
  registers it" until 2026-10-23.)_ Optional for correctness: the poll
  ladder reads every charge without callbacks. _(This said "settles every charge" until
  2026-10-22. A charge whose reads the adapter refuses is never settled by
  them: step 5's short collection was still `pending` after fifteen minutes
  ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-step5.md)), and by
  the code, not observed, it became `unresolved` at the 24-hour horizon.
  Since 2026-10-23 it becomes `unresolved` on its first such read, which is
  proven against WireMock only.)_

## Admission: ADR-0031, not rule 3 as written

Notch Pay's `GET /payments/{reference}` is documented as authenticated by the
key Notch Pay calls **public**. ADR-0029 D1's third rule, as written, refused
an adapter to such a provider.
[ADR-0031](../adr/0031-a-status-read-authenticated-by-a-server-side-key.md)
amended that rule on 2026-10-20, for every provider, after the maintainer
emailed Notch Pay and got no answer. `notchpay` is **admitted under ADR-0031
(rule 3 amended)**. It does not pass rule 3 as ADR-0029 wrote it.

The six conditions ADR-0031 puts on that admission, and where each is met:

| Condition                                          | Here                                                                                                                                                                                                                      |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1. Every secret is sent on every call              | `vpay_notchpay::Client` sends `X-Grant: <private_key>` on every request; the stub's mappings match only requests that carry it                                                                                            |
| 2. Boot refuses a configuration without the secret | `vpay_config::config::REQUIRED_RAIL_KEYS`, `notchpay` row: `public_key` and `private_key`                                                                                                                                 |
| 3. The exposure is written where an operator reads | § "Production risks" below; RFC-0012 § 9; comments beside the keys in `config/application.yml`, `.env.example` and `deploy/helm/vpay/values.yaml`                                                                         |
| 4. The process says it too                         | `ProviderAdapter::accepted_exposure`, logged by `vpay_api::boot::warn_about_accepted_exposures` at every boot of `serve` and `worker`; in livemode, boot also refuses without `settings.accept_public_key_exposure: true` |
| 5. Integrity is checked on the answer              | a success is `Succeeded` only for the charge's own amount and currency; otherwise `NeedsReconciliation` (`Malformed` until 2026-10-23)                                                                                    |
| 6. The written question stays open                 | RFC-0012 § 10 item 1, unanswered                                                                                                                                                                                          |

## Production risks

**Read this before taking real payments on this rail.**

Whoever holds the merchant's **public key** can, on that merchant's Notch Pay
account, without vpay ever learning of it:

1. **read** the status, amount and customer of any payment;
2. **initialize** a payment;
3. **process** a pending payment to **any** phone number, which sends that
   number a USSD prompt in the merchant's name;
4. **cancel** any pending payment, including one of vpay's. That charge then
   reads `canceled`, and vpay records it `payer_declined` (the mapping below):
   Notch Pay's `canceled` carries no reason and no actor, so vpay cannot tell a
   cancel by the key's holder from the payer declining. A cancel by someone
   else is therefore recorded as the payer's decline.

vpay keeps the key server-side, sends the private key beside it on every
call, and never hands either to a browser or an app. That is all vpay can do.
The exposure is the merchant's, and it becomes real the moment the public key
leaves the server. Notch Pay's own documentation invites exactly that: it
calls public keys safe to include "in your frontend code". **A merchant who
embeds their Notch Pay public key in any front end has given every operation
above to anyone who loads that page.**

What else an operator takes on, from RFC-0012 § 9:

- **Webhooks are verified only where the Hash Key is configured**
  (2026-10-23). Notch Pay signs them (`x-notch-signature`), and since
  [RFC-0014](../rfc/0014-verifying-rail-callbacks.md) vpay checks the
  signature against `credentials.callback_signing_secret`: a webhook that
  fails moves nothing, and costs no read. A deployment without the secret
  verifies nothing, and a forged webhook there costs one authenticated read
  and moves no money; a livemode boot refuses that unless the rail's block
  says `callbacks: { verify: off }`. Two limits hold either way: Notch Pay
  signs no timestamp, so a captured genuine webhook verifies again (it can
  pull one poll forward); and the check has met real Notch Pay webhooks only
  offline, four recorded by a capture endpoint on 2026-10-24, all
  `Verified`, never through a running vpay's route
  ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). _(This said "proven against the stub and Notch
  Pay's guide, not against a webhook Notch Pay sent (§ 'To confirm' item 7)"
  until 2026-10-24.)_
  _(This said "**Webhooks are unverified.** … the port gives `parse_callback`
  no headers, so vpay cannot check the signature" until 2026-10-23.)_
- **Licensing is unpublished.** No Notch Pay page names a legal entity, a
  licence, a regulator or a partner bank. That is the operator's due
  diligence (ADR-0029 D1), and § 10 item 10 asks.
- **A company's eligibility is unconfirmed.** The merchant agreement § 3
  reserves the service to natural persons.
- **Holds and reserves** are possible and their periods are unstated
  (agreement §§ 8.4, 20).
- **Notch Pay's fraud system** rejects some payments, for example ones
  concentrated on one number. Expect some `rejected` charges, mapped to
  `provider_error`.

Every boot of a deployment that configures `notchpay` logs this risk at
`WARN`. In livemode the line opens with `LIVEMODE, REAL MONEY`. It never
prints a key. **In livemode, boot refuses the rail until its block says
`settings.accept_public_key_exposure: true`** (ADR-0031 condition 4, as the
maintainer amended it on 2026-10-20: "Livemode acknowledgement: YES, require
it."). Setting it is the operator's written acceptance of every risk above. It
does not silence the warning, and in a sandbox it is optional and changes
nothing.

## Configuration

```yaml
providers:
  - code: notchpay
    host:
      url: https://api.notchpay.co # one host for sandbox and production
      label: notchpay
    currency: XAF # the only one allowed
    settings:
      channel: cm.mobile # the only value this setting takes; a charge routed by method type is sent cm.mtn or cm.orange
      description: Payment # optional; the one free-text field Notch Pay receives
      accept_public_key_exposure: true # livemode refuses to boot without it; see Production risks
    credentials:
      public_key: ${NOTCHPAY_PUBLIC_KEY}
      private_key: ${NOTCHPAY_PRIVATE_KEY}
      callback_signing_secret: ${NOTCHPAY_HASH_KEY} # the endpoint's Hash Key; see Callbacks
      # callback_signing_secret_previous: ${NOTCHPAY_HASH_KEY_PREVIOUS} # during a rotation only
    callbacks: # optional; absent (or `{}`) means `register: off` on this rail since 2026-10-23, and `verify: on`
      register: off # or `check` (list, never create) or `ensure` (create vpay's endpoint)
      # verify: off # livemode without a Hash Key only: accept unverified webhooks
```

Boot refusals, all in `vpay_config::config::REQUIRED_RAIL_KEYS`:

- `credentials.public_key` and `credentials.private_key` present and
  non-blank;
- `settings.channel` exactly `cm.mobile`. Since 2026-10-23 it is the channel
  of a charge confirmed by the rail code `notchpay` only: a routed charge
  carries the payer's network (`ChargeRef::method_type`) and is sent `cm.mtn`
  or `cm.orange` per charge (ADR-0029 D6, RFC-0012 step 8). Configured for a
  whole deployment, either would fail every payer on the other network, so it
  stays refused here;
- `currency` exactly `XAF`;
- **the livemode rule is on the keys**: in livemode a key containing `test.`
  or `test_` refuses to boot, and outside livemode a key with neither does.
  Notch Pay serves its sandbox and its production from one host, so the host
  rule cannot tell them apart. The error names the key and never prints it.
  _(Corrected 2026-10-20: this read "`test_`" alone, as RFC-0012 § 2 did.
  The maintainer's real test-mode keys carry `test` followed by `.` and no
  `test_`, so that rule refused every genuine sandbox key outside livemode
  and admitted one in livemode. `test_` stays because Notch Pay's
  documentation spells it so. See
  [the sandbox page](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-20-notchpay-sandbox.md).)_;
- **in livemode, `settings.accept_public_key_exposure` exactly `true`**
  (ADR-0031 condition 4). Absent or `false`, boot refuses, naming the setting
  and `credentials.public_key` and never a value. Outside livemode it may be
  absent. In either mode a value other than `true` or `false` is refused
  rather than guessed at.

And since 2026-10-23, in `vpay_api::boot::boot_seeds` rather than that table,
because they read the adapter's `callback_check` (RFC-0014 § 6):

- **in livemode, a `callback_signing_secret` or `callbacks.verify: off`**
  (`CallbackSigningSecretMissing`). Outside livemode, no secret boots with a
  `WARN` from `vpay-server serve`; `verify: off` without a secret boots with
  one in either mode, at every boot;
- **never both** (`CallbackVerifyOffWithSecret`): a configured secret is
  checked whatever `verify` says, so `off` beside one acknowledges something
  that does not happen;
- a blank secret is no secret, in boot and in the check alike;
- **no surrounding whitespace** (`CallbackSigningSecretWhitespace`) and **no
  previous secret without a current one**
  (`CallbackSigningPreviousWithoutCurrent`), in either mode, and a `WARN` at
  every boot while `callback_signing_secret_previous` is set. A webhook that
  matches only the previous secret counts as `verified_previous`, so the
  counter says when a rotation can end. (RFC-0014 security review,
  2026-10-23.)

## The calls

Every call carries `Authorization: <public_key>`, `X-Grant: <private_key>`
and `Accept: application/json`, and the configured request deadline. The
client follows no redirect: a `3xx` is `Malformed`.

**A charge is two port calls, with a commit between them** (RFC-0012 § 3,
[ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md)).
The adapter declares `SubmitSteps::PrepareThenSubmit`:

1. **`prepare`** is `POST /payments` with `amount` (XAF has no minor unit),
   `currency: XAF`, `phone` (the payer's number, `+`-prefixed E.164),
   `reference` (the charge's own UUID) and the optional `description`.
   Nothing else of the payer's is sent: no email, no name, no callback, no
   return URL. It creates the payment and **prompts nobody**, and returns
   the `trx.…` from `transaction.reference` as `notchpay_reference`. The core
   commits it on the charge, then writes the `submit` row.
2. **`submit`** is `POST /payments/{notchpay_reference}` with
   `{ "channel": …, "data": { "phone": … } }`, by the reference the charge
   now holds. This is the call that prompts the payer. The channel is
   `cm.mtn` for a charge whose method type is `mtn_wallet`, `cm.orange` for
   `orange_wallet`, and `settings.channel` (`cm.mobile`) for a charge
   confirmed by the rail code, which carries none (`method_type_channel`,
   `channel_for`).

| `prepare` answered                                                | Then                                                                                                                                          |
| ----------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `201`, a documented status                                        | `notchpay_reference`, for the core to commit                                                                                                  |
| `201` with no Notch Pay reference, or a `trxref` that is not ours | `Malformed`; nothing exists that vpay could address, and nobody was prompted                                                                  |
| `409`, and no `submit` row exists for the charge                  | `Rejected { provider_unavailable }`: an earlier initialize lost its answer and nobody was prompted, so the charge fails and the payer retries |
| `409`, and a `submit` row exists                                  | `NeedsReconciliation`: a one-call build's process may have prompted, and the payment cannot be found (below)                                  |
| `400`, `422`                                                      | `Rejected { provider_error }` with Notch Pay's message and the names of the fields it refused                                                 |
| `401`, `403`                                                      | `Rejected { provider_account_blocked }`, which pages                                                                                          |
| `404`                                                             | `Config`                                                                                                                                      |
| `408`, `429`, `5xx`, no answer                                    | `Transport`: the fate is unknown, never a decline                                                                                             |

`prepare` on a charge that already holds `notchpay_reference` answers it
back with no request; the core never asks. `submit` on a charge that holds
none is `NeedsReconciliation`, before any request: the core never sends one,
and one that arrives has lost the only address Notch Pay answers for.
`submit`'s `202` is `Submitted`, with no redirect and `notchpay_reference` as
its key material. Its `422` "Payment has already been processed" is not a
decline: the adapter reads the payment and answers `Submitted`, unless the
read still says `pending`, which is `Malformed`. **A `422` whose `errors`
name `phone` and nothing else is `Rejected { invalid_payer }`** since
2026-10-23: a number the chosen network does not take, such as an Orange
number on `cm.mtn` ("Invalid CM Mobile Money"), measured that day. The
message is vpay's own, so the number is never quoted back. Any other
`400`/`422` on process stays `provider_error`, as does the same refusal on
initialize, which was not measured.

_(Until 2026-10-23 `submit` was both calls, and a `201` with a status other
than `pending` was `Submitted` without call 2. A `409` read the payment when
the charge held `notchpay_reference` and was `NeedsReconciliation` when it
did not, whatever had been sent.)_

**The read** is `GET /payments/{notchpay_reference}`, and the answer must
name the charge's own reference as its `trxref`, or it is `Malformed`. A
charge with no `notchpay_reference` is `NeedsReconciliation`, before any
request: that is key material vpay lost, not a payment Notch Pay never heard
of, so it is never `NotFound` (the same rule as Orange's missing
`pay_token`). It was `Config` until 2026-10-23, which dead-lettered the poll
job.

Until 2026-10-21 every call addressed the payment by **our** reference, as
the specification's example does. Notch Pay's sandbox answered `404`
"Payment Not Found" to every process and read by it, and accepted only its
own `trx.…` (§ 10 item 2, contradicted). RFC-0012 § 3 had designed "prefer
Notch Pay's reference when held"; the build dropped it on 2026-10-20 for a
rule that needed no `ref_extra`, and the sandbox overturned the build.

**The crash window, and how ADR-0032 closed it.** Notch Pay's reference
exists only in the initialize answer, and Notch Pay finds a payment by its
own reference alone: `GET /payments?search=` matched neither our reference
nor the description in the sandbox, and list items carry no `trxref`
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-sandbox-run.md#the-crash-window-measured-search-does-not-close-it)).
Under the one-call `submit`, a crash after process and before `submit`
returned left a prompted payment vpay could not read, and the retry's `409`
could only be `NeedsReconciliation` for an operator (the maintainer's
decision, 2026-10-21; escalated to `unresolved` at once since
vaam-apps/vpay#313).

Since 2026-10-23 the `trx.…` is committed before anything prompts, and the
`submit` row is written only after it, so a crash leaves one of three
states ([crash-safety.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md) § "Two-step push rails"):

| After the crash                              | What recovery does                                                                                    |
| -------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| a `prepare` row, no `trx.…`, no `submit` row | the resubmit's `prepare` meets `409`; nobody was prompted, so the charge fails `provider_unavailable` |
| the `trx.…` held, no `submit` row            | the resubmit skips `prepare` and prompts by the held reference: one initialize, one process           |
| the `trx.…` held, an unanswered `submit` row | the poll reads by the held reference, as on every rail; nothing is sent again                         |

**Charges in flight across that deploy** — an unanswered `submit` row and no
`trx.…`, left by the one-call build — may have been prompted, and stay
`NeedsReconciliation` whichever job reaches them first: the poll cannot read
them, and a queued resubmit's `prepare` is told a submit was recorded. A
one-call charge with no attempt row at all was never sent and is prepared
like any other.

**The orphan.** A lost initialize leaves a payment created on Notch Pay and
never processed. vpay fails its charge and never touches it again, and
Notch Pay expires it. Until then, anyone holding the merchant's public key
could process it to a number of their choosing — the exposure
[ADR-0031](../adr/0031-a-status-read-authenticated-by-a-server-side-key.md)
accepted for every payment on the account, and nothing this step adds.

**Not run against Notch Pay.** Every case above runs against the WireMock
stub (`backends/tests/integration/tests/worker_recovery.rs`,
`confirm_rails.rs`). No sandbox run has exercised the split.

| The read answered                           | `ChargeStatus`                                                                                                                                                                  |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pending`, `processing`, `incomplete`       | `Pending`. `incomplete` (paid less than asked) is never a success                                                                                                               |
| `complete`, `refunded`, `partialy-refunded` | `Succeeded { provider_txn_id: transaction.id, or transaction.reference }`, **only if** `amount`, `amounts.total` and currency are the charge's; otherwise `NeedsReconciliation` |
| `canceled`                                  | `Failed { payer_declined }`, the status word as `raw`                                                                                                                           |
| `failed`, `rejected`                        | `Failed { provider_error }`, the status word as `raw`                                                                                                                           |
| `expired`, `abandoned`                      | `Failed { payer_timeout }`                                                                                                                                                      |
| any other status, or none                   | `Malformed`, naming it                                                                                                                                                          |
| `404` "Payment not found"                   | `NotFound`: never on its own a failure ([crash-safety.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md))          |
| any other `404`                             | `Config`: a wrong base path or an unknown Sync account                                                                                                                          |
| `401`, `403`                                | `Rejected { provider_account_blocked }`                                                                                                                                         |

**The read names no failure reason.** On 2026-10-21 the sandbox's outcome
numbers read `complete` (MTN and Orange success), `failed` (other failure),
`expired` (timeout) and `canceled` (canceled by user), with no reason field.
`canceled` therefore became `payer_declined`, as RFC-0012 § 4 said it would
on that evidence. `PRODUCED_FAILURE_CODES` is `payer_timeout`,
`payer_declined`, `provider_error`, `provider_account_blocked`, since
ADR-0032 `provider_unavailable` (`prepare`'s `409` with no `submit` row), and
since 2026-10-23 `invalid_payer` (a process `422` on the phone alone).
`insufficient_funds` is not produced. Through vpay on 2026-10-22 (runbook
B3b), `expired` and `canceled` became `payer_timeout` and `payer_declined`,
each on the worker's second read, about 12 s after create
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-22-notchpay-b3b.md)).

**The "insufficient funds" number read `complete`, for less than was
asked:** `amount` 107, `amounts.total` 105. On every other answer `total`
equalled `amount`. The adapter compared `amount` only, so once the
addressing is fixed that read would have been `Succeeded`. A success now
needs `amounts.total` to be the charge's too, and a missing `amounts` is
refused as well. A short `total` has its own message: money moved, not this
charge's amount, so the charge needs an operator. The question is with
Notch Pay in writing. **All three refusals are `NeedsReconciliation` since
2026-10-23** (vaam-apps/vpay#313; `Malformed` until then): the worker
escalates the charge to `unresolved`, hourly and alerting, on the first read
that says so, instead of riding the ladder at `WARN` until the 24-hour
horizon. Including the wrong `amount` or currency and the missing total, not
only the short total, was the implementer's call, recorded in the pull
request for the maintainer to reverse. **Step 5 confirmed it through the adapter on
2026-10-21:** `+237670000001` (230 XAF) read `complete` with a short
`amounts.total` and was refused as `Malformed` on each read after the first,
never `Succeeded`. After 15 minutes the charge was `pending` and the intent
`processing`. That run did not record the `amounts.total` value; step 1 had
105 of 107.

**A payment answer carries no `id`** in the sandbox, so a success records
`reference` (`trx.…`) as `provider_txn_id` when `id` is absent. Step 5 saw
exactly this on 2026-10-21: the success's `provider_txn_id` is the
`trx.test_…` that `provider_ref_extra.notchpay_reference` holds.

## Callbacks

`parse_callback` reads a Notch Pay event and returns `data.trxref` as the
charge reference, or `data.reference` when `trxref` is not one of our UUIDs,
with an **empty** `ref_extra`. The event's name is read from `event`, the
key every payment webhook the sandbox delivered used on 2026-10-24
(`{ "id": "whc_test.…", "event": "payment.complete", "data": {…} }`), or
else from the documented `type` (`{ id, type, created_at, data }`), which
the dashboard's `verification.test` ping uses. It refuses, as `Malformed`,
any name but the five payment events (`payment.created`, `.complete`,
`.failed`, `.canceled`, `.expired`), a `data` naming no vpay UUID in either
field, and `{}`. So the registration ping is refused, and the route answers
it `400`: whether Notch Pay needs a `2xx` there to keep an endpoint is not
known. `trxref` comes first because the sandbox's payment answers, and the
four delivered webhooks, carry ours there and Notch Pay's `trx.…` in
`reference` ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). _(Corrected 2026-10-24: this read `type`
only, so it refused all four real deliveries, and the route would have
answered each `400`; it also said no webhook had confirmed the `data`
shape.)_ The event's own status is
not read: the client does not model it. The route then asks the adapter to
check the signature (below), pulls the charge's poll forward if the check
admits it, and only the authenticated read moves money.

### The signature check (RFC-0014, built 2026-10-23)

**Verified offline against four real Notch Pay deliveries (2026-10-24); never
through a running vpay.** The capture endpoint's recorded bodies and headers
were handed to this adapter's `verify_callback`: all four `Verified` under
the real Hash Key, `Invalid` under the fixture secret
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). _(This said "Stub-proven; never verified against a
real Notch Pay delivery" until 2026-10-24.)_ `verify_callback`
reads `x-notch-signature` and accepts it when it is the hex HMAC-SHA256 of the
**raw body** under `credentials.callback_signing_secret` or, during a
rotation, `credentials.callback_signing_secret_previous`, compared in constant
time (`vpay_provider::callback::hmac_sha256_hex_matches`, the one MAC
comparison in the workspace). The secret is the endpoint's Hash Key, copied
from Notch Pay's dashboard: Notch Pay's create answer returned none in the
sandbox on 2026-10-21, so registering the endpoint (below) does not supply
it.

| The webhook                                           | Verdict    | The poll                       |
| ----------------------------------------------------- | ---------- | ------------------------------ |
| signed under a configured secret                      | `Verified` | pulled forward                 |
| no header, a non-ASCII one, or one matching no secret | `Invalid`  | **left where it was**; `warn`  |
| any, with no secret configured                        | `NoSecret` | pulled forward (today's route) |

Every answer is the same `202`, byte for byte, as for a reference no charge
holds: a different one would tell a caller the charge exists, and would make
Notch Pay retry a webhook a stale secret will never accept. Each verdict is
counted on `vpay_provider_callbacks_total{provider="notchpay",verdict}`. A
steady `invalid` with no `verified` beside it is this deployment's own
secret, usually rotated in the dashboard and not in the Secret. No header
value, body byte or secret is logged.

**What a delivery is, measured 2026-10-24** ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). An endpoint
registered in Notch Pay's dashboard received, for two sandbox payments, one
`payment.created` and one final event each, a few seconds after each step,
`POST`ed by a PHP client (`GuzzleHttp/7`), each with `x-notch-signature`: 64
lower-case hex characters, the HMAC-SHA256 of the **raw body** under the
endpoint's Hash Key. The dashboard also sent an unsigned `verification.test`
ping when the endpoint was saved. Retries were not provoked: the capture
endpoint answered `200` to everything.

An endpoint created through `POST /webhooks` is another matter. On
2026-10-23 one created with a public URL was answered `201`, delivered
nothing in 21 minutes, and answered `404` to reading, updating or deleting it
by id. The listing shows it with `"url": null`, but on 2026-10-24 it showed
the dashboard endpoint, which delivers, with `"url": null` too, so the null
is how the API lists every endpoint, not proof the URL was dropped. Why the
API-created one delivered nothing is not known. **So the route that works is
the one the `off` default leaves an operator: register vpay's URL in the
dashboard and copy its Hash Key into `callback_signing_secret`.** No delivery
has yet reached a running vpay; the poll ladder settles every charge without
one. _(This said "No webhook has ever been delivered, so nothing about it is
measured", that the API-created endpoint was stored with `"url": null`,
and that the dashboard route was untested, until 2026-10-24.)_

**The signed bytes are the raw body** (§ "To confirm" item 7, answered
2026-10-24). Notch Pay's guide signs the raw body in its PHP and Python
examples and `JSON.stringify(req.body)` in its Node one. On all four
deliveries the raw body's HMAC matched and a `JSON.stringify` of the parsed
body did not: Notch Pay escapes `/` as `\/`, and the re-serialisation writes
a bare `/`. The Node example would refuse genuine webhooks; vpay's check,
over the bytes the route received, does not. _(This said "What is not
settled, and why it is 'stub-proven'" here until 2026-10-24.)_ The
signature carries no timestamp, so a captured genuine webhook verifies again
(RFC-0014 open question 4); all it can do is pull that charge's poll forward.

### Registering the endpoint (RFC-0013, built 2026-10-22; off by default since 2026-10-23)

`notchpay` declares `CallbackUrlMode::Registered`: Notch Pay is not told the
callback URL on a payment, so the account must hold a webhook endpoint at it.

**With `callbacks` unset — or `callbacks: {}` — vpay asks a Notch Pay
account nothing**, since 2026-10-23. The adapter declares
`ProviderAdapter::default_callback_registration` = `Off`, and the binary's
plan takes it wherever `providers[].callbacks.register` is unset. The
maintainer chose this ("Default to `off` for Notch Pay") after the sandbox
evidence at the end of this section. The worker at start, and the
command, log one `info` line saying so for the rail; the pass skips it and counts no sample, so
`VpayCallbackEndpointUnconfirmed` cannot fire for it, and
`vpay-server callbacks ensure` prints `notchpay off off -` and exits `0`.
Register `{public_base_url}/provider/notchpay/callback` in Notch Pay's
dashboard for the five payment events instead. An explicit `register:`
always wins: `check` lists and reports, `ensure` runs the pass below.
Proven by `an_unset_register_leaves_a_notch_pay_account_alone`
(`callback_registration.rs`: no request reaches the stub's `/webhooks`, and
an explicit `ensure` still creates)
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-defaults-and-wrong-network.md)).

With `register: ensure`, the worker's `ensure_callbacks` job keeps one there,
under the registration lock, at every worker start and hourly;
`vpay-server callbacks ensure` runs the same pass by hand and prints one line
per rail.

One pass lists **every page** of `GET /webhooks`, then:

- **Recognises vpay's endpoint by its description**, never by its URL. Notch
  Pay answered `"url": null` for every endpoint in the sandbox, in the create
  answers and the list (2026-10-21). The description is
  `vpay:{deployment.name}:notchpay:default url:{16 hex digits of SHA-256 of
the callback URL}`: who created it, and for which URL. An endpoint with
  this marker and this tag is `present`; one with this marker and another
  tag (a `public_base_url` that changed) is superseded; a second current one
  is a duplicate.
- **Creates at most once**, with `url`, that description and the five
  payment events, only when no current one exists and the setting is
  `ensure`. A create whose answer is lost is not repeated in that pass; the
  next pass lists first.
- **Never modifies or deletes anything.** The client has no `PUT`, and
  `DELETE /webhooks/{id}` answered `404` in the sandbox. A current endpoint
  missing an event is reported `drifted`; superseded and duplicate ones are
  logged at `warn`, by id, for an operator to delete in the dashboard. That
  is the design and not a gap: the maintainer decided on 2026-10-23 that
  retiring an endpoint is "an operator's task only, not code".
- **Cannot see a hand-registered endpoint at vpay's URL**, because the URL is
  not echoed. A deployment that registered one by hand before 2026-10-22
  gets a second, vpay's own: each callback arrives twice, which costs a
  second pull-forward and nothing else (RFC-0013 § 3). Delete the hand-made
  one in the dashboard, or set `register: off`.

A refused key (`401`/`403`) is logged at `error` with `alert = true`; the job
reschedules either way and never dead-letters.

**On the sandbox's evidence, an endpoint created this way delivers nothing
(2026-10-23).** The probe created one through the same `POST /webhooks`
with a public, reachable URL. Notch Pay listed it with `"url": null`, and
nothing reached the URL in 21 minutes. `GET`, `PUT` and `DELETE /webhooks/{id}` all
answered `404`, so it could not be read, repaired or removed through the
API. It is the same call `ensure_callbacks` makes, so until Notch Pay
explains it (RFC-0012 § 10 item 24), an endpoint vpay registers is a
description with no URL behind it. Callbacks are hints, and the poll ladder
settles every charge without one, so no money depends on it. An operator
who wants callbacks should register vpay's URL in the dashboard, which is
what an unset `register` now leaves them to do
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-sandbox-two-step-and-channels.md)).
_(Corrected 2026-10-24: this said Notch Pay "stored" the null, and that the
hand-made endpoint "has not been measured either". A dashboard endpoint is
listed with `"url": null` too, and one delivered four signed webhooks to a
capture endpoint on 2026-10-24 ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md));
none has reached a running vpay.)_
Four payments processed after the probe's endpoint was created stayed
`processing` for 3 to 55 minutes, where eleven before it settled in about
5 s (RFC-0012 § 10 item 25). A correlation, not a shown cause, and one more
reason not to write to a merchant's account unasked. _(On 2026-10-24, with
that endpoint deleted in the dashboard, both payments were final within about
5 s: consistent with it, and still a correlation.)_

## Refunds

`supports_refunds` and `supports_partial_refunds` are `true` and
`refund_destination` is `Origin`, because Notch Pay's refunds guide documents
both. `refund` answers the declared token `NotImplemented("notchpay::refund")`
([status.md](../status.md)). The guide's `POST /refunds` is absent from the
specification and carries no reference that would make a replay safe, so a
lost answer re-sent would pay twice. It becomes a call when Notch Pay
confirms a replay-safe refund in writing (§ 10 item 6).

On 2026-10-22 the probe asked the sandbox. `GET /refunds` answered `200` with
an empty list. `POST /refunds` answered `403` "Forbidden", with no message,
to all four requests against a `complete` payment, and refunded nothing
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-22-notchpay-refunds.md)).
Whether that is an IP allowlist (§ 10 item 12) or refunds not being enabled
for the account is not known, and replay safety is still unmeasured.

## To confirm with Notch Pay

RFC-0012 § 10 is the full list, twenty-five since 2026-10-23 (twenty-one
from 2026-10-21). The sandbox
answered several on that date
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-sandbox-run.md));
each is marked below. The ones that decide whether the adapter is right:

1. **(W)** Can the read require the private key, and can the public key's
   payment operations be disabled? A yes retires § "Production risks" items
   1–4 and the boot warning.
2. **(S)** Does the payment path take our reference, Notch Pay's `trx.…`, or
   both? **Contradicted 2026-10-21: `trx.…` only.** Fixed the same day, and
   the fix met Notch Pay through the adapter in step 5 on 2026-10-21: every
   charge held `ref_extra.notchpay_reference` (`trx.test_…`) after submit, and
   every read by it was answered. _(This said "the fix has not met Notch Pay
   (step 5)" until then.)_
3. **(S)** Does `cm.mobile` resolve the network from the number? **Answered
   2026-10-21: yes**, for MTN and Orange outcome numbers.
4. **(S)** Is a repeated reference answered `409`? **Answered 2026-10-21:
   yes**, "Reference already existing".
5. **(S)** What does the read say for each sandbox outcome number (`…000001`
   insufficient funds, `…000002` other failure, `…000003` timeout, `…000004`
   canceled)? Any reason field? **Answered 2026-10-21:** `complete` for
   less than asked, `failed`, `expired`, `canceled`; no reason field. Through
   the adapter (step 5, same day): `…000002` was `failed` and became
   `provider_error`, and `…000001` was refused as `Malformed` on every read
   after the first. Through vpay on 2026-10-22 (runbook B3b): `…000003` was
   `expired` and became `payer_timeout`, and `…000004` was `canceled` and
   became `payer_declined`, each on the worker's second read
   ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-22-notchpay-b3b.md)).
   _(This said "`…000003` and `…000004` were not run through vpay" until
   2026-10-22.)_
6. **(W, S)** Is `POST /refunds` real, and how is it made safe to replay?
   **Not answered 2026-10-22:** the sandbox answered `403` to every
   `POST /refunds`, so nothing was refunded and no replay was measured.
   **Not re-measured 2026-10-23**: the probe's payment to refund stayed
   `processing` (§ 10 item 25), so no `POST /refunds` was sent
   ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-sandbox-two-step-and-channels.md)).
7. **(S)** Is the webhook signature over the raw body? **Not measured:** no
   public URL to receive one on 2026-10-21. **Still not measured
   2026-10-23**, with one: the endpoint was listed with `"url": null` and
   nothing was delivered (§ 10 item 24). Since 2026-10-23 vpay's check
   assumes it is (§ "The signature check"), so this decides whether genuine
   webhooks verify. _(Answered 2026-10-24 for the sandbox: yes. All four
   deliveries to a dashboard endpoint matched an HMAC over the raw body, none
   over a re-serialisation, and vpay's `verify_callback` answered `Verified`
   for each, offline ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). Until then
   this said the endpoint "stored" the null.)_
8. **(W)** What prefix does a live key carry?
9. **(W)** Does an `incomplete` payment expire as a `pending` one does?
   _(Its neighbour was measured 2026-10-23: a `pending` payment, initialized
   and never processed, does not expire within an hour; § 10 item 22.)_
10. **(S)** Are answers under `transaction`, as the specification says, or
    under `data`, as some API reference pages show? **Answered 2026-10-21:
    `transaction`.**
11. **(W)** Can a live payment read `complete` having collected less than
    `amount`, and is `amounts.total` the collected amount? (§ 10 item 18)
12. **(S)** Does `GET /payments?search=` find a payment by our reference?
    It decides whether the addressing fix is crash-safe. (§ 10 item 19)
    **Answered 2026-10-21: no**, so the fix carries a residual crash
    window. **Closed 2026-10-23** by
    [ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md),
    without needing a search: the `trx.…` is committed before the prompt.

Also open, and not in the adapter's hands: whether Notch Pay accepts a number
without the `+`. The adapter sends the `+` form the documentation shows.

## Status

**Changed 2026-10-24: Notch Pay's first webhooks, and a parse fix they
forced** ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)). An endpoint the maintainer registered in Notch
Pay's dashboard, at a capture inbox, received four signed payment webhooks
for two sandbox payments. Their `x-notch-signature` is the HMAC-SHA256 of
the raw body under the Hash Key, as RFC-0014 assumed (§ 10 item 7 answered),
and this adapter's `verify_callback` answered `Verified` for all four,
offline. They name the event under `event`, not `type`, and `parse_callback`
refused all four until this change made `vpay_notchpay::wire::Event::name`
read `event` first; tests built from the delivered bodies prove it,
mutation-checked. No webhook has reached a running vpay; whether Notch Pay
needs a `2xx` on its `verification.test` ping (vpay answers `400`) is open.

**Built 2026-10-23: webhook signatures are checked (RFC-0014).**
Stub-proven at the time; since 2026-10-24 also checked offline against four
real deliveries (above). `notchpay` declares
`CallbackCheck::Signature`, and `verify_callback` checks `x-notch-signature`
against the configured Hash Key; a webhook that fails moves nothing and
causes no read, and boot refuses a livemode rail with no secret unless
`callbacks.verify: off`. Proven by the adapter's unit tests, the conformance
suite's `a_forged_callback_is_refused_by_a_rail_that_checks`, and
`provider_callback.rs`'s
`a_webhook_the_rail_did_not_sign_moves_nothing_and_a_signed_one_settles`
against WireMock and a real Postgres, each guard mutation-checked
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-webhook-signatures.md)).
_(This ended "never against a webhook Notch Pay sent" until 2026-10-24.)_

**Changed 2026-10-23, two maintainer decisions on the sandbox evidence of
that day**
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-defaults-and-wrong-network.md)):

- **vpay no longer registers a Notch Pay endpoint unless told to.** With
  `providers[].callbacks.register` unset, the rail is `off`: the adapter
  declares it (`ProviderAdapter::default_callback_registration`), the worker
  logs it at start, and the pass never lists or creates on the account. An
  explicit `ensure` or `check` is honoured, and every other rail keeps
  `ensure`. Proven against WireMock and a real Postgres in
  `callback_registration.rs`
  (`an_unset_register_leaves_a_notch_pay_account_alone`) and in the binary's
  `the_plan_reads_each_rails_setting_else_its_adapters_default`.
- **A number the chosen network does not take is `invalid_payer`.** A
  process `422` whose `errors` name `phone` alone is
  `Rejected { invalid_payer }`; every other `422` is still `provider_error`.
  Proven against WireMock by the conformance case
  `notchpay_a_number_on_the_other_network_is_an_invalid_payer`, whose stub
  answers what the sandbox answered. vpay has not sent that number to Notch
  Pay itself; only the probe has.

**Changed 2026-10-23: the `trx.…` is committed before the prompt**
([ADR-0032](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0032-a-rail-issued-reference-is-committed-before-the-prompt.md)).
Initialize is the port's `prepare` and process is `submit`, with a commit
and the `submit` row between them, on the confirm path and on the
resubmit. A crash before the prompt fails the charge cleanly, and the
`409` stays `NeedsReconciliation` only for a charge a one-call build may
have prompted. Proven against WireMock and a real Postgres in
`worker_recovery.rs` (six cases) and `confirm_rails.rs` (two), each guard
mutation-checked
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-two-step-submit.md)).
**Notch Pay's side was measured the same day, through the probe, not
vpay**
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-sandbox-two-step-and-channels.md)):

- a payment initialized and never processed still read `pending` after an
  hour;
- a process 300 s after its initialize was accepted and read `complete` 5 s
  later;
- the reference sent again answered `409` "Reference already existing", as
  `mapping.rs` expects.

A process 3600 s late was accepted (`202`), but did not complete: the
payment stalled in `processing` (RFC-0012 § 10 item 25). vpay itself has not
run the split against the sandbox.

**Built 2026-10-23: the channel follows the payer's network (RFC-0012 step
8).** Notch Pay is the first rail serving two payment-method types
(`Capabilities::method_types`: `mtn_wallet` and `orange_wallet`), so the
router can choose it for either, and the adapter sends `cm.mtn` or
`cm.orange` from `ChargeRef::method_type`. A charge confirmed by the rail code
`notchpay` carries no type and keeps `cm.mobile`. Proven by
`the_channel_follows_the_payers_method_type_and_else_the_setting` (unit) and
by `confirm_rails.rs`'s
`the_highest_score_wins_a_pin_overrides_it_and_notch_pay_is_told_the_network`,
which reads the channel off the stub's request journal
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-method-type-routing.md)).
**Notch Pay's side was measured the same day, through the probe**
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-notchpay-sandbox-two-step-and-channels.md)):

- all five outcome numbers on `cm.mtn`, and all five Orange numbers on
  `cm.orange`, read what they read on `cm.mobile`, each within about 5 s;
- a number from the other network is refused at `process` with `422`
  ("Invalid CM Mobile Money" / "Invalid CM Orange Money", `errors.phone`).
  The adapter maps that to `invalid_payer` since the same day (the
  maintainer's choice; it was `provider_error`), and the initialized payment
  stays `pending` at Notch Pay.

vpay itself has not sent `cm.mtn` or `cm.orange`. _(This said "Never sent to
Notch Pay's sandbox … unmeasured" until the measurement above, the same
day.)_

**Changed 2026-10-23: an answer only a person can act on escalates at once**
([#313](https://github.com/vaam-apps/vpay/issues/313)). Three answers are
`ProviderError::NeedsReconciliation` (they were `Malformed` or `Config`):

- the short collection, and any `complete` for a sum that is not the
  charge's;
- the `409` for a charge that lost its `trx.…` (since ADR-0032, the same
  day, only when a `submit` row exists: with none, the `409` fails the
  charge as never prompted);
- a charge with no `trx.…` to read by.

The worker makes the charge `unresolved` on the first one, polled hourly and
alerting. Proven against WireMock and a real Postgres in `worker_recovery.rs`;
not run against Notch Pay
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-needs-reconciliation.md)).

**Built 2026-10-20. Its calls were first made through the adapter on
2026-10-21, against Notch Pay's real sandbox (RFC-0012 step 5): one
payment succeeded, one failed, and one that read `complete` for less than its
amount was refused and stayed `pending`**
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-step5.md)). Step 1
the same day, through the probe, had contradicted the adapter's addressing
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-sandbox-run.md)).
The addressing was fixed
([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-trx-reference.md)),
and the fix met Notch Pay in step 5 and worked. Production has never been
called.

_(This paragraph read "Its calls have never been made through the adapter",
and ended "that fix has not met Notch Pay", until 2026-10-21, when step 5
ran.)_

- **Callback registration, built 2026-10-22 (RFC-0013):**
  `src/callbacks.rs`, with its unit tests; WireMock mappings
  `mappings/webhooks.json`, transcribed from the 2026-10-21 sandbox answers;
  and `backends/tests/integration/tests/callback_registration.rs` against a
  real Postgres and that stub (one create, then found; two racing passes, one
  create; `check` never writes). **It has never registered an endpoint with
  a real Notch Pay account** (RFC-0013 delivery step 5). The probe's one
  endpoint, created through the same API on 2026-10-23, delivered nothing,
  and the pass is `off` for this rail unless `register` says otherwise since
  the same day. _(This said it "stored no URL" until 2026-10-24: the listing
  shows `"url": null` for a dashboard endpoint that delivers too.)_
- **Built and tested in process:** the adapter (`vpay-adapter-notchpay`, its
  unit tests in `src/tests.rs` and `src/mapping.rs`); the boot rules
  (`vpay-config`, the `notchpay` tests in `config.rs`); the port's
  `accepted_exposure` and its forward through `Measured`; the boot warning
  (`vpay-api`'s `boot.rs`); the client's per-request deadline.
- **Proven against WireMock:** the shared conformance suite's
  `RailUnderTest::NotchPay` row, against
  `backends/tests/conformance/wiremock/notchpay/mappings/`. Since 2026-10-21
  the stub answers in the shape Notch Pay's sandbox did: paths by
  `trx.test_…`, our reference as `trxref`, no `id`, an `amounts.total`. It
  proves the adapter against that stub, and nothing about Notch Pay.
- **Step 5 done 2026-10-21**, on the maintainer's MacBook (not a cloud
  session, and no `--ca-bundle`), from `master` at `865420b`, which holds
  the `trx.…` addressing fix: `vpay-server`, `vpay-worker` and Postgres 16 on
  the `notchpay-sandbox` profile, `livemode=false`, test keys, on the
  maintainer's approval in that session, which named the numbers, the amounts
  and every call. Three payments on `cm.mobile`, XAF
  ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-notchpay-step5.md)):
  - `+237670000000`, 210 XAF: charge and intent `succeeded` on the worker's
    second read, about 15 s after create. `provider_txn_id` is
    `trx.test_…`, Notch Pay's `reference`, because the answer carries no
    `id`. Event `payment_intent.succeeded`; one balanced ledger transaction,
    debit `payer_clearing` and credit `merchant_payable`, 210 XAF.
  - `+237670000002`, 220 XAF: charge `failed` (`failure_raw` `failed`),
    `failure_code` `provider_error`, intent `requires_payment_method`, event
    `payment_intent.payment_failed`, on the worker's second read.
  - `+237670000001`, 230 XAF ("insufficient funds"): read `complete` with
    `amounts.total` short of the charge's amount. Its first read (about
    0.5 s after submit) answered `pending`; each of the next eleven was
    refused as `Malformed`, with the worker's WARN each time. At 15 minutes the charge was still `pending` and the
    intent `processing`, with no event and no ledger entry. By the code at
    the time it reached `unresolved` only at the 24 h horizon
    (`escalate_to_unresolved`); that was not observed. Since 2026-10-23 the
    same read escalates it on its first occurrence (#313).
  - Every charge held `provider_ref_extra.notchpay_reference`
    (`trx.test_…`) after submit, and every read by it was answered. vpay sent
    3 submits and 16 reads. The ADR-0031 `WARN` was logged at boot by the
    server and the worker. No key appeared in either log.
- **Runbook B3b done 2026-10-22**, on the maintainer's MacBook, the same
  way as step 5 and on its approval rule. The binary was built from `master`
  at `e7406dd`, whose code is `master` at `760fbb9`'s but for the version
  string. It ran the three outcome numbers step 5 had not
  ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-22-notchpay-b3b.md)):
  - `+237670000003` (MTN timeout), 240 XAF: read `expired`, charge `failed`,
    `failure_code` `payer_timeout`, intent `requires_payment_method`, event
    `payment_intent.payment_failed`.
  - `+237670000004` (MTN canceled by user), 250 XAF: read `canceled`, charge
    `failed`, `failure_code` `payer_declined`, intent
    `requires_payment_method`, event `payment_intent.payment_failed`.
  - `+237690000000` (Orange success), 260 XAF: charge and intent
    `succeeded`, `provider_txn_id` the `trx.test_…` reference, event
    `payment_intent.succeeded`, one balanced 260 XAF ledger transaction.
  - Each answered `pending` to the read right after submit and its terminal
    status to the next, ten seconds later: 11 to 12 s from create. vpay sent
    3 submits and 6 reads, and no read after a charge was terminal. Every
    charge held `notchpay_reference` `trx.test_…` after submit. No key
    appeared in either log. Nothing differed from the mapping, and no code
    changed.
- **Two observations from step 5, neither an adapter defect.** The first is
  fixed. In step 5 the `provider_requests` rows for the 11 refused reads
  recorded "no answer" (`status_code` and `responded_at` empty) although
  Notch Pay answered each one, because the worker recorded every
  `ProviderError` that way. Since
  [#314](https://github.com/vaam-apps/vpay/pull/314) (`6d9dfbf`, 2026-10-21) a
  refused status read is recorded as answered, `status_code` 0 with its
  `error_kind`; a refused submit still stays unresolved
  ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-21-provider-requests-refused-answers.md)).
  The second is fixed too, since 2026-10-23
  ([#313](https://github.com/vaam-apps/vpay/issues/313), the maintainer's
  "Go with option 1 on #313, build it"): the short collection is
  `NeedsReconciliation`, and the worker escalates the charge to `unresolved`,
  hourly and alerting, on the first read that says so, against a WireMock
  Notch Pay and a real Postgres
  ([verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-needs-reconciliation.md)).
  Before it, the adapter's "needs an operator" message woke nobody for 24 h,
  because the worker retried a `Malformed` on the ladder with a `WARN` until
  the horizon. _(This bullet was headed "neither an adapter defect, and no
  change made", and described the first observation in the present tense,
  until 2026-10-22; #314 had already changed it. It called the second
  "unchanged … a design question for the maintainer" until 2026-10-23.)_
- **Step 1 done 2026-10-21** from a cloud session, with the probe's
  cloud-only `--ca-bundle`, on the maintainer's approval in that session:
  items 3, 4, 5 and 15 answered; 2, 13 and 16 contradicted; 7 and 11 not
  measured. Fixed on that evidence: the `amounts.total` check, `canceled` as
  `payer_declined`, `reference` as `provider_txn_id`, and then item 2 (the
  adapter addresses process and read by Notch Pay's `trx.…`). Three webhook
  endpoints the probe created could not be deleted (`DELETE` answered
  `404`); the maintainer deleted them by hand.
- **Before step 5 ran (2026-10-20, kept as it was written).** RFC-0012
  delivery step 5 (the first test-mode call through the adapter) was the
  first time the item 2 fix would meet Notch Pay. No test-mode key was
  available when the adapter landed. A session later on 2026-10-20 had the
  keys and **still made no request**: its permission policy refused the
  calls, and its egress re-terminates TLS, which vpay's vendored-roots client
  rightly rejects. It did measure one thing: the real test keys carry `test.`,
  not `test_`, and the boot rule is corrected for it
  ([status/verification/2026-10-20-notchpay-sandbox.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-20-notchpay-sandbox.md)).
  On the maintainer's decision the same day, both steps run on a real
  machine from [runbooks/notchpay-sandbox-test.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/notchpay-sandbox-test.md)
  (a probe, `vpay-notchpay --example sandbox_probe`, and the
  `notchpay-sandbox` profile). Step 1 later ran from a cloud session (above),
  and step 5 on the maintainer's machine (above). Step 1 is evidence about
  Notch Pay, not about the adapter; step 5's dated page is what moved the
  Collect and Status read cells of
  [status/providers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/providers.md) from "stub-only" to "proven;
  sandbox 2026-10-21". _(This bullet was headed "Not done" and ended "until a
  dated verification page records step 5, the Collect and Status read cells
  of status/providers.md say "stub-only", never "sandbox" or "proven"" until
  2026-10-21.)_
- **Not done**, after step 5 and B3b: no webhook has reached a running vpay
  (the four of 2026-10-24 went to a capture endpoint and were checked
  offline, [verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-24-notchpay-dashboard-webhooks.md)), so RFC-0012 § 10 item 17 stays open and
  vpay's route has never answered a real one; Notch
  Pay's production was never called and no live key was used, so item 8 (a
  live key's prefix) stays a written question; no refund
  (`notchpay::refund` is still a token; the sandbox answered `403` to the
  probe's `POST /refunds` on 2026-10-22); Orange's failure path through
  vpay (~~for which Notch Pay documents no test number~~: the testing page
  gives the five suffixes for each operator, and the probe ran Orange's four
  failure-side numbers on `cm.orange` on 2026-10-23); how a real unanswered prompt ends, and
  how long it takes, which a test number cannot show; a real short collection
  reaching `unresolved`, which since 2026-10-23 happens on its first read and
  has been proven against WireMock only (the 24 h escalation step 5 would have
  waited for was never observed either: the stack was torn down at 15
  minutes); and the `amounts.total` value Notch Pay returned
  for `…000001` was not captured (vpay logs no response body, and no extra
  read was made). _(This bullet listed "Orange (`+23769…`), timeout
  (`…000003`) and canceled (`…000004`) were not run through vpay, and step
  1's probe is their only run (runbook B3b is written for them)" until
  2026-10-22, when B3b ran them.)_
- **Declared gaps:** `notchpay::refund` (token); model B, Sync, `X-Sync` (not
  offered); `cm.mtn` / `cm.orange` against the real sandbox (built against
  the stub on 2026-10-23, step 8); the signature check against a webhook
  Notch Pay really sent (RFC-0012 § 10 item 7).
  _(Until 2026-10-23 it named "webhook signature verification (RFC-0014, a
  draft)", built that day. This list ended "retiring a superseded or duplicate webhook endpoint (no
  working `DELETE`)" until 2026-10-23, when the maintainer decided it is "an
  operator's task only, not code": vpay logs each such endpoint by id at
  `warn`, and an operator deletes it in Notch Pay's dashboard (§ "Registering
  the endpoint"). Before that the last item was "vpay registering its own
  webhook (RFC-0013)", until 2026-10-22.)_
- **Not wired into any running stack.** `config/application.yml` carries the
  `notchpay` block **commented out**, pointed at the `wiremock-notchpay`
  compose service. Uncommented, even with `enabled: false`, it would make
  two more non-blank secrets mandatory for every deployment of the image,
  because boot checks every configured rail. No e2e or demo walk touches it,
  and `examples/shop` shows no test numbers for it. What boots a Notch Pay
  configuration end to end is `vpay-server`'s
  `a_notchpay_rail_is_warned_about_at_boot_and_its_keys_are_never_printed`,
  which runs the real binary on `tests/fixtures/notchpay-config.yml` and
  reads the warning off its output.

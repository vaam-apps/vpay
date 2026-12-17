# `examples/shop` — a merchant site that pays through vpay

A five-product shop, in Next.js, that integrates vpay the way a real merchant
would: the **server** holds the credentials and creates the PaymentIntent and
the Checkout Session; the **browser** either goes to vpay's hosted page or
frames it; and the order is marked paid by a **signature-verified webhook**,
never by the payer coming back.

It exists because Step 9's D11 says the end-to-end demo should be a merchant
site rather than a script — the demo then proves what a merchant actually
builds.

> Nothing here ships and no money moves. The rails behind vpay in the demo
> stack are WireMock stubs. Do not deploy.

## What it does

| Page                     | What it is                                                                              |
| ------------------------ | --------------------------------------------------------------------------------------- |
| `/`                      | The catalogue. Five seeded products, priced in XAF.                                     |
| `/cart`                  | The cart. `localStorage`, no accounts (D13).                                            |
| `/checkout`              | An optional e-mail, a choice of surface, and the test-number panel.                     |
| `/orders/{id}`           | The order, **read from this shop's database only**, with what to do about a failed one. |
| `/orders/{id}/return`    | `success_url`. "We are confirming your payment", polling every 2 s.                     |
| `/orders/{id}/cancelled` | `cancel_url`. Writes nothing; the order stays open, and offers to cancel the intent.    |
| `/orders/{id}/embedded`  | The same unpaid order, paid inside an iframe.                                           |
| `POST /api/vpay/webhook` | vpay's deliveries. The only thing that moves an order out of `unpaid`.                  |
| `GET /healthz`           | Liveness. Touches neither Postgres nor vpay.                                            |

### The test numbers

Nothing below is a real subscriber's phone number, but every one of them is a
real, valid Cameroon mobile number as far as a phone-number parser is
concerned — they are documentation MSISDNs, and they mean something only
because the demo stack's WireMock rail stubs are _configured_ to answer
particular things for them
(`backends/tests/conformance/wiremock/mtn/mappings/demo-outcomes.json` and
its Orange counterpart). **There is no branch on any of these values in
vpay, in this shop, or in either adapter.** Against a real rail they do
nothing at all.

**Moved off the `2376000000xx` block on 2026-09-17** ([issue
#189](https://github.com/vaam-apps/vpay/issues/189)). That block used prefix
`60`, which is not a Cameroon mobile prefix under any real numbering plan,
and it worked only because nothing checked it. [Issue
#186](https://github.com/vaam-apps/vpay/issues/186) added server-side phone
validation (`vpay_api::v1::payer_fields::resolve_payer_fields`), so a real
confirm carrying one of those numbers now gets vpay's own `400` before the
rail is ever asked — which defeats the point of a demo number. Every number
below now falls in a real CM mobile block (`67x` for MTN, `69x` for Orange),
keeping its old suffix (`101`, `102`, `103`, `400`, `503`) so the table
reads the same way it always did.

`src/lib/test-numbers.ts` holds the same table, and
`src/lib/test-numbers.test.ts` fails if this document and that module
disagree in either direction — so the panel on `/checkout` and the table here
cannot drift.

#### MTN MoMo (`mtn_momo`)

Typed on **vpay's** checkout page: MTN is a push rail, so vpay prompts the
handset.

| Number         | What happens                                                                  | Order    | vpay code              | The rail said                   |
| -------------- | ----------------------------------------------------------------------------- | -------- | ---------------------- | ------------------------------- |
| `237670000000` | Pays. Any number not listed below does the same.                              | `paid`   | —                      | `SUCCESSFUL`                    |
| `237670000101` | Declined — the wallet has too little money                                    | `failed` | `insufficient_funds`   | `NOT_ENOUGH_FUNDS`              |
| `237670000102` | The prompt expires — nobody enters the PIN                                    | `failed` | `payer_timeout`        | `COULD_NOT_PERFORM_TRANSACTION` |
| `237670000103` | Refused on the handset — the payer said no                                    | `failed` | `payer_declined`       | `PAYMENT_NOT_APPROVED`          |
| `237670000400` | Refused at submit — the rail has no such account, before any charge is polled | `failed` | `invalid_payer`        | `PAYER_NOT_FOUND (HTTP 400)`    |
| `237670000503` | The rail is unavailable                                                       | `failed` | `provider_unavailable` | `SERVICE_UNAVAILABLE`           |

> **`237670000400` reaches `failed` through a different path from the other
> four, and it did not reach it at all until 2026-09-10.** MTN refuses this
> MSISDN on the **submit**, before any charge is polled, so vpay commits the
> failure through `vpay_api::v1::payment_intents::persist_decline` rather
> than through the worker's settlement. That path emitted nothing until
> [issue #57](https://github.com/vaam-apps/vpay/issues/57): the charge and
> `last_payment_error` were written, no event was, and a shop that settles
> only from webhooks — this one — left the order `unpaid` for ever, with
> "Try again" not offered because nothing had told it there was anything to
> retry. This paragraph said exactly that, and it was true when it was
> written.
>
> `persist_decline` now writes one `payment_intent.payment_failed` in that
> same transaction — the **same type** the poll path emits, because to a
> buyer it is the same thing happening — so the order becomes `failed`,
> `last_payment_error.code` is `invalid_payer`, and "Try again" is offered on
> exactly the rule the other four use (`FailureCode::payer_actionable`). Not
> one line of this shop changed. **Watched happen in a real browser** since
> 2026-09-10 — `a decline at submit reaches the shop as \`failed\`, through
> the webhook`in`frontends/tests/e2e/cypress/e2e/shop-embedded.cy.ts`types
this number on vpay's page and polls this shop's own`orders.get`until the
row moves. Pinned by`a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read`in`backends/tests/integration`, whose event assertion was inverted from "the
`events` table stays empty" to an exact one-element list — the mutation it
> is armed against is the insert being dropped again.

**`237670000103` (`237600000103` before [issue
#189](https://github.com/vaam-apps/vpay/issues/189)) is new on 2026-09-10, and
it closes the one gap this table used to describe.** Until then this
paragraph said that no number produced
`payer_declined`, that MTN documented no reason for a payer who answered the
prompt and refused it, and that `FailureCode::PayerDeclined` was "produced by
no adapter in this repository". The last of those was true. The middle one
was not: MTN publishes `PAYMENT_NOT_APPROVED` and `APPROVAL_REJECTED` in the
`ErrorReason.code` enum of the Collection API's OpenAPI components document,
and this repository's nine-row table had simply never been compared against
the seventeen codes MTN lists ([issue
#59](https://github.com/vaam-apps/vpay/issues/59)). A true statement about
our adapter had been written as a statement about the rail.

**MTN now reaches all eleven of the core's codes**
(`vpay_adapter_mtn_momo::PRODUCED_FAILURE_CODES`), so this rail lists no
outcome it cannot express. The five numbers above are the ones worth walking
a demo through, not the whole vocabulary; the full per-rail table is in
[`docs/flows/failures.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/failures.md).

#### Orange Money (`orange_money`)

Typed on **the rail's own** payment page, after vpay redirects you: Orange is
a redirect rail, so vpay never sees the number.

> **These work from a browser, and did not until 2026-09-10.** The rail's
> page gives a payer a bounded window and this table is what you will see
> inside it. Measured on the demo stack on 2026-09-06, before the fix: vpay's
> confirm handler enqueues the first status query at `now()` — `poll_delay(0)`
> is the delay before the **second** attempt, not the first — and the worker's
> idle sleep is one second, so the stub's catch-all `SUCCESS` settled the
> charge long before a payer could reach the form. A run that typed
> `237600000400` came back **paid**: the submit was at T, the first
> `transactionstatus` at T+449 ms, and the form submission at T+12 s.
> ([vpay issue #58](https://github.com/vaam-apps/vpay/issues/58).)
>
> What closed it is in the **stub**, not in vpay: nothing in the confirm
> handler or the poll ladder moved, because an immediate first poll is a
> deliberate property (`docs/flows/crash-safety.md` — a charge is asked about
> as soon as it exists) and slowing it to make a demo comfortable is the class
> of change ADR-0003 exists to refuse. Instead
> `backends/tests/conformance/wiremock/orange/mappings/stub-hosted-page.json`
> answers `PENDING`:
>
> - **once, unconditionally**, from the moment the charge is submitted — which
>   is what makes the rest deterministic rather than a race the browser
>   usually wins, and is the one thing this costs every Orange charge (a rung
>   of the ladder, ten seconds);
> - **four more times** once a payer has actually loaded the page, which on
>   `vpay_worker::poll_delay`'s rungs is about 105 seconds of thinking time,
>   after which the page **expires** and the order is `failed` with
>   `payer_timeout`.
>
> Clicking **Pay** or **Cancel** on the rail's page ends the window at once —
> both now go through the stub, which is how it learns you acted. Cancel is
> `EXPIRED` too, because Orange documents no `CANCELLED` and this repository
> will not invent one.
>
> MTN's numbers are unaffected by any of it: a push rail takes the number in
> the merchant's own submit, so there was never a window to lose.
>
> **One payment at a time, and it is not a style note.** The payer's state
> machine is a single WireMock scenario on a single container, and WireMock
> scenarios cannot be keyed on a payment. Measured 2026-09-10 with two Orange
> charges in flight: the second never gets its `PENDING` rung, because the
> first consumed it; and a payer clicking **Pay** or **Cancel** on one charge's
> page decides _whichever charge asks the rail next_ — including a charge these
> numbers promise will fail. Since 2026-11-17 (issue #106) a click no longer
> decides a charge whose _amount_ the demo steers (`5001`, `5002`): those
> answers outrank every payer action. A charge steered by a number typed on its
> own page is still exposed. Nothing here drives two at once, so you will not
> meet it by following this README; two browser tabs on two orders will.

| Number         | What happens                                     | Order    | vpay code        | The rail said |
| -------------- | ------------------------------------------------ | -------- | ---------------- | ------------- |
| `237690000000` | Pays. Any number not listed below does the same. | `paid`   | —                | `SUCCESS`     |
| `237690000102` | The payment window expires                       | `failed` | `payer_timeout`  | `EXPIRED`     |
| `237690000400` | Refused, with no reason the rail will name       | `failed` | `provider_error` | `FAILED`      |

Four outcomes this rail **cannot** express, stated rather than faked:

- `payer_declined` — clicking **Cancel** on Orange's page ends the payment,
  but what the rail reports is `EXPIRED`, so it arrives as `payer_timeout`
  exactly as an abandoned page does. Orange documents five statuses and
  `CANCELLED` is not one, so "said no" and "never answered" are a distinction
  this rail does not make and this repository will not invent.
  `237670000103` on MTN is where you see `payer_declined`.
- `insufficient_funds` — Orange's documented statuses are `INITIATED`,
  `PENDING`, `SUCCESS`, `EXPIRED` and `FAILED`, and it documents no
  sub-reason for `FAILED`. A stub answering `NOT_ENOUGH_FUNDS` would be this
  repository inventing a rail vocabulary.
- `invalid_payer` — the number never reaches vpay on a redirect rail; the
  payer types it on Orange's page, after the charge was submitted.
- `provider_unavailable` — a rail that cannot answer is a _transport_ failure
  on Orange, not a status, and the poll ladder retries it for hours rather
  than failing the charge. Right, and not something a demo can show in a
  minute.

**`cancelled` is reachable from no number at all, and never was — it is not a
rail outcome.** Clicking "cancel" on the rail's page ends the payment, but
what the rail then reports is `EXPIRED`, so the order becomes **`failed`**
with `payer_timeout`, exactly as the `237690000102` row does. (Until
2026-09-10 it did not even do that: the Cancel link went straight back to the
merchant, the stub never learned the payer had clicked it, and the charge
settled `paid` anyway.) The order becomes `cancelled` when the _shop_ cancels
its PaymentIntent — the button on the order page — and vpay delivers
`payment_intent.canceled`, which since 2026-09-10 it does. See the note under
"Failure outcomes" above.

#### Notch Pay: no test numbers, on purpose

`notchpay` (RFC-0012, 2026-10-20) is a third rail vpay links, and this shop
has no table for it. No stack this repository starts enables it:
`config/application.yml` carries its block commented out, so a payer of this
shop is never offered it, and a table here would promise outcomes nobody can
reach. Its WireMock stub (`wiremock-notchpay`) steers by **charge reference**
for the conformance suite, not by phone number, so even an enabled stack
would settle every number the same way. Notch Pay's real sandbox steers by
the number's last digits (`…000000` success to `…000004` canceled), and
nothing in this repository has called it. The shop itself needs no change to
offer it: `SHOP_PAYMENT_METHOD_TYPES=notchpay` works against a deployment that
enables the rail. Read
[adapter-notchpay.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/adapter-notchpay.md) § "Production
risks" before doing that with real keys.

## Running it

The supported path is the demo stack: `cargo xtask demo` brings up vpay, the rail
stubs, the checkout app and this shop, and
`docs/plans/step9-notes/lane-7.md` has the "buy a product" runbook.

Standalone, against a vpay you are already running:

```bash
cp examples/shop/.env.example examples/shop/.env   # then edit it
docker run --rm -d -p 5432:5432 -e POSTGRES_PASSWORD=shop postgres:16-alpine
pnpm --filter @vpay-examples/shop exec zen migrate deploy
pnpm --filter @vpay-examples/shop dev
```

`zen migrate deploy` both creates the tables and seeds the catalogue: the
catalogue is a data migration, not a seed script, so there is nothing else to
remember to run.

### `VPAY_AUDIENCE`, and why it exists

`VPAY_API_URL` is where this server sends its requests. The audience is a
different fact: it is **vpay's configured name for itself**
(`deployment.public_base_url`), every signed request is addressed to it, and
the signature binds it. A server that was configured with another name refuses
the request with the coarse unsigned `401`, the same answer as for an
unregistered key.

They coincide for a shop on the public internet, which is why the variable is
optional. They do not coincide in the demo stack:

| Variable        | The demo stack's value, and what it names                         |
| --------------- | ----------------------------------------------------------------- |
| `VPAY_API_URL`  | `http://vpay-server:8080` — vpay as **this container** reaches it |
| `VPAY_AUDIENCE` | `http://localhost:8080` — vpay as **vpay** names itself           |

Leave it unset there and every request is refused, with the key, the signature
and the `client_id` all correct and nothing in the response pointing at the
audience. `compose.e2e.yml` and `compose.demo.yml` set it on `vpay-shop` for
exactly this reason.

## More

The guide for people is at
[vpay-oss.vaam.store](https://vpay-oss.vaam.store).

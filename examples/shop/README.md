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

## The three rules this example is built to demonstrate

**1. The server prices the order.** `orders.create` takes product ids and
quantities. There is no price field on the wire, so there is no price for a
browser to tamper with; the total is summed from the catalogue in integer
minor units (docs/flows/money.md — XAF is zero-decimal, so `12000` is 12,000
FCFA).

**2. The idempotency key is derived from the order id**, not random:
`shop-order-{id}-intent`, `shop-order-{id}-session-hosted`,
`shop-order-{id}-session-embedded`. Every retry of the same order therefore
sends the same key, and the order row is written first precisely so a stable
key exists before the first call. It does **not** deduplicate two separate
checkout submissions — those are two orders with two ids, and vpay is right
to create two intents for them.

**3. Only the webhook marks an order paid.** The return page displays the
`session_id` vpay substituted into `success_url` and takes no decision from
it. `POST /api/vpay/webhook` verifies the `Vpay-Signature` header with
`@vaam-apps/vpay-sdk`'s `verifyWebhook`, dedupes on vpay's event id in `webhook_events`,
and answers 2xx **after** the write.

## The three ways to integrate, and how this shop picks one

**The integration mode is the developer's configuration**, not a thing a
payer chooses. `SHOP_CHECKOUT_MODE` is `hosted`, `popup` or `embedded`, it
defaults to `hosted`, and a real merchant sets it once and never shows a
switch. This shop shows one anyway — on `/checkout`, starting on the
configured value — because an example that could only demonstrate the mode
its environment file happened to name would be demonstrating a third of
itself.

| Mode       | What the payer sees                          | What the shop's server does                                                          |
| ---------- | -------------------------------------------- | ------------------------------------------------------------------------------------ |
| `hosted`   | The tab goes to vpay's page and comes back   | One **hosted** session; the browser follows `session.url`                            |
| `popup`    | vpay's page in a window this shop opened     | The **same** hosted session; the browser opens `session.url` in a popup              |
| `embedded` | vpay's page in an iframe on this shop's page | No session yet — one **embedded** session, minted when the frame asks for its secret |

`hosted` and `popup` send an **identical** `POST /v1/checkout/sessions`, so
they share an `Idempotency-Key` (`shop-order-{id}-session-hosted`). That is
deliberate: a payer whose popup is blocked falls back to a redirect and gets
the session they already had, rather than a second one.

### The popup, and the two messages that can complete it

A popup is not a frame. Inside one `window.parent === window`, so the popup
loads the **hosted** page, and vpay's checkout page talks to `window.opener`
instead of a framer. Two messages can tell this shop the payer is finished,
and `@vaam-apps/vpay-stripe-js`'s `openCheckoutPopup` takes whichever arrives
first, **once per checkout session** (issue #65):

1. **vpay's own page** posts `vpay:complete` to the opener when the outcome
   appears. The SDK accepts it from the origin of `checkoutBaseUrl`
   (`VPAY_CHECKOUT_URL`, which `CheckoutForm` passes to `loadStripe`) and
   from the popup it opened. This is the primary channel.
2. **This shop's `success_url`** — `/orders/{id}/return`, running _inside_
   the popup when vpay's page could not pin its opener and navigated there
   instead — calls `notifyCheckoutOpener`, which posts the same message from
   this shop's origin. This is the fallback.

Either way the **opener** then closes the popup, on a message it accepted
from the window it opened.

**Why this shop sets `Referrer-Policy`.** vpay's page decides whether it may
post to the opener by matching `document.referrer` against this merchant's
registered `checkout_origins`, and stays silent when there is no referrer.
A shop served with `Referrer-Policy: no-referrer` (or `same-origin`) would
therefore lose the primary channel **without any error**: the popup still
completes, through the fallback, so nothing looks broken. `next.config.ts`
serves `strict-origin-when-cross-origin` on every route — it sends vpay this
shop's origin and never a path — and `src/referrer-policy.test.ts` fails if
it is removed, narrowed to one route, or replaced by a policy that strips the
origin. It is also the browsers' default; it is set explicitly because a
proxy or header middleware in front of a shop is the usual way a stricter
one arrives. An `https` shop opening an `http` checkout sends no referrer
under it, so do not mix the two.

`notifyCheckoutOpener` answers `false` and does nothing when there is no
opener, which is what a payer who came back by an ordinary redirect has — so
one return page serves all three surfaces with no branch on a query
parameter. It is called with `close: false` for the other half of that
property, which is easy to miss: **"has an opener" is not the same as "is a
vpay popup."** A tab this shop was opened into by somebody else's
`window.open` has one too, and a payer checking out from it by an ordinary
redirect reaches this same page — the default `close: true` would have closed
their tab. The message itself is harmless there: it is pinned to
`targetOrigin`, so a third-party opener never receives it.

Two things the shop does _not_ treat as authority: the completion message
(it navigates to the return page, which polls the shop's database) and the
popup being closed (`onCancel` sends the buyer to the order, because the
charge may still settle).

The window is opened **before** `orders.create` is awaited, because
`window.open` only succeeds inside the click that triggered it. A browser
that refuses it raises `CheckoutPopupBlockedError`, and the shop then creates
the order in `hosted` mode and navigates — a fallback no browser blocks. It
creates the order _at that point_ rather than in advance: a refused window is
refused before this shop's server has been asked for anything, so creating
one eagerly would leave an unpayable row behind every time the popup worked.

## Failure outcomes, and the numbers that reach them

A demo that can only show a payment working is showing the easy half. Every
outcome below is reachable from this shop, on the demo stack, by paying with
a documented fake number — and what the shop does about each is the point.
**Every outcome in the table below is now reachable**, which it was not until
2026-09-10: `cancelled` and MTN's invalid-payer number (`237600000400` at the
time, moved to `237670000400` by [issue
#189](https://github.com/vaam-apps/vpay/issues/189)) were both unreachable
because vpay emitted no event for either transition
([issue #57](https://github.com/vaam-apps/vpay/issues/57)). Both now emit, in
the transaction of the transition they describe, and this shop settles both
from the signed event exactly as it always settled the others — no code in
this example changed.

| The buyer sees                            | The order becomes | Where it comes from                                                            |
| ----------------------------------------- | ----------------- | ------------------------------------------------------------------------------ |
| A sentence written for the outcome        | `failed`          | `payment_intent.payment_failed`, and `last_payment_error.code` on it           |
| "Try again" — for a payer-actionable code | a **new** order   | `orders.retry`: one charge per intent, forever                                 |
| Nothing, and the order stays open         | `unpaid`          | The payer clicked "cancel" on the rail's page — a navigation                   |
| "Cancel this payment"                     | `cancelled`       | `orders.cancel` → the intent is `canceled` at vpay → `payment_intent.canceled` |

> **`cancelled` became reachable on 2026-09-10, and the change was entirely
> vpay's.** This paragraph said the opposite until then, and the measurement
> behind it was right at the time: "Cancel this payment" reached
> `POST /v1/payment_intents/{id}/cancel`, the intent really did become
> `canceled`, and the `events` table gained nothing during the run — so the
> order stayed `unpaid` for ever. vpay now writes one `payment_intent.canceled`
> inside the cancel's own transaction, the fan-out delivers it like every
> other type, and `SETTLING_EVENTS` in `src/server/webhook.ts` — which has
> mapped that type to `cancelled` since it was written — does the rest.
>
> Watched happen in a real browser since 2026-09-10: `the shop cancels the
intent and the order reaches \`cancelled\`, through the webhook`in`frontends/tests/e2e/cypress/e2e/shop-embedded.cy.ts`presses this button
and polls`orders.get` until the row moves.
>
> What this shop still will **not** do is write `cancelled` locally from its
> own request. That would be it deciding a settled status from something other
> than a signed event, which is the one thing the whole example exists to
> argue against, and it is why the button's code did not have to change when
> the event arrived.

The buyer-facing sentences live in `src/lib/failures.ts`, keyed on **vpay's**
closed `FailureCode` vocabulary (`docs/flows/failures.md`) rather than on
anything a rail said. That is the whole reason that vocabulary exists: one
message per outcome, not one per rail, and a rail added tomorrow reuses them.
`retryable` in that table is `FailureCode::payer_actionable` transcribed row
for row — a shop that offered "try again" after `invalid_payee` would be
inviting a buyer to fail identically a second time.

The order's `failure_code` and `failure_message` are written **by the webhook
handler and by nothing else**, in the same statement as the status, and only
on the write that moves it. A `paid` order that later receives a
`payment_intent.payment_failed` records the delivery and keeps both its
status and its empty failure columns.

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
[adapter-notchpay.md](../../docs/flows/adapter-notchpay.md) § "Production
risks" before doing that with real keys.

### Which rail can pay for what

Both test-number tables above are reachable from `just demo`, and that is a
property of the demo's **configuration** rather than a coincidence:
`just gen-demo-keys` writes a `providers:` block into
`.e2e/application-demo.yml` that puts `mtn_momo` on `currency: XAF`, and then
checks that it did. It has to. The catalogue is priced in XAF, and
`POST /v1/payment_intents/{id}/confirm` refuses a rail whose profile currency
is not the intent's — `vpay_api::v1::payment_intents::currencies_agree`.

Against `config/application.yml` **unmodified**, `mtn_momo` settles EUR —
MTN's real sandbox rejects XAF, and that file says so where it sets it — so
an XAF order there can only be paid on Orange, and a payer offered MTN would
be sent all the way to vpay's page for a `400` at the last step.

`SHOP_PAYMENT_METHOD_TYPES` is what a deployment says that with, and since
this change it takes a **per-currency** map as well as a plain list:

```sh
SHOP_PAYMENT_METHOD_TYPES=orange_money                    # one list, every currency
SHOP_PAYMENT_METHOD_TYPES=xaf:orange_money;eur:mtn_momo   # per currency
```

The rails are resolved against the **order's** currency at create time rather
than copied onto every intent, and a currency with no rails configured is a
refusal naming it — raised _before_ the order row is written, so the shop is
never left holding an order nothing can pay. Configuration either way, never
a code branch (ADR-0003), and no table of rail currencies for this shop to
keep in step with vpay's.

## Running it

The supported path is the demo stack: `just demo` brings up vpay, the rail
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

## The stack, and why each piece is here

| Piece                                              | Version    | Why                                                                                                |
| -------------------------------------------------- | ---------- | -------------------------------------------------------------------------------------------------- |
| Next.js (App Router)                               | 16.4.6     | D11. `output: 'standalone'` for the image.                                                         |
| tRPC                                               | 11.18.0    | D11. Server-side callers for pages, one HTTP client for the browser.                               |
| ZenStack                                           | 3.9.3      | D11. `zenstack/schema.zmodel` is the source of truth; `PolicyPlugin` enforces its `@@allow` rules. |
| `pg`                                               | 8.x        | ZenStack 3's Postgres driver. v3 has its own ORM — Prisma is not in the request path.              |
| Prisma                                             | (indirect) | Migrations only, through `@zenstackhq/cli`. Never imported by this package.                        |
| Zod                                                | 4.5.4      | tRPC input validation.                                                                             |
| `@vaam-apps/vpay-sdk`, `@vaam-apps/vpay-stripe-js` | workspace  | The merchant SDK and the browser SDK.                                                              |

**ZenStack 2 → 3, on 2026-09-06, and what it actually changed.** v3 is a
rewrite: it replaced Prisma at runtime with its own ORM over Kysely, so
`@prisma/client` and `@zenstackhq/runtime` are gone from this package and
`pg` is here instead. The **query surface is unchanged** — v3's ORM is
Prisma-API-compatible, which is why `zenstack-store.ts` reads as it did — and
so is the ZModel: the `@@allow` rules were not touched. What did change:

- `enhance(new PrismaClient())` became `new ZenStackClient(schema, {dialect})`
  `.$use(new PolicyPlugin())`. The policies are a plugin now, and a client
  without it enforces nothing — which is why `policies.test.ts` asserts the
  plugin is installed.
- The schema moved to `zenstack/schema.zmodel` (the v3 CLI's default) and
  `zen generate` writes `zenstack/{schema,models,input}.ts` there. Those are
  **generated, not committed** — the repository's `.gitignore` says why —
  where `prisma/schema.prisma` used to be committed because the container's
  entrypoint read it. It no longer does.
- `prisma migrate deploy` became `zen migrate deploy`, and the migrations
  moved with it to `zenstack/migrations/`. Prisma Migrate is still what
  applies the SQL; v3 derives a Prisma schema from the zmodel on the fly and
  drives it. **The migration files themselves were not rewritten** — the same
  three `migration.sql` files, moved.
- **Two things got worse, and they are recorded rather than smoothed over.**
  A denied _bulk_ write no longer throws: `product.deleteMany({})` resolves
  `{count: 0}` where v2 threw, so the effect is the same and the shape is
  not. And the policy decision now needs a database, so the refusals this
  package used to prove offline are no longer proven by anything that runs in
  CI. Both are measured, and both are in `policies.test.ts`'s header with the
  numbers.

The v2 note this replaces — "Prisma 6, not 7, because ZenStack 2.22.3 emits a
`datasource` with `url = env(...)` which Prisma 7 rejects (`P1012`), and
ZenStack 3 is still beta on npm" — is **retracted, dated 2026-09-06**: v3 is
not beta any more (`@zenstackhq/orm@3.9.3` is `latest`; it is
`@zenstackhq/runtime` that stopped at `3.0.0-beta.13`, because the package was
renamed), and Prisma's version no longer constrains this package because
nothing here imports it.

**Four `pnpm.overrides` came with this package**, all for advisories no
version bump clears: `@prisma/config>deepmerge-ts` (GHSA-ggr8-5vv4-36mx,
high) and three `lodash` entries under chevrotain. Both survive the v3
upgrade and for the same reasons, though the paths changed: `@prisma/config`
now arrives through `@zenstackhq/cli`'s own Prisma dependency rather than
through `@prisma/client`, so it is a _build_-time path and no longer a
production one; and chevrotain still arrives under `langium`, which
`@zenstackhq/language` uses. The root `package.json` carries the dated
justification for each.

**Why no `@trpc/react-query`.** Three call sites and one poll loop. A query
cache would be a dependency and a provider for no behaviour.

**Why no `@vpay/ui`.** It is vpay's own design system; a merchant integrating
vpay would not have it, so a demo built out of it would be demonstrating
something no merchant can reproduce.

## ZenStack, honestly

`zenstack/schema.zmodel` compiles to the TypeScript ZenStack 3's ORM reads
(`zenstack/{schema,models,input}.ts`, generated by `postinstall`, not
committed). The `@@allow` rules are the ones that are **true of every
caller**, because D13 gives this shop no authenticated principal:

- the catalogue is read-only to the application (it is seed data);
- `webhook_events` is append-only;
- no order or order line is ever deleted.

`src/server/store/policies.test.ts` proves that those are still the rules and
that the client the shop holds still has the plugin that enforces them — and
its header states plainly what it **stopped** proving at the v3 upgrade,
which is the refusals themselves. Those need a database now, and CI's `web`
job has none. The refusals were run by hand against a real Postgres on
2026-09-06 and the results are in that header.

What the policies do **not** do is stop one payer reading
another payer's order: there is no principal to compare against, and
`orders.get` is reachable by anyone holding an order id. A real shop would
put a session or a signed order token in front of it. This one says so
instead of writing a rule that would evaluate to `true`.

## Tests, and what they do not cover

`pnpm --filter @vpay-examples/shop test` — **93 cases** (measured
2026-09-06), no database, no Docker, no network.

- `src/server/orders.test.ts` runs a **real `VpayClient`** against a real
  local HTTP server and asserts the bytes: the amount, the
  `Idempotency-Key`, the exact session parameters (including the literal,
  unescaped `{CHECKOUT_SESSION_ID}`), the ids stored, that `popup` sends the
  hosted session's own key, that a retry is a _new_ order with its own keys,
  that a cancel reaches vpay and writes nothing here, and that the buyer's
  e-mail never goes on the wire to vpay.
- `src/server/webhook.test.ts` covers the four rules and the failure columns:
  the code and the message are carried onto the order, an event with no
  `last_payment_error` still fails it with nulls, and neither an
  already-settled order nor a replayed event id is ever stamped. The
  signature is built by an independent implementation of the header grammar
  rather than by the verifier under test.
- `src/lib/failures.test.ts` reads `vpay-core/src/failure.rs` and fails if the
  eleven codes, `payer_actionable` or `merchant_actionable` move out from
  under this shop's copy.
- `src/lib/test-numbers.test.ts` parses this document's own rail tables and
  fails if they and `src/lib/test-numbers.ts` disagree in either direction.
- `src/server/store/policies.test.ts` covers the ZenStack policy **rules**
  and that the plugin enforcing them is installed — and says in its own
  header what the v3 upgrade cost it.
- `src/testing/no-runtime-imports.test.ts` is the TypeScript counterpart of
  `cargo xtask verify-no-mocks`: nothing under `src/app`, `src/server`,
  `src/components` or `src/lib` may name `src/testing`.

**The rail stubs' side is proven in Rust, not here.** That the numbers above
actually reach those outcomes is
`a_digits_only_msisdn_reaches_the_same_walk_as_its_hex_twin` (MTN, four
cases) and `a_test_number_typed_on_the_rails_hosted_page_reaches_the_documented_outcome`
(Orange, three cases) in `backends/tests/conformance`, which drive the real
adapters against real WireMock containers. A test in this package could only
have asserted that the table says what it says.

That the payer gets a **turn** at all is three more cases in the same suite,
added with issue #58 on 2026-09-10:
`a_charge_no_payer_has_looked_at_is_pending_once_and_then_settles` (the
unconditional rung, and that it is only one),
`the_hosted_pages_pending_chain_is_bounded_and_ends_in_an_expiry` (the four
polls, and the expiry after them) and
`the_payers_exit_from_the_hosted_page_decides_the_charge` (Pay → `SUCCESS`,
Cancel → `EXPIRED`, each armed by _the page's own link_, parsed out of the
rendered page so that pointing it back at the merchant fails the case). How
many seconds that is worth is
`the_pending_chain_gives_a_payer_at_least_thirty_seconds` in
`backends/tests/integration`, which multiplies the chain out of the mapping
file against `vpay_worker::poll_delay`. Watched happen in a real browser by
the two Orange cases in `frontends/tests/e2e/cypress/e2e/shop-hosted.cy.ts`.

**Not covered by unit tests:** `ZenStackShopStore` (`PrismaShopStore` until
2026-09-06). The tests run against an
in-memory implementation of the same `ShopStore` port so that they need no
Postgres in CI's `web` job, which has none. The database-backed
implementation was verified by hand on 2026-09-04 against the built image and a real Postgres —
migrations applied, catalogue seeded and rendered, a signed delivery
`applied`, its replay `duplicate` with no second `webhook_events` row, an
unknown intent 2xx with no write. That hand-run is the only evidence there
is: **no automated test covers `ZenStackShopStore` anywhere in this
repository.** `just demo` does not, whatever it may look like — it brings the
`vpay-shop` container up, waits for its healthcheck and prints its URL, and
never places an order (`docs/runbooks/demo.md` §5 lists "that the shop works"
under _does not prove_). Lane 6's Cypress specs — `shop-hosted.cy.ts` and
`shop-embedded.cy.ts` — **have** merged, and they drive this class in a real
browser against the demo stack; but they assert on the shop's pages, never on
the store class itself, so the sentence above stands: no unit or integration
test covers it.

Re-run by hand on **2026-09-06** after the ZenStack 3 upgrade, against a
throwaway `postgres:16-alpine`: `zen migrate deploy` applied all three
migrations from empty (and a `zen migrate dev --create-only` afterwards
produced an _empty_ migration, so the zmodel and the migrations agree); the
catalogue seeded; `createOrder` with a **null** e-mail returned an order with
its line joined to the product name; `applyWebhookEvent` wrote `failed` with
`insufficient_funds` / `NOT_ENOUGH_FUNDS`; a later `payment_intent.succeeded`
for the same intent answered `already_settled` and left both the status and
the failure columns alone; an event naming an unknown intent answered
`unknown_intent` and wrote nothing.

Also not covered by unit tests: the React components, and the browser end of
`initEmbeddedCheckout` (that is `@vaam-apps/vpay-stripe-js`'s own suite, and
lane 6's merged `shop-embedded.cy.ts`).

**Nothing here or anywhere else drives the popup surface in a real browser.**
`@vaam-apps/vpay-stripe-js`'s `src/popup.test.ts` drives it against stub
windows — jsdom implements neither `window.open` nor cross-window
`postMessage` — and no Cypress spec covers it. `CheckoutForm`'s popup branch,
including the blocked-window fallback, has been read and not run by a test.

## The image

```bash
docker build -f examples/shop/Dockerfile .        # from the repository root
```

Root context, because `@vaam-apps/vpay-sdk` and `@vaam-apps/vpay-stripe-js` are workspace
dependencies. Standalone output, non-root (`node`, uid 1000), read-only root
filesystem with a tmpfs on `/tmp`, and an entrypoint that runs
`zen migrate deploy` before the server — so a container that starts has a
schema and a catalogue, or it does not start. The entrypoint copies
`/app/zenstack` to `/tmp` first, because the CLI derives a temporary Prisma
schema beside the zmodel and the root filesystem is read-only.

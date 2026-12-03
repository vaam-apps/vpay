<!-- The header below is deliberately centered, so the H1 is not the first
     line and the file opens with inline HTML. Both are intentional. -->
<!-- markdownlint-disable MD033 MD041 -->
<div align="center">

# vpay

**A provider-agnostic payment gateway for Central Africa, with a Stripe-shaped API.**

MTN MoMo and Orange Money are the first two adapters. Neither is the architecture.

</div>

---

> ## ⚠️ vpay is in live testing, not generally available
>
> **vpay is no longer a scaffold.** On 2026-10-21 the repository owner stated
> that vpay is being tested for live use on some clusters. It is not yet
> generally available. That statement is not evidence for any capability: no
> result from those clusters is recorded here yet, so everything below that
> says "never" still describes what is on record.
>
> **What works, against stub rails.** A payment goes end to end: a merchant
> authenticates, creates a PaymentIntent, confirms it, `vpay-worker` polls the
> charge, settlement commits, and a signed webhook is delivered. `just demo`
> walks six of those on both rails to every outcome each rail documents, and a
> real browser has driven the hosted and the embedded checkout page
> (`just test-e2e`). Every rail in every one of those runs is a
> `wiremock/wiremock` container reached over HTTP.
>
> **What is not on record.** No payer has been prompted on a handset, no
> money has moved, no webhook has reached a merchant endpoint outside this
> repository, no rail has ever refunded anything, and no cluster run of vpay
> is recorded — the live testing above has produced no recorded result yet.
> The dashboard supports staff sign-in and tenant-bound reads against the
> local test stack; no deployment of it is on record.
>
> _(This said "no HTTP call to MTN's or Orange's own endpoints — not
> production, not even their sandboxes" until 2026-09-16, and had been wrong
> since **2026-09-15**, when over seven EUR `mtn_momo` PaymentIntents were
> created, confirmed and settled against **MTN's real sandbox**. The payer
> number was an MTN-sandbox test MSISDN the sandbox settles by itself.
> Orange's rail has still never been called, and neither has MTN's
> Disbursements product, which is what a refund on that rail is. See
> [`docs/status.md`](docs/status.md). Valantine Suh (@Valsuh45), who performed
> the tests, confirmed the **over seven successful payments** count on
> 2026-10-20;
> [the verification record](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-15.md) distinguishes
> the day's total from the first documented session.)_
>
> Read [`docs/status.md`](docs/status.md) before forming any expectation of
> what works. It is machine-checked in both directions: `cargo xtask
verify-status` fails the build if the code carries an unimplemented path that
> page does not declare, **and** if that page declares one no shipping code
> carries any more.

---

## Features

✅ built and tested in CI · ⚠️ built, but partial or not yet proven end to end · 🚧 being built · 📋 planned · ⏸️ on hold. Updated with every change that moves a row.

This table repeats [`docs/status.md`](docs/status.md) and claims nothing more.
Where the two disagree, `docs/status.md` and the area page it links are right.
"Stub" means the rail behind the feature was a `wiremock/wiremock` container in
CI. No row has been run against a real payer or a production rail. The routes
themselves are listed in [What is served on `/v1` today](#what-is-served-on-v1-today).

| Area               | Feature                                                           | Status | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| ------------------ | ----------------------------------------------------------------- | ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Merchant API `/v1` | Signed requests and answers (COSE_Sign1, Ed25519)                 | ✅     | Served where `auth.methods` permits `keypair`, and required when it is the only method; both SDKs seal. [signed-transport.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/signed-transport.md), [ADR-0035](docs/adr/0035-v1-is-a-signed-message-not-a-token.md)                                                                                                                                                                                                                                                       |
| Merchant API `/v1` | Bearer tokens on `/v1` (`machine_tokens`)                         | ⚠️     | Back beside the signed message since ADR-0037, where `auth.methods` permits it. The SDKs have no token mode. [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md), [ADR-0037](docs/adr/0037-authentication-methods-are-deployment-configuration.md)                                                                                                                                                                                                                                           |
| Merchant API `/v1` | `Idempotency-Key` on every `POST`                                 | ⚠️     | Required, merchant-scoped, 24 h; 🟡 on [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md) for three named reasons                                                                                                                                                                                                                                                                                                                                                                           |
| Merchant API `/v1` | Customers, with erasure and a retention sweep                     | ✅     | [customers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/customers.md), [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                                                                                                                                                 |
| Merchant API `/v1` | Invoices and invoice items                                        | ✅     | Against a real Postgres. The Cypress case for a `hosted_invoice_url` was written 2026-11-20 and has CI as its first run. [invoices.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/invoices.md)                                                                                                                                                                                                                                                                                                                       |
| Merchant API `/v1` | Events read API (`/v1/events`)                                    | ⚠️     | [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Merchant API `/v1` | Account-holder lookup (`/v1/account_holders`)                     | ⚠️     | Stub only; its privacy controls are built on provisional RFC-0002 answers. [account-holder-lookup.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/account-holder-lookup.md)                                                                                                                                                                                                                                                                                                                                           |
| Merchant API `/v1` | Stripe SDK compatibility (the official `stripe` package)          | ⚠️     | Run in CI's `e2e (compose)` job, stub rails; `stripe.invoiceItems` cannot reach vpay. [stripe-sdk-compat.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/stripe-sdk-compat.md)                                                                                                                                                                                                                                                                                                                                        |
| Merchant API `/v1` | `GET /v1/balance`                                                 | 📋     | Routed nowhere; the honest `404`. See [What is served on `/v1` today](#what-is-served-on-v1-today)                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Payment intents    | Create, retrieve, list, cancel                                    | ⚠️     | 🟡 on [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md): `next_action` is only `redirect_to_url`, and every settlement so far was a WireMock rail. [payment-lifecycle.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/payment-lifecycle.md)                                                                                                                                                                                                 |
| Payment intents    | Confirm reaches a rail, write-first, with crash tests             | ⚠️     | Stub in CI. The real-signal tests cover two of three `SIGKILL` points, plus both arms of the `SIGTERM` drain. [crash-safety.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md), [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                             |
| Payment intents    | Poll ladder, worker loop, settlement and the reconciler           | ⚠️     | The poll ladder is ✅; the job loop, settlement and the reconciler are 🟡, the loop has never run in a deployment, and no rail has ever called vpay's callback route. [reconciler.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/reconciler.md), [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                         |
| Payment intents    | Ledger postings and the balancing invariant                       | ⚠️     | [ledger.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/ledger.md), [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                                                                                                                                                       |
| Payment intents    | Payment-method types and the scored router                        | ⚠️     | Slice 1 built; the score's formula is not decided (RFC-0008). [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                                                                                                                                                                                                            |
| Checkout           | Checkout Sessions (`/v1/checkout/sessions`) and expiry sweep      | ⚠️     | The sweep is ✅; the sessions are 🟡. [hosted-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md)                                                                                                                                                                                                                                                                                                                                                                                            |
| Checkout           | Payer surface `/v1/browser` (publishable key + `client_secret`)   | ✅     | Against a real Postgres; the rail behind it is a stub. [browser-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/browser-checkout.md)                                                                                                                                                                                                                                                                                                                                                                         |
| Checkout           | Hosted, embedded and popup checkout pages                         | ⚠️     | Walked by a real browser in CI against stub rails; the popup is `@vaam-apps/vpay-stripe-js`. [status/frontend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/frontend.md), [hosted-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md)                                                                                                                                                                                                      |
| Refunds            | Create, retrieve, list, update, cancel                            | ⚠️     | A `201` writes a `pending` refund and instructs a rail. Nothing settles a `pending` refund, no rail has ever refunded anything, and the `fee` field is always `null`. [status.md](docs/status.md)                                                                                                                                                                                                                                                                                                                                                                    |
| Refunds            | Settling a `pending` refund (a refund status read)                | 📋     | No refund poll ladder; RFC-0003 open question 8. [status.md](docs/status.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Webhooks           | Signing (`Vpay-Signature`, `Stripe-Signature`)                    | ✅     | [webhooks.md](docs/flows/webhooks.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Webhooks           | Outbox, fan-out and the delivery ladder                           | ⚠️     | 13 of the 15 event types have a writer; the long rungs are asserted as values only; no webhook has reached a merchant endpoint outside this repository. [webhooks.md](docs/flows/webhooks.md)                                                                                                                                                                                                                                                                                                                                                                        |
| Rails              | `mtn_momo` collection (push)                                      | ⚠️     | Stub in CI; MTN's real sandbox on 2026-09-15. [adapter-mtn-momo.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/adapter-mtn-momo.md), [status/providers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/providers.md)                                                                                                                                                                                                                                                 |
| Rails              | `mtn_momo` refund (Disbursements transfer)                        | ⚠️     | Written and stub-proven; MTN's Disbursements product has never been called, and no real credential for it exists. [status.md](docs/status.md)                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Rails              | `orange_money` collection (redirect)                              | ⚠️     | Stub only; Orange's own API has never been called. [adapter-orange-money.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/adapter-orange-money.md)                                                                                                                                                                                                                                                                                                                                                                     |
| Rails              | `orange_money` and `notchpay` refunds                             | 📋     | Declared `NotImplemented` tokens, `orange_money::refund` and `notchpay::refund`. [status.md](docs/status.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Rails              | Orange `notif_token` verification                                 | 📋     | ⛔ on [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Rails              | `notchpay` collection (aggregator)                                | ⚠️     | Stub in CI; Notch Pay's real sandbox on 2026-10-21 and 2026-10-22. [adapter-notchpay.md](docs/flows/adapter-notchpay.md), [status/providers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/providers.md)                                                                                                                                                                                                                                                                                                            |
| Rails              | Rail callbacks and their checks (`/provider/{code}/callback`)     | ⚠️     | Stub-proven; four real Notch Pay webhooks were verified offline. [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                                                                                                                                                                                                         |
| Rails              | `stripe` and `paypal` adapters                                    | 📋     | Designed (RFC-0010, RFC-0011); no code. [status/providers.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/providers.md)                                                                                                                                                                                                                                                                                                                                                                                              |
| Rails              | Several legal entities per deployment (RFC-0009 Phase B)          | 📋     | Unscheduled; refused at boot. Phase A is enforced. [status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md)                                                                                                                                                                                                                                                                                                                                                                                       |
| Dashboard          | `/dash/v1` reads under a paired console key                       | ⚠️     | The console that would hold the key is VP-6b; meanwhile `vpay-server staff pair-key` and a client that signs requests. Nothing has run in a cluster. [dashboard-auth.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard-auth.md)                                                                                                                                                                                                                                                                               |
| Dashboard          | Staff sign-in: password and TOTP, and single sign-on              | ⚠️     | Only where `human_login` is served. The password sign-in passed 7 of 7 browser cases on CI's first `e2e (compose)` run; single sign-on has no end-to-end case. [human-login.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard-auth/human-login.md), [sso.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard-auth/sso.md), [status/frontend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/frontend.md) |
| Dashboard          | Pages that read payments, refunds, deliveries, customers          | 📋     | Not built; the account page links to none. [status/frontend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/frontend.md), [dashboard.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard.md)                                                                                                                                                                                                                                                                    |
| Dashboard          | A paired key as the dashboard's own credential (VP-6b)            | 📋     | [status/frontend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/frontend.md)                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| SDKs               | Merchant SDKs: Rust (`vpay-sdk`) and Node (`@vaam-apps/vpay-sdk`) | ⚠️     | Parity machine-checked in both directions, gaps dated; the live suites run in CI against stub rails. [status/merchant-sdks.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/merchant-sdks.md), [sdks/parity.md](docs/sdks/parity.md)                                                                                                                                                                                                                                                                                  |
| SDKs               | Flutter checkout plugin (`vpay_checkout_flutter`)                 | ⚠️     | No `just ci` gate; every count is a person running it by hand. [status/mobile-flutter-plugin.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/mobile-flutter-plugin.md)                                                                                                                                                                                                                                                                                                                                               |
| Tauri plugin       | Guest-JS package (`@vaam-apps/vpay-tauri-checkout`)               | ✅     | Typecheck, lint and tests reach it through `pnpm -r`. [status/mobile-tauri-plugin.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/mobile-tauri-plugin.md)                                                                                                                                                                                                                                                                                                                                                            |
| Tauri plugin       | Rust crate and the Android and iOS hosts                          | ⚠️     | No gate compiles the Rust, Kotlin or Swift; two simulator payments by hand against a stub rail; desktop never run; `stopUrlReached` unreachable on iOS. [tauri-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/tauri-checkout.md)                                                                                                                                                                                                                                                                            |
| MCP                | Merchant endpoint `POST /mcp/v1`, nine tools                      | ⚠️     | 28 `/v1` routes are dated gaps; no real MCP client has called it. [mcp.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/mcp.md), [api/mcp-parity.md](docs/api/mcp-parity.md)                                                                                                                                                                                                                                                                                                                                           |
| MCP                | MCP resources and a staff endpoint                                | 📋     | [mcp.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/mcp.md)                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Ops and gates      | `just verify`: its gates and one advisory report                  | ✅     | Run gate by gate in CI's `self-checks` job. [status.md](docs/status.md), [status/gates.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/gates.md)                                                                                                                                                                                                                                                                                                                                                                     |
| Ops and gates      | Compose stack, images and migrations                              | ✅     | Boots in compose and in CI. [status/infrastructure.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/infrastructure.md)                                                                                                                                                                                                                                                                                                                                                                                                |
| Ops and gates      | Helm chart, image publishing and signing                          | ⚠️     | Rendered and schema-validated; no pod run is on record. [deployment.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/deployment.md), [status/infrastructure.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/infrastructure.md)                                                                                                                                                                                                                                         |
| Ops and gates      | Data layer: `schemas/vpay.cstack` compiled into `vpay-db`         | ⚠️     | The migration/model drift is counted, not closed. [status/cratestack.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/cratestack.md)                                                                                                                                                                                                                                                                                                                                                                                  |
| Ops and gates      | An MVP                                                            | ⚠️     | Two of eight conditions met. [status/mvp.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/mvp.md)                                                                                                                                                                                                                                                                                                                                                                                                                     |

## What it is meant to be

A small payment gateway for Cameroon that merchants integrate the way they'd
integrate Stripe — same object model, same idempotency semantics, same webhook
signature scheme — while it talks underneath to mobile money rails that behave
nothing like cards.

**Authentication is the one place this comparison does not hold.** `/v1` does
not accept an `sk_live_`/`sk_test_`-style API key, and it does not accept a
token either. Every request is a **signed message** (COSE_Sign1, Ed25519) and
every answer is one signed by vpay: each merchant is a statically registered
client, holding its own signing key, configured directly in vpay's YAML — vpay
stores only the public half — and every merchant pins vpay's response keys
([ADR-0035](docs/adr/0035-v1-is-a-signed-message-not-a-token.md),
[`docs/flows/signed-transport.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/signed-transport.md)). An
unsigned request, a bearer token, a replay and an unknown key are the same
coarse `401`.

A Stripe SDK cannot do that by itself, but it does not have to:
`stripe-node` takes an arbitrary `config.httpClient`, and
[`@vaam-apps/vpay-sdk/stripe`](sdks/nodejs/) supplies one that seals each
request and opens each answer, so `new Stripe("unused", { httpClient, host,
port, protocol })` reaches vpay. That is
proven by [`sdks/stripe-compat`](sdks/stripe-compat/), which drives the real
`stripe` package against a live compose stack in CI's `e2e (compose)` job — as
far as a confirmed intent polling through to `succeeded` and a delivered
webhook verifying with `stripe.webhooks.constructEvent`. See
[`docs/flows/stripe-sdk-compat.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/stripe-sdk-compat.md) for every
divergence, and [`examples/merchant-curl`](examples/merchant-curl/) for the
underlying two-step flow.

vpay also ships its own merchant SDKs — [`sdks/rust`](sdks/rust/) (`vpay-sdk`)
and [`sdks/nodejs`](sdks/nodejs/) (`@vaam-apps/vpay-sdk`) — plus a browser
client, [`sdks/stripe-js`](sdks/stripe-js/) (`@vaam-apps/vpay-stripe-js`), for
the payer-facing surface. The Rust SDK is what
[`examples/merchant-demo`](examples/merchant-demo/) and `just demo` drive
against a running `vpay-server`. ~~**No test inside `sdks/nodejs` itself has
ever spoken to a vpay** — every server in that package's own tests is a
`node:http` stub~~ _(struck 2026-09-23: wrong since 2026-09-10)_. Most of that
package's tests still answer themselves through a `node:http` stub, but
`sdks/nodejs/src/invoices.live.test.ts` (2026-09-10) and
`refunds.live.test.ts` (2026-09-16) drive a real `vpay-server` over a socket,
and CI's `e2e` job runs them. Beyond the SDK's own tests, `sdks/stripe-compat`
and [`examples/shop`](examples/shop/) also drive a live stack from Node. The two merchant SDKs are held to the same
capability matrix, machine-checked in both directions on every `just verify` —
see [`docs/sdks/parity.md`](docs/sdks/parity.md)
([ADR-0015](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0015-sdk-parity.md)) for where they agree and the dated,
owned list of where they still don't.

Two **payer-device** surfaces sit beside that browser client and are not
merchant SDKs either: [`sdks/flutter/vpay_checkout_flutter`](sdks/flutter/vpay_checkout_flutter/)
([ADR-0021](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0021-flutter-checkout-plugin.md)) and, since 2026-09-22,
[`sdks/tauri/tauri-plugin-vpay-checkout`](sdks/tauri/tauri-plugin-vpay-checkout/)
([ADR-0023](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0023-tauri-checkout-plugin.md)) — vpay's hosted checkout
opened in the payer's **own browser**, answered by polling the payment intent
and never by reading a URL. Each has its own table in
[`docs/sdks/parity.md`](docs/sdks/parity.md), and **neither is gated by
`just ci`**: see [`docs/status/mobile-flutter-plugin.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/mobile-flutter-plugin.md)
and [`docs/status/mobile-tauri-plugin.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/mobile-tauri-plugin.md)
for what each has and has not actually been run against.

Two rails ship in the MVP, and they have genuinely different payer journeys:

|                                      | **MTN MoMo** (`push`)           | **Orange Money** (`redirect`)            |
| ------------------------------------ | ------------------------------- | ---------------------------------------- |
| Payer acts by                        | Entering a PIN on their handset | Being redirected to Orange's hosted page |
| Intent status after `confirm`        | `processing`                    | `requires_action`                        |
| Can the payer act before we persist? | **Yes**                         | **No**                                   |

That last row is why crash safety has two enforcement points rather than one.
See [`docs/flows/crash-safety.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md).

## Two rules this repo enforces on itself

Both are wired into `just verify` and CI, because a promise nothing checks is a
promise that decays.

**1. No test doubles in shipping processes.** No mock, fake or stub may be
reachable from `vpay-server` (either mode). A stub rail is a _WireMock
host in configuration_ — the same mechanism production uses to reach a real
rail. `cargo xtask verify-no-mocks` walks `cargo metadata`'s dependency graph
from each shipping binary and fails the build otherwise.
([ADR-0006](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0006-no-mocks-in-main-processes.md))

**2. Never claim a feature is done when it is not.** Unwritten code returns
`ProviderError::NotImplemented` — it never fabricates a success. Every such
path must appear in `docs/status.md`, and `cargo xtask verify-status` fails the
build otherwise, in both directions. Tests for unbuilt features are
`#[ignore]`d with a reason; `just verify-ignored` pins the workspace at **0**
of them, so a green run never overstates coverage.

## What is served on `/v1` today

`GET /healthz`, the merchant OP (`POST /v1/oauth/token`,
`GET /v1/oauth/.well-known/openid-configuration`, `GET /v1/oauth/jwks.json`; it
mints a token that opens nothing and is removed by VP-4), and behind a signed
request and a scope check:

| Resource                               | Methods                                                            |
| -------------------------------------- | ------------------------------------------------------------------ |
| `/v1/payment_intents`                  | `POST`, `GET`, `GET {id}`, `POST {id}/confirm`, `POST {id}/cancel` |
| `/v1/checkout/sessions`                | `POST`, `GET`, `GET {id}`, `POST {id}/expire`                      |
| `/v1/customers`                        | `POST`, `GET`, `GET {id}`, `POST {id}`, `DELETE {id}`              |
| `/v1/invoices`                         | `POST`, `GET`                                                      |
| `/v1/invoices/{id}`                    | `GET`, `POST`, `PATCH`, `DELETE`                                   |
| `/v1/invoices/{id}/finalize`           | `POST`                                                             |
| `/v1/invoices/{id}/void`               | `POST`                                                             |
| `/v1/invoices/{id}/mark_uncollectible` | `POST`                                                             |
| `/v1/invoices/{id}/pay`                | `POST`                                                             |
| `/v1/invoice_items`                    | `POST`                                                             |
| `/v1/invoice_items/{id}`               | `GET`, `POST`, `PATCH`, `DELETE`                                   |
| `/v1/events`                           | `GET`, `GET {id}`                                                  |
| `/v1/refunds`                          | `POST`, `GET`                                                      |
| `/v1/refunds/{id}`                     | `GET`, `POST`                                                      |
| `/v1/refunds/{id}/cancel`              | `POST`                                                             |
| `/v1/account_holders`                  | `GET`                                                              |

`POST`/`PATCH` are one handler on both `/v1/invoices/{id}` and
`/v1/invoice_items/{id}` — Stripe's API has no `PATCH`, so a merchant's
existing client sends `POST`; `PATCH` is mounted beside it because a partial
update is what the verb means. There is no collection `GET` on
`/v1/invoice_items`: an invoice's lines are read from the invoice itself. See
[`docs/flows/invoices.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/invoices.md) for the object model, the
state machine and what `pay` does on a market with no stored payment methods.

An `Idempotency-Key` is required on every `POST`. The table is the constant
`vpay_api::V1_ROUTES`, and a boundary test walks it — it does not list paths of
its own — asserting every entry answers `401` without a token
(`every_registered_v1_path_answers_401_without_a_token`,
`backends/tests/integration/tests/payment_intents.rs`).

**`GET /v1/balance` is routed nowhere** and answers the honest 404 from the
nest's fallback. `POST /v1/refunds` was beside it in that sentence until
2026-09-16, when RFC-0003 § 2 mounted the create, the update, the list and
the cancel alongside the read — so a merchant can now create a refund, and
the database half it reaches has been there since 2026-09-15:
`vpay_db::Refunds::create` inserts the row and reserves its amount against
the intent in one transaction (RFC-0003 § 3), exercised against a real
Postgres.

**A `201` from that route does not mean money came back**, and nothing in
this repository can make it mean that yet. The refund is written as
`pending`, `charge.refunded` is emitted in the same transaction, the rail is
instructed — and **nothing settles a `pending` refund**, because the provider
port has no refund status read and there is no refund poll ladder (RFC-0003
open question 8, open). The _rail_ half moved on 2026-09-15 and is in two
states, **neither of them `Unsupported`**:
`mtn_momo::refund` makes MTN's Disbursements `transfer` call (RFC-0003 § 5) —
but **no REAL MTN Disbursements credential exists in this project and MTN's
Disbursements product has never been called from this repository**, so it is
WireMock-proven and rail-unproven — the only subscription key anywhere is the
stub the e2e/demo stack points at a WireMock container, which is what the SDKs'
live refund suites drive — while `orange_money::refund` is a declared
`NotImplemented` token, because an Orange refund is an outbound transfer this
repository has no specification to write one against. Both rails declare
`supports_refunds: true`: that gap is vpay's, not the rails'.

Two other surfaces exist: `/v1/browser`, which a payer's own page calls with a
publishable key and an intent's `client_secret` instead of a signature
([`docs/flows/browser-checkout.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/browser-checkout.md)), and
`POST /provider/{code}/callback`, the one route a rail calls — proven against
WireMock, never called by MTN or Orange.

## Layout

```text
backends/
  crates/       vpay-core, -config, -db, -ledger, -provider, adapters, -api, -worker, -testkit
  apps/         vpay-server                    (one musl → scratch image; `worker` is a subcommand)
  tests/        integration (testcontainers) · conformance (shared adapter suite) · webhook-receiver
frontends/
  packages/     @vpay/tokens · @vpay/api-client · @vpay/config
                (@vpay/ui, the in-repo design system, deleted 2026-09-12 —
                 both apps compose the published @vaam-apps/ui instead)
  apps/         checkout (the payment page vpay serves) · dashboard (the staff console, read-only; see below)
  tests/        e2e (Cypress)
sdks/
  rust/         vpay-sdk                   — merchant SDK (workspace crate)
  nodejs/       @vaam-apps/vpay-sdk        — the same, zero-dependency Node ≥ 22 ESM
  stripe-js/    @vaam-apps/vpay-stripe-js  — the browser client for a payer's page
  flutter/      vpay_checkout_flutter      — payer surface: the hosted page in the payer's own browser (ADR-0021)
  tauri/        tauri-plugin-vpay-checkout — the same, on Tauri v2; its own cargo workspace (ADR-0023)
  stripe-compat/                           — the official `stripe` package, driven against a real stack
examples/       merchant-demo (`just demo`) · shop · checkout-browser · merchant-curl
                merchant-node · merchant-stripe-node · webhook-receiver
docs/           README.md (the index) · adr/ · rfc/ · flows/ · reference/ · runbooks/ · sdks/ · api/ · plans/ · status.md
schemas/        vpay.cstack   (compiled by vpay-db and gated by `just check-schema` — see docs/status.md)
deploy/         helm/vpay   (rendered and schema-validated; never applied to a cluster)
.xtask/         repo automation and the verify gates
```

`schemas/vpay.cstack` is no longer outside the build: `vpay-db` compiles it
(`include_server_schema!`) and `just check-schema` runs `cratestack check`
against the pinned CLI inside `just verify`. **Thirteen of the file's
twenty models carry statements `vpay-server` actually runs** — `currencies`, `providers`,
`disabled_clients`, `customers`, `events`, `webhook_deliveries`,
`checkout_sessions`, `invoices`, `invoice_items`, `manual_payments`, `staff_members`,
`credentials` and `console_keys` (VP-6a, 2026-10-26: `staff_sessions` and
`oauth_authorization_codes` left with their sign-in and `console_keys` joined); the six that do not are
`payment_intents`, `charges`, `refunds`, `ledger_transactions` and
`ledger_entries`, plus `rate_limit_windows`, whose SQL remains hand-written.
_(Measured 2026-09-16 by counting `@@allow` arms; this said "nine of thirteen"
and had been stale since S4b and S5 added four models and moved five tables.
Re-measured 2026-09-23 by counting the `.run(..)`/`.run_in_tx(..)` calls
themselves — 36 in non-test `vpay-db` code, over these fourteen; it said
"thirteen of nineteen" until then, one merge behind `model ManualPayment`,
#251.)_ `backends/migrations` remains the
authoritative schema, and this file has diverged from it on constraints
CrateStack's grammar cannot express. See
[`docs/reference/vpay-db.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/reference/vpay-db.md#cratestack).

## Stack

**Backend** — Rust edition 2024, resolver 3, axum, sqlx, rustls only
(native-tls is banned in `deny.toml`), mimalloc, static musl binaries into
`FROM scratch`. Tests with `cargo nextest` and testcontainers.

**Frontend** — Next.js 15 in `frontends/apps` (`examples/shop` is on 16),
React 19, TypeScript strict. Design system on
Tailwind 4 + daisyUI 5 (`bumblebee`) + `class-variance-authority` +
`@base-ui/react`. Storybook 10 with the a11y addon. Vitest for units, Cypress
for e2e.

## Getting started

```bash
just install          # toolchains + pnpm deps
just up               # Postgres + a WireMock host per rail
```

`just` with no argument lists every task.

### Try it locally

**Prerequisites:** Docker (with Compose v2.24+ — the demo overlay uses
`!reset`), the Rust toolchain `rust-toolchain.toml` pins, `just`, `jq`, `curl`
and `openssl`. `pnpm` is needed only to work on the web packages; `just demo`
builds every image it needs in Docker. The Node baseline is `.nvmrc` —
`24.21.0` since 2026-10-26, when `@cratestack/refine` (which declares
`engines.node >= 24` in every release) joined the dashboard; it was `22.23.2`
before — and `.npmrc` sets `engine-strict=true`, so `pnpm install` **fails**
rather than warns on an older Node.

```bash
just demo
```

`just demo` is `just demo-up` then `just demo-walk`, and both exist separately
so the walkthrough is re-runnable against a stack that is already up. `just
demo-status` says what is running and under which project; `just demo-down`
removes the containers and their volumes.

It generates a throwaway RS256 key for the server's OAuth provider and a second
one for a demo merchant (`.e2e/`, git-ignored, both discarded with the stack),
registers the merchant's **public** JWK in a `demo` profile overlay, and brings
up **nine** services with `up --wait` rather than a sleep: Postgres, both
WireMock rail stubs, the WireMock webhook receiver, `vpay-server`,
`vpay-worker`, `vpay-checkout` (the payment page), `vpay-shop` (the demo
merchant's storefront) and `dashboard` (the staff console). _(This said
**eight**, without `dashboard`, until 2026-09-23; the justfile's
`demo_services` has named nine since exp28 on 2026-09-07.)_ It then runs
[`examples/merchant-demo`](examples/merchant-demo/), a Rust binary built on the
real merchant SDK.

Six steps, the fourth of which is a table:

1. a **signed read**, opened under the response keys the demo pins;
2. the same path with a **bearer token and no signature** — refused, because a
   token opens nothing on `/v1`;
3. the same path with **no signature at all** — vpay's coarse unsigned `401`,
   so you can see the authentication boundary is real;
4. **six payments, on both rails, to every outcome each rail documents.** Each
   one creates a PaymentIntent through the SDK, reads it back, confirms it,
   waits for `vpay-worker` to settle it, and then reads the webhook that
   settlement produced out of the receiver's own request journal and verifies
   its `Vpay-Signature` with the SDK:

   | #   | Rail           | Outcome                                             | `last_payment_error.code` | Event delivered                 |
   | --- | -------------- | --------------------------------------------------- | ------------------------- | ------------------------------- |
   | 1   | `mtn_momo`     | the payer approves → `succeeded`                    | —                         | `payment_intent.succeeded`      |
   | 2   | `mtn_momo`     | no balance → `requires_payment_method`              | `insufficient_funds`      | `payment_intent.payment_failed` |
   | 3   | `mtn_momo`     | the prompt expires → `requires_payment_method`      | `payer_timeout`           | `payment_intent.payment_failed` |
   | 4   | `orange_money` | `requires_action` + the redirect URL → `succeeded`  | —                         | `payment_intent.succeeded`      |
   | 5   | `orange_money` | the hosted page expires → `requires_payment_method` | `payer_timeout`           | `payment_intent.payment_failed` |
   | 6   | `orange_money` | the rail refuses → `requires_payment_method`        | `provider_error`          | `payment_intent.payment_failed` |

5. one hosted and one embedded Checkout Session, on a fresh intent each, read
   back and printed as a merchant would use them. It stops there — the program
   has no browser, and both sessions are still `open` when it exits;
6. `GET /v1/account_holders` — the three-way answer a name lookup has.

**Every outcome is chosen at the rail stub, never in the demo.** MTN's is
selected by the payer's MSISDN and Orange's by the amount, because those are
the only fields of each rail's protocol a merchant actually controls. The
three MSISDNs the walkthrough pays from — `237670000900`, `237670000101`,
`237670000102` — are valid Cameroon mobile numbers that the stub's `partyId`
matchers key its scenarios on; since issue #186 a confirm refuses anything
libphonenumber does not accept, so the older hex steering codes
(`237600000ce0`, `…f01`, `…f02`) are stub keys only, and step 6 shows
`GET /v1/account_holders` refusing `237600000f01` with a `400` because it is
not a Cameroon E.164 number. Nothing rewrites stored state to
make an outcome happen. The stubs are WireMock containers reached over HTTP
exactly as a real rail would be — that is the rule in [AGENTS.md](AGENTS.md): a
stub rail is a _host_, never a linked implementation. **This demo calls neither
MTN's nor Orange's real endpoints.** The separate 2026-09-15 MTN sandbox tests
settled over seven payments, as confirmed by their tester on 2026-10-20. A `succeeded` here means
`vpay-worker` asked a stub and the stub said `SUCCESSFUL`; it does not mean
anyone paid.

**Every payment above is XAF, on both rails**, and that is a property of the
_demo overlay_ alone — `.e2e/application-demo.yml`, the file `just
gen-demo-keys` writes. The demo shop prices its catalogue in XAF, offers a
payer both rails, and `/v1` refuses a confirm whose intent currency is not the
rail's settlement currency; one currency for both rails is what makes the
shop's MTN button payable. **Do not read that as "MTN accepts XAF".** It does
not: **MTN's real sandbox rejects XAF**, which is why
`config/application.yml` still puts `mtn_momo` on `currency: EUR` and why
`application-sandbox.yml` inherits it. Configuration either way — never a code
branch.

~~**The dashboard is the one service of the demo file set that stays down**,
and that is a statement rather than an optimisation: it renders a scaffold
notice and a status-badge reference, makes no call to `vpay-server` and has no
login, so there is no screen that could show the six payments the walkthrough
just made.~~ **Corrected 2026-09-23:** wrong since exp28 (2026-09-07), when the
dashboard gained staff sign-in and joined `demo_services`. It starts with the
rest of the demo: `/dash/v1` serves **one** merchant's payments, refunds,
deliveries, customers and checkout sessions to a signed request under a paired
console key (`just demo-staff` creates the member and keeps the one-time
password it prints; **the dashboard application signs in with that password
since VPA-5a and the demo overlay serves it since VPA-5c, but reads none of
`/dash/v1` until VP-6b**, see the runbook). It shows the **shop's** tenant,
not the walkthrough's, on purpose.
[docs/runbooks/demo/dashboard-sign-in.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/demo/dashboard-sign-in.md)
is how to get in and why. It is read-only, and it has never run in a
deployment. ~~`/dash/v1`'s two read routes and staff sign-in … nothing in the
app calls them yet.~~ The app has called them since 2026-09-12, through its
server-side BFF under `app/api/dash/`.

**Running two demos on one machine** is what the `just` variables are for:
`demo_project` picks the Compose project (so different containers, network and
`pgdata` volume) and `demo_port`, `demo_receiver_port`, `demo_orange_port`,
`demo_checkout_port` and `demo_shop_port` are the published _host_ ports; the
server still binds 8080 inside its container.

```bash
just demo_port=18080 demo_receiver_port=18083 demo
just demo_project=vpay-demo demo-down          # teardown needs no port
```

**[`docs/runbooks/demo.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/demo.md) is the full procedure** — the
exact commands, the real output of a real run, what that run proves and what it
does not, and the hazards it does not close.
[`docs/runbooks/checkout.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/checkout.md) is where to start if
you want to buy something from the demo shop in a browser.

### Testing

Three commands, with genuinely different requirements:

| Command         | Needs                                                    | Runs                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| --------------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `just verify`   | Rust, and the pinned `cratestack` CLI on `PATH`; seconds | the gates the `verify` recipe lists in the [justfile](justfile) — seventeen of them on this commit — and one advisory report, `verify-docs`, which never fails. The recipe echoes its own count on success, so the justfile is the number and this sentence is not. See [AGENTS.md](AGENTS.md) for what each gate refuses. `check-schema` **fails** rather than skips when the CLI is missing, because a skipped check checked nothing      |
| `just test`     | **Docker**, and Node                                     | `cargo nextest run --workspace`, `cargo test --doc --workspace` and `pnpm -r test`. The Postgres-backed suites use testcontainers and **fail loudly** without a reachable daemon — they never skip, so a green run is a real one. The adapter conformance suite needs Docker too: it starts a real `wiremock/wiremock` container per rail rather than an in-process HTTP double, because a stub rail is a host reached over HTTP (ADR-0006) |
| `just test-e2e` | Docker, and Cypress's binary                             | builds the images, boots `compose.yml` + `compose.e2e.yml` + `compose.demo.yml`, runs the browser suite, tears the stack down. Four specs, 11 tests. This is what CI's `e2e` job does                                                                                                                                                                                                                                                       |

`just verify-ignored` is the count that keeps the suite honest. ~~Measured on
this tree, 2026-09-07: **0 ignored, 46 test binaries, 1563 tests listed**.~~
**Re-measured 2026-09-20: 0 ignored, 48 test binaries, 2028 tests listed** —
`expected_suites` moved 46 → 47 → 48 across 2026-09-12 and 2026-09-13 (see the
justfile's own dated log), and the total climbed with it. Two of those three
are pinned exactly — `expected_ignored` and `expected_suites` — and moving
either fails the recipe until it and `docs/status.md` move with it. The third
is a **floor**, not a pin (`min_tests`, currently 1080): the total is free to
rise, and does, so read the count above as a snapshot of the day it was
measured, not a promise it will still read the same tomorrow.

`just ci` is what to run before opening a PR: CI's self-checks, `rust`, `web`
and supply-chain steps, in CI's order. The two jobs it does not cover are CI's
`e2e (compose)` (`just test-e2e`) and `deploy (helm chart)` (`just
helm-check`).

### Running the binaries directly

Every mode of the one binary takes a `clap`-based CLI where every option
auto-resolves from an environment variable, with an explicit flag beating its
env var (`backends/crates/vpay-config/src/cli.rs`). Run `--help` on a mode to
see the live flag set — that is more trustworthy than any doc if the two
disagree. _(This said "Both binaries … on either" until 2026-09-23, sixteen
days after the two became one.)_

```bash
cargo run -p vpay-server -- --help
cargo run -p vpay-server -- worker --help
```

One binary since 2026-09-07 (issue #77): with no subcommand it serves the API,
`worker` runs the job loop, and `staff add` creates a dashboard account. It was
two packages and two images (`vpay-server`, `vpay-worker-bin`) before that.

`vpay-server` needs three keys before it will start: an RS256 key for the
merchant OP (until VP-4 removes the OP), and two Ed25519 response keys for the
signed `/v1` — the one it signs answers with now, and the one it will sign with
after the next rotation. Generate them once, offline:

```bash
cargo xtask gen-signing-key --out ./secrets   # writes ./secrets/oauth-signing-key.pem
cargo xtask gen-envelope-key --out ./secrets --name envelope-signing-key        # .seed and .pub
cargo xtask gen-envelope-key --out ./secrets --name envelope-signing-key-next
```

The private keys stay in those files — nothing prints them, logs them or stores
them in the database. In a real deployment they are a Kubernetes Secret and
`--oauth-signing-key-file`, `--envelope-signing-key-file` and
`--envelope-signing-key-next-file` point at the mount. The `.pub` files are what
every merchant pins as `serverKeys`; a merchant's own key pair is registered in
YAML as `cose_keys`.

```bash
# The rail credentials in config/application.yml are ${VAR} placeholders, and
# an unresolved one is a fatal, named startup error — not an empty string.
export MTN_SUBSCRIPTION_KEY=dev MTN_API_KEY=dev \
       MTN_API_USER=11111111-2222-3333-4444-555555555555 \
       MTN_DISBURSEMENT_SUBSCRIPTION_KEY= MTN_DISBURSEMENT_API_KEY= \
       MTN_DISBURSEMENT_API_USER= \
       ORANGE_MERCHANT_KEY=dev ORANGE_CLIENT_ID=dev ORANGE_CLIENT_SECRET=dev
# The three MTN_DISBURSEMENT_* names were added on 2026-09-15 with
# `mtn_momo::refund` (RFC-0003 section 5). Empty is the right value here: no
# REAL MTN Disbursements credential exists in this project, and `refund`
# answers ProviderError::Config naming the blank one. (The e2e/demo stack sets
# stub values instead, aimed at a wiremock container -- `just gen-demo-keys`.)
# They must still be *set* —
# unset is an unresolved placeholder, which is the fatal error above.

# flags win over env vars
cargo run -p vpay-server -- \
  --config config/application.yml \
  --database-url postgres://vpay:vpay@localhost:5432/vpay \
  --oauth-signing-key-file ./secrets/oauth-signing-key.pem \
  --envelope-signing-key-file ./secrets/envelope-signing-key.seed \
  --envelope-signing-key-next-file ./secrets/envelope-signing-key-next.seed \
  --bind 127.0.0.1:8080 --log-format text
```

Every one of those flags has an env var — `VPAY_CONFIG`, `DATABASE_URL`,
`VPAY_OAUTH_SIGNING_KEY_FILE`, `VPAY_ENVELOPE_SIGNING_KEY_FILE`,
`VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE`, `VPAY_BIND`, `VPAY_LOG_FORMAT` — which is how
`compose.e2e.yml` drives the same binary; a test fails if one is renamed or
dropped. The Postgres those URLs point at is the one `just up` starts.

**Both modes call a payment rail** (this said "both binaries" until
2026-09-23; there has been one binary since 2026-09-07). `vpay-server` calls one when a merchant
confirms an intent; `vpay-server worker` runs the job loop
(`vpay_worker::run_loop`) that claims the `poll_charge` job the confirm
committed, asks the rail for the charge's status on a poll ladder, and commits
the charge, the intent and one event in a single transaction. It reaps leases
stranded by a crash at boot and on its own timer, and prints one `job loop
gauge` line a minute. Whether the rail either of them reaches is MTN, Orange or
a WireMock stub is a line in `config/application.yml`, and to date it has only
ever been a stub.

`--config` and `--database-url` are required by every mode and
`--oauth-signing-key-file`, `--envelope-signing-key-file` and
`--envelope-signing-key-next-file` by the serve mode alone (the worker issues
no tokens and seals no answers, and does not accept the flags); all are
genuinely consumed, and a missing one refuses to start before the port is
bound. **Each exits `78`** (`EX_CONFIG` — "fix your configuration"), in `serve` and in `worker`
alike, so a supervisor may read `78` as "the operator forgot something" and
`69` as "wait for Postgres". ~~Two of the three exit `78` and one does not:
a missing `--database-url` exits **`1`**, because `main` raises a bare
`anyhow` error there and `exit_code_for` has nothing to classify.~~
**Corrected 2026-09-10 (issue #87): that was true until this commit and is
not now.** `--database-url` raises a typed
`StartupError::MissingDatabaseUrl` from both call sites, and the two
subprocess cases that fail if either one reverts are `a_missing_database_url_is_exit_78_naming_the_problem` and its `worker::` twin in `backends/apps/vpay-server/tests/cli.rs`.
Measured by hand as well, on the shipping binary: `78` in both modes, with a
message naming `--database-url` and `DATABASE_URL`. The URL
a merchant's tokens carry comes from `Config`'s `deployment.public_base_url` in
the YAML, which the OP's issuer is derived from
(`vpay_api::op::issuer_for` → `{public_base_url}/v1/oauth`). There is no
`--public-base-url` flag: it was accepted, parsed and read by nothing, and was
removed on 2026-09-03, so a deployment that sets it now fails to start rather
than being silently ignored.

`--observability-bind` (`VPAY_OBSERVABILITY_BIND`, default `0.0.0.0:9090`) is a
second listener in **both** `serve` and `worker` modes (this said "both
binaries" until 2026-09-23), serving `GET /livez` (a static `ok`, the
liveness probe) and `GET /metrics` (Prometheus text). Neither is on the
`--bind` port, because that one is fronted by an Ingress and `/metrics` is an
operational map of the deployment. `/healthz` stays on 8080 and stays the
readiness probe. **Nothing has ever scraped `/metrics`** — every series it
exports is one a scrape _would_ find, never one anyone has watched over time.
See [`docs/status.md`](docs/status.md) and
[`docs/flows/configuration.md`](docs/flows/configuration.md).

### Known environment gotchas

- **Cypress binary.** The e2e specs (`frontends/tests/e2e`, run via
  `pnpm --filter @vpay/e2e run e2e`) need `pnpm exec cypress install`
  afterwards on a machine that can reach Cypress's CDN — its binary is not
  fetched by a plain `pnpm install` and is not present in every environment.
  In restricted networks, `CYPRESS_INSTALL_BINARY=0` lets the rest of the
  install proceed without it. `pnpm -r test` no longer touches Cypress at all
  (`@vpay/e2e`'s own test script is `e2e`, not `test`), so the ordinary unit
  test sweep works regardless of whether the binary is installed.
- **Rootless Docker.** `testcontainers` talks to `/var/run/docker.sock` by
  default. If your `docker` CLI uses a rootless context, point the tests at
  it: `DOCKER_HOST=unix:///run/user/$(id -u)/docker.sock cargo nextest run
--workspace`. The Postgres-backed suites need `postgres:16-alpine` pulled.
- **musl target.** `rustup target add x86_64-unknown-linux-musl` before
  `just build-dist`. `backends/Dockerfile` builds the host's _implicit_ musl
  target rather than hardcoding the x86_64 triple
  ([ADR-0014](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0014-builder-host-musl-triple.md)).
- **A stale `pgdata` volume.** The demo shop's database is created once, from
  Postgres's entrypoint, on an empty data directory. A volume from before the
  shop landed has no `shop` database and `vpay-shop` dies in `zen migrate
deploy`. `just demo-down` removes volumes, which is the fix.

## Documentation

Start with [CONTRIBUTING.md](CONTRIBUTING.md), then read the code and tests for
the change you are making. [docs/status.md](docs/status.md) states the current
limits. [docs/README.md](docs/README.md) indexes optional API, flow, runbook,
and decision references. [AGENTS.md](AGENTS.md) contains the full policy for
high-risk changes.

For a readable, illustrated guide to vpay as a whole, see the human
documentation at **[vpay-oss.vaam.store](https://vpay-oss.vaam.store)**
([vaam-apps/vpay-docs](https://github.com/vaam-apps/vpay-docs)). It covers
what vpay is, how a payment moves, how to integrate and how to operate it. It
describes one vpay **release** at a time and names that release on every page.
It is summarised from this repository's `docs/`, which stays the source of
truth: where the two disagree, this repository is right.

## Licence

Apache-2.0. See [LICENSE](LICENSE).

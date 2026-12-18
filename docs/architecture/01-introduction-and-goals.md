# 1. Introduction and goals

vpay is a payment gateway for Central Africa. Merchants integrate it the way
they integrate Stripe: the same object model, the same idempotency rules and
the same webhook signatures. Underneath, it talks to mobile-money rails, which
behave nothing like cards.

vpay is in live testing, not generally available.

## Quality goals

| Priority | Goal                                         | What it means here                                                                                                                                                                |
| -------- | -------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1        | Never lose track of a payer's money          | A payer never acts on a transaction vpay cannot name later. One charge per intent. Only the rail's status read moves money; a callback is a hint.                                 |
| 2        | Never claim a feature works when it does not | Unwritten code returns `NotImplemented`, and [`schemas/not-implemented.md`](../../schemas/not-implemented.md) declares it. `verify-status` fails the build when the two disagree. |
| 3        | Authenticated messages, not tokens           | Every `/v1` request and answer is a signed message (COSE_Sign1, Ed25519). TLS is rustls only.                                                                                     |
| 4        | A new rail is an adapter, not a core change  | The core branches on a rail's declared capabilities, never on its code. One conformance suite runs against every adapter.                                                         |

## Stakeholders

| Who                 | What they need from vpay                                                                            |
| ------------------- | --------------------------------------------------------------------------------------------------- |
| Merchant developers | A Stripe-shaped `/v1` API, SDKs, and signed webhooks they can verify                                |
| Payers              | A checkout page, in a browser or opened from an app, that pays on their rail                        |
| Staff               | A dashboard that shows payments and does not change them                                            |
| Operators           | One image, a Helm chart, and runbooks for the alerts it raises                                      |
| Contributors        | The rules in [docs/engineering-rules.md](../engineering-rules.md), enforced by `cargo xtask verify` |

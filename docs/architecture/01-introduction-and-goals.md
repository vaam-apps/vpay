# 1. Introduction and goals

vpay is a payment gateway for Central Africa. Merchants integrate it as they integrate Stripe: the same object model,
idempotency rules and webhook signatures. Underneath it talks to mobile-money rails, which behave nothing like cards. It
is in live testing, not generally available.

## Quality goals, in priority order

1. **Never lose track of a payer's money.** A payer never acts on a transaction vpay cannot name later. One charge per intent. Only the rail's status read moves money; a callback is a hint.
2. **Never claim a feature works when it does not.** Unwritten code returns `NotImplemented`, declared in [`schemas/not-implemented.md`](../../schemas/not-implemented.md); `verify-status` fails the build when they disagree.
3. **Authenticated messages, not tokens.** Every `/v1` request and answer is a signed message (COSE_Sign1, Ed25519). TLS is rustls only.
4. **A new rail is an adapter, not a core change.** The core branches on declared capabilities, never a rail's code. One conformance suite runs against every adapter.

## Stakeholders

- Merchant developers: a Stripe-shaped `/v1` API, SDKs, and signed webhooks they can verify.
- Payers: a checkout page, in a browser or opened from an app, that pays on their rail.
- Staff: a dashboard that shows payments and does not change them.
- Operators: one image, a Helm chart, and runbooks for the alerts it raises.
- Contributors: the rules in [engineering-rules.md](../engineering-rules.md), enforced by `cargo xtask verify`.

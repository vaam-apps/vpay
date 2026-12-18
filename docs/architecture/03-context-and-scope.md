# 3. Context and scope

vpay sits between a merchant's backend and the mobile-money rails. Payers and staff reach it through its own web apps.

![vpay and the people and systems around it](figures/context.svg)

## What crosses each boundary

- `/v1`, in: a merchant's request, a COSE_Sign1 message under its Ed25519 key. vpay keeps only the public key.
- Webhooks, out: Stripe's event types, signed with `Vpay-Signature` (HMAC-SHA256), delivered at least once with retries.
- `/v1/browser`, in: a payer's browser, with its own credential model and route table.
- `/dash/v1`, in: a signed-in staff member's reads.
- `/mcp/v1`, in: agents, where a deployment names the `mcp` surface (ADR-0033).
- `/provider/{code}/callback`, in: a rail's callback. Identifiers only; at most it brings the next status read forward.
- Rail APIs, out: a charge submit, then status reads until the rail gives a final answer.

The HTTP surfaces and their credentials are in [the API pages](../api/README.md). The webhook scheme is in
[webhooks](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/webhooks.md).

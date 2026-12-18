# What each test file covers

- `src/env.ts`: configuration, with no defaults for the two credential-shaped variables.
- `src/preflight.ts`: the skip-proof gate.
- `src/client.ts`: the one place a `Stripe` client is built and the only place a cast appears. Each cast is something a TypeScript merchant must write, so the tests stay cast-free.
- `src/lifecycle.compat.test.ts`: create, retrieve, cursor paging, `autoPagingToArray`, cancel, confirm to `processing`, `expand` accepted and ignored through stripe-node's indexed array encoding, and a bounded poll to `succeeded`.
- `src/webhooks.compat.test.ts`: a delivery the receiver recorded, verified with `stripe.webhooks.constructEvent`, and refused for a tampered body or wrong secret.

Continued in [the second half](layout-more.md). Back to the [suite](../README.md).

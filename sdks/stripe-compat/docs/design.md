# Why it cannot skip, and why out of process

**It cannot skip.** `src/preflight.ts` is a vitest `globalSetup` that fails the run when no vpay answers `/healthz` or the
`client_id` and key are not the registered pair. A suite that skips itself when the stack is down reports `ok` with zero
cases ([AGENTS.md](../../../AGENTS.md)). The script is `compat`, not `test`, so the `web` job's `pnpm -r test` (no stack) does not
pick it up; CI runs it in `e2e (compose)`, after Cypress.

**Why out of process.** Half of what it proves is header behaviour through the real router (the `request-id` mirror,
`stripe-should-retry`, the responses that never reach the error renderer), and a mock in a shipping path is forbidden
([ADR-0006](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0006-no-mocks-in-main-processes.md)).

Back to the [suite](../README.md).

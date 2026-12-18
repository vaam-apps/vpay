# The two machine-checked rules

## 1. No test doubles in shipping processes

No mock, fake, stub or dummy may be reachable from `vpay-server`, the one shipping binary, in any mode (`serve`, `worker`,
`staff`).

- `vpay-testkit`, `wiremock`, `testcontainers`, `mockall` and `fake` may appear **only** under `[dev-dependencies]`.
- A stub rail is a **WireMock host in configuration** (`compose.yml`), reached over HTTP as a real rail is. Never a linked implementation or a conditionally compiled variant.
- `cargo xtask verify-no-mocks` fails the build otherwise.

Why: a mock compiled into the server is a code path that exists only outside production. It diverges silently, so "passes
in CI, breaks in prod" becomes structurally possible.

## 2. Never claim a feature is done when it is not

- Unwritten code returns `ProviderError::NotImplemented("<crate>::<fn>")`, never a plausible success, an empty list or a zero.
- Every such token appears in `schemas/not-implemented.md`. `cargo xtask verify-status` fails in both directions.
- Tests for unbuilt behaviour are `#[ignore = "not implemented: … — see docs/status.md"]`, so a green run never overstates coverage.
- When you finish something, update `schemas/not-implemented.md` in the same commit. A list that lags is worse than none.

Unsure whether it is done? Would a test fail if it broke? If not, it is not done.

Back to the [rules](../engineering-rules.md).

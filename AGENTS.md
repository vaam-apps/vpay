# AGENTS.md

vpay: a Stripe-shaped payment API over mobile-money rails; one Rust binary, `vpay-server`. First change:
[CONTRIBUTING.md](CONTRIBUTING.md).

## Commands

`cargo xtask ci` before every pull request; `cargo xtask verify` runs the gates. Every task is a job in `.xtask/src/tasks/`;
add no bash script. See [docs/checks.md](docs/checks.md).

## Rules

1. No test double is reachable from `vpay-server`. A stub rail is a WireMock host (`verify-no-mocks`).
2. Never claim a feature is done when it is not. Unwritten code returns `ProviderError::NotImplemented("<crate>::<fn>")`, declared in [schemas/not-implemented.md](schemas/not-implemented.md).
3. Rails live behind the port. Never branch on a provider code outside `backends/crates/vpay-adapter-*`.
4. No environment branching. A profile selects a config file, never a code path.
5. Money is integer minor units. Floating-point arithmetic is denied.
6. Persist the rail's reference before a payer can act. One charge per intent. Callbacks are hints: only the status read moves money.
7. Never edit a migration that has shipped. Add a new one.
8. An accepted ADR is not edited. A new ADR supersedes it.
9. The pull request title is a Conventional Commit: it becomes the commit on `master`.

Before a pull request: does anything I wrote imply something works that I have not seen work? Fix the claim.

## Read before a high-risk change

[docs/architecture/](docs/architecture/README.md), [docs/engineering-rules.md](docs/engineering-rules.md),
[docs/engineering-rules.agent.md](docs/engineering-rules.agent.md), [schemas/](schemas/).

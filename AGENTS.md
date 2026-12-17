# AGENTS.md

vpay is a payment gateway with a Stripe-shaped API over mobile-money rails. One
Rust binary, `vpay-server`, runs the API, the worker and the staff commands.
Next.js apps serve the checkout page and the dashboard, and `sdks/` holds the
merchant SDKs. For a first change, read [CONTRIBUTING.md](CONTRIBUTING.md).

## Commands

```bash
cargo xtask verify    # the gates; each one fails the build
cargo xtask fmt       # format everything
cargo xtask ci        # CI's self-checks, rust, web and supply-chain steps; run before every pull request
cargo xtask test      # needs Docker: the Postgres suites use testcontainers
cargo xtask test-e2e  # needs Docker and Cypress's binary
cargo xtask jobs      # every job
```

Every task is a `cargo xtask` job. There is no justfile and no bash script to add: write the
job in `.xtask/src/tasks/`. See [docs/checks.md](docs/checks.md).

## Rules

1. No test double is reachable from `vpay-server`. A stub rail is a WireMock
   host in configuration (`verify-no-mocks`).
2. Never claim a feature is done when it is not. Unwritten code returns
   `ProviderError::NotImplemented("<crate>::<fn>")`, and
   [schemas/not-implemented.md](schemas/not-implemented.md) declares it
   (`verify-status`).
3. Rails live behind the port. Never branch on a provider code outside
   `backends/crates/vpay-adapter-*`.
4. No environment branching. A profile selects a config file, never a code
   path.
5. Money is integer minor units. Floating-point arithmetic is denied.
6. Persist the rail's reference before a payer can act. One charge per intent.
   Callbacks are hints: only the status read moves money.
7. Never edit a migration that has shipped. Add a new one.
8. An accepted ADR is not edited. A new ADR supersedes it.
9. The pull request title is a Conventional Commit: it becomes the commit on
   `master`.

Before you open a pull request, ask: does anything I wrote imply something works
that I have not seen work? If so, fix the claim.

## Read before a high-risk change

- [docs/architecture/](docs/architecture/README.md): the parts and the
  decisions.
- [docs/engineering-rules.md](docs/engineering-rules.md): the standards and the
  conventions for money, rails, authentication, wire types and the UI.
- [docs/engineering-rules.agent.md](docs/engineering-rules.agent.md): the traps
  that cost an agent time, and how a release works.
- [schemas/](schemas/): the data the gates read. The ADRs, the design notes
  and the status history are in the maintainers' private records.

# Contributing to vpay

## Safe first change

Start with a small, scoped change: a documentation correction, test improvement,
isolated UI change, or bug with an existing failing test. Read
[schemas/not-implemented.md](schemas/not-implemented.md), the code you will change, and its adjacent
tests.

Before changing rails, authentication, payment state transitions, migrations,
schema changes, or public wire types, read [AGENTS.md](AGENTS.md).

## Rules that always apply

- Do not make unfinished behavior look successful. Keep
  `ProviderError::NotImplemented(...)` and its matching
  `schemas/not-implemented.md` declaration until behavior is proven.
- Do not add mocks, fakes, or stubs reachable from `vpay-server`. Rail tests use
  WireMock over HTTP.
- Do not edit an existing migration. Add a new one.
- Do not use floating-point money, environment-specific code paths, or
  provider-code branching outside adapters.
- Add or update a test that fails when the behavior regresses.

## Verify

Run before review:

```bash
cargo xtask fmt
cargo xtask ci
```

Also run `cargo xtask test-storybook` for checkout, story, or theme changes; `cargo xtask
test-e2e` for browser-flow changes; `cargo xtask helm-check` for Helm changes; and
`cargo xtask docs-check-citations` when adding or changing a GitHub PR, issue, or CI
run citation.

## Documentation

Update documentation only when a public contract, operator procedure, or
cross-component invariant changes. Keep ordinary implementation detail in code
and tests. Update `schemas/not-implemented.md` only when a machine-checked
`NotImplemented` declaration changes.

## Go deeper

Read [AGENTS.md](AGENTS.md) before changing money, persistence, rails,
authentication, public API or wire types, the UI system, or dependencies.

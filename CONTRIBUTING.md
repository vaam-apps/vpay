# Contributing to vpay

**A safe first change** is small and scoped: a documentation correction, a test improvement, an isolated UI change, or a
bug with an existing failing test. Read [schemas/not-implemented.md](schemas/not-implemented.md), the code you will change
and its adjacent tests. Before changing rails, authentication, payment state transitions, migrations, schema or public
wire types, read [AGENTS.md](AGENTS.md).

## Rules that always apply

- Do not make unfinished behaviour look successful. Keep `ProviderError::NotImplemented(...)` and its `schemas/not-implemented.md` declaration until the behaviour is proven.
- No mocks, fakes or stubs reachable from `vpay-server`. Rail tests use WireMock over HTTP.
- Never edit an existing migration. Add a new one.
- No floating-point money, environment-specific code paths, or provider-code branching outside adapters.
- Add or update a test that fails when the behaviour regresses.

## Verify

```bash
cargo xtask fmt
cargo xtask ci
```

Also run `cargo xtask test-storybook` for checkout, story or theme changes; `cargo xtask test-e2e` for browser-flow
changes; `cargo xtask helm-check` for Helm changes; and `cargo xtask docs-check-citations` when you add or change a GitHub
PR, issue or CI run citation.

## Documentation

Update documentation only when a public contract, operator procedure or cross-component invariant changes. Keep ordinary
implementation detail in code and tests. Update `schemas/not-implemented.md` only when a machine-checked `NotImplemented`
declaration changes.

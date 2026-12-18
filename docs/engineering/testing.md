# Testing

- Rust unit: `cargo nextest`, alongside the code.
- Rust doctests: `cargo test --doc` (`cargo xtask test-doc`), in `///` examples.
- Rust integration: testcontainers, in `backends/tests/integration`.
- Adapter conformance: one shared suite, in `backends/tests/conformance`.
- TS unit: vitest, alongside the code.
- Browser e2e: Cypress against `compose.e2e.yml`, in `frontends/tests/e2e`.

**The conformance suite is one suite, parameterised over every adapter.** Adding a rail means making it pass, not writing a
new suite. Rail-specific conformance tests mean the port leaked.

Do not stub inside the browser in Cypress. The rails are stubbed at the infrastructure layer, so the app under test is the
app that ships.

Back to the [rules](../engineering-rules.md).

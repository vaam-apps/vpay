# Standards

Six standards, with rationale, enforcement and what only a reviewer can judge, in [ADR-0016](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0016-engineering-standards.md).
Apply these on **every** change:

1. **Errors.** A library crate's failures are `thiserror` enums, each with one `impl vpay_core::error::Classify`. A layer consuming several crates `#[from]`s them and delegates. `anyhow` only in `backends/apps/*` `main()` and `[dev-dependencies]`. ([ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0011-error-modelling.md), `verify-errors`)
2. **Adapters.** A rail is reached only through `ProviderAdapter`, and its failures are mapped into `FailureCode`/`ProviderError`, never flattened into a `String`. ([ADR-0002](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0002-provider-port.md))
3. **serde.** Every type deriving `Serialize`/`Deserialize` under `backends/crates/*/src` carries `#[serde(rename_all = "snake_case")]`, or renames every field and variant itself, or has a row with a reason in ADR-0016's exemption table. `rename_all` is about _our_ wire; a rail's casing is the rail's. (`verify-serde`, checked both directions)

Continued: [standards 4 to 6](standards-more.md). Back to the [rules](../engineering-rules.md).

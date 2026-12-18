# The gates

`cargo xtask verify` runs these in order and stops at the first failure.

- `verify-no-mocks`: a test double is reachable from `vpay-server`.
- `verify-status`: a `NotImplemented` that `schemas/not-implemented.md` does not declare.
- `verify-errors`: an error type with no class, or `anyhow` outside the binaries.
- `verify-sdk-parity`: the SDK parity matrix and the SDKs disagree.
- `verify-links`: a relative link in a tracked `.md` file that does not resolve.
- `verify-npm-scope`: a publishable npm package that is not `@vaam-apps/vpay-*`.
- `check-schema`: `schemas/vpay.cstack` does not type-check, or the dashboard client no longer generates from it.
- `verify-serde`: a serialisable type with no `snake_case` rule.
- `verify-repositories`: code outside `vpay-db` names a concrete repository.
- `verify-toolchain`: `backends/Dockerfile` and `rust-toolchain.toml` name different compilers.
- `verify-ui`: a UI convention is broken (palette colours, daisyUI 4 classes and so on).
- `verify-migrations`: a shipped migration was edited.
- `verify-versions`: the versions release-please owns disagree.
- `verify-privacy-inventory`: a database column the privacy inventory does not classify.
- `verify-doc-counts`: a number in a document that no longer matches the tree.
- `verify-security-inventory`: the security inventory and the code disagree.
- `verify-mcp-parity`: the MCP tools and their documentation disagree.

Back to the [checks](checks.md).

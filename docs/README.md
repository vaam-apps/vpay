# Documentation

Read only the page that answers your question. The guide for people is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store).
The ADRs, plans and design notes are in the maintainers' private records.

## How vpay works

- How to run it on your machine: [get-started.md](get-started.md)
- How requests are signed: [authentication.md](authentication.md)
- How the rails compare: [rail-matrix.md](rail-matrix.md)
- What is built and what is not: [status.md](status.md)
- What vpay is, its parts and decisions: [architecture/](architecture/README.md)
- How a payment moves from intent to webhook: [payments.md](payments.md)
- How a rail plugs in: [rails.md](rails.md)
- The HTTP surfaces: [api/](api/README.md)
- What is not built yet, and the open choices: [ROADMAP.md](../ROADMAP.md)
- The rules every change follows: [engineering-rules.md](engineering-rules.md)

## The data the gates read

These files hold tables a gate reads; code that disagrees with one fails the build.

- [not-implemented.md](../schemas/not-implemented.md): `verify-status`
- [sdk-parity.md](../schemas/sdk-parity.md): `verify-sdk-parity`
- [mcp-parity.md](../schemas/mcp-parity.md): `verify-mcp-parity`
- [serde-exemptions.md](../schemas/serde-exemptions.md): `verify-serde`
- [security-inventory.yaml](../schemas/security-inventory.yaml): `verify-security-inventory`
- [privacy-inventory.yaml](../schemas/privacy-inventory.yaml): `verify-privacy-inventory`
- [operator-sql/](../deploy/operator-sql/): vpay-db and integration tests

For a safe first change, start with [CONTRIBUTING.md](../CONTRIBUTING.md).

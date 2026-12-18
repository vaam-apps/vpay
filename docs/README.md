# Documentation

Read only the page that answers your question. The guide for people, one
release at a time, is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store).
The maintainers keep the ADRs, the status history, the plans and the design
notes in their private records.

## How vpay works

| Question                                    | Page                                         |
| ------------------------------------------- | -------------------------------------------- |
| How to run it on your machine               | [get-started.md](get-started.md)             |
| How requests are signed                     | [authentication.md](authentication.md)       |
| How the rails compare                       | [rail-matrix.md](rail-matrix.md)             |
| What is built and what is not               | [status.md](status.md)                       |
| What vpay is, its parts and its decisions   | [architecture/](architecture/README.md)      |
| How a payment moves from intent to webhook  | [payments.md](payments.md)                   |
| How a rail plugs in                         | [rails.md](rails.md)                         |
| The HTTP surfaces                           | [api/](api/README.md)                        |
| What is not built yet, and the open choices | [ROADMAP.md](../ROADMAP.md)                  |
| The rules every change follows              | [engineering-rules.md](engineering-rules.md) |

## The data the gates read

These files hold tables, not prose. Each gate reads one of them, and a change
that makes the code disagree with its file fails the build.

| File                                                          | Read by                           |
| ------------------------------------------------------------- | --------------------------------- |
| [not-implemented.md](../schemas/not-implemented.md)           | `verify-status`                   |
| [sdk-parity.md](../schemas/sdk-parity.md)                     | `verify-sdk-parity`               |
| [mcp-parity.md](../schemas/mcp-parity.md)                     | `verify-mcp-parity`               |
| [serde-exemptions.md](../schemas/serde-exemptions.md)         | `verify-serde`                    |
| [security-inventory.yaml](../schemas/security-inventory.yaml) | `verify-security-inventory`       |
| [privacy-inventory.yaml](../schemas/privacy-inventory.yaml)   | `verify-privacy-inventory`        |
| [operator-sql/](../deploy/operator-sql/)                      | the vpay-db and integration tests |

For a safe first change, start with [CONTRIBUTING.md](../CONTRIBUTING.md).

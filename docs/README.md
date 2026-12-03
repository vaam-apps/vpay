# Documentation

Read only the page that answers your question. The guide for people, one
release at a time, is at [vpay-oss.vaam.store](https://vpay-oss.vaam.store).
The maintainers keep the status history, the plans, the design notes and most
ADRs in their private records.

## How vpay works

| Question                                   | Page                                                          |
| ------------------------------------------ | ------------------------------------------------------------- |
| What vpay is, its parts and its decisions  | [architecture/](architecture/README.md)                       |
| How a payment moves from intent to webhook | [payments.md](payments.md)                                    |
| How a rail plugs in                        | [rails.md](rails.md)                                          |
| The HTTP surfaces                          | [api/](api/README.md), [api/mcp-parity.md](api/mcp-parity.md) |
| What each SDK supports                     | [sdks/parity.md](sdks/parity.md)                              |
| What is not built yet                      | [status.md](status.md)                                        |
| The rules every change follows             | [engineering-rules.md](engineering-rules.md)                  |

## Pages the code reads or names

These stay here because a gate, a test, an alert or a boot message points at
them.

| Area           | Pages                                                                                                                                                                                                                                                                     |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Decisions      | [adr/](adr/): the 15 ADRs the security inventory and `verify-serde` read                                                                                                                                                                                                  |
| Flows          | [webhooks](flows/webhooks.md), [errors](flows/errors.md), [configuration](flows/configuration.md), [sdlc](flows/sdlc.md), [emergency changes](flows/emergency-changes.md), [Notch Pay adapter](flows/adapter-notchpay.md)                                                 |
| Runbooks       | [runbooks/](runbooks/README.md): the ones the alerts link to, the two the tests read, and the security runbooks                                                                                                                                                           |
| Security       | [security/](security/README.md), [privileged access](security/privileged-access-matrix.md), [Notch Pay threat model](security/threat-models/notchpay.md), [security assets](reference/security-asset-inventory.md), [personal data](reference/personal-data-inventory.md) |
| Rail callbacks | [RFC-0014](rfc/0014-verifying-rail-callbacks.md)                                                                                                                                                                                                                          |

For a safe first change, start with [CONTRIBUTING.md](../CONTRIBUTING.md).

# Architecture

vpay's architecture, in the arc42 template: one file per section. This is the
small version. The maintainers keep the long design notes in their private
records.

| Section                                                   | Holds                                                    | Last checked against the code |
| --------------------------------------------------------- | -------------------------------------------------------- | ----------------------------- |
| [1. Introduction and goals](01-introduction-and-goals.md) | What vpay is for, its quality goals, who uses it         | 2026-12-03                    |
| [3. Context and scope](03-context-and-scope.md)           | vpay as a black box: its users and the systems around it | 2026-12-03                    |
| [5. Building block view](05-building-block-view.md)       | The deployable parts, and the crates of the server       | 2026-12-03                    |
| [9. Architecture decisions](09-architecture-decisions.md) | The index of the ADRs                                    | 2026-12-03                    |
| [12. Glossary](12-glossary.md)                            | The words these pages use                                | 2026-12-03                    |

The other sections have no page yet. How a payment moves is in
[docs/payments.md](../payments.md), and how a rail plugs in is in
[docs/rails.md](../rails.md).

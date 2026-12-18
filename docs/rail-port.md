# The provider port

`ProviderAdapter` is in `backends/crates/vpay-provider/src/lib.rs`.

- `submit`: send the charge. A duplicate submit of the same reference reports `Submitted`, never an error.
- `query_status`: the authoritative status read. It must work as long as the charge exists.
- `parse_callback`: read identifiers, never a status. Synchronous, so it cannot call the network.
- `verify_callback`: optional. Decide whether a callback is the rail's own. Even a verified callback moves no money.
- `refund`: optional, when the adapter declares `supports_refunds`.
- `capabilities`: the static declaration the core reads instead of naming a rail.

A method a rail does not support answers `ProviderError::Unsupported`. One it supports but vpay has not built answers
`NotImplemented`, listed in [schemas/not-implemented.md](../schemas/not-implemented.md).

Back to [how a rail plugs in](rails.md).

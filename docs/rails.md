# How a rail plugs in

A rail is a payment network such as MTN MoMo, Orange Money or Notch Pay. Each
one is an adapter crate behind one interface, the provider port. The core
decides what a payment means; the adapter decides how to say it on the wire.

## Push and redirect

The core picks the flow from a capability the adapter declares
(`ProviderFlow`), never from the rail's name.

|                                       | Push (MTN MoMo)                             | Redirect (Orange Money)                                   |
| ------------------------------------- | ------------------------------------------- | --------------------------------------------------------- |
| How the payer acts                    | A prompt on their handset; they enter a PIN | A redirect to the rail's page; they enter a one-time code |
| Status after `confirm`                | `processing`                                | `requires_action`                                         |
| Can the payer act before vpay writes? | Yes                                         | No                                                        |

The last row is why vpay commits the reference before a push submit, and
commits the rail's token before it redirects a payer.

## The port

The interface is `ProviderAdapter` in `backends/crates/vpay-provider/src/lib.rs`.
Its main methods:

| Method            | What it must do                                                                                     |
| ----------------- | --------------------------------------------------------------------------------------------------- |
| `submit`          | Send the charge. A duplicate submit of the same reference reports `Submitted`, never an error.      |
| `query_status`    | The authoritative status read. It must work for as long as the charge exists.                       |
| `parse_callback`  | Read identifiers from a callback, never a status. It is synchronous, so it cannot call the network. |
| `verify_callback` | Optional. Decide whether a callback is the rail's own. Even a verified callback moves no money.     |
| `refund`          | Optional, when the adapter declares `supports_refunds`.                                             |
| `capabilities`    | The static declaration the core reads instead of naming a rail.                                     |

A method a rail does not support answers `ProviderError::Unsupported`. A method
the rail supports but vpay has not built answers `NotImplemented`, and
[schemas/not-implemented.md](../schemas/not-implemented.md) lists it.

## Limits and gotchas

- `if provider == "mtn_momo"` outside `backends/crates/vpay-adapter-*` is a
  defect. Fix the port, not the caller.
- One conformance suite, `backends/tests/conformance`, runs against every
  adapter. A new rail passes it; it does not get its own suite.
- In tests, a stub rail is a WireMock host reached over HTTP, never code linked
  into the server.

## Related

- [How a payment works](payments.md)
- [Notch Pay's adapter](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/adapter-notchpay.md)
- [Architecture decisions](architecture/09-architecture-decisions.md)

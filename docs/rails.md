# How a rail plugs in

A rail is a payment network (MTN MoMo, Orange Money, Notch Pay). Each is an adapter crate behind one interface, the provider
port. The core decides what a payment means; the adapter decides how to say it on the wire.

## Push and redirect

The core picks the flow from a capability the adapter declares (`ProviderFlow`), never from the rail's name.

- **Push (MTN MoMo).** The payer gets a prompt on their handset and enters a PIN. Status after `confirm`: `processing`. The payer can act before vpay writes.
- **Redirect (Orange Money).** The payer is sent to the rail's page and enters a one-time code. Status after `confirm`: `requires_action`. The payer cannot act before vpay writes.

That last point is why vpay commits the reference before a push submit, and the rail's token before it redirects a payer.

The interface and its methods: [the provider port](rail-port.md).

`if provider == "mtn_momo"` outside `backends/crates/vpay-adapter-*` is a defect: fix the port, not the caller. One
conformance suite, `backends/tests/conformance`, runs against every adapter, and a new rail passes it rather than getting
its own. In tests a stub rail is a WireMock host over HTTP, never code linked into the server.

Related: [how a payment works](payments.md), [Notch Pay adapter](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/adapter-notchpay.md),
[architecture decisions](architecture/09-architecture-decisions.md).

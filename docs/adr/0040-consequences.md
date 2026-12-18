# 0040: consequences and what is not decided

The decision is in [ADR 0040](0040-tauri-checkout-confirms-mobile-money-natively.md).

## Consequences

- Good: no browser, cookie or page on mobile; one set of rules (number,
  operators, wording, outcomes) in Rust for every host; the fleet is switched
  by a Helm value, not an app release.
- Good: the sheet needs only the publishable key and the session's client
  secret, the same two values the hosted page uses. No merchant key reaches the
  device.
- Bad: Orange Money (redirect flow) is not payable natively until vpay offers
  it as a push rail. This is a server decision, not an SDK one.
- Bad: the wait is repeated reads, not a push. vpay has no stream a client can
  subscribe to (no SSE, WebSocket or long-poll route exists today). A
  client-secret-authorised stream on the payment intent would cut the payer's
  data use; it is a separate server change.
- Bad: the Kotlin and Swift sheets, and desktop's loopback return, are not
  driven on a device in this change. See `schemas/sdk-parity.md`.

## Not decided here

- Desktop's loopback server and redirect (the owner's "server + web + redirect").
- A status stream for clients (SSE or WebSocket) on the browser surface.
- A WebAssembly build of the core for the web host.

Back to [ADR 0040](0040-tauri-checkout-confirms-mobile-money-natively.md).

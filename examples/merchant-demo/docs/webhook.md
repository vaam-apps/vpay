# The webhook check

The demo polls the `wiremock-webhook` journal (`GET /__admin/requests`) for up to 30 seconds for a POST with a `Vpay-Event-Id` **and** a body naming this intent. Without the intent id, one payment could pass on another's webhook. It checks `Stripe-Signature` equals `Vpay-Signature`, then verifies the recorded bytes with `vpay_sdk::webhooks::verify` (never re-serialised, because the signature covers bytes) and asserts the event `type`.

A delivery that arrives and does not verify fails the demo louder than one that never arrives, because vpay is then signing
something a merchant cannot check.

The destination is configuration: `gen-demo-keys` writes a `webhooks:` block pointing at
`http://wiremock-webhook:8080/webhooks`, and `compose.e2e.yml` runs that receiver.

Back to the [demo](../README.md).

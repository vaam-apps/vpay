# Raw HTTP, over a sealing CLI

`curl` cannot call `/v1`: every request and answer is a COSE_Sign1 message, and the signature is the body, even for a
`GET` ([signed-transport](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/signed-transport.md), [ADR-0035](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0035-v1-is-a-signed-message-not-a-token.md)).
This walkthrough uses [`vpay-call.mjs`](../../sdks/nodejs/scripts/vpay-call.mjs), which calls the Node SDK's own sealing path.

Bodies are **form-encoded**, inside the signed message.

Pages:

- [Sign the call](sign.md): the keys and the CLI
- [Idempotency](idempotency.md)
- [Create, retrieve, list and cancel](intents.md)
- [Confirm](confirm.md) and [its other answers](confirm-errors.md)

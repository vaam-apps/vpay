# How a call is signed

`/v1` accepts no API key and this SDK sends no token: it only seals
([ADR-0035](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0035-v1-is-a-signed-message-not-a-token.md)).
A merchant is a registered Ed25519 public key (`merchant_clients[].cose_keys` in vpay's configuration); vpay finds you
by the key that signed. A deployment that permits `machine_tokens` also accepts a bearer token from other callers; this
SDK does not speak that half.

1. **Seal.** The SDK builds a COSE_Sign1 message over the payload and binds the audience, method, route template, path
   parameters, canonical query, the operation's contract digest, the payload type and the `Idempotency-Key`. The message
   is the request body, even for a `GET`.
2. **Send.** On `node:http`/`node:https`, because `fetch` refuses a body on `GET`. One attempt: the SDK never retries a signed request.
3. **Open.** The answer is COSE_Sign1 too. The SDK verifies it under `serverKeys.current` or `serverKeys.next`, and against this request and status, before it reads any JSON.
   - Not sealed at all (vpay's coarse `401`, a proxy's error page): `VpayUnsignedResponseError`.
   - Claims to be sealed and does not verify: `VpayUnverifiedResponseError`.

The sealing is `sdks/rust/wasm`, built with `wasm-bindgen --target nodejs`, not TypeScript. Your private key goes in as a seed (the module signs) or stays in Node behind a
`crypto.KeyObject` or a `signer` callback, so the module only sees the bytes to sign.

Back to the [SDK](../README.md).

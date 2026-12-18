# Configuration

- `baseUrl`: required, e.g. `https://api.vpay.example`.
- `clientId`: required, your registered `client_id`. Not sent: vpay resolves the merchant from the signing key.
- `privateKey`: exactly one of this and `signer`. An Ed25519 key as the 32-byte seed (bytes or unpadded base64url), PKCS#8 PEM, or a `crypto.KeyObject`. RSA or P-256 is a `VpayConfigError`. Never logged or serialized.
- `signer`: `{ publicKey, sign(tbs) }` for a key this process cannot read (KMS, HSM). `sign` gets the exact bytes and returns the 64-byte pure-Ed25519 signature. A signature that does not verify under `publicKey` is refused before sending, with the cause.
- `serverKeys`: required, `{ current, next? }`, 32 bytes each. An answer sealed by any other key is refused. Pin `next` before vpay rotates, so rotation is not a flag day.
- `audience`: default `baseUrl`. What every signature is addressed to: vpay's `deployment.public_base_url`.
- `timeoutMs`: default `30000`, for every call.
- `agent`: an `http.Agent`/`https.Agent` for a proxy or pool. There is no `fetch` option.

When your server reaches vpay by an internal name, read [`baseUrl` against `audience`](audience.md).

Back to the [SDK](../README.md).

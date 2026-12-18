# Configuration

`Client::builder(base_url)` plus these setters. `build()` validates and returns `ConfigError` before the network is touched.

- `.credentials(..)`: required. `Credentials::ed25519_seed(client_id, &seed)?`, `ed25519_seed_base64url(client_id, text)`, or `ed25519_external(client_id, &public_key, sign)` for a key in a KMS. The `client_id` is **not sent**: vpay finds the merchant by the key that verified.
- `.server_keys(..)`: required. `ServerKeys::new(current, next)` or `from_base64url(..)`. An answer under any other key is `Error::Unverified`. No default, no trust on first use.
- `.audience(..)`: defaults to the base URL. See [reaching vpay by an internal URL](audience.md).
- `.timeout(..)`: 30 s, for every call.

`Credentials`, `Client` and `ClientBuilder` have hand-written `Debug`s that print the `client_id` and the **public** key and
nothing that could sign. [`tests/debug_redaction.rs`](../tests/debug_redaction.rs) fails if one becomes a derive.

Back to the [SDK](../README.md).

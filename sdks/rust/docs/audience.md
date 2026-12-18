# Reaching vpay by an internal URL

`base_url` is where this process sends the request. `.audience(..)` is what vpay calls itself: its
`deployment.public_base_url` without a trailing slash (`vpay_api::envelope::audience_for`). They coincide only when you
reach vpay at the URL it publishes. The signature binds a configured name, never the `Host`, so a request signed for one
deployment cannot be replayed at another that shares a key. A mismatch has no symptom but the coarse `401`.

```rust
# use vpay_sdk::{Client, Credentials, ServerKeys};
# fn demo(credentials: Credentials, keys: ServerKeys) -> Result<(), vpay_sdk::ConfigError> {
let client = Client::builder("http://vpay-server:8080")
    .credentials(credentials)
    .server_keys(keys)
    .audience("https://api.vpay.example")
    .build()?;
# let _ = client;
# Ok(())
# }
```

Back to the [SDK](../README.md).

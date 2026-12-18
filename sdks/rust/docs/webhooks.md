# Webhook verification

```rust,no_run
use std::time::Duration;
use vpay_sdk::webhooks::{self, DEFAULT_TOLERANCE};

# fn handle(raw_body: &[u8], signature_header: &str, secret: &str)
#     -> Result<(), Box<dyn std::error::Error>> {
// Use the RAW body: re-serialising breaks the HMAC.
let event = webhooks::verify(raw_body, signature_header, secret, DEFAULT_TOLERANCE)?;

// Delivery is at least once and this does NOT dedupe by event.id.
// Keep a unique index on processed ids.
match event.kind.as_str() {
    "payment_intent.succeeded" => {
        let intent = event.payment_intent()?;
        println!("{} succeeded", intent.id);
    }
    _ => {}
}
# let _ = Duration::from_secs(1);
# Ok(())
# }
```

`verify_at(.., now)` takes the clock, for tests. Both accept several `v1=` values (so a secret rotation drops nothing),
compare in constant time, and reject a malformed header, a timestamp outside the tolerance, or a bad signature, in that
order.

The header grammar is held byte for byte to `@vaam-apps/vpay-sdk`'s:

- `t` is a bare run of decimal digits. `+1753401600`, `-1`, `1753401600.0` and `0x65566CC0` are malformed.
- The HMAC covers the literal `t` text, so `t=017…` hashes `"017…"`.
- A part with no `=`, an unknown `k=v` and an empty `v1=` are ignored. A header whose only signature is an empty `v1=` is malformed.
- `|now - t| == tolerance` is inside the window; only strictly greater is rejected.

Back to the [SDK](../README.md).

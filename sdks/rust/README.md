# vpay-sdk

The Rust merchant SDK for vpay's `/v1` API. Implements the wire contract in
[`docs/flows/merchant-auth.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/merchant-auth.md) — every
request sealed as a COSE_Sign1 message under your Ed25519 key, every answer
opened against the server keys you pinned, the same form-encoded requests and
JSON answers the SDK has always spoken, and outbound-webhook verification.
There are no access tokens.

Its sibling is [`sdks/nodejs`](../nodejs) (`@vaam-apps/vpay-sdk`). The two implement one
contract and are held to producing **byte-identical** request bodies.

## Install

Inside this workspace it is a member crate:

```toml
[dependencies]
vpay-sdk = { path = "sdks/rust" }
```

From outside, as a git dependency. This crate is `publish = false`; once the first
release after the CrateStack 0.20.4 change is tagged, use that tag (its `Cargo.toml`
carries the CrateStack it pins):

```toml
vpay-sdk = { git = "https://github.com/vaam-apps/vpay", tag = "vX.Y.Z" }
```

Since 2026-11-19 the SDK is on CrateStack `=0.20.4`. Every `cratestack-*` crate
requires its siblings exactly (`=x.y.z`), so a workspace that also uses
CrateStack must be on that same version or its lock holds two complete trees.
CrateStack's envelope layer and client sealing are byte-identical between 0.16.0
and 0.20.4 (`tests/wire_golden.rs`); the SDK's own send path and `vpay-api`'s
router are exercised by the workspace's suites at 0.20.4 only.

```bash
cargo nextest run -p vpay-sdk    # or: cargo xtask test-sdk-rust
```

Requires a `tokio` runtime (every request method is `async`) and Rust as
pinned in `rust-toolchain.toml`.

TLS is rustls with the `ring` provider and Mozilla's **vendored** root bundle
(`webpki-roots`), never `openssl`/`native-tls`
([ADR-0005](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0005-rustls-only.md)). The `rustls::ClientConfig` is
built by this crate and handed to `reqwest`, rather than left to `reqwest` to
assemble — see `src/client.rs`'s `rustls_client_config` for why (in short:
under the only reqwest feature set that keeps the banned `aws-lc-rs` provider
out of the graph, `reqwest`'s own builder panics unless the _application_ has
installed a process-wide provider, and a library may neither panic in its
caller's process nor make that choice for it).

One consequence worth knowing before you deploy: because the roots are
vendored, a merchant behind a TLS-intercepting proxy with a private CA is not
trusted by this client. There is no setting for that today.

## Usage

```rust,no_run
use std::collections::BTreeMap;
use std::time::Duration;

use vpay_sdk::checkout::{
    CheckoutUiMode, CreateCheckoutSessionParams, ListCheckoutSessionsParams,
};
use vpay_sdk::payment_intents::{
    ConfirmPaymentIntentParams, CreatePaymentIntentParams, PaymentMethodType,
};
use vpay_sdk::{Client, CreateRefundParams, Credentials, IntentStatus, ListEventsParams,
               NextAction, RequestOptions, ServerKeys};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
// 32 bytes, unpadded base64url — what `cargo xtask gen-envelope-key` writes.
let seed = std::fs::read_to_string("./merchant_a.seed")?;
// The two response keys vpay's operator published (the boot log of
// `vpay-server`): the one it seals with now, and the next.
let server_keys = ServerKeys::from_base64url(
    "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE",
    "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI",
)?;
let client = Client::builder("https://api.vpay.example")
    .credentials(Credentials::ed25519_seed_base64url("merchant_a", &seed)?)
    .server_keys(server_keys)
    .timeout(Duration::from_secs(30))
    .build()?;

let mut metadata = BTreeMap::new();
metadata.insert("order_id".to_string(), "1234".to_string());

// 5000 = 5,000 FCFA. Amounts are integer minor units and XAF is
// zero-decimal (docs/flows/money.md); the type is `i64`, so there is no
// float to round. A negative amount, or one past 2^53-1, is refused before
// any request — see "Cross-SDK parity".
let intent = client
    .payment_intents()
    .create(
        CreatePaymentIntentParams {
            amount: 5000,
            currency: "xaf".to_string(),
            payment_method_types: vec![PaymentMethodType::MtnMomo],
            metadata,
            description: Some("Order 1234".to_string()),
            // A `cus_…` from `client.customers()`, or `None`. The payment is
            // recorded against that payer, and the customer's twelve-month
            // retention clock is stamped by the create.
            customer: None,
        },
        RequestOptions::new().with_idempotency_key("order_1234_attempt_1"),
    )
    .await?;

// `intent.client_secret` — not to be confused with the OAuth
// `client_secret` this SDK never sends (see "The handshake, in prose") — is
// the payer credential `/v1/browser` accepts for a browser-side confirm via
// `@vaam-apps/vpay-stripe-js`. `create()` and `retrieve()` are the only calls that set
// it: a `list()` item and an `Event`'s payload always decode it as `None`,
// so it never reaches a merchant's listing view or a stored/forwarded
// webhook body. Hand it to your frontend; never log it — `PaymentIntent`'s
// `Debug` redacts it for exactly that reason.
let _client_secret: Option<String> = intent.client_secret.clone();

// Push rail: prompts the payer's handset. `ConfirmPaymentIntentParams` is
// one variant per rail — a push rail takes an msisdn and no return URL, a
// redirect rail the reverse — so the two cannot be mixed up:
//   ConfirmPaymentIntentParams::orange_money("https://m.example/return")
let confirmed = client
    .payment_intents()
    .confirm(
        &intent.id,
        ConfirmPaymentIntentParams::mtn_momo("237670000000"),
        RequestOptions::new(),
    )
    .await?;

// `Processing` means NOT YET. Wait for a `payment_intent.succeeded` webhook
// rather than treating a confirm response as settlement. There is no
// `failed` status — a rail refusal returns the intent to
// `RequiresPaymentMethod` with `last_payment_error` set.
match confirmed.status {
    IntentStatus::Processing => {}
    IntentStatus::RequiresAction => {
        // Redirect rail (Orange Money): send the payer to the URL.
        if let Some(NextAction::RedirectToUrl { redirect_to_url }) = &confirmed.next_action {
            println!("redirect to {}", redirect_to_url.url);
        }
    }
    IntentStatus::RequiresPaymentMethod => {
        if let Some(err) = &confirmed.last_payment_error {
            println!("refused: {} — {}", err.code, err.message);
        }
    }
    IntentStatus::Succeeded | IntentStatus::Canceled => {}
}

client.payment_intents().retrieve(&intent.id).await?;
client.payment_intents().cancel(&intent.id, RequestOptions::new()).await?;
client.payment_intents().list(Default::default()).await?;

client
    .refunds()
    .create(
        CreateRefundParams {
            payment_intent: intent.id.clone(),
            // Omit `amount` entirely for a full refund.
            reason: Some("requested_by_customer".to_string()),
            ..Default::default()
        },
        RequestOptions::new(),
    )
    .await?;

client
    .events()
    .list(ListEventsParams {
        limit: Some(20),
        event_type: Some("payment_intent.succeeded".to_string()),
        ..Default::default()
    })
    .await?;
client.balance().retrieve().await?;

// Checkout Sessions (Step 9). A session references an intent you already
// created; it never creates one, and it carries where the payer goes next.
let hosted = client
    .checkout()
    .sessions()
    .create(
        CreateCheckoutSessionParams {
            payment_intent: intent.id.clone(),
            ui_mode: Some(CheckoutUiMode::Hosted),
            // vpay substitutes {CHECKOUT_SESSION_ID} when it forwards the
            // payer, and appends nothing else. Omit it and the return has
            // no correlation.
            success_url: Some("https://shop.example/ok?sid={CHECKOUT_SESSION_ID}".to_string()),
            cancel_url: Some("https://shop.example/cancel".to_string()),
            ..Default::default()
        },
        RequestOptions::new(),
    )
    .await?;
// Redirect the payer to `hosted.url` — the session secret is in its
// fragment, which is why `{:?}` on this object redacts it.

client.checkout().sessions().retrieve(&hosted.id).await?;
client
    .checkout()
    .sessions()
    .list(ListCheckoutSessionsParams {
        payment_intent: Some(intent.id.clone()),
        ..Default::default()
    })
    .await?;
client
    .checkout()
    .sessions()
    .expire(&hosted.id, RequestOptions::new())
    .await?;
# Ok(())
# }
```

Runnable versions live in [`examples/`](examples):

| Example              | What it does                                                                                                                |
| -------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `create_and_confirm` | The flow above against a real deployment: prints your public key (to register), then creates and confirms a payment intent. |

## Configuration

`Client::builder(base_url)` plus these setters; `build()` validates and
returns `ConfigError` before anything touches the network.

| Setter             | Default  | Notes                                                                                                                                                                                                                                                           |
| ------------------ | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `.credentials(..)` | —        | Required. `Credentials::ed25519_seed(client_id, &seed)?`, `ed25519_seed_base64url(client_id, text)`, or `ed25519_external(client_id, &public_key, sign)` for a key in a KMS. The `client_id` is **not sent**: vpay finds the merchant by the key that verified. |
| `.server_keys(..)` | —        | Required. `ServerKeys::new(current, next)` or `from_base64url(..)`: the response keys to trust. An answer under any other key is `Error::Unverified`. There is no default and no trust-on-first-use.                                                            |
| `.audience(..)`    | base URL | The name every request is addressed to: vpay's `deployment.public_base_url` without a trailing slash (`vpay_api::envelope::audience_for`). Set it when this process reaches vpay by another URL than payers do.                                                 |
| `.timeout(..)`     | 30 s     | Applies to every call.                                                                                                                                                                                                                                          |

### Reaching vpay by an internal URL

`base_url` is **where this process sends the HTTP request**; `.audience(..)` is
**what vpay calls itself**. They coincide only when you reach vpay at the URL it
publishes. A merchant server calling `http://vpay-server:8080` inside a compose
network, or a private DNS name in production, sets the audience to the public
one — the signature binds a configured _name_, never the `Host`, so that a
request signed for one deployment cannot be replayed at another that shares a
key. A mismatch has no symptom but the coarse `401`.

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

`Credentials`, `Client` and `ClientBuilder` have hand-written `Debug`s that
print the `client_id` and the **public** key and nothing that could sign —
[`tests/debug_redaction.rs`](tests/debug_redaction.rs) fails if any is ever
replaced by a derive.

## Webhook verification

```rust,no_run
use std::time::Duration;
use vpay_sdk::webhooks::{self, DEFAULT_TOLERANCE};

# fn handle(raw_body: &[u8], signature_header: &str, secret: &str)
#     -> Result<(), Box<dyn std::error::Error>> {
// The RAW request body must be used. A parsed-and-reserialised body breaks
// the HMAC — do not run a JSON body parser before this.
let event = webhooks::verify(raw_body, signature_header, secret, DEFAULT_TOLERANCE)?;

// Delivery is at-least-once and this verifier does NOT dedupe by event.id —
// that is your job. Keep a unique index on the ids you have processed.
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

`verify_at(.., now)` takes the clock as an argument, for tests that should not
race a real five-minute window. Both accept more than one `v1=` in the header
(so a secret rotation does not drop deliveries), compare in constant time via
`subtle`, and reject a malformed header, a timestamp outside the tolerance, or
a body whose signature does not match — in that order.

The header grammar is held byte-for-byte to `@vaam-apps/vpay-sdk`'s, because a delivery
one SDK accepts and the other rejects is a defect neither side can see alone:

- `t` must be a bare run of decimal digits. `+1753401600`, `-1`, `1753401600.0`
  and `0x65566CC0` are **malformed**, not "some other timestamp" — each of them
  parses under a looser rule, and the HMAC would then cover bytes the sender
  never signed.
- the HMAC covers the **literal** `t` text from the header, so `t=017…` hashes
  `"017…"` and a sender that writes leading zeros still verifies.
- a part with no `=`, an unknown `k=v`, and an empty `v1=` are each ignored, so
  a future scheme element cannot break today's verifier. A header whose only
  signature is an empty `v1=` carries no signature and is malformed.
- `|now - t| == tolerance` is **inside** the window; only strictly greater is
  rejected.

## More

The guide for people is at
[vpay-oss.vaam.store](https://vpay-oss.vaam.store). What each SDK supports is
in [docs/sdks/parity.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/sdks/parity.md).

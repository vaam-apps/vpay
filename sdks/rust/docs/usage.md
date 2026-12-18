# Usage

```rust,no_run
use std::collections::BTreeMap;

use vpay_sdk::payment_intents::{CreatePaymentIntentParams, PaymentMethodType};
use vpay_sdk::{Client, Credentials, RequestOptions, ServerKeys};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {

let seed = std::fs::read_to_string("./merchant_a.seed")?;

let server_keys = ServerKeys::from_base64url(
    "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE",
    "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI",
)?;
let client = Client::builder("https://api.vpay.example")
    .credentials(Credentials::ed25519_seed_base64url("merchant_a", &seed)?)
    .server_keys(server_keys)
    .build()?;

let mut metadata = BTreeMap::new();
metadata.insert("order_id".to_string(), "1234".to_string());

// 5000 = 5,000 FCFA (minor units).
let intent = client
    .payment_intents()
    .create(
        CreatePaymentIntentParams {
            amount: 5000,
            currency: "xaf".to_string(),
            payment_method_types: vec![PaymentMethodType::MtnMomo],
            metadata,
            description: Some("Order 1234".to_string()),
            customer: None,
        },
        RequestOptions::new().with_idempotency_key("order_1234_attempt_1"),
    )
    .await?;

// `client_secret`: the payer credential for `/v1/browser`. Never log it.
let _client_secret: Option<String> = intent.client_secret.clone();
# Ok(())
# }
```

Next: [confirm](confirm.md). Back to the [SDK](../README.md).

# Checkout sessions

A session references an intent you already created and says where the payer goes next.

```rust,no_run
use vpay_sdk::checkout::{
    CheckoutUiMode, CreateCheckoutSessionParams, ListCheckoutSessionsParams,
};
use vpay_sdk::{Client, RequestOptions};

# async fn run(client: Client, intent_id: String) -> Result<(), Box<dyn std::error::Error>> {
let hosted = client
    .checkout()
    .sessions()
    .create(
        CreateCheckoutSessionParams {
            payment_intent: intent_id.clone(),
            ui_mode: Some(CheckoutUiMode::Hosted),
            // vpay substitutes {CHECKOUT_SESSION_ID} and appends nothing else.
            success_url: Some("https://shop.example/ok?sid={CHECKOUT_SESSION_ID}".to_string()),
            cancel_url: Some("https://shop.example/cancel".to_string()),
            ..Default::default()
        },
        RequestOptions::new(),
    )
    .await?;
// Redirect the payer to `hosted.url`. Its fragment holds the session
// secret, which is why `{:?}` on this object redacts it.

client.checkout().sessions().retrieve(&hosted.id).await?;
client
    .checkout()
    .sessions()
    .list(ListCheckoutSessionsParams {
        payment_intent: Some(intent_id),
        ..Default::default()
    })
    .await?;
client.checkout().sessions().expire(&hosted.id, RequestOptions::new()).await?;
# Ok(())
# }
```

Back to the [SDK](../README.md).

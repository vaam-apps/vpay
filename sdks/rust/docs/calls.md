# Retrieve, cancel, list, refund and events

```rust,no_run
use vpay_sdk::{Client, CreateRefundParams, ListEventsParams, RequestOptions};

# async fn run(client: Client, intent_id: String) -> Result<(), Box<dyn std::error::Error>> {
client.payment_intents().retrieve(&intent_id).await?;
client.payment_intents().cancel(&intent_id, RequestOptions::new()).await?;
client.payment_intents().list(Default::default()).await?;

client
    .refunds()
    .create(
        CreateRefundParams {
            payment_intent: intent_id.clone(),
            // Omit `amount` for a full refund.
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
# Ok(())
# }
```

`balance().retrieve()` is in the surface but no route serves it.

Back to the [SDK](../README.md).

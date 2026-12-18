# Confirm

```rust,no_run
use vpay_sdk::payment_intents::ConfirmPaymentIntentParams;
use vpay_sdk::{Client, IntentStatus, NextAction, RequestOptions};

# async fn run(client: Client, intent_id: String) -> Result<(), Box<dyn std::error::Error>> {
// One variant per rail: a push rail takes an msisdn, a redirect rail a return URL:
//   ConfirmPaymentIntentParams::orange_money("https://m.example/return")
let confirmed = client
    .payment_intents()
    .confirm(
        &intent_id,
        ConfirmPaymentIntentParams::mtn_momo("237670000000"),
        RequestOptions::new(),
    )
    .await?;

// `Processing` means NOT YET: wait for `payment_intent.succeeded`. A rail
// refusal returns the intent to `RequiresPaymentMethod` with `last_payment_error`.
match confirmed.status {
    IntentStatus::Processing => {}
    IntentStatus::RequiresAction => {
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
# Ok(())
# }
```

Back to the [SDK](../README.md).

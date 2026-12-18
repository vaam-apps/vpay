# Handle every outcome

`VpayCheckoutResult` is a sealed class, so the compiler makes you handle all five: in payments, the case you forget costs
money.

```dart
switch (result) {
  case VpayCheckoutSucceeded(:final paymentIntentId):
    showReceipt(paymentIntentId); // fulfil from your webhook, not here
  case VpayCheckoutFailed(:final code, :final providerMessage):
    // The rail declined. Show providerMessage beside your message, not instead.
    showError(code, providerMessage);
  case VpayCheckoutCanceled():
    returnToCart(); // the intent is terminally canceled
  case VpayCheckoutPending():
    showPending(); // poll budget ran out: a slow rail, not a failure
  case VpayCheckoutUnresolved(:final error):
    showUnresolved(error); // window never opened, network failed, session expired
}
```

**Fulfil from the webhook, never from this result.** `VpayCheckoutSucceeded` is a UI fact: the payer's device observed
`succeeded`. Ship when your server receives `payment_intent.succeeded` and verifies its signature.

Back to the [package](../README.md).

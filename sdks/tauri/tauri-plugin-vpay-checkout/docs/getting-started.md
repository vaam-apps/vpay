# Getting started

1. **Your server creates the session.** `POST /v1/checkout/sessions` with `ui_mode: "hosted"`, a `success_url` and a
   `cancel_url`, with your secret key, never from the app.
2. **Your server hands the app `session.url`**: `{base}/c/{cs_id}?key={pk}#{cs_secret}`.
3. **The app starts checkout**, one `start` per payment.

   ```ts
   import { VpayCheckout } from "@vaam-apps/vpay-tauri-checkout";

   const checkout = new VpayCheckout({
     baseUrl: "https://api.vpay.example",
     publishableKey: "pk_live_…",
   });
   const result = await checkout.start(sessionUrl);
   ```

4. **`start` never rejects.** Handle all five `kind`s in a `switch`:

   ```ts
   switch (result.kind) {
     case "succeeded":  return showThankYou();
     case "failed":     return showFailure(result.code, result.providerMessage);
     case "canceled":   return showCanceled();
     case "pending":    return showStillProcessing(); // poll your own order
     case "unresolved": return showTryAgain(result.error);
   }
   ```

5. **`pending` and `unresolved` are not failures.** `pending`: polling ended with the intent still moving. `unresolved`: no outcome observed.
6. **Fulfil from the webhook, never from this result.** Ship on `payment_intent.succeeded` from your verified webhook.

`dismiss()` closes the window if one is open and carries no outcome: the result comes from the poll. On **desktop** it is
the only thing that produces `dismissed`; an app that never calls it waits out the poll budget and answers `pending`.

Back to the [plugin](../README.md).

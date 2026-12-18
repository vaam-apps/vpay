# Checkout sessions and client secrets

A session references an intent you already created and says where the payer goes next.

```ts
const hosted = await vpay.checkout.sessions.create({
  payment_intent: intent.id,
  ui_mode: "hosted",
  success_url: "https://shop.example/ok?sid={CHECKOUT_SESSION_ID}",
  cancel_url: "https://shop.example/cancel",
});
// Send the payer to hosted.url: the session secret is in its fragment.
```

For `ui_mode: "embedded"`, pass `return_url` and hand `client_secret` to `@vaam-apps/vpay-stripe-js`'s
`initEmbeddedCheckout`. Also: `sessions.retrieve`, `list`, and `expire` (open to expired).

## Client secrets

- An intent's `client_secret` is the payer credential for `/v1/browser`. It is on `create()` and `retrieve()` only, absent
  (not `null`) from `list()` items and `event.data.object`. Give it to the browser; never log it.
- A session's `client_secret` only reads that session; it cannot confirm the intent. The SDK redacts it, and the fragment
  of a hosted `url`, from `util.inspect`. `JSON.stringify` stays faithful, because an embedded integration must send it.

Back to the [SDK](../README.md).

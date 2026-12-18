# Checkout sessions

`retrieveCheckoutSession(clientSecret)` reads `GET /v1/browser/checkout/sessions/{id}` and never rejects.

Here `payment_intent` is the **expanded intent**, `client_secret` included, not the `pi_…` id. The merchant SDKs keep the id.

```ts
const { checkoutSession, error } = await stripe.retrieveCheckoutSession(cs);
checkoutSession?.status; // 'open' | 'complete' | 'expired'
checkoutSession?.payment_intent.status; // the whole intent, not an id
```

**This hands your page a live confirm credential** (`checkoutSession.payment_intent.client_secret`), wider than the
session's own secret. To learn whether the payer paid, read `status` and `payment_status` and leave the intent alone. The
route also carries the merchant's display name for vpay's page; this package does not model it.

Back to the [package](../README.md).

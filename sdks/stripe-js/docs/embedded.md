# Embedded checkout

A Checkout Session (`cs_…`) is created by your server against an existing PaymentIntent. Its `cs_…_secret_…` authorises
reading one session and nothing else; it does not authorise `confirm`.

```ts
// server (Node, @vaam-apps/vpay-sdk)
const session = await vpay.checkout.sessions.create({
  payment_intent: intent.id,
  ui_mode: "embedded",
  return_url: "https://shop.example/order/42",
});
// hand session.client_secret to the browser through your own route
```

```ts
// browser
const stripe = await loadStripe(publishableKey, {
  baseUrl: "https://api.vpay.example",
  checkoutBaseUrl: "https://checkout.vpay.example",
});
const checkout = await stripe.initEmbeddedCheckout({
  fetchClientSecret: async () =>
    (await fetch("/create-checkout-session", { method: "POST" }).then((r) => r.json()))
      .client_secret,
  onComplete: ({ session, status }) => {
    // A message from an iframe, not proof of payment. Re-read the session
    // from your own server before you ship anything.
    checkout.unmount();
    show(session, status);
  },
});
checkout.mount("#checkout");
```

`checkoutBaseUrl` is your deployment's `checkout.public_base_url`. `initEmbeddedCheckout` rejects without it, and every
incoming `message` is pinned to its origin: a wrong value silently accepts nothing.

Back to the [package](../README.md).

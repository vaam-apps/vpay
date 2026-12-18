# 12. Glossary

- **Adapter**: the crate that speaks one rail's API behind the provider port, such as `vpay-adapter-mtn-momo`.
- **Callback**: a rail's request to `/provider/{code}/callback`. Identifiers only, never a status.
- **Charge**: the one attempt to collect a PaymentIntent on a rail. An intent has at most one, ever.
- **Checkout session**: a `checkout.session` object, the hosted or framed page a payer pays on.
- **Merchant**: a client registered in vpay's YAML configuration, holding its own Ed25519 signing key.
- **Minor units**: integer amounts in a currency's smallest unit. XAF has no decimals: `5000` is 5,000 FCFA.
- **PaymentIntent**: a merchant's request to be paid an amount, with Stripe's object model and states.
- **Provider port**: the `ProviderAdapter` interface in `vpay-provider` that every rail implements.
- **Push rail**: prompts the payer's handset for a PIN (MTN MoMo). The intent goes to `processing`.
- **Rail**: a payment network vpay collects through: MTN MoMo, Orange Money, Notch Pay.
- **Redirect rail**: sends the payer's browser to its own page (Orange Money). The intent goes to `requires_action`.
- **Signed message**: a COSE_Sign1 message signed with Ed25519. Every `/v1` request and answer is one.
- **Status read**: the adapter's authenticated `query_status` call, the only thing that moves money.
- **Surface**: one HTTP API with its own credential model: `/v1`, `/v1/browser`, `/dash/v1`, `/mcp/v1`.
- **Webhook**: a signed event vpay sends to a merchant's endpoint, in Stripe's event types.

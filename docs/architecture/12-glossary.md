# 12. Glossary

| Term             | Meaning in vpay                                                                                                    |
| ---------------- | ------------------------------------------------------------------------------------------------------------------ |
| Adapter          | The crate that speaks one rail's API behind the provider port, such as `vpay-adapter-mtn-momo`.                    |
| Callback         | A rail's request to `/provider/{code}/callback`. It carries identifiers only, never a status.                      |
| Charge           | The one attempt to collect a PaymentIntent on a rail. An intent has at most one charge, ever.                      |
| Checkout session | A `checkout.session` object: the hosted or framed page a payer pays on.                                            |
| Merchant         | A client registered in vpay's YAML configuration, holding its own Ed25519 signing key.                             |
| Minor units      | Integer amounts in a currency's smallest unit. XAF has no decimals: `5000` means 5,000 FCFA.                       |
| PaymentIntent    | A merchant's request to be paid an amount, with Stripe's object model and states.                                  |
| Provider port    | The `ProviderAdapter` interface in `vpay-provider` that every rail implements.                                     |
| Push rail        | A rail that prompts the payer's handset for a PIN, such as MTN MoMo. The intent goes to `processing`.              |
| Rail             | A payment network vpay collects through: MTN MoMo, Orange Money, Notch Pay.                                        |
| Redirect rail    | A rail that sends the payer's browser to its own page, such as Orange Money. The intent goes to `requires_action`. |
| Signed message   | A COSE_Sign1 message signed with Ed25519. Every `/v1` request and answer is one.                                   |
| Status read      | The adapter's authenticated `query_status` call. It is the only thing that moves money.                            |
| Surface          | One HTTP API with its own credential model: `/v1`, `/v1/browser`, `/dash/v1` and `/mcp/v1`.                        |
| Webhook          | A signed event vpay sends to a merchant's endpoint, in Stripe's event types.                                       |

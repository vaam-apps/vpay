# merchant-stripe-node

One payment, driven by the **official `stripe` package** against a real vpay.

vpay accepts no API key. Every `/v1` call is a COSE_Sign1 message signed with your Ed25519 key, and every answer is signed
by vpay ([signed transport](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/signed-transport.md)). The signature is the request body, which
`config.authenticator` (headers only) cannot carry, so the client takes a `config.httpClient` that seals each request and
opens the answer:

```js
const stripe = new Stripe("unused-placeholder", {
  httpClient: createStripeHttpClient({
    baseUrl: "http://localhost:18080",
    clientId: "demo-merchant",
    privateKey: readFileSync("./merchant.seed", "utf8"),
    serverKeys: { current: readFileSync("./vpay-current.pub", "utf8") },
  }),
  host: "localhost",
  port: "18080",
  protocol: "http",
});
```

Everything after that is ordinary stripe-node. Use this if you already have Stripe integration code; otherwise use
[`@vaam-apps/vpay-sdk`](../../sdks/nodejs/). It is not a conformance suite ([`sdks/stripe-compat`](../../sdks/stripe-compat/)
is); the divergences from Stripe are in [stripe-sdk-compat](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/stripe-sdk-compat.md).

See [run it](docs/run.md).

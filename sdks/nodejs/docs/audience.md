# `baseUrl` against `audience`

`baseUrl` is where this process sends the request: a compose service name, a private DNS name. `audience` is what vpay
calls itself. The signature binds `deployment.public_base_url`, compared byte for byte; the URL you posted to is never
consulted.

They coincide on the public internet. When your server reaches vpay by an internal name, a wrong `audience` makes every
request the coarse unsigned `401`, with the key, signature and `client_id` all correct.

```ts
const vpay = new VpayClient({
  baseUrl: "http://vpay-server:8080", // compose service name
  audience: "http://localhost:8080", // deployment.public_base_url
  clientId: "shop-merchant",
  privateKey,
  serverKeys,
});
```

Back to the [SDK](../README.md).

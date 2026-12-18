# `examples/shop`: a merchant site that pays through vpay

A five-product Next.js shop that integrates vpay as a real merchant would. The **server** holds the credentials and
creates the PaymentIntent and the Checkout Session. The **browser** goes to vpay's hosted page or frames it. The order is
marked paid by a **signature-verified webhook**, never by the payer coming back.

> Nothing here ships and no money moves: the rails in the demo stack are WireMock stubs. Do not deploy.

## Pages

- `/`: the catalogue, five seeded products priced in XAF.
- `/cart`: `localStorage`, no accounts.
- `/checkout`: an optional e-mail, a choice of surface (redirect, popup, iframe), the test-number panel.
- `/orders/{id}`: the order, read from this shop's database only.
- `/orders/{id}/return`: `success_url`. Polls every 2 s.
- `/orders/{id}/cancelled`: `cancel_url`. Writes nothing; offers to cancel the intent.
- `/orders/{id}/embedded`: the same unpaid order, paid in an iframe.
- `POST /api/vpay/webhook`: the only thing that moves an order out of `unpaid`.
- `GET /healthz`: liveness; touches neither Postgres nor vpay.

## More

- [Test numbers](docs/test-numbers.md): [MTN MoMo](docs/mtn.md), [Orange Money](docs/orange.md).
- [Run it](docs/run.md), including `VPAY_AUDIENCE`.

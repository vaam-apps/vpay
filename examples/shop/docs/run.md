# Run the shop

The supported path is the demo stack: `cargo xtask demo` brings up vpay, the rail stubs, the checkout app and this shop.
`docs/plans/step9-notes/lane-7.md` has the "buy a product" runbook.

Against a vpay you already run:

```bash
cp examples/shop/.env.example examples/shop/.env   # then edit it
docker run --rm -d -p 5432:5432 -e POSTGRES_PASSWORD=shop postgres:16-alpine
pnpm --filter @vpay-examples/shop exec zen migrate deploy
pnpm --filter @vpay-examples/shop dev
```

`zen migrate deploy` creates the tables and seeds the catalogue (a data migration, nothing else to run).

## `VPAY_AUDIENCE`

`VPAY_API_URL` is where this server sends requests. The audience is vpay's own name for itself
(`deployment.public_base_url`); every signature binds it. A mismatch is the coarse unsigned `401`, with the key,
signature and `client_id` all correct. They coincide on the public internet, so the variable is optional there. In the
demo stack:

- `VPAY_API_URL`: `http://vpay-server:8080`, vpay as this container reaches it.
- `VPAY_AUDIENCE`: `http://localhost:8080`, vpay as vpay names itself.

`compose.e2e.yml` and `compose.demo.yml` set it on `vpay-shop`. See also the
[SDK's `audience`](../../../sdks/nodejs/docs/audience.md).

Back to the [shop](../README.md).

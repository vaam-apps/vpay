# Run it

From a clean checkout. `18080` is only a port that is probably free; keep the number the same everywhere, because the
signature is addressed to it. Export `VPAY_DEMO_PORT=18080`.

1. `pnpm install`
2. `pnpm --filter @vaam-apps/vpay-sdk build`: the example imports `@vaam-apps/vpay-sdk/stripe`, which resolves to `sdks/nodejs/dist/`.
3. `cargo xtask gen-demo-keys`: writes a throwaway signing seed and vpay's response keys into the git-ignored `.e2e/`, and the overlay registering the seed's public half.
4. `docker compose -f compose.yml -f compose.e2e.yml -f compose.demo.yml up -d --build postgres wiremock-mtn wiremock-orange vpay-server vpay-worker`
5. `curl -fsS http://localhost:18080/healthz` until it answers (the server image is `FROM scratch`, with no healthcheck).
6. `VPAY_BASE_URL=http://localhost:18080 pnpm --filter @vpay-examples/merchant-stripe-node start`
7. Read the three lines it prints (created, confirmed, settled). It should end on `succeeded`, usually a second or two after the confirm.
8. If a step failed, `docker compose -f compose.yml -f compose.e2e.yml -f compose.demo.yml logs vpay-server vpay-worker`. Read `vpay-worker` first if it timed out.
9. `cargo xtask demo-down`.

Variables (defaults): `VPAY_BASE_URL` (`http://localhost:18080`), `VPAY_MERCHANT_CLIENT_ID` (`demo-merchant`),
`VPAY_MERCHANT_SIGNING_SEED_PATH` (`.e2e/demo-merchant/signing.seed`), `VPAY_SERVER_KEY_CURRENT_PATH`
(`.e2e/envelope/current.pub`), `VPAY_SERVER_KEY_NEXT_PATH` (`.e2e/envelope/next.pub`).

See [why it reaches `succeeded`](why.md). Back to the [example](../README.md).

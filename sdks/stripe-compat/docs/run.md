# Run it against a running stack

```bash
pnpm --filter @vaam-apps/vpay-sdk build     # the suite imports @vaam-apps/vpay-sdk/stripe
VPAY_BASE_URL=http://localhost:18080 \
VPAY_RECEIVER_URL=http://localhost:8083 \
VPAY_MERCHANT_CLIENT_ID=demo-merchant \
VPAY_MERCHANT_SIGNING_SEED_PATH="$PWD/.e2e/demo-merchant/signing.seed" \
VPAY_SERVER_KEY_CURRENT_PATH="$PWD/.e2e/envelope/current.pub" \
VPAY_SERVER_KEY_NEXT_PATH="$PWD/.e2e/envelope/next.pub" \
  pnpm --filter @vaam-apps/vpay-stripe-compat compat
```

- `VPAY_BASE_URL`: default `http://localhost:18080`.
- `VPAY_MERCHANT_CLIENT_ID`: required.
- `VPAY_MERCHANT_SIGNING_SEED_PATH`: required, absolute or relative to this package.
- `VPAY_SERVER_KEY_CURRENT_PATH`: required, vpay's current response key (public).
- `VPAY_SERVER_KEY_NEXT_PATH`: required, the key after the next rotation.
- `VPAY_RECEIVER_URL`: default `http://localhost:8083`, the WireMock webhook receiver, read for its request journal.
- `MERCHANT_WEBHOOK_SECRET`: the placeholder `compose.e2e.yml` gives both binaries, a stub value on a `livemode: false` stack.

Back to the [suite](../README.md).

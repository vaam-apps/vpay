# `scripts/vpay-call.mjs`

One signed `/v1` call from a shell, which `curl` cannot do because the request is a COSE message. The path is under
`/v1`. The verified JSON goes to stdout, the HTTP status to stderr, and the exit code is 0 for a 2xx.

```bash
pnpm --filter @vaam-apps/vpay-sdk build
export VPAY_BASE_URL=http://localhost:8080
export VPAY_MERCHANT_SIGNING_SEED_PATH=.e2e/demo-merchant/signing.seed
export VPAY_SERVER_KEY_CURRENT_PATH=.e2e/envelope/current.pub
node sdks/nodejs/scripts/vpay-call.mjs GET /payment_intents --query 'limit=3'
node sdks/nodejs/scripts/vpay-call.mjs POST /payment_intents \
  --data 'amount=5000&currency=xaf&payment_method_types[0]=mtn_momo' --key order-42
```

Back to the [SDK](../README.md).

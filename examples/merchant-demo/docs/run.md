# Run the demo on its own

`cargo run -p merchant-demo` also works against a running vpay. Defaults:

- `VPAY_BASE_URL`: `http://localhost:8080`
- `VPAY_CLIENT_ID`: `demo-merchant`
- `VPAY_SIGNING_SEED_FILE`: `.e2e/demo-merchant/signing.seed`
- `VPAY_SERVER_KEY_CURRENT_FILE`, `VPAY_SERVER_KEY_NEXT_FILE`: `.e2e/envelope/current.pub`, `next.pub`
- `VPAY_RECEIVER_URL`: `http://localhost:8083`
- `MERCHANT_WEBHOOK_SECRET`: `wiremock-stub-webhook-secret-32-bytes`

`cargo xtask gen-demo-keys` writes the throwaway seed and the two response keys under the git-ignored `.e2e/`, and registers
the public half in `.e2e/application-demo.yml`. The signature's audience is `deployment.public_base_url` in that overlay,
which is `VPAY_BASE_URL` as `cargo xtask demo` publishes it; a stack that names itself differently gives the coarse
unsigned `401`. Nothing here is a credential anywhere else, and the webhook secret is never printed.

Back to the [demo](../README.md).

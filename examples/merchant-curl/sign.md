# Sign the call

A merchant's backend holds an Ed25519 seed whose public half vpay has on file (`merchant_clients[].cose_keys`, see
[ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/adr/0003-yaml-configuration.md)), and pins vpay's two public response keys. The CLI reads them from the environment:

```bash
pnpm --filter @vaam-apps/vpay-sdk build     # the script imports ../dist

export VPAY_BASE_URL=https://api.vpay.example
export VPAY_MERCHANT_SIGNING_SEED_PATH=./merchant-a.seed   # never leaves your systems
export VPAY_SERVER_KEY_CURRENT_PATH=./vpay-current.pub     # public, from the operator
export VPAY_SERVER_KEY_NEXT_PATH=./vpay-next.pub
alias vpay-call='node sdks/nodejs/scripts/vpay-call.mjs'
```

`vpay-call METHOD /path [--query q] [--data form] [--key idempotency-key]` takes the path under `/v1`, prints the
verified JSON to stdout and `status: <n>` to stderr, and exits `0` for a 2xx.
`--data` is the form body as `curl -d` would send it.

A bare `401` is an unsigned call, unknown key, replay or wrong audience. Check the key, the clock and the base URL (`deployment.public_base_url`).

`GET /v1/balance` is not routed and answers `404 unknown_route`.

Back to [raw HTTP](README.md).

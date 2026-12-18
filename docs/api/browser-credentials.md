# `/v1/browser`: credentials

A publishable key (`pk_test_`/`pk_live_`, `merchant_clients[].publishable_keys`) names a tenant and authorises nothing. The
intent's `client_secret` (`pi_…_secret_…`, 160 bits from the OS CSPRNG, minted at `create`) authorises the one request it is
presented with. Neither is a bearer token.

Every credential failure answers the byte-identical `404`, so no caller can enumerate merchants or tell a wrong secret from
no such intent. The session reads also give that `404` past the 24-hour `expires_at`, whatever the status.

`client_secret` is rendered only by `create`, `retrieve` and these routes, never by `list` or a webhook body. Neither session
read renders the session's `url`: its fragment holds the stronger credential. CORS (`allow_origin: Any`, no credentials) is
mounted on this nest and no other.

More: [browser-checkout](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/browser-checkout.md). The page these routes serve is `frontends/apps/checkout` on
`checkout.public_base_url`: [design](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/flows/hosted-checkout.md), [integration](https://github.com/vaam-apps/vpay/blob/1deb2873/docs/runbooks/checkout.md).

Rate limiting is not in this process: an ingress in front is an operational requirement this repository does not enforce.

Back to [`/v1/browser`](browser.md).

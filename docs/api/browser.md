# `/v1/browser`: the payer's browser

Five routes, no bearer token, outside `/v1`'s route table (`BROWSER_ROUTES`, its own `.nest` and fallback). A test pins that
**exactly one entry answers a non-`GET`**: the confirm. It is the surface `@vaam-apps/vpay-stripe-js` speaks.

- `GET /v1/browser/payment_intents/{id}`: polling. Auth `key` + `client_secret` (query).
- `POST /v1/browser/payment_intents/{id}/confirm`: the same `confirm_once` as `/v1`, for the one intent the credential names. Auth `key` + `client_secret` (form). On an intent an open Checkout Session drives, no `return_url` is needed (vpay substitutes the session's page). Otherwise a redirect rail requires one.
- `GET /v1/browser/checkout/sessions/{id}`: the session with `payment_intent` expanded and carrying the intent's `client_secret`, only while `open`. Auth `key` + the session's `client_secret`.
- `GET /v1/browser/checkout/sessions/{id}/return`: the same without the intent's secret. Auth `key` + `t` (the `return_token`, in the query, because a fragment does not survive a redirect).
- `GET /v1/browser/checkout/origins`: `{"origins": [...]}` for the key's tenant, no secret. The checkout app builds `frame-ancestors` from it.

See also [credentials](browser-credentials.md) and [rail icons](rail-icons.md).

# API

vpay exposes three authenticated HTTP surfaces (four where a deployment
names `mcp`, ADR-0033, § `/mcp/v1` below) plus one public, stateless
callback path, and conflating any of them is a security bug: `/v1` (a
merchant's own backend), `/v1/browser` (a payer's browser, added Step 5c —
see below), and `/dash/v1` (a logged-in staff member). Each has its own
credential model and its own section below.

## `/v1` — the merchant API (Stripe-shaped object model, not Stripe-shaped auth)

Every request and every answer is a **signed message** (COSE_Sign1,
Ed25519) — **not** an API key, and not a token. Each merchant is a statically
registered client, configured directly in vpay's YAML config
([ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0003-yaml-configuration.md)), holding its own private key;
vpay stores only the merchant's **public** key (`cose_keys`). There is no
`sk_live_`/`sk_test_` key, no database-stored secret, no access token, no
refresh token, and no other way to authenticate **this** surface —
`/v1/browser` below is a deliberately different surface, for a different
caller, with its own credential model; it is not a second way in through this
one. The mechanism, what a signature binds and how the SDKs seal is
[../flows/signed-transport.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/signed-transport.md); the decision is
[ADR-0035](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0035-v1-is-a-signed-message-not-a-token.md), which supersedes
[ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md) for `/v1` (ADR-0010
had superseded the scope-boundary paragraph of
[ADR-0009](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0009-dashboard-oidc-provider.md) that had kept `/v1` on
Stripe-shaped API keys).

**The body is a COSE message in both directions, even for a `GET`.** The
request carries the sealed bytes as its body (a `GET` has a body, because the
signature has to travel somewhere and `Authorization` is not read); a success
or an error from a handler comes back sealed under vpay's response key. The
**Stripe-shaped** part is what is inside the seal: form-encoded request fields
in, JSON out.

**An unsigned request is not Stripe-shaped, on purpose.** Whatever the cause —
no signature, a bearer token, an unknown key, a disabled client, a signature
that does not verify for this audience, route, query or digest, a replay — the
answer is the same coarse `401` with an unsigned body (`{"code":"UNAUTHORIZED"}`
as JSON, or the same code in CBOR if the caller asked for a sealed answer). It
is not the `{ "error": { … } }` envelope below, because the envelope is an
answer to a request vpay has opened and understood, and an answer that names a
cause is an oracle for the cause. A client that gets one learns that it was
refused, and nothing else.

Everything else about `/v1` is still Stripe-shaped: form-encoded bodies,
Stripe's object model, Stripe's error envelope, Stripe's idempotency
semantics.

**Errors.** Every non-2xx response is the Stripe envelope
`{ "error": { "type", "code", "message", "param"? } }`, and the status,
`type` and `code` are _derived_ from the failing error's classification
(`vpay_core::error::Classify` → `vpay_api::ApiError`), never chosen per
handler — so the same failure always gets the same answer. The full
category → status/type/code table is in
[../flows/errors.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/errors.md); the decision is
[ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md). `message` is the error's
public message and never contains hosts, tables, library text or
credentials; the full chain goes to the server log.

**Status: `/v1` is signed (VP-3, 2026-10-26).** `vpay-server` applies
cratestack's `EnvelopeLayer` (`Required`, `mount_prefix("/v1")`) to the `/v1`
router before nesting it, so every operation of the contract is behind a
signature. The OP is **not** behind it: `/v1/oauth/token`, `/v1/oauth/jwks.json`
and the discovery document are nested beside the `/v1` router
(`router.nest("/v1/oauth", …)`), are still served until VP-4 removes them, and
need no signature to reach, which is the point of a token endpoint. Nothing a
merchant integration does touches them, and a token they mint opens nothing: it
is refused on `/v1` (see [../flows/merchant-auth.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/merchant-auth.md),
which now describes a door that is closing).

| What a `/v1` request is            | What it gets                                                                                   |
| ---------------------------------- | ---------------------------------------------------------------------------------------------- |
| Signed, known key, first sight     | The handler's answer, sealed under the server key                                              |
| Signed, a path no operation serves | A sealed `404 unknown_route` (it was verified before it was routed)                            |
| Anything else, for any reason      | The coarse unsigned `401` above, byte for byte the same whatever the cause                     |
| A foreign tenant's resource id     | The same sealed `404 resource_missing` as one that never existed                               |
| A replay inside its window         | The coarse `401`; the handler did not run a second time                                        |
| Bare `/v1`, `/v1//payment_intents` | Not an operation of the contract: the router's own `404`/`401`, not a signature check's result |

A client's scopes are the registered key's: `payments:write` for any non-read
method, `payments:read` **or** `payments:write` for `GET`/`HEAD`, else a sealed
`403` `forbidden`
(`a_client_registered_for_no_scopes_is_forbidden_while_a_scoped_one_is_not`).
`every_route_refuses_an_unsigned_request_with_the_coarse_401`
(`backends/tests/integration/tests/signed_transport.rs`) walks the router's own
route table, `vpay_api::v1::V1_ROUTES`, so a route cannot exist without being
covered.

### Routes

The routes are `vpay_api::v1::V1_ROUTES` in the code, and
[mcp-parity.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/api/mcp-parity.md) maps each one to its MCP tool or a dated gap. The SDKs wrap
them: see [docs/sdks/parity.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/sdks/parity.md).

## `/v1/browser` — the payer's browser (Step 5c)

**Five** routes since Step 9, unauthenticated by a bearer token of any kind
and **not** part of `/v1`'s route table (`vpay_api::V1_ROUTES`) or its 401
boundary — its own table is `BROWSER_ROUTES`, its own `.nest`, its own
`.fallback(not_found)`. The property the route table's test pins is not the
count but that **exactly one entry answers a non-`GET` method**: the confirm
that has been there since Step 5c. Step 9 added three reads and no second way
to move money. This is the surface `@vaam-apps/vpay-stripe-js`
(`sdks/stripe-js/`) speaks, because `@stripe/stripe-js` cannot be pointed at
vpay (verified directly — see that package's own README).

| Method | Path                                        | Auth                                              | What it does                                                                                                                                                                                                                                                                                                                                                |
| ------ | ------------------------------------------- | ------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| GET    | `/v1/browser/payment_intents/{id}`          | `key` + `client_secret` (query)                   | The polling endpoint — `waitForPaymentIntent` calls it.                                                                                                                                                                                                                                                                                                     |
| POST   | `/v1/browser/payment_intents/{id}/confirm`  | `key` + `client_secret` (form)                    | Reaches the same `confirm_once` `/v1` calls, scoped to the one intent the credential names. **Since Step 9 a confirm on an intent an open Checkout Session drives needs no `return_url`** — vpay substitutes the session's own return page, and a `return_url` sent anyway is ignored. With no session the rule is unchanged: a redirect rail requires one. |
| GET    | `/v1/browser/checkout/sessions/{id}`        | `key` + the **session's** `client_secret` (query) | The `checkout.session` with `payment_intent` **expanded and carrying the intent's own `client_secret`** — what vpay's page reads before it can paint, and only while the session is `open`. Step 9.                                                                                                                                                         |
| GET    | `/v1/browser/checkout/sessions/{id}/return` | `key` + `t` (the session's `return_token`, query) | The same, with `payment_intent` expanded **without** the intent's secret. Where a redirect rail sends the payer back; it must be a query parameter, because a fragment does not survive a rail's redirect. Step 9.                                                                                                                                          |
| GET    | `/v1/browser/checkout/origins`              | `key` (query)                                     | `{"origins": [...]}` for the key's tenant, **with no secret at all** — an origin is the merchant's own public website. The checkout app calls it server-side to build `frame-ancestors`. Step 9.                                                                                                                                                            |

**The credential model is not `/v1`'s.** A **publishable key** (`pk_test_…`/
`pk_live_…`, `merchant_clients[].publishable_keys` — explicit YAML, never
derived from `merchant_id`) names a tenant and authorises nothing; the
intent's own **`client_secret`** (`pi_…_secret_…`, 160 bits from the OS
CSPRNG, minted once at `create`) is what authorises the one request it is
presented with. Neither is a bearer token and neither can be exchanged for
one. Every credential failure — unknown key, wrong secret, another
merchant's key, unknown intent — answers the byte-identical `404`; a
distinct answer for any one of them would let a caller enumerate merchants
or separate "wrong secret" from "no such intent", which is half of a
guessing attack. `client_secret` itself is rendered only by `create`,
`retrieve`, and these two routes (`PaymentIntentWithSecret`) — never by
`list` or by a webhook body, which keep the same 12-key object every other
`/v1` reader sees. CORS (`allow_origin: Any`, no credentials) is mounted on
this nest and on no other — the merchant `/v1` nest carries none, so a
stolen bearer token cannot even be _attempted_ cross-origin. Full detail,
the decisions (D1–D5), the redirect gap, and a Node/Rust SDK typing gap this
step found and did not fix: [../flows/browser-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/browser-checkout.md).

**The checkout session reads have their own uniform 404** — unknown key,
session not found, wrong tenant, wrong credential, missing credential, and
**past the session's 24-hour `expires_at` whatever its `status`** — all one
byte-identical `ApiError::NotFound { resource: "checkout session" }`. Neither
read renders the session's `url`: it carries the stronger credential in its
fragment, and echoing it to the holder of the weaker one would be an
escalation. Both carry `merchant: { name }` when the deployment configured a
`display_name` for that merchant, and **omit the member entirely** when it did
not.

**Each rail the session lists carries an `icon_url`**: an absolute URL of a PNG
the payer's native sheet draws beside the method's name. By default it is one
of vpay's own icons, served without a credential from
`GET /v1/browser/rail-icons/{mtn|orange|card|generic}.png` under
`deployment.public_base_url` (cacheable for a day; they are not any operator's
logo). An operator replaces one by writing `checkout.rail_icons: {<rail code or
method type>: <https URL>}` in the config overlay; vpay hands that URL on and
does not fetch it.

**Each rail the session lists carries an `icon_url`**: an absolute URL of a PNG
the payer's native sheet draws beside the method's name. By default it is one
of vpay's own icons, served without a credential from
`GET /v1/browser/rail-icons/{mtn|orange|card|generic}.png` under
`deployment.public_base_url` (cacheable for a day; they are not any operator's
logo). An operator replaces one by writing `checkout.rail_icons: {<rail code or
method type>: <https URL>}` in the config overlay; vpay hands that URL on and
does not fetch it.

**Status: served**, as of Step 5c and extended by Step 9 — see
`docs/status.md` for the machine-checked test counts. **Rate limiting is not in
this process, deliberately (D5)** — an ingress in front of it is an operational
requirement this repository does not enforce, and Step 9 added a second
unauthenticated surface (the checkout page itself) under the same unmet
requirement.

**The page these routes exist for is `frontends/apps/checkout`**, served on
`checkout.public_base_url` and not by `vpay-server`:
[../flows/hosted-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md) is its design and
[../runbooks/checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/runbooks/checkout.md) is how a merchant integrates
it.

## `/dash/v1` — the dashboard API

Authenticated with **OIDC sessions** (authorization code + PKCE), never a
merchant credential of any kind. Called server-side from Next.js only.

Keeping these separate from `/v1` is deliberate, even though both surfaces
are signed or session-bound now: a merchant's signing key authenticates
a _backend service_ with standing payment authority over its own account,
while a dashboard session authenticates a _human_, scoped to one read-only
capability, for as long as they stay logged in. Conflating the two would let
a browser-held credential reach payment-authority endpoints, or a merchant
integration reach staff-only state. See
[ADR-0008](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0008-dashboard-scope.md) and
[ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md).

~~**Status: not implemented.** No `/dash/v1` route, no `/login`, no
`/authorize`, no session store — `authkestra-engine` is pinned without its
`sql-postgres` feature, so none is compiled in. The signing keys and the
JWKS endpoint that landed on 2026-09-02 serve `/v1` and are not a step
toward this surface being reachable; there is also an unresolved audience
problem in the authorization-code grant that must be settled first.~~
**Corrected 2026-09-20: built, mounted and tested.** ~~`/dash/v1/staff`
(sign-in, TOTP, PKCE token exchange — [ADR-0017](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0017-staff-authentication.md))
and the `/dash/v1` read surface behind `require_dashboard_token`.~~
**Changed 2026-10-26 (VP-6a,
[ADR-0036](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0036-the-console-is-a-signed-message-under-a-paired-key.md)):
there is no sign-in, TOTP, token exchange or `require_dashboard_token`.**
`/dash/v1` (the read surface and CrateStack's procedure transport under it) is
a COSE_Sign1 message under a paired P-256 console key, and `/svc/v1` is where
vaam pairs one. Mounting is conditional: the management surface is mounted
only on a deployment that registers a `dashboard:` and loads the envelope keys
(ADR-0022's `deployment.surfaces`), and a deployment that omits it gets the
honest `404`, not a `500` claiming the router is broken. Three integration
suites exercise it against a real Postgres: `console_pairing.rs`,
`dashboard_read_surface.rs` and `dashboard_procedure_transport.rs`
(`backends/tests/integration/tests/`). **Implemented and tested is not
deployed**: per `docs/status.md`, no cluster run of vpay is on record, so
this surface is not recorded as running anywhere today, and **the dashboard
application cannot sign in until VP-6b**. See
[../flows/dashboard-auth.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/dashboard-auth.md) for the mechanism and
[docs/status.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status.md) for the deployment picture.

## `/mcp/v1` — the merchant MCP endpoint (ADR-0033)

A fourth authenticated surface, for a merchant's **agent**: MCP revision
`2026-07-28` over Streamable HTTP, mounted only when `deployment.surfaces`
names `mcp`. It takes a bearer token from vpay's own OP whose audience is
`{public_base_url}/mcp/v1`; a merchant opts in by listing that in its
`allowed_audiences`. A `vpay:v1` token is refused here. On `/v1`, which is
signed since VP-3, every bearer token is refused, an MCP token included.

Each tool runs the `/v1` route it stands for. Which routes have a tool is
[mcp-parity.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/api/mcp-parity.md), and `cargo xtask verify-mcp-parity` keeps that
table complete. The process is [../flows/mcp.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/mcp.md).

## `/provider/{code}/callback` — rail callbacks

Public and unauthenticated by necessity. A callback **never changes state** — it
only enqueues a status query. See [../flows/reconciler.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/reconciler.md).

~~**Status: not implemented.**~~ **Status: implemented 2026-09-04 (Step 8, lane
C), and never called by a rail.** `POST` only: it resolves the adapter by
`code`, `parse_callback`s the body, finds the charge by its rail reference and
pulls that charge's poll job forward. ~~That is one `UPDATE jobs SET run_at =
now()` and no other write.~~ **Corrected 2026-09-04: two statements, in one
transaction** — `enqueue_in_tx` (`ON CONFLICT DO NOTHING`, a no-op in the
ordinary case, but it inserts a fresh poll job when the charge's job was deleted
or already finished) and `pull_forward_in_tx`, an `UPDATE jobs SET run_at =
now()`. **It writes no charge or intent state.** Unknown rail code → `404` (byte-identical to the router's
fallback); unparseable body → `400`; unknown reference → `202` (a different
answer would be an oracle for which references exist); accepted → `202`. _(The
unknown-reference reason also read "a rail must not be told to retry forever"
until 2026-10-21. MTN documents that it sends a callback once and never
retries it — <https://momodeveloper.mtn.com/api-documentation/callback>, read
2026-10-20 — and no Orange source says either way, so the oracle is the
reason.)_ Body bounded at 16 KiB. **A `GET` on this path is axum's bare `405`, not
the Stripe error envelope** — the same precedent `GET /v1/oauth/token` already
sets. Neither rail signs a callback, so it is a hint on both, and every body the
route has parsed was transcribed from `docs/flows/adapter-*.md` by this
repository's own tests.

## More

The guide for people is at
[vpay-oss.vaam.store](https://vpay-oss.vaam.store).

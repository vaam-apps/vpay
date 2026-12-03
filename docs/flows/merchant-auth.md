# Merchant authentication and the SDK wire contract

> **Restored by ADR-0037 (VPA-1), as one of two ways in.** A deployment whose
> `auth.methods` permits `machine_tokens` (the default, when the key is absent)
> accepts the bearer token this page's handshake mints on `/v1`, beside a signed
> request; one that permits `keypair` alone (vaam) does not mount the token door
> at all. The invariant below describes the `keypair`-only deployment. See
> [signed-transport.md](signed-transport.md#both-ways-when-the-deployment-permits-it)
> for the request side and
> [ADR-0037](../adr/0037-authentication-methods-are-deployment-configuration.md).

## The invariant

> **No `/v1` request is handled unless it is a signed message from a key the
> operator registered for a merchant. A bearer token, of any audience, is not a
> credential on `/v1`.**

**This page's handshake no longer authenticates `/v1`** (2026-10-26, VP-3,
[ADR-0035](../adr/0035-v1-is-a-signed-message-not-a-token.md)). `/v1` is the
signed transport of [signed-transport.md](signed-transport.md): a merchant's
backend seals each call with an Ed25519 key registered as
`merchant_clients[].cose_keys`, and nothing on the wire is a token. What
follows is the OP's token door, `/v1/oauth/*` — `private_key_jwt` client
authentication (RFC 7523) and `client_credentials` (RFC 6749 §4.4) — which is
still served until VP-4 deletes it, still mints a token for a registered
client, and is still held to its own contract by `merchant_token_flow.rs`. The
token it mints opens nothing: `merchant_token_flow.rs` (a) and (c) present it
to `/v1` and read the unsigned `401`. The SDKs do not call it; they have no
token code left. Read this page as the contract of the door that is closing, not
as how to integrate. [ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md)
records the earlier decision.

Everything below was derived from what the pinned OP actually enforces —
`authkestra-op = "=0.7.1"`, `src/client_assertion.rs` and
`src/handlers/token.rs` — not from the RFCs alone. Cited inline. Re-read at
`=0.13.1` on 2026-10-26: no rule below changed; the store traits those
functions call did.

## The handshake

```text
merchant backend (SDK)                         vpay (as OP for /v1)
      |                                                     |
      | 1. mint assertion: RS256 JWT, iss=sub=client_id,    |
      |    aud=<token endpoint>, jti=uuid, exp=now+60s      |
      |                                                     |
      | 2. POST <token endpoint>  (form-encoded)            |
      |    grant_type=client_credentials                    |
      |    client_id=…  client_assertion_type=…             |
      |    client_assertion=<jwt>  audience=vpay:v1         |
      |---------------------------------------------------->|
      |    200 { access_token, token_type, expires_in }      |
      |<----------------------------------------------------|
      |                                                     |
      | 3. /v1/* calls, Authorization: Bearer <access_token>|
      |---------------------------------------------------->|
      |                                                     |
      | 4. on expiry (or a 401): back to step 1 — there is  |
      |    no refresh token, by design (ADR-0010)           |
```

### 1. The client assertion

| Part         | Value                                                                                                                                                            | Why exactly this                                                                                                                                                                                                                                                                                                                                            |
| ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Header `alg` | `RS256`                                                                                                                                                          | The registered JWK is RSA; the OP derives the permitted algorithm set from the _key_, never from the header (`assertion_algorithms`), and refuses `none`/`HS*` before loading any key                                                                                                                                                                       |
| Header `typ` | `JWT`                                                                                                                                                            | Conventional; the OP does not read it                                                                                                                                                                                                                                                                                                                       |
| Header `kid` | Optional. If the merchant registered more than one key it is **required** and must match one registered `kid` exactly; with one registered key it may be omitted | `select_key`: no `kid` ⇒ the JWK Set must hold exactly one key, otherwise the assertion is refused rather than guessed                                                                                                                                                                                                                                      |
| `iss`        | `client_id`                                                                                                                                                      | RFC 7523 §3 points 1–2; the OP checks `iss == sub == client_id` of the registration it loaded                                                                                                                                                                                                                                                               |
| `sub`        | `client_id`                                                                                                                                                      | same                                                                                                                                                                                                                                                                                                                                                        |
| `aud`        | The OP's own token endpoint URL or issuer, as a single string                                                                                                    | RFC 7523 §3; the OP accepts either its token endpoint URL or its issuer identifier (`handlers/token.rs`, `authenticate_client`), **both derived from `deployment.public_base_url` and from nothing else**. The SDKs default it to the URL they POST to, which is right only when the merchant reaches vpay at the URL vpay publishes as its own — see below |
| `jti`        | UUIDv4, fresh per assertion                                                                                                                                      | Spent exactly once server-side (`ClientAssertionStore`, backed by `oauth_client_assertion_jtis` — see [status](../status.md)). Reusing one is indistinguishable from a replay and is refused                                                                                                                                                                |
| `exp`        | `now + lifetime`, lifetime **1..=300 s**, default 60                                                                                                             | `MAX_CLIENT_ASSERTION_LIFETIME_SECS = 300` on both the minting (`authkestra-engine`) and verifying side; anything further out is refused. The SDKs reject a configured lifetime outside that range at construction rather than clamping silently                                                                                                            |
| `iat`        | `now`                                                                                                                                                            | Emitted by `authkestra-engine`'s own minter; harmless to the OP, useful in logs                                                                                                                                                                                                                                                                             |
| `nbf`        | Not emitted                                                                                                                                                      | Optional in RFC 7523 §3; the OP validates it only if present                                                                                                                                                                                                                                                                                                |

The OP allows 60 s of clock leeway (`jsonwebtoken`'s default), so a merchant
clock a few seconds off still authenticates.

**`aud` is the OP's own name for itself, not the URL you POST to.**
`authenticate_client` compares the claim against exactly two strings —
`{deployment.public_base_url}/v1/oauth/token` and the
`{deployment.public_base_url}/v1/oauth` issuer (`vpay_api::op::issuer_for`) —
and against nothing else. A merchant whose server reaches vpay by an internal
URL (a compose service name, a private DNS name, a mesh address) must say so:
`assertionAudience` in `@vaam-apps/vpay-sdk`, `ClientBuilder::assertion_audience` in
`sdks/rust`. Both default to the token endpoint, which is right only when the
two coincide. Left wrong, every token request answers `invalid_client` /
`InvalidAudience` while the signature, the `client_id`, the `kid` and the
lifetime are all correct — the response says nothing about audiences, so this
is not a failure a merchant diagnoses from the wire.

That is a **third** string, not a redefinition of either of the two beside it,
and the three are worth keeping apart: the _token endpoint_ is where the request
is POSTed and nobody compares it; the _assertion audience_ is what the OP calls
itself; and the `audience` **request parameter** (`vpay:v1`, the next table) is
the resource server the minted token is for. It is
[ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md)-adjacent and changes
nothing that ADR decided — what changed on 2026-09-04 is that both SDKs stopped
conflating the first two.

### 2. The token request

`POST` to the token endpoint, `Content-Type: application/x-www-form-urlencoded`:

| Field                   | Value                                                                                                                                                                              |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `grant_type`            | `client_credentials`                                                                                                                                                               |
| `client_id`             | the merchant's `client_id` (RFC 7521 §4.2 makes it optional alongside an assertion; the SDKs always send it so a log line names the caller even when the assertion fails to parse) |
| `client_assertion_type` | `urn:ietf:params:oauth:client-assertion-type:jwt-bearer`                                                                                                                           |
| `client_assertion`      | the JWT from step 1                                                                                                                                                                |
| `audience`              | `vpay:v1` (see below)                                                                                                                                                              |
| `scope`                 | Only if the merchant configured one; otherwise omitted                                                                                                                             |

No `client_secret`, ever — the OP rejects a request presenting more than one
client-authentication method (`extract_credential`), and a merchant
registration has no secret to present.

**`audience=vpay:v1` is load-bearing, and no longer provisional.** Without a
requested audience the OP mints the access token with `aud = client_id`
(`handle_client_credentials`), and vpay's resource-server validator
(`vpay_api::resource_auth::Surface::Merchant.audience()`) requires
`aud = "vpay:v1"`, so a token minted without this field would be rejected by
every `/v1` route the moment one exists. Both SDKs therefore send it by
default and make it configurable.

The string is now defined once, as `vpay_config::MERCHANT_AUDIENCE`, and
`Surface::Merchant.audience()` returns that constant rather than a second
copy of the spelling — the "keep the two constants equal" instruction this
paragraph used to give is now structurally unnecessary. The third party to
the agreement, each merchant's `allowed_audiences`, is checked at boot:
`vpay_config::ConfigError::MerchantMissingV1Audience` refuses to start a
deployment whose merchant registration cannot target it, because neither
runtime symptom names the cause (`invalid_target` from the token endpoint if
the client requests the audience; a `200` carrying `aud = client_id` followed
by a bare `401` on every `/v1` call if it does not).

**Success response** (`authkestra_op::handlers::token::TokenResponse`):

```json
{ "access_token": "…", "token_type": "Bearer", "expires_in": 900, "scope": "…" }
```

No `refresh_token` on this grant, by the OP's own `client_credentials`
handler and by ADR-0010. `expires_in` is `OpConfig::access_token_ttl_secs`,
which `vpay_api::op` fills from `ACCESS_TOKEN_TTL_SECS` (900, deliberately not
configurable). _(The example read `"expires_in": 300` until 2026-09-23. It
was wrong from the day it was written, 2026-09-02, when the constant landed at
900 in the same change;
[examples/merchant-curl](../../examples/merchant-curl/README.md) and
[rotate-signing-key.md](../runbooks/rotate-signing-key.md) had the right
number.)_

**Error response** (`TokenErrorResponse`, HTTP 400/401):

```json
{ "error": "invalid_client", "error_description": "…" }
```

The SDKs surface this as a distinct authentication-error type carrying both
fields; it is never retried automatically.

### 3. Using the token

**Where this applies (ADR-0037).** On a deployment that permits `machine_tokens`
and `keypair` both, a request that is not a signed message is read as a bearer
call and checked as below; a request that is both signed and carries an
`Authorization` header is `400`. The SDKs do not speak this half yet (their token
modes return with VPA-6), so today a token caller is a plain HTTP client. The
answer to it is plain JSON, never sealed.

Every `/v1` request carries `Authorization: Bearer <access_token>`. The
SDKs cache the token and reuse it until `expires_in` minus a safety margin
has elapsed (margin: 30 s, or half of `expires_in` for very short TTLs —
integer arithmetic only), then transparently repeat steps 1–2. Concurrent
callers share one in-flight token request rather than each minting their
own; two assertions minted in the same second would spend two `jti`s for no
reason.

**Scopes, and what an omitted `scope` means.** The vocabulary is three
strings, defined once in `vpay_api::v1`: `payments:write`
(`SCOPE_PAYMENTS_WRITE`), `payments:read` (`SCOPE_PAYMENTS_READ`) and, since
PR #396, `account_holders:read` (`SCOPE_ACCOUNT_HOLDERS_READ`), which neither
payment scope implies. It is required by `GET /v1/account_holders` and by every
refund that carries a `destination` — on `mtn_momo` and `orange_money`, every
refund ([account-holder-lookup.md](account-holder-lookup.md) rule 5). The
`/v1` boundary requires `payments:write` for any method that is not a read
and either scope for `GET`/`HEAD` — write implies read, and an unknown verb
requires write, which is fail-closed
(`only_a_write_scope_authorises_a_method_that_is_not_a_read`,
`the_scope_names_are_the_ones_registrations_are_written_against`, both in
`backends/crates/vpay-api/src/v1/mod.rs`). A token carrying neither is
`403 forbidden` — not `401`, because the credential is valid
(`a_token_without_the_required_scope_is_403_not_401`,
`a_client_registered_for_no_scopes_is_forbidden_while_a_scoped_one_is_not`).

**A token request that names no `scope` is granted the client's registered
`scopes:` from the YAML** — RFC 6749 §3.3's "locally defined default",
defined here as the registration itself. Both SDKs omit `scope`, so this is
the path every SDK call takes. Applied in `vpay_api::op::token::token_handler`
before the grant runs, and it only ever _fills in_ an omitted value: a
request naming a narrower scope keeps it, and anything outside the
registration is still `invalid_scope`
(`the_default_scope_is_the_clients_own_registration_and_nothing_wider`).
An empty `scopes:` list is legal and means the client can mint a token and
be `403`ed by every `/v1` call it makes.

### 4. Re-authentication

On a `401` from any `/v1` route the SDK discards its cached token, performs
steps 1–2 once more, and retries the request **once**. A second `401` is
returned to the caller. A `401` from the token endpoint itself is never
retried.

## Endpoint locations — decided server-side on 2026-09-02

Until 2026-09-02 no ADR or code fixed the token endpoint's path; the
paragraph after the table records what fixed it. `authkestra-op` derives every OP endpoint from
one `issuer` string: token endpoint = `{issuer}/token`, JWKS =
`{issuer}/jwks.json`, discovery = `{issuer}/.well-known/openid-configuration`
(`OpConfig` in `config.rs`). The SDKs' **default** follows the existing
[`examples/merchant-curl`](../../examples/merchant-curl/README.md):

|                                      | Default                                        | Override     |
| ------------------------------------ | ---------------------------------------------- | ------------ |
| Issuer                               | `{base_url}/v1/oauth`                          | configurable |
| Token endpoint (and assertion `aud`) | `{issuer}/token` → `{base_url}/v1/oauth/token` | configurable |
| Resource base                        | `{base_url}/v1`                                | configurable |

**Decided by the server on 2026-09-02, and the SDK defaults were already
right.** `vpay_api::op::issuer_for` derives the issuer as
`{deployment.public_base_url}/v1/oauth` (trailing slash trimmed) and it is
the single derivation in the workspace — `MerchantOp::new` and
`vpay-server`'s `main` both call it, so the `iss` a token is stamped with,
the `iss` the validator pins and the `issuer` in the discovery document
cannot drift apart. `the_issuer_and_endpoints_are_what_the_sdk_derives_from_a_base_url`
pins the values; `the_jwks_and_discovery_documents_describe_this_process`
compares the served discovery document against what the SDK derived on its
own, over a booted server. It is a _deployment_ setting, not a per-SDK one:
`/v1/oauth` is not configurable, because a deployment that moved it would
silently break every merchant who took the default.

## The rest of this flow

The wire contract the SDKs implement, and the security review's limitations,
were 279 lines of this page until 2026-09-11. They are two pages now, moved
verbatim:

- [merchant-auth/resource-contract.md](merchant-auth/resource-contract.md) —
  encoding, headers, idempotency, resources, objects and errors
- [merchant-auth/verification-and-limits.md](merchant-auth/verification-and-limits.md)
  — webhook verification, what can go wrong, and the known limitations from the
  2026-09-02 security review

**The limitations are on the second page and are not a footnote**: read them
before you treat anything above as safe with money.

## Status

**Updated 2026-10-26 (VP-3 + VP-5 + VP-7): `/v1` is signed; this page's
handshake serves nothing on it.** The `EnvelopeLayer` is mounted on `/v1`
(`Required`, `mount_prefix("/v1")`): an unsigned request, a bearer token, a
disabled client, an unknown key and a replay are all the same coarse `401`.
Both SDKs seal (`sdks/rust` natively, `sdks/nodejs` through the same code
compiled to WebAssembly), the stripe-node adapter is a sealing `httpClient`, and
the shop, the Cypress tasks and every example sign. The OP, its JWKS and its
token endpoint remain only until VP-4. [signed-transport.md](signed-transport.md)
has the mechanism and its Status.

**Updated 2026-10-26 (VP-2): COSE keys registered; not yet verified on
requests.** `merchant_clients[].cose_keys` takes a merchant's Ed25519 public keys
(unpadded base64url, optional label) and boot refuses a malformed one or a
thumbprint registered twice. A resolver over them
(`vpay_api::merchant_keys`) maps a key to its merchant and scopes and treats a
`disabled_clients` row as no key at all; `vpay-wire` holds the per-operation
contract table a signed request will bind. **That was true on the day: nothing read
the keys on a request until VP-3 (above).**
[../status/backend.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/backend.md), "Merchant Ed25519 keys are
registered".

**Updated 2026-10-08 ([ADR-0028](../adr/0028-a-spent-jti-outlives-the-validators-leeway.md)):
a spent assertion's `jti` now outlives the validator's leeway.** The
paragraph on single use above is true only while the `jti` row exists, and the
hourly sweep used to delete it at `expires_at < now()`, where `expires_at` is
the assertion's own `exp`. `authkestra-op` (0.7.1, and 0.13.1 since 2026-10-26) accepts an assertion for up
to 61 s past `exp` (`jsonwebtoken`'s 60 s default leeway, which vpay cannot
set, on a whole-second `now`). A sweep landing in that 61 s let a captured,
already-spent assertion be replayed once for a second access token. The
window is `max(0, 61 s + db_clock_offset − api_clock_offset)` after `exp`;
about 1.7 % per assertion at zero skew. It is closed:
`ClientAssertions::delete_expired_client_assertion_jtis` takes a duration
and deletes `expires_at < now() - retain` on the database's clock, and the
worker passes `vpay_worker::CLIENT_ASSERTION_JTI_RETENTION` (5 minutes). The
row still stores the client's raw `exp`. Proven in
`backends/tests/integration/tests/merchant_token_flow.rs` by
`a_spent_assertion_past_its_exp_but_inside_the_leeway_cannot_be_replayed_after_a_sweep`
(the real worker sweep runs between the first use and the replay; with the
horizon at zero the replay was `200`) and, as the invariant that keeps the
horizon sufficient, `an_assertion_older_than_the_sweep_horizon_is_refused_by_the_validator`
(an `authkestra-op` or `jsonwebtoken` bump that widens the leeway past the
horizon fails CI). **Not covered:** a database clock more than about four
minutes ahead of an API replica's, which nothing checks. Evidence:
[../status/verification/2026-10-08-jti-purge-horizon.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-08-jti-purge-horizon.md).
_(This closes the clause on the struck "No cleanup job for spent `jti`s"
bullet below that said no test asserts the job runs the delete: the first of
those two tests does.)_

**Updated 2026-09-23 (RFC-0004 § 5): `GET /v1/payment_intents` and
`GET /v1/refunds` take a `customer` filter**, and so does
`GET /v1/checkout/sessions` ([hosted-checkout.md](hosted-checkout.md)).
Intents compare their own `customer_id`; refunds have no customer column,
so they compare their intent's, inside the join the tenant predicate already
makes. Both are checked for shape only and applied in the same `WHERE` as
`merchant_id`, so another merchant's real `cus_…` is an empty page
byte-identical to one that never existed, and a malformed one is the `400`
naming `customer` that `GET /v1/invoices` answers. Cursors keep
`GET /v1/invoices?customer=`'s rule: a cursor is a position in the
merchant's whole list, so one naming a row outside the filter pages from
there. `GET /v1/customers` stays unfiltered, deliberately. No migration was
added; which index serves each filtered query is on the evidence page,
[../status/verification/2026-09-23-customer-filters.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-23-customer-filters.md).

**Resolved for sessions created from 2026-09-23 on, by
[ADR-0025](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0025-session-customer-onto-intent.md).** A checkout
session created with `customer=X` on an intent that has no customer now
writes `X` onto the intent in the same transaction as the session insert. It
is a compare-and-swap on `customer_id IS NULL`
(`vpay_db::checkout_sessions::claim_intent_customer`). So its payment is
listed by all three filters, and a later session on that intent naming
another customer gets the `400` naming `customer`. Of two concurrent sessions
naming two customers for one such intent, exactly one is created. The other
gets the `400` a session naming a customer different from its intent's has
always got, byte for byte, or the one-open-session `409` if it read the
intent after the winner committed. Proven against a real Postgres by
`a_session_naming_a_customer_writes_it_onto_a_customer_less_intent`,
`two_sessions_naming_two_customers_for_one_intent_make_one_session_and_one_refusal`
and `a_session_naming_another_merchants_customer_writes_nothing_onto_the_intent`
(`checkout_sessions.rs`), and, for `POST /v1/invoices/{id}/pay`, by
`paying_an_invoice_writes_nothing_onto_its_intent_through_the_session`
(`invoices.rs`). Evidence:
[../status/verification/2026-09-23-session-customer-onto-intent.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-23-session-customer-onto-intent.md).

**Still true of historical rows.** Intents whose session named a customer
before this change were **not** backfilled, so they keep no customer. Their
payment is listed by `GET /v1/checkout/sessions?customer=X` and not by
`GET /v1/payment_intents?customer=X` or `GET /v1/refunds?customer=X`, and
that customer's erasure does not reach the charge's `payer_ref`. ADR-0025
§ No backfill says why: a backfill would have to choose between sessions
that named different customers. _(**The erasure half is corrected
2026-09-23 by [ADR-0027](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0027-erasure-reaches-through-checkout-sessions.md):**
erasure now reaches those charges through the session; see
[customers.md](customers.md) § Status. The list-filter half is still true.)_

_(Until ADR-0025, the same day, this paragraph read: "**One consequence,
recorded rather than decided.** A checkout session created with `customer=X`
on an intent that has no customer stores `X` on the session only. The
payment it collects is therefore listed by
`GET /v1/checkout/sessions?customer=X` and **not** by
`GET /v1/payment_intents?customer=X` or `GET /v1/refunds?customer=X`, which
read the intent's column. The column each list compares is accepted in
ADR-0024 (D12 for sessions); whether a session's customer should be written
onto a customer-less intent is its **open question 3**
(`docs/adr/0024-customer-filters-and-manual-payments.md`, not yet on
`master`). Nothing here changes until that is answered.")_

**`/dash/v1` refuses `customer`** (2026-09-23, same branch): until then
its `ListParams` ignored the unknown key and `GET /dash/v1/payment_intents?customer=…`
answered every customer's intents. It is a `400` naming `customer` now.

**Updated 2026-09-06: the whole kill-switch repository changed engine, and
nothing else changed.** `disabled_clients` (the row in the failure table
above) is read _and written_ through CrateStack now —
`find_unique(id).run(&system_context())` for the lookup,
`upsert(..).run(..)` for `disable_client` and
`delete_many().where_(..).run(..)` for `enable_client`, all in
`vpay_db::disabled_clients` — instead of through hand-written statements.
This paragraph said "the two writes are unchanged" until later the same day;
they moved too, and no raw sqlx against that table is left. The trait, the
answers, and the per-request-no-cache decision are all unchanged, and this is
still the only table in the workspace that runs through a generated data
layer.

It matters here for one reason a reader of this document should know:
CrateStack compiles a model's `@@allow` policy into the `WHERE` clause of a
read, so a missing `read` policy would make this lookup answer "not disabled"
for **every** client — the kill-switch silently off — without erroring. The
writes split two ways on the same question, which is worth knowing before
trusting one: a missing `create` or `update` policy makes `disable_client`
**error** (the policy is evaluated in Rust, ahead of the SQL), while a missing
`delete` policy makes `enable_client` return `Ok` and remove nothing, leaving
a client revoked. Two container-backed tests in
`backends/crates/vpay-db/tests/repositories.rs` —
`a_disabled_client_reads_the_same_through_both_paths` and
`a_client_disabled_through_cratestack_is_visible_to_both_paths` — exist to
make each of those red, and all four policy mutations plus two code mutations
were run against a real Postgres. **Corrected 2026-09-06: this paragraph said
the read parity test "has not been run yet" and was owed to CI. It has been
run** — `docs/status.md` § "The first CrateStack read" records the first
execution and the change that moved these writes ran it again, passing, with
its `@@allow("read", …)` mutation re-verified after the test's seed changed.
This sentence had simply not been updated when the earlier claim was.
`docs/status.md` § "The first CrateStack writes" carries all six mutations.

**Updated 2026-09-03 (Step 2): the journey now has a far end.**
`vpay-server` serves `POST /v1/oauth/token`,
`GET /v1/oauth/.well-known/openid-configuration` and
`GET /v1/oauth/jwks.json`, every other `/v1` path sits behind the
`AuthenticatedMerchant` boundary, **and five of that boundary's routes now
answer with a payment intent rather than a 404**: create, retrieve, list and
cancel return the object; confirm reaches the rail adapter. **Updated
2026-09-03 (Step 3): that adapter now makes a real HTTP call**, so confirm
answers `200` with the intent in `processing` or `requires_action`, or `409
charge_declined` / `502` — not the `501 not_implemented` this paragraph
recorded on the day it was written. The rail behind it has only ever been a
WireMock host, and nothing polls the resulting charge, so no intent has
reached `succeeded`. ~~`/v1/refunds`, `/v1/events` and `/v1/balance` are
still the honest 404~~ **— corrected 2026-09-05: `/v1/events` and
`/v1/events/{id}` have been served since Step 5 (2026-09-03), and this
sentence had been stale for two days.** `POST /v1/refunds` and
`GET /v1/balance` are still the honest 404, and that is the intended answer
rather than a placeholder.

**Updated 2026-09-05 (issue #45): `GET /v1/refunds/{id}` is served.**
Merchant-scoped by a join onto the owning intent — `refunds` has no
`merchant_id` column, and migration `0017` was deliberately not altered to
give it one — rendering `vpay_api::model::RefundObject`, the same renderer an
eventual `charge.refund.updated` will have to put in `data.object`. A foreign
merchant's refund and an id that never existed are the byte-identical
`resource_missing` 404, and so is an id that is not `re_…` even when a row
exists behind it. Proven by five container-backed cases in
`backends/tests/integration/tests/refunds.rs`
(`a_stored_refund_reads_back_through_the_sdk`,
`merchant_b_cannot_read_merchant_as_refund`,
`the_api_response_and_an_events_payload_for_one_refund_are_byte_identical`,
`a_refund_id_without_the_re_prefix_is_never_looked_up`,
~~`creating_a_refund_is_still_the_honest_404`~~). ~~**No merchant can create a
refund**: `POST /v1/refunds` is unrouted until wave 3~~ **— both corrected
2026-09-16 (wave 3). A merchant can create a refund**: all five refund routes
are mounted (RFC-0003 § 2), and the fifth case above was **renamed** when the
handler landed — it is `a_refund_is_created_pending_and_the_rail_is_instructed`
now, and it asserts a `201` and a `pending` row where its predecessor asserted
the nest's `unknown_route`. The four read cases are unchanged and still seed
their own rows deliberately, so that a change to the create path cannot quietly
change what they measure. **What did not move is the sentence this paragraph
exists for:** no rail has ever executed a refund — `mtn_momo::refund` is
written and MTN's Disbursements product has never been called, no REAL
credential for it exists in this project, and `orange_money::refund` is a
`NotImplemented` token — and **nothing settles a `pending` refund** (there is
no refund poll ladder, RFC-0003 open question 8). _(That clause read "because
`vpay_db::Refunds` exposes one read and no write" until 2026-09-15, when
RFC-0003 § 3 added `Refunds::create` and `Refunds::cancel`.)_

**Corrected 2026-09-16 (wave 3).** Two claims in the paragraph above are now
false and are left standing rather than rewritten: ~~"`POST /v1/refunds` is
unrouted until wave 3"~~ and ~~"nothing reachable over `/v1` writes a
refund"~~. Wave 3 arrived. Arm F mounted `POST /v1/refunds`,
`GET /v1/refunds`, `POST /v1/refunds/{id}` and
`POST /v1/refunds/{id}/cancel`, and arm G put all four plus the existing
retrieve in **both** merchant SDKs, with the `destination` a
`RefundDestination::Required` rail needs:

```text
POST /v1/refunds
  payment_intent=pi_...
  amount=2000                          # omit for a full refund
  destination[mtn_momo][msisdn]=%2B237600000200
```

The rail's own code is the outer key — the same envelope
`payment_method_data[<rail_code>]` uses on the confirm path — and the payee
must be **international, starting with `+`**: `RefundTarget::mobile_money`
refuses the bare national form because `vpay-provider` is not
Cameroon-specific, which is a rule `GET /v1/account_holders` deliberately does
**not** apply. Neither SDK canonicalises the number.

**What is still true, and is the sentence that matters:** no refund has ever
moved money. `orange_money::refund` is a `NotImplemented` token,
`mtn_momo::refund` is MTN's Disbursements `transfer` and that product has
never been called from this repository, and **nothing settles a `pending`
refund** — there is no refund poll ladder (RFC-0003 open question 8).

Both SDKs now drive a **real** `vpay-server` over a socket for this surface —
`sdks/rust/tests/live_refunds.rs` (behind the `live-stack` feature) and
`sdks/nodejs/src/refunds.live.test.ts` (its own vitest project), both run by
`just sdk-live`, both failing rather than skipping with no stack. The run, and
the demo-stack misconfiguration it found, are in
[docs/status/verification/2026-09-16-w3-sdk-refunds.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-09-16-w3-sdk-refunds.md).

**Evidence for the Step 2 half, run on this machine on 2026-09-03 with a
working rootless Docker daemon:** `cargo nextest run -p vpay-db -p
vpay-tests-integration` — **74 passed, 0 failed, 0 skipped**, of which 16 are
the new `backends/tests/integration/tests/payment_intents.rs` suite (its test
names are cited throughout this document and in
[`docs/status.md`](../status.md)) and 7 are `merchant_token_flow`, one more
than the six listed below. This is the first time the Docker-backed form of
the merchant-token tests has been observed passing here rather than against a
hand-rolled scratch database.

**The wire object is pinned against the Rust SDK's own type**, not a copy:
`the_merchant_sdk_deserialises_what_this_renders` decodes what
`vpay_api::model` renders into `vpay_sdk::PaymentIntent`, and
`the_wire_object_is_the_sdk_fixture` / `every_documented_key_is_present_including_the_null_ones`
pin all twelve keys including the three that must be present-and-null.
**The Node SDK's model is not exercised against this renderer by anything** —
its parity rests on the SDK-to-SDK form-body tests described below.

**Read the evidence before the claim.** `backends/tests/integration/tests/merchant_token_flow.rs`
boots a real router against a real Postgres. **It holds ten cases; this list
names seven of them** — a count corrected on 2026-09-05, having drifted twice:
`a_token_minted_with_no_audience_is_addressed_to_the_client_and_refused_on_v1`
was added after the list was first written (a token this server signed with no
requested audience carries the `client_id` as `aud` and is refused on `/v1`
for that alone) and is described here; the two default-scope cases
(`a_token_request_with_no_client_id_still_gets_its_registered_default_scope`,
`a_named_scope_narrows_and_an_unregistered_one_is_refused`) are described
under "Scope" above and are deliberately not repeated here. `cargo nextest
run -p vpay-tests-integration --test merchant_token_flow` is the count that
settles it, not this paragraph:

- `an_sdk_client_authenticates_and_reaches_the_honest_404` — the Rust SDK
  mints an assertion, exchanges it for a token, and reaches `/v1` past the
  authentication boundary. The 404 _is_ the assertion: it is only reachable
  with a valid token.
- `a_v1_request_with_no_bearer_token_is_the_401_envelope` — the other side
  of the boundary, over a raw client the SDK cannot impersonate.
- `a_disabled_client_is_refused_with_invalid_client_and_401` — the kill
  switch, with no restart in between.
- `a_dashboard_audience_token_is_refused_on_v1` — a token this same server
  signed, with a correct `kid` and a valid signature, refused for its `aud`
  alone.
- `the_jwks_and_discovery_documents_describe_this_process` — `/jwks.json`
  lists exactly the `kid` this process signs with, and discovery's `issuer`
  and `token_endpoint` equal what the SDK derived from the base URL on its
  own.
- `the_same_client_assertion_cannot_be_spent_twice` — one assertion, sent
  twice by hand; the second is `invalid_client`/401 while still inside its
  own lifetime.
- `the_three_grants_vpay_does_not_serve_are_refused_before_any_store`
  (**added 2026-09-05**) —
  `authorization_code`, `refresh_token` and
  `urn:ietf:params:oauth:grant-type:device_code`, each posted with a real
  freshly minted assertion and with every parameter its own handler would
  need, each answered **`unauthorized_client`/400**. This is what the
  "one grant only" claim at the top of this document actually rests on, and
  it is also load-bearing for the _implementation_: `/v1`'s OP fills the
  three `OpStore` slots those grants would use with fail-closed stores
  (`vpay_api::op::refusing_stores`) whose every method returns an error, and
  every authkestra grant handler renders a store error as `server_error` — so
  **`unauthorized_client` rather than `server_error`** is the proof that
  nothing reaches them. **Corrected 2026-09-05 by review:** an earlier version
  of this bullet said a store error would be a _500_. It would not. This
  endpoint answers everything but `invalid_client` with a 400
  (`only_invalid_client_answers_401`, in `op/token.rs`, asserts that for
  `server_error` by name), so the status is the same either way and the error
  code is the only thing that tells the two apart. Measured on the tree before
  the change too, with the previous Postgres-backed stores: the same
  `unauthorized_client`/400. See "The three OP stores that pinned sqlx 0.8"
  in [`docs/status.md`](../status.md).

**Evidence, corrected 2026-09-03.** The previous version of this paragraph
said these tests had run once, by hand, against a scratch database, because
testcontainers could not start on the authoring machine. That is no longer
the state: on 2026-09-03 all seven ran under testcontainers on this machine
as part of `cargo nextest run -p vpay-db -p vpay-tests-integration`
(**74 passed, 0 failed, 0 skipped**), against a real `postgres:16-alpine`
container. ~~**They have still never run in CI**~~ — **retired 2026-09-05:
they run in CI now.** CI run `33929374663` (2026-09-04, `master`, head
`33d6c25`) ran `cargo nextest run --workspace` on `ubuntu-latest` to
**1159 tests run: 1159 passed, 0 skipped** in 941 s, of which **163 are
`vpay-tests-integration`** — among them
`vpay-tests-integration::merchant_token_flow
the_jwks_and_discovery_documents_describe_this_process` and
`…::the_same_client_assertion_cannot_be_spent_twice`, both `PASS` in that
log. These are testcontainers suites and `ci.yml` notes they "fail loudly"
without a daemon rather than skipping, so a green run is evidence they
executed. **Still true:** no vpay outside a test
process has ever completed this handshake for a real merchant.
[`docs/status.md`](../status.md) records the state of that evidence and is
the page to check.

**Two constants in the flow above are defaults this code chose, not
decisions anyone recorded:** the access token's 900 s lifetime
(`vpay_api::op::ACCESS_TOKEN_TTL_SECS`) and the 24 h window a retired
signing key stays publishable (`vpay_api::op::keys::ROTATION_OVERLAP`).
[`docs/open-decisions.md`](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/open-decisions.md) lists both as open questions and this
work does not close them.

**Not done, and not hidden by any of the above:**

- ~~**No rail call, so no payment.** The SDKs implement eight resource
  endpoints; the server now routes five of them (create, retrieve, list,
  cancel, confirm) and none of the other three. `confirm` stops at the
  adapter's `NotImplemented` and answers `501` — no HTTP request has ever
  been made to a rail by this code, and no payment intent has ever left
  `requires_payment_method` except into `canceled`.~~ **Corrected 2026-09-20:
  confirm has reached a real rail since 2026-09-03 (Step 3)** — see "Updated
  2026-09-03 (Step 3)" above and the `confirm` row in
  [merchant-auth/resource-contract.md](merchant-auth/resource-contract.md)
  for current state.
- **`next_action` is never populated and `return_url` is dropped.** A
  redirect confirm validates `return_url` and discards it; `charges` has no
  column for it, and the `next_action` it would feed can only come from a
  successful `submit`.
- ~~**No `/v1/refunds`, `/v1/events` or `/v1/balance`.** Migrations `0017`
  and `0018` add the `refunds` and `events` schemas and nothing reads or
  writes either table.~~ **— corrected 2026-09-05, in both halves.**
  `/v1/events` and `/v1/events/{id}` have been served since Step 5
  (2026-09-03) and `events` is read by `vpay_db::Events`; `GET
/v1/refunds/{id}` is served as of issue #45 and `refunds` is read by
  `vpay_db::Refunds`. ~~**Nothing writes either table from `/v1`**, and that
  is the part that is still true: `POST /v1/refunds` is unrouted~~ —
  **corrected 2026-09-16 (wave 3): `POST /v1/refunds` is mounted with the
  other four refund routes (RFC-0003 § 2), and `vpay_api::v1::refunds` writes
  both tables from `/v1` — the `refunds` row and `charge.refunded` in one
  transaction. It still does not mean money moved.** `GET
/v1/balance` is unrouted, and events are otherwise written only by the
  settlement and expiry transactions inside `vpay-db`. The `refund` object's `fee` —
  migration `0031`, `vpay_api::model::RefundObject::fee` — is **read but
  never written**: the column is in the repository's projection and the key
  is on every refund this API renders, and because no rail has ever supplied
  a fee the value is `null` on every object this repository can produce.
  `orange_money::refund` is a `NotImplemented` token; `mtn_momo::refund` is
  written, and MTN's `202 ACCEPTED` carries an empty body with no documented
  fee field, so it reports `None` — and that product has never been called
  from this repository anyway. _(This read "because nothing writes a refund at
  all" until 2026-09-15; `vpay_db::Refunds::create` writes the row, and it
  writes no fee: nothing in this repository has ever had one to write. The
  clause naming a token on **both** rails was true for part of the same day
  and is not now.)_
- ~~**No scheduled idempotency sweep.** See the Idempotency section above.~~
  _(Struck 2026-09-23: wrong since Step 4 (2026-09-03). The worker's hourly
  `sweep_expired` job calls `Idempotency::sweep_expired`
  (`vpay_worker::handlers::sweep_expired`); see
  [merchant-auth/resource-contract.md](merchant-auth/resource-contract.md).)_
- **No rate limit on `/token`.** [ADR-0009](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0009-dashboard-oidc-provider.md)
  leaves it to Kubernetes ingress. The endpoint is public and
  unauthenticated by necessity (the credential is the request body), and
  nothing in this repository verifies that ingress actually limits it.
- ~~**No cleanup job for spent `jti`s.** `vpay-server` sweeps expired rows
  once at boot (`vpay_db::delete_expired_client_assertion_jtis`), which is a
  stopgap and labelled one; there is no timer, because the worker's job loop
  does not exist. A long-lived process grows that table monotonically.~~
  _(Struck 2026-09-23: wrong since Step 4 (2026-09-03). The same hourly
  `sweep_expired` job also calls `delete_expired_client_assertion_jtis`, so a
  long-lived deployment's table is bounded by an hour's worth of expired rows.
  The delete itself is pinned by
  `expired_client_assertion_jtis_are_swept_and_live_ones_are_kept`
  (`backends/tests/integration/tests/client_store.rs`); no test asserts that
  the job runs it.)_
- **No runtime key rotation.** One key per process; rotating means
  restarting with a new Secret. A rollback to a retired `kid` is refused
  rather than silently accepted.
- **The signing-key PEM is not zeroized.** Key bytes may linger in freed
  heap; `vpay_api::op::keys`'s module docs state this deliberately.
- ~~**`sdks/nodejs` has still never spoken to a vpay.** All 126 of its tests
  run against its own `node:http` stub, and the integration suite above uses
  the Rust SDK.~~ _(Struck 2026-09-23: wrong since 2026-09-10, when
  `sdks/nodejs/src/invoices.live.test.ts` began driving a real `vpay-server`
  over a socket, joined by `refunds.live.test.ts` on 2026-09-16. CI's `e2e`
  job runs both through `pnpm --filter @vaam-apps/vpay-sdk test:live`, and
  every such run starts with this SDK's own `client_credentials` handshake.)_
  `just sdk-conformance-node` remains a manual recipe outside `just ci`.

What the SDKs themselves prove is unchanged by any of this:

- **Rust SDK** (`sdks/rust`, crate `vpay-sdk`): the assertion it mints is
  accepted by the real verifier, `authkestra_op::client_assertion::
verify_client_assertion` at the pinned 0.13.1, against a `ClientRegistration`
  holding the corresponding public JWK — with and without a `kid` — and an
  assertion signed by a different key, or for a different audience, is
  refused by that same verifier (`tests/op_conformance.rs`). Since
  2026-09-02 the same check runs against the registration the _server_
  builds from YAML, in `vpay-api`'s own tests
  (`an_sdk_minted_assertion_verifies_against_the_registration_this_module_builds`,
  with `an_assertion_signed_by_a_key_this_merchant_did_not_register_is_refused`
  as the negative control). The token exchange, token caching, single-flight
  refresh, the 401 re-auth, every resource's exact form-encoded body and
  path, and the error envelope mapping are each exercised against a
  `wiremock` HTTP stub, asserting the bytes on the wire. The webhook
  verifier never touches the network; its cases are unit tests in
  `src/webhooks.rs`.
- **Node SDK** (`sdks/nodejs`, package `@vaam-apps/vpay-sdk`): the same set, against a
  real `node:http` server started by the test, with the assertion's
  signature verified by `node:crypto` against the public key and its claims
  asserted one by one against the table above. Node cannot link the Rust
  verifier, so `just sdk-conformance-node` bridges the gap: it mints an
  assertion with the built Node SDK and pipes it into
  `sdks/rust/examples/verify_assertion.rs`, which runs the real
  `verify_client_assertion`. It is a recipe, not a CI gate; `docs/status.md`
  records when it was last run and what it printed.
- **Form-body parity** between the two SDKs is pinned by tests in
  `sdks/rust/src/form.rs` that carry the exact string the Node encoder
  emitted for the same parameters.
- **Both SDKs separate the assertion's `aud` from the URL the token request is
  POSTed to** (2026-09-04, Step 9 lane 5b). Proven by
  `sdks/rust/tests/op_conformance.rs`'s
  `the_real_verifier_refuses_a_client_that_reaches_vpay_internally_and_sets_no_audience`
  and `the_real_verifier_accepts_the_same_client_once_assertion_audience_is_set`,
  which run a real `Client`'s assertion through the real pinned
  `authkestra_op` verifier, and by `examples/shop/src/server/vpay.test.ts` on
  the Node side — verifier-_shaped_ rather than the verifier itself, which is
  the standing Node gap two bullets up. [`docs/sdks/parity.md`](../sdks/parity.md)
  records the capability ✅/✅. **The defect this closed had never been caught by
  a test on either side**: it needed a merchant's server reaching vpay by a name
  vpay does not publish as its own, and until `examples/shop` ran inside the
  compose network, nothing in this repository did.

See [`docs/status.md`](../status.md) for the row-by-row account.

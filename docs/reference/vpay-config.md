# `vpay-config` reference

Why the code in `backends/crates/vpay-config` looks the way it does, and the
boot sequence the one binary in `backends/apps` follows, in both of its
long-running modes. The crates' own doc comments say _what_ each item is and
link here.

Tier: an [ADR](../adr/) records a decision, a [flow](../flows/) describes a
process, and a reference page like this one explains why a particular piece of
code is shaped the way it is. The _process_ this page's boot section supports is
[configuration.md](../flows/configuration.md); what follows is the code's side
of it.

- [The boot sequence](#the-boot-sequence)
  - [Why this order](#why-this-order)
  - [What is shared and what stays per-binary](#what-is-shared-and-what-stays-per-binary)
  - [Exit codes](#exit-codes)
- [Optional flags that are required in practice](#optional-flags-that-are-required-in-practice)
- [OAuth client shapes](#oauth-client-shapes)
- [The `checkout:` block, and `checkout_origins`](#the-checkout-block-and-checkout_origins)
- [`merchant_clients[].invoices` — the `pay` forwarding defaults](#merchant_clientsinvoices--the-pay-forwarding-defaults)

---

## The boot sequence

`vpay-server` and `vpay-server worker` run the same steps in the same order.
`vpay-server`'s `run` is written as that list and nothing else; each step is a
named function, so "what happens before what" is answerable by reading a dozen
lines.

They were two binaries, `vpay-server` and `vpay-worker-bin`, until 2026-09-07
(issue #77). "The same steps in the same order" was then a _convention_ held up
by two near-identical `main`s and by the tests below; it is now a fact of the
code — steps 1-3 run once in `main`'s `run`, before the subcommand is even
dispatched, and steps 4 onward are `vpay_api::boot` calls both modes make.

| #   | Step                                                                            | Where                                                       |
| --- | ------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| 1   | Install SIGINT/SIGTERM handlers                                                 | `vpay_config::ShutdownSignals::install`                     |
| 2   | Install the rustls `CryptoProvider`                                             | each binary's `install_crypto_provider`                     |
| 3   | Install the Prometheus recorder                                                 | each binary's `install_recorder`                            |
| 4   | Initialise tracing per `--log-format`                                           | each binary's `init_tracing`                                |
| 5   | Build the one outbound HTTP client the rails share                              | `vpay_provider::http::client_with_timeouts`                 |
| 6   | Key this binary's linked adapters by `providers.code`                           | `vpay_api::boot::adapters_by_code`                          |
| 7   | Load, resolve `${ENV}` in, and validate the YAML                                | `vpay_api::boot::load_config` → `vpay_config::Config::load` |
| 8   | Join the YAML's rails against the linked adapters, and refuse an incoherent one | `vpay_api::boot::boot_seeds`                                |
| 9   | Connect to Postgres and run migrations                                          | `vpay_api::boot::open_migrated_database`                    |
| 10  | Reconcile `currencies` and `providers` (boot step 4 of the flow doc)            | `vpay_api::boot::reconcile_reference_tables`                |
| 11  | Everything binary-specific (signing key, listeners, the job loop)               | each `main.rs`                                              |

### Why this order

**Signal handlers first, before tracing.** A handler installed later is only
live once its future is first polled, which is the startup race
`ShutdownSignals` exists to close. A failure here is a hard startup failure
rather than a logged warning that lets the process continue with no graceful
shutdown path at all.

**Process-wide defaults before anything that could consume them.** The crypto
provider must be installed before the first `reqwest::Client` is built, and the
metrics recorder before the first `metrics::` macro runs — a metric recorded
before the recorder exists goes nowhere and is never recovered.

**The cheapest hard failure first.** Steps 7 and 8 need no network round trip, so
a broken YAML file, or a `providers[]` entry naming a rail this binary links no
adapter for, fails in milliseconds instead of after paying for a Postgres
connection and a migration run the process is about to throw away.
`vpay-server/tests/cli.rs`'s `a_provider_code_with_no_linked_adapter_is_exit_78`
needs no container precisely because of that placement, so moving `boot_seeds`
below the connect would break it.

**Step 8 is also where a self-contradicting adapter is refused** (2026-09-10,
issue #61): a configured rail whose `Capabilities` declare
`supports_partial_refunds` without `supports_refunds` is
`ConfigError::IncoherentCapabilities`, exit `78`, before step 9 opens a pool.
The same rail used to reach step 10 and break migration 0002's
`partial_refunds_imply_refunds` CHECK, which is exit `1` — a supervisor being
told to page someone about a healthy database. It is not something a YAML can
cause (a capability set is the adapter's, not the file's); it is a linking
mistake, and this is the step that would otherwise pass it on.
`backends/tests/integration/tests/boot_coherence.rs` measures both numbers in
this order, against a real Postgres.

**Connect and migrate before binding a listener.** A server that binds its port
before proving the database is reachable and up to date would start accepting
connections it cannot serve correctly. `/healthz` runs a real `SELECT 1`, so a
process with no database behind it would be lying about its own readiness.

**Reconcile after the migrations, before anything else assumes the database
agrees with the config.** The tables have to exist first. It is fatal on
failure: a `providers` table that still enables a rail an operator removed is a
deployment that would keep taking charges on it.

Two things make it safe to run the reconcile from **both** binaries rather than
nominating one as the writer, and neither is "idempotence". Idempotence covers
_repeating_ a reconcile, which is not what happens during a rollout — there, two
of them _overlap_:

- they cannot interleave, because the reconcile's transaction opens by taking
  `vpay_db::lock_keys::CONFIG_RECONCILE` (proven taken by
  `reconcile_waits_for_the_boot_lock_and_proceeds_once_it_is_released`);
- they cannot disagree about _what_ to write, because the seeds come from one
  shared derivation — `vpay_api::boot::boot_seeds`, over each binary's own
  linked rails.

What is still true and worth stating plainly: two processes configured with
_different_ YAML will each write their own view, last commit winning. Nothing
detects that, and nothing should — the lock makes the outcome one of the two
inputs rather than a mixture of both.

**The observability listener is bound last**, after the config, the database,
the migrations, the reconcile and (on the server) the validator. That ordering is
the entire definition of `/livez`: this process answers `ok` only once every one
of those has succeeded, so a probe against a server that is still starting, or
one that is about to exit 78 or 69, gets a connection refusal rather than a
cheerful 200. Nothing in the `/livez` handler checks anything; the bind is the
check. It is never bound on `--bind`: `/metrics` names every rail, route and
error code this deployment has, and `--bind` is the port an Ingress fronts.

### What is shared and what stays per-binary

Shared, in `vpay_api::boot`, because both modes write the same two tables in
the same database and a divergence there would be silent: keying the adapters,
the YAML→seed join, the connect/migrate call and the reconcile call.

**This section listed four things as deliberate per-binary duplicates until
2026-09-07.** Issue #77 folded `vpay-worker-bin` into `vpay-server` as the
`worker` subcommand, and every one of those duplicates was deleted rather than
kept — not because the arguments for them were wrong, but because each rested
on a premise ("the two deploy independently", "the two are free to diverge as
they grow", "a shared helper would need a crate that depends on both
`vpay-config` and `vpay-db`") that a single binary does not have. What they
were, and where each one went:

- **The `adapters()` list of linked rails** (Step 2's D6). The worker had its
  own copy so that its capabilities were not a function of the API server's
  crate. It now calls `vpay_server::adapters`, which is in the same crate.
  `cargo xtask verify-no-mocks` walks the dependency graph from the binary
  root — one root now, and `SHIPPING_PACKAGES` is still an array because a
  second shipping binary is a plausible future.
- **`install_crypto_provider`, `init_tracing`, `install_recorder`,
  `exit_code_for`.** One of each, in `main.rs`. The `anyhow`-at-the-boundary
  argument that made a _library_ helper impossible is unaffected and still
  holds: `exit_code_for` still takes an `&anyhow::Error` and still lives in the
  binary, where ADR-0011 puts it. What changed is only that there is one binary
  to put it in. `StartupError`'s two variants — `MissingSigningKeyFile` and
  `UnusableConcurrency` — merged into one enum for the same reason; both
  classify `Category::Configuration`, so the merge cannot move an exit code,
  and the two subprocess cases named under "exit codes" below are what would
  catch it if it did.
- **Everything after step 10 is still per-mode**: with no subcommand the
  process loads the RS256 signing key, binds the traffic listener and mounts
  the router; `worker` validates `--worker-concurrency`, projects each rail's
  `ProviderConfig` and the merchant webhook endpoints, and runs the job loop.
  That is the one item on this list the merge did not touch, because it was
  never a duplicate.

### Exit codes

Per [ADR-0011](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0011-error-modelling.md)'s Tier 3 and
[errors.md](../flows/errors.md)'s table. `exit_code_for` walks the `anyhow`
chain for typed leaves and asks each one for its own `Category`; the code is
derived from that category, never chosen at a call site.

The order it looks in is load-bearing, not alphabetical: `ConfigError` and
`SigningKeyError` are looked for **before** `DbError`, because a chain can
plausibly contain both (a config that names an unreachable database) and in that
case the operator's actual problem is the configuration — `78` ("fix the
deploy") is more useful than `69` ("wait for Postgres").

`DbError` being last does **not** mean it always means `69`: the arm asks the
leaf for its own category, and `DbError::SigningKeyRetired` (a deployed Secret
naming a key this database has already retired) classifies as
`Category::Configuration`, so it exits `78` from that same arm. That is the point
of deriving the code from `Classify` rather than from which leaf matched.

Anything the walk does not recognise — a `clap` failure that got this far, a
bind error, an `anyhow!` from somewhere new — falls through to
`Category::Internal`, i.e. exit `1`. That fallback is deliberately the
pessimistic one: an unclassified startup failure in a payment binary should look
like a bug, not like a known condition.

`main` is synchronous and returns `ExitCode` rather than `anyhow::Result<()>`:
the `Termination` impl for `Result` prints the error with `Debug` and always
exits `1`, which is exactly the "a supervisor cannot tell 'fix the YAML' from
'Postgres is down'" problem ADR-0011 was written to fix. The message goes to
stderr with `eprintln!` rather than `tracing::error!`, because the earliest
failures happen _before_ a subscriber is installed and a `tracing` event would be
dropped on the floor; `{error:#}` renders the whole context chain on one line, so
the `.context(..)` calls actually reach an operator.

---

## Optional flags that are required in practice

`--config`/`VPAY_CONFIG`, `--database-url`/`DATABASE_URL` and (on the server)
`--oauth-signing-key-file`/`VPAY_OAUTH_SIGNING_KEY_FILE`,
`--envelope-signing-key-file`/`VPAY_ENVELOPE_SIGNING_KEY_FILE` and
`--envelope-signing-key-next-file`/`VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE` (VP-3;
wherever `/v1` is mounted, and since VP-6a wherever the management surface
is) are all
`Option<...>` at the clap level and all required by the binary that reads them.

The split is deliberate. clap's own "required" would make the flag mandatory for
`--help` and for every subcommand a binary might grow, and it would report a
missing value as a usage error with clap's exit code rather than as a classified
startup failure. Requiring them _at the point of use_ means each one produces a
typed leaf — `ConfigError::MissingPath`, or the binary's own `StartupError` —
that `exit_code_for` classifies as `Category::Configuration` and turns into exit
`78`, "fix the deploy".

**That sentence was written before it was true of all three, and it is true
of all three since 2026-09-10** (issue #87). `--database-url` raised a bare
`anyhow` context string until then, so it fell through to
`Category::Internal` and exit `1` while this paragraph said otherwise — the
gap `docs/status.md`'s CLI row had recorded since 2026-09-02. It is
`StartupError::MissingDatabaseUrl` now, raised from `main.rs`'s `boot` and
from `worker.rs`'s, and `a_missing_database_url_is_exit_78_naming_the_problem` and its `worker::` twin in `backends/apps/vpay-server/tests/cli.rs` fail if either site goes back.
The variable is `DATABASE_URL`, not `VPAY_DATABASE_URL`: sqlx's spelling,
and the one place in this CLI where the `VPAY_` prefix does not apply, which
is worth knowing because a message that gets it wrong sends an operator to
export a variable nothing reads.

Which inputs a process requires is a property of _that process_, which is why
`StartupError` is defined in the binary rather than in this crate. Which inputs
a _mode_ requires is likewise a property of that mode, and the CLI still says
so: `vpay-server worker --oauth-signing-key-file …` is a parse error (so is either
envelope key flag), and `vpay-server --worker-concurrency …` with no subcommand
is too.

### serve-only flags are refused beside `worker`, in both positions

`vpay-worker-bin` could not be handed the signing key _at all_ — the flag did
not exist on that binary. `vpay-server` accepts `--oauth-signing-key-file`
because it must, so folding the two binaries into one (issue #77) put the
flag within reach of the worker's command line. Two positions, two
mechanisms, one outcome:

| Command line                                    | Refused by                                                                           |
| ----------------------------------------------- | ------------------------------------------------------------------------------------ |
| `vpay-server worker --oauth-signing-key-file …` | clap — the flag is on `ServerArgs`, is not `global`, and so is not on the subcommand |
| `vpay-server --oauth-signing-key-file … worker` | `vpay_config::cli`'s `SERVE_ONLY_FLAGS`, checked in `ServerArgs::parse_checked`      |

`SERVE_ONLY_FLAGS` also lists `--envelope-signing-key-file` and
`--envelope-signing-key-next-file`, which behave exactly as the OAuth key's flag
does (`the_worker_subcommand_is_not_handed_the_signing_key` asserts all three). `--bind` is the second entry in that table and behaves identically: the job
loop routes no traffic, so a `--bind` on its command line would open a port
nothing serves.

The second row is not clap's doing and cannot be. `args_conflicts_with_subcommands`
would express it declaratively and is unusable here — it conflicts _every_
top-level argument with every subcommand, and `--config` working on either
side of `worker` is precisely what `CommonArgs`' `global = true` exists for.
So the check reads `ArgMatches::value_source` after the parse and refuses
only `ValueSource::CommandLine`. This spelling parsed and was read by nothing
between #77 landing on 2026-09-07 and the review of the same day; it is the
`--public-base-url` trap described above, and it gets the same answer.

**`VPAY_OAUTH_SIGNING_KEY_FILE` and `VPAY_BIND` in the environment stay
ignored, not refused** — exactly as `VPAY_PUBLIC_BASE_URL` is, and exactly as
`vpay-worker-bin` ignored them (clap reads an environment variable only for a
flag its parser declares). Somebody who typed the flag beside `worker` is
confused and is told; a deployment that hands both containers one env block
is not, and must not become a `CrashLoopBackOff`.

**None of this is the guarantee, and the CLI is the wrong place to look for
one.** What keeps the key away from the worker is where it is _mounted_: the
worker Deployment templates no `signingKey` volume and sets no
`VPAY_OAUTH_SIGNING_KEY_FILE` (`deploy/helm/vpay/templates/deployment-worker.yaml`,
verified on the rendered output — its `volumes` list is empty where the
server's is `['signing-key']`), and the compose worker service mounts no key
file. A flag naming a path that is not in the container was never the risk.

A payment gateway that boots with no validated deployment configuration, or with
no database, is exactly the half-configured process
[ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0003-yaml-configuration.md) says must never serve traffic —
`/healthz` included.

---

## OAuth client shapes

Statically registered OAuth2/OIDC clients
([ADR-0010](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0010-merchant-auth-private-key-jwt.md),
[dashboard-auth.md](../flows/dashboard-auth.md)). Two kinds, both loaded from
YAML (ADR-0003) and both, structurally, carrying no client secret:

- `MerchantClient` — a merchant's `/v1` credential: since VP-3 one or more
  Ed25519 public keys (`cose_keys`, 43 characters of unpadded base64url each,
  optionally labelled), against which every request's signature verifies
  ([signed-transport.md](../flows/signed-transport.md)). vpay never sees a
  merchant's private key. The `jwks` set it also carries serves only the OP's
  `client_credentials` + `private_key_jwt` token endpoint (RFC 7523), which
  opens nothing on `/v1` and is removed by VP-4.
- ~~`DashboardClient` — the single `/dash/v1` client: authorization-code plus
  PKCE, a public client with no secret at all, requesting exactly one read-only
  scope.~~ **Deleted 2026-10-26 (VP-6a,
  [ADR-0036](../adr/0036-the-console-is-a-signed-message-under-a-paired-key.md)).**
  `dashboard:` (`Dashboard { merchant_id }`) names the one tenant `/dash/v1` reads
  and nothing else; a person's credential is a console key in the database, not
  a registration here. `service_clients:` (`ServiceClient { client_id,
capabilities, cose_keys }`) registers the services allowed to call `/svc/v1`;
  see "`service_clients`" below. The table that follows describes the OP's
  client conversion for merchants; its `DashboardClient` rows are the record of
  what stood.

### Why these types, and not `authkestra_op::client::ClientRegistration` directly

`vpay-config` deliberately does not depend on `authkestra-op` — that crate, and
the `ClientStore` that converts these types into a real `ClientRegistration`,
belong to the auth-wiring work that owns `backends/crates/vpay-api/**`, not to
config loading. These types are shaped to make that conversion mechanical:

| This type                                                  | `ClientRegistration` field                      | Fixed by client kind, not YAML                                                                    |
| ---------------------------------------------------------- | ----------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| `MerchantClient::client_id` / `DashboardClient::client_id` | `client_id`                                     |                                                                                                   |
| `MerchantClient::jwks`                                     | `jwks` (wrapped in `Some`)                      |                                                                                                   |
| `MerchantClient::grant_types`                              | `grant_types`                                   |                                                                                                   |
| `MerchantClient::scopes`                                   | `scopes`                                        |                                                                                                   |
| `MerchantClient::allowed_audiences`                        | `allowed_audiences`                             |                                                                                                   |
| `DashboardClient::redirect_uris`                           | `redirect_uris`                                 |                                                                                                   |
| `DashboardClient::scope`                                   | `scopes` (wrapped in a single-element `vec![]`) |                                                                                                   |
| —                                                          | `client_secret_hash`                            | always `None` — see "No secret, ever" below                                                       |
| —                                                          | `token_endpoint_auth_method`                    | `PrivateKeyJwt` for merchants, `NoAuth` for the dashboard (RFC 7523 / public client)              |
| —                                                          | `require_pkce`                                  | always `false` for merchants (server-to-server, no browser step), always `true` for the dashboard |

`token_endpoint_auth_method` and `require_pkce` are not YAML fields on purpose:
they are invariants of _being_ a merchant client or _being_ the dashboard
client, never a per-deployment choice, so there is nothing for an operator to
configure — or misconfigure — there. `grant_types` stays a real YAML field on
`MerchantClient` specifically because ADR-0010 needs something to enforce
_against_: "declares any grant other than `client_credentials` is fatal" is a
validation rule over a value an operator could actually type, not a tautology
over a hardcoded constant.

### No secret, ever

Both types carry a `client_secret: Option<String>` field whose only legitimate
value is `None`. It exists so a config that accidentally carries a secret is
refused at boot (`ConfigError::ClientSecretPresent`, checked in
`Config::validate_all`) rather than silently ignored — the field would otherwise
just vanish into "unknown YAML key" territory, which is not the fail-fast story
ADR-0003 promises. Never populate it in a real config; it is a trap, not a
feature.

### `merchant_clients[].cose_keys` — Ed25519 keys for the signed transport (VP-2)

```yaml
merchant_clients:
  - client_id: acme-cameroon
    cose_keys:
      - public_key: 11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo # 43 characters
        label: ci-2026-10
```

Public keys a merchant signs `/v1` requests with. **They coexist with `jwks` and
nothing reads them on a request yet**: `jwks` stays required, the OAuth path is
unchanged, and the registry the signed transport will verify against
(`vpay_api::merchant_keys`) has no router in front of it until VP-3. An empty or
absent list is legal today.

- **`public_key`**: the 32-byte Ed25519 key as **unpadded base64url**, the
  encoding of a JWK's `x`. Padded, standard-alphabet, hex and PEM values are
  refused rather than guessed. Ed25519 is the only algorithm, so there is no
  `alg`: cratestack's verifier also takes ESP256 and HMAC, and a shared HMAC
  secret is what "no shared secret" rules out.
- **`label`**: optional, non-blank, at most 64 characters, read by humans only.
- **Identity is the RFC 9679 thumbprint**, derived, never written.
- **Boot refuses** (`ConfigError::MalformedCoseKey`, naming the client and the
  entry's position from 0) a value that is not base64url, not 32 bytes, or not
  a curve point; and (`ConfigError::DuplicateCoseKey`, naming the thumbprint
  and both clients) a key registered twice, across merchants or within one. A
  shared key would make one signature authenticate as either tenant. Uniqueness
  is over the thumbprint, so two spellings of one key do not slip through.
- A small-order point is accepted at boot and can never verify: cratestack's
  verifier is strict (`verify_strict`'s checks).
- YAML adds, `disabled_clients` subtracts, exactly as for `jwks`.

---

## The `checkout:` block, and `checkout_origins`

Step 9. Two additions, one deployment-wide and one per merchant, and the
reason they are separate is that they answer different questions:
_where is vpay's own checkout page_, and _who may frame it_.

### `checkout.public_base_url`

Its own block rather than a field on `deployment`, because it describes a
**second deployable**: `frontends/apps/checkout` is its own image and its own
Ingress, while `deployment.public_base_url` is the API's origin and is what
every rail callback URL is derived from. Conflating them would mean a
deployment serving checkout on its own host could not say so without also
moving every rail callback.

Every payer link vpay mints is built on it:

```text
hosted    {public_base_url}/c/{cs_id}#{client_secret}
embedded  {public_base_url}/e/{cs_id}?key={pk}#{client_secret}
return    {public_base_url}/c/{cs_id}/return?t={return_token}
```

`Option`, and **absent is a complete answer rather than a missing one**: most
deployments of this repository serve no checkout page, and the honest
behaviour for one of them is to refuse `POST /v1/checkout/sessions` with
`checkout_not_configured` rather than hand a merchant a `url` that resolves to
nothing. That is AGENTS.md's second rule applied to a configuration gap.

The rules (`validate_checkout_base_url`) are: a parseable `http(s)` URL with a
host, no userinfo, no query, no fragment, at most 2048 characters — and
`https` under `deployment.livemode`, as its own variant
(`InsecureCheckoutBaseUrl`) rather than one more shape reason, because the fix
is different. That last rule matters more here than for most hosts: a
plaintext base URL puts a live payer credential in clear on the wire on every
checkout, which is the one thing a URL fragment's own protection cannot help
with.

**A path prefix is accepted on purpose.** Whether production puts the checkout
app on its own host (`https://checkout.example`) or under a path on the API
host (`https://api.example/checkout`) is a decision the Step 9 plan reserves
for the maintainer, and the chart templates both — so refusing a path here
would be this crate taking a decision that was reserved. A query or a fragment
_is_ refused, because vpay appends path segments to this value and there is no
correct way to append a path to a URL that already has one.

A trailing slash is accepted and normalised away once, in
`vpay_api::ResourceConfig::from_config`, so no link-building call site has to
remember: `format!("{base}/c/{id}")` over `https://checkout.example/` would
otherwise produce `//c/…`, which is a protocol-relative URL naming a
different host entirely.

Stub markers (`localhost`, `wiremock`) are **not** refused, unlike
`validate_host`. Those markers describe a _rail_ host that a livemode
deployment must never talk to; this is a page a developer's own browser opens,
and the livemode `https` rule already refuses `http://localhost:3001`.

### `merchant_clients[].checkout_origins`

The list `Content-Security-Policy: frame-ancestors` is built from (D4) —
which sites may put vpay's embedded checkout page in an iframe.

Each entry is an **origin**: scheme, host, optional port, and nothing else.
That is what a CSP `host-source` is, and the check is unusually literal about
it — including refusing a bare trailing slash — because the failure mode is
silent. A browser handed `https://shop.example/checkout` in `frame-ancestors`
does not treat it as `https://shop.example`; depending on the browser it
ignores that source or discards the whole directive, and both look, from the
merchant's side, exactly like "vpay will not let me embed". The check is
against the **raw text** rather than the parse for the same reason:
`url::Url::parse` normalises `https://shop.example` to a `path()` of `/`, so
asking the parse "is there a path?" answers yes for the one spelling that is
correct.

**Not secret**, on the same footing as `publishable_keys` and for a stronger
reason: an origin is the merchant's own public website. `GET
/v1/browser/checkout/origins?key=…` therefore takes a publishable key and no
`client_secret` at all — there is nothing here to protect, and a secret in a
lookup the checkout app makes server-side would end up in the Next server's
logs.

**An empty list is the fail-closed default and is what most registrations
should have.** It means no site may embed; the page answers `frame-ancestors
'none'`, and hosted checkout is unaffected because it is never framed.

Uniqueness is checked across _every_ merchant, before any single origin's
shape, for the reason the publishable-key walk runs in that order — and the
consequence is sharper here than for a key. The checkout app looks the list up
**by publishable key**, so two merchants sharing an origin means whichever of
them a payer's key names decides whether the _other_ merchant's site may frame
the page: a security answer with two values depending on iteration order.

Origins with **no** `checkout.public_base_url` are refused
(`CheckoutOriginsWithoutBaseUrl`): there would be no page for them to frame,
and an operator who wrote them believes embedding works. The reverse pairing —
a base URL and no origins anywhere — is legal and normal; it is a
hosted-checkout-only deployment.

### An origin must be spelled the way a browser spells it

Every rule above is about a value that is not an origin. This one is about a
value that _is_ one, spelled a way the thing that consumes it does not
recognise: `https://Shop.example`, `https://shop.example:443` and
`https://shöp.example` all parse, name a host, are `https`, and carry no path,
query, fragment or credentials.

The checkout app filters its `frame-ancestors` list by comparing each entry
against the browser's `URL.origin`
(`frontends/apps/checkout/src/lib/origins.ts`) — lower-cased host, IDNA-encoded
to ASCII, default port elided. An entry that differs from that is an entry the
browser never sees, and the symptom is _silence_: the list loads, the route
answers `200`, and the merchant's site simply cannot frame the page.

So the raw text must equal `parsed.origin().ascii_serialization()`, and
`ConfigError::NonCanonicalCheckoutOrigin` names **what to write instead**
rather than which rule was broken — the useful part of that message is a value,
which the `&'static str` reason on `MalformedCheckoutOrigin` cannot carry.

Refused rather than normalised on load, for the reason nothing else here
rewrites what an operator wrote: normalising would make the configuration file
and the running policy two different documents, and the next person to read the
YAML would see a spelling vpay is not using.

### `merchant_clients[].display_name`

What a payer is told they are paying, on vpay's own checkout page. Optional;
non-blank and at most 80 characters when present.

The bound is a **rendering** rule, not a storage one — the value is painted
into "Pay {merchant}" in a heading on a phone-sized page — and it is refused at
boot rather than truncated at render time because a payer's first impression of
a merchant they are about to pay is worth hearing about on the deploy that
introduced it. Characters, not bytes: a name in any script gets the same 80.

There is no character-class rule. A merchant's name is theirs, in whatever
language their payers read, and the page escapes it as text.

Absent is legal and is what most registrations carry. The browser reads then
fall back to `merchant_id`, which is a true name for who is being paid but an
internal one — see
[vpay-api.md](vpay-api/checkout-sessions.md#merchantname-and-why-there-is-a-fallback) for why the
fallback exists at all rather than the read answering without a name. A
deployment that serves hosted checkout should set this for every merchant.

There is nowhere else this could live: there is no merchants table (ADR-0003),
so a registration is the only place a human-readable name for a tenant exists.

### `merchant_clients[].invoices` — the `pay` forwarding defaults

Two optional URLs, `success_url` and `cancel_url`, that
`POST /v1/invoices/{id}/pay` falls back to when the request carries none
(issue #91, D2, 2026-09-10).

```yaml
merchant_clients:
  - client_id: acme-cameroon
    merchant_id: acme-cameroon-tenant
    invoices:
      success_url: https://shop.acme.example/invoice-paid
      cancel_url: https://shop.acme.example/invoice-cancelled
```

**Why here and not on a request.** An invoice is paid from a link in an
e-mail, days after the merchant's process ran, and a merchant's "thank you"
and "cancelled" pages are a property of the _merchant_ rather than of each
individual bill. A checkout session created by that process has the payer's
context in hand and gets no such key.

**A request that sends a URL wins.** These are defaults and never a ceiling —
a merchant may want one bill to land somewhere else, and a default that could
not be overridden would need an operator to edit this file. It is also what
makes the key safe to add to a running deployment: every request that worked
before behaves identically.

**The shape rules are `validate_invoice_urls`':** non-blank, 1–2048
characters, `http` or `https`, a host, no embedded credentials, and `https`
under `deployment.livemode`
(`ConfigError::MalformedInvoiceUrl` / `InsecureInvoiceUrl`).

A **query string and a fragment are allowed**, unlike on
`checkout.public_base_url`. That validator refuses both because vpay _appends_
`/c/{id}` to its value and there is no correct way to append a path to a URL
that already carries a `?`. Nothing is ever appended to these two: they are
final destinations a payer's browser is sent to unmodified, so
`https://shop.example/thanks?order=1234#receipt` is legitimate.

Blank is **refused**, not treated as absent. `success_url: ""` is what a YAML
quoting mistake produces, and an operator who wrote the key meant to write a
URL. (The API's own `present` helper does treat blank as absent on a
_request_, where it is a client templating an optional field — that argument
does not reach a file a human edited.)

**Validated at boot, and again at request time.** Boot refuses a malformed
value because a typo in something whose whole job is to save every request
from repeating it is a typo in every invoice that merchant ever raises — a
deployment that will not start beats a `400` blaming the merchant for the
operator's file. The route then puts whatever it resolved, configured or
passed, through `vpay_api::v1::checkout_sessions::checked_forward_url` anyway,
so exactly one rule decides where a payer may be sent. Trusting the boot check
and skipping the second is how a configured URL ends up admitted by rules a
passed one is not.

The two validators are **duplicated across the crate boundary on purpose**:
this crate depends on no other vpay crate (see the top of
`backends/crates/vpay-config/src/oauth.rs` for why it depends on neither
`vpay-api` nor `authkestra-op`), so the alternative to a duplicate rule is a
dependency edge that has deliberately never existed. What holds them together
is a test rather than a type.

### One unreachable branch, and the test that proves it is

Both validators refuse a URL that names no host. Neither branch is reachable:
`url::Url::parse` rejects `http://` and `https://` outright with `EmptyHost`,
and every other scheme is refused a line earlier. The branch is kept anyway —
a total expression rather than an assumption about a third-party parser's
exhaustiveness, the same posture `vpay_core::ids::push_base32`'s
`.unwrap_or(b'0')` takes — and
`a_hostless_http_url_never_reaches_the_host_branch` is what _proves_ it
unreachable rather than merely asserting it. It is a tripwire on a dependency:
if a future `url` release started accepting an empty host, that test says so
before the branch quietly becomes the only thing between a config file and a
payer link with no host in it.

---

## Shutdown and drain

`axum::serve(..).with_graceful_shutdown(..)` waits _indefinitely_ for in-flight
connections once its signal future resolves — there is no built-in bound on that
wait. `vpay-server` adds one by observing the shutdown signal twice through a
oneshot: axum's graceful-shutdown future uses it to start draining, and a second
consumer starts a `--shutdown-grace-seconds` clock at that same moment.
Whichever finishes first — the drain, or the clock — decides the outcome.

The signal has a third observer: the observability listener stops accepting at
the moment the drain starts. A detached task with no shutdown of its own would
keep the port open past the drain and answer `/livez` with `ok` while the
process was on its way out.

`grace_clock` is deliberately a pure function of a oneshot receiver and a
`Duration`, so the timing logic can be tested without a real HTTP server,
socket, or in-flight request. That matters here specifically because there is no
honest way to produce a genuinely slow in-flight request against the real
router: `/healthz` answers instantly, and adding a slow test-only route to
`vpay-api` would put a test double in the shipping router, which
`cargo xtask verify-no-mocks` forbids and AGENTS.md rules out outright.

### Why a timed-out drain exits non-zero

A container orchestrator (docker compose, k8s) already treats the container as
"stopped" the moment the process exits at all, whatever the code — it does not
retry or block shutdown on a non-zero exit here, so this changes nothing about
the orchestration outcome. But unlike the clean path, this exit means real
in-flight work was cut off rather than finished, which is not "successful" from
the process's own point of view. A non-zero exit lets anything that _does_ watch
the exit code — a supervisor, `docker inspect --format
'{{.State.ExitCode}}'`, a monitoring rule on container restarts — tell a forced
cutoff apart from a clean drain without parsing logs. `1` rather than a
SIGKILL-style `128+n` encoding, since nothing signalled the process; it chose to
stop waiting on its own.

The worker's version of "cut off" is materially worse than the server's, which
is why it is worth the number there too: a job aborted mid-flight has already had
its `attempts` incremented and may have called a rail. Its lease is handed back
so another worker re-runs it at once, and every handler is a compare-and-swap so
the re-run is a no-op if the first pass committed — but repeated timeouts mean
the grace period is below what a poll actually takes.

Failures of the _observability_ listener on the way out are logged and never
propagated: the observability port is not a payment path, and letting it change
the exit code would make the forced-cutoff `1` ambiguous. The timed-out path
calls `std::process::exit(1)` and takes that task with it, which is correct
there — a process that has already given up on in-flight payments should not
then wait on a metrics socket.

---

## The rustls `CryptoProvider` process default

The root `Cargo.toml` pins `reqwest` with `rustls-no-provider`: the alternative
selects `aws-lc-rs`, which `deny.toml` bans outright because two providers in
one process are exactly what makes `install_default()` panic. The cost of
picking nothing is that reqwest 0.13's `ClientBuilder::build()` calls
`CryptoProvider::get_default()` and **panics** — "No rustls crypto provider is
configured" — when there is no process default. That is a panic in a shipping
payment binary, i.e. a defect under [ADR-0007](../adr/0007-lint-policy.md), on a
path no unit test reaches. [status.md](../status.md)'s "rustls `CryptoProvider`
process default" row tracks it as a documented landmine.

The one ordering constraint is "before the first `reqwest::Client` is built", so
the install sits at the top of each binary's boot, above tracing init, where no
future edit can slip a client construction in ahead of it. It is deliberately
_not_ done in a library: installing a process-wide default from a library takes
the decision out of the application's hands (the reasoning `sdks/rust` records
for why it hands reqwest a pre-built `ClientConfig` instead).

**What it does not cover, and why it stays anyway.** No path either binary
reaches today depends on it: `vpay_provider::http` hands reqwest a finished
`rustls::ClientConfig`, which takes a branch that consults neither the process
default nor the OS trust store, and `sqlx` passes its own provider explicitly. It
stays because the hazard it guards is one `use` away, not gone:
`authkestra-engine` still writes `reqwest::Client::new()` in its captcha and
device/client-credentials flows, and tomorrow's first HTTPS-speaking rail adapter
is another candidate. Note that this call is **not** sufficient protection for
either: inside the `FROM scratch` runtime image a bare `reqwest::Client::new()`
panics on the _trust store_ ("No CA certificates were loaded from the system")
whether or not a provider is installed. `vpay_provider::http::client` is the only
client constructor that works there, and any new outbound HTTP in either binary
should use it.

`install_default()` returns `Err(Arc<CryptoProvider>)` for exactly one reason: a
default was already installed. In a binary that means some other code got there
first, which is the state the call wanted anyway — so `.ok()`. `unwrap`/`expect`
are denied here (ADR-0007) and would turn a harmless double install into a
startup crash.

---

## `vpay_build_info`'s `git_sha`, and when it is `unknown`

`vpay_core::metrics::record_build_info` stamps the gauge from
`vpay_core::metrics::git_sha`, which is `option_env!("VPAY_GIT_SHA")` resolved
when _`vpay-core`_ was compiled (that crate's `build.rs` puts the variable in
cargo's fingerprint, so changing it rebuilds rather than silently reusing the
previous label). `backends/Dockerfile` declares `ARG VPAY_GIT_SHA` and exports it
into the builder stage, and `.github/workflows/release.yml` passes
`${{ github.sha }}`.

Every build that nobody passed one to — every local `cargo build`, every
`just demo`, every `docker build` without `--build-arg` — reads `unknown`, and
that is the honest value rather than a placeholder: deriving one from
`git rev-parse` at runtime would report the sha of whatever tree the _process_ is
standing in, which for a `FROM scratch` image is nothing at all.

The recorder is installed by the application, never by a library:
`vpay_core::metrics` owns the names and nothing else, and installing a global
recorder from a library takes the decision out of the application's hands and
makes two linked libraries a startup failure. The exporter's configuration —
which quantiles, which buckets, which idle timeout — is a property of what a
process measures. The two _modes_ measure different things — only `worker`
emits the three `vpay_jobs_*` names — but they are one process with one
recorder, installed once in `install_recorder` ahead of the subcommand
dispatch. This paragraph ended "which is why neither binary shares the other's
`install_recorder`" until issue #77; there is one now, and
`worker::the_worker_serves_livez_and_metrics_on_the_observability_port` is what
proves the recorder is installed on the worker path too.

---

## Why the MCP validator fetches its JWKS over loopback

> Until VP-3 this was the `/v1` bearer validator; `/v1` is now signed per request,
> and the one validator left is the merchant MCP endpoint's (ADR-0033 D9).

The public URL is what a _merchant_ uses and what the discovery document
advertises, but a pod is not guaranteed to be able to reach its own public
hostname: split-horizon DNS may not resolve it inside the cluster, an ingress may
terminate somewhere the process cannot route back through, an egress
`NetworkPolicy` may forbid the hairpin, and a deployment behind a not-yet-warm
DNS record would fail its first validation. All of those turn "verify a token"
into a network dependency on infrastructure that exists to serve _inbound_
traffic. Loopback has none of those failure modes and reaches the same handler,
backed by the same database rows, that a merchant's fetch would.

The port comes from `TcpListener::local_addr`, not from `--bind`, because `:0` is
a real configuration. An unspecified bind address (`0.0.0.0`, `[::]`) is mapped
to the corresponding loopback address rather than used as-is: `0.0.0.0` means
"listen on every interface" and is not a _destination_ — connecting to it is
platform-dependent, and that is not something to rely on in a payment binary. The
address family is preserved, so an IPv6-only deployment dials `[::1]` and not
`127.0.0.1`. A specific bind address is used verbatim: an operator who bound one
interface on purpose gets a URL on that interface.

The whole round trip is an HTTP call to ourselves and could later be replaced by
an in-process key source, which would remove a socket from the path entirely. It
is not done because the alternative — publishing the one key _this_ process holds
— is exactly the mistake `vpay_api::op::jwks` rejects: during a rotation the JWKS
must carry every key still inside its overlap window, which is a property of the
database and not of this process's memory. An in-process source would have to read
the same rows and cache them, which is a real design with its own invalidation
question, not a simplification.

---

## `dashboard:` and `service_clients:` — the management surface (VP-6a)

```yaml
dashboard:
  merchant_id: acme-cameroon-tenant

service_clients:
  - client_id: vaam
    capabilities: [console_pairing]
    cose_keys:
      - public_key: 11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo
        label: vaam-2026-10
```

- `dashboard.merchant_id` must name a registered merchant
  (`ConfigError::DashboardUnknownMerchant`); its presence is what mounts
  `/dash/v1`, the procedure transport and `/svc/v1`. The block is optional: a
  deployment without it answers a plain `404` under all three.
- `service_clients[]` is a **separate list** from `merchant_clients[]`, read by
  the same `read_cose_keys` (Ed25519, 43 characters of unpadded base64url,
  optionally labelled). `capabilities` is a closed set — today `console_pairing` —
  and a name this binary does not know fails to parse. A service with no
  capability, no key, a `client_secret`, a `client_id` shared with a merchant or
  another service, or a public key present anywhere else (`DuplicateCoseKey`
  spans merchants and services) is a boot refusal.
- **A capability is granted here and nowhere else.** No route, database row or
  environment variable can add one.
- `staff_auth:` and `dashboard_client:` came back with VPA-3, as the two blocks
  of the `human_login` method (below, and
  [`docs/flows/dashboard-auth/human-login.md`](../flows/dashboard-auth/human-login.md)).
  They were refused at boot (`ConfigError::RetiredKey`) in the releases between
  VP-6a and VPA-3. The table, its walk and the error variant were deleted once
  nothing was left in it; the next deleted feature adds its own refusal.

---

## `auth:` — which ways of authenticating a deployment permits (ADR-0037)

```yaml
auth:
  methods: [keypair, machine_tokens, hmac_webhooks, human_login]
```

vpay serves more than one application, so the ways in are the deployment's
choice ([ADR-0037](../adr/0037-authentication-methods-are-deployment-configuration.md)).
**Absent means all four**, which is what every file written before the key
existed gets. The vaam deployment sets `[keypair]`, plus `hmac_webhooks` until
sealed webhooks (VP-8). Order is irrelevant. The code is
`backends/crates/vpay-config/src/auth.rs`; `Config::auth_methods()` is the
resolved set and `vpay_api::ResourceConfig::auth_methods()` carries it to the
router.

| Method           | Permits                                                                                                                                                                                         | Its block (refused when the method is off)                     |
| ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------- |
| `keypair`        | signed `/v1` requests, sealed answers, the console (`/dash/v1`, `/svc/v1`)                                                                                                                      | `merchant_clients[].cose_keys`, `dashboard`, `service_clients` |
| `machine_tokens` | `Authorization: Bearer` on `/v1`, `/v1/oauth/token`, the MCP endpoint                                                                                                                           | `merchant_clients[].jwks`, `grant_types`, `allowed_audiences`  |
| `hmac_webhooks`  | merchant webhooks signed with a shared secret (`Vpay-Signature`)                                                                                                                                | `merchant_clients[].webhooks`                                  |
| `human_login`    | staff password and TOTP sign-in, single sign-on through an OpenID Connect provider when `staff_auth.sso` is written, the authorization code, a session token on `/dash/v1` beside a console key | `staff_auth`, `dashboard_client` (**both or neither**)         |

### The rules

Each is a boot refusal with its own `ConfigError` variant and a fixture
(`tests/fixtures/auth-methods-*.yml`), and each exits `78`.

| Rule                                                                                                                                                                    | Variant                     |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- |
| `methods: []`, or `methods:` with every item commented out (a null, **not** the absent key)                                                                             | `NoAuthMethods`             |
| a name that is not a method                                                                                                                                             | `UnknownAuthMethod`         |
| a method listed twice                                                                                                                                                   | `DuplicateAuthMethod`       |
| neither `keypair` nor `machine_tokens`: nothing could authenticate `/v1`                                                                                                | `NoWayIn`                   |
| `deployment.surfaces` names `mcp` and `machine_tokens` is off                                                                                                           | `McpNeedsMachineTokens`     |
| `machine_tokens` named explicitly and no merchant has a `jwks`; `human_login` named explicitly without its blocks, or permitted by the default with only one of the two | `AuthMethodNotConfigured`   |
| `dashboard.merchant_id` and `dashboard_client.merchant_id` both written and different                                                                                   | `DashboardTenantMismatch`   |
| `staff_auth` written without its `password_pepper` or `totp_encryption_key` (a sandbox too: the block is the switch)                                                    | `StaffAuthSecretMissing`    |
| a block from the table above, present while its method is off                                                                                                           | `AuthMethodDisabled`        |
| `machine_tokens` permitted and a registration **with a `jwks`** but no `grant_types`                                                                                    | `MerchantGrantTypesMissing` |
| `machine_tokens` permitted and a registration with `grant_types` or `allowed_audiences` but **no `jwks`** (a dormant OAuth half)                                        | `MerchantOauthWithoutJwks`  |
| a registration with neither `cose_keys` nor `jwks`: no way to authenticate as it                                                                                        | `MerchantNoCredential`      |
| a top-level `auth_methods:`, `auth-methods:`, `authmethods:`, `authentication:`, `methods:` or any case variant of those or of `auth` (`Auth:`)                         | `NearMissKey`               |
| an `auth` key, in any case, below the top level: `checkout.auth`, `merchant_clients[0].auth`, `deployment.auth`                                                         | `MisplacedAuthKey`          |

- **Permitted is not served.** A method with a block runs where the block is. An
  absent `auth.methods` permits `machine_tokens` and still boots a file whose
  merchants hold no `jwks`; only naming it explicitly demands one merchant that
  does. `human_login` is the same shape: the default permits it and serves it
  only where **both** `staff_auth` and `dashboard_client` are written
  (`AuthMethods::human_login_served`). Naming it, or writing one block, without
  the other is `AuthMethodNotConfigured`; either block with the method left out of
  an explicit list is `AuthMethodDisabled`. `served()` is **permitted, with
  `human_login` also needing its blocks** and nothing else: it is what the
  deployment offers (the discovery document's list), not a promise about any
  one merchant, who may hold no `jwks` and so cannot use a token.
- **A registration is a credential, and the OAuth half is its own.** Every
  merchant needs `cose_keys` or `jwks` (`MerchantNoCredential`). The three of
  `jwks`, `grant_types` and `allowed_audiences` are required together, and only
  for a merchant that **has a `jwks`** while `machine_tokens` is permitted; a
  merchant with `cose_keys` alone may omit all three, boots under the default,
  and simply cannot mint or present a token. With `machine_tokens` off the three
  are refused outright (`AuthMethodDisabled`), and `grant_types` defaults to empty
  for that reason. Whatever `grant_types` a registration does write is
  `[client_credentials]` and nothing else. `grant_types` or `allowed_audiences`
  **without a `jwks`** is refused too (`MerchantOauthWithoutJwks`): half an OAuth
  client mints nothing and reads as a configured door, the dormant configuration
  ADR-0037 decision 4 rules out.
- **A top-level key near `auth` is refused, not ignored.** `Config` ignores
  unknown top-level keys, which for this one is a fail-open: `auth_methods:
[keypair]` would be dropped and the deployment would permit all four. The match
  is case-insensitive, so `Auth:` and `AUTH:` are refused as well (only the exact
  lowercase `auth` is the key). `NearMissKey` names the spelling and the real key.
  A bare `methods:` is on the list too: it is `auth:`'s own child with the parent
  forgotten.
- **An `auth` key below the top level is refused, at any depth.** `auth:` is read
  only at the top of the document, and only `deployment` denies unknown fields, so
  one mis-indented under `checkout`, `webhooks[]`, `dashboard`, `providers[]` or
  `merchant_clients[]` would be dropped with the same fail-open (the boot line would
  read `explicit=false`, which nothing refuses). `reject_near_misses` walks the
  merged document before any placeholder is resolved; arrays count as a level, the
  match is case-insensitive, and `MisplacedAuthKey` names the path as written
  (`checkout.auth`, `merchant_clients[0].auth`). The exact top-level `auth` is the
  one place the key is read, and a value or a longer word (`authorization`) is not
  a key named `auth`. The one place the walk does not look is inside
  `providers[*].settings` and `providers[*].credentials`: they are free-form maps
  whose keys each adapter defines, so a rail may need a credential named `auth`.
  The map's entries are skipped, nothing beside them is (`providers[0].auth` is
  still refused), and the skip covers a `providers` item only.
- **Boot says what it resolved.** Every `vpay-server` mode logs one `info` line,
  `authentication methods`, with `permitted`, `served` and `explicit` (names only,
  never a key or a secret), so an operator sees an absent key permitting all four.
- **`hmac_webhooks` off means no merchant webhooks** until VP-8 adds sealed
  delivery: any `webhooks[]` entry is refused, not only one with `secrets`,
  since an endpoint without a secret was already `WebhookSecretCount`.
- **`keypair` may be off.** A legacy-only deployment is supported: `/v1` runs
  with the envelope `Off`, and no console exists (`dashboard` and
  `service_clients` are refused), so pairing is unavailable. The response keys
  are still required at boot on a process that mounts `/v1`.

### What each mode does on `/v1`

| `keypair` | `machine_tokens` | `/v1` envelope | `/v1/oauth/token` | An unsigned `/v1` request   |
| --------- | ---------------- | -------------- | ----------------- | --------------------------- |
| yes       | no               | `Required`     | `404`             | the layer's coarse `401`    |
| yes       | yes              | `Optional`     | mounted           | validated as a bearer token |
| no        | yes              | `Off`          | mounted           | validated as a bearer token |

`/v1/oauth/token` is mounted iff `machine_tokens` is permitted on a process that
mounts the business surface; the JWKS and discovery documents are mounted there
and on an `mcp` process. `GET /.well-known/vpay-auth` answers
`{"methods": ["keypair", ...]}` on every process, unauthenticated: the methods
permitted **and served**. See [signed-transport.md](../flows/signed-transport.md)
for the request side.

### Upgrading: a signed request that carries `Authorization` is now a `400`

Before ADR-0037 `/v1` ignored an `Authorization` header on a signed request: the
layer that opens the request sits in front of everything that could read one.
A request that proves a key **and** presents a bearer token is now refused
`400` (`param: authorization`) on every deployment, `[keypair]` included, because
one caller presents one credential and the answer to ambiguity is to refuse. An
SDK or a proxy that adds a bearer header to a signed request must stop doing so
before the upgrade. The vpay SDKs never set one (their sources name no
`Authorization` header); a gateway or proxy in front of vpay is the operator's to
check.

---

## `staff_auth:` and `dashboard_client:` — the `human_login` method (VPA-3)

```yaml
dashboard_client:
  client_id: vpay-dashboard
  merchant_id: acme-cameroon-tenant      # the one tenant /dash/v1 reads
  redirect_uris:
    - https://dash.example/api/auth/callback   # exact match, no wildcard
  scope: dashboard:read

staff_auth:
  password_pepper: ${VPAY_STAFF_PEPPER}          # argon2id's secret input
  totp_encryption_key: ${VPAY_STAFF_TOTP_KEY}    # 32 bytes, unpadded base64url
  trusted_proxies: []                            # whose X-Forwarded-For is believed
  access_token_ttl_seconds: 900                  # 10..=3600
  rate_limits:
    sign_in: {attempts: 10, window_seconds: 300}
    change_password: {attempts: 5, window_seconds: 300}
```

- **Both blocks, or neither** (see `auth:` above). Written, with the method
  permitted, they serve the sign-in; the code is
  `backends/crates/vpay-config/src/{oauth,config}.rs` and `vpay-api`'s `staff`,
  `staff_auth` and `op::dashboard` modules.
- `dashboard_client` is a **public** client: a `client_secret` is refused
  (`ClientSecretPresent`), `redirect_uris` must be non-empty
  (`DashboardMissingRedirectUri`) and, under `livemode`, `https` and not
  stub-labelled; `merchant_id` must be a registered merchant
  (`DashboardUnknownMerchant`); no merchant may list its `client_id` in
  `allowed_audiences` (`MerchantClaimsDashboardAudience`); and `client_id` shares
  the namespace of every merchant and service (`DuplicateClientId`).
- `staff_auth` needs **both** secrets whenever the block is written, in every
  deployment (`StaffAuthSecretMissing`; before VPA-3 this was livemode-only,
  because the block always existed and defaulted). In livemode both must be
  `${VAR}` references (`LiteralSecret`). A key that is not 32 bytes, or a
  `trusted_proxies` entry that does not parse, is `78` at boot
  (`vpay_api::staff::StaffLoginError`, built by the one constructor
  `StaffLogin::from_config` that `serve` and the integration harnesses both call;
  the `/dash/v1` session validator likewise comes from the one
  `ManagementEnvelope::with_staff_sessions`),
  where it once logged and mounted the read
  surface with no way in. `staff_auth.sso` is `staff_auth`'s one optional
  sub-block (VPA-4): it is served exactly when `human_login` is, so with the
  method not permitted it is refused with the rest of `staff_auth`
  (`AuthMethodDisabled`). Its own rules: `StaffSsoMalformed` (a field and the rule
  it broke, never the value), `StaffSsoNoSecondFactorRule` (neither `accepted_acr`
  nor `accepted_amr`), `LiteralSecret` for `client_secret` in livemode, and the
  livemode https and stub-host rules for `issuer` and `redirect_uri`; a provider
  that cannot be built is `StaffLoginError::Unusable`, exit `78`.
- `dashboard.merchant_id` and `dashboard_client.merchant_id`, when both are
  written, must agree (`DashboardTenantMismatch`). A deployment that writes only
  `dashboard_client` mounts `/dash/v1` and no `/svc/v1`: pairing needs `dashboard:`.
- `vpay-server staff add` mints a one-time password only where the method is
  served; it never prints a password on a deployment that does not serve one.

---

## `deployment.legal_entity` and `merchant_clients[].legal_entity` (RFC-0009 Phase A)

Until Phase B introduces per-account rail credentials, all `merchant_clients` on a
single deployment share the deployment's rail-level accounts. To prevent accidental
aggregation across separate companies ([RFC-0009 § 6](../rfc/0009-provider-accounts-per-merchant.md#6-one-company-many-projects)):

```yaml
deployment:
  name: vpay
  livemode: false
  public_base_url: http://localhost:8080
  legal_entity:
    id: acme-sarl
    name: ACME SARL # optional display label

merchant_clients:
  - client_id: shop-web
    merchant_id: shop
    legal_entity: acme-sarl
  - client_id: events-web
    merchant_id: events
    legal_entity: acme-sarl
```

- **Two or more distinct `merchant_id`s without `deployment.legal_entity`**: refused at
  boot (`ConfigError::MerchantsWithoutLegalEntity`), naming the merchants.
- **Any merchant whose `legal_entity` is missing (when >=2 merchants) or differs from
  `deployment.legal_entity.id`**: refused at boot
  (`ConfigError::MerchantOfAnotherLegalEntity`), naming the merchant and both values.
- **One `merchant_id`**: both `legal_entity` fields are optional, so an
  existing single-merchant deployment boots unchanged. A merchant that
  **sets** `legal_entity` while `deployment` declares none is refused
  (`ConfigError::MerchantOfAnotherLegalEntity`, expected value `<none>`), as
  is an explicit mismatch.

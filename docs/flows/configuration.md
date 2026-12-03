# Configuration

Administration is YAML in git (ADR-0003). The dashboard cannot change any of it.

## What exists today: the CLI / env layer

Before any of the YAML system below is real, both binaries already parse a
CLI (`vpay-config::cli`, `clap`) where every option auto-resolves from an
environment variable, with an explicit flag beating its env var. The two
binaries share one `CommonArgs` (`#[command(flatten)]`), so they cannot drift
on a flag's name, env var, or default.

| Flag                                                    | Env var                               | Default        |
| ------------------------------------------------------- | ------------------------------------- | -------------- |
| `--bind` (`vpay-server` only)                           | `VPAY_BIND`                           | `0.0.0.0:8080` |
| `--database-url`                                        | `DATABASE_URL`                        | none           |
| `--profile`                                             | `VPAY_PROFILE`                        | `sandbox`      |
| `--config`                                              | `VPAY_CONFIG`                         | none           |
| `--observability-bind`                                  | `VPAY_OBSERVABILITY_BIND`             | `0.0.0.0:9090` |
| `--oauth-signing-key-file` (`vpay-server` only)         | `VPAY_OAUTH_SIGNING_KEY_FILE`         | none           |
| `--envelope-signing-key-file` (`vpay-server` only)      | `VPAY_ENVELOPE_SIGNING_KEY_FILE`      | none           |
| `--envelope-signing-key-next-file` (`vpay-server` only) | `VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE` | none           |
| `--log-filter`                                          | `RUST_LOG`                            | `info`         |
| `--log-format` (`json`\|`text`)                         | `VPAY_LOG_FORMAT`                     | `json`         |
| `--shutdown-grace-seconds`                              | `VPAY_SHUTDOWN_GRACE_SECONDS`         | `25`           |
| `--worker-concurrency` (`worker` mode only)             | `VPAY_WORKER_CONCURRENCY`             | `4`            |

`--observability-bind` is on **both** binaries — the worker had no HTTP
listener at all before it — and serves exactly two paths, `GET /livez` and
`GET /metrics`, from a second socket. It is never the `--bind` port: that one
is fronted by an Ingress, and `/metrics` names every rail this deployment
talks to, every route pattern it serves and every error code it has produced.
The chart's NetworkPolicy admits 9090 from the monitoring namespace only, and
it can express that _because_ the two are different ports.

`--version` reports the workspace version (`0.1.0`). Run
`cargo run -p vpay-server -- --help` to see the live flag set — that is more
trustworthy than this table if the two ever disagree.

`--oauth-signing-key-file` names the RS256 private key (PKCS#8 PEM) the
merchant OP signs `/v1` access tokens with. It is `vpay-server` only — the
worker issues no tokens, so mounting the Secret into it would widen its
blast radius for no capability, and `the_worker_is_not_handed_the_signing_key`
pins that. It is a **file**, never an env value, because that is how a
Kubernetes Secret reaches a pod; `cargo xtask gen-signing-key --out <dir>`
generates one, and `just gen-e2e-signing-key` does the openssl equivalent
for the compose stack. The _path_ is deliberately visible in `Debug` output
(`the_signing_key_path_stays_visible_in_debug_output`) — a path is not a
secret, and "which file did it try" is the first thing an operator needs —
while the file's contents never enter the CLI types at all.

`--envelope-signing-key-file` and `--envelope-signing-key-next-file` name the two
Ed25519 seeds (32 random bytes, unpadded base64url, one line) the signed `/v1`
seals its answers with (VP-3, [signed-transport.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/signed-transport.md)). Every
merchant pins both public halves, so a rotation is a pair swap and not a flag
day: promote `next` to `current`, mint a new `next`, and nobody's pinned set
stops verifying. They are `vpay-server` only, **files** for the Secret-mount
reason above, and required only when `deployment.surfaces` includes `business`
(the surface that mounts `/v1`; a management-only pod seals nothing and the
chart does not mount them there). `cargo xtask gen-envelope-key --out <dir>
--name <stem>` writes `<stem>.seed` and `<stem>.pub`; `just gen-envelope-keys`
does it for the compose stack. A merchant's own signing key is a different
pair, registered in the YAML as `merchant_clients[].cose_keys`.

**This is CLI/env plumbing, not the boot sequence below.** Every flag in the
table is now consumed by something; the one that was not — `--public-base-url`
— was **removed on 2026-09-03** (step-6 decision (7)) rather than wired.
It had been accepted and parsed and read by nothing since it was added, which
is easy to get wrong now that `/v1/oauth` publishes an issuer: the issuer is
`vpay_api::op::issuer_for(&config)`, which reads
**`deployment.public_base_url` from the YAML config file**, and that is
unchanged. What went away is the _flag_ and its `VPAY_PUBLIC_BASE_URL`
variable — the second, inert spelling of one idea.

The two halves of that removal behave differently, and the difference matters
to whoever upgrades (`backends/crates/vpay-config/src/cli.rs`, the
`--public-base-url` is gone section):

- Passing **`--public-base-url`** now fails at parse time, loudly, on an
  unknown argument. A chart or compose file that still sets the flag breaks on
  upgrade — the honest cost of removing an interface.
- Setting **`VPAY_PUBLIC_BASE_URL`** does **not** fail. clap reads an
  environment variable only for a flag it declares, so a stale variable in a
  Secret or a compose file is silently ignored: no error, no effect. That is
  the same thing it did before the removal (it was inert then too), so nothing
  breaks — but nothing tells anyone either. Nothing in this repository sets it
  (`.env.example` dropped its row in the same change).
  `--profile` only ever selects a config _file name_, per the "no environment
  branching" rule; it is never matched on to change behaviour.

`--shutdown-grace-seconds` is a partial exception: `vpay-server` actually uses
it to bound how long it waits for in-flight requests to drain after a
shutdown signal, via `serve_with_bounded_drain` in
`backends/apps/vpay-server/src/main.rs` — it races the drain against a clock
of that length and exits non-zero if the clock wins. `vpay-worker-bin` accepts
and logs the same flag but does nothing with it; there is no drain to bound
because there is no job loop yet. Neither binary's handling of the _timeout_
case is covered by a test today — see [../status.md](../status.md).

## There is no sandbox mode

Two statements that look contradictory and are not:

- **A sandbox _environment_ — yes.** Two deployments: one talking to rail
  sandboxes and WireMock, one talking to real rails. Each has its own config
  file and its own database.
- **A sandbox _mode_ — no.** No `if (sandbox)`, no code path that exists only
  outside production, no bean wired differently.

A profile selects a **configuration file**. It must never select a **code path**.
Same binary, same image digest, different YAML and different database.

Because Spring Boot is the idiom being borrowed, the trap it makes easy is worth
naming: `@Profile("!prod")`, `@ConditionalOnProperty` on business logic and
profile-specific bean overrides are all `if (sandbox)` wearing a
dependency-injection costume. Profiles may select _values_; never _beans that
behave differently_.

## Boot sequence

**Steps 1–4 are implemented and wired into both binaries; the config hash
half of step 4 is not.** _Updated 2026-09-03 (Step 2); this paragraph said
"step 4 is not" until then._
`vpay_config::Config::load` implements the YAML layering, the `${}`
resolution and the validation rules below, and both `vpay-server` and
`vpay-worker-bin` call it before opening a database connection — a missing
or invalid `--config` / `VPAY_CONFIG` is exit 78 (proven by subprocess tests
in each binary's `tests/cli.rs`; see `docs/status.md`, "YAML config
loading"). _This paragraph said "neither binary calls it" until 2026-09-02;
that had been false since 2026-08-11._ The deployment consequence is real:
`backends/Dockerfile` bakes `config/` into the image and sets `VPAY_CONFIG`,
and `compose.e2e.yml` supplies every `${VAR}` the file names, because a
process without them does not start.
**Step 4 now exists** (`vpay_db::ConfigReconcile::reconcile`, 2026-09-03):
both binaries make `currencies` and `providers` match the deployment's own
configuration in **one transaction**, opened by taking the
`pg_advisory_xact_lock` `lock_keys::CONFIG_RECONCILE` so that N replicas and
both binaries booting at once cannot interleave. Configuration is the
authority and the tables are the mirror: a rail present in the seed is
upserted, and a rail **absent** from it is set `enabled = false` rather than
deleted, because a rail that has ever taken money must stay nameable
forever. **The config hash half of step 4 is still not implemented** —
nothing records or compares one. See `docs/status.md` for the authoritative
state.

**What the seeds are joined against.** `vpay_api::v1::boot::boot_seeds` is
the single derivation both binaries call: it walks the YAML's `providers`
and, for each, looks up a _linked adapter_ to take `flow`,
`supports_refunds`, `supports_partial_refunds`, `delivers_callbacks` and
`requires_ip_allowlist` from — capabilities come from the adapter, the
`enabled` flag from the YAML
(`boot_seeds_joins_the_yaml_against_the_linked_adapters`,
`a_disabled_rail_is_seeded_disabled_rather_than_omitted`). **A YAML provider
code with no linked adapter is `ConfigError::ProviderWithoutAdapter` and
exit `78`**, before the port is bound
(`a_configured_rail_with_no_linked_adapter_is_a_named_config_error` as a unit
test, and `a_provider_code_with_no_linked_adapter_is_exit_78` in
`backends/apps/vpay-server/tests/cli.rs` as a subprocess test against a
fixture config; `the_repositorys_own_configuration_passes_the_adapter_join`
asserts the real `config/application.yml` satisfies it).

`providers.display_name` is **derived from the code**
(`display_name_for`: `mtn_momo` → `Mtn Momo`) rather than configured. The
provider port has no `display_name()`, so this is a placeholder that is
honest about being one — `a_display_name_is_derived_from_the_code_without_panicking`
pins it, empty string included.

**`vpay-server`'s actual startup order, as of 2026-09-03**, which is the
"cheapest hard failure first" ordering this document's own steps imply:

1. Install the SIGINT/SIGTERM handlers and the rustls crypto provider.
2. Load and validate the YAML config (steps 1–3 above). Missing or invalid
   → exit `78`, before any network round trip.
   2b. Link the adapters this binary was built with and **join the YAML's rails
   against them** (`adapters_by_code` + `boot_seeds`). A configured rail with
   no adapter → exit `78`, still before any network round trip.
3. **Load the RS256 signing key** from `--oauth-signing-key-file` /
   `VPAY_OAUTH_SIGNING_KEY_FILE`, and derive the issuer from
   `deployment.public_base_url` so the key stamps the same `iss` the OP
   advertises. A missing flag, a missing file, a file that is not an RSA
   private key, or a key under 2048 bits each exit `78` — **before the
   database connection**, which is why all three cases are covered by
   subprocess tests that need no Docker
   (`a_missing_signing_key_flag_is_exit_78_naming_the_problem`,
   `a_signing_key_file_that_does_not_exist_is_exit_78_naming_the_path`,
   `a_signing_key_file_that_is_not_a_key_is_exit_78_without_echoing_its_contents`).
   A server that cannot sign can mint no merchant token; it would bind a
   port, answer `/healthz` with a cheerful 200, and refuse every real
   request.
   3b. **Load the two Ed25519 envelope keys** from `--envelope-signing-key-file` and
   `--envelope-signing-key-next-file` (when this process mounts `/v1`). A missing
   flag, a missing file, a file that is not a seed, or the same seed in both exit
   `78`, again before the database and without echoing a byte of the file
   (`a_missing_envelope_key_flag_is_exit_78_naming_the_flag`,
   `identical_or_malformed_envelope_keys_are_exit_78_without_echoing_them`). Both
   public keys are logged at `info`; they are what an operator hands a merchant to
   pin. The layer itself is assembled after the database (its replay cache is a
   table), still before the listener binds.
4. Connect to Postgres and run migrations. Unreachable → exit `69`.
5. **Reconcile `currencies` and `providers` from configuration**
   (`vpay_db::ConfigReconcile::reconcile`, one transaction, advisory-locked
   — step 4 above). Fatal on failure. The seeds were derived back at step 2b
   (`boot_seeds`, which is why a rail with no adapter exits `78` before
   Postgres is even contacted). `vpay-worker-bin` does the same thing, from
   the same function, at the same point in its own boot.
6. Announce the key as active in `oauth_signing_keys`
   (`ensure_active_signing_key`, advisory-locked). Fatal on failure: a
   process whose key is not published mints tokens nothing can verify.
7. Sweep expired client-assertion `jti`s **and expired `idempotency_keys`**
   once — boot-time stopgaps, both non-fatal, because there is no worker job
   loop to schedule either properly. `vpay-worker-bin` sweeps nothing.
8. Bind the listener, **then** build the token validator, because it needs
   the port actually bound (`--bind 127.0.0.1:0` is a real configuration)
   and validates over loopback against this process's own
   `/v1/oauth/jwks.json`.
9. Serve.

~~**A pre-existing gap this ordering does not fix:** a missing
`--database-url` still exits `1`, not `78`, because `main` produces a bare
`anyhow` error there with nothing for the exit-code classifier to read. The
`StartupError` added for the signing key covers only the signing key.~~
**Closed 2026-09-10 (issue #87).** `StartupError::MissingDatabaseUrl` is
raised at step 4's own call site in both modes, so the exit-code classifier
finds a typed leaf and the answer is `78` — the same number the two steps
either side of it give, which is what makes "`78` means fix the deploy,
`69` means wait for Postgres" a rule an operator can hold. `a_missing_database_url_is_exit_78_naming_the_problem` and its `worker::` twin in `backends/apps/vpay-server/tests/cli.rs` are the two cases, and each one fails if _its_ mode's site reverts.

1. Load `application.yml`, overlay `application-{profile}.yml`.
2. Resolve `${}` placeholders. **An unresolved placeholder is fatal**, never an
   empty string — an empty subscription key otherwise fails much later and much
   more confusingly.
3. Validate (below).
4. Reconcile into the database in **one transaction**; record the config hash.
5. Only then bind the port.

**A validation failure exits non-zero without serving traffic.** A payment
gateway that boots half-configured is worse than one that does not boot.

## Rules that refuse to boot

| Rule                                                                                                                                                                     | Why                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Every merchant's rail host appears in that rail's allowlist                                                                                                              | The host allowlist, checked before the FK                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Every referenced provider exists and is enabled                                                                                                                          | A typo fails at boot, not at first payment                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Every merchant registration carries a unique `merchant_id`                                                                                                               | The `/v1` tenancy boundary has no foreign key behind it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Currency exponent matches the canonical table                                                                                                                            | A 100× amount bug is otherwise silent                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `livemode` ⇒ every host is `https://`                                                                                                                                    |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `livemode` ⇒ no host labelled `wiremock`/`stub`/`mock`/`localhost`                                                                                                       | **The most valuable rule here.** It is what makes "the code cannot tell a stub from a real rail" safe to live with                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `livemode` ⇒ secrets come from `${}`, not literals                                                                                                                       | Stops a real key reaching git                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `partial-refunds` ⇒ `refunds`                                                                                                                                            | **Not a rule about the YAML** — boot step 4 refuses a _linked adapter_ whose capability set is incoherent, exit `78` naming the rail and the rule; the database CHECK is the last line — see below                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `callback_url_mode: Registered` ⇒ `delivers_callbacks`                                                                                                                   | **Not a rule about the YAML either**, on the row above's terms: boot step 4 refuses a linked adapter that registers a callback URL with the account and never calls back (`ConfigError::IncoherentCallbackMode`, exit `78`). No CHECK mirrors it, because `callback_url_mode` is not persisted (RFC-0013, 2026-10-22)                                                                                                                                                                                                                                                                                                                        |
| No `providers[].callbacks` block on a rail told its callback URL per request                                                                                             | `mtn_momo` and `orange_money` carry the URL on every submit, so the registration pass never asks them anything and the block would do nothing: `ConfigError::CallbacksOnPerRequestRail`, exit `78`, whatever `register` says. A setting that does nothing is one somebody believes in (RFC-0013 § 2, 2026-10-22)                                                                                                                                                                                                                                                                                                                             |
| `callback_check` ⇒ `delivers_callbacks`                                                                                                                                  | **Not a rule about the YAML**: an adapter declaring a callback check on a rail that never calls back would make the next rule ask for a secret nothing reads. `ConfigError::IncoherentCallbackCheck`, exit `78`, at boot step 4 (RFC-0014 § 2, 2026-10-23)                                                                                                                                                                                                                                                                                                                                                                                   |
| `livemode` and a rail whose adapter checks signatures ⇒ `credentials.callback_signing_secret`, or `callbacks: { verify: off }`                                           | Otherwise every callback on a rail that signs them would be accepted unchecked, in production. `ConfigError::CallbackSigningSecretMissing`, exit `78`, at boot step 4, naming the rail and the setting and never a value; outside livemode `vpay-server serve` warns instead, and with `verify: off` it warns at every boot in either mode (RFC-0014 § 6, 2026-10-23). A blank secret is no secret                                                                                                                                                                                                                                           |
| No signing setting on a rail whose adapter checks no signature, and never `verify: off` beside a secret                                                                  | A setting that does nothing is one somebody believes in: `credentials.callback_signing_secret` (or `_previous`) or `callbacks.verify: off` on `mtn_momo` or `orange_money` is `ConfigError::CallbackSigningSettingUnread`; `off` beside a configured secret, which is checked whatever `verify` says, is `ConfigError::CallbackVerifyOffWithSecret`. Both exit `78`, in either mode (RFC-0014 § 6, 2026-10-23)                                                                                                                                                                                                                               |
| A rail that checks signatures: no signing secret with surrounding whitespace, and no `callback_signing_secret_previous` without a current one                            | A trailing newline (a Secret created from a file written by `echo`) would become part of the HMAC key and every genuine callback would be refused, with nothing louder than a counter to say so: `ConfigError::CallbackSigningSecretWhitespace`, naming the setting and never the value. A previous secret alone is a rotation whose new key is missing, and would keep a key being retired working: `ConfigError::CallbackSigningPreviousWithoutCurrent`. Both exit `78`, in either mode; a blank value is still no secret. While a previous secret is set, `vpay-server serve` warns at every boot. (RFC-0014 security review, 2026-10-23) |
| `checkout.public_base_url` is a well-formed origin, `https://` under `livemode`                                                                                          | Every payer link vpay mints is built on it; a malformed one is a `url` that resolves to nothing, with no log naming a port                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Every `checkout_origins` entry is an `https://` origin (`http://` only when `livemode: false`), with no path, no duplicate across merchants, and spelled **canonically** | It becomes `Content-Security-Policy: frame-ancestors`; anything a browser spells differently is dropped silently and the merchant cannot embed with nothing to read                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `checkout_origins` without a `checkout.public_base_url`                                                                                                                  | There is no page for those origins to frame                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `merchant_clients[].display_name` is non-blank and at most 80 characters                                                                                                 | It is painted into a heading on a phone-sized page; refused at boot rather than truncated at render time                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `--worker-concurrency` ≤ `vpay_db::MAX_CONNECTIONS / 2` (5), `worker` mode only                                                                                          | **The one row here that is not a YAML rule** — it joins a flag to a constant compiled into the image, so it is raised by `vpay-server`'s own `StartupError`, not by `vpay-config`. A webhook fan-out re-run holds two pooled connections, and a pool with nothing left makes crash recovery wait out the acquire timeout rather than fail fast (issue #63, [crash-safety.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md#worker-concurrency-and-the-pool))                                                                                                                    |

The three `livemode` rules — `https`-only, no stub-labelled host, and
`${}`-only secrets — are implemented and tested in `vpay-config`
(`validate_host`, `validate_secret`).

**The `merchant_id` row is new on 2026-09-03 and is fully enforced.**
`MerchantClient::merchant_id` is required (no default to `client_id`: a
config that forgot it would otherwise boot and silently invent a tenancy
boundary) and unique across `merchant_clients`
(`ConfigError::DuplicateMerchantId`). Proven by
`a_merchant_client_without_a_merchant_id_does_not_load` and
`two_merchant_clients_sharing_a_merchant_id_are_rejected` in `vpay-config`,
with `oauth-duplicate-merchant-id.yml` as the fixture. It is separate from
`client_id` deliberately — a credential may be rotated, a tenant may not —
and it is what every `/v1` query filters by, because there is no `merchants`
table and therefore no foreign key to catch a query that forgot.

**The `checkout:` block and `checkout_origins` are new on 2026-09-04 (Step
9).** `checkout.public_base_url` is the origin — optionally with a path prefix
— that every payer link vpay mints is built on, and **absent is a complete
answer**: a deployment that omits it serves no checkout page, and
`POST /v1/checkout/sessions` answers `checkout_not_configured` rather than
minting a `url` that resolves to nothing. `merchant_clients[].checkout_origins`
is the per-merchant list `frame-ancestors` is derived from; an empty list is the
default and means no site may embed that merchant's page — fail-closed, and the
only shape that is safe to default to. Six named `ConfigError` variants with one
fixture each, plus a seventh, `NonCanonicalCheckoutOrigin`: an entry must be the
canonical spelling a browser compares against (lower-cased host, IDNA to ASCII,
default port elided), because `https://Shop.example` and
`https://shop.example:443` pass every other rule and are then dropped **silently**
by the page's own filter. It is refused rather than normalised, so the file and
the running policy stay the same document, and the message names what to write
instead. `merchant_clients[].display_name` is what a payer is told they are
paying — optional, and when it is absent the page paints a neutral heading
rather than a tenant id. See [hosted-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md).

**`ProviderHost.enabled` is also new**: absent means enabled
(`a_provider_with_no_enabled_line_is_enabled`), and `enabled: false` keeps
the rail configured while `reconcile` writes `enabled = false` into
`providers` (`an_explicitly_disabled_provider_stays_disabled`). A disabled
rail cannot be named on a new intent or on a confirm
(`a_disabled_rail_is_configured_but_not_offered`,
`a_disabled_rail_cannot_be_named_on_a_new_intent`).

**The "every referenced provider exists and is enabled" row, exactly.** Half
of it is now a boot rule and half of it is not, and conflating the two would
overstate what boots safely. What _is_ enforced at boot is the join above: a
rail named in the YAML with no linked adapter exits `78`. What is **not** a
boot rule is the original intent of this row — a _merchant_'s reference to a
rail — because there is still no merchant→rail routing concept in this
config shape; an OAuth `MerchantClient` names no rails. A payment intent's
rails are instead checked per request, against the deployment's enabled set,
and answered as a `400` naming `payment_method_types`.

**The `partial-refunds ⇒ refunds` row refuses a boot since 2026-09-10
(issue #61), but not for anything in the YAML.** It read "not a
`vpay-config` boot guard at all, despite living in this table" until then,
and was true of every layer the rule had; what changed is where the rule is
asked, not what a deployment can do to break it. See the correction below.

**Correction of the correction:** an earlier pass through this doc said the
rule "mirrors the DB CHECK" was false, because at the time there was no
database schema in this repo and `schemas/vpay.cstack`'s CrateStack grammar
has no way to express a cross-column constraint (`@db_enforce` only promotes
a single-field `@range`/`@length`/`@iso4217` validator to a column-level
CHECK; there is no `@@check(expr)`; see the `GAP` comment on `Provider` in
`schemas/vpay.cstack`). That was true of the `.cstack` grammar specifically,
but the database schema has since been implemented in raw SQL, which has no
such limitation. `backends/migrations/0002_create-providers.sql:37-38` now
declares `CONSTRAINT partial_refunds_imply_refunds CHECK (NOT
supports_partial_refunds OR supports_refunds)` on the `providers` table,
proven to fire by
`partial_refunds_without_refunds_is_rejected_by_the_database` in
`backends/tests/integration/tests/postgres_smoke.rs` (against a real
Postgres 16 via testcontainers). So the original "mirrors the DB CHECK"
framing was right after all — it just could not have been built through
`schemas/vpay.cstack`.

**Boot refuses it now** (2026-09-10, issue #61), and the thing that changed
is an _exit code_. Boot step 4's join — `vpay_api::boot::boot_seeds`, which
`vpay-server` runs in both `serve` and `worker` mode, before it opens a pool —
asks every configured rail's adapter for its `Capabilities` and refuses a set
that is not `is_coherent` with `ConfigError::IncoherentCapabilities`:
`Category::Configuration`, exit **78**, naming the rail and
`partial_refunds_imply_refunds`. The same deployment used to reach the CHECK
and exit **1**, "page someone", about a database that was working perfectly.

**What it is not: a rule about a deployment's YAML.** A capability set is a
property of an adapter's _code_ (ADR-0002). Nothing in `application.yml`
makes a coherent rail incoherent, `Config::validate_all` does not run this
check, and no configuration a merchant or an operator can write reaches it —
what it catches is a **linking** mistake, a binary that shipped with an
adapter whose own capability table contradicts itself. The error type lives
in `vpay-config` for the exit code, not because the file is the subject.

Three things now have an opinion on the rule, and they are not three of a
kind:

- **At boot**, in step 4 — the only one of the three that is a _runtime_
  guard on a deployment. `a_provider_with_incoherent_capabilities_is_a_config_error`
  (`backends/crates/vpay-api/src/v1/boot.rs`) asserts the refusal and the
  message for both values of `enabled`;
  `boot_refuses_an_incoherent_rail_as_78_before_the_check_can_answer_it_as_1`
  (`backends/tests/integration/tests/boot_coherence.rs`) measures, against a
  real Postgres and in `main`'s order, that it answers `78` before anything
  is written and that the CHECK would have answered `1`.
- **In the test suite**, over every adapter in the workspace: the conformance
  suite's `every_adapter_declares_coherent_capabilities` and `vpay-server`'s
  `no_adapter_advertises_partial_without_full_refunds` are what make the boot
  guard unreachable in a shipped binary. They are tests, not a guard — they
  fail a build, never a boot.
- **In the database**, on the `providers` table itself:
  `backends/migrations/0002_create-providers.sql` declares the CHECK
  `partial_refunds_imply_refunds`, proven to fire by
  `partial_refunds_without_refunds_is_rejected_by_the_database` in
  `backends/tests/integration/tests/postgres_smoke.rs`. It is the last line
  and stays that way: it refuses any writer, including one that is not
  `reconcile`.

None of the three is a rule about a deployment's YAML — that is the point of
the paragraph above, and it is why "boot refuses it" and "an operator can
cause it" are different sentences. _This said "**Neither** has anything to do
with `vpay-config`…" while listing two, and before that ended "there is still
no YAML-loading or reconciliation code in this repo", which stopped being
true for loading on 2026-09-02 and for reconciliation on 2026-09-03 — see the
boot sequence above._

_The CHECK became reachable from `reconcile` itself on 2026-09-03, and what a
seed that reaches it produces is `DbError::Persistence(PersistenceError::Check
{ constraint: "partial_refunds_imply_refunds" })` — `Category::Internal`,
exit `1` — which rolls the whole reconcile back. This sentence said
`DbError::Query` (exit `69`, "wait for Postgres") until 2026-09-10; the
provider pass moved onto CrateStack on 2026-09-06 and the classification
moved with it, measured then by
`a_provider_written_through_cratestack_is_rolled_back_with_the_rest_of_the_transaction`
and re-measured on the boot path by `boot_coherence.rs`. Since issue #61 that
route is no longer how a **deployment** finds out: boot answers first._

## `routing:` — static weights for the provisional score (2026-10-23)

An optional block. With none, every rail weighs `100` for every
payment-method type it serves, and the router's tie-break (the lower rail code)
decides ([RFC-0008](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/rfc/0008-payment-method-routing.md)'s 2026-10-23
revision, formula `provisional-1`):

```yaml
routing:
  weights:
    - rail: notchpay
      method_type: mtn_wallet # optional; without it the weight is the rail's for every type
      weight: 300 # 0 ..= 1000
```

The most specific entry wins: a rail **and** a type, then the rail alone,
then `100`. The weight is the only component of the score today, so **it is
provisional**. The maintainer chose the next components on 2026-10-23
(RFC-0008 § R8.1): the estimated fee as a score component, then the
completion rate, which is reported for the operator to turn into a weight
here by hand, never scored automatically. Neither is built. When the fee
lands, this block keeps its meaning (one component among several) and the
formula's name moves past `provisional-1`. The block stays
the operator's: per-merchant weights wait on RFC-0009 (§ R8.2). A weight is not a
switch: `0` ranks a rail last, never off; `enabled: false` is how a rail is
taken out.

Six refusals, each a named `ConfigError` and exit `78`:

| Refused                                                                                              | `ConfigError`                   | Where                     |
| ---------------------------------------------------------------------------------------------------- | ------------------------------- | ------------------------- |
| An entry naming a rail no `providers[]` entry configures                                             | `UnknownRoutingRail`            | `validate_all`            |
| A `method_type` vpay does not know, or a reserved one (`card`, `bank_transfer`)                      | `UnknownMethodType`             | `validate_all`            |
| A weight over `1000`                                                                                 | `RoutingWeightTooLarge`         | `validate_all`            |
| Two entries for the same rail and type (or the same rail with no type)                               | `DuplicateRoutingWeight`        | `validate_all`            |
| A weight for a type the rail's **adapter** does not serve (`orange_money` + `mtn_wallet`)            | `RoutingWeightOnAnUnservedType` | boot step 4, `boot_seeds` |
| An **enabled** rail whose adapter serves no payment-method type (`Capabilities::method_types` empty) | `RailServesNoMethodType`        | boot step 4, `boot_seeds` |

The first four are about the file and are proven by
`routing_weights_are_refused_for_every_mistake_the_file_can_show` in
`vpay-config`, with `a_routing_block_parses_strictly_and_resolves_its_weights`
for the accepted shape (`deny_unknown_fields`, so a typo'd key is a load error
too). The last two need the adapter, so they are asked where
`IncoherentCapabilities` is: `a_weight_on_a_type_the_rail_does_not_serve_is_refused_at_boot`
and `an_enabled_rail_serving_no_method_type_is_refused_and_a_disabled_one_is_not`
in `backends/crates/vpay-api/src/v1/boot.rs`. Like the `partial-refunds` row
above, the last one is a **linking** mistake no YAML can cause: every shipping
adapter declares at least one type, which the conformance suite's
`every_adapter_declares_the_method_types_it_serves` and `vpay-server`'s
`every_linked_adapter_serves_a_method_type` hold. Each refusal was
mutation-checked on 2026-10-23
([the verification page](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-method-type-routing.md)).

## `privacy:` — lookup audit salt and rate limits (ADR-0020, issue #56)

An optional block in YAML. Since PR #396 a configured `lookup_audit_salt` **requires**
`lookup_rate_limit` to accompany it — a salt that enables lookups with no per-credential
budget is refused at boot with `ConfigError::MissingPrivacyLookupRateLimit`, because that
is the per-credential control being silently absent (issue #56). With neither key set,
the block is empty and lookups are refused at request time for want of the salt. In
`livemode: true` an empty `lookup_audit_salt` is refused with
`ConfigError::MissingPrivacyLookupAuditSalt` at boot:

```yaml
privacy:
  lookup_audit_salt: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
  lookup_rate_limit:
    attempts: 10
    window_seconds: 60
```

- `lookup_audit_salt`: 32-byte secret used to key HMAC-SHA256 digests of phone numbers stored in `audit_events.target_repr` (provisional pending RFC-0002 D3). Redacted in `Debug` output to prevent secret leakage in logs. In livemode, must be present and non-empty.
- `lookup_rate_limit`: fixed-window rate limit configuration applied to account-holder lookups across `GET /v1/account_holders` and `POST /v1/refunds` (provisional pending RFC-0002 D6). The keys are `attempts` and `window_seconds` — the same `vpay_config::RateLimitPolicy` the staff sign-in limits use — and both must be at least 1. **It must be present whenever `lookup_audit_salt` is configured** (PR #396). _(The example above spelled the first key `max_attempts` until 2026-11-17; no code reads that name: it is ignored, so an overlay that sets it changes nothing, and a block that has no `attempts` key at all does not deserialise.)_ On `POST /v1/refunds` the budget is spent by every refund on a rail that can look a payee up, which is `mtn_momo` today ([account-holder-lookup.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/account-holder-lookup.md) rule 4).

## The checkout page reads its own two files, and they are not these

Everything above is `vpay-server` and `vpay-worker`: one document
(`config/application.yml` plus a profile overlay), loaded by
`vpay_config::Config::load`, validated hard enough to refuse the boot.

`frontends/apps/checkout` — the container that serves the payment page — reads
**two different files, with different rules** (2026-09-06):

|          | file            | default path                       | override                      |
| -------- | --------------- | ---------------------------------- | ----------------------------- |
| brand    | `branding.yaml` | `/etc/vpay/checkout/branding.yaml` | `VPAY_CHECKOUT_BRANDING_FILE` |
| settings | `config.yaml`   | `/etc/vpay/checkout/config.yaml`   | `VPAY_CHECKOUT_CONFIG_FILE`   |

Shipped examples, both fully commented, are
[`config/checkout/branding.example.yaml`](../../config/checkout/branding.example.yaml)
and
[`config/checkout/config.example.yaml`](../../config/checkout/config.example.yaml);
what each key means is in
[hosted-checkout.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/hosted-checkout.md)'s "Runtime configuration".

Three differences from the Rust side are worth stating out loud, because
someone reading this page will otherwise assume the rules above apply:

- **A bad file does not refuse the boot.** Absent, unreadable, malformed, a
  key of the wrong type, a value that fails its rule — each costs _exactly
  that key_, prints one `WARN` naming the file, and the page renders. A
  payment page that would not load because a logo URL had a typo is a worse
  failure than a page with no logo. `vpay-server` makes the opposite trade
  deliberately, and both are right for what they serve.
- **Nothing merges them.** `checkout.public_base_url` appears in both
  documents and in two different processes; they are not reconciled and
  neither validates the other. What the page does with its copy is report it
  on `GET /config/v1` and log one line in the payer's browser when the origin
  it was loaded from disagrees — a diagnostic for a proxy the API was never
  told about, and nothing else.
- **Read once, at container start**, exactly as ADR-0003 has it for the Rust
  binaries: editing a mounted file under a live container changes nothing
  until the container is replaced.

`compose.demo.yml` mounts the two examples into `vpay-checkout`, and that is
the arrangement `just test-e2e` and CI's `e2e` job run under.
~~**`deploy/helm/vpay` templates no ConfigMap for either file**, so a Kubernetes
deployment has no supported way to supply them yet — a real gap, named here
rather than in a chart nothing in `just ci` renders.~~
**Corrected 2026-11-30: the chart supplies both.** `checkout.branding` and
`checkout.config` write them into one ConfigMap, `<release>-checkout`, mounted
at `/etc/vpay/checkout`, and a change to either rolls the pod (its
`checksum/checkout-files` annotation). Both empty, the default, renders and
mounts nothing. `just helm-check` asserts the ConfigMap, the mount and the
checksum from `ci/values-full.yaml`; one pod has run it, in a kind cluster on
an authoring machine, not in CI. See the chart's
[README](../../deploy/helm/vpay/README.md) and
[status/verification/2026-11-30-chart-checkout-files.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-11-30-chart-checkout-files.md).

## Config changes and in-flight payments

**Safe to mutate:** credentials (rotation works on in-flight transactions),
prompt TTL, rate limits, webhook endpoints, capability flags.

**Identity-defining, refused while any non-terminal charge references the
config:** host, currency, payee identifier, or the merchant/provider pairing. A
charge submitted to host A must be _polled_ at host A; silently repointing it
means recovery asks the wrong server and gets `NotFound` forever.

## Status

**Updated 2026-10-23: callback signing (RFC-0014).**
`providers[].callbacks.verify`, `credentials.callback_signing_secret` (and
`_previous`), and six refusals at boot step 4 (§ "Rules that refuse to
boot"): `IncoherentCallbackCheck`, `CallbackSigningSecretMissing`,
`CallbackSigningSettingUnread`, `CallbackVerifyOffWithSecret`, and, from the
security review the same day, `CallbackSigningPreviousWithoutCurrent` and
`CallbackSigningSecretWhitespace`; and a boot `WARN` while a previous secret
is set. Each is tested in `vpay-api`'s `boot.rs` in both modes and was
mutation-checked;
[verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-webhook-signatures.md).
_(Said "four refusals" until the review.)_

**Updated 2026-10-23: `routing.weights`** and six refusals, four in
`validate_all` and two at boot step 4 (§ "`routing:`" above). Every refusal
is tested and was mutation-checked;
[verification](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/status/verification/2026-10-23-method-type-routing.md).

The CLI/env layer (`vpay-config::cli`) is implemented and tested — flag
parsing, env-var resolution, flag-beats-env precedence, and shared options
between binaries. The config guard rules (stub-host detection, literal
secrets, `partial-refunds ⇒ refunds`) are implemented and tested in Rust;
`partial-refunds ⇒ refunds` is additionally enforced by a database CHECK
constraint (`backends/migrations/0002_create-providers.sql`), tested against
a real Postgres — see the correction above. **Updated 2026-09-10 (issue
#61):** that rule is also asked at boot step 4 now, of the adapter rather
than of the file, and a rail that fails it is exit `78` before the pool is
opened rather than exit `1` after the reconcile —
`boot_refuses_an_incoherent_rail_as_78_before_the_check_can_answer_it_as_1`
measures both numbers. That CHECK is multi-column, which
means `cratestack migrate baseline` cannot see it in either direction:
deleting it from migration 0002 leaves the drift count unmoved (measured
2026-09-06) and only
`partial_refunds_without_refunds_is_rejected_by_the_database` notices.
Migration 0032 deliberately leaves it alone for that reason.

`--shutdown-grace-seconds` bounds `vpay-server`'s shutdown drain; it is
accepted but inert on `vpay-worker-bin`.

YAML loading, `${}` placeholder resolution and validation are implemented
(`vpay_config::Config::load`) and wired into both binaries' boot as a hard
requirement (steps 1–3 above; **57 tests in `vpay-config`** as of 2026-09-03
— 29 in `config`, 18 in `cli`, 5 in `oauth`, 5 crate-level; it was 53 on
2026-09-02, and the four new ones are the `merchant_id` and `enabled` rules
described below — plus subprocess tests in each binary). `--database-url` is likewise required at runtime and opens
a real pool. _Updated 2026-09-02 — this section had said all of that was
"not started"._

**Updated 2026-09-10 (issue #87): a missing `--database-url` / `DATABASE_URL`
is exit `78` now, in `serve` and in `worker`, and two subprocess cases say
so** — `a_missing_database_url_is_exit_78_naming_the_problem` and its
`worker::` twin in `backends/apps/vpay-server/tests/cli.rs`. It was `1` until
then, because the call site raised a bare `anyhow` context string with nothing
for `exit_code_for` to classify; the correction to the boot sequence above has
the detail. Each case fails when _its own_ call site reverts, and each calls
`env_remove("DATABASE_URL")`, without which it asserts "no database URL" on a
machine that has one.

**New 2026-09-02:** `--oauth-signing-key-file` / `VPAY_OAUTH_SIGNING_KEY_FILE`
on `vpay-server`, required at runtime and checked _before_ the database
connection, so its three failure modes exit `78` and are covered by
subprocess tests that need no Docker (named in the boot sequence above).
Eighteen of `vpay-config`'s 57 tests are in its `cli` module.

**Also new 2026-09-02, and a boot rule rather than a flag:**
`ConfigError::MerchantMissingV1Audience` refuses to start a deployment whose
merchant registration cannot target `vpay_config::MERCHANT_AUDIENCE`
(`vpay:v1`) — because neither runtime symptom names the cause. The fixture
that proves it (`a_merchant_client_that_cannot_target_the_v1_audience_is_rejected`)
is verbatim what `config/application.yml` shipped until that day, and
`the_example_config_registers_its_merchant_for_the_v1_audience` asserts the
real file satisfies the rule by carrying the _constant_, not a second copy
of the spelling.

**New 2026-09-03 (Step 2), and the reason this section's "Not started" list
shrank:** boot step 4's reconciliation half is implemented
(`vpay_db::ConfigReconcile::reconcile`, one advisory-locked transaction,
called by both binaries), the YAML↔adapter join that feeds it is implemented
(`vpay_api::v1::boot::boot_seeds`, exit `78` for a rail with no adapter), and
`merchant_clients` gained a required, unique `merchant_id` while `providers`
gained `enabled`. `vpay-config` now runs **57 tests** (up from 53), measured
by `cargo nextest run -p vpay-config` on 2026-09-03. The reconcile itself is
proven against a real Postgres by
`reconcile_is_idempotent_and_disables_a_dropped_provider_code`,
`reconcile_waits_for_the_boot_lock_and_proceeds_once_it_is_released` and
`two_concurrent_reconciles_with_the_seeds_in_opposite_orders_both_succeed_and_converge`
in `backends/crates/vpay-db/tests/repositories.rs` — 74 container-backed
tests passed on this machine that day.

**Updated 2026-09-06: all of boot step 4's upserts run through CrateStack.**
`reconcile`'s **currency** pass is now
`find_unique(code).for_update().run_in_tx(tx, ctx)` followed by
`upsert(CreateCurrencyInput).run_in_tx(tx, ctx)` — inside the same
transaction, after the same `pg_advisory_xact_lock`, in the same sorted
order. The read is not a prefetch: CrateStack's `upsert` renders
`DO UPDATE SET exponent = EXCLUDED.exponent`, which is precisely the
overwrite `DbError::CurrencyExponentConflict` exists to refuse, so reading
under a row lock first _is_ the guard.
`reconcile_reads_the_exponent_under_a_row_lock_and_cannot_clobber_a_concurrent_writer`
is what fails if the `.for_update()` goes; the boot-lock test above passes
without it, because those are two different guards against two different
writers.

The **provider** pass is `upsert(CreateProviderInput).run_in_tx(tx, ctx)`
since later the same day. It was a hand-written `INSERT ... ON CONFLICT` until
then, and for a measured reason rather than unfinished work: CrateStack's
generated upsert input drops every `@default(...)` column, and `providers` had
one on all five capability booleans, so a CrateStack upsert would have written
the column defaults instead of the deployment's configuration — a rail an
operator had just disabled would come back enabled. **Migration 0033** is the
maintainer's decision (D7, 2026-09-06) that unblocked it: five
`ALTER TABLE providers ALTER COLUMN … DROP DEFAULT`, paired in the same commit
with removing the five `@default(...)` from `schemas/vpay.cstack`, because
either half alone puts five `default value differs` lines in the drift report.
The reasoning is that `reconcile` is the only writer of those columns and
always writes all five, so a default could only invent a capability for a
writer that forgot one.
`a_rail_the_configuration_disables_is_not_re_enabled_by_reconcile` is what
proves the thing that could not be true before: a rail this deployment turns
off stays off, and every other capability it declares reaches the stored row.
The cost is that a hand-written `INSERT` into `providers` must now name all
eight columns — a `23502` rather than a silent difference, asserted by
`a_hand_written_provider_insert_must_now_name_every_capability_column`. See
[../status.md](../status.md) and
[../reference/vpay-db.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/reference/vpay-db.md).

The only statement in `reconcile` that is still raw sqlx is the **disable
pass**, `UPDATE providers SET enabled = false WHERE code <> ALL($1) AND
enabled`, which addresses rows by their absence from a list.

Migration 0032 is what made the currency half possible (`exponent` `INT` ->
`BIGINT`, the two hand-named CHECKs renamed to CrateStack's own spelling) and
also converted `providers.flow` from the native `provider_flow` enum to
`TEXT` + `providers_flow_enum_check`. **What boot refuses is unchanged; what
it says about the refusal is not.** An unknown flow was a `DbError::Query`
from the CHECK — `Category::Storage`, exit `69`, "wait for Postgres" — until
the provider pass moved. It is now `DbError::ProviderFlowUnknown`,
`Category::Configuration`, **exit 78**, refused by `reconcile` before any
statement runs, because `CreateProviderInput::flow` is the schema's enum
rather than a string. That is a deliberate correction of the advice, not a
side effect: waiting has never fixed a typo. The CHECK is untouched and still
refuses a writer that is not `reconcile`, which is what
`an_unknown_provider_flow_is_refused_by_the_check_that_replaced_the_enum_type`
proves; `an_unnameable_flow_is_a_deploy_problem_and_never_reaches_a_statement`
is what pins the new answer.

**Still not started:** the **config hash** half of step 4 — nothing records
or compares one, so nothing detects a replica booted from a different config
file; the two boot-guard rules that need a payment-routing `merchants`
concept ("every merchant's rail host is in the allowlist", and the
merchant-facing half of "every referenced provider exists and is enabled" —
see that row above for what _is_ enforced); a `display_name` that is a real
port capability rather than a derivation of the code; and any hot reload —
a config change is still a redeploy. (`--public-base-url`, which this
paragraph used to list here as still-inert, was removed on 2026-09-03 — see
the flag table above.) See [../status.md](../status.md).

**New 2026-09-03 (Step 3), and one of these is a bug this pass found rather
than a feature it added:**

- **Livemode had never been bootable.** `validate_secret`'s rule is "a
  credential must be _written_ as a `${VAR}` placeholder, not as a literal"
  — a question about step 1's text — and it was being asked of step 2's
  _resolved_ values, where a correctly written `${MTN_API_KEY}` and a
  literal `hunter2` are the same string. So the rule enforced nothing and
  refused every correct livemode config. The pre-resolution text of each
  `providers[].credentials` value is now captured before resolution and
  checked against that (`RawProviderSecrets`, private to `vpay_config::config`).
  The two rules now answer the two different questions they were always
  meant to: _was it written as a reference_ and _did the reference resolve_
  (`a_livemode_config_with_a_literal_secret_is_rejected`,
  `a_livemode_config_whose_placeholders_resolve_loads`,
  `a_livemode_placeholder_that_does_not_resolve_is_still_the_unresolved_error`,
  `a_sandbox_config_with_a_literal_secret_loads`).
- **`providers[].currency`** is required and must be one this deployment's
  currency table knows (`a_rail_currency_outside_the_canonical_table_is_rejected`).
  It is checked at boot, not only when a request builds a `ProviderConfig`,
  so an unknown code is a refusal to start rather than a 500 on a merchant's
  confirm.
- **`providers[].callback_url`** is optional and defaults to
  `{public_base_url}/provider/{code}/callback`. The _effective_ value — not
  just an override — is put through `validate_host`, so a livemode
  deployment cannot hand a live rail a plaintext or stub callback host
  (`a_livemode_callback_url_that_is_not_https_is_rejected`,
  `a_livemode_deployment_cannot_derive_a_plaintext_callback_url`,
  `a_derived_callback_url_survives_a_trailing_slash_and_an_override_wins`).
- **`providers[].callbacks.register`** (2026-10-22, RFC-0013) is optional:
  `ensure` (create vpay's endpoint when it is missing), `check` (list the
  account's endpoints and report, never create) or `off` (never ask). Unset —
  no block, or `callbacks: {}` — it is **the rail's default, which its
  adapter declares** (`ProviderAdapter::default_callback_registration`):
  `ensure`, except `notchpay`, which is `off` since 2026-10-23 (the
  maintainer's "Default to `off` for Notch Pay", RFC-0013's amendment). The
  worker at start, and `vpay-server callbacks ensure`, log one `info` line
  for a rail an unset `register` leaves `off`. Read by
  the worker's `ensure_callbacks` job and by `vpay-server callbacks ensure`,
  and only for an **enabled** rail whose adapter declares
  `CallbackUrlMode::Registered` — today `notchpay`. A misspelt key inside the
  block is refused rather than silently ignored (`deny_unknown_fields`;
  `a_callbacks_block_leaves_register_unset_and_refuses_an_unknown_key`).
  _(This said "`ensure` (the default, and what an absent block means)" until
  2026-10-23.)_
- **`providers[].callbacks.verify`** (2026-10-23, RFC-0014) is optional: `on`
  (the default) or `off`. **An acknowledgement, not a switch**: a rail whose
  adapter checks signatures checks every callback against its configured
  secret whatever this says. `off` is what lets a livemode deployment boot
  such a rail with no secret, and the server warns at every boot that says it.
- **`providers[].credentials.callback_signing_secret`** (2026-10-23,
  RFC-0014), with an optional `callback_signing_secret_previous` while a
  rotation is in flight: the secret a rail that signs its callbacks is
  checked against — Notch Pay's endpoint Hash Key, written
  `${NOTCHPAY_HASH_KEY}`. Two names the **port** fixes
  (`vpay_provider::CALLBACK_SIGNING_SECRET`), so boot can tell a signing rail
  holds none without knowing the rail. A rail credential like any other:
  livemode demands a `${VAR}`, `Debug` redacts it, and no message prints it.
- **`REQUIRED_RAIL_KEYS`** refuses to boot a rail missing a key its adapter
  cannot work without — MTN: `settings.target_environment`,
  `settings.api_user`, `credentials.subscription_key`, `credentials.api_key`;
  Orange: `credentials.merchant_key`, `credentials.client_id`,
  `credentials.client_secret`; Notch Pay (2026-10-20):
  `settings.channel` (exactly `cm.mobile`; since 2026-10-23 a charge routed by
  method type is sent `cm.mtn` or `cm.orange` instead), `credentials.public_key`,
  `credentials.private_key`, currency `XAF`, a test-key marker (`test.` or `test_`, corrected
  2026-10-20) on both keys that agrees with `deployment.livemode`, and **in livemode only**
  `settings.accept_public_key_exposure: true`, ADR-0031 condition 4's
  acknowledgement (see [adapter-notchpay.md](adapter-notchpay.md) §
  "Configuration"). A present-but-empty value counts as missing.
  This is a provider-code match outside an adapter crate, which ADR-0002
  forbids; it is a deliberate, recorded interim —
  [ADR-0012](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0012-rail-configuration-requirements-in-config.md) — and
  it moves behind the port the day the port grows a `required_settings()`
  hook. Nothing here selects _behaviour_; it selects a refusal to start
  (`a_rail_missing_a_required_setting_is_rejected`,
  `a_rail_missing_a_required_credential_is_rejected`,
  `a_required_key_present_but_empty_is_treated_as_missing`,
  `a_rail_this_crate_has_no_key_table_for_is_not_refused_here`).
- **`ProviderHost::to_provider_config(&Deployment)`** is the only place a
  `vpay_provider::ProviderConfig` is built from configuration, so the server
  and the worker cannot disagree about a rail's callback URL or currency
  (`to_provider_config_projects_the_example_config_onto_the_port`, which
  compares the whole projected value rather than field by field, and
  `to_provider_config_names_a_currency_it_cannot_parse`). The two timeouts
  are constants, not YAML knobs: no deployment has asked for a different
  budget and a knob nobody sets is a knob nobody has tested.
- ~~**Seven environment variables** are now referenced by
  `config/application.yml` and must be supplied by every deployment. Six are
  rail credentials — `MTN_SUBSCRIPTION_KEY`, `MTN_API_KEY`, `MTN_API_USER`,
  `ORANGE_MERCHANT_KEY`, `ORANGE_CLIENT_ID`, `ORANGE_CLIENT_SECRET` — and the
  seventh, added 2026-09-03 with Step 5, is **`MERCHANT_WEBHOOK_SECRET`**, the
  `${VAR}` behind `merchant_clients[].webhooks[].secrets`.~~ **Corrected
  2026-09-20: 10** <!-- count:env-vars config/application.yml --> (re-measured, and gated from the same day by
  `cargo xtask verify-doc-counts` — every `${VAR}` reference in
  `config/application.yml`, excluding the literal `${VAR}` placeholder its own
  comments use as an example, which the measurer skips because all four of its
  occurrences sit in `#` comments, and comments never reach the resolver
  either). Nine are rail credentials —
  `MTN_SUBSCRIPTION_KEY`, `MTN_API_KEY`, `MTN_API_USER`, `ORANGE_MERCHANT_KEY`,
  `ORANGE_CLIENT_ID`, `ORANGE_CLIENT_SECRET`, and the three
  `MTN_DISBURSEMENT_*` variables (`MTN_DISBURSEMENT_API_KEY`,
  `MTN_DISBURSEMENT_API_USER`, `MTN_DISBURSEMENT_SUBSCRIPTION_KEY`) that
  arrived 2026-09-16 with the refund path — and the tenth is
  **`MERCHANT_WEBHOOK_SECRET`**, the `${VAR}` behind
  `merchant_clients[].webhooks[].secrets`. All ten are set on
  **both** services in `compose.e2e.yml` (which `compose.demo.yml` layers on
  top of, inheriting them) and listed in `.env.example`; miss one and the
  process exits `78` at boot, by design — **including `vpay-server`**, which
  never delivers a webhook but loads and validates the same document, which is
  why `backends/apps/vpay-server/tests/cli.rs` had to start setting it.
- `vpay-config` now runs **77 tests, 77 passed, 0 skipped**
  (`cargo nextest run -p vpay-config`, re-measured 2026-09-03 on
  `claude/step5-webhooks`; it was 57 before the Step 3 pass, and the "70" this
  line claimed until Step 5 was Step 3's number left stale). Four of the 77 are
  the webhook-endpoint cases — `every_webhook_endpoint_rule_refuses_its_own_fixture`
  (one fixture per rule), `a_merchant_with_no_webhooks_configured_is_valid`,
  `a_livemode_webhook_secret_written_as_a_placeholder_loads_and_carries_the_resolved_value`
  and `a_webhook_endpoints_debug_output_never_contains_a_secret`.

_Updated 2026-09-07: the checkout container's own `branding.yaml`/`config.yaml`
are documented above. Nothing in `vpay-config` changed and the 77 tests are
still 77 — those two files are read by TypeScript in a different process, with
24 unit cases in `frontends/apps/checkout/src/config/settings.test.ts` and 8
filesystem cases in `runtime.test.ts` (real temporary files, including an
absent mount and a `chmod 000` one). No container has been started with the
Helm chart supplying them, because the chart cannot yet._

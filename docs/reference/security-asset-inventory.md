# Security Asset and Control-Evidence Inventory

_Issue [#150](https://github.com/vaam-apps/vpay/issues/150). The machine-readable
companion is [`schemas/security-inventory.yaml`](../../schemas/security-inventory.yaml);
the architectural decision is [ADR-0034](../adr/0034-security-asset-and-control-evidence-inventory.md);
the parent epic is [EPIC #155](https://github.com/vaam-apps/vpay/issues/155)._

## What this is

A code-grounded inventory of the technical assets, trust boundaries, credential
classes, and material security controls in vpay:

- deployable services and the worker mode of the same binary;
- the relational database, its outbox job queue, the idempotency store and the
  signed-transport nonce replay cache;
- secret classes, classified by configuration path or CLI flag, never by value;
- inbound and outbound third-party integrations;
- authentication and authorization boundaries;
- CI/CD workflows, container images and published packages;
- material engineering controls mapped to ISO/IEC 27001:2022 Annex A, with
  repeatable code and test evidence sources.

## What this is not

It is **not** an Information Security Management System (ISMS), and its
existence does not certify vpay under ISO/IEC 27001:2022. Certification applies
to the organisation (VAAM) and its management system, not to an isolated code
repository.

The inventory provides durable engineering facts and repeatable evidence that
the organisation maps to its risk register, risk-treatment plans and Statement
of Applicability (SoA). Policies, risk ownership, HR vetting, business
continuity objectives and external vendor governance remain with the
organisation.

## How it is checked

`cargo xtask verify-security-inventory` (gate 16 of `just verify`) checks the
inventory against the tree:

- `metadata.adr` and `metadata.reference` exist;
- every declared trust tier is unique, and every service names one;
- every service path exists and, when a `crate` is named, that crate's
  `Cargo.toml` declares the package;
- every table named by a state store is created by a migration, **and** every
  table a migration creates is named by a state store;
- every implementation, runbook, ADR, threat-model and privacy-inventory path
  exists;
- every secret `config_keys` entry is one of the closed set of `vpay-config`
  paths the gate knows, so an invented path such as `rails.mtn_momo.api_key` is
  refused;
- every workflow file exists under `.github/workflows/`, every Dockerfile stage
  it names is declared, and every published package's manifest exists, names
  the package, and is not `private: true`;
- every control's implementation paths exist, every evidence path exists, and
  every cited test name is declared by a Rust source under `backends/`;
- every control's status is `implemented`, `partial` or `gap`; a `gap` names a
  `related_gap`;
- every gap names exactly one tracker, its status is known, and a tracked issue
  number is cited by at least one document under `docs/` (an offline liveness
  proxy; there is no GitHub API call in this gate).

It deliberately does **not** verify a GitHub issue's live state, a control's
semantic adequacy, or whether a cited test currently passes. Those are review
questions. `cargo xtask verify-citations` checks issue and pull-request
existence when the network is available.

---

## 1. Deployable Services and Interfaces

| Service           | Path / Crate                | Kind                          | Interfaces                                                                             | Trust tier |
| :---------------- | :-------------------------- | :---------------------------- | :------------------------------------------------------------------------------------- | :--------- |
| **`vpay-server`** | `backends/apps/vpay-server` | HTTP API                      | `/v1`, `/v1/oauth`, `/v1/browser`, `/dash/v1`, `/provider/{code}/callback`, `/healthz` | Tier 2     |
| **`vpay-worker`** | `backends/apps/vpay-server` | Same image, `worker` argument | Outbox consumer; `/livez` and `/metrics` on the observability port                     | Tier 2     |
| **`dashboard`**   | `frontends/apps/dashboard`  | Next.js 15 web app            | Port 3000; upstream `/dash/v1`                                                         | Tier 3     |
| **`checkout`**    | `frontends/apps/checkout`   | Next.js 15 web app            | Port 3000; upstream `/v1/browser`                                                      | Tier 3     |

`/healthz` is on the public server port by design. `/livez` and `/metrics` are
on a separate observability port. See
[docs/security/trust-boundaries.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/security/trust-boundaries.md) for the
five boundary tiers.

---

## 2. State Stores and Queues

| State Store                 | Backing Technology       | Authority / Schema         | Security and Invariants                                                                                                                                                                                                                              |
| :-------------------------- | :----------------------- | :------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Primary Database**        | PostgreSQL 16+           | `backends/migrations/`     | sqlx runtime queries with bind parameters; `AssertSqlSafe` audited in `vpay-db/src/sql_audit.rs`. Transport TLS and volume encryption are operator-owned assumptions, not enforced here.                                                             |
| **Transactional Job Queue** | Table `jobs`             | `vpay-db::jobs`            | Transactional outbox; `SELECT FOR UPDATE SKIP LOCKED`; worker schedule bound to the database clock ([ADR-0026](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0026-the-database-clock-schedules-jobs.md)). |
| **Idempotency Store**       | Table `idempotency_keys` | `vpay-db::idempotency`     | Prevents duplicate intent creation or mutation on retries.                                                                                                                                                                                           |
| **Replay Cache**            | Table `envelope_nonces`  | `vpay-db::envelope_nonces` | Claims each verified `/v1` envelope's nonce once, for the freshness window ([ADR-0035](../adr/0035-v1-is-a-signed-message-not-a-token.md)).                                                                                                          |

Backups and restore drills are **not implemented**. The runbook and
[ADR-0013](../adr/0013-database-backups-and-retention.md) are proposed only;
issue [#153](https://github.com/vaam-apps/vpay/issues/153) tracks the gap.

---

## 3. Secret and Credential Inventory

No secret value is stored in source code. Credentials are `${VAR}` placeholders
in configuration ([ADR-0003](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/adr/0003-yaml-configuration.md)), a CLI flag, or
an environment variable.

| Credential Class              | Configuration Path / Source                                                                                                                                | Rotation                                                                                              |
| :---------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------------------------------- |
| **MTN MoMo Collections**      | `providers.mtn_momo.credentials.{subscription_key, api_key}`                                                                                               | [rotate-rail-credentials.md](../runbooks/rotate-rail-credentials.md)                                  |
| **MTN MoMo Disbursements**    | `providers.mtn_momo.credentials.{disbursement_subscription_key, disbursement_api_key}`                                                                     | [rotate-rail-credentials.md](../runbooks/rotate-rail-credentials.md) (no deployment holds a real set) |
| **Orange Money**              | `providers.orange_money.credentials.{client_id, client_secret, merchant_key}`                                                                              | [rotate-rail-credentials.md](../runbooks/rotate-rail-credentials.md)                                  |
| **Notch Pay**                 | `providers.notchpay.credentials.{public_key, private_key}`                                                                                                 | [rotate-rail-credentials.md](../runbooks/rotate-rail-credentials.md)                                  |
| **Merchant webhook secrets**  | `merchant_clients[].webhooks[].secrets` (one per endpoint; a list allows rotation)                                                                         | No runbook yet                                                                                        |
| **Staff password pepper**     | `staff_auth.password_pepper` (read only when `auth.methods` serves `human_login`)                                                                          | No runbook yet                                                                                        |
| **Staff SSO client secret**   | `staff_auth.sso.client_secret` (read only when `auth.methods` serves `human_login` and the `sso` block is written; vpay's secret at the identity provider) | No runbook yet: rotate at the provider and in this key together                                       |
| **Staff TOTP encryption key** | `staff_auth.totp_encryption_key` (read only when `auth.methods` serves `human_login`)                                                                      | No runbook yet                                                                                        |
| **Privacy lookup audit salt** | `privacy.lookup_audit_salt` (deployment secret for keyed HMAC lookup audit logs; ADR-0020)                                                                 | [rotate-signing-key.md](../runbooks/rotate-signing-key.md) § 7                                        |
| **OAuth signing key**         | `--oauth-signing-key-file` / `VPAY_OAUTH_SIGNING_KEY_FILE`                                                                                                 | [rotate-signing-key.md](../runbooks/rotate-signing-key.md)                                            |
| **Envelope signing keys**     | `--envelope-signing-key-file` / `VPAY_ENVELOPE_SIGNING_KEY_FILE` and `--envelope-signing-key-next-file` / `VPAY_ENVELOPE_SIGNING_KEY_NEXT_FILE`            | No runbook yet                                                                                        |
| **Database credentials**      | `--database-url` / `DATABASE_URL`                                                                                                                          | Operator-owned                                                                                        |

`rotate-signing-key.md` covers the OAuth signing key only. It is not a webhook
secret rotation procedure.

---

## 4. Inbound and Outbound Integrations

| Integration                | Direction     | Transport                                 | Security Controls and Residual Risk                                                                                                                                                                                                                             |
| :------------------------- | :------------ | :---------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **MTN MoMo**               | Bidirectional | HTTPS (rustls, redirects refused)         | The callback route is unauthenticated by design and only advances a poll. MTN does not sign callbacks.                                                                                                                                                          |
| **Orange Money**           | Bidirectional | HTTPS (rustls, redirects refused)         | The callback route is unauthenticated by design and only advances a poll. Orange does not sign callbacks.                                                                                                                                                       |
| **Notch Pay**              | Bidirectional | HTTPS (rustls, redirects refused)         | Public/private key separation and `X-Grant` on outbound calls. `x-notch-signature` is verified as the hex HMAC-SHA256 of the raw body under the endpoint's Hash Key ([RFC-0014](../rfc/0014-verifying-rail-callbacks.md)); a verified callback is still a hint. |
| **OIDC identity provider** | Outbound      | HTTPS (rustls)                            | Authorization-code flow with state, nonce and PKCE generated by vpay; ID-token signature and claim checks.                                                                                                                                                      |
| **Merchant webhooks**      | Outbound      | HTTPS; private targets refused by default | `vpay-signature` over timestamp and body; redirects refused; resolved addresses pass the SSRF guard in `vpay-worker/src/ssrf.rs`.                                                                                                                               |

A rail callback never moves money. The authenticated status read is the only
thing that does, and every rail callback is treated as a hint that pulls a poll
job's `run_at` forward ([docs/flows/crash-safety.md](https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/crash-safety.md)).

---

## 5. CI/CD, Container Images, and Release Channels

- **Workflows:**
  - `.github/workflows/ci.yml` — `verify` (individual gates), `rust` (`fmt`,
    `clippy -D warnings`, `nextest`, doctests), `supply chain`
    (`cargo deny check`), `web` (prettier, typecheck, lint, vitest,
    `pnpm audit --audit-level=moderate`) and `e2e` (compose and Cypress).
  - `.github/workflows/quality.yml` — CodeQL, Super-linter and Trivy.
  - `.github/workflows/release-please.yml` — release pull requests and tags.
  - `.github/workflows/release.yml` — buildx image index with
    `provenance: mode=max` and `sbom: true`, cosign keyless signatures for the
    images and the Helm chart, and npm publishing for the two SDKs.
- **Container hardening:**
  - `backends/Dockerfile` produces a static musl binary in a `FROM scratch`
    image with no shell, running as `USER 65532:65532`.
  - `frontends/Dockerfile` builds standalone Next.js images for the dashboard
    (`runner`) and checkout (`checkout`) stages, each with numeric
    `USER 1000:1000` and `EXPOSE 3000`.
- **Published packages:**
  - `@vaam-apps/vpay-sdk` (`sdks/nodejs`)
  - `@vaam-apps/vpay-stripe-js` (`sdks/stripe-js`)

The Tauri plugin under `sdks/tauri` is **not published**, and neither is the
Rust SDK or the Flutter plugin.

---

## 6. ISO/IEC 27001:2022 Control Evidence Map

| Annex A Control                              | Theme          | Implementation                                                                                                         | Repeatable Evidence                                                                                                                                                                                                                                                                                                                                                                                       | Status                                                                                                       |
| :------------------------------------------- | :------------- | :--------------------------------------------------------------------------------------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :----------------------------------------------------------------------------------------------------------- |
| **A.5.15 Access Control**                    | Organizational | `vpay-api` surface and scope checks; tenant-scoped repositories                                                        | Signed `/v1` requests from registered merchant keys ([ADR-0035](../adr/0035-v1-is-a-signed-message-not-a-token.md)); privileged access matrix ([docs/security/privileged-access-matrix.md](../security/privileged-access-matrix.md)); dedicated scope for lookups ([ADR-0020](../adr/0020-privacy-controls-and-evidence.md))                                                                              | Implemented                                                                                                  |
| **A.8.2 Privileged Access Rights**           | Technological  | Paired P-256 console keys; `service_clients` capabilities; staff password + TOTP session where `human_login` is served | Key expiry, revocation and pairing tests; break-glass bounded (24 h default) and journalled under a self-declared operator name ([ADR-0038](../adr/0038-break-glass-console-keys-are-bounded-and-audited.md)); method-off tests ([ADR-0036](../adr/0036-the-console-is-a-signed-message-under-a-paired-key.md)); access review procedure ([docs/runbooks/access-review.md](../runbooks/access-review.md)) | Partial; break-glass residual is [GAP-152-DUAL-CONTROL (#418)](https://github.com/vaam-apps/vpay/issues/418) |
| **A.8.7 Supply Chain Protection**            | Technological  | Lockfiles, `cargo-deny`, `pnpm audit`                                                                                  | `deny.toml`; two JS advisories risk-accepted, one pending maintainer acceptance (GAP-103)                                                                                                                                                                                                                                                                                                                 | Implemented                                                                                                  |
| **A.8.8 Technical Vulnerability Management** | Technological  | Dependency auditing in CI and locally; SLA proposed                                                                    | `cargo deny check`; `pnpm audit --audit-level=moderate`; SLA and exception path in [flows/sdlc.md](../flows/sdlc.md)                                                                                                                                                                                                                                                                                      | Implemented; CVE ledger is GAP-151                                                                           |
| **A.8.9 Configuration Management**           | Technological  | Boot-time validation in `vpay-config`                                                                                  | Literal livemode secrets and unknown keys refused                                                                                                                                                                                                                                                                                                                                                         | Implemented                                                                                                  |
| **A.8.11 Data Masking**                      | Technological  | Redacting `Debug` types; privacy inventory                                                                             | `cargo xtask verify-privacy-inventory`, both directions                                                                                                                                                                                                                                                                                                                                                   | Implemented                                                                                                  |
| **A.8.12 Data Leakage Prevention**           | Technological  | Redirect refusal; webhook SSRF guard                                                                                   | Conformance test `redirects_are_refused_and_never_followed`                                                                                                                                                                                                                                                                                                                                               | Implemented                                                                                                  |
| **A.8.13 Information Backup**                | Technological  | Runbook and ADR only                                                                                                   | No backup or restore has ever run                                                                                                                                                                                                                                                                                                                                                                         | **Gap #153**                                                                                                 |
| **A.8.15 Logging**                           | Technological  | Application logging only                                                                                               | No centralized security-event log or SIEM schema                                                                                                                                                                                                                                                                                                                                                          | **Gap #154**                                                                                                 |
| **A.8.16 Monitoring**                        | Technological  | `prometheusrule.yaml`, `servicemonitor.yaml`                                                                           | Alert rules unit-tested against synthetic series                                                                                                                                                                                                                                                                                                                                                          | Implemented (never fired in production)                                                                      |
| **A.8.20 Network Security**                  | Technological  | rustls outbound; ingress terminates TLS                                                                                | NetworkPolicy is opt-in, default off, never applied                                                                                                                                                                                                                                                                                                                                                       | Partial                                                                                                      |
| **A.8.24 Use of Cryptography**               | Technological  | HMAC-SHA256, Ed25519 and P-256 COSE_Sign1, RSA signing; Argon2id and AES-256-GCM where `human_login` is served         | `signing`, envelope, `staff_auth`, and boot logging redaction tests; adapter-level rotation eviction tests for MTN and Orange; key rotation runbooks ([docs/runbooks/rotate-signing-key.md](../runbooks/rotate-signing-key.md), [docs/runbooks/rotate-rail-credentials.md](../runbooks/rotate-rail-credentials.md))                                                                                       | Partial; automated rotation is [GAP-152 (#419)](https://github.com/vaam-apps/vpay/issues/419)                |
| **A.8.25 Secure Development Life Cycle**     | Technological  | `just verify` and CI gates; written SDLC policy                                                                        | Change-to-production path, threat trigger, advisory gate + exception path, and SLA in [flows/sdlc.md](../flows/sdlc.md)                                                                                                                                                                                                                                                                                   | Partial (org ISMS out of scope)                                                                              |
| **A.8.28 Secure Coding**                     | Technological  | Clippy and rustfmt; bind parameters; `AssertSqlSafe` audit                                                             | `clippy.toml`, `Cargo.toml`, `sql_audit.rs`                                                                                                                                                                                                                                                                                                                                                               | Implemented                                                                                                  |
| **A.8.31 Environment Separation**            | Technological  | Profile-selected config; livemode refusals                                                                             | Test/live key mismatch refused at boot                                                                                                                                                                                                                                                                                                                                                                    | Implemented                                                                                                  |

---

## 7. Known Gaps and Residual Risks

1. **GAP-103: Web dependency audit allowlist** ([#103](https://github.com/vaam-apps/vpay/issues/103)) — **Closed**: `pnpm audit` runs at `--audit-level=moderate` in `just ci` and CI; the dated allowlist-with-reason is `auditConfig.ignoreGhsas` in `pnpm-workspace.yaml`. GHSA-vfj7-8cjw-p6xm (braces) is ignored under the maintainer decision of 2026-10-09, and GHSA-fc5q-39xc-vjpf (picomatch, no fixed release yet) since 2026-11-17 pending the maintainer's acceptance.
2. **GAP-56: Account-holder lookup audit and rate limiting** ([#56](https://github.com/vaam-apps/vpay/issues/56)) — **Open, narrowed.** Dedicated scope (`account_holders:read`), durable per-credential rate limiting in `rate_limit_windows`, and an append-only (database-enforced) `audit_events` journal with an HMAC-SHA256 target are built — on **provisional** RFC-0002 D3/D5/D6/D7/D9 answers, none of them decided. Still open: no operator can query the journal (RFC-0002 D8, unbuilt; only ad-hoc SQL reads it), and the journal has no retention handler, so it grows without bound (D9).
3. **GAP-151: Secure SDLC and vulnerability management evidence** ([#151](https://github.com/vaam-apps/vpay/issues/151)) — The repository-side SDLC policy and emergency-change procedure are now written ([flows/sdlc.md](../flows/sdlc.md), [flows/emergency-changes.md](../flows/emergency-changes.md)); what remains out of repository scope is the organisational ISMS risk treatment, SoA and cross-release CVE history ledger.
4. **GAP-152-BREAK-GLASS: Break-glass access** ([#152](https://github.com/vaam-apps/vpay/issues/152)) — **Closed 2026-11-19** ([ADR-0038](../adr/0038-break-glass-console-keys-are-bounded-and-audited.md), migration `0063`) for the two properties #152 names: `vpay-server staff pair-key` mints a key that lives 24 hours by default (`--ttl-hours`, at most 30 days), and both `staff pair-key` and `staff revoke-key` require `--operator` and append a `console_key:pair` / `console_key:revoke` row to the append-only `audit_events` journal in the same transaction as the key write.
5. **GAP-152-DUAL-CONTROL: Break-glass residual risk** ([#418](https://github.com/vaam-apps/vpay/issues/418)) — **Open.** The operator name is free text declared by whoever holds `DATABASE_URL`, not an authenticated identity; no second person approves a pairing; a refused break-glass attempt is not journalled; and direct SQL can still insert a `console_keys` row with no journal row. `A.8.2` stays Partial on it.
6. **GAP-152: Production key lifecycle hardening** ([#419](https://github.com/vaam-apps/vpay/issues/419)) — **Narrowed.** Privileged access matrix, access review export, key revocation runbooks, and secret redaction are documented and verified (#152). Provider-credential rotation is now proven at the adapter level for MTN and Orange (`rotating_only_the_api_key_mints_a_new_token`, `rotating_only_the_client_secret_mints_a_new_token`). Automated rotation of production rail credentials and signing keys remains open on #419.
7. **GAP-153: Backup and disaster-recovery drills** ([#153](https://github.com/vaam-apps/vpay/issues/153)) — No backup exists and no restore drill has run.
8. **GAP-154: Centralized security logging** ([#154](https://github.com/vaam-apps/vpay/issues/154)) — No standardized audit event schema for SIEM ingestion.
9. **GAP-CALLBACK-VERIFICATION: MTN and Orange callbacks are not verified** — Notch Pay's `x-notch-signature` is verified ([RFC-0014](../rfc/0014-verifying-rail-callbacks.md), PR #357), but MTN does not sign callbacks, Orange's `BodyToken` check is not built, and no per-account callback secret exists (RFC-0009). Callbacks remain hints for every rail; only the authenticated status read moves money.

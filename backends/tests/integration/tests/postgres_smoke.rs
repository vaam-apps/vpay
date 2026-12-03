//! Integration tests against a real Postgres via testcontainers.
//!
//! Every test spins up its own `postgres:16-alpine` container (cached
//! locally on this machine — see the note below), runs every migration under
//! `backends/migrations` against it with `sqlx::migrate!`, then asserts
//! against the live database. No mock, fake, or in-memory substitute is used
//! anywhere in this file (ADR-0006 forbids that for a database boundary in
//! any case).
//!
//! The container is started by
//! `vpay_testkit::containers::start_postgres_with_retry` — one helper shared
//! by every Postgres-backed suite in the workspace, which is where the
//! pinned `16-alpine` tag (`testcontainers-modules` 0.15 would otherwise
//! give us `postgres:11-alpine`, which `compose.yml` does not run) and the
//! retry on a host-port collision are explained.
//!
//! # This file is a writer of `staff_members`, and nothing in Rust says so
//!
//! Five tests below seed `staff_members` with a **hand-written `INSERT`**
//! rather than through `vpay_db::Staff::create`, because their subject is a
//! database constraint and a repository call that refuses the row first
//! would prove nothing about it. That makes this file a second writer of
//! that table, invisible to the compiler: every column on `staff_members` is
//! `NOT NULL` with **no `DEFAULT`** (migration `0035`'s rule, because
//! `cratestack-macros` drops a `@default(...)` field from
//! `Create{Model}Input`), so a migration that adds a column here breaks all
//! five at run time and nothing type-checks the breakage first.
//!
//! That is not hypothetical: migration `0043` (`is_admin`, ADR-0018) did
//! exactly this, and all five failed with `null value in column "is_admin"
//! … violates not-null constraint` — one of them while *expecting* a
//! different rejection, so it reported a CHECK constraint as missing when
//! the CHECK was fine. **A migration adding a column to `staff_members`
//! should `grep "INTO staff_members"` before assuming `Staff::create` is the
//! only writer.**
//!
//! Helper functions here return `anyhow::Result` and propagate with `?`
//! rather than `.expect`/`.unwrap`, matching the workspace lint policy:
//! `expect_used`/`unwrap_used`/`panic` are only exempted *inside* a
//! `#[test]`-attributed function body (`clippy.toml`), not in a plain helper
//! a test happens to call.

use anyhow::Context;
use sqlx::{PgPool, Row};
use testcontainers::ContainerAsync;
use testcontainers_modules::postgres::Postgres as PostgresImage;
use uuid::Uuid;

/// Starts a fresh, migrated Postgres 16 container and returns a pool bound to
/// it. The returned container guard must be kept alive for as long as the
/// pool is used — dropping it stops the container.
///
/// The container itself comes from
/// `vpay_testkit::containers::start_postgres_with_retry`, which is where the
/// pinned tag and the host-port-collision retry are documented.
async fn migrated_postgres() -> anyhow::Result<(ContainerAsync<PostgresImage>, PgPool)> {
    let (container, pool, _url) = migrated_postgres_with_url().await?;
    Ok((container, pool))
}

/// The same container, additionally handing back the connection string it is
/// reachable on.
///
/// This exists because one test in this file drives a tool that is not linked
/// into the process — `cratestack migrate baseline` is a separate binary and
/// takes a `--database-url` — and building a second URL from the container
/// guard at that call site would be a second spelling of the credentials this
/// helper already chose. `migrated_postgres` delegates here rather than the
/// other way round so there is exactly one place that starts a container and
/// runs `backends/migrations` against it.
async fn migrated_postgres_with_url()
-> anyhow::Result<(ContainerAsync<PostgresImage>, PgPool, String)> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts (it is cached locally on this machine)")?;

    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");

    let pool = PgPool::connect(&url)
        .await
        .context("connects to the freshly started container")?;

    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .context("every migration under backends/migrations applies cleanly")?;

    Ok((container, pool, url))
}

/// Inserts the two reference currencies vpay_core::Currency models (XAF, EUR)
/// — see backends/crates/vpay-core/src/money.rs.
async fn seed_currencies(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO currencies (code, exponent) VALUES ('XAF', 0), ('EUR', 2)")
        .execute(pool)
        .await
        .context("seeding currencies")?;
    Ok(())
}

/// Inserts the two real adapters' declared `Capabilities`, verbatim from
/// backends/crates/vpay-adapter-mtn-momo/src/lib.rs and
/// backends/crates/vpay-adapter-orange-money/src/lib.rs, so FK-dependent
/// fixtures below have a coherent `providers` row to point at.
async fn seed_providers(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::query(
        // All EIGHT columns, including `enabled`, since migration 0033: the
        // five capability booleans have no column default any more, so a
        // statement that omits one is a `23502` rather than a row with an
        // invented capability. See that migration's operator note and
        // `a_hand_written_provider_insert_must_now_name_every_capability_column`.
        "INSERT INTO providers \
            (code, display_name, flow, supports_refunds, supports_partial_refunds, delivers_callbacks, requires_ip_allowlist, enabled) \
         VALUES \
            ('mtn_momo', 'MTN MoMo', 'push', true, true, true, true, true), \
            ('orange_money', 'Orange Money', 'redirect', false, false, true, false, true)",
    )
    .execute(pool)
    .await
    .context("seeding providers")?;
    Ok(())
}

async fn insert_payment_intent(
    pool: &PgPool,
    id: &str,
    amount: i64,
    amount_refunded: i64,
    amount_refund_pending: i64,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    sqlx::query(
        // `client_secret_suffix` is NOT NULL as of migration 0026 and has no
        // default, deliberately (see that file): a writer that can omit it is
        // a writer that can create an intent no browser can ever address. It
        // is spelled here as a literal rather than through
        // `vpay_core::ids::client_secret_suffix` because this suite's subject
        // is what *the database* enforces — the constraint under test in each
        // case below is a different one, and a generated value would make
        // these inserts depend on a Rust function agreeing with a CHECK.
        "INSERT INTO payment_intents \
            (id, merchant_id, livemode, amount, amount_refunded, amount_refund_pending, currency_code, status, payment_method_types, client_secret_suffix) \
         VALUES ($1, 'merchant_1', false, $2, $3, $4, 'XAF', 'requires_payment_method', '[]'::jsonb, \
                 replace(gen_random_uuid()::text, '-', ''))",
    )
    .bind(id)
    .bind(amount)
    .bind(amount_refunded)
    .bind(amount_refund_pending)
    .execute(pool)
    .await
}

async fn insert_charge(
    pool: &PgPool,
    id: &str,
    payment_intent_id: &str,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    sqlx::query(
        "INSERT INTO charges \
            (id, payment_intent_id, provider_code, provider_account_id, provider_reference_id, state, amount, currency_code) \
         VALUES ($1, $2, 'mtn_momo', 'default', $3, 'submitting', 5000, 'XAF')",
    )
    .bind(id)
    .bind(payment_intent_id)
    .bind(Uuid::new_v4())
    .execute(pool)
    .await
}

/// MVP requirement #1 (docs/status.md): the schema must migrate cleanly on an
/// empty database. This also exercises every `CREATE TYPE`/`CREATE
/// TABLE`/`CREATE INDEX`/`CHECK` statement in `backends/migrations` at once —
/// a syntax error anywhere in the migration files fails this test.
#[tokio::test]
async fn schema_migrates_cleanly_on_an_empty_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    // The migrator's own bookkeeping table is the simplest proof every
    // migration was recorded as applied, not merely that `.run()` returned
    // `Ok` without actually running anything.
    let applied: i64 = sqlx::query("SELECT COUNT(*) AS n FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .context("querying sqlx's own migration bookkeeping table")?
        .get("n");
    assert_eq!(
        applied, 64,
        "all sixty-four migration files under backends/migrations should be recorded as applied \
         (0001-0008 plus 0009 drop merchant_api_keys, 0010 reshape oauth_signing_keys, \
         0011 oauth_client_assertion_jtis, 0012 disabled_clients, \
         0013 add-authkestra-op-0-7-columns, Step 2's 0014 payment-intent API fields, \
         0015 idempotency_keys, 0016 provider_requests, 0017 refunds, 0018 events, \
         Step 3's 0019 charges.return_url and 0020 provider_requests.status_code comment, \
         Step 4's 0021 jobs + charges.provider_txn_id, \
         and Step 5's 0022 webhook_deliveries + the reopened jobs.kind_is_known, \
         0023 jobs.kind_is_known reopened again for scan_deliveries, \
         0024 events.fanout_attempts + the 'failed' fanout_state, \
         Step 5b's 0025 idempotency_keys.response_retry, the column that lets a \
         replayed response re-emit the stripe-should-retry the original carried, \
         Step 5c's 0026 payment_intents.client_secret_suffix, the payer credential \
         /v1/browser authenticates with, and Step 8's 0027 \
         charges_provider_reference_idx, which keeps the unauthenticated \
         POST /provider/{{code}}/callback lookup off a sequential scan, \
         Step 9's 0028 checkout_sessions, the hosted/embedded checkout \
         object with its two payer credentials and the partial unique index \
         that is what actually enforces one open session per intent, \
         0029 the checkout.session.expired event type, \
         0030 checkout_sessions_intent_seq_idx, which keeps the confirm \
         path's find_latest_by_intent off a sequential scan for the same \
         reason 0027 keeps the rail callback off one, \
         and issue #46's 0031 refunds.fee, the nullable column behind the \
         refund object's tenth field — nullable so that 'the rail reported \
         no fee' stays distinguishable from 'the movement was free', \
         and 0032, which brings `currencies` and `providers` into the shape \
         schemas/vpay.cstack projects: exponent INT -> BIGINT, the two \
         hand-named currencies CHECKs renamed to the generator's \
         <table>_<column>_<validator>_check spelling, and the FIRST of \
         vpay's seven native enums -- providers.flow -- converted to TEXT \
         plus providers_flow_enum_check, because CrateStack's generated \
         row decoders read an enum column with try_get::<String>() and a \
         native enum column therefore fails to decode on every read, \
         and 0033, which drops the column DEFAULTs on providers' five \
         capability booleans so that CrateStack's generated upsert input \
         can carry them -- the maintainer's D7, 2026-09-06, \
         and S4a's 0034, which creates `customers` -- the first vpay table \
         born with a schemas/vpay.cstack model, so no column CrateStack \
         writes carries a DB DEFAULT and 0033's problem cannot recur -- \
         makes payment_intents.customer real with a NO ACTION foreign key \
         on it and on checkout_sessions, and reopens the events and jobs \
         vocabularies for customer.deleted and sweep_idle_customers, \
         and ADR-0017's 0035, which creates staff_members, staff_sessions \
         and oauth_authorization_codes -- the three tables that turn \
         /dash/v1 from a resource server with no issuer into a surface a \
         human can sign in to, all three born with a schemas/vpay.cstack \
         model and shaped so that EVERY repository method runs through \
         CrateStack: no jsonb, no bytea, no native enum, no DEFAULT on any \
         column a writer names, and no seq cursor, \
         and S5's 0037, which converts the LAST FOUR of vpay's native enums \
         that sit on a money table -- intent_status, charge_state, \
         refund_status and the failure_code shared by three columns across \
         three tables -- to TEXT plus a <table>_<column>_enum_check, for \
         0032's reason: CrateStack's generated row decoders read an enum \
         column with try_get::<String>(), so a native enum column fails to \
         decode on every read and no query on payment_intents, charges or \
         refunds could ever have moved. It drops charges_live_idx and \
         rebuilds it unchanged, because Postgres refuses to alter a column \
         a PARTIAL index predicate depends on; it drops no column DEFAULT \
         and renames no hand-written CHECK, and 0037's own header says why \
         for each. account_kind and direction, on the ledger tables, are \
         the two native enums left, \
         and issue #79's 0038, which creates rate_limit_windows -- the \
         fixed-window attempt counters the staff sign-in limiter spends \
         from, moved out of one process's memory so that every replica \
         shares one budget. Born with a schemas/vpay.cstack model like every \
         table since 0034, and the first whose model carries NO @@allow arm \
         on purpose: the count is one INSERT ... ON CONFLICT DO UPDATE ... \
         RETURNING attempts, because the increment is an expression over the \
         row's own column and a generated Update input carries values, \
         and issue #66's 0039, which reopens the events vocabulary for \
         customer.created and customer.updated in the same change that \
         writes them -- 0034 declined to add these two labels for exactly \
         the reason 0023 states, that a value in a closed vocabulary no \
         code can produce is what the mechanism exists to prevent, and \
         POST /v1/customers and POST /v1/customers/{{id}} are transactional \
         from this commit, \
         and issue #88's 0040, which adds staff_sessions.access_token_expires_at \
         -- the column that lets the dashboard replace its /dash/v1 token \
         BEFORE the token expires rather than after a read has failed on it. \
         It clears every access_token already stored rather than inventing an \
         expiry for one, which costs nobody a sign-out: a session with no \
         token is the state every session is in between the second factor and \
         the first render, and the next render mints one. The paired CHECK is \
         added AFTER that UPDATE, because it is validated against every \
         existing row and a token with no expiry is exactly the row it \
         refuses, \
         and issue #91's 0042 invoices.amount_refunded, the gross counter a \
         refund against a paid invoice moves (D5) -- with no DEFAULT, so \
         every writer of the table names it, and with the over-refund guard \
         refunded_at_most_paid, which is what makes the refund settlement \
         transaction fail closed, \
         and issues #67/#68/#96's 0041, which gives customers the six \
         address columns and the anonymized_at that makes \
         DELETE /v1/customers/{{id}} a complete erasure of the payer: a \
         customer with payment history cannot be row-deleted (the FKs are \
         NO ACTION, deliberately) and is anonymised instead, with every \
         identifier column replaced by the literal [redacted] -- which \
         anonymized_customers_carry_the_marker refuses to let the row lie \
         about. The numbering is dense again: 0041 was taken by this branch \
         while 0040 and 0042 were in flight, and all three are in this tree \
         now, so files and numbers agree at forty-two, and ADR-0018's 0043 \
         staff_members.is_admin, the cross-tenant read grant -- a BOOLEAN \
         NOT NULL backfilled to false for every row that predates the \
         concept of an admin, with the DEFAULT dropped in the very next \
         statement so that every writer names it, which is 0035's rule for \
         this table and the reason five hand-written INSERTs in this file \
         had to grow the column too, and ADR-0019's 0044, which creates \
         `credentials` and takes five columns off staff_members: \
         password_hash, password_change_required, totp_secret, \
         totp_enrolled_at and last_totp_step were credentials whose NAMES \
         hardcoded exactly two authentication methods, and they are rows \
         now, generic over kind today and over subject tomorrow. One file \
         and therefore ONE TRANSACTION, so the create, the byte-for-byte \
         backfill of every live row's material, and the drop happen with \
         no instant at which anybody cannot sign in. Eight kinds are \
         declared and two are implemented; `material` is nullable because \
         a federated identity is NOT a secret -- an oidc row holds (iss, \
         sub), which is public -- and a per-kind CHECK is what keeps that \
         nullability from being a hole, \
         and RFC-0003 section 4's 0045, which gives ledger_entries the \
         merchant dimension `vpay_ledger::AccountKind` grew in the same \
         commit. This is the SECOND HALF of a change, not a schema patch: \
         0005's own GAP note refused a merchant_id column precisely because \
         the Rust type had no field behind it, and `AccountKind:: \
         MerchantPayable {{ merchant_id }}` is that field. The column is \
         NULLABLE because two of the three accounts -- payer_clearing and \
         platform_fee_revenue -- are vpay's own and pooled across every \
         tenant, and what stops the nullability being a hole is \
         ledger_entries_merchant_id_iff_merchant_payable, a MULTI-COLUMN \
         CHECK the drift report cannot see in either direction, which is \
         why a_merchant_payable_entry_must_name_its_merchant and \
         a_pooled_account_entry_must_not_name_a_merchant below write both \
         rows it refuses, \
         and RFC-0003 section 3's 0046, which bounds the two caller-supplied \
         ledger ids -- `CHECK (char_length(id) BETWEEN 1 AND 64)` on \
         ledger_transactions and ledger_entries, the only caller-named id \
         columns in this schema that had none. It closes the gap 0045's own \
         header named and left open, in the commit that closes the other \
         half of it: vpay_core::ids now mints `lt_...`, and \
         vpay_db::settlement's two posting call sites -- the first code in \
         this repository's history to write the ledger from a shipping path \
         -- take their transaction id from that minter, \
         and RFC-0003 section 5's 0047, a comment-only migration on 0020's \
         precedent that corrects two shipped COMMENT ON statements: 0017's \
         COMMENT ON TABLE refunds, which said nothing writes or reads the \
         table, and 0042's COMMENT ON COLUMN invoices.amount_refunded, which \
         said `ProviderAdapter::refund` is NotImplemented on MTN and \
         Unsupported on Orange. Both had gone false on 2026-09-15, on two \
         branches and in opposite directions: mtn_momo::refund became MTN's \
         Disbursements transfer call and orange_money::refund became a \
         NotImplemented token, while vpay_db::Refunds::create started \
         inserting the row and apply_refund_succeeded / apply_refund_failed \
         started maintaining the intent's counters. It changes no data, no \
         column and no constraint, and it is 0047 rather than 0046 because \
         0046_ledger-id-length.sql had already taken that number -- it had \
         never been applied anywhere, so renumbering it and rehashing its \
         MANIFEST.sha256 line is what the immutability rule permits, since \
         that rule protects APPLIED migrations. THIS COUNT IS THE TRIPWIRE \
         FOR EXACTLY THAT COLLISION: two branches each numbering a migration \
         0046 conflicted in no file, and this assertion is what noticed, \
         and RFC-0003 section 2's 0048, a second comment-only migration on \
         the same precedent, added by review on 2026-09-16 when the four \
         /v1 refund routes landed. Three shipped COMMENTs went false with \
         them: 0047's own COMMENT ON TABLE refunds and COMMENT ON COLUMN \
         invoices.amount_refunded, both of which said POST /v1/refunds is \
         routed nowhere so no merchant request can create a row, and 0039's \
         COMMENT ON COLUMN events.type, which said eleven of the fifteen \
         event types have a writer and named the two charge.refund types \
         among the four that do not -- vpay_api::v1::refunds is the first \
         writer of both, so it is thirteen. It changes no data, no column \
         and no constraint, and it deliberately does NOT weaken what those \
         COMMENTs say about money: no rail has ever returned money and \
         nothing settles a pending refund, which is why \
         invoices.amount_refunded is still 0 in every deployment -- the \
         route being mounted changed the reason that column has no \
         reachable writer, not the fact, \
         and RFC-0004 section 6's 0049, manual (out-of-band) payments: \
         invoices.paid_out_of_band, backfilled false with the DEFAULT dropped \
         in the next statement (0042's device), and the manual_payments table, \
         one row per invoice, with three multi-column CHECKs on invoices -- \
         paid_out_of_band_means_paid, paid_names_how and \
         paid_out_of_band_is_never_refunded -- and received_before_recorded \
         on manual_payments. It posts nothing to any ledger: the row is a \
         merchant's statement no rail witnessed, and ADR-0030's 0050, \
         staff_sso_attempts: an SSO sign-in in flight, one row from the \
         moment a staff member presses the SSO button until the identity \
         provider sends the browser back, holding the SHA-256 of the state \
         and the nonce and the AEAD-sealed PKCE verifier. It is not a \
         staff_sessions row because staff_sessions.staff_id is NOT NULL and a \
         first sign-in has no staff member yet; it is consumed by DELETE so \
         single use is the row count, and RFC-0013's 0051, which reopens \
         jobs.kind_is_known for ensure_callbacks -- the singleton that keeps \
         one vpay-created callback endpoint registered with each rail account \
         that registers its URL, in the commit that adds its handler, and \
         ADR-0032's 0052, which reopens provider_requests.operation_is_known \
         for prepare -- a two-step rail's first call, recorded under its own \
         operation so that the absence of a submit row stays proof that no \
         payer was prompted, and ADR-0029's \
         0053, which adds charges.method_type (the payment-method type the payer \
         chose, ADR-0029 D6) and creates routing_decisions, the router's scored \
         decision for each routed charge, written in the transaction that \
         opens it (D10), and 0054, which copies the charge's rail and type \
         onto payment_intents.charge_rail and charge_method_type -- what /v1 \
         renders as payment_method_details, D10 as amended on 2026-10-24. and VP-6a's 0056, console_keys: a person's registered console signing key, the 30-day life as a CHECK, with the three sign-in tables and the password and TOTP rows dropped in the same step, and 0057, console_keys_thumbprint_prefix_idx, a text_pattern_ops index on console_keys.thumbprint (partial on revoked_at IS NULL) that the signed transport's per-request lookup by COSE kid can use under any collation, and VPA-2's 0058, which creates staff_sessions, oauth_authorization_codes and staff_sso_attempts again, empty and exactly as 0035, 0040 and 0050 shipped them, and drops credentials_password_and_totp_are_retired so a password or a TOTP seed may be stored (owner ruling R5: authentication methods are deployment configuration), and VP-3's 0055, envelope_nonces: the replay cache of the signed /v1 transport, one row per accepted (kid, cti) with the instant its window closes, claimed by one INSERT ... ON CONFLICT DO UPDATE ... WHERE expired ... RETURNING so that two replicas opening the same captured request are serialised by the row lock., and issue #96's 0059, which adds requires_review to charges_state_enum_check: a charge the rail reported paid after its intent was canceled, parked by the settlement for an operator instead of rolled back, and deliberately absent from charges_live_idx so nothing polls it again, and #56's 0060, audit_events: the append-only generic audit journal (ADR-0020 §3, provisional RFC-0002 D7), plus the 'lookup:merchant_key' scope that extends rate_limit_windows_scope_is_known, and PR #396's 0061, which adds rate_limit_windows.window_expires_at so the count sweep removes each row under its own window rather than the caller's, and #79's 0062, which backfills charges.payer_ref_masked from each normalised payer_ref and adds payer_ref_masked_derives_from_payer_ref so a mask is absent or exactly the mask of its row's number, and issue #152's 0063, which turns the console-key life CHECK into an upper bound (console_keys_lives_at_most_thirty_days) and widens the audit_events vocabulary so a break-glass pair/revoke is journalled with an operator actor.) \
         and 0064, which adds charges.provider_account_id (RFC-0009 Phase A2): \
         backfilled to `default`, then its column DEFAULT is dropped so every \
         INSERT names it"
    );

    // And the tables they create are genuinely queryable. merchant_api_keys
    // is deliberately absent: 0009 drops it (the abandoned API-key design),
    // and if that DROP had silently failed this migration run itself would
    // have failed already, so there is nothing further to assert about its
    // absence here.
    for table in [
        "currencies",
        "providers",
        "payment_intents",
        "charges",
        "ledger_transactions",
        "ledger_entries",
        "authkestra.oauth_clients",
        "authkestra.oauth_codes",
        "authkestra.oauth_refresh_tokens",
        "authkestra.oauth_device_codes",
        // Migration 0013's own table. **Added 2026-09-05 by the review of the
        // branch that deleted `authkestra_op_smoke.rs`**: that file's
        // `sqlx_op_store_records_a_dpop_jti_once_against_migration_0013s_table`
        // was the only test in the repository that named this table, and it
        // went with the `SqlxOpStore` it drove. What it proved beyond
        // existence — that the store's `INSERT … ON CONFLICT` matches this
        // DDL — is genuinely gone with the store, and `docs/status.md` says
        // so; that the table 0013 creates is *there* is a claim worth keeping
        // checked, and is all that survives being checkable.
        "authkestra.oauth_dpop_jti",
        "oauth_signing_keys",
        "oauth_client_assertion_jtis",
        "disabled_clients",
        // Step 2's five. `refunds` and `events` have no reader or writer yet
        // (`docs/status.md`) — the schema landing ahead of the code is
        // deliberate, and listing them here is what keeps "the table exists"
        // from being an unchecked claim.
        "idempotency_keys",
        "provider_requests",
        "refunds",
        "events",
        // Step 9's. Unlike `refunds` and `events` above, this one has both a
        // reader and a writer from the day it landed
        // (`vpay_db::checkout_sessions`, `vpay_api::v1::checkout_sessions`),
        // so listing it here proves the table the code queries is the table
        // the migration creates.
        "checkout_sessions",
        // S4a's. Like `checkout_sessions` and unlike `refunds`/`events`, it
        // has both a reader and a writer from the day it landed
        // (`vpay_db::customers`, `vpay_api::v1::customers`).
        "customers",
    ] {
        // sqlx 0.9 (sqlx#3723) wants the injection audit written down. The
        // only interpolation is `table`, bound by the `for` above to one of
        // the string literals in that list — an identifier cannot be a bind
        // parameter, which is why this is a `format!` at all.
        sqlx::query(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}")))
            .fetch_one(&pool)
            .await
            .with_context(|| format!("table {table} should exist and be queryable"))?;
    }

    // Migration 0013's three *columns*, for the same reason as its table
    // above: `authkestra_op_smoke.rs` proved each of them by reading it back
    // through `SqlxOpStore`'s own SQL, and nothing has named them since that
    // file was deleted on 2026-09-05. `ALTER TABLE … ADD COLUMN` failing would
    // fail the migration run, so this is not about the DDL executing — it is
    // about a later migration dropping or renaming one of them without a test
    // anywhere going red, which is exactly the state 0013's header comment
    // says must not happen ("DO NOT EDIT THIS DDL INDEPENDENTLY OF THE PINNED
    // `authkestra-op` VERSION").
    for (table, column) in [
        ("oauth_refresh_tokens", "jkt"),
        ("oauth_clients", "token_endpoint_auth_method"),
        ("oauth_clients", "jwks"),
    ] {
        let present: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.columns \
             WHERE table_schema = 'authkestra' AND table_name = $1 AND column_name = $2)",
        )
        .bind(table)
        .bind(column)
        .fetch_one(&pool)
        .await
        .with_context(|| format!("looking up authkestra.{table}.{column}"))?;
        assert!(
            present,
            "authkestra.{table}.{column} is one of the three columns migration 0013 adds; \
             it is unread by any code path today, but dropping or renaming it is a schema \
             change nobody has decided to make"
        );
    }

    Ok(())
}

/// AGENTS.md: "One charge per intent, forever. Enforced by a plain unique
/// index." — `one_charge_per_intent` in
/// `backends/migrations/0004_create-charges.sql`.
#[tokio::test]
async fn one_charge_per_intent_is_enforced_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    insert_payment_intent(&pool, "pi_one_charge", 5_000, 0, 0)
        .await
        .context("seeding the payment intent")?;

    insert_charge(&pool, "ch_first", "pi_one_charge")
        .await
        .context("the first charge on this intent must succeed")?;

    let err = insert_charge(&pool, "ch_second", "pi_one_charge")
        .await
        .expect_err("a second charge on the same payment_intent_id must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("one_charge_per_intent"),
        "the rejection must come from the one_charge_per_intent unique index specifically, not some other constraint"
    );

    Ok(())
}

/// `Provider.supports_partial_refunds ⇒ Provider.supports_refunds`.
///
/// `schemas/vpay.cstack`'s GAP comment on `Provider` says CrateStack's grammar
/// cannot express this as a CHECK. Raw SQL can — see the
/// `partial_refunds_imply_refunds` constraint in
/// `backends/migrations/0002_create-providers.sql`. This test proves it
/// actually rejects an incoherent row, not merely that the SQL parses.
#[tokio::test]
async fn partial_refunds_without_refunds_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let err = sqlx::query(
        // Every column named, because migration 0033 left the five capability
        // booleans without a default: an omitted one would make this a
        // not-null violation and the assertion below would be about the
        // wrong refusal.
        "INSERT INTO providers \
            (code, display_name, flow, supports_refunds, supports_partial_refunds, \
             delivers_callbacks, requires_ip_allowlist, enabled) \
         VALUES ('incoherent_provider', 'Incoherent Provider', 'push', false, true, \
             false, false, true)",
    )
    .execute(&pool)
    .await
    .expect_err("supports_partial_refunds=true with supports_refunds=false must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("partial_refunds_imply_refunds"),
        "the rejection must come from the coherence CHECK specifically"
    );

    Ok(())
}

// --- migration 0034 (customers) --------------------------------------------

// --- migration 0035 (staff sign-in, ADR-0017) -------------------------------

/// **`staff_members_totp_is_paired` is gone, and what replaced it is
/// stronger.** The multi-column CHECKs on `credentials` fire against a real
/// Postgres.
///
/// # What dissolved, and why that is not a loss
///
/// Until migration 0044 this test pinned `staff_members_totp_is_paired` —
/// `(totp_secret IS NULL) = (totp_enrolled_at IS NULL)` — because "enrolled"
/// was **one fact spread over two columns** and a writer could leave a sealed
/// secret with no enrolment date, or claim an enrolment with no secret.
///
/// Under ADR-0019 enrolment is **the existence of a `totp` row**, and
/// `credentials.created_at` is when it happened. There is no second column for
/// the first to disagree with, so the CHECK has nothing left to be untrue
/// about. That is a constraint removed by making the state unrepresentable
/// rather than by deciding it did not matter, which is the only good reason to
/// remove one.
///
/// # What is pinned here instead
///
/// The three CHECKs migration 0044 declares that are **multi-column**, and
/// therefore invisible to `cratestack migrate baseline` in both directions.
/// `a_customer_with_no_name_email_or_phone_is_refused_by_the_database`'s
/// reason applies verbatim: **this is the only thing that can check them**,
/// because `the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount`
/// would not move by one if any of the three were deleted. That is measured,
/// not assumed — `EXPECTED_DRIFT_CHANGES`' own note records that `credentials`
/// contributes eight CHECK lines to the report and the migration declares
/// eleven.
///
/// The dangerous direction is the same one it always was, moved: a `password`
/// row with no `material` is a credential that **verifies against nothing**,
/// and a nullable `material` column is what would otherwise admit it. The
/// column has to be nullable, because a federated identity is not a secret and
/// an `oidc` row has no material at all — so the nullability is per-kind, and
/// this CHECK is the whole of "per-kind".
#[tokio::test]
async fn a_malformed_credential_is_refused_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query(
        "INSERT INTO staff_members (id, merchant_id, email, display_name, status, is_admin,
             created_at, updated_at)
         VALUES ('stf_shapes', 'merchant_a', 'shapes@example.test', 'Ada', 'active', false,
             now(), now())",
    )
    .execute(&pool)
    .await
    .context(
        "a staff member with NO CREDENTIAL AT ALL is a legal row, and must stay one: \
              just-in-time SSO provisioning makes one, and an invariant that every member has \
              a credential is exactly what ADR-0019 decision 7 forbids",
    )?;

    let insert = |id: &str,
                  kind: &str,
                  material: &str,
                  issuer: &str,
                  subject: &str,
                  counter: &str,
                  must_change: &str,
                  expires: &str| {
        let sql = format!(
            "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, subject, \
             counter, must_change, expires_at, created_at, updated_at) \
             VALUES ('cred_{id}', 'stf_shapes', '{kind}', {material}, {issuer}, {subject}, \
             {counter}, {must_change}, {expires}, now(), now())"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&pool)
    };

    for (id, kind, material, issuer, subject, counter, must_change, expires, constraint) in [
        // A secret-bearing kind with no secret: verifies against nothing.
        (
            "hollow",
            "password",
            "NULL",
            "NULL",
            "NULL",
            "0",
            "false",
            "NULL",
            "credentials_federated_carries_identity_and_no_material",
        ),
        // A federated credential carrying a secret: the confusion the whole
        // split exists to prevent.
        (
            "confused",
            "oidc",
            "'a-secret'",
            "'https://idp.example.test'",
            "'sub-1'",
            "0",
            "false",
            "NULL",
            "credentials_federated_carries_identity_and_no_material",
        ),
        // A federated credential naming nobody at no issuer.
        (
            "anonymous",
            "oidc",
            "NULL",
            "NULL",
            "NULL",
            "0",
            "false",
            "NULL",
            "credentials_federated_carries_identity_and_no_material",
        ),
        // A secret-bearing kind carrying an issuer: an issuer crammed into a
        // row that already has a hash is the "somebody puts the IdP in the
        // password_hash column" failure, one column over.
        (
            "smuggled",
            "password",
            "'a-hash'",
            "'https://idp.example.test'",
            "'sub-1'",
            "0",
            "false",
            "NULL",
            "credentials_federated_carries_identity_and_no_material",
        ),
        // A transient credential that never expires: a permanent bearer
        // credential sitting in an inbox.
        (
            "forever",
            "magic_link",
            "'a-link-digest'",
            "NULL",
            "NULL",
            "0",
            "false",
            "NULL",
            "credentials_transient_kinds_expire",
        ),
        // `must_change` on something that is not a password.
        (
            "mustchange",
            "webauthn",
            "'a-public-key'",
            "NULL",
            "NULL",
            "0",
            "true",
            "NULL",
            "credentials_only_a_password_may_require_change",
        ),
        // Two subject columns' worth of nothing. Single-column today and
        // multi-column the day `customer_id` lands; pinned here either way.
        (
            "subjectless",
            "password",
            "'a-hash'",
            "NULL",
            "NULL",
            "0",
            "false",
            "NULL",
            "credentials_has_exactly_one_subject",
        ),
        // A counter below the seed.
        (
            "negative",
            "totp",
            "'sealed'",
            "NULL",
            "NULL",
            "-1",
            "false",
            "NULL",
            "credentials_counter_is_not_negative",
        ),
        // A kind nobody declared.
        (
            "unknown",
            "saml",
            "'assertion'",
            "NULL",
            "NULL",
            "0",
            "false",
            "NULL",
            "credentials_kind_is_known",
        ),
    ] {
        // The subjectless case is the one that must NOT name a subject.
        let sql_id = id;
        let result = if id == "subjectless" {
            let sql = format!(
                "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, \
                 subject, counter, must_change, expires_at, created_at, updated_at) \
                 VALUES ('cred_{sql_id}', NULL, '{kind}', {material}, NULL, NULL, {counter}, \
                 {must_change}, {expires}, now(), now())"
            );
            sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&pool).await
        } else {
            insert(
                id,
                kind,
                material,
                issuer,
                subject,
                counter,
                must_change,
                expires,
            )
            .await
        };

        let err = result.expect_err(
            "this shape must be refused; a row the database accepts is a row some code path \
             will eventually read",
        );
        let db_err = err.as_database_error().expect("a database-level error");
        eprintln!("observed rejection: {db_err}");
        assert_eq!(
            db_err.constraint(),
            Some(constraint),
            "cred_{id} was refused, but by the wrong constraint — a case that passes for the \
             wrong reason is worse than one that fails"
        );
    }

    // --- and the shapes that ARE legal --------------------------------------
    //
    // Without these the CHECKs above could all be `FALSE` and this test would
    // still pass, which is the failure mode the old version of this test
    // guarded against with its "neither" case.
    insert(
        "ok_pw", "password", "'a-hash'", "NULL", "NULL", "0", "true", "NULL",
    )
    .await
    .context("an operator-issued password is a legal row")?;
    insert(
        "ok_totp", "totp", "'sealed'", "NULL", "NULL", "0", "false", "NULL",
    )
    .await
    .context("an enrolled second factor is a legal row")?;
    insert(
        "ok_oidc",
        "oidc",
        "NULL",
        "'https://accounts.google.com'",
        "'110169484474386276334'",
        "0",
        "false",
        "NULL",
    )
    .await
    .context("a federated link carries an identity and no secret, and is a legal row")?;
    insert(
        "ok_link",
        "magic_link",
        "'a-link-digest'",
        "NULL",
        "NULL",
        "0",
        "false",
        "now() + interval '10 minutes'",
    )
    .await
    .context("a transient credential WITH an expiry is a legal row")?;

    Ok(())
}

/// The two single-column CHECKs on `staff_members` that a *writer* could
/// break, asserted directly.
///
/// `staff_members_email_is_lower_case` is the important one and it is not
/// obviously a constraint at all. `Staff::find_by_email` is a plain
/// `email = $1` — no `lower(email)`, deliberately, because a functional
/// predicate would let a writer store a form the database and the reader
/// disagreed about. So a row written with a capital letter is an **account
/// that can never sign in**, and its failure has no diagnosis anywhere: the
/// login form says "sign-in failed" and the log says "no such staff account".
///
/// `staff_members_status_is_known` is the vocabulary `vpay_db::StaffStatus`
/// mirrors. A value outside it is `DbError::StaffStatusUnknown` rather than a
/// default, because the first variant is `Active` and a default would read a
/// row the database stopped constraining as *permitted to sign in*.
///
/// Both are single-column, so the drift report *does* see them — as `[safe]
/// … is not declared` lines, which say a constraint exists and nothing about
/// what it does. `EXPECTED_DRIFT_CHANGES` falling by one is not a signal a
/// reader can act on; this test is.
#[tokio::test]
async fn a_mixed_case_address_and_an_unknown_status_are_refused_by_the_database()
-> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let insert = |suffix: &str, email: &str, status: &str| {
        let sql = format!(
            "INSERT INTO staff_members (id, merchant_id, email, display_name, \
             status, is_admin, created_at, \
             updated_at) \
             VALUES ('stf_{suffix}', 'merchant_a', '{email}', 'Ada', \
             '{status}', false, now(), now())"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&pool)
    };

    for (suffix, email, status, constraint) in [
        (
            "mixedcase",
            "Ada@Example.Test",
            "active",
            "staff_members_email_is_lower_case",
        ),
        (
            "badstatus",
            "ada@example.test",
            "suspended",
            "staff_members_status_is_known",
        ),
    ] {
        let err = insert(suffix, email, status)
            .await
            .expect_err("the database refuses a writer that did not canonicalise");
        let db_err = err.as_database_error().expect("a database-level error");
        eprintln!("observed rejection: {db_err}");
        assert_eq!(db_err.constraint(), Some(constraint));
    }

    // The canonical form of both, so the assertions above are about the
    // values and not about the statement.
    insert("good", "ada@example.test", "active")
        .await
        .context("a lower-cased address with a known status is a legal row")?;
    insert("disabled", "grace@example.test", "disabled")
        .await
        .context("`disabled` is the other half of the vocabulary")?;

    Ok(())
}

/// `staff_sessions` and `oauth_authorization_codes` cascade from the rows they
/// belong to, which is what makes signing out kill a code in flight.
///
/// Two foreign keys and one behaviour. `oauth_authorization_codes.session_id`
/// is `ON DELETE CASCADE` onto `staff_sessions`, so
/// `POST /dash/v1/staff/logout` — one `DELETE` — also removes any code that
/// session issued and has not exchanged. Without it, a sign-out during a login
/// race would leave a code that could still be exchanged for a token.
///
/// The FK itself is single-column and the drift report sees it; what it does
/// **not** see is `ON DELETE CASCADE`, which is the half this asserts.
#[tokio::test]
async fn signing_out_cascades_onto_a_code_in_flight() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query(
        "INSERT INTO staff_members (id, merchant_id, email, display_name, \
         status, is_admin, created_at, updated_at) \
         VALUES ('stf_cascade', 'merchant_a', 'cascade@example.test', 'Ada', \
         'active', false, now(), now())",
    )
    .execute(&pool)
    .await
    .context("seeding a staff member")?;

    let session = "a".repeat(64);
    sqlx::query(
        "INSERT INTO staff_sessions (id, staff_id, state, created_at, expires_at, last_seen_at) \
         VALUES ($1, 'stf_cascade', 'authenticated', now(), now() + interval '12 hours', now())",
    )
    .bind(&session)
    .execute(&pool)
    .await
    .context("seeding a session")?;

    sqlx::query(
        "INSERT INTO oauth_authorization_codes (code_hash, client_id, staff_id, session_id, \
         merchant_id, scope, code_challenge, code_challenge_method, redirect_uri, created_at, \
         expires_at) \
         VALUES ($1, 'vpay-dashboard', 'stf_cascade', $2, 'merchant_a', 'dashboard:read', \
         'challenge', 'S256', 'https://dash.example.test/cb', now(), now() + interval '60 seconds')",
    )
    .bind("b".repeat(64))
    .bind(&session)
    .execute(&pool)
    .await
    .context("seeding a code in flight")?;

    let deleted = sqlx::query("DELETE FROM staff_sessions WHERE id = $1")
        .bind(&session)
        .execute(&pool)
        .await
        .context("signing out")?;
    assert_eq!(deleted.rows_affected(), 1);

    let codes: i64 = sqlx::query("SELECT COUNT(*) AS n FROM oauth_authorization_codes")
        .fetch_one(&pool)
        .await
        .context("counting codes")?
        .get("n");
    assert_eq!(
        codes, 0,
        "signing out must take an unexchanged code with it, or a sign-out during a login race \
         leaves a code that can still be exchanged for a token"
    );

    Ok(())
}

/// `staff_sessions_token_expiry_is_paired` fires against a real Postgres
/// (migration 0040, issue #88 item 1).
///
/// **The only thing that can check it**, for
/// `a_half_enrolled_staff_member_is_refused_by_the_database`'s reason: the
/// constraint is multi-column, `cratestack migrate baseline` skips every
/// multi-column CHECK in both directions, and
/// `the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount` would
/// therefore not move by one if it were deleted.
///
/// What it says is that a `/dash/v1` token and the instant it dies are one
/// fact. Both directions matter and the first is the dangerous one:
///
/// * a **token with no expiry** is what the dashboard reads as "I cannot tell
///   when this dies". `gate.ts` fails closed on it and re-mints on every
///   render — a credential operation per page view — which is a bug that
///   presents as latency rather than as an error;
/// * an **expiry with no token** would have the session read publish a date
///   for a credential that is not there.
///
/// And a row with **neither** is legal, which is what every session looks like
/// between the second factor and its first render.
#[tokio::test]
async fn a_session_token_without_its_expiry_is_refused_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query(
        "INSERT INTO staff_members (id, merchant_id, email, display_name, \
         status, is_admin, created_at, updated_at) \
         VALUES ('stf_expiry', 'merchant_a', 'expiry@example.test', 'Ada', \
         'active', false, now(), now())",
    )
    .execute(&pool)
    .await
    .context("seeding a staff member")?;

    let insert = |suffix: char, columns: &str, values: &str| {
        let sql = format!(
            "INSERT INTO staff_sessions (id, staff_id, state, created_at, expires_at, \
             last_seen_at{columns}) \
             VALUES ('{}', 'stf_expiry', 'authenticated', now(), now() + interval '12 hours', \
             now(){values})",
            suffix.to_string().repeat(64)
        );
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&pool)
    };

    for (suffix, columns, values) in [
        ('a', ", access_token", ", 'header.payload.sig'"),
        (
            'b',
            ", access_token_expires_at",
            ", now() + interval '900 seconds'",
        ),
    ] {
        let err = insert(suffix, columns, values)
            .await
            .expect_err("half a token is not a token");
        let db_err = err.as_database_error().expect("a database-level error");
        eprintln!("observed rejection: {db_err}");
        assert_eq!(
            db_err.constraint(),
            Some("staff_sessions_token_expiry_is_paired"),
            "the rejection must come from the coherence CHECK specifically"
        );
    }

    // Neither: every session between the second factor and its first render.
    insert('c', "", "")
        .await
        .context("a session with no token yet is the ordinary case")?;
    // Both: what the code exchange writes, in one statement.
    insert(
        'd',
        ", access_token, access_token_expires_at",
        ", 'header.payload.sig', now() + interval '900 seconds'",
    )
    .await
    .context("a token and its expiry together is the other legal row")?;

    Ok(())
}

/// The PKCE method column admits `S256` and nothing else.
///
/// `default_handle_authorization_code` refuses a stored code whose method is
/// not `S256` with `server_error`, so a row carrying `plain` is a row that can
/// only ever produce a 500 — and `plain` is what OAuth 2.1 §7.5.2 forbids. The
/// CHECK is what stops a writer other than `/authorize` creating one.
#[tokio::test]
async fn an_authorization_code_with_a_plain_pkce_method_is_refused_by_the_database()
-> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query(
        "INSERT INTO staff_members (id, merchant_id, email, display_name, \
         status, is_admin, created_at, updated_at) \
         VALUES ('stf_plain', 'merchant_a', 'plain@example.test', 'Ada', \
         'active', false, now(), now())",
    )
    .execute(&pool)
    .await?;
    let session = "c".repeat(64);
    sqlx::query(
        "INSERT INTO staff_sessions (id, staff_id, state, created_at, expires_at, last_seen_at) \
         VALUES ($1, 'stf_plain', 'authenticated', now(), now() + interval '12 hours', now())",
    )
    .bind(&session)
    .execute(&pool)
    .await?;

    let err = sqlx::query(
        "INSERT INTO oauth_authorization_codes (code_hash, client_id, staff_id, session_id, \
         merchant_id, scope, code_challenge, code_challenge_method, redirect_uri, created_at, \
         expires_at) \
         VALUES ($1, 'vpay-dashboard', 'stf_plain', $2, 'merchant_a', 'dashboard:read', \
         'challenge', 'plain', 'https://dash.example.test/cb', now(), now())",
    )
    .bind("d".repeat(64))
    .bind(&session)
    .execute(&pool)
    .await
    .expect_err("`plain` is what OAuth 2.1 forbids");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("oauth_authorization_codes_method_is_s256")
    );
    Ok(())
}

/// `at_least_one_identifier` fires against a real Postgres.
///
/// **This is the only thing that can check it.** The constraint is
/// multi-column, and `cratestack migrate baseline` skips every multi-column
/// CHECK in both directions
/// (`introspect/postgres/constraints.rs:62`, `array_length(c.conkey, 1) = 1`),
/// so `the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount`
/// would not move by one if this constraint were deleted — measured for the
/// other ten multi-column CHECKs in the same file, and true of this one by
/// the same mechanism. `vpay_api::v1::customers` refuses the same request with
/// a `400` naming all three parameters, but that is the API's rule, and a
/// second writer (a backfill, a repair script, a future handler) reaches this
/// table without passing through it.
///
/// The two halves are both load-bearing. The first is the refusal; the second
/// is that the constraint is not simply refusing *everything* — a phone-only
/// customer is legal, which is the maintainer's decision of 2026-09-05 and the
/// direction a "require all three" CHECK would break silently.
#[tokio::test]
async fn a_customer_with_no_name_email_or_phone_is_refused_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let err = sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, metadata, last_used_at) \
         VALUES ('cus_nobody0000000000000000', 'merchant_a', false, '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .expect_err("a customer with no name, email or phone names nobody");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("at_least_one_identifier"),
        "the rejection must come from the one-of CHECK specifically, not from a NOT NULL"
    );

    // The other direction, and the one that makes the assertion above mean
    // something: a customer whose *only* identifier is a phone number is
    // accepted. The maintainer's decision of 2026-09-05, at the database.
    sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, metadata, last_used_at) \
         VALUES ('cus_phoneonly000000000000', 'merchant_a', false, '237600000200', \
                 '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .context("a phone-only customer is a complete customer")?;

    Ok(())
}

/// A row that says the payer was erased may not still hold one of their
/// identifiers — `anonymized_customers_carry_the_marker`, against a real
/// Postgres.
///
/// **This is the only thing that can check it**, for
/// `a_customer_with_no_name_email_or_phone_is_refused_by_the_database`'s
/// reason: the constraint is multi-column and the drift report skips every
/// multi-column CHECK in both directions, so deleting it moves
/// `EXPECTED_DRIFT_CHANGES` by exactly zero.
///
/// # What it is for, and why the marker is written even where nothing was
///
/// `vpay_db::customers`' erasure is one `UPDATE` assigning nine columns from
/// one bind. The failure that matters is not that it fails — it is that it
/// *misses* a column: a tenth identifier added to `customers` later, a
/// hand-edited `SET` list, a merge that drops one assignment. Every one of
/// those leaves a row claiming a payer was erased while still holding a piece
/// of them, and nothing in Rust would object. This CHECK is what refuses it.
///
/// The loop below is the assertion: it takes a fully-marked, legal row and
/// un-marks **one column at a time**, asserting each of the nine is refused.
/// A CHECK that named eight columns would pass a `contains` and fail exactly
/// one iteration of this.
///
/// # Eleven columns, and two of them are held back the other way round
///
/// The nine text identifiers carry the marker. The two coordinate columns
/// (`address_latitude_microdeg`, `address_longitude_microdeg`, 2026-09-11)
/// carry **NULL**: they are `BIGINT`, and there is no integer that is not a
/// possible place, so a marker value would be a coordinate. For those two the
/// held-back state is therefore an in-range *value* rather than a NULL, and
/// the loop below is two loops for that reason rather than one with a special
/// case.
///
/// Each is held back **alone**, with the other coordinate NULL, which is only
/// attributable because `address_coordinates_are_both_or_neither` carries the
/// `anonymized_at IS NOT NULL` disjunct the two shape CHECKs carry: without
/// it Postgres would report the pair rule for this row and the marker CHECK's
/// coverage of the coordinate would be untestable one column at a time.
/// Dropping either coordinate conjunct from the marker CHECK fails exactly
/// one iteration here.
///
/// # Each text column is held back TWICE, and the second way is the one that got in
///
/// First as another value (`'Ada Ngo'`), then as `NULL` — and until
/// 2026-09-11 the second was not tried and the constraint did not refuse it.
/// A CHECK is violated only when its expression evaluates to FALSE, and
/// `name = '[redacted]'` over a NULL `name` is NULL, which passes. So the
/// `=` spelling of this constraint accepted an `anonymized_at` row with a
/// NULL identifier column: exactly the state a missed assignment produces
/// first, because the columns an erasure most easily misses are the ones the
/// payer never filled in. `0041` now spells it `IS NOT DISTINCT FROM`.
/// Reverting that spelling fails the NULL half of this loop and nothing
/// else.
///
/// The literal is `vpay_db::REDACTED` and not a string spelled here, so this
/// is also the proof that the Rust constant and the migration agree —
/// `the_redaction_marker_is_the_one_the_migration_enforces` in `vpay-db`
/// checks the same pair in milliseconds and against the migration's *text*;
/// this one checks it against a running database.
#[tokio::test]
async fn an_anonymised_customer_carries_the_marker_in_every_identifier_column() -> anyhow::Result<()>
{
    let (_container, pool) = migrated_postgres().await?;

    const IDENTIFIERS: [&str; 9] = [
        "name",
        "email",
        "phone",
        "address_line1",
        "address_line2",
        "address_city",
        "address_state",
        "address_postal_code",
        "address_country",
    ];

    // The other two identifier columns of the same CHECK, and the in-range
    // value each is held back as. A REAL place (Douala, 4.061 N / 9.786 E) so
    // that neither `address_latitude_microdeg_range` nor
    // `address_longitude_microdeg_range` can be the constraint that fires —
    // the assertion below is about the marker CHECK specifically, and a value
    // outside the axis would let this pass for the wrong reason.
    const COORDINATES: [(&str, &str); 2] = [
        ("address_latitude_microdeg", "4061000"),
        ("address_longitude_microdeg", "9786000"),
    ];

    let marker = vpay_db::REDACTED;

    // The legal shape first. Without this the loop below would pass against a
    // table that refused every anonymised row for some other reason — a NOT
    // NULL, a length bound — and would be asserting nothing about this CHECK.
    let columns = IDENTIFIERS.join(", ");
    let values = IDENTIFIERS
        .iter()
        .map(|_| format!("'{marker}'"))
        .collect::<Vec<_>>()
        .join(", ");
    // `AssertSqlSafe`: every interpolation above is a literal from
    // `IDENTIFIERS` or `vpay_db::REDACTED`, both of which are constants in
    // this file's own crate graph. Nothing here is a value from anywhere else.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO customers (id, merchant_id, livemode, metadata, last_used_at, \
         anonymized_at, {columns}) \
         VALUES ('cus_erased00000000000000', 'merchant_a', false, '{{}}'::jsonb, now(), \
         now(), {values})"
    )))
    .execute(&pool)
    .await
    .context("a fully marked anonymised customer is the shape the erasure writes")?;

    // The two ways one column can be left out of an erasure. `'Ada Ngo'` is
    // the payer's value surviving; `NULL` is the assignment simply not
    // happening on a column the payer never filled in — which is the more
    // likely of the two and the one the `=` spelling of this CHECK admitted.
    for held_back_as in ["'Ada Ngo'", "NULL"] {
        for held_back in IDENTIFIERS {
            // One column left un-marked; the other eight marked. This is a
            // partially-completed erasure, and it is what the CHECK exists to
            // make unrepresentable.
            let values = IDENTIFIERS
                .iter()
                .map(|column| {
                    if *column == held_back {
                        held_back_as.to_owned()
                    } else {
                        format!("'{marker}'")
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");

            let outcome = sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO customers (id, merchant_id, livemode, metadata, last_used_at, \
                 anonymized_at, {columns}) \
                 VALUES ('cus_partial000000000000', 'merchant_a', false, '{{}}'::jsonb, now(), \
                 now(), {values})"
            )))
            .execute(&pool)
            .await;

            let Err(error) = outcome else {
                panic!(
                    "`{held_back}` survived an anonymisation as {held_back_as} and Postgres \
                     accepted the row: the payer was told they were erased and vpay kept a \
                     column the erasure claims to have written"
                );
            };
            assert_eq!(
                error
                    .as_database_error()
                    .expect("a database-level error")
                    .constraint(),
                Some("anonymized_customers_carry_the_marker"),
                "`{held_back}` held back as {held_back_as} must be refused by the marker CHECK \
                 specifically, not by a length bound or a NOT NULL that happens to fire on the \
                 same row"
            );
        }
    }

    // The coordinate half. A surviving coordinate is the WORST of the eleven
    // to leave behind — a name is how somebody is addressed and a point is
    // where they sleep — and it is also the one the marker cannot express, so
    // this is where "the erasure is the absence" is proved rather than
    // asserted in a comment.
    for (held_back, value) in COORDINATES {
        let values = IDENTIFIERS
            .iter()
            .map(|_| format!("'{marker}'"))
            .collect::<Vec<_>>()
            .join(", ");

        let outcome = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO customers (id, merchant_id, livemode, metadata, last_used_at, \
             anonymized_at, {columns}, {held_back}) \
             VALUES ('cus_partialgps0000000', 'merchant_a', false, '{{}}'::jsonb, now(), \
             now(), {values}, {value})"
        )))
        .execute(&pool)
        .await;

        let Err(error) = outcome else {
            panic!(
                "`{held_back}` survived an anonymisation as {value} and Postgres accepted the \
                 row: the payer was told they were erased and vpay kept the place they live"
            );
        };
        assert_eq!(
            error
                .as_database_error()
                .expect("a database-level error")
                .constraint(),
            Some("anonymized_customers_carry_the_marker"),
            "`{held_back}` kept through an anonymisation must be refused by the marker CHECK \
             specifically. If this reports `address_coordinates_are_both_or_neither` instead, \
             that constraint has lost its `anonymized_at IS NOT NULL` disjunct — and with it \
             the property that the marker CHECK is the only thing that can fire on a row \
             claiming to be erased"
        );
    }

    Ok(())
}

/// Half a coordinate is refused, and each axis is bounded by its own range —
/// `address_coordinates_are_both_or_neither`,
/// `address_latitude_microdeg_range` and `address_longitude_microdeg_range`,
/// against a real Postgres.
///
/// The API refuses all three first with a `400` naming `address`
/// (`vpay_api::v1::customers`), so what this proves is the backstop: a
/// backfill, a repair script or a psql session reaches these CHECKs without
/// passing the API at all. It is the same division of labour
/// `an_anonymised_customers_phone_may_be_the_marker_and_nothing_else` states
/// for the country code.
///
/// The pair rule is **multi-column**, so it is invisible to `cratestack
/// migrate baseline` in both directions and deleting it moves
/// `EXPECTED_DRIFT_CHANGES` by exactly zero — this case is the only thing
/// that can see it at all. The two range CHECKs are single-column and each
/// costs one `[safe] CHECK ... is not declared` drift line, so deleting one of
/// those WOULD move the count; they are asserted here anyway, because a drift
/// line falling tells you a constraint left the schema and not which
/// behaviour went with it.
#[tokio::test]
async fn a_half_written_coordinate_is_refused_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    // A whole coordinate first, so the refusals below are refusals of the
    // shape and not of the columns existing.
    sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, \
         address_latitude_microdeg, address_longitude_microdeg, metadata, last_used_at) \
         VALUES ('cus_wholepoint0000000000', 'merchant_a', false, '237600000200', \
                 4061000, 9786000, '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .context("a customer whose address is a point is a customer with an address")?;

    // Each half alone, both ways round. A latitude on its own is a line right
    // round the planet; the pair is the value.
    for (id, columns, values) in [
        (
            "cus_latonly000000000000",
            "address_latitude_microdeg",
            "4061000",
        ),
        (
            "cus_lononly000000000000",
            "address_longitude_microdeg",
            "9786000",
        ),
    ] {
        let error = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO customers (id, merchant_id, livemode, phone, {columns}, \
             metadata, last_used_at) \
             VALUES ('{id}', 'merchant_a', false, '237600000200', {values}, \
                     '{{}}'::jsonb, now())"
        )))
        .execute(&pool)
        .await
        .expect_err("half a coordinate names no place");
        assert_eq!(
            error
                .as_database_error()
                .expect("a database-level error")
                .constraint(),
            Some("address_coordinates_are_both_or_neither"),
            "`{columns}` alone must be refused by the pair rule specifically"
        );
    }

    // One microdegree outside each axis, each sign, with a legal partner so
    // the pair rule cannot be what fires. Four cases, which is what catches
    // one axis's bound being used for both.
    for (id, latitude, longitude, constraint) in [
        (
            "cus_latover0000000000000",
            "90000001",
            "9786000",
            "address_latitude_microdeg_range",
        ),
        (
            "cus_latunder000000000000",
            "-90000001",
            "9786000",
            "address_latitude_microdeg_range",
        ),
        (
            "cus_lonover0000000000000",
            "4061000",
            "180000001",
            "address_longitude_microdeg_range",
        ),
        (
            "cus_lonunder000000000000",
            "4061000",
            "-180000001",
            "address_longitude_microdeg_range",
        ),
    ] {
        let error = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO customers (id, merchant_id, livemode, phone, \
             address_latitude_microdeg, address_longitude_microdeg, metadata, last_used_at) \
             VALUES ('{id}', 'merchant_a', false, '237600000200', {latitude}, {longitude}, \
                     '{{}}'::jsonb, now())"
        )))
        .execute(&pool)
        .await
        .expect_err("a value outside the axis is not a place");
        assert_eq!(
            error
                .as_database_error()
                .expect("a database-level error")
                .constraint(),
            Some(constraint),
            "({latitude}, {longitude}) must be refused by `{constraint}` and not by the \
             other axis's bound or by the pair rule"
        );
    }

    // And the poles and the antimeridian are legal: the bound is the
    // definition of the unit, not a product limit, so an off-by-one in the
    // other direction would refuse a real place.
    sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, \
         address_latitude_microdeg, address_longitude_microdeg, metadata, last_used_at) \
         VALUES ('cus_southpole00000000000', 'merchant_a', false, '237600000200', \
                 -90000000, -180000000, '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .context("the South Pole at 180 degrees west is a place")?;

    Ok(())
}

/// An anonymised customer's `phone` may be the marker and **nothing else**,
/// and a live one's must still be a canonical MSISDN.
///
/// Migration `0041` widened `phone_is_a_canonical_msisdn` by one disjunct so
/// `[redacted]` is storable, which is also what made it multi-column and took
/// it out of the drift report (`EXPECTED_DRIFT_CHANGES`' `-1`). A widened
/// constraint nobody re-checks is how a shape guard quietly becomes a
/// comment, so both halves are asserted here: the disjunct is not a hole,
/// because `anonymized_customers_carry_the_marker` pins what an anonymised
/// row may hold, and the pattern still fires on a live row.
///
/// `address_country_is_iso_3166_1_alpha_2` is asserted in the same case, for
/// the same reason and because it is the same shape of rule: the API's `400`
/// is the front line and this is the backstop a second writer — a backfill, a
/// repair script — reaches without passing the API at all.
#[tokio::test]
async fn an_anonymised_customers_phone_may_be_the_marker_and_nothing_else() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    // A live customer's phone is still a phone number.
    let err = sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, metadata, last_used_at) \
         VALUES ('cus_livephone00000000000', 'merchant_a', false, 'not-a-phone', \
                 '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .expect_err("`not-a-phone` is not a canonical MSISDN");
    assert_eq!(
        err.as_database_error()
            .expect("a database-level error")
            .constraint(),
        Some("phone_is_a_canonical_msisdn"),
        "widening the CHECK for the marker must not have widened it for everything"
    );

    // And an anonymised row may not hold an arbitrary string in it either —
    // the marker CHECK is what closes the disjunct.
    let err = sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, name, email, phone, \
         address_line1, address_line2, address_city, address_state, address_postal_code, \
         address_country, metadata, last_used_at, anonymized_at) \
         VALUES ('cus_erasedjunk0000000000', 'merchant_a', false, '[redacted]', '[redacted]', \
                 'not-a-phone', '[redacted]', '[redacted]', '[redacted]', '[redacted]', \
                 '[redacted]', '[redacted]', '{}'::jsonb, now(), now())",
    )
    .execute(&pool)
    .await
    .expect_err("an anonymised row's phone is the marker or nothing");
    assert_eq!(
        err.as_database_error()
            .expect("a database-level error")
            .constraint(),
        Some("anonymized_customers_carry_the_marker")
    );

    // The country shape, both directions.
    let err = sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, address_country, \
         metadata, last_used_at) \
         VALUES ('cus_badcountry0000000000', 'merchant_a', false, '237600000200', 'CMR', \
                 '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .expect_err("`CMR` is alpha-3, not alpha-2");
    assert_eq!(
        err.as_database_error()
            .expect("a database-level error")
            .constraint(),
        Some("address_country_is_iso_3166_1_alpha_2")
    );

    sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, address_line1, \
         address_country, metadata, last_used_at) \
         VALUES ('cus_goodcountry000000000', 'merchant_a', false, '237600000200', \
                 '12 Rue Njo-Njo', 'CM', '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .context("a real address on a live customer is accepted")?;

    Ok(())
}

/// A customer an intent references cannot be deleted, and the refusal is the
/// **foreign key** rather than anything in Rust.
///
/// This is the property `DELETE /v1/customers/{id}` and the twelve-month
/// retention sweep both answer to, and it is what "vpay keeps a payment
/// attached to the payer it was taken from" actually means. Migration 0034
/// leaves `ON DELETE` unspecified — `NO ACTION` — deliberately;
/// `ON DELETE SET NULL` would let the delete succeed and silently detach a
/// payment from its payer, which is the record a dispute is settled with.
///
/// Asserted at the database because that is the only layer where it holds for
/// *every* writer: a count-then-delete in a handler has a window in which a
/// concurrent `POST /v1/payment_intents` can commit a reference.
#[tokio::test]
async fn a_customer_a_payment_intent_references_cannot_be_deleted() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query("INSERT INTO currencies (code, exponent) VALUES ('XAF', 0) ON CONFLICT DO NOTHING")
        .execute(&pool)
        .await
        .context("seeding the currency the intent references")?;
    sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, metadata, last_used_at) \
         VALUES ('cus_referenced0000000000', 'merchant_a', false, '237600000200', \
                 '{}'::jsonb, now())",
    )
    .execute(&pool)
    .await
    .context("the customer the intent will name")?;
    sqlx::query(
        "INSERT INTO payment_intents \
            (id, merchant_id, livemode, amount, currency_code, status, \
             payment_method_types, metadata, customer_id, client_secret_suffix) \
         VALUES ('pi_referencing00000000000', 'merchant_a', false, 5000, 'XAF', \
                 'requires_payment_method', '[\"mtn_momo\"]'::jsonb, '{}'::jsonb, \
                 'cus_referenced0000000000', '00000000000000000000000000000000')",
    )
    .execute(&pool)
    .await
    .context("the intent that pins the customer")?;

    let err = sqlx::query("DELETE FROM customers WHERE id = 'cus_referenced0000000000'")
        .execute(&pool)
        .await
        .expect_err("a customer with payment history must not be deletable");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.code().as_deref(),
        Some("23503"),
        "the refusal is a foreign key violation, which is what vpay_api::v1::customers::delete \
         turns into a 409 rather than a 500"
    );

    // And the row is still there. `DELETE` reporting an error and having
    // deleted anyway is not a thing Postgres does — but this is the assertion
    // that would fail if `ON DELETE SET NULL` were ever added, because then
    // the delete would *succeed* and the intent would silently lose its payer.
    let survivors: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM customers WHERE id = 'cus_referenced0000000000'")
            .fetch_one(&pool)
            .await
            .context("counting the customer that must have survived")?;
    assert_eq!(survivors, 1);
    let attached: Option<String> = sqlx::query_scalar(
        "SELECT customer_id FROM payment_intents WHERE id = 'pi_referencing00000000000'",
    )
    .fetch_one(&pool)
    .await
    .context("reading the intent's customer back")?;
    assert_eq!(
        attached.as_deref(),
        Some("cus_referenced0000000000"),
        "an intent must never be detached from its payer"
    );

    Ok(())
}

/// `metadata` is `NOT NULL` with **no DEFAULT**, which is the tripwire under
/// `model Customer`'s decision not to declare the column.
///
/// If a `DEFAULT '{}'::jsonb` were ever added, a generated `INSERT` that
/// omitted `metadata` would silently write an empty object over a merchant's
/// data instead of failing `23502`. `vpay-db`'s
/// `a_generated_customer_insert_cannot_carry_metadata` pins the *statement*;
/// this pins the column that makes that statement's omission loud.
#[tokio::test]
async fn customers_metadata_has_no_default_so_an_omitted_insert_is_loud() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    // Read `pg_attrdef` first, so a rename of the column cannot make this
    // test vacuous.
    let default_expr: Option<String> = sqlx::query_scalar(
        "SELECT pg_get_expr(d.adbin, d.adrelid) \
         FROM pg_attribute a \
         LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
         WHERE a.attrelid = 'customers'::regclass AND a.attname = 'metadata'",
    )
    .fetch_one(&pool)
    .await
    .context("customers.metadata exists and its default is readable")?;
    assert_eq!(
        default_expr, None,
        "customers.metadata must carry no column DEFAULT: it is what makes a generated INSERT \
         that omits the column a loud 23502 rather than a silent `{{}}` over a merchant's data"
    );

    let err = sqlx::query(
        "INSERT INTO customers (id, merchant_id, livemode, phone, last_used_at) \
         VALUES ('cus_nometadata0000000000', 'merchant_a', false, '237600000200', now())",
    )
    .execute(&pool)
    .await
    .expect_err("an insert that omits metadata must fail");
    let db_err = err.as_database_error().expect("a database-level error");
    assert_eq!(
        db_err.code().as_deref(),
        Some("23502"),
        "the refusal is a not-null violation on `metadata`: {db_err}"
    );

    Ok(())
}

// --- migration 0032 (the cratestack shape for currencies and providers) ----
//
// Three constraints, one of which is a *replacement* for a type that no
// longer exists. Every one of them is a rename or a re-expression of
// something migrations 0001 and 0002 already enforced, so what these tests
// are really asking is whether the enforcement survived the move — a
// renamed-away CHECK and a dropped one look identical from anywhere except
// an INSERT that ought to fail.

/// `currencies_code_iso4217_check` (migration 0032) fires, under its new
/// name and with the predicate `@iso4217` renders.
///
/// It was `code_is_iso4217_shape` until 0032. The predicate did not change —
/// `code ~ '^[A-Z]{3}$'`, which is byte-identical to what
/// `cratestack-migrate`'s `emit/postgres/checks.rs` produces for `@iso4217`
/// — only the name did, to `naming.rs::check_name`'s
/// `<table>_<column>_<validator>_check`. Asserting on `constraint()` rather
/// than merely on "the insert failed" is what makes this a test of the
/// renamed constraint and not of the primary key.
#[tokio::test]
async fn a_currency_code_that_is_not_three_uppercase_letters_is_rejected_by_the_database()
-> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let err = sqlx::query("INSERT INTO currencies (code, exponent) VALUES ('xa1', 0)")
        .execute(&pool)
        .await
        .expect_err("a code that is not three uppercase letters must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("currencies_code_iso4217_check"),
        "the rejection must come from 0032's renamed ISO-4217 shape CHECK specifically. If this \
         says `code_is_iso4217_shape`, 0032 did not run; if it says None, the constraint was \
         dropped rather than renamed"
    );

    Ok(())
}

/// `providers_flow_enum_check` (migration 0032) refuses what the
/// `provider_flow` enum type used to refuse — and the type is gone.
///
/// This is the first of vpay's seven native Postgres enums to be converted
/// to `TEXT` + CHECK, and the conversion had to happen for a runtime reason
/// no drift report can see: `cratestack`'s generated row decoders read an
/// enum column with `try_get::<String>()` and `.parse()`, so a native enum
/// column fails to decode on every read through that layer (upstream issue
/// #228). `vpay-db`'s own
/// `a_provider_reads_through_cratestack_exactly_as_it_does_through_sqlx` is
/// the test that proves the read now works; this one proves the conversion
/// did not cost the *validation* the native type was providing.
///
/// The `DROP TYPE` assertion is the half that would otherwise go unnoticed:
/// a leftover `provider_flow` type with no column using it is dead weight
/// that a later reader has to prove is dead before touching anything.
#[tokio::test]
async fn an_unknown_provider_flow_is_refused_by_the_check_that_replaced_the_enum_type()
-> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let err = sqlx::query(
        // Eight columns for migration 0033's reason (see `seed_providers`),
        // and here it is load-bearing for what this test asserts: with the
        // capability columns omitted, Postgres would refuse the row for a
        // missing `supports_refunds` and the constraint assertion below would
        // read `None` instead of the flow CHECK.
        "INSERT INTO providers \
            (code, display_name, flow, supports_refunds, supports_partial_refunds, \
             delivers_callbacks, requires_ip_allowlist, enabled) \
         VALUES ('typo_rail', 'Typo Rail', 'redirekt', false, false, false, false, true)",
    )
    .execute(&pool)
    .await
    .expect_err("a flow that is neither push nor redirect must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("providers_flow_enum_check"),
        "the rejection must come from 0032's membership CHECK. Before 0032 this insert failed \
         with an invalid-input-value error carrying NO constraint name, because the native enum \
         type refused it at cast time"
    );

    // Both legal values still are.
    for flow in ["push", "redirect"] {
        sqlx::query(
            "INSERT INTO providers \
                (code, display_name, flow, supports_refunds, supports_partial_refunds, \
                 delivers_callbacks, requires_ip_allowlist, enabled) \
             VALUES ($1, $2, $3, false, false, false, false, true)",
        )
        .bind(format!("ok_{flow}"))
        .bind("Fine")
        .bind(flow)
        .execute(&pool)
        .await
        .context("push and redirect must both still be accepted")?;
    }

    // The type itself is gone. `to_regtype` returns NULL for a type that
    // does not exist, which is a cheaper and less brittle question than
    // parsing `pg_type`.
    let leftover: Option<String> = sqlx::query_scalar("SELECT to_regtype('provider_flow')::text")
        .fetch_one(&pool)
        .await
        .context("asking whether the provider_flow type still exists must succeed")?;
    assert_eq!(
        leftover, None,
        "migration 0032 drops the now-unused `provider_flow` enum type"
    );

    Ok(())
}

// --- migration 0033 (the providers capability defaults) --------------------

/// After migration 0033, a hand-written `INSERT` that names only the three
/// identity columns is **refused**, where it used to succeed and invent five
/// capabilities.
///
/// This is the whole cost of the maintainer's D7 (2026-09-06), asserted
/// rather than described. `cratestack-macros` drops every `@default(...)`
/// field from `Create{Model}Input` and from `upsert_update_columns`, so the
/// five `@default(...)` on `model Provider` were what kept
/// `ConfigReconcile::reconcile`'s provider pass on hand-written SQL: the
/// generated upsert could write `code`, `display_name` and `flow` and nothing
/// else. Dropping the five `@default(...)` alone puts five
/// `column ... default value differs` lines in the drift report, so the
/// schema half and this DDL half are one change.
///
/// What is being traded away is a convenience for a writer that is not
/// `reconcile` — and `reconcile` is the only writer of these columns, always
/// writes all five, and cannot be helped by a default. What is bought is that
/// nobody else can half-fill a row: before this migration,
/// `INSERT INTO providers (code, display_name, flow) VALUES (...)` produced a
/// rail recorded as not refunding, not delivering callbacks, and **enabled**,
/// with no error and nothing to notice. The refusal below is the honest
/// version of that.
///
/// Reverting the migration turns this test red at test time (not at compile
/// time — nothing in Rust names a column default), together with
/// `the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount`, whose
/// count would go 84 -> 89.
#[tokio::test]
async fn a_hand_written_provider_insert_must_now_name_every_capability_column() -> anyhow::Result<()>
{
    let (_container, pool) = migrated_postgres().await?;

    let err = sqlx::query(
        "INSERT INTO providers (code, display_name, flow) \
         VALUES ('half_filled_rail', 'Half Filled Rail', 'push')",
    )
    .execute(&pool)
    .await
    .expect_err(
        "with no column defaults, an INSERT that names only the three identity columns must be \
         refused rather than silently completed",
    );

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.code().as_deref(),
        Some("23502"),
        "a not-null violation is the refusal migration 0033 creates. Any other SQLSTATE means \
         something else refused this row first"
    );

    // Which column is named matters: `enabled` had `DEFAULT TRUE`, so before
    // 0033 this row would have been created OPEN FOR CHARGES. The four
    // `DEFAULT FALSE` columns are checked through the catalog below rather
    // than by four more inserts, because Postgres reports only the first
    // not-null violation it meets.
    assert!(
        db_err.message().contains("supports_refunds"),
        "the first missing column Postgres meets is `supports_refunds`: {db_err}"
    );

    // Every one of the five, read from the catalog, so a migration that
    // dropped four defaults and missed one is a failure here and not a
    // surprise in production. `pg_attrdef` holds a row only for a column that
    // HAS a default, so the assertion is that none of the five is in it.
    let still_defaulted: Vec<String> = sqlx::query_scalar(
        "SELECT a.attname::text FROM pg_attribute a \
         JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
         WHERE a.attrelid = 'providers'::regclass \
         ORDER BY a.attname",
    )
    .fetch_all(&pool)
    .await
    .context("reading providers' column defaults must succeed")?;
    assert!(
        still_defaulted.is_empty(),
        "migration 0033 drops the column default on all five capability booleans; these still \
         have one: {still_defaulted:?}"
    );

    // And the row a caller names in full is still accepted, so what changed
    // is what may be OMITTED and not what may be written.
    sqlx::query(
        "INSERT INTO providers \
            (code, display_name, flow, supports_refunds, supports_partial_refunds, \
             delivers_callbacks, requires_ip_allowlist, enabled) \
         VALUES ('fully_named_rail', 'Fully Named Rail', 'push', false, false, false, false, \
             false)",
    )
    .execute(&pool)
    .await
    .context("an INSERT naming all eight columns must still succeed")?;

    Ok(())
}

/// Migration `0039` applied to an `events` table that already holds one row
/// of **every** type it names — the deployment step, not a parse — and
/// refused by a stored row it does not name.
///
/// # Why this is not covered by the vocabulary test
///
/// `customers::the_event_vocabulary_holds_exactly_the_customer_types_that_have_writers`
/// asserts what the constraint *accepts* once it is in place, on an empty
/// table. `ADD CONSTRAINT … CHECK` does something else as well: it **scans
/// the existing rows** and fails the whole migration if one of them violates
/// it. That is the half a deployment meets and a fresh test database never
/// does — every suite in this repository migrates an empty database — and it
/// is the half that decides whether an upgrade boots.
///
/// `0039` widens the list rather than narrowing it, so the scan is expected
/// to pass; the case exists because that is a property of the *diff between
/// two lists* and nothing was checking it. The next migration that reopens
/// this vocabulary by removing a label — a real possibility, since the list
/// is meant to shrink when a writer is retired — fails here with the reason
/// named, instead of failing on a customer's database at boot.
///
/// The migration's own text is `include_str!`d, exactly as
/// `migration_0033_changes_no_stored_capability_on_a_populated_table` does,
/// so this cannot pass against a copy of the DDL the file no longer carries.
/// It is applied a second time on top of itself, which its `DROP CONSTRAINT`
/// / `ADD CONSTRAINT` pair makes well-defined.
#[tokio::test]
async fn migration_0039_validates_a_populated_events_table_in_both_directions() -> anyhow::Result<()>
{
    /// Migration 0039 itself, read from the file.
    const MIGRATION_0039: &str =
        include_str!("../../../migrations/0039_events-customer-created-updated.sql");

    /// The fifteen labels `type_is_a_documented_event` names on this head.
    /// Written out rather than parsed out of the migration, so a label
    /// silently dropped from the file is a failure here and not a shorter
    /// loop that still passes.
    const EVERY_TYPE: [&str; 15] = [
        "payment_intent.created",
        "payment_intent.processing",
        "payment_intent.succeeded",
        "payment_intent.payment_failed",
        "payment_intent.canceled",
        "charge.refunded",
        "charge.refund.updated",
        "checkout.session.expired",
        "customer.created",
        "customer.updated",
        "customer.deleted",
        "invoice.created",
        "invoice.finalized",
        "invoice.paid",
        "invoice.voided",
    ];

    let (_container, pool) = migrated_postgres().await?;

    for kind in EVERY_TYPE {
        sqlx::query(
            "INSERT INTO events (id, merchant_id, livemode, type, object_id, data) \
             VALUES ($1, 'merchant_a', false, $2, 'obj_1', '{}'::jsonb)",
        )
        .bind(format!("evt_{}", Uuid::new_v4().simple()))
        .bind(kind)
        .execute(&pool)
        .await
        .with_context(|| format!("`{kind}` must be storable before the re-apply means anything"))?;
    }

    sqlx::raw_sql(MIGRATION_0039).execute(&pool).await.context(
        "0039 applied to a populated events table must succeed: ADD CONSTRAINT scans every \
             stored row, and a deployment's events table is never empty",
    )?;

    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM events")
        .fetch_one(&pool)
        .await
        .context("counting the rows the migration validated")?;
    assert_eq!(
        kept,
        i64::try_from(EVERY_TYPE.len()).expect("fifteen fits"),
        "the migration changes no data: every row it validated is still there"
    );

    // The other direction, so "it applied" is not a thing this test can say
    // about a constraint that validates nothing. A row the new list does not
    // name has to stop the migration — which is exactly what would happen on
    // a real database if a label were removed while rows carrying it existed.
    //
    // THE PERMISSIVE CONSTRAINT IS LOAD-BEARING, and the first version of this
    // test did not have it. Dropping the constraint and leaving it dropped
    // makes the migration's own first statement — `ALTER TABLE events DROP
    // CONSTRAINT type_is_a_documented_event` — fail with "constraint does not
    // exist", which is an error, and an error whose message happens to name
    // the constraint. The assertion below passed on that, and the whole second
    // direction proved nothing: measured 2026-09-10 by mutating the migration
    // to `ADD CONSTRAINT … NOT VALID`, which skips the row scan entirely and
    // left this case GREEN. Re-adding a `CHECK (true)` of the same name gives
    // the migration something to drop, so the only thing that can fail is the
    // scan.
    sqlx::raw_sql(
        "ALTER TABLE events DROP CONSTRAINT type_is_a_documented_event; \
         ALTER TABLE events ADD CONSTRAINT type_is_a_documented_event CHECK (true)",
    )
    .execute(&pool)
    .await
    .context("standing in a permissive constraint of the same name")?;
    sqlx::query(
        "INSERT INTO events (id, merchant_id, livemode, type, object_id, data) \
         VALUES ($1, 'merchant_a', false, 'customer.subscription.created', 'obj_1', '{}'::jsonb)",
    )
    .bind(format!("evt_{}", Uuid::new_v4().simple()))
    .execute(&pool)
    .await
    .context("planting a row outside the vocabulary")?;

    let refused = sqlx::raw_sql(MIGRATION_0039).execute(&pool).await;
    let error = refused.expect_err(
        "0039 must refuse to apply over a stored row its list does not name; if it applied, \
         ADD CONSTRAINT is not validating and this migration proves nothing about the rows \
         already in a deployment's database",
    );
    let message = error.to_string();
    assert!(
        message.contains("type_is_a_documented_event"),
        "the failure must name the constraint an operator has to reconcile: {message}"
    );
    assert!(
        message.contains("is violated by some row"),
        "and it must be the ROW SCAN that refused, not a statement that could not run at all \
         — the distinction this test exists for: {message}"
    );

    Ok(())
}

/// Migration 0033 run against a **populated** `providers` table changes no
/// stored value — including on rows the previous release's three-column
/// `INSERT` created out of the defaults it drops.
///
/// The migration's header claims three things. That an `INSERT` omitting a
/// capability is refused afterwards is asserted above, on an empty table.
/// That the file is backward compatible with the previous release's binary is
/// a fact about code — the pre-0033 `reconcile` names all eight columns in its
/// hand-written statement and nothing else in the tree writes this table, both
/// checked by reading `06e27f9` — and no test can execute a binary that is not
/// in this checkout. This test is the third claim, *"NO DATA CHANGES …
/// every existing row keeps exactly the capabilities it had"*, which is the
/// one an upgrade actually depends on and the only one a database can settle.
///
/// It works by putting the table back into its pre-0033 shape rather than by
/// running a truncated migrator: the five `SET DEFAULT` values below are
/// migration 0002's, and `pg_attrdef` is read **before** the migration as well
/// as after, so a restore that silently did nothing would fail here instead of
/// making the whole test vacuous. What is then applied is 0033's own text via
/// `include_str!`, not a copy of its statements, so the file and this test
/// cannot drift apart — and applying it to a table that already has rows is
/// exactly what a deployment does.
#[tokio::test]
async fn migration_0033_changes_no_stored_capability_on_a_populated_table() -> anyhow::Result<()> {
    /// Migration 0033 itself. Read from the file so this test cannot pass
    /// against a copy of the DDL that the migration no longer contains.
    const MIGRATION_0033: &str =
        include_str!("../../../migrations/0033_providers-drop-capability-defaults.sql");

    let (_container, pool) = migrated_postgres().await?;

    // Back to the pre-0033 shape. The values are migration 0002's:
    // `DEFAULT FALSE` on four capabilities and `DEFAULT TRUE` on `enabled`,
    // which is the one that mattered — a half-filled row came out OPEN FOR
    // CHARGES.
    sqlx::raw_sql(
        "ALTER TABLE providers ALTER COLUMN supports_refunds SET DEFAULT false; \
         ALTER TABLE providers ALTER COLUMN supports_partial_refunds SET DEFAULT false; \
         ALTER TABLE providers ALTER COLUMN delivers_callbacks SET DEFAULT false; \
         ALTER TABLE providers ALTER COLUMN requires_ip_allowlist SET DEFAULT false; \
         ALTER TABLE providers ALTER COLUMN enabled SET DEFAULT true;",
    )
    .execute(&pool)
    .await
    .context("restoring the pre-0033 defaults must succeed")?;

    let defaulted_before: Vec<String> = sqlx::query_scalar(
        "SELECT a.attname::text FROM pg_attribute a \
         JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
         WHERE a.attrelid = 'providers'::regclass \
         ORDER BY a.attname",
    )
    .fetch_all(&pool)
    .await
    .context("reading providers' column defaults must succeed")?;
    assert_eq!(
        defaulted_before,
        vec![
            "delivers_callbacks",
            "enabled",
            "requires_ip_allowlist",
            "supports_partial_refunds",
            "supports_refunds"
        ],
        "the pre-0033 shape has to be real before the rest of this test means anything; without \
         these five defaults the `legacy_rail` insert below could not even run"
    );

    // One row the way a pre-0033 psql prompt could write it, taking all five
    // defaults, and one that names every column with values disagreeing with
    // every default — so a migration that somehow reset a column would show up
    // whichever direction it reset it in.
    sqlx::query(
        "INSERT INTO providers (code, display_name, flow) \
         VALUES ('legacy_rail', 'Legacy Rail', 'push')",
    )
    .execute(&pool)
    .await
    .context("the three-column insert must succeed while the defaults are back")?;
    sqlx::query(
        "INSERT INTO providers \
            (code, display_name, flow, supports_refunds, supports_partial_refunds, \
             delivers_callbacks, requires_ip_allowlist, enabled) \
         VALUES ('explicit_rail', 'Explicit Rail', 'redirect', true, true, true, true, false)",
    )
    .execute(&pool)
    .await
    .context("the eight-column insert must succeed")?;

    let read_rows = || async {
        sqlx::query_as::<_, (String, String, String, bool, bool, bool, bool, bool)>(
            "SELECT code, display_name, flow, supports_refunds, supports_partial_refunds, \
             delivers_callbacks, requires_ip_allowlist, enabled FROM providers ORDER BY code",
        )
        .fetch_all(&pool)
        .await
        .context("reading providers must succeed")
    };
    let before = read_rows().await?;
    assert_eq!(
        before,
        vec![
            (
                "explicit_rail".to_owned(),
                "Explicit Rail".to_owned(),
                "redirect".to_owned(),
                true,
                true,
                true,
                true,
                false,
            ),
            (
                "legacy_rail".to_owned(),
                "Legacy Rail".to_owned(),
                "push".to_owned(),
                false,
                false,
                false,
                false,
                true,
            ),
        ],
        "`legacy_rail` must have taken the defaults — including `enabled = true`, the invented \
         capability migration 0033 exists to stop"
    );

    // The upgrade itself.
    sqlx::raw_sql(MIGRATION_0033)
        .execute(&pool)
        .await
        .context("migration 0033 must apply to a table that already has rows")?;

    assert_eq!(
        read_rows().await?,
        before,
        "ALTER COLUMN ... DROP DEFAULT touches pg_attrdef and must rewrite nothing. A difference \
         here is a rail whose capabilities changed under an operator during an upgrade — read \
         migration 0033's `NO DATA CHANGES` paragraph, which would then be wrong"
    );

    let defaulted_after: Vec<String> = sqlx::query_scalar(
        "SELECT a.attname::text FROM pg_attribute a \
         JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
         WHERE a.attrelid = 'providers'::regclass \
         ORDER BY a.attname",
    )
    .fetch_all(&pool)
    .await
    .context("re-reading providers' column defaults must succeed")?;
    assert!(
        defaulted_after.is_empty(),
        "0033 must leave no capability default behind on a populated table either: \
         {defaulted_after:?}"
    );

    // And the refusal it creates is in force on this database too, not only on
    // one migrated from empty.
    let err = sqlx::query(
        "INSERT INTO providers (code, display_name, flow) \
         VALUES ('after_the_upgrade', 'After The Upgrade', 'push')",
    )
    .execute(&pool)
    .await
    .expect_err("the three-column insert must be refused once 0033 has run");
    assert_eq!(
        err.as_database_error().and_then(|e| e.code()).as_deref(),
        Some("23502"),
        "a not-null violation is the refusal 0033 creates: {err}"
    );

    Ok(())
}

/// `amount_refunded + amount_refund_pending <= amount` on `PaymentIntent`.
///
/// `docs/flows/ledger.md` was corrected to say no database constraint
/// provides this; `no_over_refund` in
/// `backends/migrations/0003_create-payment-intents.sql` now does. This test
/// proves it fires.
#[tokio::test]
async fn over_refund_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;

    // amount 1000, refunded 600 + pending 500 = 1100 > 1000.
    let err = insert_payment_intent(&pool, "pi_over_refund", 1_000, 600, 500)
        .await
        .expect_err("amount_refunded + amount_refund_pending > amount must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("no_over_refund"),
        "the rejection must come from the over-refund CHECK specifically"
    );

    Ok(())
}

/// Non-negative amounts: `Money::new` rejects a negative amount in Rust
/// (`docs/flows/money.md` invariant 1); the database must reject one too,
/// independent of whatever validated it on the way in.
#[tokio::test]
async fn negative_amount_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;

    let err = insert_payment_intent(&pool, "pi_negative", -100, 0, 0)
        .await
        .expect_err("a negative amount must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("amount_non_negative"),
        "the rejection must come from the non-negative-amount CHECK specifically"
    );

    Ok(())
}

/// FK integrity: a charge cannot reference a payment intent that does not
/// exist. Cheap to prove and it is one of the invariants the task explicitly
/// calls out ("Non-negative amounts, currency exponent sanity, and FK
/// integrity throughout").
#[tokio::test]
async fn a_charge_referencing_a_nonexistent_payment_intent_is_rejected_by_the_database()
-> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;

    let err = insert_charge(&pool, "ch_orphan", "pi_does_not_exist")
        .await
        .expect_err("a charge referencing a nonexistent payment_intent_id must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("charges_payment_intent_id_fkey"),
        "the rejection must come from the payment_intent_id foreign key specifically"
    );

    Ok(())
}

/// Currency exponent sanity: `docs/flows/money.md` — the exponent is a
/// property of the currency (XAF=0, EUR=2); the schema bounds it to a
/// plausible range (0..=4) rather than accepting an arbitrary integer that
/// would silently corrupt `Money::to_provider_string`'s output.
///
/// The constraint was `exponent_in_range` with the predicate `exponent
/// BETWEEN 0 AND 4` until migration 0032 renamed it to
/// `currencies_exponent_range_check` and re-spelled the predicate as
/// `exponent >= 0 AND exponent <= 4` — the same accepted set, written the
/// way `@range(min: 0, max: 4)` renders it, under the name
/// `naming.rs::check_name` generates. The value 5 rather than something huge
/// is deliberate: the *range* has to be what refuses it, not the column
/// width, which 0032 widened at the same time.
#[tokio::test]
async fn an_out_of_range_currency_exponent_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let err = sqlx::query("INSERT INTO currencies (code, exponent) VALUES ('JPY', 5)")
        .execute(&pool)
        .await
        .expect_err("an exponent outside 0..=4 must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("currencies_exponent_range_check"),
        "the rejection must come from the exponent range CHECK specifically. If this says \
         `exponent_in_range`, migration 0032 did not run; if it says None, the rename dropped \
         the constraint instead of replacing it"
    );

    // The column 0032 also widened, asserted here rather than in a test of
    // its own because a widening that silently dropped the CHECK above is
    // exactly the failure worth catching in one place. `cratestack`'s `Int`
    // always emits `int8` and its introspector deliberately refuses to map
    // `int4` back onto it, so an `int4` here is not a narrower `Int` — it is
    // a column `migrate baseline` cannot compare at all, which is what the
    // `EXPECTED_UNMAPPABLE_COLUMNS` 18 -> 17 move below records.
    let data_type: String = sqlx::query_scalar(
        "SELECT data_type FROM information_schema.columns \
         WHERE table_name = 'currencies' AND column_name = 'exponent'",
    )
    .fetch_one(&pool)
    .await
    .context("reading the exponent column's type must succeed")?;
    assert_eq!(
        data_type, "bigint",
        "migration 0032 widens currencies.exponent to BIGINT"
    );

    Ok(())
}

/// `events.type_is_a_documented_event` refuses a type no merchant's handler
/// knows, and `fanout_state_is_known` refuses a state no reader knows.
///
/// # Why this test did not exist until 2026-09-06
///
/// It should have. Migration `0018`'s own comment argues at length that the
/// vocabulary "is enforced here rather than trusted to whoever writes the
/// emitting code later", `docs/api/README.md` cites the constraint by name,
/// and three Rust doc comments call it "the eight types
/// `type_is_a_documented_event` allows" — and **nothing anywhere asserted it
/// fires.** A `grep` for the constraint name across `backends/tests` and
/// `backends/crates/*/tests` returned nothing before this commit. Four
/// documents were resting on a constraint no test would have noticed the
/// deletion of.
///
/// That matters more now than it did, because `schemas/vpay.cstack`'s
/// `model Event` deliberately does **not** declare this CHECK (0.12.0 has no
/// validator for "one of these eight strings" on a `String` column), so a
/// generated `cratestack migrate diff` would emit DDL dropping it as
/// undeclared. Nothing runs `migrate diff` today, so that half is latent.
///
/// # What each of the two signals actually says
///
/// This doc comment claimed until 2026-09-06 that dropping the constraint
/// "fails no drift assertion at all" and that this test "is the only thing
/// that fails". **Both halves were wrong, and the review measured it.**
/// Deleting the constraint (migration `0029`'s re-add) really does take the
/// count from 101 to 100 — a lost CHECK removes one `[safe] ... exists in the
/// live database but is not declared` line, so drift goes *down* — but
/// `EXPECTED_DRIFT_CHANGES` is an exact `assert_eq!`, not a floor, so
/// `the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount` fails
/// on it too, with `left: 100, right: 101` and a message that already names
/// this exact diagnosis ("If it shrank without an edit to the schema, find
/// out what the report stopped seeing before moving anything").
///
/// So there are two signals and they say different things, which is why this
/// test earns its place rather than duplicating one:
///
///   * the drift count says **a constraint the database had is gone**. It
///     notices the deletion and cannot say what was lost or whether it
///     mattered — every `[safe]` line moves that number the same way.
///   * this test says **the vocabulary is still closed**, which is the
///     property `docs/flows/webhooks.md`, `docs/api/README.md` and migration
///     `0018`'s own comment actually rest on. It is also the only signal that
///     survives someone re-pinning the constant, which is the cheapest way to
///     make a red drift assertion go away.
#[tokio::test]
async fn an_undocumented_event_type_is_refused_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    // A plausible-looking invention. Stripe has no `payment_intent.updated`,
    // so a merchant's existing Stripe-shaped handler has no branch for it —
    // which is the rule docs/flows/webhooks.md states and this CHECK closes.
    let err = sqlx::query(
        "INSERT INTO events (id, merchant_id, livemode, type, object_id, data) \
         VALUES ('evt_bad_type', 'merchant_a', false, 'payment_intent.updated', 'pi_1', '{}')",
    )
    .execute(&pool)
    .await
    .expect_err("an event type outside the documented vocabulary must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("type_is_a_documented_event"),
        "the rejection must come from the vocabulary CHECK specifically, not from a NOT NULL \
         or a length bound that happens to fire first"
    );

    // And one of the eight really is accepted, so the assertion above is
    // about the vocabulary rather than about the INSERT being malformed.
    sqlx::query(
        "INSERT INTO events (id, merchant_id, livemode, type, object_id, data) \
         VALUES ('evt_good_type', 'merchant_a', false, 'payment_intent.succeeded', 'pi_1', '{}')",
    )
    .execute(&pool)
    .await
    .context("a documented type must be accepted by the same INSERT shape")?;

    // `fanout_state_is_known` (0018, widened by 0024 to a third value) is the
    // other multi-value single-column CHECK on this table that
    // `schemas/vpay.cstack` cannot declare, and it guards the compare-and-swap
    // `mark_fanned_out_in_tx` performs. A state outside the three would make
    // `Events::pending_page`'s `fanout_state = 'pending'` filter silently
    // skip an event forever.
    let bad_state = sqlx::query("UPDATE events SET fanout_state = 'sending' WHERE id = $1")
        .bind("evt_good_type")
        .execute(&pool)
        .await;
    assert!(
        bad_state.is_err(),
        "fanout_state_is_known must refuse a state no reader knows how to interpret"
    );

    Ok(())
}

// --- migration 0006 (authkestra-op tables, transcribed) -------------------

/// `authkestra.oauth_codes.client_id` is `NOT NULL REFERENCES
/// authkestra.oauth_clients(client_id)` — transcribed verbatim from
/// `SqlxOpStore::migrate()` (backends/migrations/0006_create-authkestra-op-tables.sql).
/// This proves the FK actually fires on our copy, not just that it parses.
#[tokio::test]
async fn an_authkestra_oauth_code_referencing_a_nonexistent_client_is_rejected_by_the_database()
-> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let err = sqlx::query(
        "INSERT INTO authkestra.oauth_codes \
            (code, client_id, redirect_uri, scope, identity, expires_at) \
         VALUES ('code_orphan', 'client_does_not_exist', 'https://dash.example/callback', 'openid', '{}'::jsonb, now() + interval '60 seconds')",
    )
    .execute(&pool)
    .await
    .expect_err("a code referencing a nonexistent client_id must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("oauth_codes_client_id_fkey"),
        "the rejection must come from the oauth_codes -> oauth_clients foreign key specifically"
    );

    Ok(())
}

// --- migration 0007 + 0010 (oauth_signing_keys, vpay-owned, reshaped) ------

/// A minimal but shape-plausible public JWK, matching what
/// `authkestra_engine::token::jwk::Jwk` actually derives (`kty`/`alg`/`n`/`e`/
/// `kid`) — see migration 0010's header comment. `oauth_signing_keys.
/// public_jwk` has no shape CHECK (unlike the dropped `private_key_pem`
/// column), so any JSON object would satisfy `NOT NULL`; this fixture is
/// realistic rather than minimal-to-pass, so these tests exercise the column
/// the way real code will fill it.
const FIXTURE_PUBLIC_JWK: &str =
    r#"{"kty":"RSA","alg":"RS256","kid":"test-kid","n":"vGb-fixture-n","e":"AQAB"}"#;

async fn insert_signing_key(
    pool: &PgPool,
    kid: &str,
    active: bool,
    expires_at_clause: &str,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    // sqlx 0.9 (sqlx#3723) wants the injection audit written down.
    // `expires_at_clause` is a *SQL expression*, not a value — `NULL` or
    // `now() + interval '…'` — which is exactly why it cannot be a bind
    // parameter. Every one of the four call sites below passes a literal
    // written in this file; nothing here reads a value from outside the test.
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO oauth_signing_keys (kid, public_jwk, active, expires_at) \
         VALUES ($1, $2::jsonb, $3, {expires_at_clause})"
    )))
    .bind(kid)
    .bind(FIXTURE_PUBLIC_JWK)
    .bind(active)
    .execute(pool)
    .await
}

/// "At most one active key at a time" — the `one_active_signing_key` partial
/// unique index (`WHERE active`) in
/// `backends/migrations/0007_create-oauth-signing-keys.sql`, carried forward
/// untouched by migration 0010's reshape. Proves a second active key is
/// genuinely rejected, not merely that the index was created — and that it
/// still fires after `id`/`private_key_pem` became `kid`/`public_jwk`.
#[tokio::test]
async fn only_one_active_signing_key_is_enforced_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    insert_signing_key(&pool, "key_first", true, "NULL")
        .await
        .context("the first active signing key must succeed")?;

    let err = insert_signing_key(&pool, "key_second", true, "NULL")
        .await
        .expect_err("a second active signing key must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("one_active_signing_key"),
        "the rejection must come from the one_active_signing_key partial unique index specifically"
    );

    // A second *inactive* key must be perfectly fine — the partial index
    // only constrains `active = true` rows.
    insert_signing_key(&pool, "key_retired", false, "now() + interval '30 minutes'")
        .await
        .context("an inactive (retired) key must not trip the partial unique index")?;

    Ok(())
}

/// `active_key_has_no_expiry`: an active key must not carry a scheduled
/// expiry — rotation is supposed to set `active = false` and `expires_at`
/// together, never one without the other. Carried forward untouched by
/// migration 0010's reshape; this proves it still fires afterward.
#[tokio::test]
async fn an_active_signing_key_with_an_expiry_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let err = insert_signing_key(&pool, "key_bad", true, "now() + interval '30 minutes'")
        .await
        .expect_err("an active key with a non-null expires_at must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("active_key_has_no_expiry"),
        "the rejection must come from the active_key_has_no_expiry CHECK specifically"
    );

    Ok(())
}

// --- migration 0011 (oauth_client_assertion_jtis) --------------------------

/// The `jti` primary key is the atomic single-use guard for `private_key_jwt`
/// replay protection (migration 0011's header comment). A plain duplicate
/// INSERT must be rejected by the database.
#[tokio::test]
async fn a_duplicate_client_assertion_jti_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query(
        "INSERT INTO oauth_client_assertion_jtis (jti, expires_at) \
         VALUES ('jti_first', now() + interval '5 minutes')",
    )
    .execute(&pool)
    .await
    .context("the first insert of this jti must succeed")?;

    let err = sqlx::query(
        "INSERT INTO oauth_client_assertion_jtis (jti, expires_at) \
         VALUES ('jti_first', now() + interval '5 minutes')",
    )
    .execute(&pool)
    .await
    .expect_err("a duplicate jti must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("oauth_client_assertion_jtis_pkey"),
        "the rejection must come from the jti primary key specifically"
    );

    Ok(())
}

/// The Rust side is specified to use `INSERT ... ON CONFLICT (jti) DO
/// NOTHING` and read `rows_affected()` rather than check-then-insert
/// (migration 0011's header comment — a TOCTOU race would defeat the whole
/// point of replay protection). Proves that pattern actually reports 1 row
/// affected on first use and 0 on a replay, rather than erroring or silently
/// reporting 1 both times.
#[tokio::test]
async fn on_conflict_do_nothing_reports_zero_rows_affected_for_a_replayed_jti() -> anyhow::Result<()>
{
    let (_container, pool) = migrated_postgres().await?;

    let first = sqlx::query(
        "INSERT INTO oauth_client_assertion_jtis (jti, expires_at) \
         VALUES ('jti_conflict', now() + interval '5 minutes') \
         ON CONFLICT (jti) DO NOTHING",
    )
    .execute(&pool)
    .await
    .context("the first ON CONFLICT DO NOTHING insert must succeed")?;
    assert_eq!(
        first.rows_affected(),
        1,
        "the first presentation of a jti must report exactly 1 row affected (accept)"
    );

    let replay = sqlx::query(
        "INSERT INTO oauth_client_assertion_jtis (jti, expires_at) \
         VALUES ('jti_conflict', now() + interval '5 minutes') \
         ON CONFLICT (jti) DO NOTHING",
    )
    .execute(&pool)
    .await
    .context("a replayed ON CONFLICT DO NOTHING insert must still succeed as a statement")?;
    assert_eq!(
        replay.rows_affected(),
        0,
        "a replayed jti must report exactly 0 rows affected (reject) rather than erroring"
    );

    Ok(())
}

// --- migration 0012 (disabled_clients) -------------------------------------

/// The basic kill-switch write path: an operator disabling a client_id must
/// simply succeed.
#[tokio::test]
async fn disabled_clients_accepts_an_insert() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query(
        "INSERT INTO disabled_clients (client_id, reason) \
         VALUES ('merchant_compromised', 'key compromised, ticket INC-123')",
    )
    .execute(&pool)
    .await
    .context("disabling a client_id must succeed")?;

    Ok(())
}

/// `client_id` is the primary key: a client can only be disabled once (a
/// second disable attempt for the same client_id must be rejected, not
/// silently accepted as a second row) — the operator-facing "disable" action
/// should be idempotent at the application layer, not double-insert at the
/// database layer.
#[tokio::test]
async fn a_duplicate_disabled_client_id_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    sqlx::query("INSERT INTO disabled_clients (client_id) VALUES ('merchant_dupe')")
        .execute(&pool)
        .await
        .context("the first disable of this client_id must succeed")?;

    let err = sqlx::query("INSERT INTO disabled_clients (client_id) VALUES ('merchant_dupe')")
        .execute(&pool)
        .await
        .expect_err("a duplicate client_id must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("disabled_clients_pkey"),
        "the rejection must come from the client_id primary key specifically"
    );

    Ok(())
}

// --- migration 0030 (checkout_sessions_intent_seq_idx) ---------------------

/// The confirm path's session lookup is served by an index, and not by a scan
/// of `checkout_sessions`.
///
/// `vpay_db::CheckoutSessions::find_latest_by_intent` — "the newest session on
/// this intent, whatever its `status`" — is asked once per confirm by
/// `vpay_api::v1::return_trip`, **including** for the majority of confirms
/// that have no checkout session at all. 0028 gave this table only a
/// *partial* lookup by intent (`WHERE status = 'open'`), which this query
/// cannot use, because dropping that predicate is the entire point of it: it
/// has to tell "no session was ever created" from "the session that was
/// created is over". Without 0030 the planner's only choices are a sequential
/// scan of the table or a full backward scan of `checkout_sessions_seq_key`,
/// and the case with no matching row — the common one — never stops early.
///
/// Measured on this image with 200,000 sessions and an intent that has none:
/// a parallel sequential scan removing 200,000 rows, 11.7 ms, against
/// 0.047 ms through this index.
///
/// # Why the plan and not only the index
///
/// `pg_indexes` alone would pass for an index of the wrong shape — one that
/// carried a `WHERE`, or that led on `seq` — so the plan is asserted too.
/// `enable_seqscan = off` is what makes that assertion meaningful on an empty
/// table: the planner would otherwise pick a sequential scan over any index
/// here whatever the schema says, and what is being pinned is that *an index
/// can serve this query at all*. Delete 0030 and the same query plans as an
/// `Index Scan Backward using checkout_sessions_seq_key` with
/// `payment_intent_id` demoted to a filter — which is the defect, and which
/// this test then fails on.
#[tokio::test]
async fn the_confirm_paths_session_lookup_is_served_by_an_index() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let definition: Option<String> = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE indexname = 'checkout_sessions_intent_seq_idx'",
    )
    .fetch_optional(&pool)
    .await
    .context("reading checkout_sessions_intent_seq_idx must succeed")?;
    let definition = definition.context("0030 must create checkout_sessions_intent_seq_idx")?;
    assert!(
        definition.contains("(payment_intent_id, seq DESC)"),
        "the index must lead on payment_intent_id and carry seq DESC, or `ORDER BY seq DESC \
         LIMIT 1` is a sort rather than a first entry: {definition}"
    );
    assert!(
        !definition.contains(" WHERE "),
        "a partial index is what created this gap — 0028's checkout_sessions_open_by_intent_idx \
         is unusable here precisely because it carries a predicate the query does not: \
         {definition}"
    );

    // One connection for both statements: `SET` is session-scoped, and a
    // pool hands the `EXPLAIN` a different connection otherwise.
    let mut connection = pool
        .acquire()
        .await
        .context("taking one connection for the SET and the EXPLAIN")?;
    sqlx::query("SET enable_seqscan = off")
        .execute(&mut *connection)
        .await
        .context("disabling sequential scans for this session must succeed")?;

    // The query `find_latest_by_intent` builds, in shape.
    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM checkout_sessions \
         WHERE payment_intent_id = 'pi_00000000000000000000000001' \
         ORDER BY seq DESC LIMIT 1",
    )
    .fetch_all(&mut *connection)
    .await
    .context("explaining the confirm path's session lookup must succeed")?;
    let plan = plan.join("\n");
    assert!(
        plan.contains("checkout_sessions_intent_seq_idx"),
        "the lookup must be servable by 0030's index; without it the planner falls back to a \
         full backward scan of checkout_sessions_seq_key with payment_intent_id demoted to a \
         filter, which is the defect this migration exists for: {plan}"
    );

    Ok(())
}

// ------------------- migration 0057 (console_keys_thumbprint_prefix_idx) ----

/// The signed transport's per-request key lookup is served by an index, whatever
/// the database's collation.
///
/// `ConsoleKeys::live_console_keys_for_kid` asks `thumbprint LIKE '<16 hex>%'`
/// before a signature is verified, so any well-formed `kid` costs one such read.
/// `console_keys_thumbprint_key` is a plain btree, which answers a left-anchored
/// `LIKE` only under the C collation: under any other (a database created
/// `en_US.UTF-8`, or with an ICU locale) the planner scans the table. 0057 adds a
/// `text_pattern_ops` index, partial on `revoked_at IS NULL`, that answers it
/// under all of them.
///
/// # Why the unique index is dropped inside the test
///
/// This container's collation is whatever the image shipped, and under `C` the
/// unique index would serve the query too, so a plan that names *an* index would
/// pass without 0057. The unique index is therefore dropped in a transaction
/// that is rolled back, which leaves 0057's the only index able to answer, and
/// `enable_seqscan = off` makes the planner prefer it to a scan on an empty
/// table. Delete 0057 and the plan is a `Seq Scan` and this fails.
#[tokio::test]
async fn the_signed_transports_kid_lookup_is_served_by_a_pattern_index() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    let definition: String = sqlx::query_scalar(
        "SELECT indexdef FROM pg_indexes WHERE indexname = 'console_keys_thumbprint_prefix_idx'",
    )
    .fetch_optional(&pool)
    .await
    .context("reading console_keys_thumbprint_prefix_idx must succeed")?
    .context("0057 must create console_keys_thumbprint_prefix_idx")?;
    assert!(
        definition.contains("(thumbprint text_pattern_ops)")
            && definition.contains("WHERE (revoked_at IS NULL)"),
        "the index must be text_pattern_ops on thumbprint, partial on revoked_at IS NULL: \
         {definition}"
    );

    let mut tx = pool
        .begin()
        .await
        .context("opening the throwaway transaction")?;
    sqlx::query("DROP INDEX console_keys_thumbprint_key")
        .execute(&mut *tx)
        .await
        .context("dropping the unique index inside a transaction that is rolled back")?;
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .context("disabling sequential scans for this transaction")?;
    // The query `live_console_keys_for_kid` builds, in shape.
    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM console_keys \
         WHERE thumbprint LIKE '0123456789abcdef%' \
         AND revoked_at IS NULL AND expires_at > now() LIMIT 16",
    )
    .fetch_all(&mut *tx)
    .await
    .context("explaining the kid lookup must succeed")?;
    tx.rollback()
        .await
        .context("rolling the throwaway transaction back")?;
    let plan = plan.join("\n");
    assert!(
        plan.contains("console_keys_thumbprint_prefix_idx"),
        "the kid lookup must be servable by 0057's index under any collation; without it the \
         planner scans console_keys for every well-formed kid an unauthenticated caller sends: \
         {plan}"
    );
    Ok(())
}

// ------------------------------- migration 0045 (the ledger's merchant) ----
//
// RFC-0003 § 4, and what is left here after § 3 wired the call sites. The two
// cases below write the two rows `ledger_entries_merchant_id_iff_merchant_
// payable` refuses, in hand-written SQL, because that is the only way to reach
// the constraint: it is multi-column, so `cratestack migrate baseline` cannot
// see it in either direction, and no writer in this repository can produce
// either row — `AccountKind` is a sum type and has no way to carry the two
// shapes the CHECK rejects. A case driven through the writer would pass
// whether or not the constraint existed.
//
// **The cases that drove the raw writer are no longer in this file, and that
// is not a deletion.** `vpay_db::ledger::post_in_tx` is `pub(crate)` and
// reachable from outside `vpay-db` through nothing at all since the call sites
// landed — the `pub` `TxRepositories::post_ledger_transaction_in_tx` that made
// it reachable is gone, because it let any consumer post an arbitrary
// transaction with no settlement near it. The seven cases that need the raw
// writer (a balanced capture read back out of Postgres, an unbalanced
// posting, a mixed-currency one, two merchants' balances, a replayed id, the
// entry ids derived for three prefix-sharing transaction ids, and the
// swallowed duplicate) moved into that module's own `#[cfg(test)]` block with
// it. (This said "six" and listed six, omitting the entry-id case, until the
// conventions review counted the module.)
// What is here instead is the other half and the better half: the
// postings the SHIPPING PATH makes, driven through
// `Settlement::apply_succeeded` and `apply_refund_succeeded` — see § "the
// refunds write path" below.

/// Builds the `charges` row a ledger transaction's foreign key needs.
///
/// A helper rather than a copy per case because every case below needs the
/// same four rows, and a case that seeded them differently would be measuring
/// a different database.
async fn seed_charge_for_ledger(
    pool: &PgPool,
    intent_id: &str,
    charge_id: &str,
) -> anyhow::Result<()> {
    seed_currencies(pool).await?;
    seed_providers(pool).await?;
    insert_payment_intent(pool, intent_id, 5_000, 0, 0)
        .await
        .context("seeding the payment intent")?;
    insert_charge(pool, charge_id, intent_id)
        .await
        .context("seeding the charge")?;
    Ok(())
}

/// `ledger_entries_merchant_id_iff_merchant_payable`, the SQL half of
/// `AccountKind`'s sum type (migration 0045), refuses a `merchant_payable`
/// posting with no merchant.
///
/// Hand-written SQL rather than the repository, deliberately: the subject is
/// what *the database* refuses, and the writer cannot produce this row —
/// `AccountKind::MerchantPayable` has no way to carry no merchant. A case
/// driven through the writer would pass whether or not the CHECK existed. The
/// constraint is multi-column, so `cratestack migrate baseline` cannot see it
/// in either direction and this case is the only thing that says it fires.
#[tokio::test]
async fn a_merchant_payable_entry_must_name_its_merchant() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_charge_for_ledger(&pool, "pi_ledger_check", "ch_ledger_check").await?;
    sqlx::query("INSERT INTO ledger_transactions (id, charge_id) VALUES ('ltx_check', $1)")
        .bind("ch_ledger_check")
        .execute(&pool)
        .await
        .context("seeding the parent transaction")?;

    let error = sqlx::query(
        "INSERT INTO ledger_entries \
             (id, transaction_id, account, direction, amount, currency_code, merchant_id) \
         VALUES ('le_no_merchant', 'ltx_check', 'merchant_payable', 'credit', 100, 'XAF', NULL)",
    )
    .execute(&pool)
    .await
    .expect_err("a merchant_payable posting with no merchant must be refused");

    let message = error.to_string();
    assert!(
        message.contains("ledger_entries_merchant_id_iff_merchant_payable"),
        "the refusal must come from the pair CHECK rather than from anything else: {message}"
    );

    Ok(())
}

/// The other direction of the same CHECK: a pooled account may not name a
/// merchant.
///
/// `payer_clearing` and `platform_fee_revenue` are vpay's own accounts, shared
/// across every tenant, and a merchant id on one of them would make
/// `balance(payer_clearing)` answerable per merchant — a number that means
/// nothing, and that invariant 2 would then have two candidate readings of.
#[tokio::test]
async fn a_pooled_account_entry_must_not_name_a_merchant() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_charge_for_ledger(&pool, "pi_ledger_pooled", "ch_ledger_pooled").await?;
    sqlx::query("INSERT INTO ledger_transactions (id, charge_id) VALUES ('ltx_pooled', $1)")
        .bind("ch_ledger_pooled")
        .execute(&pool)
        .await
        .context("seeding the parent transaction")?;

    for account in ["payer_clearing", "platform_fee_revenue"] {
        let error = sqlx::query(
            "INSERT INTO ledger_entries \
                 (id, transaction_id, account, direction, amount, currency_code, merchant_id) \
             VALUES ($1, 'ltx_pooled', $2::account_kind, 'debit', 100, 'XAF', 'merchant_1')",
        )
        .bind(format!("le_pooled_{account}"))
        .bind(account)
        .execute(&pool)
        .await
        .expect_err("a pooled account carrying a merchant must be refused");

        let message = error.to_string();
        assert!(
            message.contains("ledger_entries_merchant_id_iff_merchant_payable"),
            "{account} must be refused by the pair CHECK: {message}"
        );
    }

    Ok(())
}

// ------------------------------- migration 0046 (the ledger ids' bound) ----

/// `id_length` on **both** ledger tables (migration 0046) refuses an id past
/// 64 characters, by name.
///
/// # Why this exists when `EXPECTED_DRIFT_CHANGES` already moved 192 -> 194
///
/// Added by the conventions review of RFC-0003 § 3. The +2 on that constant
/// is evidence that two single-column CHECKs appeared somewhere in the
/// schema; it is **not** evidence that these two appeared, and it is not
/// evidence that either fires. A later branch that dropped one of them and
/// added an unrelated single-column CHECK would leave the count at 194 and
/// nothing would notice. CLAUDE.md's rule is the one being followed here:
/// changed the schema, so apply it to a real Postgres and prove the
/// constraint fires.
///
/// Hand-written SQL for `a_merchant_payable_entry_must_name_its_merchant`'s
/// reason, one step stronger: no writer in this repository can produce either
/// row. `ledger_transactions.id` comes from `vpay_core::ids::
/// ledger_transaction_id`, which is 27 characters by construction, and
/// `ledger_entries.id` is derived from it by `vpay_db::ledger::entry_id` and
/// is 29 or 30. A case driven through the writer would pass whether or not
/// the CHECKs existed.
///
/// The entry row is written under a **legal** transaction id, so the refusal
/// can only be the entry's own `id_length` — a 65-character parent would have
/// failed one statement earlier and proved the wrong table's constraint.
#[tokio::test]
async fn an_over_long_ledger_id_is_refused_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_charge_for_ledger(&pool, "pi_ledger_length", "ch_ledger_length").await?;

    // 65 characters: one past the bound, which is the only length that tells
    // "the CHECK is there" from "the CHECK is there and off by one".
    let too_long = "l".repeat(65);
    let error = sqlx::query("INSERT INTO ledger_transactions (id, charge_id) VALUES ($1, $2)")
        .bind(&too_long)
        .bind("ch_ledger_length")
        .execute(&pool)
        .await
        .expect_err("a 65-character ledger transaction id must be refused");
    assert_eq!(
        error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::constraint),
        Some("id_length"),
        "the refusal must come from migration 0046's CHECK on ledger_transactions: {error}"
    );

    // And 64 is admitted, so the bound is inclusive the way every other
    // `id_length` in this schema is. This row is also the legal parent the
    // entry below needs.
    let at_the_bound = "l".repeat(64);
    sqlx::query("INSERT INTO ledger_transactions (id, charge_id) VALUES ($1, $2)")
        .bind(&at_the_bound)
        .bind("ch_ledger_length")
        .execute(&pool)
        .await
        .context("64 characters is inside the bound and must be admitted")?;

    let error = sqlx::query(
        "INSERT INTO ledger_entries \
             (id, transaction_id, account, direction, amount, currency_code, merchant_id) \
         VALUES ($1, $2, 'payer_clearing', 'debit', 100, 'XAF', NULL)",
    )
    .bind(&too_long)
    .bind(&at_the_bound)
    .execute(&pool)
    .await
    .expect_err("a 65-character ledger entry id must be refused");
    assert_eq!(
        error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::constraint),
        Some("id_length"),
        "the refusal must come from migration 0046's CHECK on ledger_entries: {error}"
    );

    // The shape migration 0046's header calls out: a caller that hand-built a
    // 64-character transaction id would derive a 66-character entry id and be
    // refused *here*, which is the outcome that header says is correct. This
    // is that sentence as an assertion rather than as a prediction.
    let derived = format!("{at_the_bound}_0");
    assert_eq!(derived.chars().count(), 66);
    let error = sqlx::query(
        "INSERT INTO ledger_entries \
             (id, transaction_id, account, direction, amount, currency_code, merchant_id) \
         VALUES ($1, $2, 'payer_clearing', 'debit', 100, 'XAF', NULL)",
    )
    .bind(&derived)
    .bind(&at_the_bound)
    .execute(&pool)
    .await
    .expect_err("the entry id derived from a 64-character transaction id must be refused");
    assert_eq!(
        error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::constraint),
        Some("id_length"),
        "a derived id past the bound must be refused by the same CHECK: {error}"
    );

    Ok(())
}

// -------------------------------------- RFC-0003 § 3: the refunds write ----
//
// The first code in this repository's history that writes a `refunds` row,
// moves the intent's refund counters, or posts to the ledger from a shipping
// path. Everything in this section drives `vpay_db`'s public seam — `Refunds`
// and `Settlement` through `vpay_db::connect` — and never a hand-written
// statement, because the subject is what the write path does and not what the
// schema permits.
//
// The two things each case is watching for, stated once here:
//
//   * the over-refund guard has to be the UPDATE, so that two concurrent
//     refunds serialize at the database. `docs/flows/ledger.md` § "When
//     refunds post" is explicit, and
//     `two_concurrent_refunds_race_and_the_database_refuses_the_second` is
//     the case; delete the `amount_refund_pending` increment from
//     `payment_intents::reserve_refund_in_tx` and it must fail.
//   * a ledger posting's merchant has to come from the intent, because no
//     constraint can check it — the merchant is three tables away and a CHECK
//     sees one row (migration 0045, `docs/flows/ledger.md` § Status).
//     `a_posting_is_attributed_to_the_intents_own_merchant_and_not_to_a_caller`
//     is the case.

/// Seeds a `succeeded` intent with a settled charge and a capture posting, by
/// driving the real settlement — not by writing the rows.
///
/// Every refund case below needs money to have been captured first, and
/// `Settlement::apply_succeeded` is the only thing in this repository that can
/// legitimately produce that state. Seeding it with `UPDATE payment_intents
/// SET status = 'succeeded'` would also make every assertion about
/// `amount_received` and about the capture posting vacuous.
///
/// Returns the intent id, the charge id and the amount captured.
async fn capture_through_the_settlement(
    pool: &PgPool,
    repositories: &std::sync::Arc<dyn vpay_db::Repositories>,
    merchant_id: &str,
    intent_id: &str,
    charge_id: &str,
    amount: i64,
) -> anyhow::Result<()> {
    insert_payment_intent(pool, intent_id, amount, 0, 0)
        .await
        .context("seeding the payment intent")?;
    if merchant_id != "merchant_1" {
        sqlx::query("UPDATE payment_intents SET merchant_id = $2 WHERE id = $1")
            .bind(intent_id)
            .bind(merchant_id)
            .execute(pool)
            .await
            .context("moving the intent onto its own tenant")?;
    }
    insert_charge(pool, charge_id, intent_id)
        .await
        .context("seeding the charge")?;
    // `amount = amount_received` is what `succeed_after_submission` writes, so
    // the charge has to be for the whole of it or the ledger and the intent
    // would disagree about what was captured.
    sqlx::query("UPDATE charges SET amount = $2 WHERE id = $1")
        .bind(charge_id)
        .bind(amount)
        .execute(pool)
        .await
        .context("matching the charge amount to the intent's")?;

    let settled = repositories
        .apply_succeeded(
            charge_id,
            None,
            &format!("evt_{}", charge_id.replace(['_'], "")),
            &serde_json::json!({}),
            None,
        )
        .await
        .context("the settlement must commit")?;
    anyhow::ensure!(settled.is_some(), "the charge was live, so it must settle");

    Ok(())
}

/// Builds the `NewRefund` a merchant's `POST /v1/refunds` will hand to
/// `Refunds::create` once Wave 3 routes it.
///
/// `provider_reference_id` is minted here rather than defaulted, because the
/// column is nullable and the crash-safety rule is the opposite of the
/// column's: the reference exists *before* any rail call, so a process that
/// dies mid-call leaves something to reconcile by
/// (`docs/flows/crash-safety.md`).
fn new_refund(id: &str, intent_id: &str, amount: i64) -> vpay_db::NewRefund {
    vpay_db::NewRefund {
        id: id.to_owned(),
        payment_intent_id: intent_id.to_owned(),
        amount,
        reason: Some("requested_by_customer".to_owned()),
        metadata: serde_json::json!({}),
        provider_reference_id: Uuid::new_v4(),
    }
}

/// The intent's three refund figures, as stored.
async fn refund_figures(pool: &PgPool, intent_id: &str) -> anyhow::Result<(i64, i64, i64)> {
    let row: (i64, i64, i64) = sqlx::query_as(
        "SELECT amount, amount_refunded, amount_refund_pending FROM payment_intents WHERE id = $1",
    )
    .bind(intent_id)
    .fetch_one(pool)
    .await
    .context("reading the intent's refund figures")?;
    Ok(row)
}

/// `Refunds::create` writes the row **and** the reservation in one
/// transaction, and the reservation is what the over-refund CHECK reads.
///
/// The first `refunds` INSERT this repository has ever issued from Rust
/// (migration `0017`'s own comment: "NOT WRITTEN OR READ BY ANY CODE IN THIS
/// REPOSITORY"), so this case is also where the columns that writer fills are
/// checked against the table for the first time.
///
/// **`currency_code` and `charge_id` are asserted against the intent's own**,
/// not against a value this test passed, because `NewRefund` carries neither:
/// a caller that could pass a currency could refund 2 000 EUR against a
/// 5 000 XAF capture and the schema would store it happily.
#[tokio::test]
async fn creating_a_refund_reserves_its_amount_against_the_intent() -> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_create",
        "ch_create",
        5_000,
    )
    .await?;

    let refund = vpay_db::Refunds::create(
        &*repositories,
        "merchant_1",
        &new_refund("re_create", "pi_create", 2_000),
    )
    .await
    .context("creating a refund against a succeeded intent must commit")?
    .context("the intent is this merchant's and is succeeded, so the create must find it")?;

    assert_eq!(refund.status, "pending");
    assert_eq!(refund.amount, 2_000);
    assert_eq!(
        refund.currency_code, "XAF",
        "the currency is the intent's, carried verbatim (docs/flows/money.md) — `NewRefund` has \
         no currency field for a caller to disagree with it"
    );
    assert_eq!(
        refund.fee, None,
        "no rail reports a refund fee to this repository, and the writer must not invent a zero \
         (issue #46)"
    );

    // The reservation, which is the half that is not visible on the object.
    assert_eq!(
        refund_figures(&pool, "pi_create").await?,
        (5_000, 0, 2_000),
        "amount_refund_pending must carry the reservation and amount_refunded must not move — a \
         pending refund has returned no money"
    );

    // The charge, derived from the intent inside the same transaction rather
    // than supplied.
    let charge_id: Option<String> =
        sqlx::query_scalar("SELECT charge_id FROM refunds WHERE id = 're_create'")
            .fetch_one(&pool)
            .await
            .context("reading the refund's charge")?;
    assert_eq!(
        charge_id.as_deref(),
        Some("ch_create"),
        "the refund must name the intent's own charge; it is the row a rail movement and a ledger \
         posting both hang off"
    );

    // And nothing has been posted: a pending refund moves no money.
    let postings: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .context("counting ledger transactions")?;
    assert_eq!(
        postings, 1,
        "exactly one — the capture. Creating a refund posts nothing, which is why the reservation \
         column exists (docs/flows/ledger.md § 'When refunds post')"
    );

    Ok(())
}

/// **The decisive case.** Two refunds of 3 000 against a 5 000 capture, issued
/// concurrently, and the second is refused **by the database** rather than by
/// a comparison in Rust.
///
/// # Why concurrency is the whole point
///
/// A read-then-check in the application passes this: both callers read
/// `amount_refunded = 0, amount_refund_pending = 0`, both compute `3 000 <=
/// 5 000`, and both write. `docs/flows/ledger.md` § "When refunds post" is
/// explicit that the guard must be the `UPDATE` itself, so that the second
/// writer blocks on the row lock MVCC already takes, re-evaluates
/// `no_over_refund` against the first writer's committed value, and fails.
///
/// # The mutation this case exists for
///
/// Delete `amount_refund_pending = amount_refund_pending + $3` from
/// `vpay_db::payment_intents::reserve_refund_in_tx` and this test must fail:
/// with nothing incrementing the column, the CHECK has nothing to refuse and
/// both refunds commit. That mutation was run on 2026-09-15 — see
/// `docs/status/verification/2026-09-15-refunds-write-path.md`.
///
/// # Why the two halves are asserted separately
///
/// "One of them failed" is not enough: a run where both failed, or where the
/// second failed for a connection error, would satisfy it. So the case
/// asserts exactly one success, the *kind* of the failure
/// (`DbError::OverRefund`, which is `409`/never-retry rather than the `503`
/// a `Query` would give a merchant), and the stored figures afterwards.
#[tokio::test]
async fn two_concurrent_refunds_race_and_the_database_refuses_the_second() -> anyhow::Result<()> {
    use vpay_core::Classify as _;

    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_race",
        "ch_race",
        5_000,
    )
    .await?;

    // 3 000 + 3 000 > 5 000, so exactly one of these may win. They are issued
    // on two connections out of the same pool and joined together, which is
    // what makes them race rather than queue.
    let a = new_refund("re_race_a", "pi_race", 3_000);
    let b = new_refund("re_race_b", "pi_race", 3_000);
    let first = vpay_db::Refunds::create(&*repositories, "merchant_1", &a);
    let second = vpay_db::Refunds::create(&*repositories, "merchant_1", &b);
    let (first, second) = tokio::join!(first, second);

    let outcomes = [first, second];
    let committed = outcomes.iter().filter(|r| r.is_ok()).count();
    let refused: Vec<&vpay_db::DbError> =
        outcomes.iter().filter_map(|r| r.as_ref().err()).collect();

    assert_eq!(
        committed, 1,
        "exactly one of two concurrent 3 000 refunds against a 5 000 capture may commit; got \
         {outcomes:?}"
    );
    assert_eq!(refused.len(), 1, "{outcomes:?}");

    let refusal = refused
        .first()
        .context("exactly one refusal, asserted above")?;
    assert!(
        matches!(refusal, vpay_db::DbError::OverRefund { payment_intent_id, .. }
            if payment_intent_id == "pi_race"),
        "the loser must be refused by no_over_refund and reported as an over-refund, not as a \
         storage failure: {refusal:?}"
    );
    // The classification is load-bearing and is the half a `matches!` alone
    // would not catch: `DbError::Query` (what an unclassified CHECK violation
    // becomes) is `Category::Storage`, i.e. `503` "retry" — on a refund, an
    // instruction to re-send a request that can never succeed.
    assert_eq!(refusal.category().http_status(), 409);
    assert_eq!(refusal.retry(), vpay_core::Retry::Never);
    assert_eq!(refusal.code(), "over_refund");

    // And the database is consistent with exactly one winner: 3 000 reserved,
    // nothing refunded yet, and one refund row.
    assert_eq!(
        refund_figures(&pool, "pi_race").await?,
        (5_000, 0, 3_000),
        "a second reservation must not have landed — 6 000 pending against a 5 000 capture is the \
         state no_over_refund exists to make unreachable"
    );
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM refunds")
        .fetch_one(&pool)
        .await
        .context("counting refunds")?;
    assert_eq!(
        rows, 1,
        "the losing transaction must roll back whole: its `refunds` row must not survive its \
         failed reservation"
    );

    Ok(())
}

/// A settled refund moves both intent counters, posts two balanced legs, and
/// leaves `amount_refunded + amount_refund_pending` where the CHECK expects
/// it.
///
/// This is the gap RFC-0003 § 3 names in its opening: before it,
/// `apply_refund_succeeded` flipped the refund row and updated the *invoice*,
/// so the intent's `amount_refunded` never moved and invariant 3 had no code
/// maintaining its left-hand side.
#[tokio::test]
async fn a_succeeded_refund_moves_both_counters_and_posts_a_balanced_transaction()
-> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_settled",
        "ch_settled",
        5_000,
    )
    .await?;
    vpay_db::Refunds::create(
        &*repositories,
        "merchant_1",
        &new_refund("re_settled", "pi_settled", 2_000),
    )
    .await?
    .context("the refund is created")?;

    let (refund, invoice) = repositories
        .apply_refund_succeeded("re_settled")
        .await
        .context("settling a pending refund must commit")?
        .context("the refund was pending, so it must settle")?;
    assert_eq!(refund.amount, 2_000);
    assert!(
        invoice.is_none(),
        "this intent pays no invoice, which is the normal case"
    );

    assert_eq!(
        refund_figures(&pool, "pi_settled").await?,
        (5_000, 2_000, 0),
        "the reservation is consumed and amount_refunded grows by the same amount; the pair must \
         move together or no_over_refund sees a sum that is briefly wrong"
    );

    // Two ledger transactions now: the capture and the refund. The refund's
    // legs are the two `docs/flows/ledger.md` § Postings tabulates — merchant
    // debited, payer clearing credited — and there is no fee leg, because
    // issue #46's decision is that a refund fee posts nothing.
    let legs: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT e.account::TEXT, e.direction::TEXT, e.amount, e.merchant_id \
         FROM ledger_entries e JOIN ledger_transactions t ON t.id = e.transaction_id \
         WHERE e.amount = 2000 ORDER BY e.id",
    )
    .fetch_all(&pool)
    .await
    .context("reading the refund's legs back")?;
    assert_eq!(
        legs,
        vec![
            (
                "merchant_payable".to_owned(),
                "debit".to_owned(),
                2_000,
                Some("merchant_1".to_owned())
            ),
            (
                "payer_clearing".to_owned(),
                "credit".to_owned(),
                2_000,
                None
            ),
        ],
        "two legs, never three: the rail's refund fee is reported on the object and posted to no \
         account (issue #46)"
    );

    // Invariant 2, through the SQL implementation: 5 000 captured (no
    // platform fee exists in this schema, so the capture is two legs) less
    // 2 000 refunded.
    assert_eq!(
        repositories
            .merchant_payable_balance("merchant_1", "XAF")
            .await?,
        3_000,
        "balance(merchant_payable) = Σ captures − Σ fees − Σ refunds"
    );

    // Invariant 1 over every row either posting wrote, read back out of
    // Postgres.
    let (debits, credits): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(amount) FILTER (WHERE direction = 'debit'), 0)::BIGINT, \
                COALESCE(SUM(amount) FILTER (WHERE direction = 'credit'), 0)::BIGINT \
         FROM ledger_entries",
    )
    .fetch_one(&pool)
    .await
    .context("summing every leg")?;
    assert_eq!((debits, credits), (7_000, 7_000));

    Ok(())
}

/// A refund whose `currency_code` is not its intent's is **refused**, and the
/// whole settlement rolls back.
///
/// # What the schema does not stop, and why that matters
///
/// `refunds.currency_code` is a real column whose only constraint is the
/// foreign key onto `currencies` (migration `0017`). Nothing ties it to the
/// intent's; the two agree today only because `vpay_db::Refunds::create` is
/// the sole writer and derives it from the intent. Before 2026-09-16,
/// `settlement::post_refund` built its ledger legs from the *intent's*
/// currency because `SettledRefund` carried none — so a second writer would
/// have rendered `EUR` on the refund object and posted `XAF` legs, and
/// `vpay_ledger::Transaction::validate` would not have said a word: it
/// balances each currency on its own book, and every leg in the same wrong
/// currency balances perfectly.
///
/// That "no caller can reach it" reasoning is exactly what produced the
/// mixed-currency ledger defect earlier on this branch, where it was true
/// right up until the same branch added the writer.
///
/// # Why refusal, and not simply posting in the refund's own currency
///
/// By the time the posting is built, `apply_refund_succeeded` has already
/// added the refund's `amount` to `payment_intents.amount_refunded` and to
/// `invoices.amount_refunded`, both denominated in the intent's currency and
/// neither looking at a currency at all. On a mismatch there is therefore no
/// correct posting to make in *either* code — so the settlement aborts whole
/// and the refund stays `pending` for a human. This case is what pins that.
///
/// # This test is a second writer of `refunds`, deliberately
///
/// The row is inserted with hand-written SQL because `vpay_db::NewRefund` has
/// no `currency_code` field to diverge with — see its docs, which is the same
/// reason a merchant cannot cause this error. The reservation is set by hand
/// for the same reason: `Refunds::create` writes the row and the reservation
/// in one transaction and would have written a currency that agrees.
#[tokio::test]
async fn a_refund_whose_currency_disagrees_with_its_intent_is_refused_and_posts_nothing()
-> anyhow::Result<()> {
    use vpay_core::Classify as _;

    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_mixed",
        "ch_mixed",
        5_000,
    )
    .await?;

    sqlx::query(
        "INSERT INTO refunds (id, payment_intent_id, amount, currency_code, status, metadata) \
         VALUES ('re_mixed', 'pi_mixed', 2000, 'EUR', 'pending', '{}'::jsonb)",
    )
    .execute(&pool)
    .await
    .context("the divergent writer inserts a EUR refund against an XAF intent")?;
    sqlx::query("UPDATE payment_intents SET amount_refund_pending = 2000 WHERE id = 'pi_mixed'")
        .execute(&pool)
        .await
        .context("the reservation Refunds::create would have taken")?;

    // The premise, asserted rather than assumed: the database really did
    // accept a refund in a currency that is not its intent's. If a future
    // migration ties the two together with a constraint, this insert starts
    // failing above and the rest of this case becomes moot — which is the
    // outcome we would want, and it should be visible rather than silent.
    let codes: (String, String) = sqlx::query_as(
        "SELECT r.currency_code, p.currency_code FROM refunds r \
         JOIN payment_intents p ON p.id = r.payment_intent_id WHERE r.id = 're_mixed'",
    )
    .fetch_one(&pool)
    .await
    .context("reading the two currency codes back")?;
    assert_eq!(
        (codes.0.as_str(), codes.1.as_str()),
        ("EUR", "XAF"),
        "the premise of this test is that nothing in the schema stops the two from diverging"
    );

    let legs_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries")
        .fetch_one(&pool)
        .await
        .context("counting the capture's legs")?;

    let error = repositories
        .apply_refund_succeeded("re_mixed")
        .await
        .expect_err("a refund denominated in a currency that is not its intent's must be refused");

    assert!(
        matches!(
            &error,
            vpay_db::DbError::RefundCurrencyMismatch {
                refund_id,
                refund_currency,
                payment_intent_id,
                intent_currency,
            } if refund_id == "re_mixed"
                && refund_currency == "EUR"
                && payment_intent_id == "pi_mixed"
                && intent_currency == "XAF"
        ),
        "the refusal must name both codes and both objects, and the refund's must be read off \
         the refund row rather than off the intent: {error:?}"
    );

    // Internal, not Conflict or InvalidRequest. `NewRefund` has no
    // `currency_code` field, so no request a merchant can send produces this;
    // blaming the caller with a `409` would point an operator at the only
    // party who could not have caused it, and `Storage`'s "retry" would have
    // the worker re-run a settlement that fails identically forever.
    assert_eq!(error.category(), vpay_core::Category::Internal);
    assert_eq!(error.code(), "refund_currency_mismatch");

    // Nothing was posted — not two legs in the wrong currency, and not a
    // compensating pair that nets to zero. Both would satisfy invariant 1.
    let legs_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries")
        .fetch_one(&pool)
        .await
        .context("counting legs after the refusal")?;
    assert_eq!(
        legs_after, legs_before,
        "the refused settlement must post no ledger entry at all"
    );
    let eur_legs: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries WHERE currency_code = 'EUR'")
            .fetch_one(&pool)
            .await
            .context("looking for a leg in the refund's currency")?;
    assert_eq!(
        eur_legs, 0,
        "a EUR leg would be a merchant_payable balance going negative in a currency nothing was \
         ever captured in"
    );

    // And the rest of the transaction rolled back with it: the refund is
    // still `pending`, so the poll job will see it again, and both intent
    // counters are exactly where the reservation left them.
    let status: String = sqlx::query_scalar("SELECT status FROM refunds WHERE id = 're_mixed'")
        .fetch_one(&pool)
        .await
        .context("reading the refund's status back")?;
    assert_eq!(
        status, "pending",
        "the compare-and-swap out of `pending` must roll back with the posting it could not make"
    );
    assert_eq!(
        refund_figures(&pool, "pi_mixed").await?,
        (5_000, 0, 2_000),
        "`amount_refunded` must not have absorbed 2 000 EUR into an XAF total, and the \
         reservation must still be held"
    );

    Ok(())
}

/// A failed refund releases the reservation, leaves `amount_refunded` alone,
/// and **posts nothing**.
///
/// The last clause is the one worth a test: `docs/flows/ledger.md` § "When
/// refunds post" says a failure needs no reversal entry *because nothing was
/// posted*, and that sentence is only true if the failure path really does
/// write no ledger row. A compensating pair of legs that netted to zero would
/// satisfy invariants 1 and 2 and still be wrong — a ledger claiming money
/// moved twice when it never moved at all.
#[tokio::test]
async fn a_failed_refund_releases_the_reservation_and_posts_nothing() -> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_failed",
        "ch_failed",
        5_000,
    )
    .await?;
    vpay_db::Refunds::create(
        &*repositories,
        "merchant_1",
        &new_refund("re_failed", "pi_failed", 2_000),
    )
    .await?
    .context("the refund is created")?;
    assert_eq!(refund_figures(&pool, "pi_failed").await?, (5_000, 0, 2_000));

    let failed = repositories
        .apply_refund_failed(
            "re_failed",
            "payee_account_blocked",
            "the payee wallet is blocked",
        )
        .await
        .context("failing a pending refund must commit")?
        .context("the refund was pending, so it must move")?;
    assert_eq!(failed.amount, 2_000);

    assert_eq!(
        refund_figures(&pool, "pi_failed").await?,
        (5_000, 0, 0),
        "the reservation goes back and amount_refunded does not move — a failed refund is not a \
         succeeded one, which is what keeps invariant 3 true"
    );

    let (status, code, raw): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT status, failure_code, failure_raw FROM refunds WHERE id = $1")
            .bind("re_failed")
            .fetch_one(&pool)
            .await
            .context("reading the failed refund back")?;
    assert_eq!(status, "failed");
    assert_eq!(code.as_deref(), Some("payee_account_blocked"));
    assert_eq!(raw.as_deref(), Some("the payee wallet is blocked"));

    // The capture, and nothing else. This is the assertion the section header
    // calls out: a failure posts NOTHING, not a pair of legs that cancel.
    let postings: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .context("counting ledger transactions")?;
    assert_eq!(
        postings, 1,
        "exactly one — the capture. A failed refund writes no ledger row at all"
    );
    assert_eq!(
        repositories
            .merchant_payable_balance("merchant_1", "XAF")
            .await?,
        5_000,
        "the merchant is owed the whole capture again"
    );

    // And the refund can be settled no second time: its compare-and-swap out
    // of `pending` has already fired.
    assert!(
        repositories
            .apply_refund_succeeded("re_failed")
            .await?
            .is_none(),
        "a failed refund is not pending, so settling it must write nothing and answer Ok(None)"
    );

    Ok(())
}

/// `docs/flows/ledger.md` invariant 3 — `amount_refunded` equals the sum of
/// succeeded refunds for that intent — after two partials and one failure.
///
/// The failure is in the sequence on purpose: an implementation that
/// maintained `amount_refunded` by adding every refund it saw, rather than
/// every refund that *succeeded*, passes a two-partial version of this case
/// and fails this one.
#[tokio::test]
async fn amount_refunded_is_the_sum_of_succeeded_refunds_after_two_partials() -> anyhow::Result<()>
{
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_partials",
        "ch_partials",
        5_000,
    )
    .await?;

    for (id, amount) in [("re_p1", 1_200_i64), ("re_p2", 800), ("re_p3", 500)] {
        vpay_db::Refunds::create(
            &*repositories,
            "merchant_1",
            &new_refund(id, "pi_partials", amount),
        )
        .await?
        .with_context(|| format!("creating {id}"))?;
    }
    repositories.apply_refund_succeeded("re_p1").await?;
    repositories.apply_refund_succeeded("re_p2").await?;
    repositories
        .apply_refund_failed(
            "re_p3",
            "payee_account_blocked",
            "the payee wallet is blocked",
        )
        .await?;

    let (amount, refunded, pending) = refund_figures(&pool, "pi_partials").await?;

    // The right-hand side of invariant 3, computed from the refund rows
    // rather than from the counter under test.
    let succeeded: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount), 0)::BIGINT FROM refunds \
         WHERE payment_intent_id = $1 AND status = 'succeeded'",
    )
    .bind("pi_partials")
    .fetch_one(&pool)
    .await
    .context("summing the succeeded refunds")?;

    assert_eq!(
        refunded, succeeded,
        "invariant 3: amount_refunded must equal Σ succeeded refunds, and the 500 that failed \
         must be in neither"
    );
    assert_eq!((amount, refunded, pending), (5_000, 2_000, 0));

    // And the ledger agrees: two refund postings, not three.
    assert_eq!(
        repositories
            .merchant_payable_balance("merchant_1", "XAF")
            .await?,
        3_000
    );

    Ok(())
}

/// A ledger posting is attributed to the merchant the **intent** names, and
/// there is no way for a caller to say otherwise.
///
/// # Why this needs a test at all
///
/// `ledger_entries.merchant_id` is denormalised, and migration `0045` states
/// the cost in its own header: nothing constrains it to agree with the
/// merchant of the charge its transaction names. No SQL constraint can — the
/// fact is three tables away and a row-level CHECK sees one row — and
/// `ledger::post_in_tx` does not check either; it binds whatever the
/// `AccountKind::MerchantPayable` was built with. `docs/flows/ledger.md`
/// § Status calls it a **call-site obligation**, and this case is the only
/// thing that discharges it.
///
/// # Why it would fail if a caller-supplied merchant were threaded through
///
/// Two merchants are captured and refunded in the same database, and the
/// assertions are cross-merchant: merchant 2's balance must be its own
/// capture untouched by merchant 1's refund, and *every* `merchant_payable`
/// row must name the merchant of the intent behind its charge — checked by a
/// join back through `ledger_transactions -> charges -> payment_intents`,
/// which is the derivation the column exists to avoid depending on. A
/// `Settlement` that took a merchant id from its caller would let merchant
/// 1's settlement credit merchant 2, and that join is what catches it; the
/// balances alone would not, because a consistent mix-up moves both numbers.
#[tokio::test]
async fn a_posting_is_attributed_to_the_intents_own_merchant_and_not_to_a_caller()
-> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(&pool, &repositories, "merchant_1", "pi_a1", "ch_a1", 5_000)
        .await?;
    capture_through_the_settlement(&pool, &repositories, "merchant_2", "pi_a2", "ch_a2", 20_000)
        .await?;

    vpay_db::Refunds::create(
        &*repositories,
        "merchant_1",
        &new_refund("re_a1", "pi_a1", 2_000),
    )
    .await?
    .context("merchant 1's refund")?;
    repositories.apply_refund_succeeded("re_a1").await?;

    // Every merchant_payable row, joined back to the merchant its charge's
    // intent names. A row where the two disagree is the defect; there must be
    // none.
    let mismatches: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT e.id, e.merchant_id, p.merchant_id \
         FROM ledger_entries e \
         JOIN ledger_transactions t ON t.id = e.transaction_id \
         JOIN charges c ON c.id = t.charge_id \
         JOIN payment_intents p ON p.id = c.payment_intent_id \
         WHERE e.account = 'merchant_payable' AND e.merchant_id IS DISTINCT FROM p.merchant_id",
    )
    .fetch_all(&pool)
    .await
    .context("joining every posting back to the merchant of its charge's intent")?;
    assert!(
        mismatches.is_empty(),
        "a merchant_payable posting is attributed to a merchant the charge does not belong to. \
         No constraint can catch this (migration 0045); the call site is the only guarantor, and \
         it must derive the merchant from the intent it settled: {mismatches:?}"
    );

    // And there is at least one row to have got wrong — an empty ledger would
    // satisfy the assertion above vacuously.
    let payable_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_entries WHERE account = 'merchant_payable'",
    )
    .fetch_one(&pool)
    .await
    .context("counting merchant_payable rows")?;
    assert_eq!(
        payable_rows, 3,
        "two captures and one refund, each with one merchant_payable leg"
    );

    // The balances, which is the number a mix-up would move.
    assert_eq!(
        repositories
            .merchant_payable_balance("merchant_1", "XAF")
            .await?,
        3_000
    );
    assert_eq!(
        repositories
            .merchant_payable_balance("merchant_2", "XAF")
            .await?,
        20_000,
        "merchant 2 was never refunded; merchant 1's refund is not merchant 2's"
    );

    Ok(())
}

/// A refund request for another merchant's intent is indistinguishable from a
/// request for an intent that does not exist — and neither reserves anything.
///
/// `Refunds::create` is merchant-scoped in SQL
/// (`payment_intents::reserve_refund_in_tx`'s `WHERE merchant_id = $1`), for
/// the reason this module's reads are: a caller that never learns the intent
/// exists cannot leak that it does. Asserting the *reservation* as well as
/// the answer is what makes this more than a `None` check — a scope applied
/// after the increment would answer `None` and still have moved the column.
#[tokio::test]
async fn a_refund_against_another_merchants_intent_is_refused_and_reserves_nothing()
-> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_tenant",
        "ch_tenant",
        5_000,
    )
    .await?;

    let refused = vpay_db::Refunds::create(
        &*repositories,
        "merchant_2",
        &new_refund("re_tenant", "pi_tenant", 1_000),
    )
    .await
    .context("the read must not error; it must answer None")?;
    assert!(
        refused.is_none(),
        "another tenant's intent must be indistinguishable from a missing one"
    );

    // An intent that does not exist at all answers identically.
    assert!(
        vpay_db::Refunds::create(
            &*repositories,
            "merchant_1",
            &new_refund("re_ghost", "pi_nonexistent", 1_000),
        )
        .await?
        .is_none()
    );

    assert_eq!(
        refund_figures(&pool, "pi_tenant").await?,
        (5_000, 0, 0),
        "a refused create must leave the intent exactly as it found it"
    );
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM refunds")
        .fetch_one(&pool)
        .await
        .context("counting refunds")?;
    assert_eq!(rows, 0);

    Ok(())
}

/// Cancelling a `pending` refund releases its reservation, posts nothing and
/// frees the amount for a later refund.
///
/// The last clause is what makes the release real rather than cosmetic: after
/// the cancellation the intent must accept a fresh refund for the *whole*
/// capture, which it could not if the reservation were still held.
///
/// # The premise this case has to build, since 2026-09-16
///
/// `cancel_in_tx` refuses a refund younger than `vpay-db`'s private
/// `CREATE_IN_FLIGHT_WINDOW_SECONDS` (60 s), because a young
/// `pending` refund with no `provider_requests` row is indistinguishable from
/// a create that is still running and may be about to instruct a rail. A
/// refund created and cancelled in the same breath — which is what this case
/// did until the merge of wave 3 — therefore answers `Ok(None)`, and the
/// subject below is never reached.
///
/// So the refund is aged past that window first, exactly as the route-level
/// twin does (`a_pending_refund_cancels_once_and_gives_its_reservation_back`
/// in `refunds.rs`, via its harness's `age_past_the_cancel_window`). Nothing
/// below is weakened by it; the opposite, in fact — the `merchant_2` refusal
/// underneath is only about tenancy once the age predicate can no longer be
/// the thing refusing it.
#[tokio::test]
async fn canceling_a_pending_refund_releases_its_reservation() -> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_cancel",
        "ch_cancel",
        5_000,
    )
    .await?;
    vpay_db::Refunds::create(
        &*repositories,
        "merchant_1",
        &new_refund("re_cancel", "pi_cancel", 5_000),
    )
    .await?
    .context("reserving the whole capture")?;
    assert_eq!(refund_figures(&pool, "pi_cancel").await?, (5_000, 0, 5_000));

    // Past the in-flight window — see this case's docs. Ninety seconds, the
    // same figure `refunds.rs`'s harness uses, against a sixty-second window
    // measured by Postgres's own `now()` at both ends.
    sqlx::query(
        "UPDATE refunds SET created_at = now() - interval '90 seconds' \
         WHERE id = $1 AND status = 'pending'",
    )
    .bind("re_cancel")
    .execute(&pool)
    .await
    .context("aging the refund past the cancel window")?;

    // Another merchant cannot cancel it, and the failed attempt releases
    // nothing.
    assert!(
        vpay_db::Refunds::cancel(&*repositories, "merchant_2", "re_cancel")
            .await?
            .is_none(),
        "the cancel is merchant-scoped in SQL, exactly as the create is"
    );
    assert_eq!(refund_figures(&pool, "pi_cancel").await?, (5_000, 0, 5_000));

    let canceled = vpay_db::Refunds::cancel(&*repositories, "merchant_1", "re_cancel")
        .await
        .context("cancelling a pending refund must commit")?
        .context("the refund is this merchant's and is pending")?;
    assert_eq!(canceled.status, "canceled");

    assert_eq!(
        refund_figures(&pool, "pi_cancel").await?,
        (5_000, 0, 0),
        "the reservation goes back and amount_refunded does not move"
    );
    let postings: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .context("counting ledger transactions")?;
    assert_eq!(
        postings, 1,
        "exactly one — the capture. Nothing was posted for the refund, so there is nothing to \
         reverse"
    );

    // Cancelling twice is `Ok(None)` and does not release a second time,
    // which would drive `amount_refund_pending` negative if the decrement
    // were not a compare-and-swap.
    assert!(
        vpay_db::Refunds::cancel(&*repositories, "merchant_1", "re_cancel")
            .await?
            .is_none()
    );
    assert_eq!(refund_figures(&pool, "pi_cancel").await?, (5_000, 0, 0));

    // And the released amount is genuinely available again.
    vpay_db::Refunds::create(
        &*repositories,
        "merchant_1",
        &new_refund("re_after", "pi_cancel", 5_000),
    )
    .await?
    .context("the whole capture must be refundable again after the cancellation")?;
    assert_eq!(refund_figures(&pool, "pi_cancel").await?, (5_000, 0, 5_000));

    Ok(())
}

/// The capture posting `Settlement::apply_succeeded` now makes, and the fact
/// that it is **two legs and not three**.
///
/// `docs/flows/ledger.md` § Postings tabulates a three-leg capture when a
/// platform fee is charged. vpay charges none: no column in this schema holds
/// a capture-time platform fee and no configuration computes one, so the
/// shipping path passes `None` and posts two legs. That is a fact about the
/// repository rather than a simplification, and asserting it here is what
/// stops a future fee model landing silently — a third leg appears and this
/// case says so.
///
/// It also pins the direction convention: the payer's clearing account is
/// *debited* the gross and the merchant *credited*, so
/// `balance(merchant_payable) = Σ credit − Σ debit` is positive for money the
/// merchant received.
#[tokio::test]
async fn a_settled_charge_posts_its_capture_in_the_same_transaction() -> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    capture_through_the_settlement(
        &pool,
        &repositories,
        "merchant_1",
        "pi_capture",
        "ch_capture",
        5_000,
    )
    .await?;

    let legs: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT account::TEXT, direction::TEXT, amount, merchant_id FROM ledger_entries \
         ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .context("reading the capture's legs")?;
    assert_eq!(
        legs,
        vec![
            ("payer_clearing".to_owned(), "debit".to_owned(), 5_000, None),
            (
                "merchant_payable".to_owned(),
                "credit".to_owned(),
                5_000,
                Some("merchant_1".to_owned())
            ),
        ],
        "two legs, because nothing in this schema holds a capture-time platform fee. A third leg \
         here means a fee model landed and docs/flows/ledger.md invariant 2 needs re-reading"
    );

    // The transaction is attributed to the charge that was settled, and its
    // id is a minted `lt_…` rather than anything composed at the call site.
    let (transaction_id, charge_id): (String, String) =
        sqlx::query_as("SELECT id, charge_id FROM ledger_transactions")
            .fetch_one(&pool)
            .await
            .context("reading the capture transaction")?;
    assert_eq!(charge_id, "ch_capture");
    assert!(
        vpay_core::ids::is_well_formed(vpay_core::ids::LEDGER_TRANSACTION_PREFIX, &transaction_id),
        "the id must come from the minter: it is what makes `{{transaction_id}}_{{index}}` \
         unambiguous across two transactions (see vpay_core::ids). Got {transaction_id}"
    );

    // Settling the same charge again writes nothing — the compare-and-swap on
    // the charge is what keeps invariant 4 ("exactly one capture transaction
    // per succeeded charge") true, and it is the only thing that does, since
    // a minted id cannot be a second guard.
    assert!(
        repositories
            .apply_succeeded(
                "ch_capture",
                None,
                "evt_second_attempt",
                &serde_json::json!({}),
                None
            )
            .await?
            .is_none(),
        "the charge is no longer live"
    );
    let postings: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .context("counting ledger transactions")?;
    assert_eq!(
        postings, 1,
        "invariant 4: exactly one capture transaction for this charge"
    );

    Ok(())
}

/// Invariant 4 under **concurrency**: two settlements racing the same charge
/// post exactly one capture, and the loser writes nothing at all.
///
/// # Why the sequential case is not enough
///
/// `a_settled_charge_posts_its_capture_in_the_same_transaction` settles twice
/// in sequence, which proves the compare-and-swap refuses a charge that is
/// *already* `succeeded`. That is not the shape production produces. A poll
/// job and a rail callback can reach `apply_succeeded` for the same charge at
/// the same moment, with neither able to see the other's uncommitted write,
/// and `docs/flows/ledger.md` § Status states that the charge
/// compare-and-swap is the **only** guard there is — the transaction id is
/// minted, so `ledger_transactions_pkey` cannot be a second one. A guard that
/// held only when the two calls were ordered would leave the invariant
/// resting on nothing at the one moment it is asked to hold.
///
/// # The two event ids are deliberately different
///
/// A shared `event_id` would make `events_pkey` refuse the loser, and the
/// case would pass with the charge guard doing nothing. Distinct ids remove
/// that accidental second guard, so the only thing standing between this
/// database and two capture postings for one 5 000 XAF charge is
/// `WHERE id = $1 AND state IN (…)` re-evaluating against the winner's
/// committed row.
///
/// # The mutation it exists for
///
/// Widen that `WHERE` to `WHERE id = $1` and this case must fail: both
/// settlements commit, the ledger holds two captures, and
/// `merchant_payable_balance` answers 10 000 for a 5 000 capture.
#[tokio::test]
async fn two_settlements_racing_one_charge_post_exactly_one_capture() -> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    insert_payment_intent(&pool, "pi_double", 5_000, 0, 0).await?;
    insert_charge(&pool, "ch_double", "pi_double").await?;

    let data = serde_json::json!({});
    let left = repositories.apply_succeeded("ch_double", None, "evt_double_left", &data, None);
    let right = repositories.apply_succeeded("ch_double", None, "evt_double_right", &data, None);
    let (left, right) = tokio::join!(left, right);

    let settled =
        usize::from(matches!(&left, Ok(Some(_)))) + usize::from(matches!(&right, Ok(Some(_))));
    assert_eq!(
        settled, 1,
        "exactly one of two racing settlements may take the charge terminal: {left:?} {right:?}"
    );
    let refused = usize::from(matches!(&left, Ok(None))) + usize::from(matches!(&right, Ok(None)));
    assert_eq!(
        refused, 1,
        "the loser's answer must be Ok(None) — 'already settled, nothing written' — and not a \
         failure a worker would retry: {left:?} {right:?}"
    );

    // Invariant 4, in the database: one capture transaction for this charge.
    let postings: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .context("counting ledger transactions")?;
    assert_eq!(
        postings, 1,
        "invariant 4 under concurrency: exactly one capture transaction per succeeded charge"
    );
    let legs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_entries")
        .fetch_one(&pool)
        .await
        .context("counting ledger entries")?;
    assert_eq!(legs, 2, "two legs, and the loser contributed none");

    // The number a double posting would move, asserted on its own: a ledger
    // with two captures balances per transaction and still tells the merchant
    // it is owed twice what was taken.
    assert_eq!(
        repositories
            .merchant_payable_balance("merchant_1", "XAF")
            .await?,
        5_000,
        "balance(merchant_payable) must be the one capture, not two"
    );

    // And the loser wrote nothing else either: one event, not two.
    let events: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM events")
        .fetch_one(&pool)
        .await
        .context("counting events")?;
    assert_eq!(
        events, 1,
        "the loser's event id is its own, so a second row here would mean its whole transaction \
         committed"
    );

    Ok(())
}

/// The idempotency trap, through the **real** `UnitOfWork` seam: a caller that
/// swallows a `UniqueViolation` and commits anyway is handed
/// `TxOutcome::Commit` while everything it wrote is discarded.
///
/// `vpay_db::ledger`'s own test module measures this for a duplicate ledger
/// posting; this one measures it for a duplicate `event_id`, which is a write
/// a consumer of this crate can actually reach. The point of having both is
/// that **it is a property of every write in `vpay-db`**, not of the ledger:
/// Postgres aborts a transaction at the first failed statement and turns the
/// following `COMMIT` into a `ROLLBACK` without raising, so
/// `UnitOfWork::transaction`'s `pending.commit()` returns `Ok` and the closure's
/// answer comes back as a commit.
///
/// It is pinned here because "catch the duplicate and carry on — it was
/// already written" is the natural reading of an idempotency key, and it is
/// the one reading that must not be taken inside the transaction that raised
/// it. A settlement that may run twice has to abandon and re-read, or take a
/// `SAVEPOINT`.
#[tokio::test]
async fn swallowing_a_duplicate_write_inside_a_transaction_discards_the_whole_transaction()
-> anyhow::Result<()> {
    use vpay_db::{TxOutcome, UnitOfWork as _};

    let (_container, pool, url) = migrated_postgres_with_url().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;
    insert_payment_intent(&pool, "pi_swallow", 5_000, 0, 0).await?;

    let repositories = vpay_db::connect(&url)
        .await
        .context("the repositories connect to the container")?;

    let event = |id: &str| vpay_db::NewEvent {
        id: id.to_owned(),
        merchant_id: "merchant_1".to_owned(),
        livemode: false,
        event_type: "payment_intent.succeeded".to_owned(),
        object_id: "pi_swallow".to_owned(),
        data: serde_json::json!({}),
    };

    let outcome = repositories
        .transaction(move |tx| {
            Box::pin(async move {
                // A good write.
                tx.insert_in_tx(&event("evt_swallow_first")).await?;
                // ... and a duplicate, swallowed the way an "already written,
                // that is fine" branch would.
                let duplicate = tx.insert_in_tx(&event("evt_swallow_first")).await;
                assert!(
                    matches!(duplicate, Err(vpay_db::DbError::UniqueViolation { .. })),
                    "{duplicate:?}"
                );
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
            })
        })
        .await
        .context("committing an aborted transaction does not report an error")?;

    assert!(
        matches!(outcome, TxOutcome::Commit(())),
        "the caller is told it committed"
    );

    let events: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM events")
        .fetch_one(&pool)
        .await
        .context("counting events")?;
    assert_eq!(
        events, 0,
        "... and nothing was written, including the row that succeeded. A duplicate must not be \
         swallowed inside the transaction that raised it."
    );

    Ok(())
}

// -------------------------------------------- schemas/vpay.cstack drift ----
//
// Everything below measures one thing: how far `schemas/vpay.cstack` is from
// the database `backends/migrations/*.sql` actually builds. Until this test
// landed, that distance was a paragraph in `docs/status.md` written from
// reading both files — "content remains a design sketch" — and nothing ran
// that could have contradicted it.
//
// The tool is `cratestack migrate baseline --strict`
// (https://cratestack.dev/tooling/migrate-baseline). Its normal job is
// adoption: introspect a live database, report how it differs from the
// schema, write a snapshot from what it found. `--strict` inverts the exit
// condition — "Fail (non-zero exit, no writes) if any drift is found … For
// teams that want baselining to double as a 'prove the schema already
// matches' CI gate" — which is what makes it usable as a measurement here.
// vpay is not adopting anything: `backends/migrations/*.sql` is the
// authoritative schema and the `.cstack` file is excluded from the build
// graph (`docs/status.md`, "CrateStack"). What this test wants is the
// report, and `--strict`'s promise that producing it changed nothing.

/// Pending drift changes between `schemas/vpay.cstack` and a freshly migrated
/// vpay database, as counted by `cratestack migrate baseline --strict`.
///
/// **Measured, not chosen**, against `cratestack-cli 0.12.0` and
/// `postgres:16-alpine` — `docs/plans/exp13-notes/opus.md` has the full
/// transcript for the original 2026-09-05 measurement, taken at 0.11.1.
///
/// **Unmoved by the CLI itself going 0.11.1 -> 0.12.0 on 2026-09-07**, and
/// re-derived rather than assumed: this test ran against a fresh
/// `postgres:16-alpine` with the 0.12.0 binary on `PATH` and printed
/// `cratestack CLI under test: 0.12.0 (justfile pins 0.12.0)` above
/// `drift detected in 16 table(s)/view(s) (101 change(s) total)`. A version
/// bump is the one change that could move this number without anybody
/// touching the schema — introspection or the report growing a case — so
/// "unchanged" is worth a line here rather than silence. The four
/// upstream files this measurement depends on (`ir.rs`,
/// `introspect/postgres/{mod,tables,types}.rs`, `migrate/drift_report.rs`)
/// are byte-identical between the two releases, which is why.
///
/// **This number must
/// move when the schema grows.** It is the size of the gap between a design
/// sketch and the migrations that outran it, so a commit that closes part of
/// that gap and leaves this constant alone has changed the schema without
/// measuring the change; the test failing is the intended way to find that
/// out.
///
/// **86 -> 85 on 2026-09-06**, when `schemas/vpay.cstack` gained
/// `model DisabledClient` and `vpay-db` started reading `disabled_clients`
/// through CrateStack. One `table … is not declared in the schema` line went
/// away and nothing replaced it, so `disabled_clients` left the report
/// entirely and `EXPECTED_DRIFTED_RELATIONS` fell with it. That the count
/// moved at all is a fact about the *default*, and it was the second thing
/// tried: `@default(dbgenerated())` on `disabled_at` swaps the missing-table
/// line for a `column disabled_at default value differs` line and leaves the
/// total at exactly 86 — a whole table entering the schema, invisible here.
/// `@default(now())` compares equal to the live `now()` and is why this
/// number moved (`docs/plans/exp14-notes/opus.md`). The set assertion below
/// is what caught the first spelling; keep both.
///
/// **Unmoved by migration 0031 on 2026-09-06**, re-measured with this test on
/// the tree rebased onto issue #46. A stationary number here can mean either
/// "the schema did not change" or "the report stopped looking", so the reason
/// is recorded rather than assumed: `0031_refunds-fee.sql` adds `refunds.fee`
/// to a table `schemas/vpay.cstack` does not declare at all, and an undeclared
/// table contributes exactly one `table ... is not declared in the schema`
/// line whatever its column count. The schema therefore grew by a column and
/// this total did not move. `refunds.fee` is `numeric`, which cratestack maps,
/// so it did not enter the unmappable block either.
///
/// **85 -> 84 on 2026-09-06**, by migration 0032, and *which* of that
/// migration's three changes moved it is the finding worth carrying, because
/// two of the three moved nothing:
///
///   * `currencies.exponent` `INT` -> `BIGINT` is the whole of the -1. The
///     column was in the trailing "could not confidently map" block, so the
///     schema's declaration of it read as `column exponent is declared in
///     the schema but does not exist in the live database`. `Int` emits
///     `int8` and the introspector refuses to map `int4` back onto it
///     deliberately, so an `INT` column is not a narrower `Int` — it is a
///     column the comparison cannot see. `EXPECTED_UNMAPPABLE_COLUMNS` falls
///     by one for the same reason, which is the direction that matters: the
///     count fell because the report is comparing *more*, not less.
///   * Renaming the two hand-named `currencies` CHECKs to the generator's
///     `<table>_<column>_<validator>_check` spelling moved **nothing**.
///     `diff/checks.rs` matches by name first and then compares kinds, and
///     introspection reports every validator-derived CHECK as
///     `CheckKind::Raw(<deparsed text>)` — it reconstructs only
///     `CheckKind::Enum`, and never `Iso4217` or `Range`
///     (`ir/checks.rs`: "Rather than guess which validator (if any) produced
///     it, introspection always reports it as opaque text"). So two
///     unrelated lines became a same-named drop-and-add pair: a clearer
///     report, the same number. Not a reason to revert the rename — the
///     names are the half that *can* converge at 0.12.0 — but a reason not
///     to expect a validator rename to move this constant.
///   * Converting `providers.flow` from the native `provider_flow` enum to
///     `TEXT` + `providers_flow_enum_check` also moved **nothing**, and
///     `providers` reports exactly the same four lines it did before.
///     `introspect/postgres/enums.rs` already synthesised that CHECK from
///     `pg_enum` for the native column, and `resolve_column` projects a
///     native enum and a TEXT column onto the same `Scalar("String")`. The
///     conversion is real and load-bearing — it is what lets `cratestack`
///     decode the column at all — and this report is structurally blind to
///     it, exactly as it is blind to the ten multi-column CHECKs. See
///     `docs/plans/exp17-notes/opus.md`.
///
///
/// **84 -> 101 on 2026-09-06**, and this is the first time this constant has
/// gone *up*. `model Event` and `model WebhookDelivery` landed, so `events`
/// and `webhook_deliveries` stopped being one `table ... is not declared`
/// line each and started being compared column by column. Seventeen lines
/// arrived and two left; the breakdown, measured against a freshly migrated
/// database rather than inferred:
///
///   * **12 CHECK/index lines on `events`, 7 on `webhook_deliveries`** — all
///     `[safe] ... exists in the live database but is not declared in the
///     schema`. Every one is a constraint or index the migrations own and the
///     schema deliberately does not restate. Declaring them with
///     `@db_enforce` would make it *worse*, not better: `diff/checks.rs`
///     matches by name, the generated name is
///     `<table>_<column>_<validator>_check`, and the live names are
///     hand-written (`endpoint_id_length`, `id_length`, …) — so each would
///     become a drop-and-add PAIR. Two lines where there is now one. That is
///     exp17's §1a finding applied in the only direction available without a
///     rename migration, which this change is scoped not to add.
///   * **`column `seq` default value differs`** — `events.seq` is
///     `GENERATED ALWAYS AS IDENTITY`, which carries no `pg_attrdef` default
///     for introspection to read. See `model Event`'s comment for why the
///     `@default(dbgenerated())` is kept anyway.
///   * **`column `id` default value differs` on `webhook_deliveries`** — the
///     model deliberately does not declare `DEFAULT gen_random_uuid()`,
///     because a `@default(...)` on a primary key is what makes
///     `.upsert(..)` not exist. `model WebhookDelivery` carries the
///     measurement.
///   * **Zero lines for `events.data`, `events.fanout_attempts`,
///     `webhook_deliveries.attempt` and `webhook_deliveries.status_code`.**
///     `jsonb` and `int4` are on `map_scalar`'s deliberate unmapped list, so
///     an undeclared column of either type is invisible to the comparison in
///     both directions — which is why `EXPECTED_UNMAPPABLE_COLUMNS` below
///     does not move either. Declaring them would have *added* blocking
///     lines rather than removed safe ones.
///
/// A constant going up is not automatically bad, and this is the case that
/// shows why: before this change the report said one thing about `events`
/// ("not declared"), and now it says eleven true things about it. More
/// drift reported is more of the schema actually being compared.
///
/// It is deliberately not, and must never become, `0`. A zero here would not
/// mean the schema had caught up — it would mean the report stopped finding
/// things, which is the failure mode `--strict` is easiest to misread as
/// success in.
///
/// **101 -> 113 on 2026-09-06** (S4a, migration `0034` and `model Customer`),
/// measured against a freshly migrated database rather than inferred. The +12
/// is exactly:
///
///   * **10 lines on `customers`**, a new relation. Six `[safe] CHECK …
///     exists in the live database but is not declared`
///     (`id_length`, `merchant_id_length`, `name_length`, `email_length`,
///     `phone_is_a_canonical_msisdn`, `metadata_is_object`), three the same
///     for its indexes, and one `[safe] column `seq` default value differs`.
///     Every one is a deliberate choice recorded on `model Customer`: the
///     CHECKs are hand-named and `@db_enforce` would make each a drop-and-add
///     **pair** (exp17 §1a); `@@index([merchant_id])` cannot express
///     `(merchant_id, seq DESC)` and declaring it would add a `[blocking]`
///     line *beside* the `[safe]` one rather than closing it; and `seq`'s
///     line is `model Event.seq`'s known trade, an identity column carrying
///     no `pg_attrdef` default.
///   * **2 lines on `payment_intents`** — the undeclared `customer_id` column
///     and the undeclared `payment_intents_customer_idx`.
///
/// **What cost nothing, and is worth knowing:** `checkout_sessions` gained
/// the identical column and index and contributed **zero**, because it is an
/// undeclared *table* and the report collapses the whole thing to one line.
/// So the marginal drift of a column depends on whether its table is
/// modelled, which is the opposite of the intuition that modelling a table
/// reduces drift. `model Customer` is what makes `customers` cost ten lines;
/// not declaring it at all would have cost one.
///
/// `at_least_one_identifier` — 0034's multi-column CHECK — contributes
/// **nothing in either direction**, like the ten before it, which is why
/// `a_customer_with_no_name_email_or_phone_is_refused_by_the_database`
/// exists.
/// **113 -> 130 on 2026-09-07** (ADR-0017, migration `0035` and its three
/// models), measured against a freshly migrated database rather than
/// inferred. The +17 is exactly:
///
///   * **9 lines on `staff_members`** — seven hand-named CHECKs
///     (`id_length`, `merchant_id_length`, `email_length`,
///     `display_name_length`, `email_is_lower_case`, `status_is_known`,
///     `totp_step_is_not_negative`) and two indexes
///     (`staff_members_email_key`, `staff_members_merchant_idx`);
///   * **4 on `staff_sessions`** — two CHECKs and two indexes;
///   * **4 on `oauth_authorization_codes`** — two CHECKs and two indexes.
///
/// **What is NOT in that list is the part worth reading.** Not one
/// `column … type differs`, not one `column … default value differs`, not
/// one `column … is declared in the schema but does not exist`, and no
/// `table … is not declared` line for any of the three. Every previous
/// modelled table has at least one of those: `customers` carries a `seq`
/// default line, `charges` and `ledger_entries` carry enum-type lines that
/// **no migration can remove**, and `events` carries an identity default.
///
/// That is what "shaped so the data layer can write every column" buys, and
/// it is measurable rather than a claim: no `bytea` (so
/// `EXPECTED_UNMAPPABLE_COLUMNS` does not move either), no native enum, and
/// no `DEFAULT` on any column a writer names — migration 0035's header says
/// why each of the three was avoided, and this constant is the evidence.
///
/// The seventeen that remain are the two kinds 0.11.1 structurally cannot
/// close: a hand-named CHECK (`@db_enforce` would emit a drop-and-add
/// **pair**, exp17 §1a) and an index (`@@index([...])` emits an unordered
/// index over the listed columns, and every index here is either unique or
/// single-column-but-not-declared — declaring one adds a `[blocking]` line
/// beside the `[safe]` one rather than closing it).
///
/// The multi-column CHECKs `backends/migrations` builds
/// contribute **nothing in either direction**, like the eleven before them,
/// which is why `postgres_smoke` asserts them against a real database
/// directly.
///
/// # 130 -> 156 on 2026-09-07 (S4b, migration `0036`), and where each of the
/// 26 went
///
/// Three new tables. The split is worth reading rather than trusting, because
/// one line that a reader would expect to be here is **absent**, and its
/// absence is the point:
///
/// | Relation | Lines | What they are |
/// |---|---|---|
/// | `invoices` | 16 | 8 hand-named CHECKs, 6 undeclared indexes, `seq` default, `status` type |
/// | `invoice_items` | 9 | 6 hand-named CHECKs, 2 undeclared indexes, `seq` default |
/// | `invoice_number_sequences` | 1 | the whole table, undeclared |
///
/// **`invoices_status_enum_check` is not in that list, and that is the first
/// time an enum column has cost this repository nothing.** Migration 0032 had
/// to *rename* `providers.flow`'s hand-named CHECK after the fact because
/// `diff/checks.rs` matches by name first; migration 0036 creates the
/// constraint under `naming.rs::check_name(table, column, "enum")`'s own
/// spelling from the start, so the declared constraint and the live one are
/// one object and neither side reports the other missing. What it does *not*
/// buy is the `[lossy] column status type differs (live: Scalar("String"),
/// schema: Enum("InvoiceStatus"))` line, which is permanent for
/// `introspect/postgres/enums.rs`' documented reason — a TEXT column has no
/// catalog representation that recovers an enum's name.
///
/// The five **multi-column** CHECKs migration 0036 adds
/// (`number_is_assigned_at_finalize`, `paid_means_nothing_remaining`,
/// `only_a_live_invoice_has_an_intent`, `amounts_add_up`,
/// `amount_is_the_product`) contribute **nothing in either direction**, like
/// the fifteen before them. That is why the four cases below assert each one
/// against a real Postgres directly: the drift report cannot be the guard for
/// the constraints that hold this state machine together.
///
/// `invoice_number_sequences` is undeclared on purpose — its only write is a
/// self-referencing `SET` expression cratestack 0.12.0 cannot represent — so
/// it is in the `tables_missing_from_the_schema` list below rather than being
/// a gap somebody has to notice.
/// **156 -> 167 on 2026-09-07** (S5, rebased over S4b's 156 — the S5 delta is +11, measured as 130 -> 141 on its own base: migration `0037` and the four money
/// models). The number went UP by eleven and that is the trade, measured per
/// table against a freshly migrated database before and after:
///
///   | table | before | after |
///   |---|---|---|
///   | `payment_intents` | 31 | 19 |
///   | `charges` | 23 | 16 |
///   | `checkout_sessions` | 1 | 21 |
///   | `refunds` | 1 | 11 |
///
/// Nothing else moved by a single line, `EXPECTED_DRIFTED_RELATIONS` did not
/// move at all, and `EXPECTED_UNMAPPABLE_COLUMNS` did not move either — which
/// is the prediction "an undeclared `jsonb` column is invisible in both
/// directions" makes, and this is what tested it.
///
/// **The two falls are the interesting half.** `model PaymentIntent` and
/// `model Charge` were design sketches that had rotted: `PaymentIntent`
/// declared `last_payment_error`, a column migration `0014` DROPPED, and
/// neither knew about `seq`, `description`, `customer_id`,
/// `client_secret_suffix`, `provider_txn_id`, `return_url` or `updated_at`.
/// Nineteen of those thirty-one and seven of those twenty-three lines were
/// the report describing that rot. Rewriting both against the live tables is
/// what removed them; **not one `column … is declared in the schema but does
/// not exist` and not one `column … exists in the live database but is not
/// declared` line survives on any of the four tables**, which is the sharpest
/// thing this constant now says.
///
/// **The two rises are `customers`' lesson repeated**, and this constant
/// already predicted them: "the marginal drift of a column depends on whether
/// its table is modelled … not declaring it at all would have cost one."
/// `checkout_sessions` and `refunds` were one line each as undeclared tables
/// and are 21 and 11 now that every column is compared.
///
/// The 67 lines the four tables carry break down into five kinds, and **every
/// one of them is a kind 0.12.0 structurally cannot close**:
///
///   * **37 hand-named CHECKs** — `@db_enforce` would emit a drop-and-add
///     pair (exp17 §1a), so the models declare the validators without it.
///   * **12 undeclared indexes** — partial, multi-column-with-a-direction, or
///     unique under a name the generator does not produce
///     (`one_charge_per_intent`).
///   * **6 `column … type differs`** on the six enum-typed columns. Permanent:
///     an enum's NAME has no catalog representation to recover it from, which
///     `introspect/postgres/enums.rs`' own doc comment calls documented
///     lossiness. Migration `0037` did not create these lines — the columns
///     were native enums before it and `resolve_column` mapped those to
///     `Scalar("String")` too.
///   * **2 `column seq default value differs`** — `model Event.seq`'s known
///     trade, an identity column carrying no `pg_attrdef` default.
///   * **10 `foreign key … is declared in the schema but does not exist in
///     the live database`, every one of which is FALSE.** All ten exist. This
///     is a fifth measured upstream gap, and it is documented upstream rather
///     than inferred from the report: `introspect/postgres/mod.rs`'s own
///     "Known gaps" says "**Foreign keys are not introspected.** … so
///     `TableProjection::foreign_keys` is always empty here. A table with
///     `.cstack`-declared relations will show every foreign key as 'missing'
///     drift until a follow-up phase adds this."
///
///     The relations are declared anyway, and that is a deliberate choice
///     rather than an oversight: the ten foreign keys are real, `cratestack-
///     parser` requires both sides of a relation to be declared, and removing
///     a true declaration to make a false report line disappear would be
///     optimising this number instead of the schema — the exact move this
///     constant's own assertion message warns about. The hazard it leaves is
///     the mirror of the undeclared-CHECK one: a generated `migrate diff`
///     would emit `ADD CONSTRAINT … FOREIGN KEY` for ten constraints that
///     already exist. Nothing runs `migrate diff` here, so it is latent.
///
/// **167 -> 172 on 2026-09-10** (issue #79 item 2): `rate_limit_windows`
/// (migration `0038`) adds exactly five lines, and *which* five is the whole
/// report on that table — four `CHECK … exists in the live database but is
/// not declared in the schema` and one `index … exists in the live database
/// but is not declared`.
///
/// **Not one column-level line.** No `column … type differs`, no `column …
/// default value differs`, no undeclared column: `model RateLimitWindow`
/// declares all five columns and the table was shaped so it could — `TEXT`,
/// `TIMESTAMPTZ` and `BIGINT` only, no `jsonb`, no `bytea`, no `int4`, no
/// native enum, no `DEFAULT`. It is the best ratio any table in this schema
/// has managed (compare `customers`' one table for +10 and `invoices`' one
/// for the bulk of S4b's +26), and the reason is stated in migration `0038`'s
/// header rather than left to be inferred.
///
/// The five it does cost are the two permanent classes every modelled table
/// here pays: 0.11.1/0.12.0's grammar has no hand-named-CHECK declaration and
/// no index declaration, so a `CHECK` and an `INDEX` are invisible to the
/// schema in one direction and visible to the live introspection in the
/// other.
///
/// **172 -> 173 on 2026-09-10** (issue #91, D5), by migration `0042`, and the
/// breakdown is worth a line because two of that migration's three additions
/// moved nothing:
///
///   * the **column** `invoices.amount_refunded` contributes **zero**. It is
///     `BIGINT` with no DEFAULT and `model Invoice` declares it as a plain
///     `amount_refunded Int`, so the two compare equal in both directions.
///     That is what the migration's "no DEFAULT" paragraph buys and it is the
///     same trade `rate_limit_windows.attempts` took: a column born matching
///     its model costs this constant nothing. Had the ADD's backfill DEFAULT
///     been left in place it would have been a permanent
///     `column amount_refunded default value differs` line — migration
///     `0033`'s problem, avoided by the `DROP DEFAULT` on the next line.
///   * `refunded_at_most_paid` contributes **zero**, because it is
///     multi-column and `cratestack migrate baseline` skips every
///     multi-column CHECK in both directions — the same blindness the five
///     `invoices` CHECKs `the_invoice_invariants_are_enforced_by_the_database_itself`
///     exists to cover. It is the *load-bearing* half of this migration and
///     the report cannot see it at all, which is exactly why that test
///     writes the row it refuses.
///   * `amount_refunded_non_negative` is the whole of the +1: single-column,
///     hand-named, so it reports as one
///     `[safe] CHECK ... exists in the live database but is not declared in
///     the schema` line, exactly as its six siblings on this table already
///     do. Declaring it with `@db_enforce` would make it worse rather than
///     better, for the reason `EXPECTED_DRIFT_CHANGES` gives above.
///
/// # 172 -> 176 on 2026-09-10
///
/// (issues #67, #68, #96 item 2, migration
/// `0041`), measured against a freshly migrated database rather than
/// inferred. `customers` goes 10 -> 14 and nothing else moves at all. The +4
/// is a +5 and a -1, and both halves are worth reading because they are the
/// two things this file has learned to predict:
///
///   * **+5** — `address_line1_length`, `address_line2_length`,
///     `address_city_length`, `address_state_length` and
///     `address_postal_code_length`, five hand-named single-column CHECKs, in
///     the class that has cost every modelled table in this schema a line
///     each since `currencies`.
///   * **-1** — `phone_is_a_canonical_msisdn` **leaves the report**. It did
///     not go away: `0041` widened it by one disjunct (`anonymized_at IS NOT
///     NULL`, so the marker is admissible) and that made it *multi-column*,
///     which `introspect/postgres/constraints.rs` filters out with
///     `array_length(c.conkey, 1) = 1`. A constraint that got **stronger**
///     as a pair with `anonymized_customers_carry_the_marker` reads here as
///     drift going down, which is exactly the direction this constant's own
///     warning is about — it is not a sign the schema caught up.
///
/// **What cost nothing is the part to read.** Nine new columns — the six
/// `address_*`, the two `address_*_microdeg` and `anonymized_at` — and **not
/// one column-level line**: no `column … exists in the live database but is
/// not declared`, no `type differs`, no `default value differs`. `model
/// Customer` declares all nine and migration `0041` gave none of them a DB
/// `DEFAULT`, which is the condition 0034 established for this table and the
/// reason adding to it is cheap. `address_country_is_iso_3166_1_alpha_2`,
/// `address_coordinates_are_both_or_neither` and
/// `anonymized_customers_carry_the_marker` are all multi-column and
/// contribute nothing in either direction, like the fifteen cross-column
/// CHECKs before them — which is why
/// `an_anonymised_customer_carries_the_marker_in_every_identifier_column`,
/// `a_half_written_coordinate_is_refused_by_the_database` and
/// `an_anonymised_customers_phone_may_be_the_marker_and_nothing_else`
/// assert them against a real Postgres directly.
/// **176 -> 177 on 2026-09-11**, measured after this branch rebased over
/// issue #91's `0042`: that migration's own `amount_refunded_non_negative`
/// is the +1, and the four address CHECKs are unchanged by the rebase.
///
/// **177 -> 179 later the same day**, when `0041` grew the GPS half of the
/// address (the maintainer: "address in our system means both formal as well
/// as GPS"). The +2 is `address_latitude_microdeg_range` and
/// `address_longitude_microdeg_range` — **single**-column CHECKs, so unlike
/// the pair rule beside them they ARE reported, once each, as `[safe] CHECK …
/// exists in the live database but is not declared`. The six `address_*_length`
/// bounds cost exactly the same and for the same reason: `model Customer`
/// declares the matching `@range` without `@db_enforce`, because promoting it
/// would emit a drop-and-add PAIR against a hand-named CHECK. Two columns and
/// three constraints for two drift lines is the shape this file predicts, and
/// this measurement is what tested the prediction rather than restating it.
///
/// **Still 179 after migration 0043 (2026-09-13, ADR-0018)**, and this line
/// is the measurement `0043_staff-members-is-admin.sql`'s own DRIFT note
/// points a reader at. It had to be *taken*, not predicted: the migration
/// argues from shape that `staff_members.is_admin` would cost zero — a
/// `BOOLEAN` with no hand-named CHECK, no index and no `@default`, which is
/// `password_change_required`'s shape on this same table — and an argument
/// from shape is exactly the kind of claim this constant exists to refuse.
/// Measured against a freshly migrated Postgres on 2026-09-13 the report
/// read `drift detected in 24 table(s)/view(s) (179 change(s) total)` and
/// `19 column(s) have a Postgres type cratestack could not confidently map`,
/// so all three constants held and the prediction was right. A `BOOLEAN`
/// maps outright, so the column costs neither a "type differs" line here nor
/// an entry in `EXPECTED_UNMAPPABLE_COLUMNS`.
///
/// The number is read off a freshly migrated database, never derived by
/// adding two branches' deltas.
/// **179 -> 190 on 2026-09-13 (migration 0044, ADR-0019), and the +11 is
/// fully accounted for rather than merely observed.**
///
/// `credentials` contributes **twelve** lines and `staff_members` loses
/// **one**. Every one of the twelve is a hand-named CHECK or an undeclared
/// index — the two kinds `cratestack` structurally cannot close:
///
/// * **eight CHECKs**: `credentials_counter_is_not_negative`,
///   `credentials_has_exactly_one_subject`, `credentials_id_length`,
///   `credentials_issuer_length`, `credentials_kind_is_known`,
///   `credentials_kind_length`, `credentials_staff_member_id_length`,
///   `credentials_subject_length`;
/// * **four indexes**: `credentials_federated_identity_key`,
///   `credentials_one_federated_link_per_issuer`,
///   `credentials_one_singleton_kind_per_staff_member`,
///   `credentials_staff_member_idx`.
///
/// Migration 0044 declares **eleven** CHECKs, not eight, and the three that do
/// not appear are the three that are **multi-column** —
/// `credentials_federated_carries_identity_and_no_material`,
/// `credentials_transient_kinds_expire` and
/// `credentials_only_a_password_may_require_change`. Introspection filters
/// `array_length(c.conkey, 1) = 1`, so it cannot see them in either
/// direction, which is exactly why `a_kind_spelled_here_is_a_kind_the_database_admits`
/// asserts all three against a real Postgres: **the drift report is not the
/// guard for those three and never can be.**
///
/// The minus one is `staff_members_totp_step_is_not_negative`, which went with
/// the column it constrained. `staff_members_totp_is_paired` went too and cost
/// nothing, because it was multi-column and was never in this count.
///
/// **Not one `column ... type differs`, not one
/// `column ... default value differs`, not one
/// `column ... is declared in the schema but does not exist`** — which is what
/// ADR-0019's "migration 0035's shape, to the letter" claims and this line is
/// the evidence for. `EXPECTED_UNMAPPABLE_COLUMNS` does not move either; see
/// its own note.
///
/// The number is read off a freshly migrated database, never derived by adding
/// two branches' deltas — and the twelve-line breakdown above was read off the
/// report, not predicted from the DDL.
///
/// **190 -> 192 on 2026-09-15 (migration 0045, RFC-0003 § 4)**, measured
/// against a freshly migrated Postgres 16 with `cratestack migrate baseline
/// --strict`.
///
/// **Measured on cratestack 0.11.1, not on the pinned 0.12.0, and the
/// difference was controlled for rather than waved at.** The host this ran on
/// had 0.11.1 on `PATH`; the test warns about that and does not fail, so the
/// warning is easy to read past. Both numbers were therefore taken with the
/// *same* binary: with migration 0045 withdrawn and `model LedgerEntry`'s
/// `merchant_id` commented out, 0.11.1 reported `drift detected in 25
/// table(s)/view(s) (190 change(s) total)` — **exactly the 0.12.0-measured
/// constant it replaced** — and with both restored it reported 192. So the
/// delta is +2 under one binary, and the two releases agree on the absolute
/// number for this schema, which is what the 2026-09-07 note above already
/// argued from file identity. If CI (which has 0.12.0) ever disagrees, CI is
/// the evidence and this constant is what must move.
///
/// `ledger_entries` goes 6 -> 8 and nothing else moves at all;
/// `EXPECTED_DRIFTED_RELATIONS` does not move either, because that table was
/// already on the list. The +2 is:
///
///   * `ledger_entries_merchant_id_length` — one hand-named, **single**-column
///     CHECK, the class that has cost every modelled table in this schema a
///     line each since `currencies`. Declaring `@length` with `@db_enforce` on
///     `model LedgerEntry.merchant_id` would emit a drop-and-add PAIR against
///     it (exp17 §1a), which is worse rather than better.
///   * `ledger_entries_merchant_payable_idx` — one index. Partial, so
///     `@@index([...])` could not express it even if the grammar had a
///     spelling for it: it is `WHERE account = 'merchant_payable'`.
///
/// **What cost nothing is the part to read**, and it is the same lesson
/// `customers`' nine address columns taught. The `merchant_id` column itself
/// contributes **zero** — no `column … exists in the live database but is not
/// declared`, no `type differs`, no `default value differs` — because `model
/// LedgerEntry` declares it in the same commit and migration 0045 gave it no
/// DB `DEFAULT`. And `ledger_entries_merchant_id_iff_merchant_payable`, the
/// pair CHECK that is the *load-bearing* half of the migration, contributes
/// nothing in either direction because it is multi-column, exactly like the
/// twenty before it. That is why
/// `a_merchant_payable_entry_must_name_its_merchant` and
/// `a_pooled_account_entry_must_not_name_a_merchant` write the two rows it
/// refuses: **the drift report is not the guard for that constraint and never
/// can be.**
///
/// **192 -> 194 on 2026-09-15 (migration 0046, RFC-0003 § 3)**, and the +2 is
/// the +2 migration 0045's own header predicted when it declined to add these
/// two CHECKs — `ledger_transactions.id_length` and `ledger_entries.id_length`,
/// one hand-named single-column CHECK each, which is the class that has cost
/// every table in this schema a line apiece since `currencies`.
/// `EXPECTED_DRIFTED_RELATIONS` does not move: both tables were already on it.
///
/// **Measured on 2026-09-15, and measured OFF-PIN — on `cratestack-cli`
/// 0.11.1, not the 0.12.0 this repository pins.** The report read
/// `drift detected in 25 table(s)/view(s) (194 change(s) total)`, and
/// `EXPECTED_DRIFTED_RELATIONS` is unmoved at 25.
///
/// That is the same limitation the 190 -> 192 note above records and for the
/// same reason: the host has 0.11.1 on `PATH`, and `cargo install`ing 0.12.0
/// into a shared `~/.cargo/bin` while other agents are working on this
/// machine is not a thing this branch will do. It is weaker evidence than the
/// on-pin measurement the constant deserves, and the mitigation is the one
/// 0045 used — the *delta* was taken with a single binary, so the two
/// releases' agreement on the absolute number for this schema is inherited
/// rather than re-argued. **If CI (which has 0.12.0) disagrees, CI is the
/// evidence and this constant is what must move.**
///
/// **194 -> 199 on 2026-09-23 (migration 0049, RFC-0004 § 6) — derived
/// first, then measured on-pin at cratestack 0.12.0.** The branch that wrote
/// 0049 had to write this number before it could run the test (Docker on its
/// host was wedged after the disk filled), so it derived the +5 line by line;
/// when Docker came back the same day the report read `drift detected in 26
/// table(s)/view(s) (199 change(s) total)`, and the `manual_payments:` block
/// carried exactly the five lines below and nothing else, while the
/// `invoices:` block gained nothing:
///
///   * `manual_payments` **+5**, one new relation. Four hand-named
///     single-column CHECKs (`id_length`, `merchant_id_length`,
///     `reference_length`, `amount_positive`), the class that has cost every
///     table a line apiece since `currencies`; and the one permanent
///     `[lossy] column method type differs (live: Scalar("String"), schema:
///     Enum("ManualPaymentMethod"))` line that `invoices.status` also pays.
///   * **zero** from `manual_payments_method_enum_check`, born under
///     `naming.rs::check_name`'s spelling exactly as
///     `invoices_status_enum_check` was; zero from
///     `manual_payments_invoice_id_key`, born under
///     `naming.rs::index_name_unique`'s spelling so `@unique` names it; zero
///     from `created_at`'s `now()` default, which `invoices` already shows
///     costs nothing; zero from the two undeclared foreign keys, which 0.12.0
///     does not introspect.
///   * `invoices` **+0**: `paid_out_of_band` is `BOOLEAN` with its backfill
///     DEFAULT dropped and is declared as a plain `Boolean`
///     (`staff_members.is_admin`'s shape, measured at zero on 2026-09-13), and
///     all three new CHECKs on it — and `received_before_recorded` on
///     `manual_payments` — are multi-column and invisible.
///
/// Every line of the derivation held, which is what makes it worth keeping
/// rather than replacing with the measurement: it is the shape a table born
/// with a model costs, predicted and then checked.
///
/// **199 -> 201 later on 2026-09-23**, when review asked the database to
/// enforce that a payment record agrees with its invoice and `0049` (not yet
/// shipped, so edited in place) grew a composite foreign key. Predicted +2
/// while Docker was down again, then measured on 0.12.0 — `drift detected in
/// 26 table(s)/view(s) (201 change(s) total)` — with exactly the two
/// predicted lines and no other:
///
///   * `manual_payments`: `[safe] CHECK records_an_out_of_band_payment exists
///     in the live database but is not declared in the schema` — the
///     single-column `CHECK (paid_out_of_band)` on the new flag column. The
///     column itself costs nothing: `model ManualPayment` declares it as a
///     plain `Boolean` and it has no DEFAULT.
///   * `invoices`: `[safe] index invoices_payment_record_key exists in the
///     live database but is not declared in the schema` — the six-column
///     UNIQUE the key references, undeclarable because a generated
///     `@@unique` name over six columns is past Postgres's 63-byte limit.
///
/// The composite foreign key `manual_payments_agree_with_their_invoice`
/// costs nothing, because 0.12.0 introspects no foreign key.
///
/// **201 -> 206 on 2026-10-20 (migration 0050, ADR-0030), MEASURED against a
/// freshly migrated Postgres and not predicted:** `drift detected in 27
/// table(s)/view(s) (206 change(s) total)`, and the five new lines are all on
/// `staff_sso_attempts`, which is a new relation born with `model
/// StaffSsoAttempt`:
///
///   * four `[safe] CHECK ... exists in the live database but is not declared
///     in the schema` — `staff_sso_attempts_id_length`,
///     `_state_hash_length`, `_nonce_hash_length` and `_code_verifier_length`;
///   * one `[safe] index staff_sso_attempts_expires_idx exists ... not
///     declared` — the index the opportunistic sweep needs.
///
/// A fifth CHECK, `staff_sso_attempts_lifetime_is_positive`
/// (`expires_at > created_at`), is multi-column, so the report does not see it
/// in either direction; `the_sso_attempt_table_refuses_malformed_rows` in
/// `vpay-db/tests/repositories.rs` asserts it against a real Postgres. The
/// columns cost nothing: no `jsonb`, `bytea` or `int4`, no DEFAULT, and
/// `is_retry` is a plain `Boolean`.
///
/// **206 -> 209 on 2026-10-23 (migration 0053, ADR-0029 D10), measured** on
/// cratestack 0.15.0 against a freshly migrated Postgres: `drift detected in
/// 28 table(s)/view(s) (209 change(s) total)`. Exactly three new lines, and
/// none is a surprise:
///
///   * `charges`: `[lossy] column method_type exists in the live database
///     but is not declared in the schema`, and `[safe] CHECK
///     method_type_is_known exists ... not declared`. `model Charge` was not
///     extended: a `.cstack` field nothing reads through the generated
///     delegate would be a second spelling of the column to keep in step.
///   * `routing_decisions`: `[lossy] table routing_decisions exists in the
///     live database but is not declared in the schema`. One line for the
///     whole table, as for every undeclared one (`jobs`, `provider_requests`):
///     its five CHECKs and its primary key are not reported separately.
///     Undeclared on purpose, like `provider_requests`: `considered` is
///     `jsonb`, and nothing would read the row through a delegate.
///
/// **209 -> 212 on 2026-10-24 (migration 0054, the rail on `/v1`), predicted
/// and then measured.** The change was written in a container with no Docker
/// daemon, so the number was derived from cratestack-migrate 0.15.0's source
/// first; CI's run on vaam-apps/vpay#365 then reported `drift detected in 28
/// table(s)/view(s) (212 change(s) total)`, with exactly the three lines
/// below. The derivation: `payment_intents` is already modelled and
/// already drifts, so `EXPECTED_DRIFTED_RELATIONS` does not move, and the
/// three new lines are
///
///   * `payment_intents`: `[lossy] column charge_rail exists in the live
///     database but is not declared in the schema`, and the same for
///     `charge_method_type`. `model PaymentIntent` was not extended, for
///     0053's reason above: no query on this table runs through CrateStack.
///   * `payment_intents`: `[safe] CHECK charge_method_type_is_known exists
///     ... not declared` — single-column, so reported, like 0053's
///     `method_type_is_known`.
///
/// Nothing else: `charge_method_type_needs_a_rail` spans two columns and
/// `introspect/postgres/mod.rs` skips multi-column CHECKs ("Known gaps") — so
/// it belongs in `the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount`'s
/// multi-column list instead, which the first version of this change left
/// it out of, and that list is what failed in CI — and
/// `charge_rail`'s foreign key onto `providers` costs nothing because foreign
/// keys are not introspected at all. Both new columns are `TEXT`, so
/// `EXPECTED_UNMAPPABLE_COLUMNS` does not move either.
/// **212 -> 214 on 2026-10-26 (migration 0055, `envelope_nonces`), measured.**
/// `model EnvelopeNonce` declares the two columns and the primary key and
/// nothing else, so `drift detected in 29 table(s)/view(s) (214 change(s)
/// total)` reports exactly two new lines, both `[safe]`, under the one new
/// relation: `CHECK envelope_nonces_id_length` and `index
/// envelope_nonces_expires_at_idx` "exist in the live database but are not
/// declared in the schema". The model carries no `@@allow` arm on purpose (the
/// claim is one raw statement, as `rate_limit_windows`' is), and a
/// single-column CHECK and a plain index are reported where a schema does not
/// spell them. `EXPECTED_DRIFTED_RELATIONS` moves 28 -> 29 for the same reason.
/// **214 -> 208 on 2026-10-27 (migration 0056, `console_keys`, VP-6a),
/// measured** against a freshly migrated Postgres: `drift detected in 27
/// table(s)/view(s) (208 change(s) total)`. Three relations left (`staff_sessions`
/// and `oauth_authorization_codes`, four lines each, and `staff_sso_attempts`,
/// five), one joined (`console_keys`, six `[safe]` lines: the CHECKs
/// `console_keys_alg_enum_check`, `_id_length`, `_label_length`,
/// `_public_key_shape` and `_thumbprint_format`, and the index
/// `console_keys_staff_member_idx`), and `credentials` gained one
/// (`credentials_password_and_totp_are_retired`, single-column, so reported):
/// 214 - 13 + 6 + 1 = 208. The `console_keys` life CHECK is
/// two-column and costs nothing; it is in the multi-column list below instead.
/// `model ConsoleKey` is born in `invoice_items`' shape (no `jsonb`, `bytea`,
/// native enum, `int4` or writer-named DEFAULT), so every column is compared
/// and `EXPECTED_UNMAPPABLE_COLUMNS` does not move; `EXPECTED_DRIFTED_RELATIONS`
/// moves 29 -> 27 (-3 +1).
/// **208 -> 209 on 2026-10-27 (migration 0057, `console_keys_thumbprint_prefix_idx`,
/// VP-6a review), measured** with `cratestack migrate baseline --strict` on a
/// Postgres 16 migrated through 0056 and then 0057: one more `[safe]` line,
/// `index console_keys_thumbprint_prefix_idx exists in the live database but is
/// not declared in the schema` (`text_pattern_ops` and a partial predicate are
/// not spellings `@@index` has). `EXPECTED_DRIFTED_RELATIONS` does not move.
/// **209 -> 221 on 2026-10-28 (migration 0058, VPA-2), measured** with `cratestack
/// migrate baseline --strict` on a Postgres 16 migrated through 0057 (209, under
/// the schema at `origin/master`, which reproduced this constant) and through
/// 0058 (221): the three tables 0056 dropped are back with the models that
/// declare them, so their `[safe]` lines return (`staff_sessions` 4,
/// `oauth_authorization_codes` 4, `staff_sso_attempts` 5: **+13**, the same
/// lines 0056 removed) and `credentials_password_and_totp_are_retired` is gone
/// (**-1**): 209 + 13 - 1 = 221. `EXPECTED_DRIFTED_RELATIONS` moves 27 -> 30.
const EXPECTED_DRIFT_CHANGES: u32 = 232;

/// Tables and views the drift above is spread across. Reported on the same
/// header line as the change count and pinned for the same reason: 85 changes
/// concentrated in three relations and 85 spread over sixteen are different
/// facts about the schema, and only one of them is true.
///
/// **17 -> 16 on 2026-09-06**: `disabled_clients` is now modelled exactly and
/// contributes no change at all, so it is not merely a table whose drift
/// shrank — it is off the list.
///
/// **Still 16 after migration 0031 (2026-09-06):** the column 0031 adds
/// lands on `refunds`, which was already on this list as an undeclared table
/// and stays exactly one entry on it.
///
/// **Still 16 after migration 0032 (2026-09-06):** `currencies` lost one of
/// its five lines and `providers` lost none, so both tables are still on the
/// list. This is the assertion that says so: a -1 in the change count with
/// this number unmoved means a line went away, not a table.
///
/// **Still 16 after `model Event` and `model WebhookDelivery` (2026-09-06),
/// and that is the interesting half of the +17.** Both tables were already
/// on this list — as undeclared tables — and both are still on it, now as
/// tables that are declared and differ. `disabled_clients` is the only table
/// so far to leave. So this number moving and
/// `EXPECTED_DRIFT_CHANGES` moving mean different things, which is the whole
/// reason both are pinned.
///
/// **16 -> 17 on 2026-09-06** (S4a): `customers` is a new table, declared and
/// differing, so it joins the list in the shape `events` and
/// `webhook_deliveries` are in rather than the shape `refunds` is. It is the
/// first relation ever *added* to this list rather than moved within it —
/// every previous move was a table changing category. `checkout_sessions`
/// gained a column in the same migration and did not move, because it was
/// already here as an undeclared table.
/// **17 -> 20 on 2026-09-07** (ADR-0017): `staff_members`, `staff_sessions`
/// and `oauth_authorization_codes` all join the list, each declared and
/// differing, in the shape `customers` joined it in.
///
/// Three tables for +17 changes is the ratio worth noticing beside
/// `customers`' one table for +10: these three carry only hand-named CHECKs
/// and undeclared indexes, and none of the *column*-level lines every earlier
/// modelled table carries. See `EXPECTED_DRIFT_CHANGES` for the full account
/// of what is absent and why.
/// **20 -> 23 on 2026-09-07** (S4b): `invoices` and `invoice_items` join it
/// declared-and-differing, in the shape `customers` joined it in, and
/// `invoice_number_sequences` joins it *undeclared*, in the shape `jobs` is
/// in. Three tables for +26 changes — a worse ratio than ADR-0017's three for
/// +17, and the difference is entirely indexes and CHECKs on `invoices`,
/// which has six of the first and eight of the second.
/// **23 -> 24 on 2026-09-10** (issue #79 item 2): `rate_limit_windows` joins
/// the list declared-and-differing, in the shape `customers` joined it in.
/// One table for +5 changes — see `EXPECTED_DRIFT_CHANGES` for why that is
/// the floor a modelled table can reach and not a sign this one is compared
/// less than the others.
/// **Still 24 after migration 0042 (2026-09-10)**, and that is the assertion
/// that makes that migration's +1 mean what it says: `invoices` was already
/// on this list as a declared-and-differing table and stays exactly one entry
/// on it. A line arrived; no table did.
/// **Still 24 after migration 0041 (2026-09-10):** `customers` gained seven
/// columns, six CHECKs and lost one to multi-column invisibility, and stayed
/// exactly one entry on this list. That is what this constant is for — a +4
/// in the change count with this number unmoved means lines moved within a
/// table already here, not that a relation entered or left.
/// **Still 24 after migration 0043 (2026-09-13, ADR-0018):**
/// `staff_members` was already on this list as a declared-and-differing
/// table and stays exactly one entry on it. With `EXPECTED_DRIFT_CHANGES`
/// unmoved too, the pair says the stronger thing either alone could not: no
/// line arrived *and* no relation did.
/// **24 -> 25 on 2026-09-13 (migration 0044, ADR-0019):** `credentials` is a
/// new relation, declared-and-differing, in the shape `rate_limit_windows`
/// joined this list in. `staff_members` stays exactly one entry on it — it
/// lost a line, not its place — so the pair says what neither constant could
/// alone: one relation arrived, and every line that arrived with it landed on
/// that relation.
/// **Still 25 after migration 0045 (2026-09-15, RFC-0003 § 4):**
/// `ledger_entries` was already on this list as a declared-and-differing
/// relation and stays exactly one entry on it, so `EXPECTED_DRIFT_CHANGES`'
/// +2 means what it says — two lines arrived and no relation did. Read that
/// pair with the caveat `EXPECTED_DRIFT_CHANGES`' own note states at length:
/// the run it comes from was taken at cratestack **0.11.1**, not the pinned
/// 0.12.0, controlled by re-measuring the withdrawn change with the same
/// binary. CI runs 0.12.0 and is the evidence if it disagrees.
/// **25 -> 26 on 2026-09-23 (migration 0049), measured** (derived first, for
/// the reason `EXPECTED_DRIFT_CHANGES`' newest note gives): `manual_payments`
/// joins the list declared-and-differing, in the shape `rate_limit_windows`
/// joined it in, and `invoices` stays one entry.
///
/// **26 -> 27 on 2026-10-20 (migration 0050, measured):** `staff_sso_attempts`
/// joins the list declared-and-differing, in the shape `credentials` joined it
/// in, and no other relation moved — so `EXPECTED_DRIFT_CHANGES`' +5 landed
/// entirely on the one that arrived.
///
/// **27 -> 28 on 2026-10-23 (migration 0053, measured):** `routing_decisions`
/// joins the list *undeclared*, in the shape `jobs` is in, and `charges` stays
/// one entry while it gains two lines.
/// **27 -> 30 on 2026-10-28 (migration 0058, measured):** `staff_sessions`,
/// `oauth_authorization_codes` and `staff_sso_attempts` rejoin the list, each as
/// a relation the schema declares and the migrations decorate with CHECKs and
/// indexes it does not spell.
const EXPECTED_DRIFTED_RELATIONS: u32 = 31;

/// Live columns `cratestack` declines to compare because it cannot map their
/// Postgres type onto a `.cstack` scalar, which it reports as a trailing
/// "review manually" block.
///
/// Pinned because it is a *blind spot in the measurement itself*, not part of
/// it: these columns are excluded from the 86 above, so the drift on them —
/// whatever it is — is unmeasured. Every one is a `jsonb`, an `int2`/`int4`
/// or a `bytea`. If this number grows, the report is comparing less than it
/// was, and `EXPECTED_DRIFT_CHANGES` can fall for a reason that has nothing
/// to do with the schema improving.
///
/// **Still 18 after migration 0031 (2026-09-06):** `refunds.fee` is `numeric`,
/// which cratestack maps onto a `.cstack` scalar, so it is compared rather
/// than excluded. The 18 still include `refunds.metadata` (`jsonb`).
///
/// **18 -> 17 on 2026-09-06**, by migration 0032: `currencies.exponent` was
/// the one `int4` in this block that a migration could remove, and it is
/// `BIGINT` now. This is the *good* direction for this constant and the
/// reason `EXPECTED_DRIFT_CHANGES` may fall alongside it — the comparison
/// grew by a column and the drift it found on that column was zero. Every
/// remaining entry is a `jsonb`, a `bytea`, or an `int2`/`int4`; `jsonb` and
/// `bytea` do not round-trip at 0.12.0 (they are emitted but not read back),
/// so this number cannot reach zero by schema work alone.
///
/// **Still 17 after `model Event` and `model WebhookDelivery` (2026-09-06),
/// measured, and the sentence above needed correcting because of it.** It
/// used to say every remaining entry was on "a table `schemas/vpay.cstack`
/// does not model at all". Four of them — `events.data`,
/// `events.fanout_attempts`, `webhook_deliveries.attempt` and
/// `webhook_deliveries.status_code` — are now on tables the schema models
/// fully, and they stay in this block because their *columns* are undeclared,
/// not their tables. That is exactly what makes this constant worth pinning
/// separately: those four columns are unmeasured drift sitting inside two
/// otherwise-compared tables, and nothing in `EXPECTED_DRIFT_CHANGES` would
/// ever say so.
/// **17 -> 18 on 2026-09-06** (S4a): `customers.metadata` is `jsonb`, which
/// `map_scalar` deliberately does not read back, so the live column is
/// invisible to the comparison in both directions and lands here instead.
/// That invisibility is the *first* of the two reasons `model Customer` does
/// not declare it — see that model's GAP note for the second, which is the
/// one that decides it.
/// **18 -> 19 on 2026-09-07** (S4b): `invoices.metadata`, for exactly
/// `customers.metadata`'s reason and with exactly the same consequence — it
/// is unmeasured drift sitting inside a table that is otherwise fully
/// compared, and `EXPECTED_DRIFT_CHANGES` would never say so.
///
/// `invoice_items` adds **nothing** here, and that is the property that table
/// was shaped for: no `jsonb`, no `bytea`, no `int2`/`int4`, so every one of
/// its columns is compared. It is the second table in this schema (after
/// migration 0035's three) that costs this constant nothing at all.
/// **Still 19 after migration 0038 (2026-09-10)**, and that is the assertion
/// that makes `EXPECTED_DRIFT_CHANGES`' +5 mean what it says.
/// `rate_limit_windows` contributes nothing here: `attempts` is `BIGINT` and
/// not `INT` precisely so that it is compared rather than excluded —
/// `currencies.exponent` had to be widened by migration 0032 to buy the same
/// thing after the fact, and a table born with a model does not repeat that.
/// It is the third table in this schema (after 0035's three and
/// `invoice_items`) to cost this constant nothing at all.
/// **Still 19 after migration 0042 (2026-09-10)**: `invoices.amount_refunded`
/// is `BIGINT` and not `INT`, deliberately and for `rate_limit_windows.attempts`'
/// reason, so it is *compared* rather than excluded — which is what lets
/// `EXPECTED_DRIFT_CHANGES` say the column itself drifted by zero instead of
/// saying nothing about it at all.
/// **Still 19 after migration 0043 (2026-09-13, ADR-0018):**
/// `staff_members.is_admin` is `BOOLEAN`, which 0.11.1's `map_scalar` maps
/// outright, so it is *compared* rather than excluded — which is what lets
/// `EXPECTED_DRIFT_CHANGES` say the column drifted by zero rather than say
/// nothing about it at all.
/// **Still 19 after migration 0044 (2026-09-13, ADR-0019), measured, and this
/// is the assertion that makes that migration's "no `bytea`, no `jsonb`"
/// claim mean something.**
///
/// `credentials` adds eleven columns and not one of them lands here. That is a
/// design decision rather than luck: per-kind material in a `jsonb` blob is
/// the obvious shape for a table with eight kinds, a WebAuthn public key is
/// the obvious `bytea`, and both would have been **excluded from the
/// comparison outright** — drift on them unmeasured, with
/// `EXPECTED_DRIFT_CHANGES` saying nothing at all about it. `material`,
/// `issuer` and `subject` are `TEXT`; `counter` is `BIGINT` and not `INT`,
/// because `int4` is one of the six `map_scalar` does not map.
/// **Still 19 after migration 0045 (2026-09-15, RFC-0003 § 4):**
/// `ledger_entries.merchant_id` is `TEXT`, which `map_scalar` maps outright,
/// so it is *compared* rather than excluded — which is what lets
/// `EXPECTED_DRIFT_CHANGES` say the new column itself drifted by zero rather
/// than say nothing at all about it. Same 0.11.1-not-0.12.0 caveat as the two
/// constants above; see `EXPECTED_DRIFT_CHANGES`' note.
/// **Still 19 after migration 0049 (2026-09-23), measured on 0.12.0:**
/// `manual_payments` has no `jsonb`, `bytea` or `int2`/`int4`, and
/// `invoices.paid_out_of_band` is `BOOLEAN`, so all eleven new columns are
/// compared rather than excluded.
/// **19 -> 20 on 2026-10-23 (migration 0053, measured on 0.15.0):**
/// `routing_decisions.considered` is `jsonb`, the router's whole answer as a
/// document. `charges.method_type` is `TEXT` and compared.
const EXPECTED_UNMAPPABLE_COLUMNS: u32 = 20;

/// The `--out-dir` handed to `migrate baseline`, removed when it goes out of
/// scope.
///
/// A `remove_dir_all` as the test's last statement is skipped by every `?`
/// and every failed assertion above it — which is precisely the set of runs
/// that leave something worth not leaving behind. Measured on 2026-09-05
/// while reviewing this test: seven orphaned `vpay-cstack-baseline-*`
/// directories had accumulated in `$TMPDIR` over one afternoon's mutation
/// runs, and the one from a run with `--strict` removed still held the
/// snapshot the tool had written — the failure case where the leaked
/// directory is not empty is exactly the one the old cleanup could not
/// reach.
///
/// Same shape and same reason as `worker_kill9.rs`'s `Workspace`; this file
/// is a separate test binary, so the type is repeated rather than shared.
struct OutDir(std::path::PathBuf);

impl Drop for OutDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Absolute path to the repository root, derived from this test crate's own
/// manifest directory (`backends/tests/integration`) rather than from the
/// process's working directory, which `cargo nextest` does not promise.
fn repo_root() -> anyhow::Result<std::path::PathBuf> {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .context("resolving the repository root from CARGO_MANIFEST_DIR")
}

/// The `cratestack` version string on `PATH`, e.g. `"0.12.0"`.
///
/// # Errors
///
/// Fails if the binary is absent. That is deliberate and matches
/// `just check-schema`, whose own comment gives the reason: a check that
/// downgrades itself to a skip "reports success for a run in which nothing
/// was checked, in a log indistinguishable from one in which everything
/// passed". There is no `#[ignore]` and no early `return Ok(())` below.
fn cratestack_version() -> anyhow::Result<String> {
    let output = std::process::Command::new("cratestack")
        .arg("--version")
        .output()
        .context(
            "the `cratestack` CLI must be on PATH for this test — it is a red failure, not a \
             skip, exactly as `just check-schema` treats the same absence. Install the pinned \
             release with `cargo install cratestack-cli --locked --version 0.12.0` (the version \
             pin lives in `justfile` as `cratestack_version`)",
        )?;
    anyhow::ensure!(
        output.status.success(),
        "`cratestack --version` exited {}",
        output.status
    );
    // "cratestack <semver>"
    let stdout = String::from_utf8(output.stdout).context("`cratestack --version` prints UTF-8")?;
    let version = stdout
        .split_whitespace()
        .nth(1)
        .context("`cratestack --version` should print `cratestack <semver>`")?;
    Ok(version.to_owned())
}

/// The `cratestack_version` the `justfile` pins, read out of the `justfile`.
///
/// The banner below used to name `0.11.1` as a literal beside the version it
/// had actually run. That is a claim about a file this test can read, and a
/// literal keeps printing `0.11.1` after the pin moves — a false sentence in
/// the log of the one test whose entire subject is where a number came from.
///
/// # Errors
///
/// Fails if the `justfile` stops declaring the pin, rather than falling back
/// to a default: a silent default is how the banner would go stale a second
/// time.
fn pinned_cratestack_version(root: &std::path::Path) -> anyhow::Result<String> {
    let justfile =
        std::fs::read_to_string(root.join("justfile")).context("reading the justfile")?;
    let pin = justfile
        .lines()
        .find_map(|line| line.strip_prefix("cratestack_version := "))
        .context("`justfile` should declare `cratestack_version := \"<semver>\"` at column 0")?;
    Ok(pin.trim().trim_matches('"').to_owned())
}

/// Parses `migrate baseline`'s header — `drift detected in 17
/// table(s)/view(s) (86 change(s) total):` — into `(relations, changes)`.
///
/// Tokenised rather than split on `(`, because `table(s)/view(s)` and
/// `change(s)` both contain parentheses and the first draft of this function
/// read `86 change` out of the wrong one.
fn parse_drift_header(stdout: &str) -> anyhow::Result<(u32, u32)> {
    let line = stdout
        .lines()
        .find(|line| line.starts_with("drift detected in "))
        .context(
            "`migrate baseline --strict` printed no `drift detected in …` header. Either the \
             report format changed or the run found no drift at all — and no drift would mean \
             the schema now matches the migrations, which is a claim for a human to check \
             rather than for this test to accept",
        )?;
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let relations = tokens
        .iter()
        .skip_while(|token| **token != "in")
        .nth(1)
        .context("no relation count after `in` in the drift header")?
        .parse()
        .context("the relation count in the drift header is not a number")?;
    let changes = tokens
        .iter()
        .find_map(|token| token.strip_prefix('('))
        .context("no `(N change(s) total)` group in the drift header")?
        .parse()
        .context("the change count in the drift header is not a number")?;
    Ok((relations, changes))
}

/// Every table the report names as present in the live database and absent
/// from `schemas/vpay.cstack`, in the report's own words.
///
/// Keyed on the sentence, not on the `[lossy]` severity label that precedes
/// it. `Op::DropTable` is unconditionally `Destructiveness::Lossy` in
/// `cratestack-migrate` 0.12.0 (`src/ir.rs`), so pinning the label was
/// correct — but it is a second fact about the tool riding on an assertion
/// about vpay's schema, and if the label ever changed this would quietly
/// return an empty set. The test would still fail, and would fail saying the
/// schema now declares every table in the database: the wrong diagnosis, from
/// a helper that had stopped reading the report rather than a schema that had
/// grown.
fn tables_missing_from_the_schema(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| {
            let (_severity, rest) = line.trim().strip_prefix('[')?.split_once("] table `")?;
            let (name, tail) = rest.split_once('`')?;
            tail.starts_with(" exists in the live database but is not declared in the schema")
                .then(|| name.to_owned())
        })
        .collect()
}

/// `schemas/vpay.cstack` measured against the database it claims to mirror.
///
/// The schema's own header lists what it "deliberately does NOT invent shapes
/// for". This test does not take that list on trust — it measures, and the
/// measured set is **larger** than the header's: `oauth_signing_keys` and
/// `oauth_client_assertion_jtis` are lumped under "the authkestra tables" in
/// that prose, but they live in `public` rather than in the `authkestra`
/// schema, so they are two more tables the file omits and not a category it
/// already accounted for. `disabled_clients` was a third until 2026-09-06,
/// when it became the first table this schema models *and* `vpay-db` reads
/// through CrateStack.
///
/// See `docs/plans/exp13-notes/opus.md` for the full CLI transcript and
/// `docs/status.md`, "CrateStack", for what this number means.
#[tokio::test]
async fn the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount() -> anyhow::Result<()> {
    let root = repo_root()?;

    // Printed unconditionally: the grammar that answered is part of the
    // measurement, and `justfile`'s `cratestack_version` pin is reported
    // rather than enforced locally for the reason `check-schema` gives —
    // "CI installs the pin exactly and CI is the gate of record, and blocking
    // every contributor whose PATH carries a newer release is how a gate
    // acquires a local opt-out". The warning on a mismatch is the other half
    // of that recipe's rule and was missing here: measured 2026-09-05, a shim
    // printing `cratestack 9.9.9-review-fake` ran the whole measurement and
    // said nothing about it. Whether a mismatch should instead FAIL this test
    // — the pinned 86 is a number about one grammar — is a maintainer's call,
    // and this matches `check-schema` rather than taking it.
    let pinned = pinned_cratestack_version(&root)?;
    let version = cratestack_version()?;
    eprintln!("cratestack CLI under test: {version} (justfile pins {pinned})");
    if version != pinned {
        eprintln!(
            "WARNING: cratestack {version} on PATH, this repository pins {pinned}. The \
             measurement below still ran in full, but against the {version} grammar, and \
             every constant it asserts was measured against {pinned}."
        );
    }
    let schema = root.join("schemas/vpay.cstack");
    let schema_before = std::fs::read(&schema).context("reading schemas/vpay.cstack")?;

    let (_container, pool, url) = migrated_postgres_with_url().await?;

    // `--out-dir` is outside the checkout, so a `--strict` run that wrote
    // anything despite its documented "no writes" would land here and not in
    // the repository. It is created empty first, so "nothing was written" is
    // an assertion about a directory that exists rather than about one that
    // may simply never have been reached.
    let out_dir =
        OutDir(std::env::temp_dir().join(format!("vpay-cstack-baseline-{}", Uuid::new_v4())));
    std::fs::create_dir_all(&out_dir.0).context("creating the out-dir for migrate baseline")?;

    // `RUST_BACKTRACE` and `RUST_LIB_BACKTRACE` are removed because the CLI's
    // error is `anyhow`'s, which appends "Stack backtrace: …" to the refusal
    // when either is set, and the assertion below compares that refusal
    // byte for byte. A shell that exports `RUST_BACKTRACE=1` failed this test
    // with every count right (measured 2026-10-26); CI sets neither.
    let output = std::process::Command::new("cratestack")
        .env_remove("RUST_BACKTRACE")
        .env_remove("RUST_LIB_BACKTRACE")
        .current_dir(&root)
        .args(["migrate", "baseline"])
        .arg("--schema")
        .arg(&schema)
        .arg("--database-url")
        .arg(&url)
        .arg("--out-dir")
        .arg(&out_dir.0)
        .arg("--strict")
        .output()
        .context("running `cratestack migrate baseline --strict`")?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    eprintln!("--- migrate baseline --strict stdout ---\n{stdout}");
    eprintln!("--- migrate baseline --strict stderr ---\n{stderr}");

    // `--strict` exits non-zero when it finds drift. A zero exit would mean
    // the schema and the migrations agree, which is the one outcome this test
    // must not silently accept — see EXPECTED_DRIFT_CHANGES.
    assert_eq!(
        output.status.code(),
        Some(1),
        "`migrate baseline --strict` must exit 1 on a drifted database"
    );

    let (relations, changes) = parse_drift_header(&stdout)?;
    assert_eq!(
        changes, EXPECTED_DRIFT_CHANGES,
        "the drift between schemas/vpay.cstack and backends/migrations changed: the report \
         counts {changes} pending change(s), this test pins {EXPECTED_DRIFT_CHANGES}. If the \
         schema grew, move the constant and docs/status/cratestack.md's drift record in \
         the same commit and say what closed. If it shrank without an edit to the schema, \
         find out what \
         the report stopped seeing before moving anything"
    );
    assert_eq!(
        relations, EXPECTED_DRIFTED_RELATIONS,
        "the drift is spread over {relations} table(s)/view(s), this test pins \
         {EXPECTED_DRIFTED_RELATIONS}"
    );

    // The exact set, sorted, because the count above is not sufficient on its
    // own and that was measured rather than assumed: adding a `DisabledClient`
    // model for the existing `disabled_clients` table swaps one change for
    // another — the "table … is not declared" line goes away and a "column
    // `disabled_at` default value differs" line takes its place — and the
    // total stays at exactly 86. A whole table entering the schema was
    // invisible to `EXPECTED_DRIFT_CHANGES`. This assertion is what caught
    // it. (`docs/plans/exp13-notes/opus.md`, mutation 2.)
    //
    // That model landed on 2026-09-06 and `disabled_clients` is gone from the
    // list below — but with `@default(now())` rather than
    // `@default(dbgenerated())`, so the replacement line the paragraph above
    // describes never appeared and the count moved after all (86 -> 85).
    // The paragraph stays because the mutation it records is still the one
    // this assertion exists for: the *next* table modelled with a default
    // this tool renders differently will swap a line for a line, and only
    // this list will notice.
    let mut missing = tables_missing_from_the_schema(&stdout);
    missing.sort();
    assert_eq!(
        missing,
        [
            // sqlx's own bookkeeping table. Not a vpay design object and not
            // something `schemas/vpay.cstack` should ever declare — but it is
            // genuinely in the database `sqlx::migrate!` produces, so it is
            // honestly part of the drift rather than something to filter out.
            "_sqlx_migrations",
            // `checkout_sessions` and `refunds` left this list on 2026-09-07
            // with `model CheckoutSession` and `model Refund` (S5). They are
            // the fourth and fifth tables to leave it, and — like `events`
            // and `webhook_deliveries` and unlike `disabled_clients` — they
            // did NOT leave the drift report: they cost 21 and 11 lines now
            // that every column is compared, against one line each while they
            // were invisible. `EXPECTED_DRIFT_CHANGES`' 130 -> 141 note has
            // the per-table table and the five kinds those lines fall into.
            // `events` and `webhook_deliveries` left this list on 2026-09-06
            // with `model Event` / `model WebhookDelivery`. They are the
            // second and third tables ever to leave it, after
            // `disabled_clients` — and unlike that one they did NOT leave
            // the drift report, because their CHECKs and indexes stay
            // undeclared on purpose. That difference is the whole content of
            // `EXPECTED_DRIFT_CHANGES`' 84 -> 101 note.
            "idempotency_keys",
            // The per-merchant invoice number sequence (migration `0036`).
            // Undeclared **deliberately**, and the reason is measured rather
            // than a shortage of time: its only write is
            // `next_number = invoice_number_sequences.next_number + 1`, a
            // `SET` whose right-hand side names the column being set, and
            // `Update{Model}Input` carries values rather than expressions
            // (the same shape `Customers::touch_last_used` wanted `GREATEST`
            // for and could not have). A model would declare a table nothing
            // could write through. `invoices` and `invoice_items` ARE
            // modelled and are therefore absent from this list — see
            // `EXPECTED_DRIFT_CHANGES`.
            "invoice_number_sequences",
            "jobs",
            // These two are `public` tables, not `authkestra` ones. The
            // schema header's "and the authkestra tables" does not cover
            // them; the `authkestra.*` tables really are invisible here,
            // because baseline introspects the connection's own schema.
            "oauth_client_assertion_jtis",
            "oauth_signing_keys",
            // Out of scope FOREVER unless a reason appears (docs/status.md),
            // like `jobs` and `idempotency_keys` above it: the
            // `latest_submit_attempt` ordering `sent_at DESC, id DESC` has no
            // delegate, and `attempt` and `status_code` are both `int4`.
            "provider_requests",
            // ADR-0029 D10's decision row (migration `0053`). An
            // explanation nothing decides from, written once in the
            // transaction that opens its charge and read by an operator:
            // `considered` is `jsonb` and no delegate would read it.
            "routing_decisions",
        ],
        "the set of tables the migrations build and the schema does not declare"
    );

    // ---- the cross-column CHECKs, and what the report does with them ----
    //
    // This is the evidence for the `@@check(expr)` ask recorded in
    // `schemas/vpay.cstack`'s header and in docs/status.md, and the finding is
    // sharper than "the report names them as things the schema cannot
    // express": **it does not name them at all.** Every CHECK the report
    // lists is a single-column one. Every multi-column CHECK in the database
    // is invisible to it, in both directions.
    //
    // The claim being made here is "the report cannot see these", not "these
    // strings do not appear in the report" — and those come apart the moment
    // somebody deletes a constraint, which is the case that matters most.
    // So the live database is read first, from `pg_constraint`, and the
    // absence below is asserted only about constraints that demonstrably
    // exist. Measured 2026-09-05: ten multi-column CHECKs, zero of them
    // reported.
    //
    // `cardinality(conkey) > 1` is the complement of the tool's own filter,
    // and the tool documents it: `cratestack-migrate` 0.12.0's
    // `src/introspect/postgres/mod.rs` lists "Multi-column and zero-column
    // CHECK constraints are skipped … `AddCheck` ties to exactly one column"
    // under Known gaps, and `constraints.rs::introspect_checks` selects
    // `contype = 'c' AND array_length(c.conkey, 1) = 1`. Two consequences for
    // this query. It is scoped to `public` because that is the only schema
    // baseline introspects, so an `authkestra.*` constraint could not be
    // "reported" either way (there are none that are multi-column; measured).
    // And it does NOT cover the *zero*-column case the same upstream rule
    // skips: `cardinality(NULL) > 1` is NULL, so a `CHECK` referencing no
    // column at all would be missing from both sides of this comparison.
    // There are none on a `public` table here — the only two in the database,
    // `cardinal_number_domain_check` and `yes_or_no_check`, are
    // `information_schema` domain constraints — which is why the list stays
    // "multi-column" rather than growing a second branch for a case vpay does
    // not have.
    let multi_column_checks: Vec<(String, String)> = sqlx::query(
        "SELECT conrelid::regclass::text AS tbl, conname AS name \
         FROM pg_constraint \
         WHERE contype = 'c' AND connamespace = 'public'::regnamespace \
           AND cardinality(conkey) > 1 \
         ORDER BY tbl, name",
    )
    .fetch_all(&pool)
    .await
    .context("reading the live database's multi-column CHECK constraints")?
    .iter()
    .map(|row| (row.get("tbl"), row.get("name")))
    .collect();
    let observed: Vec<(&str, &str)> = multi_column_checks
        .iter()
        .map(|(table, name)| (table.as_str(), name.as_str()))
        .collect();
    assert_eq!(
        observed,
        [
            // Issue #79, migration 0062: a payer mask is absent or exactly
            // the mask of this row's normalised `payer_ref` — so neither an
            // unmasked number nor a mask beside erasure's marker can be
            // stored. Two columns, so invisible to the report;
            // `vpay-db`'s
            // `migration_0062_backfills_the_payer_mask_and_leaves_the_rest_null`
            // is what proves it fires.
            ("charges", "payer_ref_masked_derives_from_payer_ref"),
            ("checkout_sessions", "urls_match_ui_mode"),
            // VP-6a, migration 0056 (ADR-0036), bounded by migration 0063
            // (ADR-0038, issue #152): a console key lives at most 720 hours
            // from `paired_at`. Two columns, so the drift report is
            // blind to it; `vpay-db`'s
            // `a_console_key_lives_at_most_thirty_days_and_the_database_says_so`
            // is what proves it fires. (`staff_sessions_token_expiry_is_paired`
            // and `staff_sso_attempts_lifetime_is_positive` left this list with
            // their tables in the same migration.)
            ("console_keys", "console_keys_lives_at_most_thirty_days"),
            // ADR-0019, migration 0044. All three are multi-column and
            // therefore contribute NOTHING to `EXPECTED_DRIFT_CHANGES` —
            // the migration declares eleven CHECKs and the report sees
            // eight. This list is the only thing that would notice one of
            // the three being deleted.
            (
                "credentials",
                "credentials_federated_carries_identity_and_no_material",
            ),
            (
                "credentials",
                "credentials_only_a_password_may_require_change"
            ),
            ("credentials", "credentials_transient_kinds_expire"),
            // Migration 0041's pair rule (2026-09-11): a customer has both
            // coordinates or neither, because half a coordinate is a line
            // right round the planet. `(a IS NULL) = (b IS NULL)`, so
            // multi-column and invisible here — deleting it moves
            // `EXPECTED_DRIFT_CHANGES` by exactly zero, and
            // `a_half_written_coordinate_is_refused_by_the_database` is the
            // only thing that can see it go.
            //
            // It carries `anonymized_at IS NOT NULL` like the two shape
            // CHECKs below, and that disjunct is load-bearing for a reason
            // none of them has: it is what leaves
            // `anonymized_customers_carry_the_marker` as the ONLY constraint
            // that can fire on a row claiming to be erased, so the marker
            // CHECK's coverage of the coordinate is attributable one column
            // at a time.
            ("customers", "address_coordinates_are_both_or_neither"),
            // Migration 0041's country shape, widened by `anonymized_at IS
            // NOT NULL` so the redaction marker is admissible — which is what
            // makes it multi-column and puts it here.
            ("customers", "address_country_is_iso_3166_1_alpha_2"),
            // Migration 0041's erasure invariant, and the most consequential
            // constraint in this list: a row whose `anonymized_at` is set
            // holds nothing of the payer's in any of ELEVEN identifier
            // columns — the literal `[redacted]` in the nine text ones, and
            // NULL in the two coordinate ones, which cannot carry a marker
            // because there is no integer that is not a possible place. It is what turns "the erasure wrote every column" from
            // two call sites remembering into something Postgres refuses to
            // let be untrue — and the drift report cannot see it at all,
            // which is why
            // `an_anonymised_customer_carries_the_marker_in_every_identifier_column`
            // asserts it directly.
            ("customers", "anonymized_customers_carry_the_marker"),
            // S4a's one-of rule: a customer must have at least one of `name`,
            // `email` and `phone`. The one whose invisibility
            // to the report is *most* consequential, because it is a table
            // `schemas/vpay.cstack` genuinely models — so a reader of the
            // report could reasonably believe `customers` is fully compared.
            //
            // 0041 deliberately did NOT relax it. The design note it was
            // written from proposed `anonymized_at IS NOT NULL OR (...)`, on
            // the assumption that anonymisation NULLs the identifiers; it
            // writes the marker instead, which is not NULL, so the relaxation
            // would have weakened a live constraint to buy no behaviour. It
            // now also backstops the erasure: a future one that NULLed the
            // three identifiers rather than marking them is refused outright.
            ("customers", "at_least_one_identifier"),
            // 0034's MSISDN shape, MOVED here by 0041 from the single-column
            // set the drift report can see — the `-1` in
            // `EXPECTED_DRIFT_CHANGES`' 172 -> 176. It gained
            // `anonymized_at IS NOT NULL` for the same reason the country
            // check has it, and `anonymized_customers_carry_the_marker` above
            // is what stops that disjunct being a hole: an anonymised row's
            // phone may be the marker and nothing else.
            ("customers", "phone_is_a_canonical_msisdn"),
            ("idempotency_keys", "complete_has_a_response"),
            // S4b's line arithmetic: `amount = quantity * unit_amount`. The
            // only reason `invoice_items.amount` can be a stored column
            // rather than a `GENERATED` one — which cratestack has no
            // representation for.
            ("invoice_items", "amount_is_the_product"),
            // S4b's four invoice invariants, plus migration `0042`'s fifth.
            // Together they are what makes
            // "draft -> open -> paid | void | uncollectible" a property of
            // the database rather than of five call sites remembering, and
            // every one of them is invisible to the drift report — which is
            // why the cases below exercise them against a real Postgres
            // by trying to store the row each one refuses.
            ("invoices", "amounts_add_up"),
            ("invoices", "number_is_assigned_at_finalize"),
            ("invoices", "only_a_live_invoice_has_an_intent"),
            ("invoices", "paid_means_nothing_remaining"),
            // Migration `0042`'s over-refund guard (issue #91, D5):
            // `amount_refunded <= amount_paid`. `payment_intents`'
            // `no_over_refund` applied to the document rather than to the
            // intent, and invisible here for exactly the same reason — which
            // is why it is the CHECK
            // `two_refunds_against_one_invoice_add_up_and_an_over_refund_is_refused`
            // reaches through the settlement rather than one this report
            // could ever notice going missing.
            ("invoices", "paid_names_how"),
            // Migration `0049` (RFC-0004 § 6, 2026-09-23). The flag means
            // the document is settled, and a document paid out of band had
            // no intent for a rail refund to be recorded against. With
            // `paid_names_how` above and `received_before_recorded` below,
            // the four this migration adds; all invisible to the report, so
            // `the_out_of_band_invariants_are_enforced_by_the_database_itself`
            // in `invoices.rs` writes each forbidden row.
            ("invoices", "paid_out_of_band_is_never_refunded"),
            ("invoices", "paid_out_of_band_means_paid"),
            ("invoices", "refunded_at_most_paid"),
            ("jobs", "lock_is_paired"),
            // RFC-0003 § 4's pair rule, migration `0045`:
            // `(account = 'merchant_payable') = (merchant_id IS NOT NULL)`.
            // It is `vpay_ledger::AccountKind`'s sum type expressed in SQL —
            // exactly one of the three accounts is tenant-scoped — and it is
            // the *load-bearing* half of that migration, because it is what
            // stops a nullable `merchant_id` from being a hole in invariant 2.
            // Multi-column, so this report cannot see it in either direction,
            // which is why `a_merchant_payable_entry_must_name_its_merchant`
            // and `a_pooled_account_entry_must_not_name_a_merchant` write both
            // rows it refuses instead of trusting a line here.
            (
                "ledger_entries",
                "ledger_entries_merchant_id_iff_merchant_payable",
            ),
            // Migration `0049`: `received_at <= created_at + 30s` — a
            // merchant cannot have received money after vpay recorded it.
            ("manual_payments", "received_before_recorded"),
            ("oauth_signing_keys", "active_key_has_no_expiry"),
            ("oauth_signing_keys", "expiry_after_creation"),
            // Migration 0054: an intent names a charge's type only beside its
            // rail. `charge_method_type IS NULL OR charge_rail IS NOT NULL`
            // spans both columns, so the drift report cannot see it and it
            // moves `EXPECTED_DRIFT_CHANGES` by zero (212 measured in CI on
            // 2026-10-24, the same as without it).
            ("payment_intents", "charge_method_type_needs_a_rail"),
            ("payment_intents", "lpe_paired"),
            // The over-refund guard.
            ("payment_intents", "no_over_refund"),
            ("provider_requests", "response_is_paired"),
            // The refund-capability coherence rule.
            ("providers", "partial_refunds_imply_refunds"),
            ("refunds", "failure_paired"),
            // ADR-0017. "Enrolled" is one fact with two columns, so no code
            // path can leave a sealed TOTP secret behind with no enrolment
            // date, or claim an enrolment with no secret. Multi-column, so
            // the drift report is blind to it in both directions — which is
            // exactly why this list is read from the live database.
            // `staff_members_totp_is_paired` was here until migration
            // 0044. It is not missing: it DISSOLVED. "Enrolled" was one
            // fact spread over `totp_secret` and `totp_enrolled_at`, and
            // under ADR-0019 enrolment is the EXISTENCE of a `totp`
            // credential row — so there is no second column for the first
            // to disagree with. A constraint removed by making the state
            // unrepresentable, which is the only good reason to remove
            // one. `a_malformed_credential_is_refused_by_the_database`
            // pins the three that replaced it.
            // Migration 0040, issue #88 item 1. A `/dash/v1` token and the
            // instant it dies are one fact: a token with no expiry is one the
            // dashboard cannot decide about and re-mints on every render,
            // which is a credential operation per page view.
            ("staff_sessions", "staff_sessions_token_expiry_is_paired"),
            // ADR-0030, migration 0050: `expires_at > created_at`. Multi-column, so
            // the drift report cannot see it; `the_sso_attempt_table_refuses_malformed_rows`
            // in vpay-db asserts it fires.
            (
                "staff_sso_attempts",
                "staff_sso_attempts_lifetime_is_positive"
            ),
        ],
        "the multi-column CHECK constraints backends/migrations builds. This list is read from \
         the live database rather than from the report precisely because the report cannot see \
         it — so if a constraint is deleted from a migration, this assertion is what notices, \
         and the drift count below cannot"
    );

    // None of the thirty-three reaches the report. (This line and the one below
    // said "twenty-five" at VP-6a and "twenty-seven" in the first draft of VPA-2,
    // both wrong: the list was counted on 2026-10-28 and has thirty-three
    // entries, the same thirty-three `pg_constraint` returns. They said "eleven" until 2026-09-10, and "eighteen" until 2026-09-15; the
    // list was twenty-five entries long when migration 0045 added the
    // twenty-sixth, so the correction of 2026-09-10 had itself gone stale by
    // seven. Counted, not estimated. The lesson the 2026-09-10 note drew
    // stands and is now twice-earned: a comment that miscounts the list
    // beside it is the one a reader trusts instead of counting, and nothing
    // in this file fails when it drifts — only a reader does.)
    //
    // Matched as the shape the report renders a CHECK in — ``CHECK `name` ``,
    // from `cratestack-cli` 0.12.0's `src/migrate/drift_report.rs::describe`,
    // which is the only way an `Op::AddCheck`/`Op::DropCheck` is ever printed
    // — rather than as a bare substring of the whole report. Detection is
    // identical and the false-positive class goes away: this repository names
    // constraints by pattern, so `amount_non_negative` already appears on
    // three tables and `id_length` on two, and a bare `contains` would trip on
    // a multi-column CHECK that merely shares a name with a reported
    // single-column one on some other table. It would trip red, not green —
    // but with a message accusing the tool of a change it had not made.
    for (table, name) in &observed {
        let rendered = format!("CHECK `{name}`");
        assert!(
            !stdout.contains(&rendered),
            "`{table}.{name}` is a multi-column CHECK that `migrate baseline` did not mention on \
             2026-09-05 (and, for `customers.at_least_one_identifier`, on 2026-09-06) at \
             cratestack 0.11.1, nor on 2026-09-07 at 0.12.0. It does now. That is a \
             change in what the tool \
             can see — very likely the cross-column CHECK support this repository has been \
             asking for — and it wants recording in docs/status.md and schemas/vpay.cstack's \
             header rather than a constant bump: {stdout}"
        );
    }

    // Many of the thirty-three sit on tables the schema *does* model, so their
    // absence is not the table being skipped. Two of those tables are pinned
    // below: a single-column CHECK on each of `providers` and
    // `payment_intents` IS reported, which is what separates "the tool cannot
    // see cross-column CHECKs" from "the tool said nothing about `providers`
    // or `payment_intents` at all". (This said "Three of the eighteen" until
    // 2026-09-15 and had been at odds with the two-element loop below it and
    // with the list above it for longer than that; the loop is the thing that
    // runs, so the prose was moved onto it rather than the other way round.)
    //
    // Why this matters beyond the `@@check` ask: a future `--strict` run that
    // exits 0 would say nothing whatever about the over-refund guard or the
    // refund-capability rule — the two constraints the migrations added
    // *because* the grammar could not express them are exactly the two a
    // green drift report cannot vouch for. Deleting `CONSTRAINT
    // no_over_refund` from migration 0003 leaves the count below at 86,
    // measured; `over_refund_is_rejected_by_the_database` above is what
    // catches that, and the `pg_constraint` assertion here is what catches it
    // in this test.
    for reported in [
        // providers, alongside the invisible partial_refunds_imply_refunds
        "CHECK `code_length` exists in the live database but is not declared in the schema",
        // payment_intents, alongside the invisible no_over_refund
        "CHECK `amount_refunded_non_negative` exists in the live database but is not declared in \
         the schema",
    ] {
        assert!(
            stdout.contains(reported),
            "expected the report to carry `{reported}` — a single-column CHECK on the same table \
             as one of the invisible cross-column ones: {stdout}"
        );
    }

    // The report's own account of what it declined to compare.
    let unmappable: u32 = stdout
        .lines()
        .find_map(|line| {
            line.split_whitespace()
                .next()
                .filter(|_| line.contains("could not confidently map"))
                .and_then(|count| count.parse().ok())
        })
        .context("the report should carry a `N column(s) … could not confidently map` line")?;
    assert_eq!(
        unmappable, EXPECTED_UNMAPPABLE_COLUMNS,
        "the number of columns excluded from the comparison changed; see \
         EXPECTED_UNMAPPABLE_COLUMNS for why that invalidates the count above rather than \
         merely accompanying it"
    );

    // `--strict` documents "no snapshot was written and no baseline row was
    // recorded". Both halves are checked below — the snapshot against the
    // out-dir and the repository, the baseline row against the database.
    assert_eq!(
        stderr.trim(),
        format!(
            "Error: migrate baseline: --strict refuses to baseline with {EXPECTED_DRIFT_CHANGES} \
             pending drift change(s); resolve the drift above (or drop --strict) and try again. \
             No snapshot was written and no baseline row was recorded."
        ),
        "the strict refusal should name the same count the report did"
    );
    let written: Vec<_> = std::fs::read_dir(&out_dir.0)
        .context("listing the out-dir after the run")?
        .collect::<Result<Vec<_>, _>>()
        .context("listing the out-dir after the run")?
        .iter()
        .map(|entry| entry.file_name())
        .collect();
    assert!(
        written.is_empty(),
        "`--strict` promises no writes when it finds drift, and wrote {written:?}"
    );
    assert!(
        !root.join("migrations").exists(),
        "`--out-dir` was pointed outside the checkout; a `migrations/` directory at the \
         repository root means the flag was ignored and the default was used"
    );
    assert_eq!(
        std::fs::read(&schema).context("re-reading schemas/vpay.cstack")?,
        schema_before,
        "measuring the schema must not edit it"
    );

    // The other half of the promise, and the half nothing else here could
    // notice. A recorded baseline row means a `cratestack_migrations` table
    // (`cratestack-cli` 0.12.0, `src/migrate/baseline_cmd.rs`), and
    // introspection excludes that table from its own table list
    // (`cratestack-migrate` 0.12.0, `src/introspect/postgres/tables.rs`) — so
    // if `--strict` did write one, the 86 above would not move and the set of
    // undeclared tables would not grow. docs/status.md asserted this from a
    // run someone did by hand; it is read from the database now.
    let baseline_row_table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.cratestack_migrations')::text")
            .fetch_one(&pool)
            .await
            .context("checking whether migrate baseline recorded a baseline row")?;
    assert_eq!(
        baseline_row_table, None,
        "`--strict` promises no baseline row was recorded, and a `cratestack_migrations` table \
         exists. Nothing else in this test could see that: the drift report never lists that \
         table"
    );

    Ok(())
}

// --- migration 0031 (refunds.fee) ------------------------------------------

/// Inserts a `refunds` row (migration `0017`) with a given `fee` (migration
/// `0031`).
///
/// `Option<i64>` and not `i64`, because the distinction between `NULL` and `0`
/// is the entire subject of the two tests below. Written as raw SQL for the
/// reason the header gives for every other insert in this file: `vpay_db`'s
/// refunds repository has a read and no write, so there is nothing to route an
/// insert through, and the subject here is what *the database* enforces.
async fn insert_refund(
    pool: &PgPool,
    id: &str,
    payment_intent_id: &str,
    fee: Option<i64>,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    sqlx::query(
        "INSERT INTO refunds \
            (id, payment_intent_id, amount, currency_code, status, fee) \
         VALUES ($1, $2, 1000, 'XAF', 'pending', $3)",
    )
    .bind(id)
    .bind(payment_intent_id)
    .bind(fee)
    .execute(pool)
    .await
}

/// Issue #46's whole point, at the layer that would otherwise quietly lose it:
/// an unknown fee and a zero fee must be two different rows, and neither may
/// become the other on the way in or out.
///
/// A `DEFAULT 0` on the column, or a writer that mapped `None` to `0`, would
/// still let every other assertion about `refunds.fee` pass — the column would
/// exist, be `BIGINT`, and round-trip a number. This is the case that fails.
#[tokio::test]
async fn an_unreported_refund_fee_stays_null_and_never_becomes_zero() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;
    insert_payment_intent(&pool, "pi_fee", 5_000, 0, 0).await?;

    insert_refund(&pool, "re_unknown", "pi_fee", None).await?;
    insert_refund(&pool, "re_free", "pi_fee", Some(0)).await?;
    insert_refund(&pool, "re_charged", "pi_fee", Some(250)).await?;

    // And the case a `DEFAULT 0` would quietly rewrite: a writer that does
    // not mention the column at all. This is the shape a refunds repository
    // written before it knew about `fee` would have, and binding NULL
    // explicitly above does not exercise it — measured 2026-09-05, adding
    // `DEFAULT 0` to migration 0031 left every other assertion here green.
    sqlx::query(
        "INSERT INTO refunds (id, payment_intent_id, amount, currency_code, status) \
         VALUES ('re_omitted', 'pi_fee', 1000, 'XAF', 'pending')",
    )
    .execute(&pool)
    .await
    .context("inserting a refund whose INSERT does not mention `fee` at all")?;

    let read = |id: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<i64>>("SELECT fee FROM refunds WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
        }
    };

    assert_eq!(
        read("re_unknown").await?,
        None,
        "a refund written without a fee must read back as unknown, not as free — the column has \
         no DEFAULT for exactly this reason"
    );
    assert_eq!(
        read("re_free").await?,
        Some(0),
        "a rail that reported the movement cost nothing must stay distinguishable from one that \
         reported nothing at all"
    );
    assert_eq!(read("re_charged").await?, Some(250));
    assert_eq!(
        read("re_omitted").await?,
        None,
        "an INSERT that never mentions `fee` must leave it unknown — the column must have no \
         DEFAULT, or every refund vpay ever writes claims to have been free"
    );

    Ok(())
}

/// `fee_non_negative` (migration `0031`) fires.
///
/// A negative fee would be a rebate, which vpay has no concept of; rendered
/// onto the `refund` object it would show a merchant a cost that credits them.
/// The CHECK is what stops it, and this proves the CHECK rather than the SQL
/// merely parsing.
#[tokio::test]
async fn a_negative_refund_fee_is_rejected_by_the_database() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;
    insert_payment_intent(&pool, "pi_fee_negative", 5_000, 0, 0).await?;

    let err = insert_refund(&pool, "re_negative", "pi_fee_negative", Some(-1))
        .await
        .expect_err("a negative fee must be rejected");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.constraint(),
        Some("fee_non_negative"),
        "the rejection must come from 0031's CHECK specifically"
    );

    Ok(())
}

/// The migrations runbook's one-off repair for issue #76,
/// `deploy/operator-sql/0028-checksum-repair.sql`, is executed here, verbatim
/// out of the file, against a real database deliberately
/// put into the broken state — and the proof is that `sqlx::migrate!` refuses
/// to run before it and runs clean after it.
///
/// **This test exists because the value in the runbook was wrong when first
/// written.** It carried the SHA-384 of the migration's *original* bytes,
/// which is exactly what a broken database already holds: the `UPDATE` would
/// have reported `UPDATE 1`, changed nothing, and the binary would have kept
/// exiting 78 — discovered by an on-call operator, against production, with
/// the runbook telling them it had worked. The direction of the repair is the
/// whole content of the fix and no reader can check it by eye; both values are
/// 96 hex characters of noise.
///
/// The SQL is *parsed out of the markdown* rather than restated here. A copy
/// in this file would pin the code to itself; the document is what an operator
/// runs, so the document is what must be pinned to a database.
#[tokio::test]
async fn the_0028_repair_in_the_runbook_fixes_a_database_that_applied_the_original()
-> anyhow::Result<()> {
    let (_container, pool, url) = migrated_postgres_with_url().await?;

    let runbook_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../deploy/operator-sql/0028-checksum-repair.sql");
    let runbook = std::fs::read_to_string(&runbook_path)
        .with_context(|| format!("reading {}", runbook_path.display()))?;

    // The checksum a fresh database — the state every new deployment is in —
    // records for migration 28. This is the value the repair must write.
    let current_hex = checksum_28(&pool).await?;
    assert!(
        runbook.contains(&current_hex),
        "the runbook must state the checksum a database built from the CURRENT migration files \
         holds; it prints as {current_hex}"
    );
    assert!(
        runbook.contains(ORIGINAL_0028_SHA384),
        "the runbook must ALSO state the original file's SHA-384, or an operator cannot tell \
         which of the two states their database is in before running anything"
    );

    // Put this database into the broken state: the one a stack brought up
    // between #37 and #39 is in.
    sqlx::query("UPDATE _sqlx_migrations SET checksum = decode($1, 'hex') WHERE version = 28")
        .bind(ORIGINAL_0028_SHA384)
        .execute(&pool)
        .await
        .context("rewinding migration 28's checksum to the original file's")?;
    assert_eq!(checksum_28(&pool).await?, ORIGINAL_0028_SHA384);

    // The negative control, and the reason this whole page exists: the migrator
    // now refuses, exactly as the runbook's trigger says.
    //
    // On its OWN pool, which is closed immediately afterwards, and that is not
    // tidiness. `Migrator::run_direct` takes a Postgres advisory lock
    // (`conn.lock()`) and returns `Err(VersionMismatch)` *before* reaching its
    // `conn.unlock()` — read it in sqlx-core 0.9.0
    // `src/migrate/migrator.rs`. A refused migration therefore hands its
    // connection back to the pool still holding the lock, and the next
    // `run()` — which gets a different connection — blocks in Postgres until
    // the leaking connection is reaped at `idle_timeout` (10 minutes by
    // default). Measured before this was understood: this one test took
    // **1201 s**, against 1.5-2.0 s for every other test in this file.
    //
    // In production the process exits 78 on that error, which closes the
    // connection and releases the lock, so this is a test-harness problem
    // rather than an operational one. It is written down here because the
    // symptom — a migration that hangs instead of failing — looks nothing like
    // its cause.
    let refusal = {
        let solo = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&url)
            .await
            .context("a dedicated pool for the refused migration")?;
        let refusal = sqlx::migrate!("../../migrations")
            .run(&solo)
            .await
            .expect_err("a database holding the original 0028 checksum must be refused");

        // The lock is observed rather than asserted from the source above.
        let held: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND granted",
        )
        .fetch_one(&pool)
        .await
        .context("counting advisory locks while the refused connection is still open")?;
        assert_eq!(
            held, 1,
            "a refused migration leaves sqlx's advisory lock held on its connection; if this \
             is 0, sqlx has started unlocking on the error path and the dedicated pool below \
             can be dropped"
        );

        solo.close().await;
        refusal.to_string()
    };
    assert!(
        refusal.contains("28") && refusal.contains("modified"),
        "the refusal must be the one the runbook's trigger quotes, not some other failure: \
         {refusal}"
    );

    // The runbook's own `UPDATE`, character for character.
    let repair = sql_statement_containing(&runbook, "UPDATE _sqlx_migrations").context(
        "deploy/operator-sql/0028-checksum-repair.sql must carry a statement updating \
         _sqlx_migrations",
    )?;
    // `AssertSqlSafe` because sqlx 0.9 refuses a non-`'static` query string
    // without an explicit audit. The audit is: this string comes from a
    // tracked markdown file in this repository, reviewed like any other source
    // file, and running it verbatim is the entire point of the test — a
    // paraphrase here would prove the paraphrase.
    let repaired = sqlx::query(sqlx::AssertSqlSafe(repair))
        .execute(&pool)
        .await
        .context("running the runbook's repair verbatim")?;
    assert_eq!(
        repaired.rows_affected(),
        1,
        "the runbook says to expect `UPDATE 1`"
    );

    assert_eq!(
        checksum_28(&pool).await?,
        current_hex,
        "after the repair the database must hold the CURRENT file's checksum — writing the \
         original back is a no-op against exactly the databases this repair is for"
    );

    // And the thing the operator actually wants: the binary boots again.
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .context("after the repair the migrator must run clean, which is what booting is")?;

    Ok(())
}

/// SHA-384 of `0028_create-checkout-sessions.sql` as it shipped, before PR
/// #39's `@vpay` -> `@vaam-apps` comment rename:
///
/// ```text
/// git show d0b602e:backends/migrations/0028_create-checkout-sessions.sql | sha384sum
/// ```
///
/// A literal because it is a fact about git history, which cannot change. The
/// value the repair *writes* is not a literal anywhere in this test — it is
/// read off a freshly migrated database.
const ORIGINAL_0028_SHA384: &str = "f4d1a8e11606df3e3d0b3fb2a0a0483668b53813fb1baa6598ca3fdc2e105db162c4d43e8ea0e2790a4baecbce8ae252";

/// Migration 28's stored checksum as lowercase hex — the spelling
/// `encode(checksum, 'hex')` gives an operator following the runbook, so the
/// test compares what they would compare.
async fn checksum_28(pool: &PgPool) -> anyhow::Result<String> {
    let raw: Vec<u8> =
        sqlx::query_scalar("SELECT checksum FROM _sqlx_migrations WHERE version = 28")
            .fetch_one(pool)
            .await
            .context("migration 28's checksum, as sqlx::migrate! recorded it")?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

/// The first statement of `script` containing `needle`, without its `--`
/// comment lines.
///
/// Parsing the operator's script instead of restating its SQL is the point of
/// the test that calls this: a procedure nothing executes is a procedure nobody
/// has checked.
fn sql_statement_containing(script: &str, needle: &str) -> Option<String> {
    let code: Vec<&str> = script
        .lines()
        .filter(|line| !line.trim_start().starts_with("--"))
        .collect();
    code.join("\n")
        .split_inclusive(';')
        .map(str::trim)
        .find(|statement| statement.contains(needle))
        .map(str::to_owned)
}

// ------------------------------------------------- migration 0037 (S5) ----
//
// Three properties of the enum -> TEXT + CHECK conversion, none of which had
// a test when the branch was first proposed for review: that a populated
// database survives it, that the CHECKs it puts in place of the four dropped
// types actually refuse, and that the partial index it drops and rebuilds is
// still the one the crash-recovery sweep plans against.
//
// The reason the gap mattered: deleting any one of 0037's six `ADD CONSTRAINT
// … _enum_check` statements left `just ci` entirely green, and a money
// vocabulary that Postgres no longer closes is open — `charges.state` could
// then hold a label no `vpay-core` state machine knows, in a column the
// settlement compare-and-swap reads.

/// The six labels `charge_state` carried, and the four of them that are live.
///
/// Spelled here rather than imported because this suite's subject is what the
/// *database* enforces: a constant shared with `vpay-db` would make the test
/// agree with the code it is meant to be independent of.
const CHARGE_STATE_LABELS: [&str; 6] = [
    "submitting",
    "submitted",
    "pending",
    "unresolved",
    "succeeded",
    "failed",
];
const INTENT_STATUS_LABELS: [&str; 5] = [
    "requires_payment_method",
    "requires_action",
    "processing",
    "succeeded",
    "canceled",
];
const REFUND_STATUS_LABELS: [&str; 4] = ["pending", "succeeded", "failed", "canceled"];
const FAILURE_CODE_LABELS: [&str; 11] = [
    "insufficient_funds",
    "payer_timeout",
    "payer_declined",
    "invalid_payer",
    "payer_limit_reached",
    "payer_account_blocked",
    "invalid_payee",
    "payee_account_blocked",
    "provider_account_blocked",
    "provider_unavailable",
    "provider_error",
];

/// Migration 0037 applied to a **populated** database keeps every stored
/// label, drops all four types, and rebuilds the partial index.
///
/// `migration_0033_changes_no_stored_capability_on_a_populated_table`'s
/// device, and for the same reason: the claim an upgrade depends on is about
/// rows that already exist, and only a database can settle it. The table is
/// put back into its pre-0037 shape — four native enum types, six enum-typed
/// columns, `charges_live_idx` as a PARTIAL index over the enum — then seeded
/// with **every label of every one of the four types**, and then 0037's own
/// text is applied via `include_str!` rather than a copy of its statements,
/// so the file and this test cannot drift apart.
///
/// The restored partial index is load-bearing rather than decoration. Postgres
/// refuses to alter a column a partial index predicate depends on:
///
/// ```text
/// ERROR:  operator does not exist: text = charge_state
/// ```
///
/// so if 0037 ever loses its `DROP INDEX charges_live_idx`, this test fails
/// on that error instead of quietly proving nothing.
#[tokio::test]
async fn migration_0037_keeps_every_stored_label_on_a_populated_database() -> anyhow::Result<()> {
    /// Migration 0037 itself, read from the file.
    const MIGRATION_0037: &str =
        include_str!("../../../migrations/0037_money-tables-cratestack-shape.sql");

    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;

    // --- back to the pre-0037 shape ---------------------------------------
    //
    // The four `CREATE TYPE`s are migrations 0003, 0004, 0014 and 0017's, in
    // their declared order; the six `ALTER COLUMN`s are the columns 0037
    // converts, and the index is 0014's.
    let restore = format!(
        "ALTER TABLE payment_intents DROP CONSTRAINT payment_intents_status_enum_check; \
         ALTER TABLE payment_intents \
             DROP CONSTRAINT payment_intents_last_payment_error_code_enum_check; \
         ALTER TABLE charges DROP CONSTRAINT charges_state_enum_check; \
         ALTER TABLE charges DROP CONSTRAINT charges_failure_code_enum_check; \
         ALTER TABLE refunds DROP CONSTRAINT refunds_status_enum_check; \
         ALTER TABLE refunds DROP CONSTRAINT refunds_failure_code_enum_check; \
         CREATE TYPE intent_status AS ENUM ('{intents}'); \
         CREATE TYPE charge_state AS ENUM ('{charges}'); \
         CREATE TYPE refund_status AS ENUM ('{refunds}'); \
         CREATE TYPE failure_code AS ENUM ('{failures}'); \
         DROP INDEX charges_live_idx; \
         ALTER TABLE payment_intents ALTER COLUMN status TYPE intent_status \
             USING status::intent_status; \
         ALTER TABLE payment_intents ALTER COLUMN last_payment_error_code TYPE failure_code \
             USING last_payment_error_code::failure_code; \
         ALTER TABLE charges ALTER COLUMN state TYPE charge_state USING state::charge_state; \
         ALTER TABLE charges ALTER COLUMN failure_code TYPE failure_code \
             USING failure_code::failure_code; \
         ALTER TABLE refunds ALTER COLUMN status TYPE refund_status USING status::refund_status; \
         ALTER TABLE refunds ALTER COLUMN failure_code TYPE failure_code \
             USING failure_code::failure_code; \
         CREATE INDEX charges_live_idx ON charges (state) \
             WHERE state IN ('submitting', 'submitted', 'pending', 'unresolved');",
        intents = INTENT_STATUS_LABELS.join("', '"),
        charges = CHARGE_STATE_LABELS.join("', '"),
        refunds = REFUND_STATUS_LABELS.join("', '"),
        failures = FAILURE_CODE_LABELS.join("', '"),
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(restore))
        .execute(&pool)
        .await
        .context("restoring the pre-0037 shape must succeed")?;

    // The restore has to be real before anything below means anything. A
    // reversal that silently did nothing would make this whole test vacuous,
    // which is the failure `migration_0033_…` records having guarded against.
    let types_before: Vec<String> = sqlx::query_scalar(
        "SELECT typname::text FROM pg_type \
         WHERE typname IN ('intent_status', 'charge_state', 'refund_status', 'failure_code') \
         ORDER BY typname",
    )
    .fetch_all(&pool)
    .await
    .context("listing the restored enum types must succeed")?;
    assert_eq!(
        types_before,
        vec![
            "charge_state",
            "failure_code",
            "intent_status",
            "refund_status"
        ],
        "the pre-0037 shape has to carry all four native enum types, or the migration below is \
         applied to a database it was never meant for"
    );
    let live_index_before: String =
        sqlx::query_scalar("SELECT indexdef FROM pg_indexes WHERE indexname = 'charges_live_idx'")
            .fetch_one(&pool)
            .await
            .context("reading the restored charges_live_idx must succeed")?;
    assert!(
        live_index_before.contains(" WHERE "),
        "charges_live_idx must be restored as a PARTIAL index — its predicate is what makes \
         0037's DROP INDEX necessary, and without it this test cannot fail for the reason it \
         exists: {live_index_before}"
    );

    // --- one row per label of every one of the four types -----------------
    //
    // `failure_code` is spread across three tables, which is why it is
    // dropped last in the migration; the loops below place all eleven of its
    // labels across those three so the DROP has something to trip on if the
    // ordering is ever wrong.
    for (status, failure) in INTENT_STATUS_LABELS.iter().zip(FAILURE_CODE_LABELS) {
        sqlx::query(
            "INSERT INTO payment_intents \
                (id, merchant_id, livemode, amount, currency_code, status, \
                 last_payment_error_code, last_payment_error_message, payment_method_types, \
                 client_secret_suffix) \
             VALUES ($1, 'merchant_1', false, 5000, 'XAF', $2::intent_status, \
                     $3::failure_code, 'a rail said so', '[]'::jsonb, \
                     replace(gen_random_uuid()::text, '-', ''))",
        )
        .bind(format!("pi_label_{status}"))
        .bind(status)
        .bind(failure)
        .execute(&pool)
        .await
        .with_context(|| format!("seeding an intent in status {status}"))?;
    }
    // The charges take `failure_code`'s LAST six labels and the intents above
    // took its first five, so all eleven are stored somewhere across the three
    // tables — which is what gives 0037's `DROP TYPE failure_code` something
    // to trip on if it were ever ordered before one of the conversions.
    for (state, failure) in CHARGE_STATE_LABELS
        .iter()
        .zip(FAILURE_CODE_LABELS.into_iter().skip(5))
    {
        // One intent per charge: `one_charge_per_intent` is a unique index.
        sqlx::query(
            "INSERT INTO payment_intents \
                (id, merchant_id, livemode, amount, currency_code, status, \
                 payment_method_types, client_secret_suffix) \
             VALUES ($1, 'merchant_1', false, 5000, 'XAF', 'processing'::intent_status, \
                     '[]'::jsonb, replace(gen_random_uuid()::text, '-', ''))",
        )
        .bind(format!("pi_for_{state}"))
        .execute(&pool)
        .await
        .with_context(|| format!("seeding the intent behind a {state} charge"))?;
        sqlx::query(
            "INSERT INTO charges \
                (id, payment_intent_id, provider_code, provider_account_id, provider_reference_id, \
                 state, amount, currency_code, failure_code, failure_raw) \
             VALUES ($1, $2, 'mtn_momo', 'default', $3, $4::charge_state, 5000, 'XAF', $5::failure_code, \
                     'the rail said so')",
        )
        .bind(format!("ch_label_{state}"))
        .bind(format!("pi_for_{state}"))
        .bind(Uuid::new_v4())
        .bind(state)
        .bind(failure)
        .execute(&pool)
        .await
        .with_context(|| format!("seeding a charge in state {state}"))?;
    }
    for (status, failure) in REFUND_STATUS_LABELS.iter().zip(FAILURE_CODE_LABELS) {
        sqlx::query(
            "INSERT INTO refunds \
                (id, payment_intent_id, amount, currency_code, status, failure_code, \
                 failure_raw) \
             VALUES ($1, 'pi_label_succeeded', 100, 'XAF', $2::refund_status, \
                     $3::failure_code, 'the rail said so')",
        )
        .bind(format!("re_label_{status}"))
        .bind(status)
        .bind(failure)
        .execute(&pool)
        .await
        .with_context(|| format!("seeding a refund in status {status}"))?;
    }

    /// Every stored label on the six columns, as text, ordered — read the
    /// same way before and after so the comparison is of values and not of
    /// types.
    const SNAPSHOT: &str = "SELECT 'pi:' || id || '=' || status::text || '/' || \
             coalesce(last_payment_error_code::text, '-') FROM payment_intents \
         UNION ALL \
         SELECT 'ch:' || id || '=' || state::text || '/' || \
             coalesce(failure_code::text, '-') FROM charges \
         UNION ALL \
         SELECT 're:' || id || '=' || status::text || '/' || \
             coalesce(failure_code::text, '-') FROM refunds \
         ORDER BY 1";
    let before: Vec<String> = sqlx::query_scalar(SNAPSHOT)
        .fetch_all(&pool)
        .await
        .context("snapshotting every stored label before 0037")?;
    assert_eq!(
        before.len(),
        // One intent per `intent_status` label, one charge per `charge_state`
        // label with an intent each to hang it off (`one_charge_per_intent`
        // is unique), and one refund per `refund_status` label: 5 + 12 + 4.
        INTENT_STATUS_LABELS.len() + CHARGE_STATE_LABELS.len() * 2 + REFUND_STATUS_LABELS.len(),
        "the fixture must carry one row per label of every type; a short fixture would make \
         the comparison below pass on rows nobody seeded: {before:?}"
    );

    // --- the migration, on the populated database -------------------------
    sqlx::raw_sql(MIGRATION_0037).execute(&pool).await.context(
        "migration 0037 must apply to a POPULATED database. `operator does not exist: \
             text = charge_state` here means it lost the DROP INDEX on the partial \
             charges_live_idx",
    )?;

    let after: Vec<String> = sqlx::query_scalar(SNAPSHOT)
        .fetch_all(&pool)
        .await
        .context("snapshotting every stored label after 0037")?;
    assert_eq!(
        before, after,
        "0037 changed a stored label. `USING status::TEXT` is the enum's own label text and \
         must round-trip exactly; anything else here is silent data corruption on the money \
         tables"
    );

    let types_after: Vec<String> = sqlx::query_scalar(
        "SELECT typname::text FROM pg_type \
         WHERE typname IN ('intent_status', 'charge_state', 'refund_status', 'failure_code')",
    )
    .fetch_all(&pool)
    .await
    .context("listing the enum types after 0037 must succeed")?;
    assert!(
        types_after.is_empty(),
        "0037 must drop all four types. It uses `DROP TYPE` without CASCADE on purpose, so a \
         surviving type here means something still references it: {types_after:?}"
    );

    let live_index_after: String =
        sqlx::query_scalar("SELECT indexdef FROM pg_indexes WHERE indexname = 'charges_live_idx'")
            .fetch_one(&pool)
            .await
            .context("charges_live_idx must exist again after 0037")?;
    for label in ["submitting", "submitted", "pending", "unresolved"] {
        assert!(
            live_index_after.contains(label),
            "0037 rebuilt charges_live_idx without the live label {label}; the predicate is \
             transcribed by hand and a missing label is silent — the index simply stops \
             matching: {live_index_after}"
        );
    }

    Ok(())
}

/// Every CHECK migration 0037 created in place of a dropped type refuses a
/// value outside it — one assertion per column, on a real database.
///
/// Until 0037 the vocabularies were closed by the Postgres enum types
/// themselves, and `a_mixed_case_address_and_an_unknown_status_are_refused_by_the_database`
/// / `an_unknown_provider_flow_is_refused_by_the_check_that_replaced_the_enum_type`
/// are the precedents for asserting the replacement rather than trusting it.
///
/// THE MUTATIONS THIS REFUSES, and what else refuses them — measured,
/// because the first draft of this comment claimed to be the only guard and
/// was wrong:
///
/// * delete `charges_state_enum_check` from 0037 — RED here, and **also** red
///   in `the_cstack_schema_drifts_from_the_migrations_by_a_measured_amount`
///   (the constraint `model Charge`'s `state ChargeState` generates stops
///   existing, so the count moves off 141);
/// * mistype one label inside it (`'unresolved'` -> `'unresolvd'`) — RED in
///   both, again.
///
/// So this is not the only net. It is the one that fails **at the database,
/// for the reason that matters**: a count moving off a pinned number says
/// "the schema and the migrations disagree", where what actually happened is
/// that a money column stopped being closed — `charges.state` could then hold
/// a label no `vpay_core::ChargeState` knows, in the column the settlement
/// compare-and-swap reads.
///
/// It is also the net that survives an edit to `schemas/vpay.cstack`. The
/// drift test only notices because `model Charge` declares `state
/// ChargeState`, so the generator expects `charges_state_enum_check` by name.
/// Declare those columns as plain `String` — exactly what `model
/// CheckoutSession` does for its own three vocabularies, and a defensible
/// thing to do — and the drift report goes quiet about all six while this
/// test does not. It also needs no CrateStack CLI on `PATH`, which the drift
/// test does.
///
/// The second half below, that every label vpay actually writes is still
/// ACCEPTED, is the direction a hand-transcribed predicate gets wrong: a typo
/// there is silent in production until a charge first reaches that state.
#[tokio::test]
async fn every_enum_check_0037_created_refuses_a_value_outside_it() -> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;
    seed_currencies(&pool).await?;
    seed_providers(&pool).await?;

    insert_payment_intent(&pool, "pi_vocab", 5000, 0, 0)
        .await
        .context("the fixture intent inserts")?;
    insert_charge(&pool, "ch_vocab", "pi_vocab")
        .await
        .context("the fixture charge inserts")?;
    insert_refund(&pool, "re_vocab", "pi_vocab", None)
        .await
        .context("the fixture refund inserts")?;

    // Column, statement, and the constraint that must be the one to refuse.
    // The name is asserted, not merely the failure: a row rejected by
    // `lpe_paired` or a NOT NULL would "pass" a test that only checked for an
    // error, and would say nothing about the vocabulary.
    let cases: [(&str, &str, &str); 6] = [
        (
            "payment_intents.status",
            "UPDATE payment_intents SET status = 'not_a_status' WHERE id = 'pi_vocab'",
            "payment_intents_status_enum_check",
        ),
        (
            "payment_intents.last_payment_error_code",
            "UPDATE payment_intents SET last_payment_error_code = 'not_a_code', \
             last_payment_error_message = 'x' WHERE id = 'pi_vocab'",
            "payment_intents_last_payment_error_code_enum_check",
        ),
        (
            "charges.state",
            "UPDATE charges SET state = 'not_a_state' WHERE id = 'ch_vocab'",
            "charges_state_enum_check",
        ),
        (
            "charges.failure_code",
            "UPDATE charges SET failure_code = 'not_a_code' WHERE id = 'ch_vocab'",
            "charges_failure_code_enum_check",
        ),
        (
            "refunds.status",
            "UPDATE refunds SET status = 'not_a_status' WHERE id = 're_vocab'",
            "refunds_status_enum_check",
        ),
        (
            "refunds.failure_code",
            "UPDATE refunds SET failure_code = 'not_a_code', failure_raw = 'x' \
             WHERE id = 're_vocab'",
            "refunds_failure_code_enum_check",
        ),
    ];

    for (column, statement, constraint) in cases {
        let error = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
            .execute(&pool)
            .await
            .expect_err(&format!(
                "{column} accepted a value outside its vocabulary. Migration 0037 replaced a \
                 native Postgres enum with {constraint}; without it this column is open, and \
                 every reader in vpay-core parses it expecting a closed set"
            ));
        let database = error
            .as_database_error()
            .with_context(|| format!("{column}: the refusal must come from Postgres"))?;
        assert_eq!(
            database.code().as_deref(),
            Some("23514"),
            "{column}: a CHECK violation is 23514; anything else means a different constraint \
             refused this row and the vocabulary itself is untested: {error}"
        );
        assert_eq!(
            database.constraint(),
            Some(constraint),
            "{column}: refused by the wrong constraint, so this case proves nothing about the \
             vocabulary: {error}"
        );
    }

    // The other direction, which is the half that would catch a CHECK with a
    // typo in a label: every value the code actually writes is still accepted.
    for state in CHARGE_STATE_LABELS {
        sqlx::query("UPDATE charges SET state = $1 WHERE id = 'ch_vocab'")
            .bind(state)
            .execute(&pool)
            .await
            .with_context(|| {
                format!(
                    "charges_state_enum_check refused the label {state}, which vpay writes. A \
                     mistyped label in 0037's CHECK is silent until a charge reaches that state"
                )
            })?;
    }
    // The seventh label, which 0059 added to the same constraint (issue #96).
    // Not in `CHARGE_STATE_LABELS`, because that constant is the *native
    // enum's* six and the 0037 round-trip test above restores exactly that
    // type. Only `vpay_db::settlement` writes it, and only when a rail's
    // success meets a canceled intent — so a typo here would stay silent
    // until the first such race, and then fail the very transaction that
    // exists to record the money.
    sqlx::query("UPDATE charges SET state = 'requires_review' WHERE id = 'ch_vocab'")
        .execute(&pool)
        .await
        .context(
            "charges_state_enum_check refused requires_review, which migration 0059 added and \
             vpay_db::settlement writes when a rail-accepted payment meets a canceled intent",
        )?;
    for status in INTENT_STATUS_LABELS {
        sqlx::query("UPDATE payment_intents SET status = $1 WHERE id = 'pi_vocab'")
            .bind(status)
            .execute(&pool)
            .await
            .with_context(|| format!("payment_intents_status_enum_check refused {status}"))?;
    }
    for code in FAILURE_CODE_LABELS {
        sqlx::query(
            "UPDATE payment_intents SET last_payment_error_code = $1, \
             last_payment_error_message = 'x' WHERE id = 'pi_vocab'",
        )
        .bind(code)
        .execute(&pool)
        .await
        .with_context(|| {
            format!("payment_intents_last_payment_error_code_enum_check refused {code}")
        })?;
    }
    for status in REFUND_STATUS_LABELS {
        sqlx::query("UPDATE refunds SET status = $1 WHERE id = 're_vocab'")
            .bind(status)
            .execute(&pool)
            .await
            .with_context(|| format!("refunds_status_enum_check refused {status}"))?;
    }

    Ok(())
}

/// After 0037 rebuilt it over a `TEXT` column, `charges_live_idx` is still the
/// index the crash-recovery sweep plans against.
///
/// `the_confirm_paths_session_lookup_is_served_by_an_index`'s device. The
/// definition is checked elsewhere (`repositories.rs` reads its `indexdef`);
/// what a definition cannot say is that the planner can still *use* it, and
/// that is the half a column type change could break — a partial index whose
/// predicate no longer implies the query's is a correct index nothing reaches.
///
/// The query is `Settlement::live_charges_stale_since`, which is what
/// `docs/flows/crash-safety.md`'s recovery sweep runs: it filters on `state`
/// alone and is the reason migration 0014 added a partial index at all.
#[tokio::test]
async fn the_crash_recovery_sweep_is_still_served_by_the_rebuilt_partial_index()
-> anyhow::Result<()> {
    let (_container, pool) = migrated_postgres().await?;

    // One connection for both statements: `SET` is session-scoped.
    let mut connection = pool
        .acquire()
        .await
        .context("taking one connection for the SET and the EXPLAIN")?;
    sqlx::query("SET enable_seqscan = off")
        .execute(&mut *connection)
        .await
        .context("disabling sequential scans for this session must succeed")?;

    let plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM charges \
         WHERE state IN ('submitting', 'submitted', 'pending', 'unresolved') \
           AND updated_at < now() \
         ORDER BY updated_at LIMIT 50",
    )
    .fetch_all(&mut *connection)
    .await
    .context("explaining the recovery sweep must succeed")?;
    let plan = plan.join("\n");

    assert!(
        plan.contains("charges_live_idx"),
        "the recovery sweep no longer plans against charges_live_idx. 0037 dropped that index \
         to alter the column and rebuilt it; if the rebuilt predicate no longer implies the \
         query's, the sweep degrades to a full scan of charges on every worker tick and only \
         a production-sized table would say so: {plan}"
    );

    Ok(())
}

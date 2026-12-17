//! Integration tests for the OP-2 repository layer —
//! [`vpay_db::client_assertion_store`], the `disabled_clients` kill-switch
//! lookup, and the `oauth_signing_keys` repository — against a real Postgres
//! via testcontainers.
//!
//! Same technique as `tests/postgres.rs`: the container comes from
//! `vpay_testkit::containers::start_postgres_with_retry` (pinned image tag
//! and host-port-collision retry are documented there), and this file adds
//! only the pool and the migration run on top of it.
//!
//! One test per file-level concern below, each starting its own container.
//! The `oauth_signing_keys` section grew by three when
//! `ensure_active_signing_key` landed (the boot-time entry point: bootstrap,
//! idempotent re-boot, rotation, concurrency, and the rollback gap), which
//! is why the count no longer matches `tests/postgres.rs`'s three; each of
//! those three asserts something the others cannot, so none of them is
//! foldable into another without losing a proof.
//! This crate is not covered by `.config/nextest.toml`'s
//! `postgres-containers` concurrency cap (that file is owned by another
//! agent and scoped to `package(vpay-tests-integration)` only), so nextest's
//! default per-CPU parallelism applies here same as it already does to
//! `tests/postgres.rs`.

use std::sync::Arc;

use std::ops::Not as _;

use anyhow::Context;
use authkestra_engine::store::StoreError;
use authkestra_op::client_assertion::ClientAssertionStore;
use chrono::Utc;
use serde_json::json;
use sqlx::{Connection as _, PgPool};
use testcontainers::ContainerAsync;
use testcontainers_modules::postgres::Postgres as PostgresImage;
use vpay_db::{
    Charges, CheckoutSessions, CredentialKind, Credentials, Events, Idempotency, Jobs,
    NewCredential, NewStaff, PaymentIntents, Repositories, Staff, TxOutcome, UnitOfWork as _,
};

/// Starts a fresh, migrated Postgres 16 container and returns the
/// repositories bound to it, plus a plain `sqlx` pool for the assertions that
/// read the schema itself (column lists, index definitions, CHECK
/// violations) — statements no repository method owns, and none should. The
/// returned container guard must be kept alive for as long as either is used
/// — dropping it stops and removes the container.
///
/// The image request and its host-port-collision retry live in
/// `vpay_testkit::containers` — see that module for why the tag is pinned and
/// which errors are retried.
async fn migrated_postgres()
-> anyhow::Result<(ContainerAsync<PostgresImage>, Arc<dyn Repositories>, PgPool)> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts (it is cached locally on this machine)")?;

    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");

    let repositories = vpay_db::connect(&url)
        .await
        .context("connects to the freshly started container")?;
    repositories
        .run_migrations()
        .await
        .context("every migration under backends/migrations applies cleanly")?;
    let pool = PgPool::connect(&url)
        .await
        .context("the raw-SQL pool connects to the same container")?;

    Ok((container, repositories, pool))
}

/// The transactional writes, each in its own committed transaction.
///
/// `vpay_db` offers no pooled variant of any of them, deliberately: every one
/// exists to commit *beside* another write, and a caller that could run one
/// on its own is the bug [`vpay_db::UnitOfWork`] closes. A test building a
/// fixture has no such second write to be in step with, so it opens a
/// transaction of its own — which is all these are. The tests that are
/// *about* a transaction boundary (atomicity, a deliberate rollback, the
/// metrics that must not be counted for a rolled-back insert) spell the
/// closure out inline instead.
mod one_tx {
    use vpay_db::{DbError, Repositories, TxOutcome, UnitOfWork as _};

    pub(super) async fn insert_for_intent(
        repositories: &dyn Repositories,
        new: &vpay_db::NewCharge,
    ) -> Result<vpay_db::ChargeRow, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(tx.insert_for_intent(new).await?))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }

    pub(super) async fn mark_submitted(
        repositories: &dyn Repositories,
        id: &str,
        state: &str,
        provider_ref_extra: Option<&serde_json::Value>,
        redirect_url: Option<&str>,
    ) -> Result<vpay_db::ChargeRow, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(
                        tx.mark_submitted(id, state, provider_ref_extra, redirect_url)
                            .await?,
                    ))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }

    /// The cancel, in a transaction of its own — the shape
    /// `vpay_api::v1::payment_intents::cancel_with_event` runs it in, minus
    /// the event, so the statement's own guards can be asserted without the
    /// API layer.
    ///
    /// There is no pooled `PaymentIntents::cancel` to call instead, since
    /// 2026-09-10 (issue #57): a cancel commits with its
    /// `payment_intent.canceled` or not at all.
    pub(super) async fn cancel_in_tx(
        repositories: &dyn Repositories,
        merchant_id: &str,
        id: &str,
    ) -> Result<Option<vpay_db::PaymentIntentRow>, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(tx.cancel_in_tx(merchant_id, id).await?))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }

    pub(super) async fn insert_in_tx(
        repositories: &dyn Repositories,
        new: &vpay_db::NewEvent,
    ) -> Result<vpay_db::EventRow, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(
                    async move { Ok::<_, DbError>(TxOutcome::Commit(tx.insert_in_tx(new).await?)) },
                )
            })
            .await
            .map(TxOutcome::into_inner)
    }

    pub(super) async fn enqueue_in_tx(
        repositories: &dyn Repositories,
        kind: &str,
        dedupe_key: &str,
        payload: &serde_json::Value,
        delay: std::time::Duration,
    ) -> Result<bool, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(
                        tx.enqueue_in_tx(kind, dedupe_key, payload, delay).await?,
                    ))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }

    pub(super) async fn pull_forward_in_tx(
        repositories: &dyn Repositories,
        dedupe_key: &str,
        floor: std::time::Duration,
    ) -> Result<bool, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(
                        tx.pull_forward_in_tx(dedupe_key, floor).await?,
                    ))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }

    pub(super) async fn record_payment_error(
        repositories: &dyn Repositories,
        merchant_id: &str,
        id: &str,
        expected: &str,
        code: &str,
        message: &str,
    ) -> Result<Option<vpay_db::PaymentIntentRow>, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(
                        tx.record_payment_error(merchant_id, id, expected, code, message)
                            .await?,
                    ))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }

    pub(super) async fn create_in_tx(
        repositories: &dyn Repositories,
        event_id: &str,
        endpoint_id: &str,
        url: &str,
    ) -> Result<Option<uuid::Uuid>, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(
                        tx.create_in_tx(event_id, endpoint_id, url).await?,
                    ))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }

    pub(super) async fn mark_fanned_out_in_tx(
        repositories: &dyn Repositories,
        event_id: &str,
    ) -> Result<bool, DbError> {
        repositories
            .transaction(|tx| {
                Box::pin(async move {
                    Ok::<_, DbError>(TxOutcome::Commit(tx.mark_fanned_out_in_tx(event_id).await?))
                })
            })
            .await
            .map(TxOutcome::into_inner)
    }
}

// --- client_assertion_store -----------------------------------------------

/// A `jti` is fresh exactly once: the first `record_jti` call must accept
/// (return `Ok(true)`), and a second call with the same `jti` must be
/// rejected as a replay (`Ok(false)`) — not an error, per the trait's own
/// contract.
#[tokio::test]
async fn a_client_assertion_jti_is_fresh_once_then_replayed() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let mut store = vpay_db::client_assertion_store(repositories.op_store_pool());
    let expires_at = Utc::now() + chrono::Duration::seconds(60);

    let first = store
        .record_jti("jti-fresh-then-replayed", expires_at)
        .await
        .context("the first presentation of a jti must not error")?;
    assert!(first, "the first presentation of a jti must be fresh");

    let second = store
        .record_jti("jti-fresh-then-replayed", expires_at)
        .await
        .context("a replayed jti must still return Ok, not error")?;
    assert!(
        !second,
        "a replayed jti must be rejected (Ok(false)), not accepted a second time"
    );

    Ok(())
}

/// Proves the replay guard is actually atomic, not merely correct when
/// called sequentially: fires 10 concurrent `record_jti` calls with the
/// *same* jti against a real Postgres and asserts exactly one reports fresh.
/// Mirrors `authkestra-op`'s own `sqlx_store::tests::test_postgres_concurrency`
/// (10 concurrent `consume_code` calls, exactly 1 success) — the same
/// TOCTOU race the migration's own header comment warns a separate
/// SELECT-then-INSERT would reintroduce, and the same reason `record_jti`'s
/// trait doc comment requires atomicity: two concurrent presentations of the
/// same captured assertion must not both observe "not yet seen."
#[tokio::test]
async fn concurrent_record_jti_calls_for_the_same_jti_yield_exactly_one_fresh_result()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    // One clone per task, as authkestra 0.8+'s `&mut self` store methods
    // require: every clone shares the one pool, so the race is decided by the
    // `INSERT`, exactly as between two replicas.
    let store = vpay_db::client_assertion_store(repositories.op_store_pool());
    let expires_at = Utc::now() + chrono::Duration::seconds(60);

    const ATTEMPTS: usize = 10;
    let mut handles = Vec::with_capacity(ATTEMPTS);
    for _ in 0..ATTEMPTS {
        let mut store = store.clone();
        handles.push(tokio::spawn(async move {
            store.record_jti("jti-concurrent-race", expires_at).await
        }));
    }

    let mut fresh = 0;
    let mut replayed = 0;
    for handle in handles {
        let result: Result<bool, StoreError> =
            handle.await.context("a spawned record_jti task panicked")?;
        match result.context("record_jti must not error under concurrent contention")? {
            true => fresh += 1,
            false => replayed += 1,
        }
    }

    assert_eq!(
        fresh, 1,
        "exactly one of {ATTEMPTS} concurrent presentations of the same jti must be fresh"
    );
    assert_eq!(
        replayed,
        ATTEMPTS - 1,
        "every other concurrent presentation must be rejected as a replay"
    );

    Ok(())
}

// --- disabled_clients --------------------------------------------------

/// The kill-switch lookup itself: a client with no `disabled_clients` row
/// reports not-disabled; disabling it flips the lookup; re-enabling it flips
/// the lookup back — proving `is_client_disabled`, `disable_client` and
/// `enable_client` all observe the same underlying table consistently.
#[tokio::test]
async fn disabled_client_lookup_reflects_disable_and_enable() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;

    assert!(
        !repositories
            .is_client_disabled("merchant_never_disabled")
            .await?,
        "a client_id with no disabled_clients row must report not-disabled"
    );

    repositories
        .disable_client("merchant_never_disabled", Some("key compromised"))
        .await
        .context("disabling a client must succeed")?;
    assert!(
        repositories
            .is_client_disabled("merchant_never_disabled")
            .await?,
        "a client_id with a disabled_clients row must report disabled"
    );

    // disable_client must be idempotent at this layer — a second call for an
    // already-disabled client must not error (the module's own doc comment
    // argues for INSERT ... ON CONFLICT DO UPDATE specifically so an
    // operator re-running "disable this client" never has to check first).
    repositories
        .disable_client("merchant_never_disabled", Some("re-confirmed compromised"))
        .await
        .context("a second disable of the same client_id must not error")?;
    assert!(
        repositories
            .is_client_disabled("merchant_never_disabled")
            .await?
    );

    repositories
        .enable_client("merchant_never_disabled")
        .await
        .context("re-enabling a client must succeed")?;
    assert!(
        !repositories
            .is_client_disabled("merchant_never_disabled")
            .await?,
        "a client_id must report not-disabled again after enable_client removes its row"
    );

    // enable_client on a client_id that was never disabled must be a no-op,
    // not an error.
    repositories
        .enable_client("merchant_was_never_disabled_at_all")
        .await
        .context("enabling a client with no disabled_clients row must not error")?;

    Ok(())
}

/// The CrateStack read and a plain `SELECT` must answer identically, for a
/// row that exists and for one that does not.
///
/// **This is the test that makes the whole CrateStack adoption falsifiable**,
/// and it is written as a comparison rather than as an assertion about
/// `is_client_disabled` alone for one specific reason. A model policy is
/// compiled into the `WHERE` clause of the generated read
/// (`cratestack-sqlx`'s `push_action_policy_query`), and a model with no
/// `@@allow` is deny-by-default — so a policy mistake does not raise an
/// error, it silently returns zero rows. `is_client_disabled` would go on
/// answering `false` for every client, `disabled_client_lookup_reflects_
/// disable_and_enable` above would still pass its "not disabled" half, and
/// the kill-switch would be off with nothing red anywhere.
///
/// So: seed the row with a statement CrateStack had nothing to do with, then
/// read the same key three ways — the repository method (CrateStack), a
/// direct `SELECT EXISTS` (the statement this method used to be), and a
/// direct `SELECT client_id` — and require all three to agree. The second
/// read is the control: it is what proves the row is really there when the
/// first one says it is not.
///
/// **The seed changed on 2026-09-06 and the reason it had to is the point of
/// this paragraph.** Until then this test wrote through
/// `DisabledClients::disable_client`, and the sentence below the write said
/// "the sqlx write that deliberately did NOT move to CrateStack in this
/// change — so this asserts the two layers see one table, not that one layer
/// is self-consistent". That write is now a CrateStack `upsert`, so calling
/// it here would have made exactly the claim that sentence disclaimed: a
/// generated write read back by a generated read, agreeing with itself. The
/// `INSERT` and `DELETE` are inline in this test now, deliberately not
/// factored into a helper — they exist to be *unlike* the code under test,
/// and a helper shared with the CrateStack-write test below would be the
/// first step back towards one path checking itself.
///
/// **Decisive mutation, DESIGNED AND NOT YET RUN.** Delete
/// `@@allow("read", auth().isSystem())` from `model DisabledClient` in
/// `schemas/vpay.cstack` and this test should fail on the "must agree"
/// assertion with `CrateStack says false, sqlx says true`. This doc comment
/// claimed until 2026-09-06 that the mutation had been run and cited a
/// transcript in `docs/plans/exp14-notes/opus.md`; there is no such
/// transcript, and that file's own § 7 lists this mutation — and this test —
/// among the cases the authoring host could not execute, because its Docker
/// daemon was dead. **Both halves are owed to CI**, and until they are paid
/// "the CrateStack read returns what the sqlx read returns" is read out of
/// `cratestack-sqlx`'s query builder rather than measured.
///
/// What *has* been measured, on 2026-09-06 and without a container, is the
/// half that makes the mutation worth running: with the `@@allow` line
/// deleted, `cargo xtask check-schema`, `cargo build`, `cargo xtask clippy` and all ten
/// `cargo xtask verify` gates stay green (`docs/plans/exp14-notes/opus-review.md`,
/// M8). So this test really is the only thing standing between a deleted
/// policy line and a kill-switch that answers "not disabled" for every
/// client.
#[tokio::test]
async fn a_disabled_client_reads_the_same_through_both_paths() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    /// Reads `disabled_clients` with a statement that has no policy layer
    /// and no generated code in it, so a disagreement with the repository
    /// method can only be the CrateStack path's doing.
    async fn sqlx_says_disabled(pool: &PgPool, client_id: &str) -> anyhow::Result<bool> {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM disabled_clients WHERE client_id = $1)",
        )
        .bind(client_id)
        .fetch_one(pool)
        .await
        .context("the control SELECT must run")?;

        // A second spelling of the same question. `SELECT EXISTS` and
        // `SELECT <column>` fail differently if the table or the column is
        // not what this test thinks it is, and a control that can be wrong
        // in the same way as the thing it controls is not a control.
        let row: Option<String> =
            sqlx::query_scalar("SELECT client_id FROM disabled_clients WHERE client_id = $1")
                .bind(client_id)
                .fetch_optional(pool)
                .await
                .context("the second control SELECT must run")?;

        assert_eq!(
            exists,
            row.is_some(),
            "the two control reads of `{client_id}` disagree with each other"
        );
        Ok(exists)
    }

    // Absent: both paths must say "not disabled", and the CrateStack read
    // must reach `Ok(None)` rather than the `NotFound` error a different
    // builder would have produced.
    let absent = "merchant_absent_from_the_table";
    assert!(!sqlx_says_disabled(&pool, absent).await?);
    assert_eq!(
        repositories.is_client_disabled(absent).await?,
        sqlx_says_disabled(&pool, absent).await?,
        "an absent client_id must read the same through CrateStack and through sqlx"
    );

    // Present, seeded with a hand-written statement — no generated code, no
    // policy layer, nothing this test is testing. So this asserts the two
    // layers see one table, not that one layer is self-consistent.
    let present = "merchant_disabled_by_a_hand_written_insert";
    sqlx::query("INSERT INTO disabled_clients (client_id, reason) VALUES ($1, $2)")
        .bind(present)
        .bind("key compromised, ticket INC-123")
        .execute(&pool)
        .await
        .context("the control INSERT must succeed")?;

    let via_sqlx = sqlx_says_disabled(&pool, present).await?;
    let via_cratestack = repositories.is_client_disabled(present).await?;
    assert!(
        via_sqlx,
        "the control read must find the row the write made"
    );
    assert_eq!(
        via_cratestack, via_sqlx,
        "a row written by the sqlx path must be visible to the CrateStack read: CrateStack says \
         {via_cratestack}, sqlx says {via_sqlx}. If CrateStack says false and sqlx says true, the \
         model's `@@allow(\"read\", auth().isSystem())` clause is missing or the context this \
         crate reads under stopped being a SystemContext — the read is compiled into the WHERE \
         clause, so a denied row is indistinguishable from an absent one and the kill-switch is \
         silently OFF"
    );

    // And back again: the removal must be visible to the CrateStack read too,
    // so the agreement is not an artefact of a row that was never removed.
    // Hand-written for the same reason the INSERT above is.
    sqlx::query("DELETE FROM disabled_clients WHERE client_id = $1")
        .bind(present)
        .execute(&pool)
        .await
        .context("the control DELETE must succeed")?;
    assert_eq!(
        repositories.is_client_disabled(present).await?,
        sqlx_says_disabled(&pool, present).await?,
        "a row deleted by the sqlx path must be gone from the CrateStack read too"
    );
    assert!(!repositories.is_client_disabled(present).await?);

    Ok(())
}

/// The twin of the test above, for the two writes — which moved to CrateStack
/// on 2026-09-06, a day after the read.
///
/// Same shape and the same reason: write through the code under test, read
/// back through a statement that shares nothing with it, and require the two
/// to agree. What is asserted here beyond "it did not error" is everything
/// the trait's doc comments promise and a generated builder could quietly
/// stop doing:
///
/// - the row carries the `reason` that was passed, so `reason` really is in
///   the insert list rather than left to a default;
/// - a second `disable_client` **updates** the reason and does **not** move
///   `disabled_at`, which is the `ON CONFLICT … DO UPDATE SET reason` half of
///   the contract and the reason `upsert_update_columns` excluding
///   `@default(...)` columns matters (`disabled_clients.rs`'s unit tests
///   assert the rendered SQL; this asserts the row);
/// - passing `None` clears the reason rather than preserving the old one,
///   because the generated `SET` is `EXCLUDED.reason` and not a `COALESCE`;
/// - `enable_client` removes the row, visibly to both paths;
/// - `enable_client` on an id that was never disabled is `Ok`.
///
/// **Decisive mutations, all three run on 2026-09-06** (`docs/plans/exp16-notes/opus.md`):
///
/// 1. Delete `@@allow("create", auth().isSystem())` from `model
///    DisabledClient` → this test FAILS at the *first* `disable_client`, with
///    a `PersistenceError::Denied` classified `Category::Internal` — **an
///    error, not a silently absent row.** That asymmetry with the read is the
///    single most useful thing measured here: `upsert_exec.rs` evaluates the
///    create policy in Rust before it builds any SQL, so an empty allow list
///    is a `CratestackError::Forbidden` rather than a `WHERE FALSE`.
/// 2. Delete `@@allow("update", …)` → this test FAILS at the *second*
///    `disable_client` and not the first, because only the conflict branch
///    consults the update policy (`upsert_resolve.rs::gate_update_policy`).
///    A test that disabled a client once and stopped would have passed.
/// 3. Delete `@@allow("delete", …)` → this test FAILS at the `enable_client`
///    assertion, and it fails the way a *read* mutation does: the call
///    returns `Ok` and the row is still there. `delete_many` puts its policy
///    in the `WHERE`, so zero rows deleted is indistinguishable from nothing
///    to delete. This is why `enable_client` is asserted by reading the table
///    back rather than by trusting its return.
#[tokio::test]
async fn a_client_disabled_through_cratestack_is_visible_to_both_paths() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    /// The whole row, read with no generated code and no policy layer in the
    /// statement. `Option` because "no row" is an answer this test asserts.
    async fn row(
        pool: &PgPool,
        client_id: &str,
    ) -> anyhow::Result<Option<(chrono::DateTime<Utc>, Option<String>)>> {
        sqlx::query_as::<_, (chrono::DateTime<Utc>, Option<String>)>(
            "SELECT disabled_at, reason FROM disabled_clients WHERE client_id = $1",
        )
        .bind(client_id)
        .fetch_optional(pool)
        .await
        .context("the control SELECT must run")
    }

    let client = "merchant_disabled_by_the_cratestack_write";

    assert!(
        row(&pool, client).await?.is_none(),
        "the fixture must start with no row for `{client}`"
    );

    repositories
        .disable_client(client, Some("key compromised, ticket INC-123"))
        .await
        .context(
            "the CrateStack upsert must succeed. A `Denied`/`Internal` here means \
             `@@allow(\"create\", auth().isSystem())` is missing from `model DisabledClient` in \
             schemas/vpay.cstack — unlike the read, the write says so rather than doing nothing",
        )?;

    let (first_disabled_at, reason) = row(&pool, client)
        .await?
        .context("the row the CrateStack upsert wrote must be visible to a plain SELECT")?;
    assert_eq!(
        reason.as_deref(),
        Some("key compromised, ticket INC-123"),
        "the operator note must reach the column, not a default"
    );
    assert!(
        repositories.is_client_disabled(client).await?,
        "and the CrateStack read must see the row the CrateStack write made"
    );

    // Second disable: updates the reason, leaves `disabled_at` alone. Both
    // halves are the trait's documented contract and both are properties of
    // `upsert_update_columns` rather than of anything this crate writes.
    repositories
        .disable_client(client, Some("re-confirmed compromised"))
        .await
        .context(
            "a second disable must not error. A `Denied` here and not on the first call means \
             `@@allow(\"update\", auth().isSystem())` is missing: only the conflict branch \
             consults the update policy",
        )?;

    let (second_disabled_at, reason) = row(&pool, client)
        .await?
        .context("the row must still exist after a second disable")?;
    assert_eq!(
        reason.as_deref(),
        Some("re-confirmed compromised"),
        "a second disable must overwrite the reason — `DO UPDATE SET reason = EXCLUDED.reason`"
    );
    assert_eq!(
        second_disabled_at, first_disabled_at,
        "a second disable must NOT move `disabled_at`: it records when the client was FIRST \
         disabled, and an upsert that assigned it would silently rewrite that history"
    );

    // `None` clears the note. `EXCLUDED.reason`, not `COALESCE(EXCLUDED.reason, reason)`.
    repositories
        .disable_client(client, None)
        .await
        .context("disabling with no reason must succeed")?;
    let (_, reason) = row(&pool, client)
        .await?
        .context("the row must still exist")?;
    assert_eq!(
        reason, None,
        "passing no reason must clear the column, not preserve the previous note"
    );

    // Enable: the row goes, and both paths must see it go. Asserted by
    // reading the table, never by trusting the return value — a missing
    // `@@allow("delete", …)` makes `delete_many` remove zero rows and return
    // `Ok`, which is the one silent failure mode this write has.
    repositories
        .enable_client(client)
        .await
        .context("the CrateStack delete must succeed")?;
    assert!(
        row(&pool, client).await?.is_none(),
        "`enable_client` returned Ok and the row is still there. That is what a missing \
         `@@allow(\"delete\", auth().isSystem())` looks like: `delete_many` compiles the policy \
         into the WHERE, so a denied delete removes nothing and reports success"
    );
    assert!(
        !repositories.is_client_disabled(client).await?,
        "and the CrateStack read must agree the row is gone"
    );

    // Idempotent in the other direction too: enabling something that was
    // never disabled is a no-op, not an error. This is the contract that
    // forced `delete_many` over `delete` — `DeleteRecord` reports a row it
    // did not match as `Forbidden`, and cannot tell that from a policy
    // refusal.
    repositories
        .enable_client("merchant_that_was_never_disabled")
        .await
        .context("enabling a client with no row must be a no-op, not an error")?;

    Ok(())
}

// --- oauth_signing_keys --------------------------------------------------

/// Test fixture JWK — a syntactically valid public-key shape; nothing in
/// this repository layer inspects its contents (that is `authkestra_engine`
/// / attestation code, out of this crate's scope), so a fixed fixture value
/// is sufficient across every test that needs "some JWK."
fn fixture_public_jwk(label: &str) -> serde_json::Value {
    json!({
        "kty": "RSA",
        "alg": "RS256",
        "use": "sig",
        "n": format!("fixture-modulus-{label}"),
        "e": "AQAB",
    })
}

/// `TIMESTAMPTZ` keeps microseconds; `OffsetDateTime::now_utc()` keeps
/// nanoseconds. Round-tripping a value through the database and comparing
/// it with `==` only works if the value went in at the precision the column
/// stores, so tests that read a timestamp back build it with this.
fn microsecond_precision(instant: time::OffsetDateTime) -> time::OffsetDateTime {
    let nanos = instant.nanosecond();
    instant
        .replace_nanosecond((nanos / 1_000) * 1_000)
        .unwrap_or(instant)
}

/// `publishable_signing_keys` (`WHERE active OR expires_at > now()`) must
/// return the active key and a retired-but-not-yet-expired key, and must
/// exclude a key retired long enough ago that its `expires_at` has already
/// passed.
#[tokio::test]
async fn publishable_signing_keys_includes_active_and_unexpired_retired_but_excludes_expired()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    sqlx::query(
        "INSERT INTO oauth_signing_keys (kid, public_jwk, active) VALUES ($1, $2::jsonb, true)",
    )
    .bind("key_active")
    .bind(fixture_public_jwk("active"))
    .execute(&pool)
    .await
    .context("inserting the active key must succeed")?;

    sqlx::query(
        "INSERT INTO oauth_signing_keys (kid, public_jwk, active, expires_at) \
         VALUES ($1, $2::jsonb, false, now() + interval '30 minutes')",
    )
    .bind("key_retired_not_yet_expired")
    .bind(fixture_public_jwk("retired-not-yet-expired"))
    .execute(&pool)
    .await
    .context("inserting the not-yet-expired retired key must succeed")?;

    // `expiry_after_creation` (migration 0007) requires `expires_at >
    // created_at`, and `created_at` is not settable from this INSERT (it
    // defaults to `now()` at insert time) — so an "already expired" row
    // cannot be inserted with a past `expires_at` outright; the constraint
    // would reject it as backwards. Instead, insert with `expires_at` a
    // moment in the future (satisfying the constraint at insert time), then
    // let real time carry it into the past before querying below.
    sqlx::query(
        "INSERT INTO oauth_signing_keys (kid, public_jwk, active, expires_at) \
         VALUES ($1, $2::jsonb, false, now() + interval '1 millisecond')",
    )
    .bind("key_expired")
    .bind(fixture_public_jwk("expired"))
    .execute(&pool)
    .await
    .context("inserting the soon-to-expire key must succeed")?;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    let mut kids: Vec<String> = repositories
        .publishable_signing_keys()
        .await
        .context("publishable_signing_keys query must succeed")?
        .into_iter()
        .map(|key| key.kid)
        .collect();
    kids.sort();

    assert_eq!(
        kids,
        vec![
            "key_active".to_string(),
            "key_retired_not_yet_expired".to_string(),
        ],
        "publishable_signing_keys must include the active key and the not-yet-expired retired \
         key, and must exclude the already-expired key"
    );

    Ok(())
}

/// `rotate_signing_key` must, in one transaction: retire whatever was
/// active before it and insert the new key as the sole active row —
/// proven by reading `active_signing_key_kid` (backed by the same
/// `one_active_signing_key` partial unique index the repository's own doc
/// comment explains the statement ordering around) before and after.
#[tokio::test]
async fn rotate_signing_key_leaves_exactly_one_active_key() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    // Bootstrap case first: rotating with no key currently active must not
    // error (the UPDATE affects zero rows and the INSERT becomes an
    // ordinary bootstrap insert, per the function's own doc comment).
    repositories
        .rotate_signing_key(
            "key_v1",
            &fixture_public_jwk("v1"),
            time::OffsetDateTime::now_utc() + time::Duration::minutes(30),
        )
        .await
        .context("rotating with no prior active key (bootstrap) must succeed")?;

    assert_eq!(
        repositories.active_signing_key_kid().await?,
        Some("key_v1".to_string()),
        "after the bootstrap rotation, key_v1 must be the sole active key"
    );

    // Real rotation: an active key already exists (key_v1); rotating to
    // key_v2 must retire key_v1 and leave key_v2 as the only active row.
    repositories
        .rotate_signing_key(
            "key_v2",
            &fixture_public_jwk("v2"),
            time::OffsetDateTime::now_utc() + time::Duration::minutes(30),
        )
        .await
        .context("rotating from an existing active key must succeed")?;

    assert_eq!(
        repositories.active_signing_key_kid().await?,
        Some("key_v2".to_string()),
        "after rotation, key_v2 must be the sole active key"
    );

    let active_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM oauth_signing_keys WHERE active")
            .fetch_one(&pool)
            .await
            .context("counting active rows directly must succeed")?;
    assert_eq!(
        active_count, 1,
        "exactly one row must be active after rotation, proving the transaction left the \
         one_active_signing_key invariant intact"
    );

    let retired_kids: Vec<String> = repositories
        .publishable_signing_keys()
        .await
        .context("publishable_signing_keys after rotation must succeed")?
        .into_iter()
        .map(|key| key.kid)
        .collect();
    assert!(
        retired_kids.contains(&"key_v1".to_string()),
        "key_v1 must still be publishable (within its retirement overlap window) after rotation"
    );
    assert!(retired_kids.contains(&"key_v2".to_string()));

    Ok(())
}

/// The boot-time entry point: `ensure_active_signing_key` must bootstrap an
/// empty table, then be a genuine no-op when the same `kid` is presented
/// again, then rotate exactly once when a *different* `kid` arrives.
///
/// The "no write at all" half is asserted on `updated_at`, not just on the
/// returned [`vpay_db::ActivationOutcome`]: a re-presented `kid` that
/// re-wrote its own row (an `ON CONFLICT DO UPDATE`, say) would still report
/// `AlreadyActive` while quietly touching the table on every replica's every
/// boot. Comparing the timestamp before and after is what makes the claim in
/// that variant's doc comment testable.
#[tokio::test]
async fn ensure_active_signing_key_bootstraps_is_idempotent_then_rotates_once() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    // Truncated to whole microseconds before it is written: `TIMESTAMPTZ`
    // stores microseconds, so a nanosecond-precision instant would never
    // compare equal to what Postgres hands back. This is the exact
    // mismatch that made this test fail on its first real run.
    let retire_at =
        microsecond_precision(time::OffsetDateTime::now_utc() + time::Duration::hours(24));

    let first = repositories
        .ensure_active_signing_key("kid_boot_v1", &fixture_public_jwk("boot-v1"), retire_at)
        .await
        .context("bootstrapping an empty table must succeed")?;
    assert_eq!(
        first,
        vpay_db::ActivationOutcome::Rotated { previous: None },
        "the first key this database ever holds is a rotation with no predecessor"
    );

    let updated_at_after_bootstrap: time::OffsetDateTime =
        sqlx::query_scalar("SELECT updated_at FROM oauth_signing_keys WHERE kid = 'kid_boot_v1'")
            .fetch_one(&pool)
            .await
            .context("reading the bootstrapped row's updated_at must succeed")?;

    // The second replica, holding the identical PEM and therefore the
    // identical thumbprint `kid`.
    let second = repositories
        .ensure_active_signing_key("kid_boot_v1", &fixture_public_jwk("boot-v1"), retire_at)
        .await
        .context("a second replica presenting the same kid must not error")?;
    assert_eq!(
        second,
        vpay_db::ActivationOutcome::AlreadyActive,
        "presenting the already-active kid must not rotate"
    );

    let updated_at_after_second: time::OffsetDateTime =
        sqlx::query_scalar("SELECT updated_at FROM oauth_signing_keys WHERE kid = 'kid_boot_v1'")
            .fetch_one(&pool)
            .await
            .context("re-reading updated_at must succeed")?;
    assert_eq!(
        updated_at_after_bootstrap, updated_at_after_second,
        "AlreadyActive must write nothing at all — not even an idempotent re-write of its own row"
    );

    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_signing_keys")
        .fetch_one(&pool)
        .await
        .context("counting rows must succeed")?;
    assert_eq!(rows, 1, "an idempotent boot must not accumulate rows");

    // A deploy with a new Secret: a different thumbprint, so exactly one
    // rotation, naming the key it displaced.
    let third = repositories
        .ensure_active_signing_key("kid_boot_v2", &fixture_public_jwk("boot-v2"), retire_at)
        .await
        .context("rotating to a new kid must succeed")?;
    assert_eq!(
        third,
        vpay_db::ActivationOutcome::Rotated {
            previous: Some("kid_boot_v1".to_string())
        },
        "a new kid must rotate and report which key it displaced"
    );

    assert_eq!(
        repositories.active_signing_key_kid().await?,
        Some("kid_boot_v2".to_string())
    );
    let retired_expires_at: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT expires_at FROM oauth_signing_keys WHERE kid = 'kid_boot_v1'")
            .fetch_one(&pool)
            .await
            .context("reading the retired key's expires_at must succeed")?;
    assert_eq!(
        retired_expires_at,
        Some(retire_at),
        "the displaced key must be retired at exactly the caller's overlap instant, so it keeps \
         publishing in /jwks.json until then"
    );

    Ok(())
}

/// The property the boot path actually depends on, and the one a sequential
/// test cannot prove: N replicas starting at the same moment with the *same*
/// key must produce exactly one rotation between them, not N.
///
/// Same shape of proof as
/// `concurrent_record_jti_calls_for_the_same_jti_yield_exactly_one_fresh_result`
/// above. Without the transaction-scoped advisory lock in
/// `signing_keys::ensure_active_signing_key`, every task reads "no active
/// key" from its own snapshot and races to insert the same `kid`: the losers
/// fail on the `kid` primary key, so this test would report an error rather
/// than `AlreadyActive`.
#[tokio::test]
async fn concurrent_ensure_active_signing_key_calls_with_the_same_kid_rotate_exactly_once()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    // Truncated to whole microseconds before it is written: `TIMESTAMPTZ`
    // stores microseconds, so a nanosecond-precision instant would never
    // compare equal to what Postgres hands back. This is the exact
    // mismatch that made this test fail on its first real run.
    let retire_at =
        microsecond_precision(time::OffsetDateTime::now_utc() + time::Duration::hours(24));

    // Eight, not ten: `vpay_db::connect`'s pool caps at ten connections and
    // each task holds one for the whole of its transaction, so this stays
    // clear of the acquire timeout while still being genuinely concurrent.
    const REPLICAS: usize = 8;
    let mut handles = Vec::with_capacity(REPLICAS);
    for _ in 0..REPLICAS {
        let repositories = Arc::clone(&repositories);
        handles.push(tokio::spawn(async move {
            repositories
                .ensure_active_signing_key(
                    "kid_all_replicas_share",
                    &fixture_public_jwk("shared"),
                    retire_at,
                )
                .await
        }));
    }

    let mut rotated = 0;
    let mut already_active = 0;
    for handle in handles {
        let outcome = handle
            .await
            .context("a spawned ensure_active_signing_key task panicked")?
            .context("no replica's boot-time activation may error under contention")?;
        match outcome {
            vpay_db::ActivationOutcome::Rotated { previous } => {
                assert_eq!(previous, None, "there was no key before any of these");
                rotated += 1;
            }
            vpay_db::ActivationOutcome::AlreadyActive => already_active += 1,
        }
    }

    assert_eq!(
        rotated, 1,
        "exactly one of {REPLICAS} simultaneous replicas may write the key"
    );
    assert_eq!(already_active, REPLICAS - 1);

    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_signing_keys")
        .fetch_one(&pool)
        .await
        .context("counting rows must succeed")?;
    assert_eq!(rows, 1, "{REPLICAS} concurrent boots must leave one row");

    Ok(())
}

/// Pins the documented refusal on `ensure_active_signing_key`: rolling
/// *back* to a previously retired `kid` is an error, not a re-activation.
///
/// This test asserts today's behaviour rather than the behaviour someone
/// might want, so that whoever implements re-activation has to change it
/// deliberately — and so nobody reads the function's doc comment as
/// speculative. See `docs/open-decisions.md` for why the policy this needs is
/// not settled.
///
/// The **variant** is asserted, not merely `is_err()`. A rollback used to
/// come back as `DbError::Query(sqlx::Error::Database(..))` — a duplicate
/// key on `oauth_signing_keys_pkey` — which classifies as
/// `Category::Storage` and therefore told `vpay-server`'s supervisor to exit
/// `69` and keep restarting, waiting for a database that was working
/// perfectly. `is_err()` alone could not tell that apart from the fix, so it
/// would have gone on passing while the crash loop stayed.
#[tokio::test]
async fn ensure_active_signing_key_refuses_to_reactivate_a_retired_kid() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    // Truncated to whole microseconds before it is written: `TIMESTAMPTZ`
    // stores microseconds, so a nanosecond-precision instant would never
    // compare equal to what Postgres hands back. This is the exact
    // mismatch that made this test fail on its first real run.
    let retire_at =
        microsecond_precision(time::OffsetDateTime::now_utc() + time::Duration::hours(24));

    repositories
        .ensure_active_signing_key("kid_old", &fixture_public_jwk("old"), retire_at)
        .await
        .context("bootstrapping the old key must succeed")?;
    repositories
        .ensure_active_signing_key("kid_new", &fixture_public_jwk("new"), retire_at)
        .await
        .context("rotating to the new key must succeed")?;

    let rolled_back = repositories
        .ensure_active_signing_key("kid_old", &fixture_public_jwk("old"), retire_at)
        .await;
    let error = rolled_back.expect_err(
        "re-activating a retired kid is not supported and must fail loudly at boot, not silently \
         republish a deliberately retired key",
    );
    match &error {
        vpay_db::DbError::SigningKeyRetired { kid, retired_at } => {
            assert_eq!(kid, "kid_old");
            // The retirement instant comes from the row the *previous*
            // rotation wrote, so it is in the past — a check that the field
            // carries `updated_at` and not the future `expires_at` the
            // caller passed in (`now + 24h`). Compared against the
            // database's clock, because `updated_at` is Postgres' `now()`
            // and this host's clock is not the container's.
            assert!(
                *retired_at <= db_now(&pool).await?,
                "retired_at must be when the key was retired, not when it stops publishing: \
                 {retired_at}"
            );
        }
        other => panic!(
            "a rollback to a retired key must be its own error, not a raw SQL failure: {other:?}"
        ),
    }
    // The classification is what a supervisor acts on: 78 ("fix the deploy"),
    // never 69 ("wait for Postgres") — which is what the duplicate-key
    // `DbError::Query` this replaced produced.
    assert_eq!(
        vpay_core::Classify::category(&error),
        vpay_core::Category::Configuration
    );
    // And the sentence an operator reads out of the crash loop.
    let text = error.to_string();
    assert!(text.contains("kid_old"), "{text}");
    assert!(text.contains("generate a new key"), "{text}");

    // The failed transaction must have rolled back whole: the new key is
    // still the active one, and the database is not left with zero.
    assert_eq!(
        repositories.active_signing_key_kid().await?,
        Some("kid_new".to_string()),
        "a failed rollback attempt must leave the previously active key untouched"
    );

    Ok(())
}

// --- step 2: payment intents, charges, idempotency, provider requests -----
//
// Everything below covers migrations 0014-0018 and the repositories added
// with them. Same technique as the sections above — one container per test,
// via `migrated_postgres()` — and the same rule about helpers: they return
// `anyhow::Result` and propagate with `?`, because `clippy.toml`'s test
// exemption only covers a `#[test]`-attributed function body.

/// The reference data every payment-intent test needs, seeded through the
/// production path (`config_reconcile::reconcile`) rather than by hand-rolled
/// `INSERT`s — so a test that passes is evidence about the code that ships,
/// not about a fixture that resembles it.
async fn seed_reference_data(repositories: &dyn Repositories) -> anyhow::Result<()> {
    repositories
        .reconcile(
            &[vpay_db::CurrencySeed {
                code: "XAF".to_owned(),
                exponent: 0,
            }],
            &[vpay_db::ProviderSeed {
                code: "mtn_momo".to_owned(),
                display_name: "MTN MoMo".to_owned(),
                flow: "push".to_owned(),
                supports_refunds: false,
                supports_partial_refunds: false,
                delivers_callbacks: true,
                requires_ip_allowlist: false,
                enabled: true,
            }],
        )
        .await
        .context("seeding currencies and providers must succeed")?;
    Ok(())
}

/// A `requires_payment_method` intent for `merchant_a` in the seeded
/// currency. Only the fields a test varies are parameters; everything else
/// is deliberately boring so an assertion failure points at the behaviour
/// under test rather than at fixture noise.
fn fixture_intent(id: &str, currency_code: &str) -> vpay_db::NewPaymentIntent {
    vpay_db::NewPaymentIntent {
        id: id.to_owned(),
        merchant_id: "merchant_a".to_owned(),
        livemode: false,
        amount: 5000,
        currency_code: currency_code.to_owned(),
        status: "requires_payment_method".to_owned(),
        last_payment_error_code: None,
        last_payment_error_message: None,
        payment_method_types: json!(["mtn_momo"]),
        metadata: json!({}),
        description: None,
        customer_id: None,
        // Through the real generator, so these rows satisfy migration
        // `0026`'s `client_secret_suffix_length` CHECK the same way a
        // `/v1`-created intent does.
        client_secret_suffix: vpay_core::ids::client_secret_suffix(),
        created_at: time::OffsetDateTime::now_utc(),
    }
}

/// A `submitting` charge against `payment_intent_id`, on the seeded rail.
fn fixture_charge(id: &str, payment_intent_id: &str) -> vpay_db::NewCharge {
    vpay_db::NewCharge {
        id: id.to_owned(),
        payment_intent_id: payment_intent_id.to_owned(),
        provider_code: "mtn_momo".to_owned(),
        provider_account_id: vpay_core::DEFAULT_PROVIDER_ACCOUNT_ID.to_owned(),
        provider_reference_id: uuid::Uuid::new_v4(),
        provider_ref_extra: None,
        redirect_url: None,
        return_url: None,
        state: "submitting".to_owned(),
        amount: 5000,
        currency_code: "XAF".to_owned(),
        payer_ref: Some("237600000000".to_owned()),
        payer_ref_masked: vpay_core::privacy::payer_msisdn_mask("237600000000"),
        method_type: None,
    }
}

/// The id of the nth paging fixture, zero-padded so lexical and insertion
/// order agree — computed on demand so the paging expectations never index
/// into a collected Vec (`clippy::indexing_slicing` is denied here too).
fn page_fixture_id(n: usize) -> String {
    format!("pi_{n:02}")
}

/// A 32-byte request hash whose bytes are all `seed`, so two fixtures either
/// match exactly or differ in all 32 bytes.
const fn fixture_hash(seed: u8) -> [u8; 32] {
    [seed; 32]
}

/// Migrations 0014-0018 apply to a clean database *and* leave the shape the
/// repositories below assume — in particular the hard cutover 0014 performs:
/// `last_payment_error` is **gone**, replaced by the code/message pair.
///
/// `migrated_postgres()` already proves the migrations apply (every test in
/// this file would fail otherwise). What this adds is that they applied to
/// the intended *shape*: a migration that silently no-ops (an `ADD COLUMN IF
/// NOT EXISTS` against an already-patched database, a file `sqlx` skipped
/// because the checksum matched an earlier version) applies just as
/// successfully as one that did the work.
#[tokio::test]
async fn migration_0014_replaces_last_payment_error_and_0015_to_0018_create_their_tables()
-> anyhow::Result<()> {
    let (_container, _repositories, pool) = migrated_postgres().await?;

    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::TEXT FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'payment_intents'",
    )
    .fetch_all(&pool)
    .await
    .context("reading payment_intents' columns must succeed")?;

    for added in [
        "seq",
        "metadata",
        "description",
        "updated_at",
        "last_payment_error_code",
        "last_payment_error_message",
    ] {
        assert!(
            columns.iter().any(|c| c == added),
            "0014 must add payment_intents.{added}; found {columns:?}"
        );
    }
    assert!(
        !columns.iter().any(|c| c == "last_payment_error"),
        "0014 is a hard cutover: the free-text last_payment_error column must be DROPPED, not \
         left alongside its structured replacement — two sources for one fact is how they drift. \
         Found {columns:?}"
    );

    let charge_columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::TEXT FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'charges'",
    )
    .fetch_all(&pool)
    .await
    .context("reading charges' columns must succeed")?;
    assert!(
        charge_columns.iter().any(|c| c == "updated_at"),
        "0014 must add charges.updated_at; found {charge_columns:?}"
    );

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::TEXT FROM information_schema.tables WHERE table_schema = 'public'",
    )
    .fetch_all(&pool)
    .await
    .context("listing public tables must succeed")?;
    for created in ["idempotency_keys", "provider_requests", "refunds", "events"] {
        assert!(
            tables.iter().any(|t| t == created),
            "0015-0018 must create {created}; found {tables:?}"
        );
    }

    // The partial index 0014 adds over live charge states. Named explicitly
    // because it is the one index whose *predicate* had to be transcribed
    // from `charge_state`'s real enum labels — a typo there is silent (the
    // index simply never matches) rather than an error.
    let live_index: Option<String> =
        sqlx::query_scalar("SELECT indexdef FROM pg_indexes WHERE indexname = 'charges_live_idx'")
            .fetch_optional(&pool)
            .await
            .context("reading charges_live_idx must succeed")?;
    let live_index = live_index.context("0014 must create charges_live_idx")?;
    for label in ["submitting", "submitted", "pending", "unresolved"] {
        assert!(
            live_index.contains(label),
            "charges_live_idx must cover the non-terminal charge_state label {label}: \
             {live_index}"
        );
    }
    assert!(
        !live_index.contains("UNIQUE"),
        "charges_live_idx must NOT be unique — 0004's own comment explains that a unique index \
         scoped to live states would stop covering a failed charge and let a second one in: \
         {live_index}"
    );

    Ok(())
}

/// "One charge per intent, forever" (`AGENTS.md`), and — the half that is
/// easy to get wrong — the *variant* the second attempt comes back as.
///
/// `is_err()` would pass just as happily if this arrived as
/// `DbError::Query`, which classifies as `Category::Storage`: HTTP `503`,
/// `Retry::AfterBackoff`, and a public message telling the merchant vpay is
/// temporarily unavailable and to retry. On a duplicate charge that is
/// advice to charge the payer twice. So the constraint name and the
/// category are both asserted, and `classify_write` is what makes them
/// true.
#[tokio::test]
async fn a_second_charge_for_one_intent_is_refused_as_a_named_unique_violation()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_one_charge", "XAF"))
        .await
        .context("inserting the intent must succeed")?;

    let charge = one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_1", "pi_one_charge"),
    )
    .await
    .context("the first charge for an intent must be accepted")?;
    assert_eq!(charge.state, "submitting");
    assert_eq!(
        charge.currency_code, "XAF",
        "D2: the charge carries the intent's currency verbatim"
    );

    let error = one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_2", "pi_one_charge"),
    )
    .await
    .expect_err("a second charge for the same intent must be refused by the database");

    match &error {
        vpay_db::DbError::UniqueViolation { constraint, .. } => assert_eq!(
            constraint, "one_charge_per_intent",
            "the refusal must name the rule that fired, so a handler can tell a duplicate charge \
             from a duplicate id"
        ),
        other => panic!("expected a named unique violation, got {other:?}"),
    }
    assert_eq!(
        vpay_core::Classify::category(&error),
        vpay_core::Category::Conflict,
        "a duplicate charge is a 409 the merchant can act on, never a 503 telling them to retry"
    );
    assert_eq!(vpay_core::Classify::retry(&error), vpay_core::Retry::Never);

    // The rolled-back attempt must leave exactly the one charge behind.
    let charges: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM charges")
        .fetch_one(&pool)
        .await
        .context("counting charges must succeed")?;
    assert_eq!(charges, 1);

    Ok(())
}

/// Migration `0054`: opening a charge gives its intent the charge's rail and
/// payment-method type, in the same transaction, and nothing else does.
///
/// Read back two ways — straight from the columns, and through
/// `PaymentIntents::get_for_merchant`, whose `COLUMNS` list is what every
/// `/v1` render and every event snapshot decodes. A refused second charge
/// rolls back without touching the pair, and the two CHECKs refuse what the
/// renderer treats as a broken invariant.
#[tokio::test]
async fn opening_a_charge_gives_its_intent_the_charges_rail_and_type() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    let pair = |id: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_as::<_, (Option<String>, Option<String>)>(
                "SELECT charge_rail, charge_method_type FROM payment_intents WHERE id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .context("reading the intent's pair")
        }
    };

    for id in ["pi_typed", "pi_untyped"] {
        repositories
            .insert(&fixture_intent(id, "XAF"))
            .await
            .context("inserting the intent")?;
        assert_eq!(pair(id).await?, (None, None), "no charge, no rail");
    }

    let mut typed = fixture_charge("ch_typed", "pi_typed");
    typed.method_type = Some("mtn_wallet".to_owned());
    one_tx::insert_for_intent(repositories.as_ref(), &typed)
        .await
        .context("opening a typed charge")?;
    one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_untyped", "pi_untyped"),
    )
    .await
    .context("opening an untyped charge")?;

    assert_eq!(
        pair("pi_typed").await?,
        (Some("mtn_momo".to_owned()), Some("mtn_wallet".to_owned()))
    );
    assert_eq!(
        pair("pi_untyped").await?,
        (Some("mtn_momo".to_owned()), None),
        "an untyped charge leaves the type null; the rail does not imply one"
    );
    let row = PaymentIntents::get_for_merchant(repositories.as_ref(), "merchant_a", "pi_typed")
        .await?
        .context("the typed intent reads back")?;
    assert_eq!(row.charge_rail.as_deref(), Some("mtn_momo"));
    assert_eq!(row.charge_method_type.as_deref(), Some("mtn_wallet"));

    // A second charge is refused by the unique index before the copy runs,
    // and its rolled-back transaction leaves the first charge's pair alone.
    let mut second = fixture_charge("ch_second", "pi_typed");
    second.method_type = Some("orange_wallet".to_owned());
    one_tx::insert_for_intent(repositories.as_ref(), &second)
        .await
        .expect_err("one charge per intent");
    assert_eq!(
        pair("pi_typed").await?,
        (Some("mtn_momo".to_owned()), Some("mtn_wallet".to_owned()))
    );

    for (statement, expected) in [
        (
            "UPDATE payment_intents SET charge_rail = NULL WHERE id = 'pi_typed'",
            "charge_method_type_needs_a_rail",
        ),
        (
            "UPDATE payment_intents SET charge_method_type = 'mtn_momo' WHERE id = 'pi_untyped'",
            "charge_method_type_is_known",
        ),
    ] {
        let error = sqlx::query(statement)
            .execute(&pool)
            .await
            .expect_err("the CHECK must refuse this");
        assert_eq!(
            error
                .as_database_error()
                .and_then(|e| e.constraint())
                .unwrap_or_default(),
            expected,
            "{statement}"
        );
    }

    Ok(())
}

/// The two URL columns on `charges` are the only values in this schema that
/// end up in a *browser*, and migration `0019` constrains both.
///
/// `redirect_url` is the rail's own hosted-payment page — rendered as
/// `next_action.redirect_to_url.url` and followed by a payer — and until
/// the Step 3 security review nothing checked it at all: the Orange adapter
/// tested it for non-emptiness and wrote whatever came back. `return_url`
/// is the merchant's. A `javascript:` value in either is stored XSS in
/// whatever renders the intent.
///
/// The application refuses both before the write
/// (`vpay_adapter_orange_money::mapping::checked_redirect_url`,
/// `vpay_api::v1::payment_intents::checked_return_url`), which is what
/// makes those refusals a `400`/`Malformed` rather than the `503` a CHECK
/// violation becomes. This asserts the backstop underneath them, by writing
/// what the application refuses to write — a constraint nothing ever tries
/// to violate is a constraint nobody knows still exists.
#[tokio::test]
async fn a_charges_url_columns_refuse_a_scheme_a_browser_would_execute() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_urls", "XAF"))
        .await?;

    // The happy path first, so the refusals below cannot be passing because
    // the insert was broken for some unrelated reason.
    let mut good = fixture_charge("ch_urls", "pi_urls");
    good.return_url = Some("https://shop.example/return".to_owned());
    one_tx::insert_for_intent(repositories.as_ref(), &good)
        .await
        .context("an http(s) return_url must be accepted")?;

    let violations: [(&str, &str, &str); 5] = [
        (
            "UPDATE charges SET redirect_url = $1 WHERE id = 'ch_urls'",
            "javascript:alert(document.cookie)",
            "redirect_url_is_a_bounded_web_url",
        ),
        (
            "UPDATE charges SET redirect_url = $1 WHERE id = 'ch_urls'",
            // 2049 characters: one over the ceiling.
            "",
            "redirect_url_is_a_bounded_web_url",
        ),
        (
            "UPDATE charges SET return_url = $1 WHERE id = 'ch_urls'",
            "data:text/html;base64,PHNjcmlwdD4=",
            "return_url_is_a_web_url",
        ),
        (
            "UPDATE charges SET return_url = $1 WHERE id = 'ch_urls'",
            "",
            "return_url_length",
        ),
        (
            "UPDATE charges SET redirect_url = $1 WHERE id = 'ch_urls'",
            "//evil.example/pay",
            "redirect_url_is_a_bounded_web_url",
        ),
    ];

    for (index, (statement, value, expected)) in violations.into_iter().enumerate() {
        // The two empty placeholders above are the over-length cases; built
        // here rather than in the table so the literal is not 2 KB wide.
        let value = if value.is_empty() {
            format!("https://p.example/{}", "x".repeat(2_048))
        } else {
            value.to_owned()
        };
        let error = sqlx::query(statement)
            .bind(&value)
            .execute(&pool)
            .await
            .expect_err(&format!("case {index}: the CHECK must refuse this"));
        assert_eq!(
            error
                .as_database_error()
                .and_then(|e| e.constraint())
                .unwrap_or_default(),
            expected,
            "case {index}: the refusal must name the rule that fired"
        );
    }

    // And the schemes really are case-insensitive on both columns, so a rail
    // shouting its scheme is accepted here exactly as the adapter accepts it.
    sqlx::query("UPDATE charges SET redirect_url = $1, return_url = $2 WHERE id = 'ch_urls'")
        .bind("HTTPS://webpayment.example/pay/tok")
        .bind("HTTP://shop.example/return")
        .execute(&pool)
        .await
        .context("an uppercase scheme is still an http(s) URL")?;

    Ok(())
}

/// A currency the deployment never seeded is the caller's mistake, not a
/// storage outage: `Category::InvalidRequest` (400), never `Storage` (503).
///
/// This is the second half of `classify_write`, and it matters for the same
/// reason as the first: `503` carries `Retry::AfterBackoff`, so a merchant
/// (or the worker) would be told to re-send a request that cannot ever
/// succeed.
#[tokio::test]
async fn an_intent_in_an_unseeded_currency_is_a_named_foreign_key_violation() -> anyhow::Result<()>
{
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    // Shape-valid (three uppercase letters, so `code_is_iso4217_shape` is
    // not what rejects it) but absent from `currencies`.
    let error = repositories
        .insert(&fixture_intent("pi_bad_ccy", "ZZZ"))
        .await
        .expect_err("an intent in a currency this deployment does not know must be refused");

    match &error {
        vpay_db::DbError::ForeignKeyViolation { constraint, .. } => assert_eq!(
            constraint, "payment_intents_currency_code_fkey",
            "the refusal must name the reference that dangled"
        ),
        other => panic!("expected a named foreign key violation, got {other:?}"),
    }
    assert_eq!(
        vpay_core::Classify::category(&error),
        vpay_core::Category::InvalidRequest
    );
    assert_eq!(vpay_core::Classify::retry(&error), vpay_core::Retry::Never);

    Ok(())
}

/// `transition` is a compare-and-swap, and this is the case that proves it:
/// an `expected` status the row has already moved past updates nothing,
/// returns `Ok(None)`, and leaves every column — `updated_at` included —
/// exactly as it was.
///
/// Without the `AND status = $3` in the `UPDATE`'s own `WHERE`, this test
/// gets `Some(row)` back and the intent is dragged from `canceled` into
/// `processing`: a cancelled payment that starts processing because two
/// requests raced.
#[tokio::test]
async fn a_transition_from_a_stale_expected_status_changes_nothing() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_cas", "XAF"))
        .await
        .context("inserting the intent must succeed")?;

    let cancelled = one_tx::cancel_in_tx(repositories.as_ref(), "merchant_a", "pi_cas")
        .await
        .context("cancelling a requires_payment_method intent must succeed")?
        .context("cancel must return the updated row")?;
    assert_eq!(cancelled.status, "canceled");

    // The stale write: whoever issues it still believes the intent is
    // `requires_payment_method`.
    let stale = repositories
        .transition(
            "merchant_a",
            "pi_cas",
            "requires_payment_method",
            "processing",
        )
        .await
        .context("a stale transition must not error — it simply must not fire")?;
    assert_eq!(
        stale, None,
        "a compare-and-swap whose expected status no longer holds must report that it did nothing"
    );

    let after = PaymentIntents::get_for_merchant(repositories.as_ref(), "merchant_a", "pi_cas")
        .await?
        .context("the intent must still exist")?;
    assert_eq!(
        after, cancelled,
        "not one column may have moved, updated_at included"
    );

    // The same guard must also refuse a foreign merchant, and must not
    // reveal that the intent exists at all.
    let foreign = repositories
        .transition("merchant_b", "pi_cas", "canceled", "processing")
        .await?;
    assert_eq!(foreign, None);
    assert_eq!(
        PaymentIntents::get_for_merchant(repositories.as_ref(), "merchant_b", "pi_cas").await?,
        None,
        "another merchant's intent must read as missing, not as forbidden"
    );

    Ok(())
}

/// `cancel` refuses an intent the rail may still be acting on, and the
/// refusal is a property of the *write statement*.
///
/// The dangerous shape is specific and reachable today: a `confirm` commits
/// its charge in `submitting` before calling the rail and leaves the intent
/// `requires_payment_method` until it knows what happened, so a status-only
/// compare-and-swap happily cancels an intent whose reference a rail may
/// already hold. Deleting the `NOT EXISTS` from `cancel`'s `UPDATE` makes
/// the first assertion below return the cancelled row.
///
/// The second half is the other error: a charge in a *terminal* state is not
/// in flight, and blocking a cancel on it would leave the merchant with an
/// intent they can neither confirm again ("one charge per intent, forever")
/// nor cancel.
#[tokio::test]
async fn cancel_refuses_an_intent_with_a_live_charge_and_allows_one_with_a_terminal_charge()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_in_flight", "XAF"))
        .await
        .context("inserting the intent must succeed")?;

    one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_live", "pi_in_flight"),
    )
    .await
    .context("the charge a confirm commits before submitting")?;

    let before =
        PaymentIntents::get_for_merchant(repositories.as_ref(), "merchant_a", "pi_in_flight")
            .await?
            .context("the intent must exist")?;
    assert_eq!(
        before.status, "requires_payment_method",
        "the confirm left the status alone — which is exactly why the status is not enough"
    );

    assert_eq!(
        one_tx::cancel_in_tx(repositories.as_ref(), "merchant_a", "pi_in_flight").await?,
        None,
        "an intent whose charge may be live must not be cancellable"
    );
    let after =
        PaymentIntents::get_for_merchant(repositories.as_ref(), "merchant_a", "pi_in_flight")
            .await?
            .context("the intent must still exist")?;
    assert_eq!(after, before, "not one column may have moved");

    // Every live state blocks it, not just the one a confirm starts in.
    for state in ["submitted", "pending", "unresolved"] {
        sqlx::query("UPDATE charges SET state = $1 WHERE id = 'ch_live'")
            .bind(state)
            .execute(&pool)
            .await
            .context("moving the charge must succeed")?;
        assert_eq!(
            one_tx::cancel_in_tx(repositories.as_ref(), "merchant_a", "pi_in_flight").await?,
            None,
            "a charge in `{state}` is still one the rail may act on"
        );
    }

    // Terminal: nothing is in flight, and the intent can never get another
    // charge, so a cancel is the only thing left that can move it.
    sqlx::query("UPDATE charges SET state = 'failed' WHERE id = 'ch_live'")
        .execute(&pool)
        .await
        .context("failing the charge must succeed")?;
    let cancelled = one_tx::cancel_in_tx(repositories.as_ref(), "merchant_a", "pi_in_flight")
        .await?
        .context("an intent whose only charge has failed must still be cancellable")?;
    assert_eq!(cancelled.status, "canceled");

    // And the guard is not a substitute for the tenancy filter or the
    // status guard: neither may be reached from another merchant, and a
    // second cancel does nothing.
    assert_eq!(
        one_tx::cancel_in_tx(repositories.as_ref(), "merchant_b", "pi_in_flight").await?,
        None
    );
    assert_eq!(
        one_tx::cancel_in_tx(repositories.as_ref(), "merchant_a", "pi_in_flight").await?,
        None
    );

    Ok(())
}

/// The cancel and its `payment_intent.canceled` are **one** transaction: a
/// rollback after the event insert leaves neither.
///
/// # Why this test exists and what mutation it catches
///
/// `vpay_api::v1::payment_intents::cancel_with_event` runs exactly the two
/// statements below in one unit of work (issue #57). Nothing observable from
/// outside that handler distinguishes "one transaction" from "two commits in
/// a row" on the happy path — both end with a canceled intent and an event.
/// The difference is only visible when the unit of work is abandoned, which
/// is what a crash between two commits looks like.
///
/// So this drives the seam directly. `TxOutcome::Abandon` rolls back, and if
/// `TxRepositories::insert_in_tx` ever ran on the pool instead of on the
/// caller's connection — the mutation this is armed against — the event
/// would survive the rollback and the first assertion would fail with a
/// webhook for a cancel that did not happen.
///
/// The committed half is asserted afterwards on a second intent, so
/// "everything rolled back" cannot pass by the statements simply never
/// having worked.
#[tokio::test]
async fn a_cancel_and_its_event_roll_back_together() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_abandoned_cancel", "XAF"))
        .await
        .context("inserting the intent to cancel")?;

    let abandoned = repositories
        .transaction(|tx| {
            Box::pin(async move {
                let row = tx
                    .cancel_in_tx("merchant_a", "pi_abandoned_cancel")
                    .await?
                    .ok_or_else(|| vpay_db::DbError::WriteMatchedNoRow {
                        table: "payment_intents",
                        key: "pi_abandoned_cancel".to_owned(),
                    })?;
                tx.insert_in_tx(&vpay_db::NewEvent {
                    id: vpay_db::events::event_id(),
                    merchant_id: row.merchant_id.clone(),
                    livemode: row.livemode,
                    event_type: "payment_intent.canceled".to_owned(),
                    object_id: row.id.clone(),
                    data: json!({"id": row.id, "object": "payment_intent", "status": "canceled"}),
                })
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Abandon(row))
            })
        })
        .await?
        .into_inner();
    assert_eq!(
        abandoned.status, "canceled",
        "the statement did run — the rollback below is a rollback of real work"
    );

    let after = PaymentIntents::get_for_merchant(
        repositories.as_ref(),
        "merchant_a",
        "pi_abandoned_cancel",
    )
    .await?
    .context("the intent must still exist")?;
    assert_eq!(
        after.status, "requires_payment_method",
        "the abandoned transaction must leave the intent exactly as it was"
    );
    assert_eq!(
        events_about(&pool, "pi_abandoned_cancel").await?,
        Vec::<String>::new(),
        "the event must roll back with the transition it describes; if it survived, \
         `insert_in_tx` is no longer running on the caller's connection and a merchant can \
         be told about a cancel that did not happen"
    );

    // The other direction, so "nothing happened" is not the only thing these
    // statements can do.
    repositories
        .insert(&fixture_intent("pi_committed_cancel", "XAF"))
        .await
        .context("inserting the intent to cancel for real")?;
    repositories
        .transaction(|tx| {
            Box::pin(async move {
                let row = tx
                    .cancel_in_tx("merchant_a", "pi_committed_cancel")
                    .await?
                    .ok_or_else(|| vpay_db::DbError::WriteMatchedNoRow {
                        table: "payment_intents",
                        key: "pi_committed_cancel".to_owned(),
                    })?;
                tx.insert_in_tx(&vpay_db::NewEvent {
                    id: vpay_db::events::event_id(),
                    merchant_id: row.merchant_id.clone(),
                    livemode: row.livemode,
                    event_type: "payment_intent.canceled".to_owned(),
                    object_id: row.id.clone(),
                    data: json!({"id": row.id, "object": "payment_intent", "status": "canceled"}),
                })
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
            })
        })
        .await?;
    assert_eq!(
        events_about(&pool, "pi_committed_cancel").await?,
        vec!["payment_intent.canceled".to_owned()]
    );

    Ok(())
}

/// A cancel and a settlement racing for one intent leave **one** terminal
/// state and **one** terminal event, whichever of them commits first.
///
/// # The window this is about, and why the `NOT EXISTS` guard does not close it
///
/// `payment_intents::cancel_in_tx` refuses an intent that has a live charge,
/// as a `NOT EXISTS` predicate of its own `UPDATE` rather than as a preceding
/// `SELECT`. That closes the window in which a charge is already committed
/// when the cancel's statement takes its snapshot. It cannot close the other
/// one: a confirm opens its charge *while* a cancel's transaction is open,
/// which is a legal interleaving of two requests and not a defect in either.
/// Since migration `0054` that charge waits for the cancel to commit and then
/// commits onto the `canceled` intent; before it, it committed at once.
/// What stops that from becoming a payment settled onto a withdrawn intent is
/// the **settlement's own** status guard —
/// `payment_intents::succeed_after_submission`'s
/// `WHERE … status IN (SETTLEABLE_STATUSES)`, which `canceled` is not in —
/// and, since issue #96, what the settlement does when that guard refuses:
/// it parks the charge in `requires_review` rather than settling it.
///
/// Nothing asserted that before this case, and the cancel becoming an event
/// writer (issue #57) is what makes it worth asserting: a merchant now
/// receives `payment_intent.canceled`, so "exactly one terminal event" is a
/// claim someone builds dedupe logic on rather than an internal detail.
///
/// # Direction 1 is a real interleaving, forced with a barrier
///
/// The cancel's transaction is held open after its `UPDATE` and its event.
/// A confirm then opens a charge on another connection. Until migration
/// `0054` no lock stood in its way, because a charge insert did not touch
/// `payment_intents`, and the settlement started against that charge was
/// what blocked on the cancel's row. Since `0054` the charge insert itself
/// copies its rail and type onto the intent (`charges::insert_for_intent`),
/// so it is the confirm that **blocks** on the row the cancel holds; the
/// 750 ms assertion below is what proves it waited rather than passed, and
/// it is the one database-backed check that the intent write is there at all.
/// Releasing the cancel lets the charge commit onto the now-`canceled` intent
/// (its `charge_rail IS NULL` guard still matches), and the settlement started
/// against it then meets the committed `canceled` row and matches nothing.
///
/// _(Until 2026-10-24 this test committed the charge synchronously while the
/// cancel held the row, which `0054` turned into a wait the test never
/// released: the job ran until it was cancelled after two hours, in
/// vaam-apps/vpay#365's first CI run.)_
///
/// The settlement's answer was [`vpay_db::DbError::WriteMatchedNoRow`] until
/// 2026-11-17, and the charge was asserted still `submitted` afterwards: a
/// rail-accepted payment on a withdrawn intent rolled back whole, and a page
/// was the only record of it. Issue #96 replaced that with a parked charge,
/// and this case now asserts the outcome that matters to the merchant: one
/// terminal status, the cancel's, and one terminal event. What the parking
/// itself must and must not write, and that a duplicate delivery neither
/// parks twice nor alerts twice, is
/// [`a_settlement_onto_a_canceled_intent_parks_the_charge_for_review_once`].
///
/// # Direction 2 is the outcome, asserted sequentially
///
/// `Settlement::apply_succeeded` opens and commits its own transaction, so it
/// cannot be held open from a test without a seam in shipping code
/// (AGENTS.md rule 1). The state it leaves behind is what the cancel then
/// meets, and the cancel's compare-and-swap is a single statement whose
/// answer does not depend on how it got there: a `succeeded` intent is
/// refused, and no `payment_intent.canceled` is written for it.
#[tokio::test]
async fn a_cancel_racing_a_settlement_leaves_one_terminal_state_and_one_event() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    // ---------------------------------------- direction 1: the cancel wins
    repositories
        .insert(&fixture_intent("pi_race_cancel_first", "XAF"))
        .await
        .context("inserting the intent both writers want")?;

    let (canceled, cancel_is_in) = tokio::sync::oneshot::channel::<()>();
    let (release, wait_for_release) = tokio::sync::oneshot::channel::<()>();
    let canceller = Arc::clone(&repositories);
    let cancel = tokio::spawn(async move {
        canceller
            .transaction(|tx| {
                Box::pin(async move {
                    let row = tx
                        .cancel_in_tx("merchant_a", "pi_race_cancel_first")
                        .await?
                        .ok_or_else(|| vpay_db::DbError::WriteMatchedNoRow {
                            table: "payment_intents",
                            key: "pi_race_cancel_first".to_owned(),
                        })?;
                    tx.insert_in_tx(&vpay_db::NewEvent {
                        id: vpay_db::events::event_id(),
                        merchant_id: row.merchant_id.clone(),
                        livemode: row.livemode,
                        event_type: "payment_intent.canceled".to_owned(),
                        object_id: row.id.clone(),
                        data: json!({"id": row.id, "object": "payment_intent", "status": "canceled"}),
                    })
                    .await?;
                    let _ = canceled.send(());
                    // The row lock is held for as long as this transaction
                    // is open, which is the whole of the barrier.
                    let _ = wait_for_release.await;
                    Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
                })
            })
            .await
    });

    cancel_is_in.await.context("the cancel took the row")?;

    // The confirm's half of the interleaving: a charge opened on another
    // connection while the cancel's transaction is open. The cancel's
    // `NOT EXISTS` has already been evaluated, so nothing refuses it — but
    // since `0054` it writes the intent's row, so it waits for the cancel.
    let mut charge = fixture_charge("ch_race_cancel_first", "pi_race_cancel_first");
    charge.state = "submitted".to_owned();
    let opener = Arc::clone(&repositories);
    let opening =
        tokio::spawn(async move { one_tx::insert_for_intent(opener.as_ref(), &charge).await });

    // It must not answer while the cancel holds the intent's row. 750 ms for
    // `a_locked_customer_read_waits_for_the_writer_and_then_sees_its_value`'s
    // reason: the passing direction cannot lose this race, because the
    // cancel's transaction stays open until `release` fires below.
    tokio::time::sleep(std::time::Duration::from_millis(750)).await;
    assert!(
        !opening.is_finished(),
        "the charge opened while the cancel still held the intent's row lock, so opening a \
         charge no longer copies its rail onto the intent and /v1 cannot name it"
    );

    release.send(()).expect("the cancel is still waiting");
    cancel
        .await
        .context("the cancel task did not panic")?
        .context("the cancel commits")?;
    opening
        .await
        .context("the charge task did not panic")?
        .context("the charge a confirm commits before calling the rail")?;

    let (parked, _) = repositories
        .apply_succeeded(
            "ch_race_cancel_first",
            Some("MTN-TXN-RACE"),
            "evt_race_cancel_first",
            &json!({"id": "pi_race_cancel_first", "object": "payment_intent", "status": "succeeded"}),
            None,
        )
        .await
        .context("a settlement onto a canceled intent commits the parking")?
        .context("the charge was live, so it was matched")?;
    assert_eq!(
        parked.state, "requires_review",
        "the settlement must park the charge, not settle it and not skip it"
    );

    let after = PaymentIntents::get_for_merchant(
        repositories.as_ref(),
        "merchant_a",
        "pi_race_cancel_first",
    )
    .await?
    .context("the intent survives")?;
    assert_eq!(
        after.status, "canceled",
        "one terminal state, and it is the cancel's"
    );
    assert_eq!(
        events_about(&pool, "pi_race_cancel_first").await?,
        vec!["payment_intent.canceled".to_owned()],
        "one terminal event: a merchant told a payment was withdrawn must not also be told \
         it succeeded"
    );
    assert_eq!(
        charge_state(&pool, "ch_race_cancel_first").await?,
        "requires_review",
        "parked for an operator: never `succeeded` with no event and no matching intent, and \
         no longer live, so nothing polls it again"
    );

    // ------------------------------------ direction 2: the settlement wins
    live_charge(
        repositories.as_ref(),
        "pi_race_settle_first",
        "ch_race_settle_first",
        "processing",
        "submitted",
    )
    .await?;
    repositories
        .apply_succeeded(
            "ch_race_settle_first",
            Some("MTN-TXN-RACE-2"),
            "evt_race_settle_first",
            &json!({"id": "pi_race_settle_first", "object": "payment_intent", "status": "succeeded"}),
            None,
        )
        .await
        .context("the settlement commits")?
        .context("a live charge settles")?;

    let refused = one_tx::cancel_in_tx(repositories.as_ref(), "merchant_a", "pi_race_settle_first")
        .await
        .context("the cancel statement runs")?;
    assert!(
        refused.is_none(),
        "a succeeded intent cannot be canceled: {refused:?}"
    );
    assert_eq!(
        events_about(&pool, "pi_race_settle_first").await?,
        vec!["payment_intent.succeeded".to_owned()],
        "and the refusal writes no event — `cancel_with_event` abandons its transaction on \
         exactly this answer"
    );

    Ok(())
}

/// Opens a charge onto an intent a cancel has just withdrawn, through the
/// one real interleaving that produces that state since migration `0054`.
///
/// The cancel's transaction takes the intent's row (its `NOT EXISTS` finds
/// no live charge, so it matches), and a confirm opens a charge on another
/// connection while it is held. `charges::insert_for_intent` writes the
/// intent's row too, so it waits; once the cancel commits, the charge commits
/// onto the `canceled` intent. That is the state a rail-accepted payment then
/// settles into, and it exists because both requests were legal when each
/// one started.
///
/// [`a_cancel_racing_a_settlement_leaves_one_terminal_state_and_one_event`]
/// proves that the confirm waits (its 750 ms assertion); this helper only
/// stages the outcome, so it does not re-assert the wait.
async fn charge_opened_onto_a_canceled_intent(
    repositories: &Arc<dyn Repositories>,
    intent_id: &'static str,
    charge_id: &'static str,
) -> anyhow::Result<()> {
    repositories
        .insert(&fixture_intent(intent_id, "XAF"))
        .await
        .context("inserting the intent both writers want")?;

    let (canceled, cancel_is_in) = tokio::sync::oneshot::channel::<()>();
    let (release, wait_for_release) = tokio::sync::oneshot::channel::<()>();
    let canceller = Arc::clone(repositories);
    let cancel = tokio::spawn(async move {
        canceller
            .transaction(|tx| {
                Box::pin(async move {
                    let row = tx.cancel_in_tx("merchant_a", intent_id).await?.ok_or_else(|| {
                        vpay_db::DbError::WriteMatchedNoRow {
                            table: "payment_intents",
                            key: intent_id.to_owned(),
                        }
                    })?;
                    tx.insert_in_tx(&vpay_db::NewEvent {
                        id: vpay_db::events::event_id(),
                        merchant_id: row.merchant_id.clone(),
                        livemode: row.livemode,
                        event_type: "payment_intent.canceled".to_owned(),
                        object_id: row.id.clone(),
                        data: json!({"id": row.id, "object": "payment_intent", "status": "canceled"}),
                    })
                    .await?;
                    let _ = canceled.send(());
                    let _ = wait_for_release.await;
                    Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
                })
            })
            .await
    });
    cancel_is_in.await.context("the cancel took the row")?;

    let mut charge = fixture_charge(charge_id, intent_id);
    charge.state = "submitted".to_owned();
    let opener = Arc::clone(repositories);
    let opening =
        tokio::spawn(async move { one_tx::insert_for_intent(opener.as_ref(), &charge).await });

    // Give the confirm time to reach the intent's row lock before the cancel
    // lets go, so the charge really is opened *during* the cancel.
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    release
        .send(())
        .map_err(|()| anyhow::anyhow!("the cancel stopped waiting"))?;
    cancel
        .await
        .context("the cancel task did not panic")?
        .context("the cancel commits")?;
    opening
        .await
        .context("the charge task did not panic")?
        .context("the charge a confirm commits before calling the rail")?;
    Ok(())
}

/// **Issue #96 item 1.** A rail-accepted payment that lands on an intent a
/// cancel already withdrew is parked as `requires_review`, in a committed
/// transaction with the rail's answer kept, and a second delivery of the
/// same answer neither parks it again nor alerts again.
///
/// # What this replaced
///
/// Until 2026-11-17 the settlement met the `canceled` intent, failed
/// `WriteMatchedNoRow` and rolled back **whole**: the money had moved at the
/// rail, the charge stayed `submitted`, the rail's transaction id was thrown
/// away, and the poll job retried the same refusal until it was dead-lettered.
/// The only record of the payment was a page. The decision on #96 is that no
/// refund happens automatically: the charge is parked where an operator can
/// find it, the intent stays `canceled`, an alert carries the charge id, and
/// what happens next (a refund through the rail, or "reconciled") is an
/// operator action that does not exist yet.
///
/// # Every assertion here is a way the parking can be wrong
///
/// * it rolls back (the first `apply_succeeded` is an `Err` and the charge is
///   still `submitted`), which is what this test failed on before the change;
/// * it settles the intent instead (`succeeded`, `amount_received`, a
///   `payment_intent.succeeded` the merchant would receive after being told
///   the payment was canceled, a capture posting in the ledger);
/// * it loses the rail's answer (`provider_txn_id`, `amount`,
///   `provider_reference_id`, the three things an operator reconciles with);
/// * it parks twice (the second delivery overwrites the rail's id, or moves
///   `updated_at`) or alerts twice (the transition counter reads `2`).
///
/// A plain `#[test]` with its own current-thread runtime, for
/// [`a_settlement_counts_the_transition_it_actually_made`]'s reason: the
/// local recorder is thread-local, and the counter is the alert's input
/// (`VpayChargeRequiresReview` in
/// `deploy/helm/vpay/templates/prometheusrule.yaml`).
#[test]
fn a_settlement_onto_a_canceled_intent_parks_the_charge_for_review_once() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("a current-thread runtime builds")?;
    let _entered = runtime.enter();

    let (_container, repositories, pool) = runtime.block_on(async {
        let (container, repositories, pool) = migrated_postgres().await?;
        seed_reference_data(repositories.as_ref()).await?;
        charge_opened_onto_a_canceled_intent(&repositories, "pi_review", "ch_review").await?;
        anyhow::Ok((container, repositories, pool))
    })?;

    let (reference_before, opened_at): (uuid::Uuid, time::OffsetDateTime) =
        runtime.block_on(async {
            sqlx::query_as("SELECT provider_reference_id, updated_at FROM charges WHERE id = $1")
                .bind("ch_review")
                .fetch_one(&pool)
                .await
                .context("reading the charge as the confirm left it")
        })?;

    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let data = json!({"id": "pi_review", "object": "payment_intent", "status": "succeeded"});

    let (first, second) = metrics::with_local_recorder(&recorder, || {
        runtime.block_on(async {
            let first = repositories
                .apply_succeeded(
                    "ch_review",
                    Some("MTN-TXN-REVIEW"),
                    "evt_review_1",
                    &data,
                    None,
                )
                .await;
            // The poll and a callback can both deliver the rail's answer:
            // the second one must find nothing left to do.
            let second = repositories
                .apply_succeeded(
                    "ch_review",
                    Some("MTN-TXN-OTHER"),
                    "evt_review_2",
                    &data,
                    None,
                )
                .await;
            (first, second)
        })
    });

    let (charge, intent) = first
        .context("the settlement must commit the parking, not roll back whole")?
        .context("a live charge was matched, so the answer is the parked pair")?;
    assert_eq!(charge.state, "requires_review");
    assert_eq!(
        intent.status, "canceled",
        "the intent keeps the cancel the merchant was told about"
    );
    assert_eq!(
        second.context("a second delivery is not an error")?,
        None,
        "a parked charge is not live, so a second delivery matches nothing"
    );

    runtime.block_on(async {
        assert_eq!(charge_state(&pool, "ch_review").await?, "requires_review");
        let (txn_id, amount, reference, parked_at): (
            Option<String>,
            i64,
            uuid::Uuid,
            time::OffsetDateTime,
        ) = sqlx::query_as(
            "SELECT provider_txn_id, amount, provider_reference_id, updated_at \
             FROM charges WHERE id = $1",
        )
        .bind("ch_review")
        .fetch_one(&pool)
        .await
        .context("re-reading the parked charge")?;
        assert_eq!(
            txn_id.as_deref(),
            Some("MTN-TXN-REVIEW"),
            "the rail's id from the delivery that parked it, not the duplicate's"
        );
        assert_eq!(amount, 5000, "the amount the rail took");
        assert_eq!(
            reference, reference_before,
            "the reference the rail knows it by"
        );
        assert!(parked_at >= opened_at);
        assert_eq!(
            parked_at, charge.updated_at,
            "the duplicate delivery wrote nothing at all"
        );

        let (status, amount_received): (String, i64) =
            sqlx::query_as("SELECT status, amount_received FROM payment_intents WHERE id = $1")
                .bind("pi_review")
                .fetch_one(&pool)
                .await
                .context("re-reading the intent")?;
        assert_eq!(
            (status.as_str(), amount_received),
            ("canceled", 0),
            "the intent was not settled"
        );
        assert_eq!(
            events_about(&pool, "pi_review").await?,
            vec!["payment_intent.canceled".to_owned()],
            "a merchant told the payment was withdrawn is not also told it succeeded"
        );
        let postings: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
            .fetch_one(&pool)
            .await
            .context("counting ledger postings")?;
        assert_eq!(
            postings, 0,
            "no capture is posted for money whose disposition an operator has not decided"
        );
        anyhow::Ok(())
    })?;

    let scrape = handle.render();
    assert!(
        scrape.contains(
            r#"vpay_charge_transitions_total{provider="mtn_momo",from="submitted",to="requires_review"} 1"#
        ),
        "the alert's input counts the parking exactly once across two deliveries:\n{scrape}"
    );
    assert!(
        !scrape.contains(r#"to="succeeded""#),
        "no settled transition is counted for a payment that was parked:\n{scrape}"
    );

    Ok(())
}

/// A decline at submit writes the charge, the `last_payment_error` and the
/// `payment_intent.payment_failed` in **one** transaction — and a rollback
/// leaves all three undone.
///
/// The seam-level half of
/// `confirm_rails::a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read`,
/// which drives the real route and asserts the committed result. This one
/// asserts the property that route cannot show: that the three writes are one
/// unit. The mutation it is armed against is the same as
/// [`a_cancel_and_its_event_roll_back_together`]'s — an `insert_in_tx` that
/// stopped taking the caller's connection would leave an event behind here
/// announcing a failure whose charge is still `submitting`.
#[tokio::test]
async fn a_submit_decline_writes_its_charge_error_and_event_in_one_transaction()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_declined", "XAF"))
        .await
        .context("inserting the intent")?;
    one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_declined", "pi_declined"),
    )
    .await
    .context("the charge a confirm commits before submitting")?;

    repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.mark_failed("ch_declined", "invalid_payer", "PAYER_NOT_FOUND")
                    .await?;
                let intent = tx
                    .record_payment_error(
                        "merchant_a",
                        "pi_declined",
                        "requires_payment_method",
                        "invalid_payer",
                        "The payment was declined (invalid_payer).",
                    )
                    .await?
                    .ok_or_else(|| vpay_db::DbError::WriteMatchedNoRow {
                        table: "payment_intents",
                        key: "pi_declined".to_owned(),
                    })?;
                tx.insert_in_tx(&vpay_db::NewEvent {
                    id: vpay_db::events::event_id(),
                    merchant_id: intent.merchant_id.clone(),
                    livemode: intent.livemode,
                    event_type: "payment_intent.payment_failed".to_owned(),
                    object_id: intent.id.clone(),
                    data: json!({
                        "id": intent.id,
                        "object": "payment_intent",
                        "status": "requires_payment_method",
                    }),
                })
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Abandon(()))
            })
        })
        .await?;

    let state: String = sqlx::query_scalar("SELECT state FROM charges WHERE id = 'ch_declined'")
        .fetch_one(&pool)
        .await
        .context("re-reading the charge")?;
    assert_eq!(
        state, "submitting",
        "the abandoned transaction must leave the charge live"
    );
    let (code, message) = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT last_payment_error_code, last_payment_error_message \
             FROM payment_intents WHERE id = 'pi_declined'",
    )
    .fetch_one(&pool)
    .await
    .context("re-reading the intent")?;
    assert_eq!((code, message), (None, None));
    assert_eq!(
        events_about(&pool, "pi_declined").await?,
        Vec::<String>::new(),
        "no charge, no error, and therefore no event: a webhook saying a payment failed \
         while the charge is still in flight is the one this transaction exists to prevent"
    );

    Ok(())
}

/// A customer create and its `customer.created` are one transaction, and so
/// are an update and its `customer.updated`: a rollback leaves neither.
///
/// The seam-level half of
/// `customers::a_customer_create_and_update_each_emit_one_event_and_a_no_op_emits_none`,
/// which drives the real routes and asserts the committed result. This one
/// asserts what that route cannot show — that `TxRepositories::insert_in_tx`
/// runs on the *caller's* connection, so an abandoned unit of work takes the
/// event with it. Run the events insert on the pool instead and the first
/// assertion fails with a webhook for a customer that does not exist.
#[tokio::test]
async fn a_customer_write_and_its_event_roll_back_together() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let new = fixture_customer("cus_abandoned00000000000");
    repositories
        .transaction(|tx| {
            Box::pin(async move {
                let row = tx.insert_customer_in_tx(&new).await?;
                tx.insert_in_tx(&vpay_db::NewEvent {
                    id: vpay_db::events::event_id(),
                    merchant_id: row.merchant_id.clone(),
                    livemode: row.livemode,
                    event_type: "customer.created".to_owned(),
                    object_id: row.id.clone(),
                    data: json!({"id": row.id, "object": "customer"}),
                })
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Abandon(()))
            })
        })
        .await?;

    let survivors: i64 = sqlx::query_scalar("SELECT count(*) FROM customers WHERE id = $1")
        .bind("cus_abandoned00000000000")
        .fetch_one(&pool)
        .await?;
    assert_eq!(survivors, 0, "the abandoned insert must leave no customer");
    assert_eq!(
        events_about(&pool, "cus_abandoned00000000000").await?,
        Vec::<String>::new(),
        "the event must roll back with the row it describes"
    );

    // The update half, on a customer that really is committed.
    let new = fixture_customer("cus_committed00000000000");
    repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert_customer_in_tx(&new).await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
            })
        })
        .await?;

    repositories
        .transaction(|tx| {
            Box::pin(async move {
                let current = tx
                    .lock_customer_for_update("merchant_a", "cus_committed00000000000")
                    .await?
                    .ok_or_else(|| vpay_db::DbError::WriteMatchedNoRow {
                        table: "customers",
                        key: "cus_committed00000000000".to_owned(),
                    })?;
                assert_eq!(current.name.as_deref(), None);
                let row = tx
                    .update_customer_in_tx(
                        "merchant_a",
                        "cus_committed00000000000",
                        &vpay_db::CustomerPatch {
                            name: Some(Some("Ada".to_owned())),
                            ..vpay_db::CustomerPatch::default()
                        },
                        time::OffsetDateTime::now_utc(),
                    )
                    .await?
                    .ok_or_else(|| vpay_db::DbError::WriteMatchedNoRow {
                        table: "customers",
                        key: "cus_committed00000000000".to_owned(),
                    })?;
                tx.insert_in_tx(&vpay_db::NewEvent {
                    id: vpay_db::events::event_id(),
                    merchant_id: row.merchant_id.clone(),
                    livemode: row.livemode,
                    event_type: "customer.updated".to_owned(),
                    object_id: row.id.clone(),
                    data: json!({"id": row.id, "object": "customer", "name": "Ada"}),
                })
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Abandon(()))
            })
        })
        .await?;

    let name: Option<String> = sqlx::query_scalar("SELECT name FROM customers WHERE id = $1")
        .bind("cus_committed00000000000")
        .fetch_one(&pool)
        .await?;
    assert_eq!(name, None, "the abandoned update must leave the row alone");
    assert_eq!(
        events_about(&pool, "cus_committed00000000000").await?,
        Vec::<String>::new(),
        "and no event may describe an update that did not commit"
    );

    Ok(())
}

/// `lock_customer_for_update` really takes the row lock: a second transaction
/// asking for the same row **blocks** until the first commits, and then reads
/// the first's committed value.
///
/// # Why this test and not only the concurrent-request one
///
/// `customers::two_concurrent_metadata_merges_keep_both_keys_and_the_event_carries_the_committed_state`
/// drives two real requests and is the case a merchant would recognise, but
/// the interleaving it needs is a matter of timing — nothing outside the
/// handler can force both reads to land before either write. This one forces
/// it: transaction A holds the lock while B asks for it, so "B waited" and "B
/// saw A's value" are observations rather than probabilities.
///
/// **The decisive mutation:** drop `FOR UPDATE` from
/// `vpay_db::customers::lock_for_update`. B's read returns immediately, the
/// timeout below does not fire, and B reads the value from *before* A's
/// write.
#[tokio::test]
async fn a_locked_customer_read_waits_for_the_writer_and_then_sees_its_value() -> anyhow::Result<()>
{
    let (_container, repositories, _pool) = migrated_postgres().await?;

    let new = fixture_customer("cus_locked0000000000000");
    repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert_customer_in_tx(&new).await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
            })
        })
        .await?;

    // A: lock, write, and hold the transaction open until told to commit.
    let (release, wait_for_release) = tokio::sync::oneshot::channel::<()>();
    let (locked, lock_taken) = tokio::sync::oneshot::channel::<()>();
    let writer = Arc::clone(&repositories);
    let a = tokio::spawn(async move {
        writer
            .transaction(|tx| {
                Box::pin(async move {
                    tx.lock_customer_for_update("merchant_a", "cus_locked0000000000000")
                        .await?;
                    tx.update_customer_in_tx(
                        "merchant_a",
                        "cus_locked0000000000000",
                        &vpay_db::CustomerPatch {
                            name: Some(Some("written by A".to_owned())),
                            ..vpay_db::CustomerPatch::default()
                        },
                        time::OffsetDateTime::now_utc(),
                    )
                    .await?;
                    let _ = locked.send(());
                    // Hold the lock. The transaction is still open, so the
                    // row lock is still held, which is the whole point.
                    let _ = wait_for_release.await;
                    Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
                })
            })
            .await
    });

    lock_taken.await.expect("A took the lock");

    // B: ask for the same lock. It must not answer while A holds it.
    let reader = Arc::clone(&repositories);
    let b = tokio::spawn(async move {
        reader
            .transaction(|tx| {
                Box::pin(async move {
                    let row = tx
                        .lock_customer_for_update("merchant_a", "cus_locked0000000000000")
                        .await?;
                    Ok::<_, vpay_db::DbError>(TxOutcome::Commit(row))
                })
            })
            .await
    });

    // Give B every chance to answer, then require that it has not. 750 ms is
    // not a race this test can lose in the passing direction: A's transaction
    // is open and stays open until `release` fires below, so a B that has
    // answered by now answered *without* waiting for the lock — which is
    // exactly the mutation. It is long enough that a slow container cannot
    // make it fire spuriously, and it is a wait rather than a poll because
    // polling `b` would consume the handle this needs afterwards.
    tokio::time::sleep(std::time::Duration::from_millis(750)).await;
    assert!(
        !b.is_finished(),
        "B answered while A still held the row lock, so `FOR UPDATE` is not in the statement"
    );

    release.send(()).expect("A is still waiting");
    a.await.expect("A did not panic")?;
    let seen = b
        .await
        .expect("B did not panic")?
        .into_inner()
        .expect("the customer is still there");
    assert_eq!(
        seen.name.as_deref(),
        Some("written by A"),
        "B re-read under the lock and must see the value A committed, not the one it would \
         have read before waiting"
    );

    Ok(())
}

/// A `customers` row for `merchant_a`, phone-only — the shape S4a's
/// maintainer decision makes complete.
fn fixture_customer(id: &str) -> vpay_db::NewCustomer {
    vpay_db::NewCustomer {
        id: id.to_owned(),
        merchant_id: "merchant_a".to_owned(),
        livemode: false,
        name: None,
        email: None,
        phone: Some("237600000200".to_owned()),
        address: vpay_db::CustomerAddress::default(),
        metadata: json!({}),
        created_at: time::OffsetDateTime::now_utc(),
    }
}

/// Every `events.type` about one object, oldest first.
///
/// A free function rather than an inline query at each site because the two
/// abandon tests above are about a **count** as much as a value, and
/// "reading the events" is the step it would be easiest to write two
/// slightly different ways.
async fn events_about(pool: &sqlx::PgPool, object_id: &str) -> anyhow::Result<Vec<String>> {
    sqlx::query_scalar::<_, String>("SELECT type FROM events WHERE object_id = $1 ORDER BY seq")
        .bind(object_id)
        .fetch_all(pool)
        .await
        .context("reading the events a transaction did or did not commit")
}

/// A [`vpay_db::StoredResponse`] for a route that is not `/v1/customers`.
///
/// Every idempotency case in this file is a payment intent's, so every one of
/// them is [`vpay_db::ResponseSubject::Verbatim`] — the arm that stores the
/// body as given, in one statement. The customer arm, which takes the payer's
/// row lock and redacts a body an erasure has overtaken, is proved where the
/// race it closes can actually be staged:
/// `backends/tests/integration/tests/customers.rs`'s
/// `an_update_that_loses_the_race_to_an_erasure_stores_no_payer_identifier`.
fn verbatim<'a>(
    status: u16,
    body: &'a serde_json::Value,
    retry: Option<&'a str>,
) -> vpay_db::StoredResponse<'a> {
    vpay_db::StoredResponse {
        status,
        body,
        retry,
        subject: vpay_db::ResponseSubject::Verbatim,
    }
}

/// The `claim_id` a [`vpay_db::IdempotencyClaim::Fresh`] carries, or an
/// error naming what came back instead.
///
/// Every `store`/`release` below needs it, and reading it through one helper
/// is what keeps "the claim was fresh" and "this is the id it was fresh
/// under" from being asserted separately and drifting.
///
/// Returns an error rather than panicking because a free function in a test
/// *file* is not a test *function*, so `clippy.toml`'s
/// `allow-panic-in-tests` does not reach it — and `?` at the call sites
/// reports the same thing.
fn fresh_claim_id(claim: &vpay_db::IdempotencyClaim) -> anyhow::Result<uuid::Uuid> {
    match claim {
        vpay_db::IdempotencyClaim::Fresh { claim_id } => Ok(*claim_id),
        other => Err(anyhow::anyhow!("expected a fresh claim, got {other:?}")),
    }
}

/// The property the whole `Idempotency-Key` contract rests on, and the one
/// a sequential test cannot prove: N simultaneous retries of the same POST
/// must yield exactly one claim.
///
/// Same shape of proof as the `record_jti` and `ensure_active_signing_key`
/// races above. A check-then-insert `claim` passes every sequential test in
/// this file and fails here — every task reads "not claimed" from its own
/// snapshot, and the payer is charged eight times.
#[tokio::test]
async fn concurrent_claims_of_one_idempotency_key_yield_exactly_one_fresh() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    // Eight, not more: `vpay_db::connect`'s pool caps at ten connections.
    const RETRIES: usize = 8;
    let mut handles = Vec::with_capacity(RETRIES);
    for _ in 0..RETRIES {
        let repositories = Arc::clone(&repositories);
        handles.push(tokio::spawn(async move {
            Idempotency::claim(
                repositories.as_ref(),
                "merchant_a",
                "key-raced",
                "POST",
                "/v1/payment_intents",
                &fixture_hash(0xAB),
            )
            .await
        }));
    }

    let mut fresh = 0;
    let mut in_flight = 0;
    for handle in handles {
        let claim = handle
            .await
            .context("a spawned claim task panicked")?
            .context("no claim may error under contention")?;
        match claim {
            vpay_db::IdempotencyClaim::Fresh { .. } => fresh += 1,
            vpay_db::IdempotencyClaim::InFlight => in_flight += 1,
            other => panic!(
                "the same request under the same key is neither a mismatch nor a replay (nothing \
                 stored a response): {other:?}"
            ),
        }
    }

    assert_eq!(
        fresh, 1,
        "exactly one of {RETRIES} simultaneous retries may do the work"
    );
    assert_eq!(
        in_flight,
        RETRIES - 1,
        "every other retry must be told the request is already running — never Fresh, which \
         would execute the payment again"
    );

    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM idempotency_keys")
        .fetch_one(&pool)
        .await
        .context("counting idempotency keys must succeed")?;
    assert_eq!(rows, 1);

    Ok(())
}

/// Reusing a key with a *different* body is `Mismatch` — the `400
/// idempotency_key_in_use` case — and never a replay of the first request's
/// answer.
///
/// Handing back the first response would be the worst available outcome:
/// the merchant would believe their second, different request succeeded.
#[tokio::test]
async fn reusing_an_idempotency_key_with_a_different_request_is_a_mismatch() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;

    let first = Idempotency::claim(
        repositories.as_ref(),
        "merchant_a",
        "key-reused",
        "POST",
        "/v1/payment_intents",
        &fixture_hash(0x01),
    )
    .await?;
    let first = fresh_claim_id(&first)?;

    assert_eq!(
        repositories
            .store(
                "merchant_a",
                "key-reused",
                first,
                verbatim(200, &json!({"id": "pi_1"}), None),
            )
            .await
            .context("storing the first response must succeed")?,
        vpay_db::IdempotencyStoreOutcome::Stored
    );

    // Same key, same merchant, different body — so a different hash.
    let second = Idempotency::claim(
        repositories.as_ref(),
        "merchant_a",
        "key-reused",
        "POST",
        "/v1/payment_intents",
        &fixture_hash(0x02),
    )
    .await?;
    assert_eq!(
        second,
        vpay_db::IdempotencyClaim::Mismatch,
        "a different request under a used key must be refused, never answered with the other \
         request's response"
    );

    // The key is scoped per merchant: the same key and the same *different*
    // body is simply a fresh claim for someone else.
    let other_merchant = Idempotency::claim(
        repositories.as_ref(),
        "merchant_b",
        "key-reused",
        "POST",
        "/v1/payment_intents",
        &fixture_hash(0x02),
    )
    .await?;
    fresh_claim_id(&other_merchant)?;

    Ok(())
}

/// `store` then `claim` replays the stored status and body verbatim — and
/// `store` refuses to run twice.
///
/// The second half is the compare-and-swap on `state = 'in_flight'`. A
/// plain `UPDATE ... WHERE key` would let a late writer overwrite a
/// response a merchant has already been handed, so the replay a client gets
/// today would differ from the one it got a moment ago under the same key.
#[tokio::test]
async fn a_completed_idempotency_key_replays_its_stored_response() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let claim_id = fresh_claim_id(
        &Idempotency::claim(
            repositories.as_ref(),
            "merchant_a",
            "key-replayed",
            "POST",
            "/v1/payment_intents",
            &fixture_hash(0x7F),
        )
        .await?,
    )?;

    let body = json!({"id": "pi_replayed", "object": "payment_intent", "amount": 5000});
    assert_eq!(
        repositories
            .store(
                "merchant_a",
                "key-replayed",
                claim_id,
                verbatim(200, &body, None),
            )
            .await
            .context("storing the response must succeed")?,
        vpay_db::IdempotencyStoreOutcome::Stored
    );

    let replay = Idempotency::claim(
        repositories.as_ref(),
        "merchant_a",
        "key-replayed",
        "POST",
        "/v1/payment_intents",
        &fixture_hash(0x7F),
    )
    .await?;
    match replay {
        vpay_db::IdempotencyClaim::Replay(record) => {
            assert_eq!(record.state, "complete");
            assert_eq!(record.response_status, Some(200));
            assert_eq!(
                record.response_body,
                Some(body.clone()),
                "the replay must be the bytes that were sent, not a re-render"
            );
        }
        other => panic!("a completed key must replay its response, got {other:?}"),
    }

    // The *same* claim id: this is the caller completing one key twice,
    // which is its own invariant breaking — not the stale-claim case, which
    // the ABA test below covers and which is deliberately not an error.
    let twice = repositories
        .store(
            "merchant_a",
            "key-replayed",
            claim_id,
            verbatim(
                500,
                &json!({"error": "would clobber the answer already given"}),
                Some("false"),
            ),
        )
        .await
        .expect_err("completing an already-complete key must be refused, not silently applied");
    match &twice {
        vpay_db::DbError::WriteMatchedNoRow { table, .. } => {
            assert_eq!(*table, "idempotency_keys");
        }
        other => {
            panic!("expected the compare-and-swap to report that it matched nothing: {other:?}")
        }
    }
    assert_eq!(
        vpay_core::Classify::category(&twice),
        vpay_core::Category::Internal,
        "storing twice is vpay's invariant breaking, not the merchant's mistake"
    );

    // And the stored answer is untouched.
    let status: Option<i16> = sqlx::query_scalar(
        "SELECT response_status FROM idempotency_keys WHERE idempotency_key = 'key-replayed'",
    )
    .fetch_one(&pool)
    .await
    .context("re-reading the stored response must succeed")?;
    assert_eq!(status, Some(200));

    Ok(())
}

/// The `stripe-should-retry` advisory survives a round trip through
/// `idempotency_keys`, and migration `0025`'s CHECK refuses anything that is
/// not one of the header's two values.
///
/// Both halves matter, and for different reasons. The round trip is what
/// makes `v1::payment_intents::replay` able to re-emit the advisory the
/// original response carried instead of working it out again from the stored
/// status — the drift ADR-0011 exists to prevent. The CHECK is what stops
/// that column from becoming a place a caller can put arbitrary text that
/// would then be written into a response header.
///
/// `None` is asserted separately from `'false'` because they are different
/// answers: a stored `2xx` never passed through the error renderer and its
/// replay must emit no header at all, which `NOT NULL DEFAULT 'false'` would
/// have quietly turned into "do retry your successful create".
#[tokio::test]
async fn the_retry_advisory_round_trips_and_0025_refuses_anything_else() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    for (key, hash, status, advisory) in [
        ("key-advice-false", 0x51_u8, 409_u16, Some("false")),
        ("key-advice-true", 0x52, 400, Some("true")),
        ("key-advice-none", 0x53, 200, None),
    ] {
        let claim_id = fresh_claim_id(
            &Idempotency::claim(
                repositories.as_ref(),
                "merchant_a",
                key,
                "POST",
                "/v1/payment_intents",
                &fixture_hash(hash),
            )
            .await?,
        )?;
        assert_eq!(
            repositories
                .store(
                    "merchant_a",
                    key,
                    claim_id,
                    verbatim(status, &json!({"stored": key}), advisory),
                )
                .await
                .context("storing the response must succeed")?,
            vpay_db::IdempotencyStoreOutcome::Stored
        );

        match Idempotency::claim(
            repositories.as_ref(),
            "merchant_a",
            key,
            "POST",
            "/v1/payment_intents",
            &fixture_hash(hash),
        )
        .await?
        {
            vpay_db::IdempotencyClaim::Replay(record) => {
                assert_eq!(record.response_status, Some(status.cast_signed()));
                assert_eq!(
                    record.response_retry.as_deref(),
                    advisory,
                    "{key}: the advisory a replay reads back must be the one that was stored"
                );
            }
            other => panic!("{key}: a completed key must replay, got {other:?}"),
        }
    }

    // The CHECK, proven by making it fire. `'maybe'` is what a re-derivation
    // from some future third `Retry` variant would most plausibly try to
    // write; the column refuses it rather than letting it reach a header.
    let refused = sqlx::query(
        "UPDATE idempotency_keys SET response_retry = 'maybe' \
         WHERE merchant_id = 'merchant_a' AND idempotency_key = 'key-advice-false'",
    )
    .execute(&pool)
    .await
    .expect_err("response_retry_is_an_advisory must refuse a third value");
    assert!(
        refused
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::constraint)
            .is_some_and(|name| name == "response_retry_is_an_advisory"),
        "expected the named CHECK to fire, got {refused}"
    );

    Ok(())
}

/// An expired `in_flight` row is claimable again; a live one is not.
///
/// This is the whole of what stops a key from being locked out permanently.
/// A request that claimed a key and then died — a crash, a `5xx` that is
/// deliberately not stored — leaves an `in_flight` row that no other code
/// path ever touches. Without the guarded `DO UPDATE` in `claim`, the next
/// request under that key is told `InFlight` **forever** rather than for the
/// 24 hours `expires_at` promises, and the merchant's key is dead for the
/// life of the deployment.
///
/// Both halves have to hold together: revert the `DO UPDATE` and the first
/// assertion fails; drop its `WHERE ... expires_at < now()` and the second
/// one does — and *that* failure would mean two live requests running under
/// one key, which is the exact double-charge the table exists to prevent.
#[tokio::test]
async fn an_expired_in_flight_key_is_reclaimable_and_a_live_one_is_not() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    for key in ["key-abandoned", "key-running"] {
        fresh_claim_id(
            &Idempotency::claim(
                repositories.as_ref(),
                "merchant_a",
                key,
                "POST",
                "/v1/payment_intents",
                &fixture_hash(0x11),
            )
            .await?,
        )?;
    }

    // Age one row past its window, exactly as `sweep_expired`'s test does:
    // `expires_at` is a column default and nothing in the shipping API moves
    // it, so a test that wants an expired row has to write one.
    sqlx::query(
        "UPDATE idempotency_keys SET expires_at = now() - INTERVAL '1 hour' \
         WHERE idempotency_key = 'key-abandoned'",
    )
    .execute(&pool)
    .await
    .context("ageing the row must succeed")?;

    // A *different* request under the abandoned key: different path, and a
    // hash that differs in all 32 bytes. It must be `Fresh` and not
    // `Mismatch` — the reclaim starts a new request, so the row it leaves
    // has to describe that request rather than the abandoned one.
    let reclaim = Idempotency::claim(
        repositories.as_ref(),
        "merchant_a",
        "key-abandoned",
        "POST",
        "/v1/payment_intents/pi_x/confirm",
        &fixture_hash(0x22),
    )
    .await?;
    assert!(
        matches!(reclaim, vpay_db::IdempotencyClaim::Fresh { .. }),
        "an expired in_flight row must be reclaimable, or the key is locked out permanently: \
         got {reclaim:?}"
    );

    // The row still `in_flight` inside its window is untouched by any of it.
    assert_eq!(
        Idempotency::claim(
            repositories.as_ref(),
            "merchant_a",
            "key-running",
            "POST",
            "/v1/payment_intents",
            &fixture_hash(0x11),
        )
        .await?,
        vpay_db::IdempotencyClaim::InFlight,
        "a claim inside its window is still held; reclaiming it would let two requests run"
    );

    // The reclaimed row describes the new request, and its window restarted.
    let (path, expired): (String, bool) = sqlx::query_as(
        "SELECT request_path, expires_at < now() FROM idempotency_keys \
         WHERE idempotency_key = 'key-abandoned'",
    )
    .fetch_one(&pool)
    .await
    .context("re-reading the reclaimed row must succeed")?;
    assert_eq!(path, "/v1/payment_intents/pi_x/confirm");
    assert!(!expired, "the reclaim must restart the 24-hour window");

    Ok(())
}

/// `release` hands an in-flight key back, and refuses to touch a completed
/// one.
///
/// The first half is what makes a `5xx` retryable under the same key
/// (`vpay_api`'s `PostRequest::finish`): the row has to be *gone*, so the
/// next claim takes the ordinary insert path. The second half is the safety
/// on it — a release that deleted a `complete` row would throw away a
/// response the merchant is entitled to replay, and the retry would
/// re-execute a request that already succeeded. Zero rows deleted is the
/// correct, non-erroring answer there.
#[tokio::test]
async fn release_hands_back_an_in_flight_key_and_never_a_completed_one() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;

    let claim = |key: &'static str| {
        let repositories = Arc::clone(&repositories);
        async move {
            Idempotency::claim(
                repositories.as_ref(),
                "merchant_a",
                key,
                "POST",
                "/v1/payment_intents",
                &fixture_hash(0x33),
            )
            .await
        }
    };

    let failed = fresh_claim_id(&claim("key-failed").await?)?;
    assert_eq!(
        repositories
            .release("merchant_a", "key-failed", failed)
            .await?,
        1,
        "releasing an in-flight key must delete exactly its row"
    );
    let reclaimed = claim("key-failed").await?;
    assert!(
        matches!(reclaimed, vpay_db::IdempotencyClaim::Fresh { .. }),
        "a released key must be claimable again, or the merchant's retry is told `in progress` \
         for 24 hours: got {reclaimed:?}"
    );

    // A key that completed: release must not touch it.
    let done = fresh_claim_id(&claim("key-done").await?)?;
    let body = json!({"id": "pi_stored"});
    repositories
        .store("merchant_a", "key-done", done, verbatim(200, &body, None))
        .await
        .context("storing the response must succeed")?;
    assert_eq!(
        repositories.release("merchant_a", "key-done", done).await?,
        0,
        "a completed key is not in flight and must survive a release"
    );
    match claim("key-done").await? {
        vpay_db::IdempotencyClaim::Replay(record) => {
            assert_eq!(record.response_status, Some(200));
            assert_eq!(record.response_body, Some(body));
        }
        other => panic!("expected the stored response to still replay, got {other:?}"),
    }

    // And a key nobody ever claimed. The id is arbitrary because there is
    // no row for it to match — which is the answer being asserted.
    assert_eq!(
        repositories
            .release("merchant_a", "never-seen", uuid::Uuid::new_v4())
            .await?,
        0
    );

    Ok(())
}

/// The ABA a reclaimable row makes possible, and the `claim_id` that closes
/// it.
///
/// The sequence is the one a stalled request really produces: R1 claims the
/// key, takes longer than the 24-hour window (simulated by back-dating
/// `expires_at`, the same way the reclaim and sweep tests above age a row),
/// R2 reclaims it and starts doing R2's work — and *then* R1 wakes up.
///
/// Identified by `(merchant_id, idempotency_key)` and `state` alone, R1's
/// two closing calls would both hit R2's row: the `release` would delete a
/// live claim, freeing the key for a third request to run concurrently with
/// R2, and the `store` would overwrite it with R1's response, so a merchant
/// polling their key would be handed the answer to a request they had
/// already been told was superseded. Both are asserted here as *no-ops*, and
/// R2's own store is asserted to still succeed afterwards — without that
/// last part this test would also pass if `claim_id` simply broke `store`
/// for everyone.
///
/// Decisive: delete `AND claim_id = $3` from either statement in
/// `vpay_db::idempotency` and exactly one of the two halves fails.
#[tokio::test]
async fn a_reclaimed_key_is_not_writable_by_the_claim_it_replaced() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let r1 = fresh_claim_id(
        &Idempotency::claim(
            repositories.as_ref(),
            "merchant_a",
            "key-aba",
            "POST",
            "/v1/payment_intents",
            &fixture_hash(0x41),
        )
        .await?,
    )?;

    sqlx::query(
        "UPDATE idempotency_keys SET expires_at = now() - INTERVAL '1 hour' \
         WHERE idempotency_key = 'key-aba'",
    )
    .execute(&pool)
    .await
    .context("ageing R1's claim past its window must succeed")?;

    let r2 = fresh_claim_id(
        &Idempotency::claim(
            repositories.as_ref(),
            "merchant_a",
            "key-aba",
            "POST",
            "/v1/payment_intents",
            &fixture_hash(0x42),
        )
        .await?,
    )?;
    assert_ne!(
        r1, r2,
        "a reclaim must mint a new claim id, or the two requests are indistinguishable"
    );

    // R1 wakes up. Its release must not delete R2's claim...
    assert_eq!(
        repositories.release("merchant_a", "key-aba", r1).await?,
        0,
        "a superseded claim must delete nothing; deleting R2's row would let a third request run \
         under this key at the same time as R2"
    );

    // ...and its store must not overwrite R2's row, nor claim to have
    // stored anything.
    assert_eq!(
        repositories
            .store(
                "merchant_a",
                "key-aba",
                r1,
                verbatim(
                    200,
                    &json!({"id": "pi_r1", "note": "R1's answer, under R2's claim"}),
                    None,
                ),
            )
            .await
            .context("a stale store must not be an error")?,
        vpay_db::IdempotencyStoreOutcome::StaleClaim,
        "a superseded claim must be told its claim is stale, never that the write succeeded"
    );

    // R2's row is untouched: still in flight, still R2's, still describing
    // R2's request.
    let (claim_id, state, response): (uuid::Uuid, String, Option<serde_json::Value>) =
        sqlx::query_as(
            "SELECT claim_id, state, response_body FROM idempotency_keys \
             WHERE merchant_id = 'merchant_a' AND idempotency_key = 'key-aba'",
        )
        .fetch_one(&pool)
        .await
        .context("re-reading the reclaimed row must succeed")?;
    assert_eq!(claim_id, r2);
    assert_eq!(state, "in_flight");
    assert_eq!(response, None);

    // And R2 can still complete normally — the guard narrows the write to
    // the live claim, it does not disable it.
    assert_eq!(
        repositories
            .store(
                "merchant_a",
                "key-aba",
                r2,
                verbatim(201, &json!({"id": "pi_r2"}), None),
            )
            .await
            .context("the live claim must still be able to store its response")?,
        vpay_db::IdempotencyStoreOutcome::Stored
    );
    match Idempotency::claim(
        repositories.as_ref(),
        "merchant_a",
        "key-aba",
        "POST",
        "/v1/payment_intents",
        &fixture_hash(0x42),
    )
    .await?
    {
        vpay_db::IdempotencyClaim::Replay(record) => {
            assert_eq!(record.response_status, Some(201));
            assert_eq!(
                record.response_body,
                Some(json!({"id": "pi_r2"})),
                "the replayable answer must be R2's, never R1's"
            );
        }
        other => panic!("R2's completed key must replay R2's response, got {other:?}"),
    }

    Ok(())
}

/// The sweep deletes expired rows and *only* expired rows.
///
/// The half that matters is the second one: a sweep that took the whole
/// table would silently turn every in-flight idempotency guarantee off, and
/// the next retry of a request already running would be told `Fresh`.
#[tokio::test]
async fn sweep_expired_removes_only_the_rows_past_their_window() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    for key in ["key-old", "key-fresh"] {
        fresh_claim_id(
            &Idempotency::claim(
                repositories.as_ref(),
                "merchant_a",
                key,
                "POST",
                "/v1/payment_intents",
                &fixture_hash(0x11),
            )
            .await?,
        )?;
    }

    // Age one row past its 24-hour window. Written directly because
    // `expires_at` has no setter — it is a column default, and nothing in
    // the shipping API may move it.
    sqlx::query(
        "UPDATE idempotency_keys SET expires_at = now() - INTERVAL '1 hour' \
         WHERE idempotency_key = 'key-old'",
    )
    .execute(&pool)
    .await
    .context("ageing the row must succeed")?;

    let swept = repositories
        .sweep_expired()
        .await
        .context("the sweep must succeed")?;
    assert_eq!(swept, 1, "exactly the expired row may be deleted");

    let remaining: Vec<String> =
        sqlx::query_scalar("SELECT idempotency_key FROM idempotency_keys ORDER BY idempotency_key")
            .fetch_all(&pool)
            .await
            .context("listing the surviving keys must succeed")?;
    assert_eq!(remaining, vec!["key-fresh".to_owned()]);

    // A second sweep with nothing expired must delete nothing.
    assert_eq!(repositories.sweep_expired().await?, 0);

    Ok(())
}

/// Cursor paging in both directions over 25 rows, with `has_more` correct
/// on the last page of each — D8's semantics end to end.
///
/// The two properties worth stating: `data` is newest-first *whichever*
/// cursor was used (so `ending_before` scans ascending and is reversed in
/// Rust — drop the reverse and the backward page comes back upside down),
/// and `ending_before` from the newest id of the last forward page returns
/// exactly the page before it, which is what makes "previous page" a real
/// operation rather than an approximation.
#[tokio::test]
async fn list_page_walks_forward_and_backward_over_twenty_five_intents() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    // Inserted oldest-first, so `page_fixture_id(24)` is the newest and every
    // page below is expressed against that order. The ids are computed
    // rather than collected so the expectations below can be written
    // directly, without indexing a Vec (which `clippy::indexing_slicing`
    // denies, tests included).
    for n in 0..25 {
        let row = repositories
            .insert(&fixture_intent(&page_fixture_id(n), "XAF"))
            .await
            .context("inserting a page fixture must succeed")?;
        assert_eq!(row.id, page_fixture_id(n));
    }
    // Another merchant's intents must never appear in any page below.
    let mut other = fixture_intent("pi_other_merchant", "XAF");
    other.merchant_id = "merchant_b".to_owned();
    repositories.insert(&other).await?;

    let ids = |rows: &[vpay_db::PaymentIntentRow]| -> Vec<String> {
        rows.iter().map(|r| r.id.clone()).collect()
    };
    let newest_first = |from: usize, to: usize| -> Vec<String> {
        (from..=to).rev().map(page_fixture_id).collect()
    };

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: None,
    };
    let (first, has_more) =
        PaymentIntents::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(
        ids(&first),
        newest_first(15, 24),
        "the default page is the newest 10"
    );
    assert!(has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: Some(page_fixture_id(15)),
        ending_before: None,
    };
    let (second, has_more) =
        PaymentIntents::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(ids(&second), newest_first(5, 14));
    assert!(has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: Some(page_fixture_id(5)),
        ending_before: None,
    };
    let (third, has_more) =
        PaymentIntents::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(ids(&third), newest_first(0, 4));
    assert!(
        !has_more,
        "the last forward page must report that nothing follows it"
    );

    // Backward from the newest id of the last page: exactly the page before
    // it, still newest-first.
    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: Some(page_fixture_id(4)),
    };
    let (back, has_more) =
        PaymentIntents::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(
        ids(&back),
        ids(&second),
        "ending_before must return the page before, in the same newest-first order the envelope \
         always promises"
    );
    assert!(has_more, "there are still 5 newer intents beyond this page");

    // Backward far enough that fewer than a full page remains: `has_more`
    // must be false, and the short page must still be newest-first.
    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: Some(page_fixture_id(15)),
    };
    let (tail, has_more) =
        PaymentIntents::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(ids(&tail), newest_first(16, 24));
    assert!(
        !has_more,
        "9 rows for a limit of 10 is the end of the range in this direction"
    );

    // An unknown cursor resolves to NULL and yields an empty page — never a
    // silent fallback to the newest rows, and never another merchant's.
    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: Some("pi_does_not_exist".to_owned()),
        ending_before: None,
    };
    let (none, has_more) =
        PaymentIntents::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert!(none.is_empty() && !has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: None,
    };
    let (others, _) = PaymentIntents::list_page(repositories.as_ref(), "merchant_b", &page).await?;
    assert_eq!(
        ids(&others),
        vec!["pi_other_merchant".to_owned()],
        "every page is merchant-scoped in SQL"
    );

    Ok(())
}

/// The `providers` rows that matter to reconciliation, in a stable order —
/// a plain `async fn` rather than a closure so the borrow of `pool` is tied
/// to the call rather than to a captured environment.
async fn provider_snapshot(pool: &PgPool) -> anyhow::Result<Vec<(String, String, bool, bool)>> {
    let rows: Vec<(String, String, bool, bool)> = sqlx::query_as(
        // No `flow::TEXT` cast any more: migration 0032 made `flow` a plain
        // `TEXT` column guarded by `providers_flow_enum_check`, because
        // cratestack's generated row decoders read an enum column with
        // `try_get::<String>()` and a native Postgres enum fails that on
        // every read. The cast was doing real work while `provider_flow`
        // existed; leaving it would now be a no-op that reads as though the
        // column were still an enum.
        "SELECT code, flow, supports_refunds, enabled FROM providers ORDER BY code",
    )
    .fetch_all(pool)
    .await
    .context("reading the providers table must succeed")?;
    Ok(rows)
}

/// Boot step 4 run twice must be a no-op the second time, and a provider
/// code dropped from the seed must be **disabled, not deleted**.
///
/// Deleting would break every historical `charges` row pointing at that
/// rail (and the foreign key would refuse), so "a rail that has ever taken
/// money stays nameable forever" is the invariant this pins. The exponent
/// refusal at the end is the other half: a currency's exponent is not a
/// per-deployment setting, and quietly upserting a new one would
/// reinterpret every amount already stored.
#[tokio::test]
async fn reconcile_is_idempotent_and_disables_a_dropped_provider_code() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let currencies = vec![
        vpay_db::CurrencySeed {
            code: "XAF".to_owned(),
            exponent: 0,
        },
        vpay_db::CurrencySeed {
            code: "EUR".to_owned(),
            exponent: 2,
        },
    ];
    let mtn = vpay_db::ProviderSeed {
        code: "mtn_momo".to_owned(),
        display_name: "MTN MoMo".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: false,
        supports_partial_refunds: false,
        delivers_callbacks: true,
        requires_ip_allowlist: false,
        enabled: true,
    };
    let orange = vpay_db::ProviderSeed {
        code: "orange_money".to_owned(),
        display_name: "Orange Money".to_owned(),
        flow: "redirect".to_owned(),
        supports_refunds: true,
        supports_partial_refunds: true,
        delivers_callbacks: false,
        requires_ip_allowlist: true,
        enabled: true,
    };

    repositories
        .reconcile(&currencies, &[mtn.clone(), orange.clone()])
        .await
        .context("the first reconcile must succeed")?;

    let after_first = provider_snapshot(&pool)
        .await
        .context("reading providers must succeed")?;
    assert_eq!(
        after_first,
        vec![
            ("mtn_momo".to_owned(), "push".to_owned(), false, true),
            ("orange_money".to_owned(), "redirect".to_owned(), true, true),
        ]
    );

    repositories
        .reconcile(&currencies, &[mtn.clone(), orange.clone()])
        .await
        .context("a second, identical reconcile must succeed")?;
    assert_eq!(
        provider_snapshot(&pool)
            .await
            .context("re-reading providers must succeed")?,
        after_first,
        "every replica runs boot step 4, so a repeat must be observably a no-op"
    );
    let currency_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM currencies")
        .fetch_one(&pool)
        .await
        .context("counting currencies must succeed")?;
    assert_eq!(
        currency_rows, 2,
        "a repeat must not duplicate reference data"
    );

    // The rail is removed from the deployment's configuration.
    repositories
        .reconcile(&currencies, std::slice::from_ref(&mtn))
        .await
        .context("reconciling a shortened provider list must succeed")?;
    assert_eq!(
        provider_snapshot(&pool)
            .await
            .context("reading providers must succeed")?,
        vec![
            ("mtn_momo".to_owned(), "push".to_owned(), false, true),
            (
                "orange_money".to_owned(),
                "redirect".to_owned(),
                true,
                false
            ),
        ],
        "a dropped provider code must be disabled and KEPT — deleting it would orphan every \
         charge that ever used it"
    );

    // A currency whose exponent disagrees with the database is refused, and
    // the refusal rolls the whole transaction back.
    let wrong = vec![vpay_db::CurrencySeed {
        code: "XAF".to_owned(),
        exponent: 2,
    }];
    let error = repositories
        .reconcile(&wrong, std::slice::from_ref(&mtn))
        .await
        .expect_err("changing a stored currency exponent must be refused at boot");
    match &error {
        vpay_db::DbError::CurrencyExponentConflict {
            code,
            stored,
            seeded,
        } => {
            assert_eq!(code, "XAF");
            assert_eq!(*stored, 0);
            assert_eq!(*seeded, 2);
        }
        other => panic!("expected a named exponent conflict, got {other:?}"),
    }
    assert_eq!(
        vpay_core::Classify::category(&error).exit_code(),
        78,
        "a misconfigured deployment must exit 78 (fix the deploy), never 69 (wait for Postgres)"
    );
    // `i64`, because migration 0032 widened `currencies.exponent` to
    // `BIGINT`. An `i32` here decodes as "mismatched types; Rust type `i32`
    // (as SQL type `INT4`) is not compatible with SQL type `INT8`" — sqlx
    // refuses the narrowing rather than performing it, which is why this is
    // a compile-and-run change and not a silent one.
    let stored_exponent: i64 =
        sqlx::query_scalar("SELECT exponent FROM currencies WHERE code = 'XAF'")
            .fetch_one(&pool)
            .await
            .context("re-reading the exponent must succeed")?;
    assert_eq!(
        stored_exponent, 0,
        "the refused transaction must have rolled back whole"
    );

    Ok(())
}

/// A currency row this deployment did **not** write is still refused when
/// its exponent disagrees — which is the case the `find_unique(...)
/// .for_update()` read exists for, and the one the statement it replaced
/// could not have been asked.
///
/// `reconcile_is_idempotent_and_disables_a_dropped_provider_code` above
/// reaches the same refusal, but it seeds `XAF` *through `reconcile` itself*
/// first. That leaves one thing unproven: whether the guard reads what is
/// actually in the table, or merely remembers what this process put there.
/// Here the row is inserted by hand — the shape an operator's `psql`, an
/// older release, or a replica that booted with a different configuration
/// leaves behind — and then boot step 4 runs against it.
///
/// Why that distinction is worth a test of its own: since 2026-09-06 the
/// comparison is a separate `SELECT ... FOR UPDATE` rather than the
/// `RETURNING` of a no-op `ON CONFLICT DO UPDATE`, because CrateStack's
/// `upsert` renders `SET exponent = EXCLUDED.exponent` and would have
/// **overwritten** the stored value (pinned by
/// `the_currency_upsert_would_overwrite_a_stored_exponent_on_its_own` in
/// `vpay-db`'s own unit tests). If that read is ever dropped, or if
/// `@@allow("read", auth().isSystem())` leaves `model Currency` — which
/// compiles into the `WHERE` clause and turns "the row is there" into "no
/// row" silently — this test is what fails, and the assertion at the end is
/// what makes it fail for the right reason: the stored exponent is still 0.
#[tokio::test]
async fn a_hand_seeded_currency_exponent_is_read_back_and_refused_not_overwritten()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    // Not through `reconcile`: this is the row somebody else left.
    sqlx::query("INSERT INTO currencies (code, exponent) VALUES ('XAF', 0)")
        .execute(&pool)
        .await
        .context("seeding XAF at exponent 0 by hand must succeed")?;

    let (mtn, _orange) = reconcile_rails();
    let error = repositories
        .reconcile(
            &[vpay_db::CurrencySeed {
                code: "XAF".to_owned(),
                exponent: 2,
            }],
            std::slice::from_ref(&mtn),
        )
        .await
        .expect_err("a deployment that disagrees with the stored exponent must be refused");

    match &error {
        vpay_db::DbError::CurrencyExponentConflict {
            code,
            stored,
            seeded,
        } => {
            assert_eq!(code, "XAF");
            assert_eq!(*stored, 0, "the refusal must name what the DATABASE holds");
            assert_eq!(*seeded, 2, "and what this deployment asked for");
        }
        other => panic!("expected a named exponent conflict, got {other:?}"),
    }
    assert_eq!(
        vpay_core::Classify::category(&error),
        vpay_core::Category::Configuration,
        "the fix is a corrected deployment, never a retry"
    );
    assert_eq!(
        vpay_core::Classify::category(&error).exit_code(),
        78,
        "a misconfigured deployment must exit 78 (fix the deploy), never 69 (wait for Postgres)"
    );

    // The whole transaction rolled back: the exponent is untouched AND the
    // provider the same call would have written is absent. The second half
    // is what says the refusal happened before any other write landed, not
    // merely that this one row survived.
    let stored_exponent: i64 =
        sqlx::query_scalar("SELECT exponent FROM currencies WHERE code = 'XAF'")
            .fetch_one(&pool)
            .await
            .context("re-reading the exponent must succeed")?;
    assert_eq!(
        stored_exponent, 0,
        "the stored exponent must be untouched — every amount already recorded in XAF is a \
         count of minor units at exponent 0"
    );
    let providers_written: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM providers")
        .fetch_one(&pool)
        .await
        .context("counting providers must succeed")?;
    assert_eq!(
        providers_written, 0,
        "the refusal must roll the whole transaction back, not just skip the currency"
    );

    Ok(())
}

/// The currency write goes into **vpay's** transaction, so vpay's rollback
/// takes it back — asserted in the direction that was not covered.
///
/// `config_reconcile`'s module doc leads with "Every statement below runs in
/// one transaction, so a failure part-way through leaves the tables exactly
/// as they were". Since 2026-09-06 half of those statements belong to an
/// external crate, and `run_in_tx` versus `run` is the *only* difference
/// between joining this transaction and quietly opening a private one. A
/// `.run(&ctx)` there would still compile, still return `Ok`, and still
/// write the right row — and the row would survive a rollback that was
/// supposed to erase it.
///
/// `a_hand_seeded_currency_exponent_is_read_back_and_refused_not_overwritten`
/// above proves the other direction: a currency refusal leaves no provider
/// behind. Nothing proved this one.
///
/// What the review of 2026-09-06 measured when it changed that `run_in_tx`
/// to `.run(&ctx)` is worth stating exactly, because it is *not* "the suite
/// stayed green" and it is not a plain rollback failure either:
///
///   * this test fails in **1.2 s**, on the assertion below;
///   * `a_hand_seeded_currency_exponent_is_read_back_and_refused_not_overwritten`
///     still passes — it never reaches the upsert;
///   * `reconcile_is_idempotent_and_disables_a_dropped_provider_code`
///     **hangs forever**. Not fails: hangs. `upsert`'s own conflict probe is
///     `SELECT … FOR UPDATE` (`upsert_sql.rs::select_for_update_by_conflict_target`),
///     so off the transaction it waits on the row lock the transaction
///     itself is holding, and the transaction is waiting on it. nextest
///     reported `SLOW [>480.000s]` and was still reporting it when the run
///     was killed.
///
/// So `run_in_tx` is not only about atomicity here — with `.for_update()`
/// above it, it is what keeps boot from deadlocking against itself. This
/// test exists so that mistake reports as a red assertion naming the cause
/// rather than as a boot that never returns, which is what the same mistake
/// would do in production. See docs/plans/exp17-notes/opus-review.md.
///
/// It is *this* case rather than the idempotence one that stays fast under
/// the mutation because the currency here is an INSERT: the conflict probe
/// finds no row, so it locks nothing and blocks on nothing.
///
/// The failure is arranged so the currency lands *first* and something later
/// in the same transaction fails: seeds are iterated in sorted `code` order
/// with every currency before every provider, and this rail sets
/// `supports_partial_refunds` without `supports_refunds`, which migration
/// 0002's `partial_refunds_imply_refunds` CHECK refuses. So `EUR` is written
/// through CrateStack, then the provider upsert raises `23514`, then `tx`
/// drops. If `EUR` is still there afterwards, the write was never in this
/// transaction at all.
///
/// The provider half has an assertion of its own since 2026-09-06 —
/// `a_provider_written_through_cratestack_is_rolled_back_with_the_rest_of_the_transaction`
/// — because that statement is a CrateStack upsert now too and needs the same
/// question asked of it.
#[tokio::test]
async fn a_currency_written_through_cratestack_is_rolled_back_with_the_rest_of_the_transaction()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let incoherent = vpay_db::ProviderSeed {
        code: "incoherent_rail".to_owned(),
        display_name: "Incoherent Rail".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: false,
        supports_partial_refunds: true,
        delivers_callbacks: false,
        requires_ip_allowlist: false,
        enabled: true,
    };
    let error = repositories
        .reconcile(
            &[vpay_db::CurrencySeed {
                code: "EUR".to_owned(),
                exponent: 2,
            }],
            std::slice::from_ref(&incoherent),
        )
        .await
        .expect_err("a rail that refunds partially but not at all must be refused by the CHECK");

    // Named, so this test cannot pass on some *other* failure that happened
    // to occur before the currency was written — which would make the
    // assertion below vacuous.
    //
    // `Persistence(Check { .. })` rather than the `Query(sqlx_error)` this
    // read until 2026-09-06: the provider pass is a CrateStack upsert now, so
    // the `23514` arrives as a `CratestackError` and
    // `persistence::classify_cratestack` turns it into the twin of what
    // `error::classify_write` produced. Same constraint name, same
    // `Category::Internal`; a different variant, which is exactly the
    // "a caller matching the variant would have silently stopped matching"
    // the module doc warns about, caught here rather than in production.
    let vpay_db::DbError::Persistence(vpay_db::PersistenceError::Check { constraint, .. }) = &error
    else {
        panic!(
            "expected the constraint violation to surface as \
             DbError::Persistence(PersistenceError::Check), got {error:?}"
        );
    };
    assert_eq!(
        constraint, "partial_refunds_imply_refunds",
        "the transaction must have got as far as the provider upsert and failed THERE; if it \
         failed earlier, the currency was never written and this test proves nothing"
    );

    let currencies_written: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM currencies")
        .fetch_one(&pool)
        .await
        .context("counting currencies must succeed")?;
    assert_eq!(
        currencies_written, 0,
        "the CrateStack currency upsert must have been rolled back with everything else. A 1 \
         here means it ran on its own connection instead of joining this transaction — check \
         that `reconcile`'s upsert still says `run_in_tx(&mut tx, &ctx)` and not `run(&ctx)`"
    );

    Ok(())
}

/// Every column of one `providers` row, in declaration order, so an
/// assertion can be about the whole row rather than about the two fields
/// `provider_snapshot` happens to select.
///
/// It exists for `a_rail_the_configuration_disables_is_not_re_enabled_by_reconcile`
/// below, whose whole subject is the five columns migration 0033 made
/// writable: reading only some of them would leave exactly the fields that
/// used to be silently wrong unchecked.
async fn full_provider_row(
    pool: &PgPool,
    code: &str,
) -> anyhow::Result<(String, String, String, bool, bool, bool, bool, bool)> {
    sqlx::query_as(
        "SELECT code, display_name, flow, supports_refunds, supports_partial_refunds, \
         delivers_callbacks, requires_ip_allowlist, enabled FROM providers WHERE code = $1",
    )
    .bind(code)
    .fetch_one(pool)
    .await
    .with_context(|| format!("reading the whole {code} row must succeed"))
}

/// A rail the deployment turns **off** stays off, and every other capability
/// it declares is carried to the stored row — the decisive test for migration
/// 0033 and for the provider pass moving onto CrateStack's `upsert`.
///
/// This is the case that was impossible to pass until 2026-09-06, and the
/// reason is worth stating as a fact about the *previous* code rather than as
/// a description of this one. `cratestack-macros` drops every `@default(...)`
/// field from `Create{Model}Input` **and** from `upsert_update_columns`, and
/// `model Provider` carried a `@default(...)` on all five capability booleans
/// because migration 0002's table did. So a CrateStack upsert would have
/// rendered
///
/// ```text
/// INSERT INTO providers (code, display_name, flow) VALUES ($1, $2, $3)
/// ON CONFLICT (code) DO UPDATE SET display_name = EXCLUDED.display_name, flow = EXCLUDED.flow
/// ```
///
/// and this test would have failed twice over: the first reconcile would have
/// stored `delivers_callbacks = false` where the seed says `true` (the column
/// default winning over the configuration), and the second — the one that
/// matters — would have left `enabled = true` on a rail the deployment had
/// just turned off, because `enabled` is in neither the insert list nor the
/// update list. A rail taking money after an operator disabled it is the
/// worst shape of `AGENTS.md`'s second rule: a plausible-looking success
/// storing the wrong value.
///
/// The third reconcile is not decoration. `enabled = false` is also what the
/// *disable pass* writes for a rail that has left the configuration
/// altogether, so a run that flipped the rail off and then flipped it back on
/// the next boot would be a genuinely different bug with the same first-boot
/// symptom; asserting the row again after an identical repeat is what tells
/// "reconcile wrote what it was told" apart from "reconcile happened to agree
/// once".
#[tokio::test]
async fn a_rail_the_configuration_disables_is_not_re_enabled_by_reconcile() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let currencies = vec![vpay_db::CurrencySeed {
        code: "XAF".to_owned(),
        exponent: 0,
    }];

    // Deliberately not the column defaults: `delivers_callbacks` is the one
    // that disagrees with `DEFAULT FALSE` on the very first insert, so this
    // seed catches the insert half without needing a second reconcile.
    let live = vpay_db::ProviderSeed {
        code: "mtn_momo".to_owned(),
        display_name: "MTN MoMo".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: false,
        supports_partial_refunds: false,
        delivers_callbacks: true,
        requires_ip_allowlist: false,
        enabled: true,
    };
    repositories
        .reconcile(&currencies, std::slice::from_ref(&live))
        .await
        .context("the first reconcile must succeed")?;
    assert_eq!(
        full_provider_row(&pool, "mtn_momo").await?,
        (
            "mtn_momo".to_owned(),
            "MTN MoMo".to_owned(),
            "push".to_owned(),
            false,
            false,
            true,
            false,
            true,
        ),
        "the INSERT branch must store the deployment's capabilities. A `delivers_callbacks` of \
         `false` here is the column default winning over the configuration, which is what a \
         `@default(...)` on `model Provider` used to cause"
    );

    // The deployment turns the rail off and, in the same edit, changes every
    // other capability. Same rail, still configured — so the disable pass
    // (`WHERE code <> ALL($1)`) does not touch it and the UPDATE branch of
    // the upsert is the only thing that can produce the row below.
    let disabled = vpay_db::ProviderSeed {
        code: "mtn_momo".to_owned(),
        display_name: "MTN MoMo (paused)".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: true,
        supports_partial_refunds: true,
        delivers_callbacks: false,
        requires_ip_allowlist: true,
        enabled: false,
    };
    repositories
        .reconcile(&currencies, std::slice::from_ref(&disabled))
        .await
        .context("reconciling a disabled rail must succeed")?;
    let expected = (
        "mtn_momo".to_owned(),
        "MTN MoMo (paused)".to_owned(),
        "push".to_owned(),
        true,
        true,
        false,
        true,
        false,
    );
    assert_eq!(
        full_provider_row(&pool, "mtn_momo").await?,
        expected,
        "a capability change must reach an EXISTING row. `enabled = true` here means the rail \
         the deployment disabled is still open for new charges; any other field wrong means the \
         upsert's `DO UPDATE SET` list lost a column — check `model Provider` in \
         schemas/vpay.cstack for a returned `@default(...)`, and \
         `the_provider_upsert_carries_all_eight_columns`"
    );

    // And a repeat is observably a no-op, so the row above is what reconcile
    // *writes* rather than a state it passes through.
    repositories
        .reconcile(&currencies, std::slice::from_ref(&disabled))
        .await
        .context("a second, identical reconcile must succeed")?;
    assert_eq!(
        full_provider_row(&pool, "mtn_momo").await?,
        expected,
        "every replica runs boot step 4; a disabled rail must not come back on the next one"
    );

    // And the other direction, which is a different claim rather than the
    // same one read backwards. Everything above is satisfied by a `reconcile`
    // that can only ever turn capabilities OFF — the disable pass writes
    // `enabled = false` and four of the five column defaults were `false`, so
    // "the row matches the config" and "the row is the pessimistic value"
    // agree on every assertion so far. Turning the rail back ON, with every
    // other capability flipped back with it, is where they stop agreeing: the
    // only statement that can produce this row is the upsert's `DO UPDATE
    // SET`, and the disable pass (`WHERE code <> ALL($1) AND enabled`) has to
    // leave a configured code alone for it to survive to the commit.
    let restored = vpay_db::ProviderSeed {
        code: "mtn_momo".to_owned(),
        display_name: "MTN MoMo".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: false,
        supports_partial_refunds: false,
        delivers_callbacks: true,
        requires_ip_allowlist: false,
        enabled: true,
    };
    repositories
        .reconcile(&currencies, std::slice::from_ref(&restored))
        .await
        .context("re-enabling a rail must succeed")?;
    assert_eq!(
        full_provider_row(&pool, "mtn_momo").await?,
        (
            "mtn_momo".to_owned(),
            "MTN MoMo".to_owned(),
            "push".to_owned(),
            false,
            false,
            true,
            false,
            true,
        ),
        "an operator who turns a rail back on must get it back. An `enabled` of `false` here \
         means reconcile can disable a rail but not re-enable one — check that the disable pass \
         still excludes configured codes (`WHERE code <> ALL($1)`) and that it still runs AFTER \
         the upserts, not before them"
    );

    Ok(())
}

/// The provider write goes into **vpay's** transaction — the same assertion
/// `a_currency_written_through_cratestack_is_rolled_back_with_the_rest_of_the_transaction`
/// makes for the currency half, made for the half that moved on 2026-09-06.
///
/// `run_in_tx` versus `run` is the only difference between joining this
/// transaction and quietly opening a private one, and a `.run(&ctx)` here
/// would still compile, still return `Ok`, and still write the right row.
/// The row would then survive the rollback that a later failure triggers, and
/// boot step 4 would report a failure having left a rail behind that nothing
/// in this deployment believes it created.
///
/// Arranged so a valid rail lands *first* and an invalid one fails after it:
/// seeds are iterated in sorted `code` order, `alpha_rail` sorts before
/// `zulu_rail`, and `zulu_rail` sets `supports_partial_refunds` without
/// `supports_refunds`, which migration 0002's `partial_refunds_imply_refunds`
/// CHECK refuses. So `alpha_rail` is written through CrateStack, then the
/// second upsert raises `23514`, then `tx` drops. If `alpha_rail` is still
/// there afterwards, the write was never in this transaction at all.
///
/// **Why this fails fast rather than hanging**, which is the property that
/// makes it useful: exp17's review measured that swapping the *currency*
/// upsert to `.run(&ctx)` made `reconcile_is_idempotent_and_disables_a_
/// dropped_provider_code` hang rather than fail — `upsert`'s own conflict
/// probe is `SELECT … FOR UPDATE`, and off the transaction it waits on the
/// row lock `find_unique(...).for_update()` is holding. The provider pass has
/// no such read (see `config_reconcile`'s comment on that loop for why it
/// needs none), so nothing in this transaction holds a `providers` row lock
/// when the mutated call runs, and both rails here are INSERTs whose conflict
/// probe finds and locks nothing. Measured 2026-09-06: under `.run(&ctx)`
/// this test fails on the assertion below in about a second, and no test in
/// the crate hangs.
#[tokio::test]
async fn a_provider_written_through_cratestack_is_rolled_back_with_the_rest_of_the_transaction()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let valid = vpay_db::ProviderSeed {
        code: "alpha_rail".to_owned(),
        display_name: "Alpha Rail".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: true,
        supports_partial_refunds: true,
        delivers_callbacks: true,
        requires_ip_allowlist: false,
        enabled: true,
    };
    let incoherent = vpay_db::ProviderSeed {
        code: "zulu_rail".to_owned(),
        display_name: "Zulu Rail".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: false,
        supports_partial_refunds: true,
        delivers_callbacks: false,
        requires_ip_allowlist: false,
        enabled: true,
    };

    let error = repositories
        .reconcile(&[], &[valid.clone(), incoherent.clone()])
        .await
        .expect_err("a rail that refunds partially but not at all must be refused by the CHECK");

    // Named, so the assertion below cannot be satisfied by a run that failed
    // before `alpha_rail` was ever written.
    let vpay_db::DbError::Persistence(vpay_db::PersistenceError::Check { constraint, .. }) = &error
    else {
        panic!(
            "expected the constraint violation to surface as \
             DbError::Persistence(PersistenceError::Check), got {error:?}"
        );
    };
    assert_eq!(
        constraint, "partial_refunds_imply_refunds",
        "the transaction must have got as far as the SECOND provider upsert and failed there; if \
         it failed earlier, `alpha_rail` was never written and this test proves nothing"
    );

    // The category, pinned because it MOVED when this statement became a
    // CrateStack upsert and nothing said so. `error::classify_write` leaves a
    // `23514` in the unclassified `DbError::Query` bucket -> `Storage` ->
    // exit 69; `persistence::classify_cratestack` gives it
    // `PersistenceError::Check` -> `Internal` -> exit 1. So a boot against an
    // adapter whose declared `Capabilities` are incoherent told a supervisor
    // "wait for Postgres" until 2026-09-06 and pages someone now. Whether
    // `Configuration` (78) would be better still is a maintainer's call
    // (docs/status.md); this assertion is what makes the next move
    // deliberate instead of accidental.
    assert_eq!(
        vpay_core::Classify::category(&error),
        vpay_core::Category::Internal,
        "a CHECK the application was supposed to satisfy is vpay's own bug, not a storage \
         outage. If this is `Storage` again, the provider pass has gone back to raw sqlx"
    );
    assert_eq!(vpay_core::Classify::category(&error).exit_code(), 1);

    let providers_written: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM providers")
        .fetch_one(&pool)
        .await
        .context("counting providers must succeed")?;
    assert_eq!(
        providers_written, 0,
        "the CrateStack provider upsert must have been rolled back with everything else. A 1 \
         here is `alpha_rail`, written on its own connection instead of joining this transaction \
         — check that `reconcile`'s provider upsert still says `run_in_tx(&mut tx, &ctx)` and \
         not `run(&ctx)`"
    );

    Ok(())
}

/// `reconcile` itself refuses a flow label the schema's enum cannot name, and
/// has written nothing when it does — asserted **through the public trait,
/// against a real database**.
///
/// It exists because the no-container
/// `an_unnameable_flow_is_a_deploy_problem_and_never_reaches_a_statement` in
/// `config_reconcile.rs` cannot make this claim: that test constructs
/// `DbError::ProviderFlowUnknown` by hand and asserts how it *classifies*. It
/// never calls `reconcile`, so it stays green whatever `reconcile` does with
/// a bad label.
///
/// **The mutation this exists for, measured on 2026-09-06 before it was
/// written.** Replace `reconcile`'s `.parse().map_err(...)` with
/// `.parse().unwrap_or_default()` — the exact trap the comment above that
/// call warns about, because `cratestack-macros` marks the FIRST variant of
/// every generated enum `#[default]` (`types/enums.rs::variant_tokens`) and
/// the first variant of `ProviderFlow` is `push`. The whole `vpay-db` suite
/// passed under that mutation, 112/112: boot recorded `typo_rail` as a
/// **push rail** and returned `Ok`. That is `AGENTS.md`'s second rule
/// exactly — a plausible-looking success storing the wrong value — and the
/// provider count below is what turns it red.
///
/// The currency count is not decoration either. The parse is inside the
/// provider loop, which runs *after* every currency has been upserted, so
/// `XAF` is written and must then be rolled back with everything else; a
/// non-zero there would be boot step 4 left half-applied by a refusal.
#[tokio::test]
async fn a_flow_label_the_schema_cannot_name_is_refused_by_reconcile_before_any_row_is_written()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let currencies = vec![vpay_db::CurrencySeed {
        code: "XAF".to_owned(),
        exponent: 0,
    }];
    let typo = vpay_db::ProviderSeed {
        code: "typo_rail".to_owned(),
        display_name: "Typo Rail".to_owned(),
        flow: "redirekt".to_owned(),
        supports_refunds: true,
        supports_partial_refunds: false,
        delivers_callbacks: false,
        requires_ip_allowlist: false,
        enabled: true,
    };

    let error = repositories
        .reconcile(&currencies, std::slice::from_ref(&typo))
        .await
        .expect_err("a flow that is neither `push` nor `redirect` must be refused");

    let vpay_db::DbError::ProviderFlowUnknown { code, flow } = &error else {
        panic!(
            "expected DbError::ProviderFlowUnknown, got {error:?}. If this is an `Ok`, \
             `reconcile` swallowed the label — check that the parse is a `map_err` and not \
             `unwrap_or_default()`, whose default is the first variant, `push`"
        );
    };
    assert_eq!(code, "typo_rail");
    assert_eq!(flow, "redirekt");

    // Exit 78 ("fix the deploy"), never 69 ("wait for Postgres"): the
    // database is healthy and no amount of waiting turns `redirekt` into a
    // flow. Both binaries' `exit_code_for` reads exactly this category out of
    // the `anyhow` chain with `find_in_chain::<DbError>`, so pinning the
    // category here pins the code a supervisor sees.
    assert_eq!(
        vpay_core::Classify::category(&error),
        vpay_core::Category::Configuration,
        "a typo in a deployment must not be reported as a storage outage"
    );
    assert_eq!(vpay_core::Classify::category(&error).exit_code(), 78);
    assert_eq!(vpay_core::Classify::retry(&error), vpay_core::Retry::Never);

    let providers_written: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM providers")
        .fetch_one(&pool)
        .await
        .context("counting providers must succeed")?;
    assert_eq!(
        providers_written, 0,
        "a 1 here is `typo_rail` stored with the FIRST `ProviderFlow` variant — `push` — which \
         is precisely what `.unwrap_or_default()` in `reconcile` does, silently and with an `Ok`"
    );
    let currencies_written: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM currencies")
        .fetch_one(&pool)
        .await
        .context("counting currencies must succeed")?;
    assert_eq!(
        currencies_written, 0,
        "the refusal happens inside the transaction the currency pass has already written to, \
         so it has to roll that back as well: boot step 4 is all-or-nothing"
    );

    Ok(())
}

/// The two rails every reconcile test seeds, in the shape `boot_seeds`
/// produces them. A free function rather than a `const` because
/// `ProviderSeed` owns its `String`s.
fn reconcile_rails() -> (vpay_db::ProviderSeed, vpay_db::ProviderSeed) {
    (
        vpay_db::ProviderSeed {
            code: "mtn_momo".to_owned(),
            display_name: "Mtn Momo".to_owned(),
            flow: "push".to_owned(),
            supports_refunds: false,
            supports_partial_refunds: false,
            delivers_callbacks: true,
            requires_ip_allowlist: false,
            enabled: true,
        },
        vpay_db::ProviderSeed {
            code: "orange_money".to_owned(),
            display_name: "Orange Money".to_owned(),
            flow: "redirect".to_owned(),
            supports_refunds: true,
            supports_partial_refunds: true,
            delivers_callbacks: false,
            requires_ip_allowlist: true,
            enabled: true,
        },
    )
}

/// `reconcile` reads the stored exponent **under a row lock**, so a writer
/// that is not another `reconcile` cannot slip a change in between the read
/// and the upsert.
///
/// **This is the test that fails if `.for_update()` is removed from the
/// currency read**, and it is deliberately not
/// `reconcile_waits_for_the_boot_lock_and_proceeds_once_it_is_released`
/// below. That one passes with or without the row lock — measured on
/// 2026-09-06, and recorded in `docs/plans/exp17-notes/opus.md` — because the
/// advisory lock is what serialises boot against boot. So does every other
/// test in this file: the whole suite was green with `.for_update()` deleted
/// until this case was written. Two guards, two tests, and neither covers the
/// other's.
///
/// The interleaving is deterministic rather than raced, which is what makes
/// this a test rather than a flake:
///
/// 1. `XAF` is seeded at exponent 0 by hand.
/// 2. A transaction this test controls issues `UPDATE ... SET exponent = 3`
///    and does **not** commit. It now holds the row's write lock, and the
///    value 3 is invisible to every other snapshot.
/// 3. `reconcile` starts with a seed of `XAF` at exponent 0 — a seed that
///    *agrees* with what is committed and *disagrees* with what is about to
///    be. It takes the advisory lock (free), then blocks on the row.
/// 4. The blocker commits. The read unblocks and sees 3.
///
/// With `.for_update()` the read is what blocked, so it returns the
/// *post-commit* 3 and boot refuses: `CurrencyExponentConflict { stored: 3,
/// seeded: 0 }`. Without it the plain `SELECT` would have returned the
/// pre-commit 0 immediately, the comparison would have passed, and the
/// upsert — whose own internal probe blocks on the same row — would then have
/// written `exponent = 0` over the committed 3, silently. That is the race
/// the row lock closes, and the assertion on the stored value at the end is
/// what distinguishes the two outcomes rather than merely observing that
/// something was refused.
#[tokio::test]
async fn reconcile_reads_the_exponent_under_a_row_lock_and_cannot_clobber_a_concurrent_writer()
-> anyhow::Result<()> {
    use std::time::Duration;

    let (_container, repositories, pool) = migrated_postgres().await?;
    let (mtn, _orange) = reconcile_rails();

    sqlx::query("INSERT INTO currencies (code, exponent) VALUES ('XAF', 0)")
        .execute(&pool)
        .await
        .context("seeding XAF at exponent 0 must succeed")?;

    // A writer that is not a `reconcile`, so the advisory lock does not bind
    // it: an operator's `psql`, a data fix, a future admin surface.
    let mut blocker = pool
        .begin()
        .await
        .context("the blocker transaction begins")?;
    sqlx::query("UPDATE currencies SET exponent = 3 WHERE code = 'XAF'")
        .execute(&mut *blocker)
        .await
        .context("the uncommitted competing update must succeed")?;

    let mut reconciling = tokio::spawn({
        let repositories = Arc::clone(&repositories);
        let providers = vec![mtn.clone()];
        let currencies = vec![vpay_db::CurrencySeed {
            code: "XAF".to_owned(),
            exponent: 0,
        }];
        async move { repositories.reconcile(&currencies, &providers).await }
    });

    // It must not get past the currency row while the write lock is held.
    // Same window and same reasoning as the boot-lock test below.
    let finished_while_locked = tokio::time::timeout(Duration::from_secs(3), &mut reconciling)
        .await
        .is_ok();
    assert!(
        !finished_while_locked,
        "reconcile finished while another transaction held the `currencies` row's write lock; \
         it cannot have read the row under `FOR UPDATE`"
    );

    blocker
        .commit()
        .await
        .context("releasing the row lock must succeed")?;

    let outcome = reconciling
        .await
        .context("the reconcile task must not panic")?;
    let error = outcome.expect_err(
        "the read must see the committed 3 and refuse a seed of 0. If this returned `Ok`, the \
         read did not block on the row and boot has just overwritten another writer's value",
    );
    match &error {
        vpay_db::DbError::CurrencyExponentConflict {
            code,
            stored,
            seeded,
        } => {
            assert_eq!(code, "XAF");
            assert_eq!(
                *stored, 3,
                "the refusal must name the value the OTHER writer committed, which is only \
                 visible to a read that waited for it"
            );
            assert_eq!(*seeded, 0);
        }
        other => panic!("expected a named exponent conflict, got {other:?}"),
    }

    let stored_exponent: i64 =
        sqlx::query_scalar("SELECT exponent FROM currencies WHERE code = 'XAF'")
            .fetch_one(&pool)
            .await
            .context("re-reading the exponent must succeed")?;
    assert_eq!(
        stored_exponent, 3,
        "the other writer's value must survive. A 0 here is the exact silent clobber this row \
         lock exists to prevent: boot read a stale 0, agreed with itself, and wrote it back over \
         a committed 3"
    );

    Ok(())
}

/// `reconcile` takes `lock_keys::CONFIG_RECONCILE` before it touches a row,
/// and does not proceed while someone else holds it.
///
/// **This is the test that fails if the `pg_advisory_xact_lock` is removed
/// from `reconcile`.** Everything else about boot step 4 — idempotence, the
/// disable pass, the exponent refusal — passes with or without the lock,
/// because none of those observe another writer. Here the other writer is
/// this test: it holds the lock on its own transaction and asserts that a
/// `reconcile` started underneath it makes no progress at all, then that the
/// same call completes once the lock is released. Without the lock the first
/// assertion fails immediately (the reconcile finishes while the lock is
/// held), which is exactly the concurrency this is meant to pin.
///
/// The `pool` carries ten connections (`vpay_db::connect`), so holding one
/// for the blocker leaves the spawned reconcile a connection of its own —
/// what it waits on is the lock, not the pool.
#[tokio::test]
async fn reconcile_waits_for_the_boot_lock_and_proceeds_once_it_is_released() -> anyhow::Result<()>
{
    use std::time::Duration;

    let (_container, repositories, pool) = migrated_postgres().await?;
    let (mtn, orange) = reconcile_rails();
    let currencies = vec![vpay_db::CurrencySeed {
        code: "XAF".to_owned(),
        exponent: 0,
    }];

    // A competing boot step 4, stopped at its first statement: the lock is
    // taken on a transaction this test controls the lifetime of.
    let mut blocker = pool
        .begin()
        .await
        .context("the blocker transaction begins")?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(vpay_db::lock_keys::CONFIG_RECONCILE)
        .execute(&mut *blocker)
        .await
        .context("taking the reconcile lock must succeed")?;

    let mut reconciling = tokio::spawn({
        let repositories = Arc::clone(&repositories);
        let providers = vec![mtn.clone(), orange.clone()];
        let currencies = currencies.clone();
        async move { repositories.reconcile(&currencies, &providers).await }
    });

    // Long enough that a reconcile which did not wait would have finished
    // several times over (the whole transaction is four statements against
    // a local container), short enough not to dominate the suite. `&mut` on
    // the handle so the same task can be awaited again after the release.
    let finished_while_locked = tokio::time::timeout(Duration::from_secs(3), &mut reconciling)
        .await
        .is_ok();
    assert!(
        !finished_while_locked,
        "reconcile completed while another transaction held \
         lock_keys::CONFIG_RECONCILE — boot step 4 is not taking the advisory lock, and two \
         replicas booting together can interleave their upserts"
    );

    // Nothing was written, either: the lock is taken *before* the first
    // upsert, not after it.
    let providers_seen: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM providers")
        .fetch_one(&pool)
        .await
        .context("counting providers must succeed")?;
    assert_eq!(
        providers_seen, 0,
        "the lock must be the transaction's FIRST statement; rows appeared while it was held"
    );

    // Release it, and the blocked reconcile proceeds.
    blocker
        .rollback()
        .await
        .context("releasing the lock must succeed")?;
    tokio::time::timeout(Duration::from_secs(30), reconciling)
        .await
        .context("reconcile must proceed once the lock is released")?
        .context("the reconcile task must not panic")?
        .context("the reconcile itself must succeed")?;

    assert_eq!(
        provider_snapshot(&pool)
            .await
            .context("reading providers must succeed")?,
        vec![
            ("mtn_momo".to_owned(), "push".to_owned(), false, true),
            ("orange_money".to_owned(), "redirect".to_owned(), true, true),
        ],
        "the reconcile that waited must have done its whole job afterwards"
    );

    Ok(())
}

/// A `reconcile` that waited for `lock_keys::CONFIG_RECONCILE` converges on
/// **its own** configuration over the row the holder committed while it
/// waited — on all eight columns.
///
/// This is the question the absent `find_unique(...).for_update()` on the
/// provider pass raises, asked as an assertion rather than answered in a
/// comment. The currency pass reads under a row lock because it has to
/// *compare* before it writes; the provider pass has nothing to compare, so
/// the only thing standing between two boots of different configurations is
/// the advisory lock and the conflict probe `upsert` takes for itself
/// (`upsert_exec.rs::run_upsert_in_tx` → `select_for_update_by_conflict_
/// target` on `tx`). `reconcile_waits_for_the_boot_lock_and_proceeds_once_it_
/// is_released` above proves the waiting half but releases the lock by
/// **rollback**, so it never asks what the waiter does with state that
/// actually landed.
///
/// The blocker here is deliberately *not* another `reconcile`: it is a plain
/// writer holding the same advisory lock, which is the case the module
/// comment describes the currency row lock as binding. What this proves is
/// that the provider pass needs no such lock — the row it finds is the
/// committed one, the upsert takes its UPDATE branch, and the eight columns
/// that come out are the waiter's configuration and not a mixture of the two.
///
/// **The mutation it kills, measured 2026-09-06.** Add `SET TRANSACTION
/// ISOLATION LEVEL REPEATABLE READ` after `reconcile`'s `pool.begin()` — a
/// plausible "make boot safer" edit. This test then FAILS in 4.2 s with
/// `could not serialize access due to concurrent update` (`40001`), because
/// the transaction's snapshot is taken when the `pg_advisory_xact_lock`
/// statement *starts*, which is before the holder commits, so the upsert's
/// conflict probe cannot see the row and the INSERT collides with it. Every
/// other reconcile case passes under that mutation, including
/// `reconcile_waits_for_the_boot_lock_and_proceeds_once_it_is_released` and
/// `two_concurrent_reconciles_with_the_seeds_in_opposite_orders_both_succeed_and_converge`.
/// So boot step 4 depends on **READ COMMITTED**, and this is the only test
/// that says so.
///
/// If this ever goes red on the `enabled` column alone, suspect the disable
/// pass; if it goes red as a *mixture* of the two configurations, the
/// `DO UPDATE SET` list has lost a column and
/// `the_provider_upsert_carries_all_eight_columns` is the faster witness.
#[tokio::test]
async fn a_reconcile_that_waited_for_the_boot_lock_overwrites_what_the_holder_committed()
-> anyhow::Result<()> {
    use std::time::Duration;

    let (_container, repositories, pool) = migrated_postgres().await?;
    let currencies = vec![vpay_db::CurrencySeed {
        code: "XAF".to_owned(),
        exponent: 0,
    }];

    // The holder: the reconcile lock plus a row of its own, uncommitted.
    let mut blocker = pool
        .begin()
        .await
        .context("the blocker transaction begins")?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(vpay_db::lock_keys::CONFIG_RECONCILE)
        .execute(&mut *blocker)
        .await
        .context("taking the reconcile lock must succeed")?;
    sqlx::query(
        "INSERT INTO providers \
            (code, display_name, flow, supports_refunds, supports_partial_refunds, \
             delivers_callbacks, requires_ip_allowlist, enabled) \
         VALUES ('mtn_momo', 'Stale Name', 'redirect', true, true, true, true, true)",
    )
    .execute(&mut *blocker)
    .await
    .context("the blocker's own write must succeed")?;

    // The waiter, whose configuration disagrees with the holder's row on
    // every one of the eight columns except the primary key.
    let seed = vpay_db::ProviderSeed {
        code: "mtn_momo".to_owned(),
        display_name: "MTN MoMo".to_owned(),
        flow: "push".to_owned(),
        supports_refunds: false,
        supports_partial_refunds: false,
        delivers_callbacks: false,
        requires_ip_allowlist: false,
        enabled: false,
    };
    let mut reconciling = tokio::spawn({
        let repositories = Arc::clone(&repositories);
        let currencies = currencies.clone();
        let providers = vec![seed.clone()];
        async move { repositories.reconcile(&currencies, &providers).await }
    });

    let finished_while_locked = tokio::time::timeout(Duration::from_secs(3), &mut reconciling)
        .await
        .is_ok();
    assert!(
        !finished_while_locked,
        "reconcile completed while another writer held lock_keys::CONFIG_RECONCILE"
    );

    // Release by COMMIT, not rollback: the waiter must now meet a row that
    // exists.
    blocker
        .commit()
        .await
        .context("committing the blocker must succeed")?;
    tokio::time::timeout(Duration::from_secs(30), reconciling)
        .await
        .context("reconcile must proceed once the lock is released")?
        .context("the reconcile task must not panic")?
        .context("the reconcile itself must succeed against a row that now exists")?;

    assert_eq!(
        full_provider_row(&pool, "mtn_momo").await?,
        (
            "mtn_momo".to_owned(),
            "MTN MoMo".to_owned(),
            "push".to_owned(),
            false,
            false,
            false,
            false,
            false,
        ),
        "the reconcile that waited must have overwritten every column of the committed row with \
         its own configuration. Any value from the blocker's row surviving here is the provider \
         pass reading, or writing, something other than what this deployment configured"
    );

    Ok(())
}

/// Two boot step 4s running at once, with the rails listed in **opposite**
/// orders, both succeed and leave the same rows.
///
/// The order is the point. Two deployments of the same config with the
/// `providers:` list formatted differently — or a rollout where the YAML was
/// reordered — take the same `providers` row locks in opposite orders, which
/// is the shape Postgres resolves by aborting one transaction with `40P01`
/// and the binary turns into a failed boot. `reconcile` closes it twice
/// over: it sorts its seeds by `code`, and it serialises on
/// `lock_keys::CONFIG_RECONCILE`. Both are load-bearing and neither is
/// sufficient alone — see that constant's doc comment.
#[tokio::test]
async fn two_concurrent_reconciles_with_the_seeds_in_opposite_orders_both_succeed_and_converge()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let (mtn, orange) = reconcile_rails();

    // Also in opposite orders, and with a currency each list mentions, so
    // the `currencies` upserts race the same way the `providers` ones do.
    let forward_currencies = vec![
        vpay_db::CurrencySeed {
            code: "EUR".to_owned(),
            exponent: 2,
        },
        vpay_db::CurrencySeed {
            code: "XAF".to_owned(),
            exponent: 0,
        },
    ];
    let mut reverse_currencies = forward_currencies.clone();
    reverse_currencies.reverse();

    let forward = vec![mtn.clone(), orange.clone()];
    let reverse = vec![orange.clone(), mtn.clone()];

    let (left, right) = tokio::join!(
        repositories.reconcile(&forward_currencies, &forward),
        repositories.reconcile(&reverse_currencies, &reverse),
    );
    left.context("the forward-ordered reconcile must succeed")?;
    right.context("the reverse-ordered reconcile must succeed")?;

    assert_eq!(
        provider_snapshot(&pool)
            .await
            .context("reading providers must succeed")?,
        vec![
            ("mtn_momo".to_owned(), "push".to_owned(), false, true),
            ("orange_money".to_owned(), "redirect".to_owned(), true, true),
        ],
        "the two orders must converge on identical rows"
    );
    let currency_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM currencies")
        .fetch_one(&pool)
        .await
        .context("counting currencies must succeed")?;
    assert_eq!(
        currency_rows, 2,
        "two concurrent reconciles must not duplicate reference data"
    );

    Ok(())
}

/// The write-before-network trail: an attempt is recorded *pending*, and an
/// attempt that never got an HTTP status stays `status_code IS NULL` /
/// `responded_at IS NULL` — which is exactly the row the documented `501`
/// from a not-implemented `submit` leaves behind on purpose.
///
/// The `response_is_paired` CHECK is exercised directly at the end. It is
/// what makes "unanswered attempt" a trustworthy query: a row carrying a
/// `responded_at` but no status would look answered to a human and be
/// invisible to the sweep that is supposed to find it.
#[tokio::test]
async fn provider_requests_record_attempts_and_keep_status_and_responded_at_in_step()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_attempts", "XAF"))
        .await?;
    let charge = one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_attempts", "pi_attempts"),
    )
    .await
    .context("opening the charge must succeed")?;

    let first = repositories
        .insert_pending(
            &charge.id,
            "mtn_momo",
            "submit",
            charge.provider_reference_id,
            1,
        )
        .await
        .context("recording the pending attempt must succeed")?;

    let pending: (Option<i32>, Option<time::OffsetDateTime>, Option<String>) = sqlx::query_as(
        "SELECT status_code, responded_at, error_kind FROM provider_requests WHERE id = $1",
    )
    .bind(first)
    .fetch_one(&pool)
    .await
    .context("reading the pending attempt must succeed")?;
    assert_eq!(
        pending,
        (None, None, None),
        "the row is written before the call, so it starts unanswered"
    );

    // The not-implemented adapter: a failure with no HTTP status at all.
    repositories
        .record_response(first, None, Some("not_implemented"))
        .await
        .context("recording a status-less failure must succeed")?;
    let after: (Option<i32>, Option<time::OffsetDateTime>, Option<String>) = sqlx::query_as(
        "SELECT status_code, responded_at, error_kind FROM provider_requests WHERE id = $1",
    )
    .bind(first)
    .fetch_one(&pool)
    .await
    .context("re-reading the attempt must succeed")?;
    assert_eq!(
        (after.0, after.1),
        (None, None),
        "an attempt that got no HTTP status did not receive a response, and must not be stamped \
         as though it had — that is the row a recovery sweep looks for"
    );
    assert_eq!(after.2.as_deref(), Some("not_implemented"));

    // A second attempt for the same charge: this table is one row per
    // attempt, never one per charge.
    let second = repositories
        .insert_pending(
            &charge.id,
            "mtn_momo",
            "query_status",
            charge.provider_reference_id,
            2,
        )
        .await
        .context("a second attempt for the same charge must be accepted")?;
    assert_ne!(first, second);

    repositories
        .record_response(second, Some(200), None)
        .await
        .context("recording a real response must succeed")?;
    let answered: (Option<i32>, Option<time::OffsetDateTime>) =
        sqlx::query_as("SELECT status_code, responded_at FROM provider_requests WHERE id = $1")
            .bind(second)
            .fetch_one(&pool)
            .await
            .context("reading the answered attempt must succeed")?;
    assert_eq!(answered.0, Some(200));
    assert!(
        answered.1.is_some(),
        "an attempt with a status must carry the instant it was answered"
    );

    // Recording against an id that does not exist is vpay's invariant
    // breaking, not a merchant's mistake.
    let missing = repositories
        .record_response(9_999_999, Some(200), None)
        .await
        .expect_err("completing an attempt that was never opened must be refused");
    assert_eq!(
        vpay_core::Classify::category(&missing),
        vpay_core::Category::Internal
    );

    // And the database itself refuses to let the two facts drift apart —
    // proven by writing what the repository refuses to write.
    let violation = sqlx::query(
        "UPDATE provider_requests SET responded_at = now() WHERE id = $1 AND status_code IS NULL",
    )
    .bind(first)
    .execute(&pool)
    .await
    .expect_err("a responded_at with no status_code must be rejected by response_is_paired");
    assert_eq!(
        violation
            .as_database_error()
            .and_then(|e| e.constraint())
            .unwrap_or_default(),
        "response_is_paired"
    );

    Ok(())
}

/// A rail's answer that the caller refused is stored as **answered, with its
/// reason**: the sentinel and an `error_kind` in one row.
///
/// The sentinel-with-no-`error_kind` and `NULL`-with-`error_kind` rows are
/// proven by the test above. This is the third combination, and it is the one
/// `vpay_worker` writes for a status read the adapter answered but refused
/// (Notch Pay's `complete` with a short `amounts.total`, RFC-0012 step 5):
/// before it, that read was `NULL` / `NULL` / `provider_error`, i.e. "no
/// answer". Read back with a plain `SELECT` rather than through the repository,
/// so what is asserted is what the table holds and not that a write and a read
/// agree.
#[tokio::test]
async fn an_answer_the_caller_refused_is_stored_as_answered_and_keeps_its_reason()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_refused_read", "XAF"))
        .await?;
    let charge = one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_refused_read", "pi_refused_read"),
    )
    .await
    .context("opening the charge must succeed")?;

    let read = repositories
        .insert_pending(
            &charge.id,
            "mtn_momo",
            "query_status",
            charge.provider_reference_id,
            1,
        )
        .await
        .context("recording the pending read must succeed")?;
    repositories
        .record_response(
            read,
            Some(vpay_db::provider_requests::STATUS_CODE_NOT_CARRIED_BY_THE_PORT),
            Some("provider_error"),
        )
        .await
        .context("recording a refused answer must succeed")?;

    let stored: (Option<i32>, Option<time::OffsetDateTime>, Option<String>) = sqlx::query_as(
        "SELECT status_code, responded_at, error_kind FROM provider_requests WHERE id = $1",
    )
    .bind(read)
    .fetch_one(&pool)
    .await
    .context("reading the refused read back must succeed")?;
    assert_eq!(
        stored.0,
        Some(0),
        "the rail answered, and the port carries no HTTP status for it"
    );
    assert!(
        stored.1.is_some(),
        "an answered attempt carries the instant it was answered; `response_is_paired` \
         would have refused the write otherwise"
    );
    assert_eq!(
        stored.2.as_deref(),
        Some("provider_error"),
        "the reason the caller refused the answer is what tells this row from an accepted one"
    );

    Ok(())
}

/// A resubmit that answers with nothing must not erase the rail key material
/// an earlier answer left.
///
/// `charges.provider_ref_extra` is `vpay_provider::RefExtra` — on a redirect
/// rail the `pay_token` in it is the only thing that can ever query the
/// charge again (`docs/flows/crash-safety.md`). `vpay_worker`'s
/// `resubmit_charge` calls `mark_submitted` with whatever the *second* submit
/// answered, and a push rail answers with an empty map; assigning that map
/// would replace key material with `{}` and leave a charge nobody can ask
/// about. So the write is a merge.
///
/// Driven through `mark_submitted` twice against two different charges rather
/// than one, because the state guard (`submitting`) means one charge can only
/// take that write once — which is also why this is defence against the next
/// caller rather than a bug that is reachable today.
#[tokio::test]
async fn mark_submitted_merges_ref_extra_and_never_erases_it() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    repositories
        .insert(&fixture_intent("pi_merge", "XAF"))
        .await?;

    // A charge that already holds a rail's key material when the write lands
    // — the shape a callback repair, or a second attempt on a redirect rail,
    // would present.
    let mut with_token = fixture_charge("ch_merge", "pi_merge");
    with_token.provider_ref_extra = Some(json!({ "pay_token": "tok_abc" }));
    one_tx::insert_for_intent(repositories.as_ref(), &with_token)
        .await
        .context("opening the charge must succeed")?;

    // The empty answer a push rail gives a resubmit.
    let merged = one_tx::mark_submitted(
        repositories.as_ref(),
        "ch_merge",
        "submitted",
        Some(&json!({})),
        None,
    )
    .await
    .context("recording the resubmit's answer must succeed")?;
    assert_eq!(
        merged.provider_ref_extra,
        Some(json!({ "pay_token": "tok_abc" })),
        "an empty answer erased the rail key material; that charge can never be queried \
         again"
    );

    // A `None` argument — "the answer carried nothing at all" — is also not
    // an erasure.
    let mut none_arg = fixture_charge("ch_merge_none", "pi_merge_none");
    none_arg.provider_ref_extra = Some(json!({ "pay_token": "tok_xyz" }));
    repositories
        .insert(&fixture_intent("pi_merge_none", "XAF"))
        .await?;
    let untouched = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert_for_intent(&none_arg)
                    .await
                    .context("opening the charge must succeed")?;
                let untouched = tx
                    .mark_submitted("ch_merge_none", "submitted", None, None)
                    .await
                    .context("recording an answer with no key material must succeed")?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(untouched))
            })
        })
        .await?
        .into_inner();
    assert_eq!(
        untouched.provider_ref_extra,
        Some(json!({ "pay_token": "tok_xyz" })),
        "a NULL argument must leave the column alone rather than nulling it"
    );

    // And a real answer still wins, per key: this is a merge, not a refusal
    // to write.
    let mut fresh = fixture_charge("ch_merge_new", "pi_merge_new");
    fresh.provider_ref_extra = Some(json!({ "pay_token": "tok_old", "keep": "me" }));
    repositories
        .insert(&fixture_intent("pi_merge_new", "XAF"))
        .await?;
    let replaced = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert_for_intent(&fresh)
                    .await
                    .context("opening the charge must succeed")?;
                let replaced = tx
                    .mark_submitted(
                        "ch_merge_new",
                        "submitted",
                        Some(&json!({ "pay_token": "tok_new" })),
                        None,
                    )
                    .await
                    .context("recording a fresh token must succeed")?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(replaced))
            })
        })
        .await?
        .into_inner();
    assert_eq!(
        replaced.provider_ref_extra,
        Some(json!({ "pay_token": "tok_new", "keep": "me" })),
        "the rail's newer value must win for the keys it names, and only those"
    );

    Ok(())
}

/// A second answer that carries no URL must not blank the one a payer is
/// standing on.
///
/// `charges.redirect_url` is what `GET /v1/payment_intents/{id}` renders as
/// `next_action` (`vpay_api::v1::payment_intents`), and on a redirect rail the
/// payer is handed it strictly *after* it is committed
/// (`docs/flows/crash-safety.md`). Assigning `$4` blindly would let a
/// resubmit whose answer had no URL leave an intent in `requires_action` with
/// nothing to act on — the charge still live, the address gone. So the write
/// is `COALESCE($4, redirect_url)`: `NULL` means "this answer carried no
/// URL", never "there is no URL".
///
/// Same shape as [`mark_submitted_merges_ref_extra_and_never_erases_it`], and
/// for the same reason it uses a charge per claim: the `submitting` guard
/// means one charge can only take this write once.
#[tokio::test]
async fn mark_submitted_never_erases_the_redirect_url() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    // A charge that already carries the rail's URL when a second answer
    // lands — the shape a resubmit on a redirect rail would present.
    repositories
        .insert(&fixture_intent("pi_url_keep", "XAF"))
        .await?;
    let mut holding_url = fixture_charge("ch_url_keep", "pi_url_keep");
    holding_url.redirect_url = Some("https://pay.example/abc".to_owned());
    let kept = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert_for_intent(&holding_url)
                    .await
                    .context("opening the charge must succeed")?;
                let kept = tx
                    .mark_submitted("ch_url_keep", "submitted", None, None)
                    .await
                    .context("recording an answer with no URL must succeed")?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(kept))
            })
        })
        .await?
        .into_inner();
    assert_eq!(
        kept.redirect_url.as_deref(),
        Some("https://pay.example/abc"),
        "a NULL argument erased the only address the payer can pay at; the intent would          read `requires_action` with no next_action"
    );

    // A real answer still wins: this is a merge, not a refusal to write.
    repositories
        .insert(&fixture_intent("pi_url_new", "XAF"))
        .await?;
    let mut replacing = fixture_charge("ch_url_new", "pi_url_new");
    replacing.redirect_url = Some("https://pay.example/old".to_owned());
    let replaced = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert_for_intent(&replacing)
                    .await
                    .context("opening the charge must succeed")?;
                let replaced = tx
                    .mark_submitted(
                        "ch_url_new",
                        "submitted",
                        None,
                        Some("https://pay.example/new"),
                    )
                    .await
                    .context("recording a fresh URL must succeed")?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(replaced))
            })
        })
        .await?
        .into_inner();
    assert_eq!(
        replaced.redirect_url.as_deref(),
        Some("https://pay.example/new"),
        "the rail's newer URL must win; COALESCE must not become a refusal to update"
    );

    // And the ordinary push-rail confirm: nothing stored, nothing answered,
    // nothing written.
    repositories
        .insert(&fixture_intent("pi_url_none", "XAF"))
        .await?;
    let still_none = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.insert_for_intent(&fixture_charge("ch_url_none", "pi_url_none"))
                    .await
                    .context("opening the charge must succeed")?;
                let still_none = tx
                    .mark_submitted("ch_url_none", "submitted", None, None)
                    .await
                    .context("recording a push rail's answer must succeed")?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(still_none))
            })
        })
        .await?
        .into_inner();
    assert_eq!(
        still_none.redirect_url, None,
        "a push rail has no URL and must not acquire one"
    );

    Ok(())
}

/// The write a rail's acceptance produces, and the guard that makes it a
/// state machine rather than a hope.
///
/// Three claims, and the third is the one worth the container: a
/// `mark_submitted` against a charge that is *no longer* `submitting`
/// matches nothing and says so, instead of dragging a settled charge back
/// into a live state. That is the collision a recovery pass (Step 4) will
/// actually create — it and a slow confirm can both hold the same charge —
/// and a blind `UPDATE … WHERE id = $1` would lose it silently.
#[tokio::test]
async fn a_submitted_charge_records_the_rails_material_and_only_from_submitting()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_submitted", "XAF"))
        .await?;
    let mut new = fixture_charge("ch_submitted", "pi_submitted");
    // The merchant's own return destination, written before the rail is
    // called (migration 0019).
    new.return_url = Some("https://shop.example/order/1234/return".to_owned());
    let charge = one_tx::insert_for_intent(repositories.as_ref(), &new)
        .await
        .context("opening the charge must succeed")?;
    assert_eq!(
        charge.return_url.as_deref(),
        Some("https://shop.example/order/1234/return"),
        "the return_url is durable before anything is submitted"
    );
    assert_eq!(charge.redirect_url, None, "no rail has answered yet");

    let ref_extra = json!({ "pay_token": "tok_abc" });
    let submitted = one_tx::mark_submitted(
        repositories.as_ref(),
        &charge.id,
        "submitted",
        Some(&ref_extra),
        Some("https://webpayment.example/pay/tok_abc"),
    )
    .await
    .context("recording the rail's answer must succeed")?;

    assert_eq!(submitted.state, "submitted");
    assert_eq!(submitted.provider_ref_extra, Some(ref_extra));
    assert_eq!(
        submitted.redirect_url.as_deref(),
        Some("https://webpayment.example/pay/tok_abc")
    );
    assert_eq!(
        submitted.return_url, charge.return_url,
        "a rail's answer must not touch the merchant's return_url"
    );
    assert!(
        submitted.updated_at >= charge.updated_at,
        "the row records that it moved"
    );

    // Second time round the charge is no longer `submitting`, and the guard
    // is in the statement.
    let refused = one_tx::mark_submitted(
        repositories.as_ref(),
        &charge.id,
        "submitted",
        Some(&json!({ "pay_token": "tok_second" })),
        Some("https://webpayment.example/pay/tok_second"),
    )
    .await;
    assert!(
        matches!(
            refused,
            Err(vpay_db::DbError::WriteMatchedNoRow {
                table: "charges",
                ..
            })
        ),
        "a charge that has left `submitting` must not be moved back into it, and the refusal \
         must name itself: got {refused:?}"
    );

    let unchanged: (String, Option<String>) =
        sqlx::query_as("SELECT state::TEXT, redirect_url FROM charges WHERE id = $1")
            .bind(&charge.id)
            .fetch_one(&pool)
            .await
            .context("re-reading the charge must succeed")?;
    assert_eq!(
        unchanged.1.as_deref(),
        Some("https://webpayment.example/pay/tok_abc"),
        "the refused write changed nothing"
    );

    Ok(())
}

/// A decline at submit, as both rows record it: the charge is terminal and
/// carries the taxonomy plus the rail's own words, and the intent keeps the
/// status it never left while gaining `last_payment_error`.
///
/// `docs/flows/payment-lifecycle.md` has no `failed` intent status, so the
/// pair below *is* what "the payment failed" means to a merchant — which is
/// why the `lpe_paired` CHECK and the `failure_code` enum are both exercised
/// here rather than assumed.
#[tokio::test]
async fn a_declined_charge_is_terminal_and_the_intent_keeps_its_status() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_declined", "XAF"))
        .await?;
    let charge = one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_declined", "pi_declined"),
    )
    .await
    .context("opening the charge must succeed")?;

    let (failed, intent) = repositories
        .transaction(|tx| {
            let charge = &charge;
            Box::pin(async move {
                let failed = tx
                    .mark_failed(&charge.id, "insufficient_funds", "NOT_ENOUGH_FUNDS")
                    .await
                    .context("failing the charge must succeed")?;
                let intent = tx
                    .record_payment_error(
                        "merchant_a",
                        "pi_declined",
                        "requires_payment_method",
                        "insufficient_funds",
                        "The payment was declined (insufficient_funds).",
                    )
                    .await
                    .context("recording the payment error must succeed")?
                    .context(
                        "the intent is still requires_payment_method, so the guard must have \
                         matched",
                    )?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit((failed, intent)))
            })
        })
        .await?
        .into_inner();

    assert_eq!(failed.state, "failed");
    assert_eq!(failed.failure_code.as_deref(), Some("insufficient_funds"));
    assert_eq!(
        failed.failure_raw.as_deref(),
        Some("NOT_ENOUGH_FUNDS"),
        "the rail's own words survive for whoever fixes the mapping table"
    );
    assert_eq!(
        intent.status, "requires_payment_method",
        "a declined charge does not move the intent — there is no failed status"
    );
    assert_eq!(
        intent.last_payment_error_code.as_deref(),
        Some("insufficient_funds")
    );
    assert_eq!(
        intent.last_payment_error_message.as_deref(),
        Some("The payment was declined (insufficient_funds)."),
        "the merchant-facing sentence, never the rail's raw string"
    );

    // The status is a guard here too: an intent that has moved on does not
    // get a payment error stamped onto it.
    let stale = one_tx::record_payment_error(
        repositories.as_ref(),
        "merchant_a",
        "pi_declined",
        "processing",
        "payer_timeout",
        "The payment was declined (payer_timeout).",
    )
    .await
    .context("a guarded write that matches nothing is not an error")?;
    assert!(
        stale.is_none(),
        "the intent is not `processing`, so the write must match nothing"
    );

    // A foreign merchant cannot stamp an error onto someone else's intent.
    let foreign = one_tx::record_payment_error(
        repositories.as_ref(),
        "merchant_b",
        "pi_declined",
        "requires_payment_method",
        "payer_timeout",
        "The payment was declined (payer_timeout).",
    )
    .await
    .context("a tenancy-scoped write that matches nothing is not an error")?;
    assert!(foreign.is_none(), "every write in this module is scoped");

    Ok(())
}

/// The two rows a confirm's success moves, moved in **one** transaction: a
/// rollback leaves neither, so no reader can see an intent in
/// `requires_action` whose charge carries no redirect URL.
///
/// This is the database half of `docs/flows/crash-safety.md`'s "the commit
/// is the gate on the redirect". The API half — that the response is built
/// only after the commit — is
/// `redirect_confirm_commits_the_rails_material_before_it_answers` in
/// `backends/tests/integration/tests/confirm_rails.rs`.
#[tokio::test]
async fn the_charge_and_the_intent_move_together_or_not_at_all() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_atomic", "XAF"))
        .await?;
    let charge = one_tx::insert_for_intent(
        repositories.as_ref(),
        &fixture_charge("ch_atomic", "pi_atomic"),
    )
    .await
    .context("opening the charge must succeed")?;

    repositories
        .transaction(|tx| {
            let charge = &charge;
            Box::pin(async move {
                tx.mark_submitted(
                    &charge.id,
                    "submitted",
                    Some(&json!({ "pay_token": "tok_rolled_back" })),
                    Some("https://webpayment.example/pay/tok_rolled_back"),
                )
                .await
                .context("the charge update must succeed inside the transaction")?;
                tx.transition_in_tx(
                    "merchant_a",
                    "pi_atomic",
                    "requires_payment_method",
                    "requires_action",
                )
                .await
                .context("the intent transition must succeed inside the transaction")?
                .context("the guard must have matched")?;
                // The crash: everything above is discarded.
                Ok::<_, anyhow::Error>(TxOutcome::Abandon(()))
            })
        })
        .await?;

    let (state, redirect_url): (String, Option<String>) =
        sqlx::query_as("SELECT state::TEXT, redirect_url FROM charges WHERE id = $1")
            .bind(&charge.id)
            .fetch_one(&pool)
            .await
            .context("re-reading the charge must succeed")?;
    assert_eq!(
        state, "submitting",
        "the charge is back where a recovery pass expects to find it"
    );
    assert_eq!(redirect_url, None, "no URL survived the rollback");

    let status: String =
        sqlx::query_scalar("SELECT status::TEXT FROM payment_intents WHERE id = $1")
            .bind("pi_atomic")
            .fetch_one(&pool)
            .await
            .context("re-reading the intent must succeed")?;
    assert_eq!(
        status, "requires_payment_method",
        "an intent must never be left in requires_action with no URL to send the payer to"
    );

    Ok(())
}

// --- jobs and settlement (migration 0021, Step 4) --------------------------

/// A live charge on a confirmed intent, in whatever pair of states the test
/// under discussion needs.
///
/// The two are set directly rather than driven through `confirm`, because
/// what is under test here is the *settlement* half of the lifecycle and the
/// shapes it has to cope with — `submitted`/`processing` (a push rail),
/// `pending`/`requires_action` (a redirect rail whose payer has been sent
/// away), and the invariant-violating pairs a broken database could present.
/// Reaching those through the API would test the API.
async fn live_charge(
    repositories: &dyn Repositories,
    intent_id: &str,
    charge_id: &str,
    intent_status: &str,
    charge_state: &str,
) -> anyhow::Result<()> {
    let mut intent = fixture_intent(intent_id, "XAF");
    intent.status = intent_status.to_owned();
    repositories
        .insert(&intent)
        .await
        .context("inserting the intent must succeed")?;

    let mut charge = fixture_charge(charge_id, intent_id);
    charge.state = charge_state.to_owned();
    one_tx::insert_for_intent(repositories, &charge)
        .await
        .context("opening the charge must succeed")?;

    Ok(())
}

/// Enqueues one job in its own committed transaction — the pooled
/// convenience `vpay_db::jobs` deliberately does not offer, because a
/// *caller* enqueueing outside the transaction that creates the work is the
/// bug that module exists to prevent. A test setting up a queue has no such
/// work to be in step with.
///
/// **Through the shipping enqueue, then placed at `run_at`.** Since
/// 2026-09-23 (ADR-0026) no repository method accepts an instant — the
/// enqueue takes a delay from the database's own `now()` and cannot name the
/// past — so a fixture that needs rows at chosen points around that `now()`
/// (two runnable rows in a known order, one an hour out) inserts through
/// `TxRepositories::enqueue_in_tx` at `Duration::ZERO` and then writes
/// `run_at` directly. Only a row this call inserted is moved, so a refused
/// duplicate leaves the original row exactly where it was. Every `run_at`
/// handed in is derived from [`db_now`], so the placement is on the clock the
/// claim reads.
async fn enqueue(
    repositories: &dyn Repositories,
    pool: &PgPool,
    kind: &str,
    dedupe_key: &str,
    run_at: time::OffsetDateTime,
) -> anyhow::Result<bool> {
    let inserted = one_tx::enqueue_in_tx(
        repositories,
        kind,
        dedupe_key,
        &json!({ "charge_id": "ch_x" }),
        std::time::Duration::ZERO,
    )
    .await
    .context("enqueueing must succeed")?;
    if inserted {
        sqlx::query("UPDATE jobs SET run_at = $2 WHERE dedupe_key = $1")
            .bind(dedupe_key)
            .bind(run_at)
            .execute(pool)
            .await
            .context("placing the fixture job at its run_at must succeed")?;
    }
    Ok(inserted)
}

/// Postgres' `now()`, read off the same pool the claims run through.
///
/// **Every "now" a jobs test claims against, or compares a database-written
/// instant with, comes from here** rather than `OffsetDateTime::now_utc()`,
/// because `Jobs::claim` compares `run_at <= now()` on the *database's* clock. With testcontainers on Docker Desktop
/// the database runs in a VM whose clock is not this process's, and a job
/// written at this host's "now" is not due until the VM's clock catches up
/// — so a container a few milliseconds behind turns "claimable" into `None`
/// (2026-09-23, `docs/status/verification/2026-09-23-test-clock-skew.md`).
/// Offsets from this instant (`- 60s`, `+ 1h`) keep their meaning exactly;
/// only the zero moves onto the clock the predicate reads.
async fn db_now(pool: &PgPool) -> anyhow::Result<time::OffsetDateTime> {
    sqlx::query_scalar::<_, time::OffsetDateTime>("SELECT now()")
        .fetch_one(pool)
        .await
        .context("reading the database's clock must succeed")
}

/// How many `events` rows name this object. The settlement transaction's
/// central claim is "exactly one", and a count is the only assertion that
/// can catch the failure that matters (a second delivery to a merchant).
async fn event_count(pool: &PgPool, object_id: &str) -> anyhow::Result<i64> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM events WHERE object_id = $1")
        .bind(object_id)
        .fetch_one(pool)
        .await
        .context("counting events must succeed")
}

/// Reads a charge's stored state without going through the repository, so an
/// assertion about what was *committed* cannot be satisfied by whatever the
/// writer happened to return.
async fn charge_state(pool: &PgPool, charge_id: &str) -> anyhow::Result<String> {
    sqlx::query_scalar::<_, String>("SELECT state::TEXT FROM charges WHERE id = $1")
        .bind(charge_id)
        .fetch_one(pool)
        .await
        .context("re-reading the charge must succeed")
}

/// `claim` takes the *oldest* runnable job, and leaves a job whose `run_at`
/// has not arrived alone. Without the second half, a poll ladder would be
/// decorative: every rescheduled job would be claimed again immediately.
#[tokio::test]
async fn claim_takes_the_earliest_runnable_job_and_leaves_the_future_one() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = db_now(&pool).await?;

    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:newer",
        now - time::Duration::seconds(10),
    )
    .await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:older",
        now - time::Duration::seconds(60),
    )
    .await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:future",
        now + time::Duration::hours(1),
    )
    .await?;

    let first = Jobs::claim(repositories.as_ref(), "worker-1")
        .await?
        .context("a runnable job must be claimable")?;
    assert_eq!(
        first.dedupe_key, "poll:older",
        "the oldest runnable job wins"
    );
    assert_eq!(first.attempts, 1, "the claim itself counts the attempt");
    assert_eq!(first.locked_by.as_deref(), Some("worker-1"));

    let second = Jobs::claim(repositories.as_ref(), "worker-1")
        .await?
        .context("the second runnable job must be claimable")?;
    assert_eq!(second.dedupe_key, "poll:newer");

    assert!(
        Jobs::claim(repositories.as_ref(), "worker-1")
            .await?
            .is_none(),
        "a job scheduled an hour out must not be claimable now"
    );

    Ok(())
}

/// Eight workers racing for **one** job: exactly one may win. Two workers
/// running the same `poll_charge` would query the rail twice and race each
/// other into the settlement transaction.
#[tokio::test]
async fn eight_concurrent_claims_over_one_job_yield_exactly_one_claim() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:contended",
        db_now(&pool).await?,
    )
    .await?;

    const WORKERS: usize = 8;
    let mut handles = Vec::with_capacity(WORKERS);
    for worker in 0..WORKERS {
        let repositories = Arc::clone(&repositories);
        handles.push(tokio::spawn(async move {
            Jobs::claim(repositories.as_ref(), &format!("worker-{worker}")).await
        }));
    }

    let mut claimed = Vec::new();
    for handle in handles {
        if let Some(job) = handle.await.context("the claim task must not panic")?? {
            claimed.push(job);
        }
    }

    assert_eq!(
        claimed.len(),
        1,
        "exactly one of {WORKERS} concurrent claims may take the single job; got {claimed:?}"
    );

    Ok(())
}

/// The other half of the same property, and the one that fails if
/// `FOR UPDATE SKIP LOCKED` is dropped: eight workers racing for **eight**
/// jobs must take eight *different* ones and none must come away empty.
///
/// A plain `WHERE locked_at IS NULL … LIMIT 1` subquery makes every worker
/// pick the same candidate row, block on it, and then match nothing once the
/// winner commits — so seven of the eight claim nothing while seven jobs sit
/// runnable. That is not a correctness failure a "exactly one winner" test
/// can see (it also returns one winner); it is a queue that does not scale
/// past one worker, and this is the test that catches it.
#[tokio::test]
async fn eight_concurrent_claims_over_eight_jobs_take_eight_distinct_jobs() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = db_now(&pool).await?;

    const WORKERS: usize = 8;
    for n in 0..WORKERS {
        enqueue(
            repositories.as_ref(),
            &pool,
            "poll_charge",
            &format!("poll:{n}"),
            now - time::Duration::seconds(i64::try_from(n).unwrap_or(0)),
        )
        .await?;
    }

    let mut handles = Vec::with_capacity(WORKERS);
    for worker in 0..WORKERS {
        let repositories = Arc::clone(&repositories);
        handles.push(tokio::spawn(async move {
            Jobs::claim(repositories.as_ref(), &format!("worker-{worker}")).await
        }));
    }

    let mut keys = std::collections::BTreeSet::new();
    let mut empty = 0;
    for handle in handles {
        match handle.await.context("the claim task must not panic")?? {
            Some(job) => {
                assert!(
                    keys.insert(job.dedupe_key.clone()),
                    "two workers claimed {}",
                    job.dedupe_key
                );
            }
            None => empty += 1,
        }
    }

    assert_eq!(
        empty, 0,
        "no worker may come away empty while {WORKERS} jobs are runnable — SKIP LOCKED is what \
         makes a contended claim take the *next* job rather than nothing"
    );
    assert_eq!(
        keys.len(),
        WORKERS,
        "every job must have been claimed exactly once"
    );

    Ok(())
}

/// A leased job is invisible to `claim` until something releases it. This is
/// the property the lease exists for, stated on its own so a change to the
/// claim predicate cannot pass by accident.
#[tokio::test]
async fn a_leased_job_is_invisible_to_claim() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "sweep_expired",
        "sweep:expired",
        db_now(&pool).await?,
    )
    .await?;

    let job = Jobs::claim(repositories.as_ref(), "worker-1")
        .await?
        .context("the job must be claimable once")?;

    assert!(
        Jobs::claim(repositories.as_ref(), "worker-2")
            .await?
            .is_none(),
        "a job another worker holds must not be claimable"
    );

    assert!(
        repositories.release_all("worker-1").await? == 1,
        "the drain path must hand the lease back"
    );
    let reclaimed = Jobs::claim(repositories.as_ref(), "worker-2")
        .await?
        .context("a released job must be claimable again")?;
    assert_eq!(reclaimed.id, job.id);
    assert_eq!(
        reclaimed.attempts, 2,
        "attempts count claims, so a job that is handed back and retaken is visibly on its \
         second attempt"
    );

    Ok(())
}

/// `finish` is guarded on the lease holder. A worker whose lease was reaped
/// as stale must not delete the job the worker that took it over is still
/// running — that is the ABA the `locked_by` guard closes.
#[tokio::test]
async fn finish_with_the_wrong_worker_id_deletes_nothing() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:aba",
        db_now(&pool).await?,
    )
    .await?;

    let job = Jobs::claim(repositories.as_ref(), "worker-1")
        .await?
        .context("the job must be claimable")?;

    assert!(
        !repositories.finish(job.id, "worker-2").await?,
        "a worker that does not hold the lease must not be told it finished the job"
    );
    let survivors: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE id = $1")
        .bind(job.id)
        .fetch_one(&pool)
        .await
        .context("counting the job must succeed")?;
    assert_eq!(survivors, 1, "the job must still be there");

    assert!(
        repositories.finish(job.id, "worker-1").await?,
        "the lease holder finishes it"
    );
    let survivors: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM jobs WHERE id = $1")
        .bind(job.id)
        .fetch_one(&pool)
        .await
        .context("counting the job must succeed")?;
    assert_eq!(survivors, 0, "a finished job is deleted, not flagged");

    Ok(())
}

/// `reschedule` releases the lease and moves `run_at` in one write, and
/// records a `last_error` bounded to the column's 2000 characters — the
/// bound matters because a refused write here would leave the job leased
/// with nothing saying why it did not finish.
#[tokio::test]
async fn reschedule_clears_the_lease_and_moves_run_at_into_the_future() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:ladder",
        db_now(&pool).await?,
    )
    .await?;

    let job = Jobs::claim(repositories.as_ref(), "worker-1")
        .await?
        .context("the job must be claimable")?;

    let over_long = "e".repeat(3_000);
    assert!(
        !repositories
            .reschedule(
                job.id,
                "worker-2",
                std::time::Duration::from_secs(60),
                Some(&over_long)
            )
            .await?,
        "a worker that does not hold the lease must not be able to reschedule the job"
    );

    assert!(
        repositories
            .reschedule(
                job.id,
                "worker-1",
                std::time::Duration::from_secs(60),
                Some(&over_long)
            )
            .await?,
        "the lease holder reschedules it"
    );

    let (run_at, locked_at, locked_by, last_error): (
        time::OffsetDateTime,
        Option<time::OffsetDateTime>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as("SELECT run_at, locked_at, locked_by, last_error FROM jobs WHERE id = $1")
        .bind(job.id)
        .fetch_one(&pool)
        .await
        .context("re-reading the job must succeed")?;

    assert!(
        run_at > db_now(&pool).await?,
        "a rescheduled job must not be runnable yet"
    );
    assert_eq!(locked_at, None, "the lease is released");
    assert_eq!(locked_by, None, "…and so is its holder — lock_is_paired");
    assert_eq!(
        last_error.map(|error| error.chars().count()),
        Some(2_000),
        "the error is truncated to the column's ceiling rather than refused"
    );

    assert!(
        Jobs::claim(repositories.as_ref(), "worker-1")
            .await?
            .is_none(),
        "the rescheduled job must not be claimable before its new run_at"
    );

    Ok(())
}

/// The reaper frees a lease whose worker died, and *only* that one: reaping
/// a lease that is merely slow hands a running job to a second worker.
#[tokio::test]
async fn reap_expired_leases_frees_only_the_stale_lease() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = db_now(&pool).await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:stale",
        now - time::Duration::seconds(60),
    )
    .await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:fresh",
        now,
    )
    .await?;

    let stale = Jobs::claim(repositories.as_ref(), "worker-dead")
        .await?
        .context("the stale job must be claimable")?;
    let fresh = Jobs::claim(repositories.as_ref(), "worker-alive")
        .await?
        .context("the fresh job must be claimable")?;

    // The crash: a worker that took a lease ten minutes ago and never came
    // back. Written directly because there is no other way to produce it —
    // waiting ten minutes is not a test.
    sqlx::query("UPDATE jobs SET locked_at = now() - INTERVAL '10 minutes' WHERE id = $1")
        .bind(stale.id)
        .execute(&pool)
        .await
        .context("backdating the lease must succeed")?;

    let reaped = repositories
        .reap_expired_leases(std::time::Duration::from_secs(300))
        .await
        .context("reaping must succeed")?;
    assert_eq!(
        reaped, 1,
        "only the ten-minute-old lease is stale at a five-minute lease"
    );

    let (locked_by, last_error): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT locked_by, last_error FROM jobs WHERE id = $1")
            .bind(stale.id)
            .fetch_one(&pool)
            .await
            .context("re-reading the reaped job must succeed")?;
    assert_eq!(locked_by, None, "the stale lease is freed");
    assert_eq!(last_error.as_deref(), Some("lease expired"), "and says why");

    let still_held: Option<String> = sqlx::query_scalar("SELECT locked_by FROM jobs WHERE id = $1")
        .bind(fresh.id)
        .fetch_one(&pool)
        .await
        .context("re-reading the live job must succeed")?;
    assert_eq!(
        still_held.as_deref(),
        Some("worker-alive"),
        "a lease that is merely young must not be reaped"
    );

    Ok(())
}

/// The gauge's queue-age number: the oldest job that anything could actually
/// claim.
///
/// Two exclusions, and each one is a way the number could lie to whoever is
/// watching for a backlog. A **leased** job is being worked on, not waiting.
/// A **parked** job (`run_at = 'infinity'`) is not backlog at all — counting
/// it would peg the gauge at "infinitely behind" from the first dead letter
/// onwards and, more bluntly, `now() - 'infinity'` is no finite interval, so
/// answering with one fails the query.
///
/// _(Corrected 2026-09-23. This said "three exclusions" and named a
/// **future-dated** job as the third. The statement has never excluded one:
/// `min(run_at)` over the unleased, unparked rows includes the future, and
/// this test never looked at a queue whose only row was in the future. It
/// does now, and the answer is a negative age — the queue is ahead of
/// itself — which is what the gauge has always published for that case.)_
///
/// Since the same day (ADR-0026) the subtraction is the database's, and the
/// bracket below is what shows it: the age falls between two readings of
/// Postgres' clock, with no reading of this host's anywhere in it.
///
/// The empty answer is `None` and not zero, because "the queue is empty" and
/// "the queue is zero seconds behind" are different facts and an operator
/// acts differently on each.
#[tokio::test]
async fn oldest_runnable_age_ignores_leased_and_parked_jobs_and_is_the_databases_subtraction()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = db_now(&pool).await?;

    assert_eq!(
        repositories
            .oldest_runnable_age()
            .await
            .context("an empty queue must be readable, not an error")?,
        None,
        "an empty queue has no age; zero would read as `caught up`"
    );

    let parked_at = now - time::Duration::hours(3);
    let leased_at = now - time::Duration::hours(2);
    let runnable_at = now - time::Duration::hours(1);
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:parked",
        parked_at,
    )
    .await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:leased",
        leased_at,
    )
    .await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:runnable",
        runnable_at,
    )
    .await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:later",
        now + time::Duration::hours(1),
    )
    .await?;

    // The oldest row of all, parked by the same write the loop uses — so the
    // exclusion is asserted against `dead_letter`'s own output rather than
    // against a hand-written `'infinity'`.
    let parked = Jobs::claim(repositories.as_ref(), "worker-parking")
        .await?
        .context("the oldest job must be claimable")?;
    assert_eq!(parked.dedupe_key, "poll:parked");
    assert!(
        repositories
            .dead_letter(parked.id, "worker-parking", "poisoned: no such charge")
            .await?,
        "the lease holder parks it"
    );

    // The next-oldest, held by a worker that is still working on it.
    let leased = Jobs::claim(repositories.as_ref(), "worker-busy")
        .await?
        .context("the next job must be claimable")?;
    assert_eq!(leased.dedupe_key, "poll:leased");

    // Bracketed by two readings of the database's own clock, taken on the
    // same pool the gauge reads through: the age the statement subtracted
    // must be `now() - run_at` for some `now()` between them. That is what
    // "subtracted on the database's clock" means, and it needs no tolerance
    // for this host's clock because this host's clock is not in it.
    let before = db_now(&pool).await? - runnable_at;
    let age = repositories
        .oldest_runnable_age()
        .await
        .context("reading the queue age must succeed")?
        .context("three of the four rows are excluded, but `poll:runnable` is not")?;
    let after = db_now(&pool).await? - runnable_at;
    // A microsecond of slack on each side: `timestamptz` is microsecond
    // precision and `OffsetDateTime` nanosecond, so `runnable_at` as written
    // here and as stored differ by the truncation.
    let micro = time::Duration::microseconds(1);
    assert!(
        before - micro <= age && age <= after + micro,
        "the age must be the database's now() minus the oldest job nothing is doing and \
         nothing has parked: {age} is outside [{before}, {after}]"
    );

    // A future-dated job is *not* excluded, and the answer says so by its
    // sign: with only `poll:later` left unleased and unparked, the queue is
    // an hour ahead of itself — caught up — rather than behind.
    sqlx::query("DELETE FROM jobs WHERE dedupe_key = 'poll:runnable'")
        .execute(&pool)
        .await
        .context("removing the runnable row must succeed")?;
    let ahead = repositories
        .oldest_runnable_age()
        .await?
        .context("the future-dated row is still counted")?;
    assert!(
        ahead < -time::Duration::minutes(59),
        "a queue whose earliest job is an hour out reads about an hour negative: {ahead}"
    );

    // And a queue whose only rows are excluded is indistinguishable from an
    // empty one, which is the honest answer: there is no backlog.
    sqlx::query("DELETE FROM jobs WHERE dedupe_key = 'poll:later'")
        .execute(&pool)
        .await
        .context("removing the future-dated row must succeed")?;
    assert_eq!(
        repositories.oldest_runnable_age().await?,
        None,
        "a parked job and a leased one are not a backlog"
    );

    Ok(())
}

/// ADR-0026: a job's `run_at` is the **database's** `now()` plus the delay the
/// caller passed, and a zero delay is claimable by the very next statement.
///
/// Three facts, each checked against the database rather than argued:
///
/// * `run_at - created_at` is **exactly** the delay, to the microsecond, for
///   a zero delay and for ten seconds. `created_at` is the column's
///   `DEFAULT now()`, so both ends are the one `now()` of the one `INSERT`;
///   an instant read off any other clock would have to agree with Postgres'
///   to the microsecond to pass, which two machines — or one process and a
///   container — do not;
/// * the zero-delay job is claimed by the first `claim` after the commit,
///   with no retry and no fixture moving it — the shape #254's
///   `claim_fanout_job` panicked on when the enqueue took this host's
///   instant and the container ran behind it;
/// * the ten-second job is not claimed, so "due" still means due.
///
/// What this does **not** show, stated plainly: that a skewed host is
/// harmless, by running one. Nothing here can set a testcontainer's clock
/// apart from this host's. That half rests on the signatures — no method of
/// `Jobs` or `TxRepositories` that schedules a job accepts an instant any
/// more, so there is no parameter through which this host's clock could
/// reach `run_at` — and on this test showing the value that does reach it is
/// the database's own.
#[tokio::test]
async fn a_job_is_due_at_the_databases_now_plus_its_delay_and_a_zero_delay_claims_at_once()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    for (key, delay) in [
        ("poll:due_now", std::time::Duration::ZERO),
        ("poll:due_later", std::time::Duration::from_secs(10)),
    ] {
        assert!(
            one_tx::enqueue_in_tx(
                repositories.as_ref(),
                "poll_charge",
                key,
                &json!({ "charge_id": "ch_x" }),
                delay,
            )
            .await?,
            "{key} is new"
        );
        let (run_at, created_at): (time::OffsetDateTime, time::OffsetDateTime) =
            sqlx::query_as("SELECT run_at, created_at FROM jobs WHERE dedupe_key = $1")
                .bind(key)
                .fetch_one(&pool)
                .await
                .context("the enqueued row must be readable")?;
        assert_eq!(
            run_at - created_at,
            time::Duration::try_from(delay)?,
            "{key}: run_at is the INSERT's own now() plus the delay, exactly"
        );
    }

    let claimed = Jobs::claim(repositories.as_ref(), "worker-db-clock")
        .await?
        .context("a zero-delay job is due on the clock the claim reads, at once")?;
    assert_eq!(claimed.dedupe_key, "poll:due_now");
    assert!(
        Jobs::claim(repositories.as_ref(), "worker-db-clock")
            .await?
            .is_none(),
        "the ten-second job is not due yet"
    );

    Ok(())
}

/// `dedupe_key` names the *work*, so a second enqueue of the same work is a
/// no-op — and specifically not an upsert: a backstop scan must not be able
/// to drag a job already scheduled an hour out back to now.
#[tokio::test]
async fn enqueue_in_tx_dedupes_on_dedupe_key() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let later = db_now(&pool).await? + time::Duration::hours(1);

    assert!(
        enqueue(
            repositories.as_ref(),
            &pool,
            "poll_charge",
            "poll:ch_once",
            later
        )
        .await?,
        "the first enqueue inserts"
    );

    let inserted = one_tx::enqueue_in_tx(
        repositories.as_ref(),
        "resubmit_charge",
        "poll:ch_once",
        &json!({ "charge_id": "ch_other" }),
        std::time::Duration::ZERO,
    )
    .await
    .context("a duplicate enqueue must not error")?;
    assert!(
        !inserted,
        "the second enqueue of the same work inserts nothing"
    );

    let (kind, payload, run_at): (String, serde_json::Value, time::OffsetDateTime) =
        sqlx::query_as("SELECT kind, payload, run_at FROM jobs WHERE dedupe_key = $1")
            .bind("poll:ch_once")
            .fetch_one(&pool)
            .await
            .context("exactly one row must carry the dedupe key")?;
    assert_eq!(kind, "poll_charge", "the first enqueue's kind survives");
    assert_eq!(payload, json!({ "charge_id": "ch_x" }), "and its payload");
    assert!(
        run_at > db_now(&pool).await?,
        "a duplicate enqueue must not pull a scheduled job forward — DO NOTHING, not DO UPDATE"
    );

    Ok(())
}

/// The write a rail callback is worth anything because of: a job sitting a
/// rung or two out is brought back to now, and the four states it must
/// **not** touch are left alone.
///
/// The first assertion is the callback's whole value — without it a rail
/// telling us about a payment changes nothing at all, because
/// `enqueue_in_tx` is `DO NOTHING` and the test directly above pins that it
/// stays that way. The others are the reasons this is a separate, opt-in
/// write rather than that enqueue growing an upsert: a leased job is being
/// run right now, a parked job is a dead letter a human owns, an
/// already-claimable job needs nothing — and a job due **within the floor**
/// is about to run anyway, which is the guard that stops an unauthenticated
/// caller turning a POST about a freshly confirmed charge into a rail
/// request (`vpay_api::provider_callback::PULL_FORWARD_FLOOR`).
#[tokio::test]
async fn pull_forward_moves_a_job_past_the_floor_and_leaves_near_leased_parked_and_due_alone()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = db_now(&pool).await?;
    // The poll ladder's first rung, which is the floor the one caller passes
    // (`vpay_worker::poll_delay(0)`, spelled in `vpay_api::provider_callback`
    // because the dependency runs the other way).
    let floor = std::time::Duration::from_secs(10);
    let a_few_rungs_out = now + time::Duration::seconds(30);

    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:ch_rung",
        a_few_rungs_out,
    )
    .await?;
    // Inside the floor: the queue is about to ask anyway.
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:ch_soon",
        now + time::Duration::seconds(5),
    )
    .await?;
    // Already claimable: nothing to do.
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:ch_due",
        now,
    )
    .await?;
    // A worker is running this one right now.
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:ch_leased",
        a_few_rungs_out,
    )
    .await?;
    sqlx::query("UPDATE jobs SET locked_at = now(), locked_by = 'worker-1' WHERE dedupe_key = $1")
        .bind("poll:ch_leased")
        .execute(&pool)
        .await
        .context("leasing the job must succeed")?;
    // Parked by `dead_letter`: `run_at = 'infinity'`, lease cleared.
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:ch_parked",
        a_few_rungs_out,
    )
    .await?;
    sqlx::query("UPDATE jobs SET run_at = 'infinity'::TIMESTAMPTZ WHERE dedupe_key = $1")
        .bind("poll:ch_parked")
        .execute(&pool)
        .await
        .context("parking the job must succeed")?;

    let soon_before = run_at_of(&pool, "poll:ch_soon").await?;

    assert!(
        one_tx::pull_forward_in_tx(repositories.as_ref(), "poll:ch_rung", floor).await?,
        "a job past the floor, unleased and unparked, is exactly what a callback exists \
         to move"
    );
    let moved: time::OffsetDateTime = run_at_of(&pool, "poll:ch_rung").await?;
    assert!(
        moved <= db_now(&pool).await?,
        "the job must be claimable now, not at its rung; run_at is {moved}"
    );

    for (key, why) in [
        (
            "poll:ch_soon",
            "a job due inside the floor is about to run; moving it buys the rail nothing \
             and lets an anonymous caller spend a rail request",
        ),
        ("poll:ch_due", "a job whose time has come needs no help"),
        (
            "poll:ch_leased",
            "a leased job is being polled right now; that poll will see the rail's answer",
        ),
        (
            "poll:ch_parked",
            "a dead letter stays parked — un-parking one is a human's UPDATE",
        ),
    ] {
        assert!(
            !one_tx::pull_forward_in_tx(repositories.as_ref(), key, floor).await?,
            "{why}"
        );
    }

    // The refusal has to be about the *row*, not only about the answer: a
    // statement that moved the job and then reported `false` would pass the
    // loop above.
    assert_eq!(
        run_at_of(&pool, "poll:ch_soon").await?,
        soon_before,
        "a job inside the floor must be left exactly where it was"
    );

    // And the parked row is *still* parked. The boolean above would also be
    // `false` for a write that matched nothing because it had already moved
    // the row, so the state itself is what the assertion has to be about.
    // Counted rather than selected: `'infinity'` has no `OffsetDateTime`
    // representation, so decoding `run_at` here would fail the query instead
    // of answering it (`Jobs::oldest_runnable_run_at` says the same).
    let still_parked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM jobs WHERE dedupe_key = 'poll:ch_parked' AND run_at = 'infinity'",
    )
    .fetch_one(&pool)
    .await
    .context("counting the parked row must succeed")?;
    assert_eq!(still_parked, 1, "the dead letter must still be parked");

    // A key nothing has ever queued is not an error either — the callback
    // route calls this immediately after an enqueue that may have inserted.
    assert!(!one_tx::pull_forward_in_tx(repositories.as_ref(), "poll:ch_absent", floor).await?);

    // A floor of zero is the old behaviour, and it is what proves the guard
    // above is the floor doing work rather than the row being unmovable for
    // some other reason.
    assert!(
        one_tx::pull_forward_in_tx(
            repositories.as_ref(),
            "poll:ch_soon",
            std::time::Duration::ZERO
        )
        .await?,
        "with no floor the same job moves, so the refusal above was the floor's"
    );

    Ok(())
}

/// `run_at` for one dedupe key, read straight off the table so an assertion
/// about what was committed cannot be satisfied by what the writer returned.
async fn run_at_of(pool: &PgPool, dedupe_key: &str) -> anyhow::Result<time::OffsetDateTime> {
    sqlx::query_scalar::<_, time::OffsetDateTime>("SELECT run_at FROM jobs WHERE dedupe_key = $1")
        .bind(dedupe_key)
        .fetch_one(pool)
        .await
        .context("reading the job's run_at must succeed")
}

/// The lookup behind the unauthenticated callback route: a charge is found by
/// the reference vpay generated, and **only** under the rail that generated
/// it.
///
/// The second half is the security property, not a tidiness one. The rail is
/// named by a path segment and the reference by a body anyone who can reach
/// the URL could have written, so a lookup that ignored `provider_code` would
/// let a POST to `/provider/orange_money/callback` name an MTN charge.
#[tokio::test]
async fn get_by_provider_reference_finds_the_charge_and_only_under_its_own_rail()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent("pi_cb", "XAF"))
        .await
        .context("inserting the intent must succeed")?;
    let mut charge = fixture_charge("ch_cb", "pi_cb");
    let reference = uuid::Uuid::new_v4();
    charge.provider_reference_id = reference;
    one_tx::insert_for_intent(repositories.as_ref(), &charge)
        .await
        .context("opening the charge must succeed")?;

    let found = repositories
        .get_by_provider_reference("mtn_momo", reference)
        .await?
        .context("the charge must be found by the reference vpay generated")?;
    assert_eq!(found.id, "ch_cb");
    assert_eq!(found.provider_reference_id, reference);

    assert!(
        repositories
            .get_by_provider_reference("orange_money", reference)
            .await?
            .is_none(),
        "a callback posted to one rail's path must not be able to name another rail's charge"
    );
    assert!(
        repositories
            .get_by_provider_reference("mtn_momo", uuid::Uuid::new_v4())
            .await?
            .is_none(),
        "a reference this deployment never generated names nothing"
    );

    Ok(())
}

/// An open invoice, its customer and one line, bound to `intent_id` — the
/// fixture the two `invoice.paid` cases below settle.
///
/// Built through the repository seam and one raw statement for the parts no
/// repository method exposes (`invoice_number_sequences` is advanced by
/// `finalize_in_tx` alone, and a test that wanted a *specific* number would
/// have to fight it). Stated rather than hidden: the row this produces is the
/// row `POST /v1/invoices/{id}/finalize` followed by `/pay` produces, and
/// `backends/tests/integration/tests/invoices.rs` is what proves that at the
/// wire.
async fn open_invoice_for(pool: &PgPool, invoice_id: &str, intent_id: &str) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO customers \
            (id, merchant_id, livemode, phone, metadata, last_used_at) \
         VALUES ($1, 'merchant_a', false, '237600000200', '{}'::jsonb, now()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(format!("cus_for_{invoice_id}"))
    .execute(pool)
    .await
    .context("seeding the invoice's customer")?;

    // `amount_refunded` is named, because migration `0042` gives the column
    // no DEFAULT: an insert that omitted it is a `23502` rather than a
    // silent zero. That is the tripwire the migration's header describes,
    // and this fixture is one of the statements it is aimed at.
    // `paid_out_of_band` (migration `0049`) is named for the same reason.
    sqlx::query(
        "INSERT INTO invoices \
            (id, merchant_id, livemode, customer_id, currency_code, status, number, \
             amount_due, amount_paid, amount_remaining, amount_refunded, paid_out_of_band, \
             metadata, payment_intent_id, finalized_at) \
         VALUES ($1, 'merchant_a', false, $2, 'XAF', 'open', $3, 5000, 0, 5000, 0, false, \
                 '{}'::jsonb, $4, now())",
    )
    .bind(invoice_id)
    .bind(format!("cus_for_{invoice_id}"))
    .bind(format!("TESTPFX1-{:06}", invoice_id.len()))
    .bind(intent_id)
    .execute(pool)
    .await
    .context("seeding the open invoice")?;

    Ok(())
}

/// One invoice's stored status and amounts, read straight out of the table so
/// an assertion about what was **committed** cannot be satisfied by whatever
/// the writer returned.
async fn invoice_state(pool: &PgPool, id: &str) -> anyhow::Result<(String, i64, i64)> {
    sqlx::query_as::<_, (String, i64, i64)>(
        "SELECT status, amount_paid, amount_remaining FROM invoices WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .context("reading the invoice back")
}

/// One invoice's committed `amount_refunded` (migration `0042`).
///
/// Its own reader rather than a fourth member of [`invoice_state`]'s tuple:
/// every existing caller of that helper asserts a three-tuple, and widening
/// it would have edited assertions this change has nothing to do with —
/// which is how a change starts touching cases it did not mean to.
async fn invoice_amount_refunded(pool: &PgPool, id: &str) -> anyhow::Result<i64> {
    sqlx::query_scalar::<_, i64>("SELECT amount_refunded FROM invoices WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .context("reading the invoice's refunded total back")
}

/// The intent's own refund counters, read straight out of the table:
/// `(amount_refunded, amount_refund_pending)`.
///
/// Its own reader beside [`invoice_amount_refunded`] because the two are
/// different claims that RFC-0003 § 3 finally made independent — the document
/// and the intent both carry a refunded total, and before that change only
/// the document's moved.
async fn intent_refund_figures(pool: &PgPool, id: &str) -> anyhow::Result<(i64, i64)> {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT amount_refunded, amount_refund_pending FROM payment_intents WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .context("reading the intent's refund counters back")
}

/// One refund's committed status.
async fn refund_status(pool: &PgPool, id: &str) -> anyhow::Result<String> {
    sqlx::query_scalar::<_, String>("SELECT status FROM refunds WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .context("reading the refund back")
}

/// A `pending` refund of `amount` against `intent_id`, **through the real
/// writer**.
///
/// # This was a raw `INSERT`, and the change is the point
///
/// Until RFC-0003 § 3 it had to be: `vpay_db::Refunds` exposed no `create`,
/// because a write path no shipping code calls is a feature this repository
/// would be claiming it had (`AGENTS.md` rule 2). The comment that stood here
/// said so, and said what it cost — "the cases below prove what the
/// *settlement* does with a refund once one exists; they prove nothing about
/// how it comes to exist, because that code does not exist."
///
/// That code exists now, and a hand-written `INSERT` would be worse than
/// merely redundant: a `refunds` row with no matching
/// `payment_intents.amount_refund_pending` is a state the write path cannot
/// produce, and settling one is a broken invariant the settlement is supposed
/// to refuse. Every case below would then be measuring a database vpay cannot
/// reach.
///
/// **It is still true that no rail has ever executed this**, and on neither
/// rail is the answer `Unsupported`. `mtn_momo::refund` is written — MTN's
/// Disbursements `transfer`, since 2026-09-15 — but no REAL MTN
/// Disbursements credential exists in this project (the e2e/demo stack's is a
/// WireMock stub) and the product has never been called.
/// `orange_money::refund` is a `NotImplemented` token, since 2026-09-15,
/// because a refund there is an outbound transfer this repository has no
/// specification for (RFC-0003 § 5). ~~`POST /v1/refunds` is unrouted until
/// Wave 3~~ — **routed since 2026-09-16, which changes who can reach these
/// statements and changes nothing about the rails** — so what these cases
/// prove is still what the database does, not that a merchant can be given
/// their money back. `docs/status.md` says so.
async fn pending_refund(
    repositories: &dyn Repositories,
    id: &str,
    intent_id: &str,
    amount: i64,
) -> anyhow::Result<()> {
    vpay_db::Refunds::create(
        repositories,
        "merchant_a",
        &vpay_db::NewRefund {
            id: id.to_owned(),
            payment_intent_id: intent_id.to_owned(),
            amount,
            reason: None,
            metadata: json!({}),
            provider_reference_id: uuid::Uuid::new_v4(),
        },
    )
    .await
    .context("creating a pending refund")?
    .context("the intent must be this merchant's and succeeded")?;
    Ok(())
}

/// A `succeeded` intent with a settled charge, through the real settlement.
///
/// Every refund case needs one: `Refunds::create` reserves against an intent
/// that is `succeeded` and nothing else, because an intent outside that
/// status has captured nothing and a reservation against it would be a
/// promise to return money vpay never took. Seeding the status with an
/// `UPDATE` instead would also make every assertion about `amount_received`
/// and about the capture posting vacuous.
async fn succeeded_charge(
    repositories: &dyn Repositories,
    intent_id: &str,
    charge_id: &str,
    event_suffix: &str,
) -> anyhow::Result<()> {
    live_charge(
        repositories,
        intent_id,
        charge_id,
        "processing",
        "submitted",
    )
    .await?;
    let settled = repositories
        .apply_succeeded(
            charge_id,
            None,
            &format!("evt_capture_{event_suffix}"),
            &json!({ "object": "payment_intent" }),
            None,
        )
        .await
        .context("settling the charge must succeed")?;
    anyhow::ensure!(settled.is_some(), "a live charge must settle");
    Ok(())
}

/// Pays `invoice_id` through the real settlement, so the refund cases below
/// start from a `paid` invoice the shipping code produced rather than one a
/// test wrote by hand.
async fn settle_invoice(
    repositories: &dyn Repositories,
    charge_id: &str,
    invoice_id: &str,
    event_suffix: &str,
) -> anyhow::Result<()> {
    let intent_data = json!({ "object": "payment_intent" });
    let invoice_data = json!({ "id": invoice_id, "object": "invoice", "status": "paid" });
    let settled = repositories
        .apply_succeeded(
            charge_id,
            None,
            &format!("evt_intent_{event_suffix}"),
            &intent_data,
            Some(vpay_db::InvoicePaidEvent {
                event_id: &format!("evt_invoice_{event_suffix}"),
                data: &invoice_data,
            }),
        )
        .await
        .context("settling the charge that pays the invoice")?;
    anyhow::ensure!(settled.is_some(), "the fixture charge must settle");
    Ok(())
}

/// `attach_intent` is a compare-and-swap, and it is the enforcer — not the
/// `409` `vpay_api::v1::invoices::pay` answers first.
///
/// This case exists because the API's own read *also* refuses a second
/// payment, which means an integration test over HTTP cannot tell the two
/// apart: delete `NO_LIVE_INTENT` from the statement and every wire-level
/// case still passes. Reaching the repository directly is the only way to
/// exercise the guard that actually runs when two `pay` requests race.
///
/// **The decisive mutation:** remove `AND {NO_LIVE_INTENT}` from
/// `vpay_db::invoices`' `attach_intent` — the second call below returns
/// `Some`, and one invoice has two live payment intents.
#[tokio::test]
async fn attaching_a_second_intent_to_an_invoice_is_refused_by_the_statement() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    // Two intents that could each pay it, and an invoice attached to neither.
    for id in ["pi_first_try", "pi_second_try"] {
        repositories.insert(&fixture_intent(id, "XAF")).await?;
    }
    open_invoice_for(&pool, "in_racing", "pi_first_try").await?;
    sqlx::query("UPDATE invoices SET payment_intent_id = NULL WHERE id = 'in_racing'")
        .execute(&pool)
        .await
        .context("detaching so the first attach is a real one")?;

    let now = time::OffsetDateTime::now_utc();
    let first = repositories
        .attach_intent("merchant_a", "in_racing", "pi_first_try", now)
        .await?;
    assert!(first.is_some(), "the first attach wins");
    assert_eq!(
        first.expect("checked above").payment_intent_id.as_deref(),
        Some("pi_first_try")
    );

    let second = repositories
        .attach_intent("merchant_a", "in_racing", "pi_second_try", now)
        .await?;
    assert!(
        second.is_none(),
        "a second intent for an invoice already being paid is how one bill gets charged twice"
    );

    // Cancelling the first is the documented way back, and it works at this
    // layer too — the guard is `canceled`, not "not processing".
    sqlx::query("UPDATE payment_intents SET status = 'canceled' WHERE id = 'pi_first_try'")
        .execute(&pool)
        .await
        .context("cancelling the first intent")?;
    let third = repositories
        .attach_intent("merchant_a", "in_racing", "pi_second_try", now)
        .await?;
    assert!(
        third.is_some(),
        "a cancelled intent releases the invoice for another attempt"
    );

    // And another merchant cannot attach anything at all.
    assert!(
        repositories
            .attach_intent("merchant_b", "in_racing", "pi_first_try", now)
            .await?
            .is_none(),
        "the tenant filter is in the statement"
    );

    Ok(())
}

/// `mark_uncollectible` is a compare-and-swap on `status = 'open'`, run
/// through CrateStack.
///
/// The API refuses the same cases first, so — exactly as with
/// `attach_intent` above — only a direct call can tell whether the statement
/// is doing the work. It also exercises the one CrateStack write this module
/// has, whose `@@allow("update")` arm fails **silently** if it is deleted.
///
/// **The decisive mutation:** delete `@@allow("update", auth().isSystem())`
/// from `model Invoice` — the first call below returns `Ok(false)` with no
/// error, which is the failure `vpay_db::invoices`' own unit test exists to
/// catch before a container ever runs.
#[tokio::test]
async fn marking_uncollectible_moves_an_open_invoice_and_nothing_else() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    repositories
        .insert(&fixture_intent("pi_unc", "XAF"))
        .await?;
    open_invoice_for(&pool, "in_unc", "pi_unc").await?;

    let now = time::OffsetDateTime::now_utc();
    assert!(
        repositories
            .mark_uncollectible("merchant_b", "in_unc", now)
            .await?
            .not(),
        "another merchant's invoice is not theirs to write off"
    );
    assert!(
        repositories
            .mark_uncollectible("merchant_a", "in_unc", now)
            .await?,
        "an open invoice of this merchant's is written off"
    );
    assert_eq!(
        invoice_state(&pool, "in_unc").await?,
        ("uncollectible".to_owned(), 0, 5000),
        "written off is still owed — it is just never expected"
    );
    assert!(
        repositories
            .mark_uncollectible("merchant_a", "in_unc", now)
            .await?
            .not(),
        "uncollectible is terminal"
    );

    // No event, ever. `invoice.marked_uncollectible` is Stripe's own type and
    // deliberately outside migration `0036`'s vocabulary because nothing
    // writes it — this is the assertion that says so.
    assert_eq!(event_count(&pool, "in_unc").await?, 0);

    Ok(())
}

/// Runs `pay_invoice_out_of_band_in_tx` in a transaction of its own and
/// commits whatever it answered — a refusal writes nothing, so committing it
/// commits nothing, which is what lets the cases below assert on the pool.
async fn pay_out_of_band(
    repositories: &dyn Repositories,
    new: &vpay_db::NewManualPayment,
) -> anyhow::Result<vpay_db::OutOfBandPayment> {
    let outcome = repositories
        .transaction(|tx| {
            Box::pin(async move {
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(
                    tx.pay_invoice_out_of_band_in_tx(new).await?,
                ))
            })
        })
        .await
        .context("the out-of-band transaction must not fail")?;
    Ok(outcome.into_inner())
}

/// A `NewManualPayment` for `invoice_id`, as `vpay-api` would build it.
fn manual_payment(id: &str, merchant_id: &str, invoice_id: &str) -> vpay_db::NewManualPayment {
    let now = time::OffsetDateTime::now_utc();
    vpay_db::NewManualPayment {
        id: id.to_owned(),
        merchant_id: merchant_id.to_owned(),
        invoice_id: invoice_id.to_owned(),
        method: "cheque".to_owned(),
        reference: Some("Cheque 0042".to_owned()),
        received_at: now,
        recorded_at: now,
    }
}

/// `pay_invoice_out_of_band_in_tx` is a compare-and-swap on `open` **and**
/// on `NO_LIVE_INTENT`, the record's amount is the invoice's own, and nothing
/// reaches the ledger (RFC-0004 § 6, migration `0049`).
///
/// # Why the amount assertion is the one migration `0049` points at
///
/// `manual_payments.amount = invoices.amount_paid` is a cross-table fact no
/// CHECK can state. What guarantees it is that no caller supplies the amount:
/// the insert copies it off the invoice row the same transaction just paid.
/// `NewManualPayment` has no amount field, so the only way this assertion
/// could fail is the `INSERT … SELECT` copying the wrong column — which is
/// the mutation it exists for (copy `amount_remaining`, now `0`, and the
/// record reads `0` and `amount_positive` refuses it; copy a constant and the
/// equality below fails).
///
/// **The decisive mutations:** drop `AND {NO_LIVE_INTENT}` from the
/// compare-and-swap — the first call returns `Paid` while an intent is live;
/// drop the tenant filter — the foreign merchant's call returns `Paid`.
#[tokio::test]
async fn paying_out_of_band_records_the_invoices_own_amount_and_posts_nothing() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    repositories
        .insert(&fixture_intent("pi_oob", "XAF"))
        .await?;
    open_invoice_for(&pool, "in_oob", "pi_oob").await?;

    // A live intent refuses it — `requires_payment_method` is live.
    assert_eq!(
        pay_out_of_band(
            repositories.as_ref(),
            &manual_payment("mp_first", "merchant_a", "in_oob")
        )
        .await?,
        vpay_db::OutOfBandPayment::Refused,
        "a merchant cannot record cash while a payer may still be paying"
    );

    sqlx::query("UPDATE payment_intents SET status = 'canceled' WHERE id = 'pi_oob'")
        .execute(&pool)
        .await
        .context("cancelling the attempt")?;

    // Another merchant cannot, whatever the intent says.
    assert_eq!(
        pay_out_of_band(
            repositories.as_ref(),
            &manual_payment("mp_foreign", "merchant_b", "in_oob")
        )
        .await?,
        vpay_db::OutOfBandPayment::Refused,
        "the tenant filter is in the statement"
    );

    let vpay_db::OutOfBandPayment::Paid(paid) = pay_out_of_band(
        repositories.as_ref(),
        &manual_payment("mp_paid", "merchant_a", "in_oob"),
    )
    .await?
    else {
        panic!("an open invoice whose intent is canceled is paid out of band");
    };
    let (invoice, record) = *paid;

    assert_eq!(invoice.status, "paid");
    assert!(invoice.paid_out_of_band);
    assert_eq!((invoice.amount_paid, invoice.amount_remaining), (5000, 0));
    assert!(invoice.paid_at.is_some());
    assert_eq!(record.invoice_id, "in_oob");
    assert_eq!(
        (record.amount, record.currency_code.as_str()),
        (invoice.amount_paid, invoice.currency_code.as_str()),
        "the record's amount and currency are the invoice's own, copied by the insert"
    );
    assert_eq!(record.merchant_id, invoice.merchant_id);
    assert_eq!(record.livemode, invoice.livemode);
    assert_eq!(
        invoice_state(&pool, "in_oob").await?,
        ("paid".to_owned(), 5000, 0),
        "committed"
    );

    // The read the render path makes returns exactly that record, through
    // CrateStack.
    assert_eq!(
        vpay_db::Invoices::manual_payment_for_invoice(repositories.as_ref(), "in_oob").await?,
        Some(record.clone())
    );

    // Nothing reached the ledger: no money crossed `payer_clearing`.
    let (transactions, entries): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM ledger_transactions), (SELECT COUNT(*) FROM ledger_entries)",
    )
    .fetch_one(&pool)
    .await
    .context("counting ledger rows")?;
    assert_eq!(
        (transactions, entries),
        (0, 0),
        "an out-of-band payment posts nothing"
    );

    // Nor does this statement write the event — the caller does, in the same
    // transaction, because only `vpay-api` knows the wire shape.
    assert_eq!(event_count(&pool, "in_oob").await?, 0);

    // And it is once: a paid invoice refuses a second statement.
    assert_eq!(
        pay_out_of_band(
            repositories.as_ref(),
            &manual_payment("mp_again", "merchant_a", "in_oob")
        )
        .await?,
        vpay_db::OutOfBandPayment::Refused
    );
    let records: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM manual_payments WHERE invoice_id = 'in_oob'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(records, 1);

    Ok(())
}

/// An invoice paid out of band after its attempt was canceled **keeps naming
/// the canceled intent**, every CHECK admits the row, and nothing can move it
/// again through that intent.
///
/// The decision this pins (recorded in `docs/flows/invoices.md`): the payment
/// record survives the document, exactly as a voided invoice keeps its
/// intent. What makes it safe is that each path an intent could take to the
/// invoice is closed:
///
/// * the settlement's lookup (`find_open_by_intent`) needs `status = 'open'`,
///   so a settlement of that intent — impossible anyway, it is canceled —
///   would find no invoice to flip;
/// * `attach_intent` needs `open`, so no second attempt can be bound;
/// * the refund counter carries `AND NOT paid_out_of_band`, and migration
///   `0049`'s `paid_out_of_band_is_never_refunded` refuses the row if it did
///   not — asserted straight against the table here.
#[tokio::test]
async fn paying_out_of_band_keeps_the_canceled_intent_and_nothing_can_move_it_again()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    for id in ["pi_abandoned", "pi_late"] {
        repositories.insert(&fixture_intent(id, "XAF")).await?;
    }
    open_invoice_for(&pool, "in_cash", "pi_abandoned").await?;
    sqlx::query("UPDATE payment_intents SET status = 'canceled' WHERE id = 'pi_abandoned'")
        .execute(&pool)
        .await?;

    let outcome = pay_out_of_band(
        repositories.as_ref(),
        &manual_payment("mp_cash", "merchant_a", "in_cash"),
    )
    .await?;
    assert!(
        matches!(outcome, vpay_db::OutOfBandPayment::Paid(_)),
        "{outcome:?}"
    );

    let (status, intent, flag): (String, Option<String>, bool) = sqlx::query_as(
        "SELECT status, payment_intent_id, paid_out_of_band FROM invoices WHERE id = 'in_cash'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        (status.as_str(), intent.as_deref(), flag),
        ("paid", Some("pi_abandoned"), true),
        "the canceled attempt stays attached; only_a_live_invoice_has_an_intent forbids an \
         intent on a draft and nothing else"
    );

    assert!(
        vpay_db::Invoices::find_open_by_intent(repositories.as_ref(), "pi_abandoned")
            .await?
            .is_none(),
        "no settlement can find this invoice through the canceled intent"
    );
    assert!(
        repositories
            .attach_intent(
                "merchant_a",
                "in_cash",
                "pi_late",
                time::OffsetDateTime::now_utc()
            )
            .await?
            .is_none(),
        "a paid invoice takes no second attempt"
    );
    let refused = sqlx::query("UPDATE invoices SET amount_refunded = 1 WHERE id = 'in_cash'")
        .execute(&pool)
        .await;
    assert_eq!(
        refused
            .expect_err("a rail refund against a bill no rail collected is unstorable")
            .as_database_error()
            .and_then(|error| error.constraint()),
        Some("paid_out_of_band_is_never_refunded")
    );

    Ok(())
}

/// A settlement that is paying an invoice marks it paid and emits
/// `invoice.paid` — **in the settlement's own transaction**.
///
/// This is the whole of "marked paid in TX1". The intent event and the
/// invoice event are both in the backlog after one call, and the invoice row
/// is `paid` with nothing remaining.
#[tokio::test]
async fn apply_succeeded_pays_the_invoice_the_intent_was_for() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_invoiced",
        "ch_invoiced",
        "processing",
        "submitted",
    )
    .await?;
    open_invoice_for(&pool, "in_paid", "pi_invoiced").await?;

    let intent_data = json!({ "id": "pi_invoiced", "object": "payment_intent" });
    let invoice_data = json!({ "id": "in_paid", "object": "invoice", "status": "paid" });

    let settled = repositories
        .apply_succeeded(
            "ch_invoiced",
            Some("MTN-TXN-INV"),
            "evt_intent_paid",
            &intent_data,
            Some(vpay_db::InvoicePaidEvent {
                event_id: "evt_invoice_paid",
                data: &invoice_data,
            }),
        )
        .await
        .context("settling must succeed")?;
    assert!(settled.is_some(), "a live charge must settle");

    assert_eq!(
        invoice_state(&pool, "in_paid").await?,
        ("paid".to_owned(), 5000, 0),
        "the invoice is paid in full, committed"
    );

    // Both events, in the backlog, from one call.
    let pending = repositories.pending_page(10).await?;
    let types: Vec<&str> = pending
        .iter()
        .map(|event| event.event_type.as_str())
        .collect();
    assert!(
        types.contains(&"payment_intent.succeeded") && types.contains(&"invoice.paid"),
        "one settlement, two events: {types:?}"
    );

    let invoice_event = pending
        .iter()
        .find(|event| event.event_type == "invoice.paid")
        .context("the invoice event must be in the backlog")?;
    assert_eq!(invoice_event.object_id, "in_paid");
    assert_eq!(
        invoice_event.merchant_id, "merchant_a",
        "stamped from the invoice row the transaction wrote, not from the intent"
    );
    assert_eq!(invoice_event.data, invoice_data);

    // A second settlement of the same charge writes neither — the charge's
    // compare-and-swap answers `None` before `flip_invoice` is reached.
    let again = repositories
        .apply_succeeded(
            "ch_invoiced",
            None,
            "evt_intent_again",
            &intent_data,
            Some(vpay_db::InvoicePaidEvent {
                event_id: "evt_invoice_again",
                data: &invoice_data,
            }),
        )
        .await?;
    assert!(again.is_none(), "an already-settled charge settles nothing");
    assert_eq!(
        event_count(&pool, "in_paid").await?,
        1,
        "a repeat settlement emits no second invoice.paid"
    );

    Ok(())
}

/// A refund settlement records the amount on the invoice the refunded intent
/// paid, leaves the invoice `paid`, and emits nothing (issue #91, D5).
///
/// # What this is a claim about, and what it is not
///
/// It is a claim about `vpay_db::settlement`'s refund transaction and about
/// migration `0042`'s column. It is **not** a claim that a merchant can
/// refund anything: nothing settles a `pending` refund — the port has no
/// refund status read, so `POST /v1/refunds` (routed since 2026-09-16) never
/// reaches the settlement these cases call — and no rail has ever executed a
/// refund — `mtn_momo::refund` has made MTN's Disbursements `transfer` call
/// since 2026-09-15, against a product this repository has never called and
/// under no REAL MTN Disbursements credential (the e2e/demo stack's is a
/// WireMock stub), and `orange_money::refund` is a declared
/// `NotImplemented` token, not `Unsupported`. `docs/status.md` says so.
///
/// # The three properties
///
/// 1. `amount_refunded` moves and **nothing else does**: `status` is still
///    `paid`, `amount_paid` is still the whole bill and `amount_remaining` is
///    still `0`. That is the whole of D5 — a settled document must not start
///    claiming the payer owes it again, because `amount_remaining` is the
///    number `pay` mints an intent for.
/// 2. `invoice.paid` is not re-emitted. The count of events against the
///    invoice is still the one the payment wrote.
/// 3. A second settlement of the same refund writes nothing: the
///    compare-and-swap on `status = 'pending'` answers `None`, which is what
///    an at-least-once retry has to get.
///
/// **The decisive mutation:** change the increment in
/// `vpay_db::invoices::add_refund_for_intent_in_tx` from
/// `amount_refunded = amount_refunded + $2` to `amount_refunded = $2` — the
/// second-settlement assertion still passes (it writes nothing), but
/// `two_refunds_against_one_invoice_add_up` below fails, which is why that
/// case exists as well as this one.
#[tokio::test]
async fn a_refund_settlement_records_the_amount_and_leaves_the_invoice_paid() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_refunded",
        "ch_refunded",
        "processing",
        "submitted",
    )
    .await?;
    open_invoice_for(&pool, "in_refunded", "pi_refunded").await?;
    settle_invoice(
        repositories.as_ref(),
        "ch_refunded",
        "in_refunded",
        "refunded",
    )
    .await?;
    assert_eq!(
        invoice_state(&pool, "in_refunded").await?,
        ("paid".to_owned(), 5000, 0),
        "the fixture starts from a paid invoice"
    );
    let events_after_payment = event_count(&pool, "in_refunded").await?;

    pending_refund(repositories.as_ref(), "re_partial", "pi_refunded", 2000).await?;

    let settled = repositories
        .apply_refund_succeeded("re_partial")
        .await
        .context("settling the refund must succeed")?;
    let (refund, invoice) = settled.context("a pending refund settles")?;
    assert_eq!(refund.amount, 2000);
    assert_eq!(
        invoice.as_ref().map(|row| row.id.clone()).as_deref(),
        Some("in_refunded"),
        "the statement finds the invoice through the intent it was paying"
    );

    assert_eq!(refund_status(&pool, "re_partial").await?, "succeeded");
    assert_eq!(
        invoice_state(&pool, "in_refunded").await?,
        ("paid".to_owned(), 5000, 0),
        "a refund moves NOTHING but the refunded total: a settled bill must never start \
         claiming the payer owes it again"
    );
    assert_eq!(invoice_amount_refunded(&pool, "in_refunded").await?, 2000);
    assert_eq!(
        event_count(&pool, "in_refunded").await?,
        events_after_payment,
        "`invoice.paid` is not re-emitted: the invoice did not transition, and telling a \
         merchant a second time that a bill was settled would be a lie about a transition \
         that did not happen"
    );

    // A retry of the same refund. `None`, nothing written, no second
    // increment — the answer an at-least-once worker has to get.
    assert!(
        repositories
            .apply_refund_succeeded("re_partial")
            .await?
            .is_none(),
        "an already-settled refund settles nothing"
    );
    assert_eq!(invoice_amount_refunded(&pool, "in_refunded").await?, 2000);

    Ok(())
}

/// Two refunds against one invoice add up, and the second one that would take
/// the total past what was collected is refused by the database — **with the
/// refund left `pending`**.
///
/// # This is the abandon test for the refund transaction
///
/// The over-refund trips migration `0042`'s `refunded_at_most_paid` on the
/// *second* statement of the transaction, after the refund row has already
/// been flipped to `succeeded` inside it. The whole transaction rolls back,
/// so the refund is still `pending` and a retry finds it exactly where it
/// was.
///
/// **The decisive mutation:** move the `amount_refunded` write out of the
/// settlement transaction — commit the refund flip first and update the
/// invoice on the pool afterwards, which is the shape a worker hook would
/// take. The over-refund then leaves the refund `succeeded` with the
/// invoice's total unmoved, and the last two assertions below fail. That is
/// the permanent inconsistency the transaction exists to prevent: an invoice
/// has no poller, no sweep and no job that would ever notice.
///
/// **The second decisive mutation:** delete `refunded_at_most_paid` from
/// migration `0042` — the over-refund commits, and the invoice reports more
/// money given back than was ever taken.
#[tokio::test]
async fn two_refunds_against_one_invoice_add_up_and_an_over_refund_is_refused() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_twice",
        "ch_twice",
        "processing",
        "submitted",
    )
    .await?;
    open_invoice_for(&pool, "in_twice", "pi_twice").await?;
    settle_invoice(repositories.as_ref(), "ch_twice", "in_twice", "twice").await?;

    pending_refund(repositories.as_ref(), "re_one", "pi_twice", 3000).await?;
    pending_refund(repositories.as_ref(), "re_two", "pi_twice", 1500).await?;

    assert!(
        repositories
            .apply_refund_succeeded("re_one")
            .await?
            .is_some()
    );
    assert!(
        repositories
            .apply_refund_succeeded("re_two")
            .await?
            .is_some()
    );
    assert_eq!(
        invoice_amount_refunded(&pool, "in_twice").await?,
        4500,
        "the increment is an expression over the row's own column, so two refunds add up \
         rather than the second overwriting the first"
    );

    // 3000 + 1500 + 1000 = 5500 against a 5000 capture. The third is refused
    // **at create**, by `no_over_refund` on the intent, which is a statement
    // earlier than this case used to reach: RFC-0003 § 3 put the reservation
    // on `payment_intents` in the same transaction as the `refunds` row, so a
    // refund that cannot fit never becomes a row and no rail is ever called
    // for it.
    let over = vpay_db::Refunds::create(
        repositories.as_ref(),
        "merchant_a",
        &vpay_db::NewRefund {
            id: "re_three".to_owned(),
            payment_intent_id: "pi_twice".to_owned(),
            amount: 1000,
            reason: None,
            metadata: json!({}),
            provider_reference_id: uuid::Uuid::new_v4(),
        },
    )
    .await;
    assert!(
        matches!(&over, Err(vpay_db::DbError::OverRefund { payment_intent_id, .. })
            if payment_intent_id == "pi_twice"),
        "a refund past what was captured must fail closed at the database, not be clamped and \
         not be reported as a storage outage: {over:?}"
    );
    assert_eq!(
        invoice_amount_refunded(&pool, "in_twice").await?,
        4500,
        "and nothing of the refused refund reached the invoice either"
    );
    let rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM refunds WHERE payment_intent_id = 'pi_twice'")
            .fetch_one(&pool)
            .await
            .context("counting this intent's refunds")?;
    assert_eq!(
        rows, 2,
        "the refused create must roll back whole: its `refunds` row must not survive its failed \
         reservation"
    );

    // `refunded_at_most_paid` is now a BACKSTOP the write path cannot reach,
    // and that is a strengthening rather than a loss of coverage — so it is
    // asserted directly, in raw SQL, exactly as `postgres_smoke.rs` asserts
    // the constraints no writer can produce a row for. Without this, moving
    // the guard forward would have quietly left migration 0042's CHECK with
    // no test at all.
    let refused = sqlx::query(
        "UPDATE invoices SET amount_refunded = amount_refunded + 1000 WHERE id = 'in_twice'",
    )
    .execute(&pool)
    .await
    .expect_err("5500 given back against a 5000 bill must be refused");
    assert_eq!(
        refused
            .as_database_error()
            .and_then(|error| error.constraint()),
        Some("refunded_at_most_paid"),
        "the invoice's own over-refund guard must still fire: {refused}"
    );

    Ok(())
}

/// A refund settlement that cannot write its **last** statement writes none
/// of them: the refund is still `pending`, the intent's counters have not
/// moved, and no refund posting reached the ledger.
///
/// # Why this case exists, and what it replaces
///
/// Until RFC-0003 § 3 the case above carried this claim as a rider — "the
/// refund flip is INSIDE the transaction the invoice write aborted; a refund
/// recorded as settled against an invoice that could not be updated is a
/// permanent inconsistency nothing in vpay would ever notice". Moving the
/// over-refund guard forward to `Refunds::create` took the *provocation*
/// away, and the rider left with it: nothing then asserted that
/// `apply_refund_succeeded` is atomic.
///
/// That is the wrong direction for this change to have moved, because the
/// same change made the transaction **longer**. `apply_refund_succeeded`
/// flips the refund, then moves two counters on the intent
/// (`payment_intents::settle_refund_in_tx`), then touches the invoice, then
/// posts two ledger legs. A partial commit of that sequence is a refund the
/// merchant is told succeeded with no money recorded as returned, or a ledger
/// short one refund and invariant 2 wrong for that merchant forever.
///
/// # The provocation is deliberate, and it is a state the write path cannot
/// reach
///
/// `invoices.amount_refunded` is driven to the invoice's `amount_paid` with a
/// raw `UPDATE`, so the next legitimate refund trips `refunded_at_most_paid`.
/// The shipping path cannot produce that: `intent.amount` is
/// `invoice.amount_remaining` at `pay` time and `amount_paid` becomes
/// `amount_due`, so the intent's `no_over_refund` ceiling and the invoice's
/// are the same number and the intent's is checked first. Reaching the
/// backstop by hand is the only way to make the settlement fail *after* the
/// flip — which is exactly the failure this case is about, and asserting the
/// CHECK alone (as the case above does) says nothing about it.
#[tokio::test]
async fn a_refund_settlement_that_cannot_finish_rolls_back_the_flip_the_counters_and_the_posting()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_atomic",
        "ch_atomic",
        "processing",
        "submitted",
    )
    .await?;
    open_invoice_for(&pool, "in_atomic", "pi_atomic").await?;
    settle_invoice(repositories.as_ref(), "ch_atomic", "in_atomic", "atomic").await?;

    // The document is now recorded as having given back everything it
    // collected, while the *intent* has given back nothing — the disagreement
    // the write path cannot produce and this case needs.
    sqlx::query("UPDATE invoices SET amount_refunded = amount_paid WHERE id = 'in_atomic'")
        .execute(&pool)
        .await
        .context("driving the invoice to its own ceiling")?;

    pending_refund(repositories.as_ref(), "re_atomic", "pi_atomic", 2000).await?;
    assert_eq!(
        intent_refund_figures(&pool, "pi_atomic").await?,
        (0, 2000),
        "the reservation is held and nothing is refunded yet"
    );
    let postings_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .context("counting ledger transactions before the settlement")?;
    assert_eq!(postings_before, 1, "the capture, and nothing else yet");

    let outcome = repositories.apply_refund_succeeded("re_atomic").await;
    assert!(
        outcome.is_err(),
        "a settlement whose invoice write is refused must fail closed, not report success: \
         {outcome:?}"
    );

    // Every write the transaction made, asserted as rolled back — each one
    // separately, because a partial commit would satisfy any single check.
    assert_eq!(
        refund_status(&pool, "re_atomic").await?,
        "pending",
        "the `pending` -> `succeeded` flip is inside the transaction that aborted; a refund stored \
         as settled while nothing recorded the money leaving is a permanent inconsistency nothing \
         in vpay would ever notice"
    );
    assert_eq!(
        intent_refund_figures(&pool, "pi_atomic").await?,
        (0, 2000),
        "`settle_refund_in_tx` moved both counters inside the same transaction, so both must be \
         exactly where they were — invariant 3's left-hand side must not survive a rollback"
    );
    let postings_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ledger_transactions")
        .fetch_one(&pool)
        .await
        .context("counting ledger transactions after the refused settlement")?;
    assert_eq!(
        postings_after, 1,
        "and no refund posting reached the ledger: a posting that survived its settlement would \
         drive balance(merchant_payable) below what the merchant actually kept"
    );
    assert_eq!(
        vpay_db::Ledger::merchant_payable_balance(repositories.as_ref(), "merchant_a", "XAF")
            .await?,
        5000,
        "invariant 2: the merchant is still owed the whole capture"
    );

    // And the refund is exactly where a retry would find it: still cancellable
    // and still settleable once the document is fixed.
    sqlx::query("UPDATE invoices SET amount_refunded = 0 WHERE id = 'in_atomic'")
        .execute(&pool)
        .await
        .context("undoing the provocation")?;
    repositories
        .apply_refund_succeeded("re_atomic")
        .await?
        .context("the refund is still pending, so a retry must settle it")?;
    assert_eq!(
        intent_refund_figures(&pool, "pi_atomic").await?,
        (2000, 0),
        "the retry consumes the reservation it left untouched"
    );

    Ok(())
}

/// A refund against an intent that pays no invoice settles the refund and
/// touches nothing else — the normal case, and the one that must not be an
/// error.
///
/// Most intents have no invoice at all. `Ok(Some((refund, None)))` is what
/// says so; an `Err`, or a refusal to settle, would make every refund on the
/// ordinary payment path depend on an invoice existing.
#[tokio::test]
async fn a_refund_against_an_intent_with_no_invoice_settles_and_touches_nothing()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    succeeded_charge(repositories.as_ref(), "pi_plain", "ch_plain", "plain").await?;
    pending_refund(repositories.as_ref(), "re_plain", "pi_plain", 2500).await?;

    let (refund, invoice) = repositories
        .apply_refund_succeeded("re_plain")
        .await?
        .context("a pending refund settles whether or not it pays an invoice")?;
    assert_eq!(refund.id, "re_plain");
    assert!(
        invoice.is_none(),
        "no invoice is bound to this intent, and that is a normal answer rather than a refusal"
    );
    assert_eq!(refund_status(&pool, "re_plain").await?, "succeeded");

    Ok(())
}

/// A refund against an invoice that is **not** `paid` moves the refund and
/// leaves the document alone.
///
/// The compare-and-swap in `add_refund_for_intent_in_tx` is `status =
/// 'paid'`, and this is what it refuses: a `void` document collected nothing,
/// so `refunded_at_most_paid` would refuse the row anyway — the guard is what
/// makes the answer "there is nothing to record here" rather than an error a
/// retry would repeat forever.
///
/// **The decisive mutation:** drop `AND status = 'paid'` from that statement
/// — the settlement fails with a CHECK violation instead of answering `None`,
/// and the refund is stuck `pending` for good.
#[tokio::test]
async fn a_refund_against_an_unpaid_invoice_records_nothing_on_it() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    // The intent settles WITHOUT the `invoice.paid` half, so the document
    // stays `open` for the `UPDATE` below to void — while the intent is
    // `succeeded` and therefore refundable.
    succeeded_charge(repositories.as_ref(), "pi_void", "ch_void", "void").await?;
    open_invoice_for(&pool, "in_void", "pi_void").await?;
    sqlx::query("UPDATE invoices SET status = 'void', voided_at = now() WHERE id = 'in_void'")
        .execute(&pool)
        .await
        .context("voiding the invoice")?;

    pending_refund(repositories.as_ref(), "re_void", "pi_void", 1000).await?;
    let (_, invoice) = repositories
        .apply_refund_succeeded("re_void")
        .await?
        .context("the refund itself still settles")?;
    assert!(
        invoice.is_none(),
        "a document that collected nothing has nothing to give back"
    );
    assert_eq!(refund_status(&pool, "re_void").await?, "succeeded");
    assert_eq!(invoice_amount_refunded(&pool, "in_void").await?, 0);

    Ok(())
}

/// **The concurrency claim, measured.** Two refunds settling *at the same
/// time* against one invoice add up, and an over-refund is still refused —
/// by the statement, against the other transaction's committed value.
///
/// # Why this case exists beside the sequential one
///
/// `add_refund_for_intent_in_tx`'s doc comment, migration `0042`'s header,
/// `docs/reference/vpay-db.md` and `docs/flows/invoices.md` all make the same
/// claim in the same words: "two refunds settling concurrently add up … the
/// second blocks on the row lock and re-evaluates against the first's
/// committed value". Every other refund case in this file settles one refund
/// after another has returned, and a sequential case cannot tell a guard that
/// holds under contention from one that has simply never been contended —
/// which is `docs/plans/exp32-invoices-notes/opus-review.md`'s recorded
/// lesson about wire tests with sequential calls. Until this case existed the
/// claim was prose.
///
/// # The two pairs
///
/// * 3,000 and 1,500 against a 5,000 bill, `tokio::join!`ed: **both** commit
///   and the committed total is 4,500. A lost update is the failure this
///   rules out.
/// * 3,000 and 3,000 against a second 5,000 bill: **exactly one** commits.
///   The loser is refused by `refunded_at_most_paid` — evaluated against the
///   winner's committed 3,000, which is only true because the increment is an
///   expression over the row's own column — and is left `pending`, with its
///   `succeeded` flip rolled back inside the same transaction.
///
/// **The decisive mutations.** Change the increment in
/// `vpay_db::invoices::add_refund_for_intent_in_tx` to `amount_refunded = $2`
/// and the first pair commits 1,500 or 3,000 instead of 4,500. Compute the
/// new total in Rust from a `SELECT` earlier in the same transaction and the
/// second pair commits 6,000 against a 5,000 bill, because both reads saw
/// zero — the case the sequential one cannot fail on.
#[tokio::test]
async fn two_refunds_settling_concurrently_add_up_and_the_over_refund_still_loses()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    // Two invoices, and their ids are deliberately different lengths:
    // `open_invoice_for` derives the invoice number from `invoice_id.len()`,
    // and two same-length ids under one merchant collide on
    // `invoices_merchant_number_key` rather than proving anything about
    // refunds.
    for (intent, charge, invoice, suffix) in [
        ("pi_race", "ch_race", "in_race", "race"),
        ("pi_race_over", "ch_race_over", "in_race_over", "race_over"),
    ] {
        live_charge(
            repositories.as_ref(),
            intent,
            charge,
            "processing",
            "submitted",
        )
        .await?;
        open_invoice_for(&pool, invoice, intent).await?;
        settle_invoice(repositories.as_ref(), charge, invoice, suffix).await?;
        assert_eq!(
            invoice_state(&pool, invoice).await?,
            ("paid".to_owned(), 5000, 0),
            "each pair starts from a bill the settlement really paid"
        );
    }

    // Pair one: 3,000 + 1,500 = 4,500, which fits.
    pending_refund(repositories.as_ref(), "re_race_a", "pi_race", 3000).await?;
    pending_refund(repositories.as_ref(), "re_race_b", "pi_race", 1500).await?;
    let (first, second) = tokio::join!(
        repositories.apply_refund_succeeded("re_race_a"),
        repositories.apply_refund_succeeded("re_race_b"),
    );
    assert!(
        first.is_ok() && second.is_ok(),
        "two refunds that fit must both commit even when they race: {first:?} {second:?}"
    );
    assert_eq!(
        invoice_amount_refunded(&pool, "in_race").await?,
        4500,
        "the increment is an expression over the row's own column, so a concurrent pair adds \
         up; a total read first would have lost one of the two"
    );
    assert_eq!(refund_status(&pool, "re_race_a").await?, "succeeded");
    assert_eq!(refund_status(&pool, "re_race_b").await?, "succeeded");

    // Pair two: 3,000 + 3,000 against 5,000, **created** concurrently. Exactly
    // one may commit, and the one that does not is refused by the database
    // rather than clamped.
    //
    // The race moved forward one statement in RFC-0003 § 3. It used to be a
    // race between two *settlements* on the invoice's `refunded_at_most_paid`;
    // it is now a race between two *reservations* on the intent's
    // `no_over_refund`, which is earlier, is the guard
    // `docs/flows/ledger.md` § "When refunds post" names, and means the losing
    // refund never becomes a row at all rather than sitting `pending` waiting
    // for a retry that can never succeed.
    let c = vpay_db::NewRefund {
        id: "re_race_c".to_owned(),
        payment_intent_id: "pi_race_over".to_owned(),
        amount: 3000,
        reason: None,
        metadata: json!({}),
        provider_reference_id: uuid::Uuid::new_v4(),
    };
    let d = vpay_db::NewRefund {
        id: "re_race_d".to_owned(),
        ..c.clone()
    };
    let (left, right) = tokio::join!(
        vpay_db::Refunds::create(repositories.as_ref(), "merchant_a", &c),
        vpay_db::Refunds::create(repositories.as_ref(), "merchant_a", &d),
    );
    let winners = usize::from(left.is_ok()) + usize::from(right.is_ok());
    assert_eq!(
        winners, 1,
        "exactly one of two racing refunds that cannot both fit may be created: {left:?} {right:?}"
    );
    let loser = [&left, &right]
        .into_iter()
        .find_map(|outcome| outcome.as_ref().err())
        .context("exactly one refusal, asserted above")?;
    assert!(
        matches!(loser, vpay_db::DbError::OverRefund { .. }),
        "the loser must be refused by no_over_refund, evaluated against the winner's COMMITTED \
         reservation — which is the whole of the concurrency claim: {loser:?}"
    );

    // And the winner settles onto the invoice for its own amount and no more.
    let created: Vec<String> =
        sqlx::query_scalar("SELECT id FROM refunds WHERE payment_intent_id = 'pi_race_over'")
            .fetch_all(&pool)
            .await
            .context("reading the surviving refund")?;
    assert_eq!(
        created.len(),
        1,
        "the losing transaction must roll back whole: {created:?}"
    );
    let survivor = created.first().context("one row, asserted above")?;
    repositories
        .apply_refund_succeeded(survivor)
        .await?
        .context("the surviving refund is pending and must settle")?;
    assert_eq!(
        invoice_amount_refunded(&pool, "in_race_over").await?,
        3000,
        "the loser reached the invoice with nothing"
    );

    Ok(())
}

/// A settlement that fails **after** the invoice flip leaves the invoice
/// `open` and writes no `invoice.paid`.
///
/// This is the mutation the brief names: move the invoice flip out of TX1 —
/// into a second write after the commit, or onto the pool — and this case
/// goes red, because the invoice would be `paid` on a transaction that never
/// committed.
///
/// The failure is induced by replaying an `event_id` that is already taken,
/// which trips `events_pkey` on the **intent's** event — the statement after
/// `flip_invoice` in the transaction. It is a real error path (an at-least-once
/// worker retrying with a stored id) rather than a fault injected through a
/// seam that only exists for tests.
#[tokio::test]
async fn an_aborted_settlement_leaves_the_invoice_open_and_emits_nothing() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_aborted",
        "ch_aborted",
        "processing",
        "submitted",
    )
    .await?;
    open_invoice_for(&pool, "in_aborted", "pi_aborted").await?;

    // Take the id the settlement is about to use for the intent's event.
    sqlx::query(
        "INSERT INTO events (id, merchant_id, livemode, type, object_id, data) \
         VALUES ('evt_taken', 'merchant_a', false, 'payment_intent.processing', 'pi_other', \
                 '{}'::jsonb)",
    )
    .execute(&pool)
    .await
    .context("taking the event id")?;

    let invoice_data = json!({ "id": "in_aborted", "object": "invoice", "status": "paid" });
    let failed = repositories
        .apply_succeeded(
            "ch_aborted",
            None,
            "evt_taken",
            &json!({ "id": "pi_aborted" }),
            Some(vpay_db::InvoicePaidEvent {
                event_id: "evt_invoice_aborted",
                data: &invoice_data,
            }),
        )
        .await;
    assert!(
        failed.is_err(),
        "a replayed event id must abort the settlement"
    );

    assert_eq!(
        invoice_state(&pool, "in_aborted").await?,
        ("open".to_owned(), 0, 5000),
        "the invoice flip rolled back with the transaction it was in"
    );
    assert_eq!(
        event_count(&pool, "in_aborted").await?,
        0,
        "no invoice.paid describes a payment that did not commit"
    );
    assert_eq!(
        charge_state(&pool, "ch_aborted").await?,
        "submitted",
        "the charge is where a retry expects it"
    );

    Ok(())
}

/// A settlement whose invoice is no longer `open` writes **no**
/// `invoice.paid`, and the settlement itself still commits.
///
/// The compare-and-swap inside the transaction is what decides this — not the
/// worker's read, which is by then out of date. It is the fail-closed
/// direction: vpay would rather say nothing about an invoice than claim a
/// payment the row does not agree with.
#[tokio::test]
async fn a_settlement_whose_invoice_moved_emits_no_invoice_event() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_moved",
        "ch_moved",
        "processing",
        "submitted",
    )
    .await?;
    open_invoice_for(&pool, "in_moved", "pi_moved").await?;

    // Something voided it between the worker's read and the settlement.
    sqlx::query("UPDATE invoices SET status = 'void', voided_at = now() WHERE id = $1")
        .bind("in_moved")
        .execute(&pool)
        .await
        .context("voiding the invoice under the settlement")?;

    let settled = repositories
        .apply_succeeded(
            "ch_moved",
            None,
            "evt_moved",
            &json!({ "id": "pi_moved" }),
            Some(vpay_db::InvoicePaidEvent {
                event_id: "evt_invoice_moved",
                data: &json!({ "id": "in_moved", "object": "invoice", "status": "paid" }),
            }),
        )
        .await?;
    assert!(settled.is_some(), "the charge still settles");

    assert_eq!(
        invoice_state(&pool, "in_moved").await?.0,
        "void",
        "the invoice is left exactly as it was"
    );
    assert_eq!(
        event_count(&pool, "in_moved").await?,
        0,
        "no invoice.paid for an invoice that is not open"
    );
    assert_eq!(
        event_count(&pool, "pi_moved").await?,
        1,
        "the intent's own event is unaffected"
    );

    Ok(())
}

/// The push-rail settlement: a `submitted` charge on a `processing` intent.
/// Charge and intent both reach `succeeded`, `amount_received` becomes the
/// full amount, and **one** `payment_intent.succeeded` event is queued for
/// fan-out.
#[tokio::test]
async fn apply_succeeded_settles_a_submitted_charge_and_emits_one_event() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_push",
        "ch_push",
        "processing",
        "submitted",
    )
    .await?;

    let data = json!({ "id": "pi_push", "object": "payment_intent", "status": "succeeded" });
    let (charge, intent) = repositories
        .apply_succeeded(
            "ch_push",
            Some("MTN-TXN-4242"),
            "evt_push_succeeded",
            &data,
            None,
        )
        .await
        .context("settling must succeed")?
        .context("a live charge must settle")?;

    assert_eq!(charge.state, "succeeded");
    assert_eq!(charge.provider_txn_id.as_deref(), Some("MTN-TXN-4242"));
    assert_eq!(intent.status, "succeeded");
    assert_eq!(
        intent.amount_received, intent.amount,
        "a settled push-rail payment collected the whole amount"
    );
    assert_eq!(intent.amount_received, 5_000);

    assert_eq!(
        charge_state(&pool, "ch_push").await?,
        "succeeded",
        "committed, not just returned"
    );
    assert_eq!(event_count(&pool, "pi_push").await?, 1);

    let pending = repositories
        .pending_page(10)
        .await
        .context("the fan-out backlog must be readable")?;
    let event = pending
        .first()
        .context("the settlement's event must be in the backlog")?;
    assert_eq!(event.event_type, "payment_intent.succeeded");
    assert_eq!(event.object_id, "pi_push");
    assert_eq!(
        event.merchant_id, "merchant_a",
        "copied from the intent, not joined"
    );
    assert!(!event.livemode);
    assert_eq!(event.fanout_state, "pending");
    assert_eq!(
        event.data, data,
        "the wire object is snapshotted, not re-derived"
    );

    Ok(())
}

/// **The decisive test for the `from` label on a settlement**, and therefore
/// for the `RETURNING` sub-select `vpay_db::settlement` adds to the two
/// statements that take a charge terminal.
///
/// Those statements guard on a *set* of live states, so `from` cannot come
/// from the `WHERE` clause the way `mark_submitted`'s can. It comes from
/// `(SELECT prev.state FROM charges prev WHERE prev.id = charges.id)` in the
/// `RETURNING` list, which reads the statement's own snapshot and therefore
/// the state before the update. Break that — drop the sub-select, or let it
/// see the new row — and this reads `succeeded → succeeded`.
///
/// Two charges, two different starting rungs, in one recorder, so the label
/// is proven to follow the row rather than being a constant that happens to
/// be right once.
///
/// A plain `#[test]` with its own runtime, unlike every other case in this
/// file: `metrics::with_local_recorder` installs a **thread-local** recorder
/// and takes a synchronous closure, so the settlement has to be driven
/// inside that closure and on that thread. `#[tokio::test]` would put the
/// awaited work on a runtime whose worker threads cannot see the recorder,
/// and the scrape below would be empty — a test that passed by asserting on
/// a document nothing wrote.
#[test]
fn a_settlement_counts_the_transition_it_actually_made() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("a current-thread runtime builds")?;
    // The container's `Drop` calls `Handle::current()` to schedule its
    // teardown, so the runtime has to be *entered* on this thread and has to
    // outlive the container. Declaration order is what guarantees both:
    // locals drop in reverse, so the container goes first, then this guard,
    // then the runtime.
    let _entered = runtime.enter();

    let (_container, repositories, _pool) = runtime.block_on(async {
        let (container, repositories, pool) = migrated_postgres().await?;
        seed_reference_data(repositories.as_ref()).await?;
        live_charge(
            repositories.as_ref(),
            "pi_from_submitted",
            "ch_from_submitted",
            "processing",
            "submitted",
        )
        .await?;
        live_charge(
            repositories.as_ref(),
            "pi_from_pending",
            "ch_from_pending",
            "requires_action",
            "pending",
        )
        .await?;
        anyhow::Ok((container, repositories, pool))
    })?;

    // The shipping exporter under a *local* recorder: `set_global_recorder`
    // succeeds once per process, and this suite is 60-odd tests in one
    // binary under a plain `cargo test`.
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let data = json!({ "id": "x", "object": "payment_intent", "status": "succeeded" });

    let settled = metrics::with_local_recorder(&recorder, || {
        runtime.block_on(async {
            repositories
                .apply_succeeded("ch_from_submitted", None, "evt_from_submitted", &data, None)
                .await?;
            repositories
                .apply_failed(
                    "ch_from_pending",
                    "insufficient_funds",
                    "NOT_ENOUGH_FUNDS",
                    "The payment was declined (insufficient_funds).",
                    "evt_from_pending",
                    &data,
                )
                .await
        })
    });
    settled.context("settling must succeed")?;
    let scrape = handle.render();

    assert!(
        scrape.contains(
            r#"vpay_charge_transitions_total{provider="mtn_momo",from="submitted",to="succeeded"} 1"#
        ),
        "the previous-state sub-select must name the rung the charge came from:\n{scrape}"
    );
    assert!(
        scrape.contains(
            r#"vpay_charge_transitions_total{provider="mtn_momo",from="pending",to="failed"} 1"#
        ),
        "and it must follow the row rather than being a constant:\n{scrape}"
    );

    Ok(())
}

/// **The counter is a record of committed transitions.**
/// `charges::insert_for_intent` runs inside a caller's transaction, so a
/// second write in that transaction failing must leave
/// `vpay_charge_transitions_total` untouched — the charge does not exist.
///
/// This is the exact shape of the confirm path
/// (`vpay_api::v1::payment_intents::insert_charge`): open the charge, then
/// enqueue its poll job in the same transaction. Here the enqueue names a
/// `kind` outside migration 0021's `kind_is_known` CHECK, so Postgres aborts
/// the transaction — no test double, no injected failure, a real constraint
/// on a real database refusing a real write.
///
/// Both halves matter and the second is what stops this passing vacuously:
/// the rolled-back insert counts nothing, *and* the committed one counts
/// exactly one. Move `record_opened` back inside `insert_for_intent` and the
/// first assertion fails; delete the call from this test's own caller and the
/// second does.
///
/// The *production* caller is pinned somewhere else, and has to be: this
/// crate cannot see `vpay_api`. Deleting `charges::record_opened` from
/// `vpay_api::v1::payment_intents::insert_charge` — or
/// `record_left_submitting` from `persist_submitted` — fails
/// `a_confirmed_payment_is_driven_to_succeeded_and_the_merchant_sees_it`
/// (`backends/tests/integration/tests/worker_e2e.rs`), which scrapes the
/// running server's `/metrics` and asserts all four edges of one charge's
/// walk. That is the cost of moving the recording out to the commit's owner,
/// and it is paid rather than assumed: verified by deleting the call and
/// watching that test fail on the `from="",to="submitting"` edge.
///
/// A plain `#[test]` with its own current-thread runtime, for the reason
/// `a_settlement_counts_the_transition_it_actually_made` gives above.
#[test]
fn a_rolled_back_charge_insert_counts_nothing_and_a_committed_one_counts_once() -> anyhow::Result<()>
{
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("a current-thread runtime builds")?;
    let _entered = runtime.enter();

    let (_container, repositories, _pool) = runtime.block_on(async {
        let (container, repositories, pool) = migrated_postgres().await?;
        seed_reference_data(repositories.as_ref()).await?;
        repositories
            .insert(&fixture_intent("pi_rolled_back", "XAF"))
            .await?;
        repositories
            .insert(&fixture_intent("pi_committed", "XAF"))
            .await?;
        anyhow::Ok((container, repositories, pool))
    })?;

    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();

    let rolled_back = metrics::with_local_recorder(&recorder, || {
        runtime.block_on(async {
            let charge = repositories
                .transaction(|tx| {
                    Box::pin(async move {
                        let charge = tx
                            .insert_for_intent(&fixture_charge("ch_rolled_back", "pi_rolled_back"))
                            .await
                            .context("the insert itself must succeed")?;
                        // The confirm path's second write, with a kind the
                        // CHECK refuses.
                        let enqueued = tx
                            .enqueue_in_tx(
                                "not_a_job_kind",
                                "poll:ch_rolled_back",
                                &json!({ "charge_id": "ch_rolled_back" }),
                                std::time::Duration::ZERO,
                            )
                            .await;
            assert!(
                enqueued.is_err(),
                "`kind_is_known` must refuse this write, or the transaction never aborts \
                 and this test proves nothing"
            );
                        Ok::<_, anyhow::Error>(TxOutcome::Abandon(charge))
                    })
                })
                .await?
                .into_inner();
            anyhow::Ok(charge)
        })
    })?;
    assert_eq!(rolled_back.state, "submitting");

    let scrape = handle.render();
    assert!(
        !scrape.contains("vpay_charge_transitions_total"),
        "a charge whose transaction rolled back must not appear in the counter:\n{scrape}"
    );
    assert!(
        runtime
            .block_on(repositories.get_for_intent("pi_rolled_back"))?
            .is_none(),
        "the rollback must have removed the row — otherwise the assertion above is \
         about a charge that still exists"
    );

    // The committed half, in a second recorder so the first render stays a
    // statement about the rollback alone.
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        runtime.block_on(async {
            let charge = repositories
                .transaction(|tx| {
                    Box::pin(async move {
                        let charge = tx
                            .insert_for_intent(&fixture_charge("ch_committed", "pi_committed"))
                            .await?;
                        tx.enqueue_in_tx(
                            "poll_charge",
                            "poll:ch_committed",
                            &json!({ "charge_id": "ch_committed" }),
                            std::time::Duration::ZERO,
                        )
                        .await?;
                        Ok::<_, anyhow::Error>(TxOutcome::Commit(charge))
                    })
                })
                .await?
                .into_inner();
            repositories.record_opened(&charge);
            anyhow::Ok(())
        })
    })?;

    let scrape = handle.render();
    assert!(
        scrape.contains(
            r#"vpay_charge_transitions_total{provider="mtn_momo",from="",to="submitting"} 1"#
        ),
        "a committed charge is still counted, exactly once:\n{scrape}"
    );

    Ok(())
}

/// The redirect-rail settlement: a `pending` charge on a `requires_action`
/// intent. `requires_action → succeeded` is a legal settlement precisely
/// because the payer acting at the rail is what the status means; the guard
/// names both confirmed statuses for that reason.
#[tokio::test]
async fn apply_succeeded_settles_a_pending_charge_from_a_requires_action_intent()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_redirect",
        "ch_redirect",
        "requires_action",
        "pending",
    )
    .await?;

    let (charge, intent) = repositories
        .apply_succeeded(
            "ch_redirect",
            None,
            "evt_redirect_succeeded",
            &json!({ "id": "pi_redirect" }),
            None,
        )
        .await?
        .context("a pending charge on a requires_action intent must settle")?;

    assert_eq!(charge.state, "succeeded");
    assert_eq!(
        charge.provider_txn_id, None,
        "a rail that named no transaction id leaves the column NULL rather than inventing one"
    );
    assert_eq!(intent.status, "succeeded");
    assert_eq!(intent.amount_received, 5_000);
    assert_eq!(event_count(&pool, "pi_redirect").await?, 1);

    Ok(())
}

/// Re-running a settled job — the normal outcome when a worker dies between
/// committing the settlement and deleting its job — must change nothing and
/// must not queue a second webhook.
#[tokio::test]
async fn a_second_apply_succeeded_returns_none_and_writes_no_second_event() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_twice",
        "ch_twice",
        "processing",
        "submitted",
    )
    .await?;

    repositories
        .apply_succeeded(
            "ch_twice",
            Some("TXN-1"),
            "evt_first",
            &json!({ "id": "pi_twice" }),
            None,
        )
        .await?
        .context("the first settlement must fire")?;

    let second = repositories
        .apply_succeeded(
            "ch_twice",
            Some("TXN-2"),
            "evt_second",
            &json!({ "id": "pi_twice" }),
            None,
        )
        .await
        .context("a re-run must not error — it is a normal outcome, not a failure")?;
    assert!(
        second.is_none(),
        "an already-settled charge reports nothing to do"
    );

    assert_eq!(
        event_count(&pool, "pi_twice").await?,
        1,
        "a second event would be a second webhook for one payment, under a different evt_ id \
         that a merchant deduping on it cannot catch"
    );

    let txn: Option<String> =
        sqlx::query_scalar("SELECT provider_txn_id FROM charges WHERE id = $1")
            .bind("ch_twice")
            .fetch_one(&pool)
            .await
            .context("re-reading the charge must succeed")?;
    assert_eq!(
        txn.as_deref(),
        Some("TXN-1"),
        "the re-run overwrote nothing"
    );

    Ok(())
}

/// A decline the poll discovered: the charge goes terminal, and the intent
/// goes *back* to `requires_payment_method` carrying the error pair — the
/// transition `docs/flows/payment-lifecycle.md` describes and that
/// `record_payment_error` deliberately does not perform.
#[tokio::test]
async fn apply_failed_returns_the_intent_to_requires_payment_method_with_the_error_pair()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_declined",
        "ch_declined",
        "processing",
        "pending",
    )
    .await?;

    let (charge, intent) = repositories
        .apply_failed(
            "ch_declined",
            "payer_declined",
            "PAYER_REJECTED: the payer declined the prompt",
            "The payer declined the payment request.",
            "evt_declined",
            &json!({ "id": "pi_declined", "status": "requires_payment_method" }),
        )
        .await?
        .context("a live charge must be failable")?;

    assert_eq!(charge.state, "failed");
    assert_eq!(charge.failure_code.as_deref(), Some("payer_declined"));
    assert_eq!(
        charge.failure_raw.as_deref(),
        Some("PAYER_REJECTED: the payer declined the prompt"),
        "the rail's own words survive"
    );
    assert_eq!(
        intent.status, "requires_payment_method",
        "there is no `failed` intent status — the diagram's failed box is this status plus the \
         error pair"
    );
    assert_eq!(
        intent.last_payment_error_code.as_deref(),
        Some("payer_declined")
    );
    assert_eq!(
        intent.last_payment_error_message.as_deref(),
        Some("The payer declined the payment request."),
    );
    assert_eq!(intent.amount_received, 0, "nothing was collected");

    let pending = repositories.pending_page(10).await?;
    let event = pending
        .first()
        .context("the failure must be queued for fan-out")?;
    assert_eq!(event.event_type, "payment_intent.payment_failed");
    assert_eq!(event_count(&pool, "pi_declined").await?, 1);

    assert!(
        repositories
            .apply_failed(
                "ch_declined",
                "payer_declined",
                "raw",
                "message",
                "evt_declined_again",
                &json!({ "id": "pi_declined" }),
            )
            .await?
            .is_none(),
        "a charge that is already terminal reports nothing to do"
    );
    assert_eq!(event_count(&pool, "pi_declined").await?, 1);

    Ok(())
}

/// The settlement of a confirm that crashed before it could move the intent.
///
/// `confirm` commits the charge and its poll job in one transaction *before*
/// calling the rail, and moves the intent only afterwards, in
/// `persist_submitted` (`vpay_api::v1::payment_intents`,
/// `docs/flows/crash-safety.md`). So all three of that document's kill points
/// leave exactly this pairing: a live charge against an intent that still
/// reads `requires_payment_method`.
///
/// This case is the one that caught the bug. While the intent guard named
/// only `processing`/`requires_action`, the charge compare-and-swap fired,
/// the intent write matched nothing, and the settlement raised
/// `WriteMatchedNoRow` — `Category::Internal`, `Retry::Never`,
/// `Decision::DeadLetter`. The charge the rail had just collected was left
/// live with its poll job parked at `run_at = 'infinity'`, and the merchant's
/// intent said no payment had ever been attempted. Reverting
/// `SETTLEABLE_STATUSES` to the two confirmed statuses turns this test back
/// into that failure, which is what makes it worth its container.
///
/// The charge is the record of whether a confirm happened; the intent's
/// status is not. The compare-and-swap above has already proven a live charge
/// exists, and only a confirm writes one.
#[tokio::test]
async fn a_settlement_after_a_crashed_confirm_still_moves_the_intent() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_crashed",
        "ch_crashed",
        "requires_payment_method",
        "submitted",
    )
    .await?;

    let (charge, intent) = repositories
        .apply_succeeded(
            "ch_crashed",
            Some("TXN-CRASHED"),
            "evt_crashed",
            &json!({ "id": "pi_crashed", "status": "succeeded" }),
            None,
        )
        .await
        .context("a crashed confirm's charge must be settleable, not a WriteMatchedNoRow")?
        .context("the live charge must settle")?;

    assert_eq!(charge.state, "succeeded");
    assert_eq!(charge.provider_txn_id.as_deref(), Some("TXN-CRASHED"));
    assert_eq!(
        intent.status, "succeeded",
        "the intent must move even though the confirm never moved it out of \
         requires_payment_method"
    );
    assert_eq!(
        intent.amount_received, intent.amount,
        "amount_received is written by the same statement, whatever the intent's previous \
         status was"
    );
    assert_eq!(
        charge_state(&pool, "ch_crashed").await?,
        "succeeded",
        "committed, not just returned"
    );
    assert_eq!(event_count(&pool, "pi_crashed").await?, 1);

    Ok(())
}

/// The same crash, declined instead of paid: the status does not move (it is
/// already `requires_payment_method`) and the write is the error pair alone —
/// but it must still count as **applied**.
///
/// Zero rows matched is what `vpay_db::settlement` reports as a broken
/// invariant, and one row matched with nothing to change is not that. The
/// distinction is the whole difference between "the merchant is told why the
/// payment failed" and "the poll job is parked forever".
#[tokio::test]
async fn a_decline_after_a_crashed_confirm_stamps_the_error_without_moving_the_status()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_crash_declined",
        "ch_crash_declined",
        "requires_payment_method",
        "submitted",
    )
    .await?;

    let (charge, intent) = repositories
        .apply_failed(
            "ch_crash_declined",
            "insufficient_funds",
            "NOT_ENOUGH_FUNDS",
            "The payer's account did not have enough funds.",
            "evt_crash_declined",
            &json!({ "id": "pi_crash_declined", "status": "requires_payment_method" }),
        )
        .await
        .context("a crashed confirm's decline must apply, not raise WriteMatchedNoRow")?
        .context("the live charge must fail")?;

    assert_eq!(charge.state, "failed");
    assert_eq!(charge.failure_code.as_deref(), Some("insufficient_funds"));
    assert_eq!(
        intent.status, "requires_payment_method",
        "there was nowhere to move it: that is already the status a decline returns to"
    );
    assert_eq!(
        intent.last_payment_error_code.as_deref(),
        Some("insufficient_funds"),
        "the error pair is the entire write here, and it is what the merchant reads"
    );
    assert!(intent.last_payment_error_message.is_some());
    assert_eq!(event_count(&pool, "pi_crash_declined").await?, 1);

    Ok(())
}

/// The intent half of the settlement is a compare-and-swap too, and it is
/// the one that keeps a broken database from becoming a wrong balance: a
/// live charge against an intent that is already `succeeded` is an invariant
/// violation, and the settlement refuses it outright rather than settling the
/// same intent a second time.
///
/// # Why `succeeded` and no longer `canceled`
///
/// Until 2026-11-17 this case staged a live charge on a `canceled` intent and
/// called that pairing "genuinely unreachable": `cancel_in_tx`'s `NOT EXISTS`
/// refuses to cancel an intent with a live charge. It is reachable. A
/// confirm's charge insert that waits on a cancel's row lock commits onto the
/// `canceled` intent (migration `0054`; see
/// [`charge_opened_onto_a_canceled_intent`]), and issue #96 decided that
/// pairing is **parked** in `requires_review` rather than rolled back
/// ([`a_settlement_onto_a_canceled_intent_parks_the_charge_for_review_once`]).
/// `succeeded` is the one status outside `SETTLEABLE_STATUSES` that is still
/// unreachable ("one charge per intent, forever"), so it is what this case
/// stages now, and it must still page. The parking must not swallow it.
///
/// The whole transaction must roll back: the charge stays live, no event is
/// queued, and the charge is **not** parked, so a retry finds exactly the
/// state it expects.
#[tokio::test]
async fn apply_succeeded_refuses_a_succeeded_intent_and_commits_nothing() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    // Not reachable through the API (one charge per intent, and a settled
    // intent's charge is terminal), which is the point: this is the shape a
    // bug elsewhere would present, and it must neither settle nor park.
    live_charge(
        repositories.as_ref(),
        "pi_broken",
        "ch_broken",
        "succeeded",
        "submitted",
    )
    .await?;

    let error = repositories
        .apply_succeeded(
            "ch_broken",
            Some("TXN-BROKEN"),
            "evt_broken",
            &json!({ "id": "pi_broken" }),
            None,
        )
        .await
        .expect_err("settling against a succeeded intent must not report success");
    assert!(
        matches!(
            error,
            vpay_db::DbError::WriteMatchedNoRow {
                table: "payment_intents",
                ..
            }
        ),
        "the refusal must name the row that did not move, and classify as Internal: {error}"
    );

    assert_eq!(
        charge_state(&pool, "ch_broken").await?,
        "submitted",
        "the charge half must have rolled back with the rest, and must not be parked: \
         `requires_review` is for a canceled intent only"
    );
    let status: String =
        sqlx::query_scalar("SELECT status::TEXT FROM payment_intents WHERE id = $1")
            .bind("pi_broken")
            .fetch_one(&pool)
            .await
            .context("re-reading the intent must succeed")?;
    assert_eq!(status, "succeeded", "the intent must not have moved");
    assert_eq!(
        event_count(&pool, "pi_broken").await?,
        0,
        "and nothing may be announced"
    );

    Ok(())
}

/// **A known open hole, pinned so that changing it is a decision.** A rail
/// *decline* for a live charge whose intent a cancel already withdrew still
/// rolls the whole of `apply_failed` back with
/// [`vpay_db::DbError::WriteMatchedNoRow`] on `payment_intents`.
///
/// It is the sibling of
/// [`a_settlement_onto_a_canceled_intent_parks_the_charge_for_review_once`].
/// It is produced by the same cancel-and-confirm race
/// ([`charge_opened_onto_a_canceled_intent`]), and `fail_after_submission`'s
/// guard refuses `canceled` exactly as `succeed_after_submission`'s does.
/// Issue #96 decided what happens when the rail says the money **moved**. It
/// decided nothing about a decline, where no money moved. So this path was
/// left as it was, and `docs/status/backend.md` (the `requires_review` row,
/// item 4 of "four things this does not do") records it as open.
///
/// What it does today, asserted rather than described:
///
/// * the answer is `WriteMatchedNoRow` on `payment_intents`, which
///   classifies as `Category::Internal`: `Severity::Page` and
///   `Retry::Never`. The worker therefore pages and dead-letters the poll
///   job (`vpay_worker::JobError::decision`: `Retry::Never` →
///   `Decision::DeadLetter`);
/// * the charge half rolls back with it, so the charge is still live
///   (`submitted`) with no `failure_code`, and is **not** parked;
/// * the intent stays `canceled`, and the merchant's only event is still
///   `payment_intent.canceled`.
///
/// If a future change gives this case an outcome of its own (fail the charge
/// and leave the intent, say), this test is meant to fail, and to be
/// rewritten in the same change as the status row that calls the hole open.
#[tokio::test]
async fn apply_failed_onto_a_canceled_intent_still_rolls_back_and_pages() -> anyhow::Result<()> {
    use vpay_core::Classify as _;

    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    charge_opened_onto_a_canceled_intent(&repositories, "pi_declined_late", "ch_declined_late")
        .await?;

    let error = repositories
        .apply_failed(
            "ch_declined_late",
            "payer_declined",
            "APPROVAL_REJECTED",
            "The payer declined the payment.",
            "evt_declined_late",
            &json!({ "id": "pi_declined_late" }),
        )
        .await
        .expect_err("today a decline onto a canceled intent is refused, not recorded");
    assert!(
        matches!(
            error,
            vpay_db::DbError::WriteMatchedNoRow {
                table: "payment_intents",
                ..
            }
        ),
        "the refusal names the intent that did not move: {error}"
    );
    assert_eq!(error.category(), vpay_core::Category::Internal);
    assert_eq!(
        error.severity(),
        vpay_core::Severity::Page,
        "it pages, which is the only signal this case produces today"
    );
    assert_eq!(
        error.retry(),
        vpay_core::Retry::Never,
        "and the worker dead-letters the job rather than retrying it"
    );

    assert_eq!(
        charge_state(&pool, "ch_declined_late").await?,
        "submitted",
        "the charge half rolled back with the rest, and a decline is not parked"
    );
    let failure_code: Option<String> =
        sqlx::query_scalar("SELECT failure_code FROM charges WHERE id = $1")
            .bind("ch_declined_late")
            .fetch_one(&pool)
            .await
            .context("re-reading the charge's failure code")?;
    assert_eq!(failure_code, None, "nothing of the decline was kept");
    let status: String = sqlx::query_scalar("SELECT status FROM payment_intents WHERE id = $1")
        .bind("pi_declined_late")
        .fetch_one(&pool)
        .await
        .context("re-reading the intent")?;
    assert_eq!(status, "canceled");
    assert_eq!(
        events_about(&pool, "pi_declined_late").await?,
        vec!["payment_intent.canceled".to_owned()],
        "no payment_failed is written for an intent the merchant was told is canceled"
    );

    Ok(())
}

/// The non-terminal rungs of the poll ladder are a compare-and-swap on the
/// state the caller believed the charge was in, so a job running twice
/// cannot walk a charge backwards.
#[tokio::test]
async fn set_live_state_moves_a_charge_only_from_the_expected_state() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_live",
        "ch_live",
        "processing",
        "submitted",
    )
    .await?;

    assert!(
        !repositories
            .set_live_state("ch_live", "pending", "unresolved")
            .await?,
        "a swap from a state the charge is not in must not fire"
    );
    assert_eq!(charge_state(&pool, "ch_live").await?, "submitted");

    assert!(
        repositories
            .set_live_state("ch_live", "submitted", "pending")
            .await?,
        "the expected state swaps"
    );
    assert_eq!(charge_state(&pool, "ch_live").await?, "pending");

    assert!(
        !repositories
            .set_live_state("ch_live", "submitted", "pending")
            .await?,
        "re-running the same swap is a no-op, not a second move"
    );

    Ok(())
}

/// The read the worker polls with carries **Postgres' own clock** beside the
/// row, and the age that pair implies moves with `created_at`.
///
/// Everything the worker decides about a `submitting` charge is that age:
/// whether the state is evidence of a crash or of a confirm still inside its
/// rail call (`vpay_worker::recovery_step`, sixty seconds), and whether the
/// charge is past the 24-hour escalation horizon. `created_at` is written by
/// Postgres; before this method existed the other operand was the worker
/// host's `OffsetDateTime::now_utc()`, so the subtraction spanned two clocks
/// and a worker running a minute fast measured every charge as a minute
/// older than it was. Both halves come off one statement now, which is what
/// this asserts — and the second half asserts the answer is a real
/// measurement rather than a constant: move `created_at` back by a minute and
/// a second, and the age moves with it, across the window the worker's guard
/// compares against.
#[tokio::test]
async fn the_charge_read_carries_the_databases_own_clock_beside_the_row() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_as_of",
        "ch_as_of",
        "processing",
        "submitting",
    )
    .await?;

    let as_of = Charges::get_by_id_as_of(repositories.as_ref(), "ch_as_of")
        .await?
        .context("the charge must be readable by its own id")?;
    assert_eq!(
        Some(&as_of.charge),
        Charges::get_by_id(repositories.as_ref(), "ch_as_of")
            .await?
            .as_ref(),
        "`get_by_id` is this read with the clock dropped; two statements that answered \
         with different rows would be the drift the delegation exists to prevent"
    );

    let fresh = as_of.db_now - as_of.charge.created_at;
    assert!(
        fresh >= time::Duration::ZERO && fresh < time::Duration::seconds(5),
        "a charge opened a moment ago must read as seconds old; got {fresh}"
    );

    // The same lever the integration suite's `age_the_crash` pulls, and the
    // one number the recovery guard compares against: a minute and a second.
    sqlx::query("UPDATE charges SET created_at = now() - INTERVAL '61 seconds' WHERE id = $1")
        .bind("ch_as_of")
        .execute(&pool)
        .await
        .context("backdating the charge")?;

    let aged = Charges::get_by_id_as_of(repositories.as_ref(), "ch_as_of")
        .await?
        .context("the backdated charge must still be readable")?;
    let age = aged.db_now - aged.charge.created_at;
    assert!(
        age >= time::Duration::seconds(61) && age < time::Duration::seconds(66),
        "the age must be the database's own measurement of `now() - created_at`; got {age}"
    );

    Ok(())
}

/// The recovery table reads the *latest* submit, ignoring the poll ladder's
/// own `query_status` rows — and reads the `status_code`/`responded_at` pair
/// that tells it whether an answer was ever received.
#[tokio::test]
async fn latest_submit_attempt_returns_the_newest_submit_and_ignores_query_status()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_attempts",
        "ch_attempts",
        "processing",
        "submitting",
    )
    .await?;

    assert!(
        repositories
            .latest_submit_attempt("ch_attempts")
            .await?
            .is_none(),
        "a charge whose rail was never called has no attempt — the resubmit branch"
    );

    let charge = Charges::get_by_id(repositories.as_ref(), "ch_attempts")
        .await?
        .context("the charge must be readable by its own id")?;

    repositories
        .insert_pending(
            "ch_attempts",
            "mtn_momo",
            "submit",
            charge.provider_reference_id,
            1,
        )
        .await?;
    let second = repositories
        .insert_pending(
            "ch_attempts",
            "mtn_momo",
            "submit",
            charge.provider_reference_id,
            2,
        )
        .await?;
    // Inserted *last*, and must still not win: the recovery table asks about
    // submits, and a poll of a charge that was never answered would otherwise
    // hide the unanswered submit behind its own row.
    repositories
        .insert_pending(
            "ch_attempts",
            "mtn_momo",
            "query_status",
            charge.provider_reference_id,
            1,
        )
        .await?;

    let latest = repositories
        .latest_submit_attempt("ch_attempts")
        .await?
        .context("the submit attempts must be visible")?;
    assert_eq!(latest.id, second, "the newest submit wins");
    assert_eq!(latest.attempt, 2);
    assert_eq!(latest.provider_reference_id, charge.provider_reference_id);
    assert_eq!(
        (latest.status_code, latest.responded_at),
        (None, None),
        "no answer was received — the pair the poll branch keys on"
    );

    repositories
        .record_response(second, Some(202), None)
        .await?;
    let answered = repositories
        .latest_submit_attempt("ch_attempts")
        .await?
        .context("the attempt must still be there")?;
    assert_eq!(answered.status_code, Some(202));
    assert!(
        answered.responded_at.is_some(),
        "response_is_paired holds in both directions"
    );

    Ok(())
}

/// The backstop scan sees live charges that have gone quiet, and nothing
/// else: not a terminal charge, and not one that moved a moment ago.
#[tokio::test]
async fn live_charges_stale_since_honours_the_cutoff_and_the_live_state_set() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    live_charge(
        repositories.as_ref(),
        "pi_a",
        "ch_stale_old",
        "processing",
        "submitted",
    )
    .await?;
    live_charge(
        repositories.as_ref(),
        "pi_b",
        "ch_stale_older",
        "processing",
        "pending",
    )
    .await?;
    live_charge(
        repositories.as_ref(),
        "pi_c",
        "ch_terminal",
        "succeeded",
        "succeeded",
    )
    .await?;
    live_charge(
        repositories.as_ref(),
        "pi_d",
        "ch_recent",
        "processing",
        "submitted",
    )
    .await?;

    for (id, minutes) in [
        ("ch_stale_old", 20),
        ("ch_stale_older", 60),
        ("ch_terminal", 60),
    ] {
        sqlx::query(
            "UPDATE charges SET updated_at = now() - make_interval(mins => $2) WHERE id = $1",
        )
        .bind(id)
        .bind(minutes)
        .execute(&pool)
        .await
        .context("backdating the charge must succeed")?;
    }

    // A window, not an instant: measured back from the database's `now()`,
    // the clock that wrote `updated_at` (ADR-0026).
    let window = std::time::Duration::from_secs(10 * 60);
    let stale = repositories.live_charges_stale_since(window, 10).await?;

    assert_eq!(
        stale,
        vec!["ch_stale_older".to_owned(), "ch_stale_old".to_owned()],
        "oldest first, terminal charges excluded, and a charge that moved inside the window left \
         alone"
    );

    assert_eq!(
        repositories.live_charges_stale_since(window, 1).await?,
        vec!["ch_stale_older".to_owned()],
        "the limit bounds the page"
    );

    Ok(())
}

/// `provider_txn_id` round-trips through the settlement transaction, and the
/// `provider_txn_id_length` CHECK refuses the two values that would be lies:
/// an empty string (reads as "there is an identifier", carries none) and an
/// unbounded blob from a misparsed response. Both must roll the settlement
/// back rather than half-applying it.
#[tokio::test]
async fn provider_txn_id_round_trips_and_its_check_refuses_empty_and_over_long()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_txn",
        "ch_txn",
        "processing",
        "submitted",
    )
    .await?;

    for bad in ["", &"9".repeat(129)] {
        let error = repositories
            .apply_succeeded(
                "ch_txn",
                Some(bad),
                "evt_txn_bad",
                &json!({ "id": "pi_txn" }),
                None,
            )
            .await
            .expect_err("the CHECK must refuse this transaction id");
        assert!(
            matches!(error, vpay_db::DbError::Query(_)),
            "a CHECK violation is a vpay bug, not a merchant's: {error}"
        );
        assert_eq!(
            charge_state(&pool, "ch_txn").await?,
            "submitted",
            "the refused settlement must leave the charge exactly where a retry expects it"
        );
        assert_eq!(event_count(&pool, "pi_txn").await?, 0);
    }

    repositories
        .apply_succeeded(
            "ch_txn",
            Some("0123456789"),
            "evt_txn_ok",
            &json!({ "id": "pi_txn" }),
            None,
        )
        .await?
        .context("a well-formed transaction id must settle")?;

    let charge = Charges::get_by_id(repositories.as_ref(), "ch_txn")
        .await?
        .context("the charge must be readable")?;
    assert_eq!(charge.provider_txn_id.as_deref(), Some("0123456789"));

    Ok(())
}

/// The worker's unscoped read of an intent: it is reached from a charge's
/// foreign key, so there is no merchant to scope by — and it must still
/// answer `None` for an id that names nothing, rather than erroring, because
/// the caller turns that into a poisoned job with a name in it.
#[tokio::test]
async fn payment_intents_get_by_id_reads_without_a_merchant_scope() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;
    live_charge(
        repositories.as_ref(),
        "pi_unscoped",
        "ch_unscoped",
        "processing",
        "submitted",
    )
    .await?;

    let row = PaymentIntents::get_by_id(repositories.as_ref(), "pi_unscoped")
        .await?
        .context("the worker must be able to read the intent its charge names")?;
    assert_eq!(row.id, "pi_unscoped");
    assert_eq!(row.status, "processing");
    assert_eq!(row.merchant_id, "merchant_a");

    assert!(
        PaymentIntents::get_by_id(repositories.as_ref(), "pi_does_not_exist")
            .await?
            .is_none(),
        "an id that names nothing is None, not an error"
    );

    Ok(())
}

/// The recovery table's per-job bookkeeping — the `not_found_streak` — is
/// carried in the payload, and writing it is guarded on the lease like every
/// other write that follows a claim.
#[tokio::test]
async fn set_payload_writes_only_for_the_lease_holder() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    enqueue(
        repositories.as_ref(),
        &pool,
        "poll_charge",
        "poll:streak",
        db_now(&pool).await?,
    )
    .await?;

    let job = Jobs::claim(repositories.as_ref(), "worker-1")
        .await?
        .context("the job must be claimable")?;
    let updated = json!({ "charge_id": "ch_x", "not_found_streak": 2 });

    assert!(
        !repositories
            .set_payload(job.id, "worker-2", &updated)
            .await?,
        "a worker that does not hold the lease must not rewrite the payload"
    );
    assert!(
        repositories
            .set_payload(job.id, "worker-1", &updated)
            .await?,
        "the lease holder records its bookkeeping"
    );

    let (payload, run_at): (serde_json::Value, time::OffsetDateTime) =
        sqlx::query_as("SELECT payload, run_at FROM jobs WHERE id = $1")
            .bind(job.id)
            .fetch_one(&pool)
            .await
            .context("re-reading the job must succeed")?;
    assert_eq!(payload, updated);
    assert_eq!(
        run_at, job.run_at,
        "recording bookkeeping must not move the schedule — that is reschedule's job"
    );

    Ok(())
}

// --- webhook deliveries and the events read API (migration 0022, Step 5) ---
//
// Same technique as every section above — one container per test, via
// `migrated_postgres()`. The fan-out and delivery *handlers* live in
// `vpay-worker` and are not exercised here: what these tests pin is the
// persistence contract those handlers are written against, and every claim
// below is about what a real Postgres committed, re-read rather than
// inferred from what a writer returned.

/// A `payment_intent.succeeded` event for `merchant_id`. The type and the
/// data are deliberately boring — nothing below asserts anything about
/// either — so a failure points at fan-out or paging rather than at fixture
/// noise.
fn fixture_event(id: &str, merchant_id: &str) -> vpay_db::NewEvent {
    vpay_db::NewEvent {
        id: id.to_owned(),
        merchant_id: merchant_id.to_owned(),
        livemode: false,
        event_type: "payment_intent.succeeded".to_owned(),
        object_id: "pi_event_fixture".to_owned(),
        data: json!({ "id": "pi_event_fixture", "object": "payment_intent" }),
    }
}

/// Commits one event in its own transaction. `events::insert_in_tx` has no
/// pooled variant on purpose (an event must commit with the transition it
/// describes); a test setting up a backlog has no such transition to be in
/// step with.
async fn insert_event(
    repositories: &dyn Repositories,
    new: &vpay_db::NewEvent,
) -> anyhow::Result<vpay_db::EventRow> {
    let row = one_tx::insert_in_tx(repositories, new)
        .await
        .context("inserting the event must succeed")?;
    Ok(row)
}

/// Creates one delivery in its own committed transaction, the way the
/// fan-out pass would — and returns exactly what `create_in_tx` said, so a
/// caller can assert on the `None` that means "already fanned out".
async fn create_delivery(
    repositories: &dyn Repositories,
    event_id: &str,
    endpoint_id: &str,
    url: &str,
) -> anyhow::Result<Option<uuid::Uuid>> {
    let created = one_tx::create_in_tx(repositories, event_id, endpoint_id, url)
        .await
        .context("creating the delivery must succeed")?;
    Ok(created)
}

/// One delivery, re-read through the repository. Every assertion below goes
/// through this rather than through the `bool` a writer returned, because
/// "the statement matched a row" and "the row now holds what it should" are
/// different claims and only the second one is the contract.
async fn delivery(
    repositories: &dyn Repositories,
    id: uuid::Uuid,
) -> anyhow::Result<vpay_db::DeliveryRow> {
    repositories
        .get(id)
        .await
        .context("reading the delivery must succeed")?
        .context("the delivery must still exist")
}

/// The three timestamp columns `DeliveryRow` deliberately does not carry.
/// Read raw, because the pairing they encode — `status_code IS NULL` with
/// `responded_at IS NULL` and a `sent_at` set is a transport failure — is a
/// property of the row that no Rust type in this crate spells.
async fn delivery_timestamps(
    pool: &PgPool,
    id: uuid::Uuid,
) -> anyhow::Result<(bool, bool, Option<String>)> {
    let row: (bool, bool, Option<String>) = sqlx::query_as(
        "SELECT sent_at IS NOT NULL, responded_at IS NOT NULL, state \
         FROM webhook_deliveries WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .context("re-reading the delivery's timestamps must succeed")?;
    Ok(row)
}

/// An event's stored `fanout_state`, read without the repository so an
/// assertion about what was *committed* cannot be satisfied by whatever the
/// writer happened to return.
async fn fanout_state(pool: &PgPool, event_id: &str) -> anyhow::Result<String> {
    sqlx::query_scalar::<_, String>("SELECT fanout_state FROM events WHERE id = $1")
        .bind(event_id)
        .fetch_one(pool)
        .await
        .context("re-reading the event must succeed")
}

/// The id of the nth events paging fixture, zero-padded so lexical and
/// insertion order agree — same reasoning as `page_fixture_id`.
fn event_page_id(n: usize) -> String {
    format!("evt_{n:02}")
}

/// Migration 0022 applies to a database that already has 0021's four job
/// kinds, and it leaves the shape Step 5 needs: the two new kinds are
/// enqueueable, an invented one is still refused, and `webhook_deliveries`
/// exists with its state vocabulary closed.
///
/// The refusals are the half that matters. 0021 closed `kind_is_known`
/// *specifically* so a `deliver_webhook` job could not be enqueued before a
/// handler existed; a migration that reopened it permissively — or one that
/// dropped the constraint and forgot to re-add it — would apply just as
/// cleanly as this one and would leave nothing to catch a typo'd kind that
/// no worker will ever run.
#[tokio::test]
async fn migration_0022_reopens_the_job_kinds_and_closes_the_delivery_states() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    for kind in ["fan_out_events", "deliver_webhook"] {
        assert!(
            enqueue(
                repositories.as_ref(),
                &pool,
                kind,
                &format!("dedupe:{kind}"),
                now
            )
            .await?,
            "0022 must make {kind} enqueueable — the handlers land in this step"
        );
    }
    // And 0021's four are untouched by the drop-and-re-add.
    assert!(
        enqueue(
            repositories.as_ref(),
            &pool,
            "poll_charge",
            "poll:ch_still_ok",
            now
        )
        .await?
    );

    let refused = one_tx::enqueue_in_tx(
        repositories.as_ref(),
        "deliver_webhooks",
        "webhook:typo",
        &json!({}),
        std::time::Duration::ZERO,
    )
    .await;
    assert!(
        matches!(refused, Err(vpay_db::DbError::Query(_))),
        "a kind no handler exists for must still be refused by the database, not merely by \
         convention: {refused:?}"
    );

    // The delivery table exists, and its own vocabulary is closed too — a
    // state outside `state_is_known` is as unrunnable as a job kind is.
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_state_check", "merchant_a"),
    )
    .await?;
    let id = create_delivery(
        repositories.as_ref(),
        &event.id,
        "ep_live",
        "https://example.test/hook",
    )
    .await?
    .context("the first delivery for a pair must be created")?;

    let bad_state = sqlx::query("UPDATE webhook_deliveries SET state = 'retrying' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await;
    assert!(
        bad_state.is_err(),
        "state_is_known must refuse a state no reader knows how to interpret"
    );

    // A delivery for an event that does not exist is refused by the foreign
    // key, so a fan-out bug cannot leave a delivery pointing at nothing.
    //
    // The variant is `PersistenceError::ForeignKey` rather than
    // `DbError::ForeignKeyViolation` since 2026-09-06, because `create_in_tx`
    // runs through CrateStack — the constraint is the same one, reported by
    // the same SQLSTATE, through the other of vpay's two persistence paths.
    // `schemas/vpay.cstack` deliberately does not declare this foreign key
    // (`model WebhookDelivery`, `event_id`), which is exactly why the
    // database still has to be the thing that refuses.
    let dangling = one_tx::create_in_tx(
        repositories.as_ref(),
        "evt_nonexistent",
        "ep_live",
        "https://example.test/hook",
    )
    .await;
    let Err(dangling) = dangling else {
        panic!("event_id is a real foreign key: {dangling:?}");
    };
    assert!(
        matches!(
            &dangling,
            vpay_db::DbError::Persistence(vpay_db::PersistenceError::ForeignKey {
                constraint,
                ..
            }) if constraint == "webhook_deliveries_event_id_fkey"
        ),
        "the operator log has to name the constraint that fired: {dangling:?}"
    );
    // And it must reach a caller as the same thing the sqlx path produced
    // before the move — asserted against that path's own answer rather than
    // a literal, so changing one and not the other fails here. This is the
    // property that makes the swap invisible above `vpay-db`.
    {
        use vpay_core::Classify as _;
        let via_sqlx = vpay_db::DbError::ForeignKeyViolation {
            constraint: "webhook_deliveries_event_id_fkey".to_owned(),
            source: sqlx::Error::RowNotFound,
        };
        assert_eq!(dangling.category(), via_sqlx.category(), "{dangling:?}");
        assert_eq!(dangling.code(), via_sqlx.code(), "{dangling:?}");
        assert_eq!(dangling.retry(), via_sqlx.retry(), "{dangling:?}");
    }

    Ok(())
}

/// Migration 0023 makes `scan_deliveries` enqueueable, leaves 0022's six
/// alone, and still refuses a seventh nothing dispatches.
///
/// The last assertion is the one that matters: `kind_is_known` is dropped and
/// re-added on every one of these migrations, and a re-add that widened to
/// `kind IS NOT NULL` would pass every other check in this file while making
/// the constraint stop doing its job — which is to refuse, at the insert, a
/// job kind no worker knows how to dispatch.
#[tokio::test]
async fn migration_0023_opens_scan_deliveries_and_keeps_the_vocabulary_closed() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    assert!(
        enqueue(
            repositories.as_ref(),
            &pool,
            "scan_deliveries",
            "scan:deliveries",
            now
        )
        .await?,
        "0023 must make scan_deliveries enqueueable — the backstop handler lands with it"
    );
    for kind in [
        "poll_charge",
        "resubmit_charge",
        "sweep_expired",
        "scan_live_charges",
        "fan_out_events",
        "deliver_webhook",
    ] {
        assert!(
            enqueue(
                repositories.as_ref(),
                &pool,
                kind,
                &format!("still-known:{kind}"),
                now
            )
            .await?,
            "the drop-and-re-add must not have lost {kind}"
        );
    }

    let refused = one_tx::enqueue_in_tx(
        repositories.as_ref(),
        "scan_delivery",
        "scan:deliveries:typo",
        &json!({}),
        std::time::Duration::ZERO,
    )
    .await;
    assert!(
        matches!(refused, Err(vpay_db::DbError::Query(_))),
        "a kind no handler exists for must still be refused by the database: {refused:?}"
    );

    Ok(())
}

/// `endpoint_id_length` and `url_length` really do refuse an out-of-bounds
/// value — and since 2026-09-06 so does the generated input validator, one
/// layer earlier.
///
/// This is the failure `vpay_config`'s boot bounds exist to move to boot, and
/// it is also the mechanism the fan-out isolation test uses to make exactly
/// one event fail. Both claims rest on the bound firing, so it is asserted
/// rather than assumed from the migration's text.
///
/// # Why this asserts BOTH layers
///
/// `create_in_tx` moved to `WebhookDelivery.upsert(..).do_nothing()`, and
/// `schemas/vpay.cstack` declares `@length` on both columns without
/// `@db_enforce`. `run_upsert_do_nothing_in_tx` calls `input.validate()`
/// before any SQL runs, so the refusal now arrives as
/// `PersistenceError::Invalid` and the CHECK is never reached on this path.
///
/// Asserting only the new answer would quietly stop testing the CHECK, and
/// the CHECK is the half that still binds every writer that is not this
/// function — `psql`, a runbook, a future repository method. So the raw
/// inserts below go around CrateStack entirely and prove the constraint is
/// still live in the database. Deleting `CONSTRAINT endpoint_id_length` from
/// migration 0022 must fail this test, and it does: measured 2026-09-06.
#[tokio::test]
async fn a_delivery_outside_the_length_checks_is_refused_by_the_database() -> anyhow::Result<()> {
    use vpay_core::{Category, Classify as _, Retry};

    let (_container, repositories, pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_bounds", "merchant_a"),
    )
    .await?;

    // ---- layer 1: the generated validator, before the transaction writes ----
    let too_long_id = one_tx::create_in_tx(
        repositories.as_ref(),
        &event.id,
        &"p".repeat(65),
        "https://example.test/hook",
    )
    .await;
    let Err(error) = too_long_id else {
        panic!("endpoint_id_length caps endpoint_id at 64 characters: {too_long_id:?}");
    };
    assert!(
        matches!(
            &error,
            vpay_db::DbError::Persistence(vpay_db::PersistenceError::Invalid { model, .. })
                if *model == "WebhookDelivery"
        ),
        "the input validator refuses this before any SQL runs, and the error must name the \
         model that refused: {error:?}"
    );
    // The assertion that earns the variant. `Backend` — the wildcard arm
    // this would otherwise have landed on — is `Category::Storage`, which is
    // retryable, and a 65-character endpoint id is exactly as long on every
    // retry. A worker that retried this would retry it forever.
    assert_eq!(error.category(), Category::Internal, "{error:?}");
    assert_eq!(error.retry(), Retry::Never, "{error:?}");

    let too_long_url = one_tx::create_in_tx(
        repositories.as_ref(),
        &event.id,
        "ep_bounds",
        &format!("https://example.test/{}", "p".repeat(2049)),
    )
    .await;
    assert!(
        matches!(
            too_long_url,
            Err(vpay_db::DbError::Persistence(
                vpay_db::PersistenceError::Invalid { .. }
            ))
        ),
        "url_length caps url at 2048 characters: {too_long_url:?}"
    );

    // ---- layer 2: the CHECKs themselves, reached by going around the layer ----
    //
    // Raw sqlx, so the generated validator has no chance to answer first.
    // This is what still binds `psql` and every future writer.
    let raw_id = sqlx::query(
        "INSERT INTO webhook_deliveries (event_id, endpoint_id, url) VALUES ($1, $2, $3)",
    )
    .bind(&event.id)
    .bind("p".repeat(65))
    .bind("https://example.test/hook")
    .execute(&pool)
    .await;
    assert!(
        raw_id.is_err(),
        "endpoint_id_length must still refuse a 65-character id in the database itself"
    );

    let raw_url = sqlx::query(
        "INSERT INTO webhook_deliveries (event_id, endpoint_id, url) VALUES ($1, $2, $3)",
    )
    .bind(&event.id)
    .bind("ep_bounds")
    .bind(format!("https://example.test/{}", "p".repeat(2049)))
    .execute(&pool)
    .await;
    assert!(
        raw_url.is_err(),
        "url_length must still refuse an over-long url in the database itself"
    );

    Ok(())
}

/// The fan-out is at-least-once by construction: a pass that crashes before
/// committing re-runs the whole event. `create_in_tx` is what makes that
/// harmless — the second creation for the same (event, endpoint) pair
/// reports `None` and writes nothing, so the merchant is not told twice.
///
/// The `None` is the assertion that matters. A repository that returned the
/// existing row's id instead would read identically at the call site and
/// would make the caller enqueue a second `deliver_webhook` job for work
/// already queued.
#[tokio::test]
async fn a_second_delivery_for_one_event_and_endpoint_is_not_created() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_dedupe", "merchant_a"),
    )
    .await?;

    let first = create_delivery(
        repositories.as_ref(),
        &event.id,
        "ep_one",
        "https://example.test/one",
    )
    .await?
    .context("the first fan-out pass must create the delivery")?;
    let second = create_delivery(
        repositories.as_ref(),
        &event.id,
        "ep_one",
        "https://example.test/one",
    )
    .await?;
    assert!(
        second.is_none(),
        "a re-run of the fan-out must report that it created nothing, so the caller enqueues no \
         second delivery job"
    );

    // A *different* endpoint is different work, and is created.
    let other = create_delivery(
        repositories.as_ref(),
        &event.id,
        "ep_two",
        "https://example.test/two",
    )
    .await?
    .context("a second endpoint is a second delivery")?;
    assert_ne!(first, other);

    let rows = repositories.for_event(&event.id).await?;
    assert_eq!(
        rows.iter()
            .map(|row| row.endpoint_id.clone())
            .collect::<Vec<_>>(),
        vec!["ep_one".to_owned(), "ep_two".to_owned()],
        "exactly one delivery per configured endpoint, however many times the drain ran"
    );
    assert!(
        rows.iter()
            .all(|row| row.state == "pending" && row.attempt == 0 && row.next_attempt_at.is_none()),
        "a freshly created delivery is owed an attempt and has never had one: {rows:?}"
    );

    Ok(())
}

/// A repeat `create_in_tx` for one `(event_id, endpoint_id)` answers
/// `Ok(None)` whether the earlier row was committed by a previous pass **or**
/// inserted moments ago by the *same, still-open* transaction.
///
/// # History: this test used to assert the opposite
///
/// From the move to CrateStack (2026-09-06) until cratestack 0.15.0, the
/// second call inside one transaction was refused with
/// `PersistenceError::Denied`. `.do_nothing()` resolved its branch on two
/// connections: the conflict pre-probe read through the caller's transaction
/// and saw the uncommitted row, but the update-policy re-check
/// (`row_passes_update_policy`) ran on a **pool** connection that could not,
/// and read the absence as a denial. cratestack 0.15.0 (#1117, "Policy reads
/// run on the caller's transaction") evaluates that probe on the connection
/// the write runs on, so the row is visible and the answer is the quiet
/// `Ok(None)` the raw `INSERT ... ON CONFLICT DO NOTHING` it replaced always
/// gave. `create_in_tx`'s at-least-once contract is unconditional again.
///
/// The test stays as the tripwire for the day that changes back: it asserts
/// the answer for both the same-transaction repeat and the committed-row
/// repeat, and that an abandoned transaction leaves nothing behind.
#[tokio::test]
async fn a_repeat_creation_inside_one_transaction_is_reported_missing_like_a_committed_one()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_same_tx", "merchant_a"),
    )
    .await?;

    // ---- the narrowing: both calls inside ONE transaction ----
    let observed = repositories
        .transaction(|tx| {
            Box::pin(async move {
                let first = tx
                    .create_in_tx("evt_same_tx", "ep_same", "https://example.test/same")
                    .await?;
                assert!(
                    first.is_some(),
                    "the first creation in the transaction must insert, or the second one is \
                     not testing the Existing branch at all"
                );
                let second = tx
                    .create_in_tx("evt_same_tx", "ep_same", "https://example.test/same")
                    .await;
                // Returned rather than asserted here, so the transaction is
                // closed cleanly before the assertion runs.
                Ok::<_, vpay_db::DbError>(TxOutcome::Abandon(Some(second)))
            })
        })
        .await?;

    let second = observed.into_inner();
    assert!(
        matches!(second, Some(Ok(None))),
        "a repeat creation inside one transaction must answer `Ok(None)`, exactly as a repeat \
         against a committed row does (cratestack 0.15.0, #1117: the update-policy re-check \
         reads on the caller's transaction and so sees the uncommitted row). A `Denied` here \
         means the re-check has gone back to a pool connection: {second:?}"
    );

    // Nothing was left behind: the transaction was abandoned, so the first
    // creation is gone too.
    assert!(
        repositories.for_event(&event.id).await?.is_empty(),
        "the abandoned transaction must leave no delivery behind"
    );

    // ---- the control: the documented contract, unchanged, for a COMMITTED row ----
    create_delivery(
        repositories.as_ref(),
        &event.id,
        "ep_same",
        "https://example.test/same",
    )
    .await?
    .context("the committed first pass must insert")?;

    let repeat = repositories
        .transaction(|tx| {
            Box::pin(async move {
                let again = tx
                    .create_in_tx("evt_same_tx", "ep_same", "https://example.test/same")
                    .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(again))
            })
        })
        .await?;
    assert!(
        repeat.into_inner().is_none(),
        "a re-run against a COMMITTED row is still the quiet `Ok(None)` the at-least-once \
         drain depends on — this half is what the narrowing above does NOT touch: {repeat:?}"
    );

    Ok(())
}

/// The other half of `the_events_insert_cannot_move_until_a_json_column_can_be_modelled`:
/// the statement CrateStack would generate for `Event.create(..)` really is
/// refused by the database, and refused for the reason claimed.
///
/// That unit test pins the *shape* with no database — `data` is absent from
/// the rendered INSERT. This one runs exactly that rendered statement and
/// observes what Postgres does with it, because "a five-column INSERT into a
/// table with a sixth `NOT NULL` column would fail" is a claim about the
/// database, and this repository does not accept those from reading.
///
/// It is deliberately raw `sqlx` rather than a call through CrateStack: the
/// generated delegate is private to `vpay-db` (`mod schema` is not `pub`,
/// ADR-0016 standard 5), and the interesting thing is the statement, not the
/// path that would have issued it. The column list below is copied from that
/// unit test's own assertion, so the two cannot drift silently — if the
/// generator starts emitting a different list, the unit test goes red first.
#[tokio::test]
async fn a_generated_events_insert_is_refused_by_the_not_null_on_data() -> anyhow::Result<()> {
    let (_container, _repositories, pool) = migrated_postgres().await?;

    let err = sqlx::query(
        "INSERT INTO events (id, merchant_id, livemode, type, object_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind("evt_no_data")
    .bind("merchant_a")
    .bind(false)
    .bind("payment_intent.succeeded")
    .bind("pi_1")
    .execute(&pool)
    .await
    .expect_err("events.data is NOT NULL with no DEFAULT, so this statement cannot succeed");

    let db_err = err.as_database_error().expect("a database-level error");
    eprintln!("observed rejection: {db_err}");
    assert_eq!(
        db_err.code().as_deref(),
        Some("23502"),
        "the refusal must be the NOT NULL specifically. A `23514` here would mean a CHECK \
         fired first and this test is not measuring what it claims; a success would mean \
         `data` acquired a DEFAULT, in which case `insert_in_tx` can move to CrateStack and \
         `the_events_insert_cannot_move_until_a_json_column_can_be_modelled` should be deleted \
         with it: {db_err}"
    );

    // Named, so a future `NOT NULL` added to some other column cannot make
    // this pass for the wrong reason.
    assert!(
        db_err.message().contains("data"),
        "the column the NOT NULL names must be `data`: {db_err}"
    );

    // And the same INSERT with `data` supplied succeeds — which is what says
    // the five columns above are otherwise complete and correct, rather than
    // the statement being malformed in some way that would mask the point.
    sqlx::query(
        "INSERT INTO events (id, merchant_id, livemode, type, object_id, data) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind("evt_with_data")
    .bind("merchant_a")
    .bind(false)
    .bind("payment_intent.succeeded")
    .bind("pi_1")
    .bind(serde_json::json!({}))
    .execute(&pool)
    .await
    .context("the same insert with data must succeed")?;

    Ok(())
}

/// **The transaction-seam test.** Both CrateStack writes in the fan-out's
/// transaction are undone by vpay's own rollback, together, and with nothing
/// left behind.
///
/// # What this is for
///
/// `create_in_tx` and `mark_fanned_out_in_tx` moved to CrateStack on
/// 2026-09-06 (`WebhookDelivery.upsert(..).do_nothing()` and
/// `Event.update_many(..)`), and they are the first vpay writes to run
/// through `run_in_tx` on a transaction **`vpay-db` did not open for
/// CrateStack's benefit** — `UnitOfWork::transaction` opened it,
/// `vpay_worker::webhooks::fan_out_one` fills it, and `TxOutcome` decides its
/// fate. `run_in_tx`'s own signature cannot tell whose transaction it has
/// been handed, which is precisely what makes the seam possible and precisely
/// what makes it unprovable by reading the code.
///
/// `docs/flows/webhooks.md`'s two-step outbox rests on this and on nothing
/// else: the drain is at-least-once, so a pass that loses the race to another
/// drain must leave **no** delivery row and **no** `deliver_webhook` job
/// behind. `mark_fanned_out_in_tx` returning `false` is how it finds out, and
/// `TxOutcome::Abandon` is how it acts on it. If either write were committing
/// on its own connection, the abandon would be a no-op and the merchant would
/// get a second copy of every event that ever lost that race.
///
/// # The mutations this exists for, both measured 2026-09-06
///
///   * `create_in_tx`: `.run_in_tx(&mut *tx, &ctx)` -> `.run(&ctx)`. The
///     delivery row **survives the abandoned transaction** and the first
///     assertion below fails, naming the cause.
///   * `mark_fanned_out_in_tx`: the same swap. `fanout_state` is `done` on an
///     event whose deliveries were rolled back — the worst of the three
///     states, because `Events::pending_page` will never return it again and
///     the merchant is never told, with nothing anywhere recording that.
///     The second assertion fails.
///
/// Neither mutation hangs, and that is worth recording because the currency
/// upsert's equivalent mutation *did*
/// (`a_currency_written_through_cratestack_is_rolled_back_with_the_rest_of_the_transaction`).
/// The reason is the lock shape: on this path the transaction takes no
/// `FOR UPDATE` on a row it then asks a second connection to probe. The
/// `upsert(..).do_nothing()` conflict probe finds no existing delivery, so it
/// locks nothing; the `events` row is held only by the `FOR KEY SHARE` the
/// delivery's foreign key takes, which does not conflict with the
/// `FOR NO KEY UPDATE` a non-key `UPDATE` wants. So both mutations fail
/// loudly in about a second rather than deadlocking, and this test is a red
/// assertion either way.
///
/// **Corrected 2026-09-06 by the review: that reasoning is right about the
/// branch these mutations take and wrong in general.** `.do_nothing()` locks
/// nothing only on the `Inserted` branch, which is the one this test
/// exercises. On the `Existing` branch `resolve_pre_probe` really is
/// `SELECT ... FOR UPDATE` on this transaction
/// (`upsert_do_nothing_probe.rs`), and `authorize_existing_row` really does
/// then ask a second, pooled connection about that same row. It still does
/// not hang — a plain `SELECT 1` does not block on a `FOR UPDATE` row lock in
/// Postgres — but the conclusion holds for that reason, not for the one
/// above. See `a_repeat_creation_inside_one_transaction_is_reported_missing_like_a_committed_one`.
#[tokio::test]
async fn an_abandoned_fan_out_leaves_no_delivery_and_the_event_still_pending() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_abandoned", "merchant_a"),
    )
    .await?;

    // Exactly `fan_out_one`'s shape, up to and including the `Abandon`: both
    // CrateStack writes succeed, and the transaction is thrown away anyway.
    let outcome = repositories
        .transaction(|tx| {
            Box::pin(async move {
                let created = tx
                    .create_in_tx("evt_abandoned", "ep_one", "https://example.test/one")
                    .await?;
                // Asserted inside the closure: if the write had silently done
                // nothing, the assertions after the rollback would pass for
                // the wrong reason and this test would be vacuous.
                assert!(
                    created.is_some(),
                    "the delivery must actually be created before it is rolled back, or this \
                     test proves nothing"
                );
                let flipped = tx.mark_fanned_out_in_tx("evt_abandoned").await?;
                assert!(
                    flipped,
                    "the compare-and-swap must actually match the pending event before it is \
                     rolled back"
                );
                Ok::<_, vpay_db::DbError>(TxOutcome::Abandon(created))
            })
        })
        .await?;
    assert!(
        matches!(outcome, TxOutcome::Abandon(Some(_))),
        "the value must come back out of an abandoned transaction: {outcome:?}"
    );

    let deliveries: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM webhook_deliveries WHERE event_id = $1")
            .bind(&event.id)
            .fetch_one(&pool)
            .await
            .context("counting deliveries must succeed")?;
    assert_eq!(
        deliveries, 0,
        "the CrateStack delivery insert must have been rolled back with the transaction. A 1 \
         here means it ran on its own connection — check that `create_in_tx` still says \
         `run_in_tx(&mut *tx, ...)` and not `run(...)`"
    );

    let state: String = sqlx::query_scalar("SELECT fanout_state FROM events WHERE id = $1")
        .bind(&event.id)
        .fetch_one(&pool)
        .await
        .context("reading the event back must succeed")?;
    assert_eq!(
        state, "pending",
        "the CrateStack fanout flip must have been rolled back too. A `done` here is an event \
         no drain will ever pick up again and no merchant will ever be told about — check that \
         `mark_fanned_out_in_tx` still says `run_in_tx(&mut *tx, ...)`"
    );

    // And the event is genuinely still drainable, not merely still labelled
    // `pending` — the label is only worth something if `pending_page` agrees.
    let backlog = repositories.pending_page(10).await?;
    assert!(
        backlog.iter().any(|row| row.id == event.id),
        "an abandoned fan-out leaves the event in the backlog for the next pass: {backlog:?}"
    );

    Ok(())
}

/// The second half of the same seam: a fan-out that **commits** really does
/// commit both CrateStack writes, so the test above cannot pass by the writes
/// simply never happening.
///
/// Cheap, and it is the control the rollback test needs. Without it, deleting
/// the bodies of both `create_in_tx` and `mark_fanned_out_in_tx` would leave
/// `an_abandoned_fan_out_leaves_no_delivery_and_the_event_still_pending`
/// green — the inner assertions guard against that, but only for as long as
/// somebody keeps them there.
#[tokio::test]
async fn a_committed_fan_out_keeps_both_cratestack_writes() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_committed", "merchant_a"),
    )
    .await?;

    repositories
        .transaction(|tx| {
            Box::pin(async move {
                let created = tx
                    .create_in_tx("evt_committed", "ep_one", "https://example.test/one")
                    .await?;
                let flipped = tx.mark_fanned_out_in_tx("evt_committed").await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit((created, flipped)))
            })
        })
        .await?;

    let rows = repositories.for_event(&event.id).await?;
    assert_eq!(rows.len(), 1, "exactly one delivery survives the commit");
    let delivery = rows
        .first()
        .context("the delivery just asserted to exist")?;
    assert_eq!(delivery.endpoint_id, "ep_one");
    // The columns `CreateWebhookDeliveryInput` does NOT carry, because
    // `@default(...)` filters them out of the generated input: they must
    // still arrive at their column defaults rather than at NULL or zero by
    // accident.
    assert_eq!(delivery.state, "pending");
    assert_eq!(delivery.attempt, 0);
    assert!(delivery.next_attempt_at.is_none());
    assert!(delivery.status_code.is_none());

    let state: String = sqlx::query_scalar("SELECT fanout_state FROM events WHERE id = $1")
        .bind(&event.id)
        .fetch_one(&pool)
        .await
        .context("reading the event back must succeed")?;
    assert_eq!(state, "done");

    // `created_at` is the other `@default(...)`-filtered column, and a NULL
    // would violate the column's own NOT NULL rather than reaching here — so
    // this asserts the value is the database's clock, not merely present.
    let created_at_is_recent: bool = sqlx::query_scalar(
        "SELECT created_at > now() - INTERVAL '1 minute' FROM webhook_deliveries WHERE id = $1",
    )
    .bind(delivery.id)
    .fetch_one(&pool)
    .await
    .context("reading created_at back must succeed")?;
    assert!(
        created_at_is_recent,
        "created_at must come from the column default the generated input omits"
    );

    Ok(())
}

/// One failed attempt records what the receiver said, moves the ladder on,
/// and — when the ladder runs out — parks the delivery as `exhausted` where
/// nothing will pick it up again.
///
/// Three separate claims, all of which a plausible-looking implementation
/// gets wrong: the excerpt is bounded to the column's CHECK rather than
/// letting the write fail (which would lose the very record it exists to
/// make), a transport failure leaves `responded_at` NULL so it cannot be
/// misread as a refusal that was actually heard, and `payload_sha256` keeps
/// the *first* attempt's digest so "we sent what we signed" stays checkable
/// across attempts.
#[tokio::test]
async fn record_attempt_bounds_the_excerpt_moves_the_ladder_and_then_exhausts() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_attempts", "merchant_a"),
    )
    .await?;
    let id = create_delivery(
        repositories.as_ref(),
        &event.id,
        "ep_one",
        "https://example.test/one",
    )
    .await?
    .context("the delivery must be created")?;

    // A receiver answering 500 with a long, multi-byte error page: the
    // excerpt has to survive as *something*, bounded to `excerpt_length`.
    let overlong = "é".repeat(2500);
    let rung = std::time::Duration::from_secs(10);
    assert!(
        repositories
            .record_attempt(
                id,
                Some(500),
                Some(&overlong),
                Some("sha-first"),
                Some(rung),
                false,
            )
            .await?,
        "the first attempt must match the pending row"
    );

    let row = delivery(repositories.as_ref(), id).await?;
    assert_eq!(row.attempt, 1, "attempt counts failures");
    assert_eq!(
        row.state, "pending",
        "a failure that is not exhausted is still owed an attempt"
    );
    assert_eq!(row.status_code, Some(500));
    assert_eq!(row.payload_sha256.as_deref(), Some("sha-first"));
    let excerpt = row
        .response_excerpt
        .context("the excerpt must be recorded")?;
    assert_eq!(
        excerpt.chars().count(),
        2000,
        "the excerpt is truncated to the column's CHECK, in characters, rather than refused"
    );
    assert!(
        excerpt.chars().all(|c| c == 'é'),
        "and cut on a character boundary"
    );
    let scheduled = row
        .next_attempt_at
        .context("the next attempt must be scheduled")?;
    // **Exactly** the rung after the statement's own `sent_at`, to the
    // microsecond: both are the one `now()` of the one `UPDATE`, so the
    // interval between them is the delay the caller passed and nothing
    // else. Until 2026-09-23 the caller passed an instant off its own host's
    // clock, and this compared it with a second reading of that clock within
    // a second; an instant from any clock but the database's could not land
    // on `sent_at + 10 s` exactly (ADR-0026).
    let sent_at: time::OffsetDateTime =
        sqlx::query_scalar("SELECT sent_at FROM webhook_deliveries WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .context("reading sent_at must succeed")?;
    assert_eq!(
        scheduled - sent_at,
        time::Duration::seconds(10),
        "next_attempt_at is the database's now() plus the caller's rung: {scheduled} vs sent at \
         {sent_at}"
    );
    let (sent, responded, _) = delivery_timestamps(&pool, id).await?;
    assert!(
        sent && responded,
        "a refusal that was heard has both a send and a response"
    );

    // A transport failure: the request went out, nothing came back.
    assert!(
        repositories
            .record_attempt(id, None, None, Some("sha-second"), Some(rung), false,)
            .await?
    );
    let row = delivery(repositories.as_ref(), id).await?;
    assert_eq!(row.attempt, 2);
    assert_eq!(row.status_code, None);
    assert_eq!(
        row.payload_sha256.as_deref(),
        Some("sha-first"),
        "the first attempt's digest is the one that survives — a later attempt must not be able \
         to make the row agree with bytes that were never signed"
    );
    let (sent, responded, _) = delivery_timestamps(&pool, id).await?;
    assert!(
        sent && !responded,
        "sent with no status and no responded_at is the transport-failure shape, and it must not \
         be recorded as a refusal the receiver actually made"
    );

    // The ladder runs out.
    assert!(
        repositories
            .record_attempt(id, Some(500), None, Some("sha"), None, true)
            .await?
    );
    let row = delivery(repositories.as_ref(), id).await?;
    assert_eq!(row.state, "exhausted");
    assert_eq!(row.attempt, 3);
    assert!(
        row.next_attempt_at.is_none(),
        "an exhausted delivery is owed nothing"
    );

    // And nothing can walk it further: the guard is `state = 'pending'`.
    assert!(
        !repositories
            .record_attempt(id, Some(500), None, Some("sha"), None, true)
            .await?,
        "a replayed job must not be able to keep incrementing an exhausted delivery"
    );
    assert_eq!(delivery(repositories.as_ref(), id).await?.attempt, 3);

    Ok(())
}

/// A `2xx` finishes the delivery, and only the first one does.
///
/// The guard is the point. Two workers can hold the same job — a lease
/// reaped while the first was still running is exactly the case
/// `jobs::finish` returns `false` for — and a second `record_success` that
/// wrote anyway would stamp a fresh `responded_at` on an attempt that had
/// already been settled, and could resurrect a delivery an operator had
/// deliberately parked.
#[tokio::test]
async fn record_success_settles_a_delivery_once_and_a_second_call_writes_nothing()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_success", "merchant_a"),
    )
    .await?;
    let id = create_delivery(
        repositories.as_ref(),
        &event.id,
        "ep_one",
        "https://example.test/one",
    )
    .await?
    .context("the delivery must be created")?;

    // One failure first, so the success has something to clear.
    assert!(
        repositories
            .record_attempt(
                id,
                Some(503),
                Some("busy"),
                Some("sha-body"),
                Some(std::time::Duration::from_secs(10)),
                false,
            )
            .await?
    );

    assert!(
        repositories
            .record_success(id, 200, Some("ok"), "sha-body")
            .await?,
        "the first 2xx must settle the delivery"
    );
    let row = delivery(repositories.as_ref(), id).await?;
    assert_eq!(row.state, "succeeded");
    assert_eq!(row.status_code, Some(200));
    assert_eq!(row.response_excerpt.as_deref(), Some("ok"));
    assert_eq!(
        row.attempt, 1,
        "attempt counts failures, so a success does not increment it — it is the ladder's index"
    );
    assert!(
        row.next_attempt_at.is_none(),
        "a succeeded delivery must not stay due, or the backstop scan would keep finding it"
    );

    assert!(
        !repositories
            .record_success(id, 201, Some("again"), "sha-body")
            .await?,
        "a second worker running the same job must change nothing"
    );
    let row = delivery(repositories.as_ref(), id).await?;
    assert_eq!(
        row.status_code,
        Some(200),
        "the settled row keeps the answer that settled it"
    );
    assert_eq!(row.response_excerpt.as_deref(), Some("ok"));

    Ok(())
}

/// The fan-out's closing write flips `pending → done` and nothing else.
///
/// `Ok(false)` on the second call is what tells a racing drain that the
/// backlog entry was not its to claim, so it rolls back instead of
/// committing a second set of deliveries. Without the `AND fanout_state =
/// 'pending'` half, both passes would report success and only the unique
/// index would stand between the merchant and two of every webhook.
#[tokio::test]
async fn mark_fanned_out_flips_a_pending_event_once() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_fanout", "merchant_a"),
    )
    .await?;
    assert_eq!(fanout_state(&pool, &event.id).await?, "pending");

    let flipped = one_tx::mark_fanned_out_in_tx(repositories.as_ref(), &event.id).await?;
    assert!(flipped, "the first pass claims the backlog entry");
    assert_eq!(fanout_state(&pool, &event.id).await?, "done");

    let again = one_tx::mark_fanned_out_in_tx(repositories.as_ref(), &event.id).await?;
    assert!(
        !again,
        "an event already fanned out must refuse the second claim rather than silently agreeing"
    );

    // An event that does not exist is the same quiet `false`, not an error:
    // a drain reading a page whose event was removed underneath it has
    // nothing to do, and nothing to page anyone about.
    let missing = one_tx::mark_fanned_out_in_tx(repositories.as_ref(), "evt_not_here").await?;
    assert!(!missing);

    // And the backlog query agrees: nothing is pending any more.
    assert!(repositories.pending_page(10).await?.is_empty());

    Ok(())
}

/// The backstop scan returns exactly the deliveries nothing is driving — not
/// the ones scheduled for later, not the ones already settled, and not the
/// freshly created ones the queue still owns.
///
/// Every arm of the predicate is load-bearing. Without `state = 'pending'` a
/// settled delivery with an old `next_attempt_at` would be re-delivered;
/// without `next_attempt_at <= now()` the scan would drag every rung of the
/// retry ladder back to now, which is how a ladder becomes a hot loop against
/// a receiver that is already struggling; and without the `next_attempt_at IS
/// NULL AND created_at < now() - lease` arm a delivery whose job was deleted
/// before it was ever attempted is owed an attempt nothing will ever make.
///
/// The last two fixtures are the pair that pins that arm: two rows that
/// differ only in age, one older than the lease and one not. A scan that
/// simply treated NULL as "due now" would return both, and would then race
/// the queue on every delivery the fan-out had just created.
#[tokio::test]
async fn pending_due_returns_the_deliveries_nothing_is_driving() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_due", "merchant_a"),
    )
    .await?;
    // `RecoveryPolicy::lease`'s five minutes, transcribed: this crate cannot
    // see `vpay-worker`, and the caller passes exactly that value.
    let lease = std::time::Duration::from_secs(5 * 60);

    let mut ids = Vec::new();
    for endpoint in [
        "ep_due",
        "ep_later",
        "ep_settled",
        "ep_untried_young",
        "ep_untried_stranded",
    ] {
        ids.push((
            endpoint,
            create_delivery(
                repositories.as_ref(),
                &event.id,
                endpoint,
                "https://example.test/hook",
            )
            .await?
            .context("the delivery must be created")?,
        ));
    }
    let id_of = |name: &str| -> anyhow::Result<uuid::Uuid> {
        ids.iter()
            .find(|(endpoint, _)| *endpoint == name)
            .map(|(_, id)| *id)
            .context("fixture delivery must exist")
    };

    // Due at once, on the database's clock: a zero rung is `now()` of the
    // write, and the scan's `now()` is later. Since 2026-09-23 (ADR-0026)
    // `record_attempt` takes a rung rather than an instant, so this row was
    // "due an hour ago" by an instant off this host's clock until then.
    repositories
        .record_attempt(
            id_of("ep_due")?,
            Some(500),
            None,
            Some("sha"),
            Some(std::time::Duration::ZERO),
            false,
        )
        .await?;
    // Not due for another hour.
    repositories
        .record_attempt(
            id_of("ep_later")?,
            Some(500),
            None,
            Some("sha"),
            Some(std::time::Duration::from_secs(60 * 60)),
            false,
        )
        .await?;
    // Overdue on paper but already settled. Written by hand rather than
    // through `record_success`, which would also clear `next_attempt_at` —
    // this is the row that isolates the `state` half of the predicate.
    repositories
        .record_attempt(
            id_of("ep_settled")?,
            Some(500),
            None,
            Some("sha"),
            Some(std::time::Duration::ZERO),
            false,
        )
        .await?;
    sqlx::query("UPDATE webhook_deliveries SET state = 'succeeded' WHERE id = $1")
        .bind(id_of("ep_settled")?)
        .execute(&pool)
        .await
        .context("parking the settled fixture must succeed")?;
    // `ep_untried_young` keeps both `next_attempt_at IS NULL` and its default
    // `created_at`: its delivery job was written in the same transaction it
    // was, and has simply not been claimed yet. The queue owns it.
    //
    // `ep_untried_stranded` is the same row an hour older. Nothing has ever
    // attempted it, which after a whole lease means its job is not merely
    // waiting — it is gone.
    sqlx::query(
        "UPDATE webhook_deliveries SET created_at = now() - interval '1 hour' WHERE id = $1",
    )
    .bind(id_of("ep_untried_stranded")?)
    .execute(&pool)
    .await
    .context("ageing the stranded fixture must succeed")?;

    let due = repositories.pending_due(lease, 10).await?;
    let endpoints: Vec<String> = due.iter().map(|row| row.endpoint_id.clone()).collect();
    assert_eq!(
        endpoints.len(),
        2,
        "exactly the overdue one and the stranded one: {due:?}"
    );
    assert!(
        endpoints.contains(&"ep_due".to_owned()),
        "a delivery whose next attempt has arrived must be found: {endpoints:?}"
    );
    assert!(
        endpoints.contains(&"ep_untried_stranded".to_owned()),
        "a never-attempted delivery older than the lease has lost its job and must be \
         found: {endpoints:?}"
    );
    assert!(
        !endpoints.contains(&"ep_untried_young".to_owned()),
        "a delivery the queue has not got to yet must be left alone, or the scan races the \
         fan-out on every row it creates: {endpoints:?}"
    );

    Ok(())
}

/// `GET /v1/events` paging, proven the same way the payment-intent list is:
/// forward to the end, backward to the start, an unknown cursor, and another
/// merchant's events invisible throughout.
///
/// The merchant scope is the authorisation here, so the `merchant_b` row is
/// not decoration — it is the only thing in this test that fails if the
/// `WHERE merchant_id = $1` or either cursor subquery's scope is dropped.
#[tokio::test]
async fn events_list_page_walks_forward_and_backward_over_twenty_five_events() -> anyhow::Result<()>
{
    let (_container, repositories, _pool) = migrated_postgres().await?;

    for n in 0..25 {
        let row = insert_event(
            repositories.as_ref(),
            &fixture_event(&event_page_id(n), "merchant_a"),
        )
        .await?;
        assert_eq!(row.id, event_page_id(n));
    }
    let other = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_other_merchant", "merchant_b"),
    )
    .await?;

    let ids = |rows: &[vpay_db::EventRow]| -> Vec<String> {
        rows.iter().map(|row| row.id.clone()).collect()
    };
    let newest_first =
        |from: usize, to: usize| -> Vec<String> { (from..=to).rev().map(event_page_id).collect() };

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: None,
    };
    let (first, has_more) = Events::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(
        ids(&first),
        newest_first(15, 24),
        "the default page is the newest 10"
    );
    assert!(has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: Some(event_page_id(15)),
        ending_before: None,
    };
    let (second, has_more) = Events::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(ids(&second), newest_first(5, 14));
    assert!(has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: Some(event_page_id(5)),
        ending_before: None,
    };
    let (third, has_more) = Events::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(ids(&third), newest_first(0, 4));
    assert!(
        !has_more,
        "the last forward page must report that nothing follows it"
    );

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: Some(event_page_id(4)),
    };
    let (back, has_more) = Events::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(
        ids(&back),
        ids(&second),
        "ending_before returns the page before, in the same newest-first order the envelope \
         always promises"
    );
    assert!(has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: Some(event_page_id(15)),
    };
    let (tail, has_more) = Events::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert_eq!(ids(&tail), newest_first(16, 24));
    assert!(
        !has_more,
        "9 rows for a limit of 10 is the end of the range in this direction"
    );

    // Another merchant's event id is not a position in this merchant's
    // range: the cursor subquery is scoped too, so it resolves to NULL and
    // the page is empty rather than a silent fallback to the newest rows.
    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: Some(other.id.clone()),
        ending_before: None,
    };
    let (foreign_cursor, has_more) =
        Events::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert!(foreign_cursor.is_empty() && !has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: Some("evt_does_not_exist".to_owned()),
        ending_before: None,
    };
    let (unknown, has_more) = Events::list_page(repositories.as_ref(), "merchant_a", &page).await?;
    assert!(unknown.is_empty() && !has_more);

    let page = vpay_db::ListPage {
        limit: 10,
        starting_after: None,
        ending_before: None,
    };
    let (others, _) = Events::list_page(repositories.as_ref(), "merchant_b", &page).await?;
    assert_eq!(
        ids(&others),
        vec!["evt_other_merchant".to_owned()],
        "every page is merchant-scoped in SQL"
    );

    Ok(())
}

/// `GET /v1/events/{id}` is merchant-scoped, and another merchant's event id
/// is indistinguishable from one that does not exist.
///
/// Both halves matter: a `404` that could be told apart from a `403` lets
/// anyone with one merchant's credentials enumerate which `evt_…` ids exist
/// across the whole deployment, and an unscoped read hands them the payload.
#[tokio::test]
async fn events_get_by_id_is_merchant_scoped() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;

    let mine = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_mine", "merchant_a"),
    )
    .await?;
    let theirs = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_theirs", "merchant_b"),
    )
    .await?;

    let found = Events::get_by_id(repositories.as_ref(), "merchant_a", &mine.id)
        .await?
        .context("a merchant must be able to read their own event")?;
    assert_eq!(found, mine);

    assert!(
        Events::get_by_id(repositories.as_ref(), "merchant_a", &theirs.id)
            .await?
            .is_none(),
        "another merchant's event must read as absent, not as forbidden"
    );
    assert!(
        Events::get_by_id(repositories.as_ref(), "merchant_a", "evt_does_not_exist")
            .await?
            .is_none()
    );
    // And the scope is not merely reversed: merchant_b really does have
    // theirs, so the assertion above is about the filter and not about a
    // fixture that failed to insert.
    assert_eq!(
        Events::get_by_id(repositories.as_ref(), "merchant_b", &theirs.id).await?,
        Some(theirs)
    );

    Ok(())
}

// ------------------------------------------------ staff (ADR-0017)

/// The three compare-and-swaps `vpay_db::staff` uses as security guards, each
/// asserted at the repository — because that is the only layer where two
/// callers racing is expressible.
///
/// **Migration 0044 moves every live credential, and moves it UNCHANGED.**
///
/// This is the case the whole split is judged on. Every live `staff_members`
/// row has a `password_hash` and possibly a `totp_secret`, and after the
/// migration those people must sign in **exactly as before** — there must be
/// no window, and no re-derivation, in which somebody cannot.
///
/// It cannot be asserted against a freshly migrated database, because on one
/// there are no staff rows for the backfill to move: the `INSERT ... SELECT`
/// runs, selects nothing, and every assertion passes vacuously. **That is the
/// trap this test exists to avoid**, so it builds the pre-split world for
/// real: migrations 0001..=0043 applied, a staff row written in the OLD shape
/// with the five credential columns populated, and only then 0044.
///
/// What is asserted is byte identity, not merely presence. The argon2id PHC
/// string verifies under an unchanged pepper and the sealed TOTP secret opens
/// under an unchanged key only if the bytes are the same bytes — a migration
/// that re-hashed anything would be one that logged everyone out, and
/// `material = <the same string>` is the only assertion that says it did not.
///
/// The counter is the other half, and it is the one a careless migration
/// would get wrong. Seeding `counter` to 0 instead of carrying
/// `last_totp_step` across would re-admit every code the +/-1-step window
/// still covers — a migration that quietly reopened a 90-second replay window
/// on every enrolled account, with nothing failing anywhere.
///
/// The decisive mutations, each **run**:
///
/// * `counter` <- `0` instead of `s.last_totp_step` in 0044's second INSERT —
///   the replay assertion below fails;
/// * `material` <- `'placeholder'` in the first INSERT — the byte-identity
///   assertion fails;
/// * delete the second INSERT — the enrolled member loses their second
///   factor and `totp` reads back `None`;
/// * `WHERE s.totp_secret IS NOT NULL` -> no WHERE — the UNENROLLED member
///   gets a `totp` row with NULL material, which
///   `credentials_federated_carries_identity_and_no_material` refuses, so the
///   migration itself fails. That is the good direction, and it is asserted
///   by this test passing at all.
#[tokio::test]
async fn migration_0044_moves_every_live_credential_unchanged() -> anyhow::Result<()> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts")?;
    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url)
        .await
        .context("the raw pool connects")?;

    // --- the world as it was before this change ----------------------------
    let migrator = sqlx::migrate!("../../migrations");
    let mut applied = 0_u32;
    for migration in migrator.iter() {
        if migration.version > 43 {
            continue;
        }
        // `AssertSqlSafe`: the string is `backends/migrations/*.sql`, embedded
        // by `sqlx::migrate!` at compile time from this repository's own
        // files. It interpolates nothing and no caller's value reaches it —
        // which is the audit the wrapper's name demands.
        sqlx::raw_sql(sqlx::AssertSqlSafe(migration.sql.as_str().to_owned()))
            .execute(&pool)
            .await
            .with_context(|| format!("applying migration {}", migration.version))?;
        applied += 1;
    }
    assert!(
        applied >= 43,
        "only {applied} migrations ran before 0044; this test asserts nothing unless the \
         pre-split schema was actually built"
    );

    // Written as raw SQL on purpose: `vpay_db::NewStaff` no longer HAS these
    // columns, so the only way to make a genuinely pre-split row is to write
    // one the way the old code did.
    let argon2 = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHQ$aReallyOpaqueDigestValue";
    let sealed = "bm9uY2U6c2VhbGVkLXRvdHAtc2VjcmV0";
    sqlx::query(
        "INSERT INTO staff_members (
             id, merchant_id, email, display_name, password_hash,
             password_change_required, totp_secret, totp_enrolled_at, last_totp_step,
             status, is_admin, created_at, updated_at, last_sign_in_at
         ) VALUES
           ($1, 'merchant_a', 'enrolled@example.test', 'Ada', $2,
            FALSE, $3, now(), 57000000, 'active', FALSE, now(), now(), now()),
           ($4, 'merchant_a', 'fresh@example.test', 'Grace', $5,
            TRUE, NULL, NULL, 0, 'active', TRUE, now(), now(), NULL)",
    )
    .bind("stf_enrolled")
    .bind(argon2)
    .bind(sealed)
    .bind("stf_fresh")
    .bind("$argon2id$v=19$m=19456,t=2,p=1$b3RoZXJzYWx0$AnOperatorsOneTimeHash")
    .execute(&pool)
    .await
    .context("writing two staff rows in the PRE-SPLIT shape")?;

    // --- the change under test ---------------------------------------------
    let zero_zero_four_four = migrator
        .iter()
        .find(|migration| migration.version == 44)
        .context("migration 0044 is in the embedded set")?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        zero_zero_four_four.sql.as_str().to_owned(),
    ))
    .execute(&pool)
    .await
    .context("migration 0044 applies to a database that already has staff rows")?;

    // --- and what must be true afterwards ----------------------------------
    let repositories = vpay_db::connect(&url).await?;

    // 1. THE PASSWORD IS THE SAME BYTES. Not "a password exists" — the same
    //    string, because the pepper did not change and a different string
    //    would not verify under it.
    let password = Credentials::find_for_staff_member(
        repositories.as_ref(),
        "stf_enrolled",
        CredentialKind::Password,
    )
    .await?
    .context("the enrolled member's password moved")?;
    assert_eq!(
        password.material.as_deref(),
        Some(argon2),
        "the argon2id PHC string was rewritten by the migration; it no longer verifies under \
         the unchanged pepper, which is everybody locked out"
    );
    assert!(
        !password.must_change,
        "password_change_required was FALSE and must stay false"
    );
    assert_eq!(password.counter, 0);
    assert!(
        vpay_core::ids::is_well_formed(vpay_core::ids::CREDENTIAL_PREFIX, &password.id),
        "a backfilled id must be shaped like a minted one: {}",
        password.id
    );

    // 2. THE ONE-TIME PASSWORD FLAG MOVED WITH IT, on the other member.
    let fresh = Credentials::find_for_staff_member(
        repositories.as_ref(),
        "stf_fresh",
        CredentialKind::Password,
    )
    .await?
    .context("the fresh member's password moved too")?;
    assert!(
        fresh.must_change,
        "password_change_required was TRUE and must stay true — otherwise the migration \
         silently promotes an operator-printed one-time password to a permanent credential, \
         which is the exact thing ADR-0017 built that flag to prevent"
    );

    // 3. THE SECOND FACTOR IS THE SAME SEALED BYTES, and the replay counter
    //    came across.
    let totp = Credentials::find_for_staff_member(
        repositories.as_ref(),
        "stf_enrolled",
        CredentialKind::Totp,
    )
    .await?
    .context("the enrolled member's second factor moved")?;
    assert_eq!(
        totp.material.as_deref(),
        Some(sealed),
        "the sealed TOTP secret was rewritten; it no longer opens under the unchanged key"
    );
    assert_eq!(
        totp.counter, 57_000_000,
        "last_totp_step must arrive as the counter. Seeding it to 0 would re-admit every code \
         the +/-1-step window still covers — a 90-second replay window reopened on every \
         enrolled account, silently"
    );

    // And that counter is live, not decorative: the step it carries is spent.
    assert!(
        !Credentials::advance_counter(repositories.as_ref(), &totp.id, 57_000_000, now_secs())
            .await?,
        "the migrated step must still be refused as a replay"
    );
    assert!(
        Credentials::advance_counter(repositories.as_ref(), &totp.id, 57_000_001, now_secs())
            .await?,
        "and the next one must still be accepted, or the member cannot sign in at all"
    );

    // 4. AN UNENROLLED MEMBER GETS NO SECOND FACTOR. `totp_secret IS NULL`
    //    was "not enrolled", and it must not become "enrolled with nothing".
    assert!(
        Credentials::find_for_staff_member(
            repositories.as_ref(),
            "stf_fresh",
            CredentialKind::Totp
        )
        .await?
        .is_none(),
        "a member who had never enrolled must not come out of the migration holding a TOTP \
         credential"
    );

    // 5. AND THE OLD COLUMNS ARE GONE, so there is no second source of truth
    //    for a password hash quietly going stale.
    for column in [
        "password_hash",
        "password_change_required",
        "totp_secret",
        "totp_enrolled_at",
        "last_totp_step",
    ] {
        let still_there: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.columns
             WHERE table_name = 'staff_members' AND column_name = $1)",
        )
        .bind(column)
        .fetch_one(&pool)
        .await?;
        assert!(
            !still_there,
            "staff_members.{column} survived migration 0044 — two sources of truth for a \
             credential, and the one nobody reads is the one that goes stale"
        );
    }

    // 6. The identity columns did NOT move. `merchant_id` and `is_admin` are
    //    authorisation, not authentication (ADR-0019 decision 7), and
    //    `last_sign_in_at` is a fact about the person.
    let row = Staff::find(repositories.as_ref(), "stf_fresh")
        .await?
        .context("the staff row survives")?;
    assert_eq!(row.merchant_id, "merchant_a");
    assert!(row.is_admin, "is_admin stays on StaffMember");
    let enrolled = Staff::find(repositories.as_ref(), "stf_enrolled")
        .await?
        .context("and so does the other")?;
    assert!(
        enrolled.last_sign_in_at.is_some(),
        "last_sign_in_at stays on StaffMember — it is when this PERSON last signed in"
    );

    Ok(())
}

/// `time::OffsetDateTime::now_utc()`, named so the assertions above read as
/// assertions rather than as plumbing.
fn now_secs() -> time::OffsetDateTime {
    time::OffsetDateTime::now_utc()
}

/// **The replay guard, moved and still a compare-and-swap.** Only one caller
/// wins a step, and only one enrolment wins a subject.
///
/// This is the pre-ADR-0019 test
/// `the_staff_guards_are_compare_and_swaps_and_only_one_caller_wins`, pointed
/// at `credentials`. Both properties it pinned moved there — the replay guard
/// is `Credentials::advance_counter` and the enrolment guard is a partial
/// unique index instead of a `WHERE` clause — and **the assertions did not
/// weaken on the way**, which is the point: a split that quietly relaxed
/// either would look exactly like a split that did not.
///
/// `vpay_api::staff` reaches the enrolment path only when the credential read
/// it just did said unenrolled, so an HTTP test cannot make a second caller
/// reach it at all: by then the row exists and the handler takes the stored-
/// secret path. That is what made the old enrolment guard's mutation
/// invisible to `staff_sign_in.rs`, and it is why this test is here and not
/// there.
///
/// The decisive mutations, one per assertion, and each was **run**:
///
/// * drop `credentials_one_singleton_kind_per_staff_member` — the second
///   enrolment succeeds and the stored secret becomes the loser's;
/// * delete `.where_(credential::counter().lt(counter))` from
///   `advance_counter` — a spent step is accepted again;
/// * change that filter to `lte` — the same, one step wider.
#[tokio::test]
async fn the_credential_guards_are_compare_and_swaps_and_only_one_caller_wins() -> anyhow::Result<()>
{
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    Staff::create(
        repositories.as_ref(),
        NewStaff {
            id: "stf_guards".to_owned(),
            merchant_id: "merchant_a".to_owned(),
            email: "guards@example.test".to_owned(),
            display_name: "Ada".to_owned(),
            is_admin: false,
            now,
        },
    )
    .await
    .context("creating the staff member")?;

    let totp = |id: &str, secret: &str| NewCredential {
        id: id.to_owned(),
        staff_member_id: Some("stf_guards".to_owned()),
        kind: CredentialKind::Totp,
        material: Some(secret.to_owned()),
        issuer: None,
        subject: None,
        must_change: false,
        expires_at: None,
        now,
    };

    // --- enrolment happens once -------------------------------------------
    Credentials::create(repositories.as_ref(), totp("cred_first", "first-secret"))
        .await
        .context("the first enrolment wins")?;
    let err = Credentials::create(repositories.as_ref(), totp("cred_second", "second-secret"))
        .await
        .expect_err(
            "the second must LOSE — otherwise whoever reaches the enrolment screen second \
             replaces an enrolled staff member's second factor, with nothing but the password \
             in front of it",
        );
    eprintln!("observed rejection: {err}");
    assert!(
        matches!(
            vpay_core::Classify::category(&err),
            vpay_core::Category::Conflict
        ),
        "a second TOTP credential is a conflict, not an outage: {err}"
    );

    let stored = Credentials::find_for_staff_member(
        repositories.as_ref(),
        "stf_guards",
        CredentialKind::Totp,
    )
    .await?
    .context("the totp credential is there")?;
    assert_eq!(
        stored.material.as_deref(),
        Some("first-secret"),
        "the stored secret is the winner's, which is what `did not replace` means"
    );
    assert_eq!(stored.id, "cred_first");

    // --- a TOTP step is spent once ----------------------------------------
    assert_eq!(
        stored.counter, 0,
        "seeded, so `NULL < step` cannot bite — the whole reason the column is NOT NULL"
    );
    assert!(
        Credentials::advance_counter(repositories.as_ref(), "cred_first", 100, now).await?,
        "a fresh step is accepted"
    );
    assert!(
        !Credentials::advance_counter(repositories.as_ref(), "cred_first", 100, now).await?,
        "the SAME step must be refused — this is the whole of the replay defence"
    );
    assert!(
        !Credentials::advance_counter(repositories.as_ref(), "cred_first", 99, now).await?,
        "and so must an EARLIER one: the +/-1 skew window admits three codes at any instant, \
         and a guard that only refused equality would leave the older two replayable"
    );
    assert!(
        Credentials::advance_counter(repositories.as_ref(), "cred_first", 101, now).await?,
        "a later step is a different code, or nobody could ever sign in twice"
    );

    // --- an absent credential moves nothing --------------------------------
    assert!(
        !Credentials::advance_counter(repositories.as_ref(), "cred_nobody", 200, now).await?,
        "a compare-and-swap against a row that does not exist matches nothing"
    );
    assert!(
        !Credentials::replace_material(repositories.as_ref(), "cred_nobody", "hash", now).await?
    );
    assert!(!Staff::record_sign_in(repositories.as_ref(), "stf_nobody", now).await?);

    Ok(())
}

/// **A credential cannot outlive its subject**, and the database is what says
/// so rather than a convention.
///
/// This is the integrity property ADR-0019 decision 2 claims for the FK fork,
/// asserted rather than assumed. It is the half a cascade covers; the other
/// half — an *anonymised* customer, whose row stays and for whom no cascade
/// fires — is named in that decision and has no code to test yet, because
/// `customer_id` does not exist.
///
/// The decisive mutation: change `REFERENCES staff_members (id) ON DELETE
/// CASCADE` to `ON DELETE NO ACTION` in migration 0044 and the delete below
/// fails with a foreign-key violation; drop the `REFERENCES` clause entirely
/// and the credentials survive their subject, which is the orphan the
/// polymorphic fork would have made unnoticeable.
#[tokio::test]
async fn a_credential_cannot_outlive_its_subject() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    Staff::create(
        repositories.as_ref(),
        NewStaff {
            id: "stf_doomed".to_owned(),
            merchant_id: "merchant_a".to_owned(),
            email: "doomed@example.test".to_owned(),
            display_name: "Ada".to_owned(),
            is_admin: false,
            now,
        },
    )
    .await?;
    for (id, kind, material) in [
        ("cred_pw", CredentialKind::Password, "the-hash"),
        ("cred_totp", CredentialKind::Totp, "the-secret"),
    ] {
        Credentials::create(
            repositories.as_ref(),
            NewCredential {
                id: id.to_owned(),
                staff_member_id: Some("stf_doomed".to_owned()),
                kind,
                material: Some(material.to_owned()),
                issuer: None,
                subject: None,
                must_change: false,
                expires_at: None,
                now,
            },
        )
        .await?;
    }

    // A credential with NO subject is refused outright — the other half of
    // "exactly one", and the one a nullable column would otherwise admit.
    let orphan = Credentials::create(
        repositories.as_ref(),
        NewCredential {
            id: "cred_orphan".to_owned(),
            staff_member_id: None,
            kind: CredentialKind::Password,
            material: Some("nobody's".to_owned()),
            issuer: None,
            subject: None,
            must_change: false,
            expires_at: None,
            now,
        },
    )
    .await
    .expect_err("credentials_has_exactly_one_subject refuses a credential with no subject");
    eprintln!("observed rejection: {orphan}");

    // And one naming a subject that does not exist.
    let dangling = Credentials::create(
        repositories.as_ref(),
        NewCredential {
            id: "cred_dangling".to_owned(),
            staff_member_id: Some("stf_nobody".to_owned()),
            kind: CredentialKind::Password,
            material: Some("nobody's".to_owned()),
            issuer: None,
            subject: None,
            must_change: false,
            expires_at: None,
            now,
        },
    )
    .await
    .expect_err("the foreign key refuses a credential for a staff member that does not exist");
    eprintln!("observed rejection: {dangling}");

    // --- and the cascade -----------------------------------------------------
    assert!(
        Staff::delete(repositories.as_ref(), "stf_doomed").await?,
        "the staff row is removed"
    );
    let survivors: i64 =
        sqlx::query_scalar("SELECT count(*) FROM credentials WHERE staff_member_id = $1")
            .bind("stf_doomed")
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        survivors, 0,
        "a credential outlived its subject — an authenticator with nobody to authenticate"
    );

    Ok(())
}

/// **The per-kind uniqueness rules fire, and they are not one rule.**
///
/// Three separate statements, which is ADR-0019 decision 3: one password per
/// subject, at most one federated link per issuer per subject, and
/// `(issuer, subject)` unique across the whole deployment. Plus the negative
/// that makes them per-kind rather than global — several WebAuthn keys are
/// correct, and so are two federated links at two different issuers.
///
/// None of these is visible to any compile-time gate: `cratestack` cannot see
/// an undeclared index at all, so dropping one is silent everywhere except
/// here.
///
/// The decisive mutations, one per block, and each was **run**:
///
/// * drop `credentials_one_singleton_kind_per_staff_member` — the second
///   password lands and the subject has two;
/// * drop `credentials_one_federated_link_per_issuer` — one person holds two
///   links at one issuer;
/// * drop `credentials_federated_identity_key` — two staff members claim one
///   IdP identity, which is the federated equivalent of two people sharing a
///   password hash.
#[tokio::test]
async fn the_per_kind_uniqueness_rules_fire() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    for (id, email) in [
        ("stf_ada", "ada@example.test"),
        ("stf_grace", "grace@example.test"),
    ] {
        Staff::create(
            repositories.as_ref(),
            NewStaff {
                id: id.to_owned(),
                merchant_id: "merchant_a".to_owned(),
                email: email.to_owned(),
                display_name: "Someone".to_owned(),
                is_admin: false,
                now,
            },
        )
        .await?;
    }

    let secret = |id: &str, staff: &str, kind: CredentialKind| NewCredential {
        id: id.to_owned(),
        staff_member_id: Some(staff.to_owned()),
        kind,
        material: Some(format!("{id}-material")),
        issuer: None,
        subject: None,
        must_change: false,
        expires_at: None,
        now,
    };
    let federated = |id: &str, staff: &str, issuer: &str, subject: &str| NewCredential {
        id: id.to_owned(),
        staff_member_id: Some(staff.to_owned()),
        kind: CredentialKind::Oidc,
        material: None,
        issuer: Some(issuer.to_owned()),
        subject: Some(subject.to_owned()),
        must_change: false,
        expires_at: None,
        now,
    };

    // --- one password per subject ------------------------------------------
    Credentials::create(
        repositories.as_ref(),
        secret("cred_pw1", "stf_ada", CredentialKind::Password),
    )
    .await?;
    let err = Credentials::create(
        repositories.as_ref(),
        secret("cred_pw2", "stf_ada", CredentialKind::Password),
    )
    .await
    .expect_err("one password per subject");
    eprintln!("observed rejection: {err}");
    assert!(matches!(
        vpay_core::Classify::category(&err),
        vpay_core::Category::Conflict
    ));

    // ... but the OTHER subject may have one, or the index is on the wrong
    // columns and every deployment has exactly one password in total.
    Credentials::create(
        repositories.as_ref(),
        secret("cred_pw3", "stf_grace", CredentialKind::Password),
    )
    .await
    .context("a second SUBJECT may of course have a password")?;

    // --- MANY of the non-singleton kinds are correct -----------------------
    for id in ["cred_key1", "cred_key2", "cred_key3"] {
        Credentials::create(
            repositories.as_ref(),
            secret(id, "stf_ada", CredentialKind::Webauthn),
        )
        .await
        .context("several security keys per person is the whole point of WebAuthn")?;
    }

    // --- at most one federated link per issuer per subject ------------------
    Credentials::create(
        repositories.as_ref(),
        federated(
            "cred_g1",
            "stf_ada",
            "https://accounts.google.com",
            "ada-at-google",
        ),
    )
    .await?;
    let err = Credentials::create(
        repositories.as_ref(),
        federated(
            "cred_g2",
            "stf_ada",
            "https://accounts.google.com",
            "someone-else",
        ),
    )
    .await
    .expect_err("one link per issuer per subject");
    eprintln!("observed rejection: {err}");

    // ... and ACCOUNT LINKING IS MANY-TO-ONE AND MIXED: the same person may
    // hold a link at a *different* issuer, alongside their WebAuthn keys and
    // their password. If this fails, the uniqueness rule was written as "one
    // federated credential per subject", which is the rule for a password and
    // not for a link.
    Credentials::create(
        repositories.as_ref(),
        federated(
            "cred_e1",
            "stf_ada",
            "https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0",
            "ada-at-entra",
        ),
    )
    .await
    .context("one staff member may hold a Google link AND an Entra link")?;

    // --- (issuer, subject) is GLOBALLY unique -------------------------------
    let err = Credentials::create(
        repositories.as_ref(),
        federated(
            "cred_g3",
            "stf_grace",
            "https://accounts.google.com",
            "ada-at-google",
        ),
    )
    .await
    .expect_err(
        "two staff members claiming ONE IdP identity is the federated equivalent of two \
         people sharing a password hash: whoever signs in as (iss, sub) gets whichever row \
         the query returns first",
    );
    eprintln!("observed rejection: {err}");
    assert!(matches!(
        vpay_core::Classify::category(&err),
        vpay_core::Category::Conflict
    ));

    Ok(())
}

/// **A federated credential carries an identity and no secret; every other
/// kind carries a secret and no identity.**
///
/// `credentials_federated_carries_identity_and_no_material` is what keeps
/// `material`'s nullability from being a hole: without it, "material is
/// optional" makes a `password` row with no hash — a credential that verifies
/// against nothing — a legal row.
///
/// Also walks the whole `CredentialKind` vocabulary against the live CHECK,
/// which is the only thing that keeps the Rust enum and
/// `credentials_kind_is_known` in step. Declaring a kind is not implementing
/// it, but a kind the enum spells and the database refuses would be a row no
/// writer could ever insert.
#[tokio::test]
async fn a_kind_spelled_here_is_a_kind_the_database_admits() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    // Bound again so the raw-SQL case below reads as what it is: a shape
    // `NewCredential` cannot express, because `counter` is not a field on it.
    let now = time::OffsetDateTime::now_utc();

    Staff::create(
        repositories.as_ref(),
        NewStaff {
            id: "stf_kinds".to_owned(),
            merchant_id: "merchant_a".to_owned(),
            email: "kinds@example.test".to_owned(),
            display_name: "Ada".to_owned(),
            is_admin: false,
            now,
        },
    )
    .await?;

    // Every one of the eight, in the shape its own kind requires.
    for (index, kind) in CredentialKind::ALL.into_iter().enumerate() {
        let transient = matches!(
            kind,
            CredentialKind::MagicLink | CredentialKind::EmailOtp | CredentialKind::PhoneOtp
        );
        Credentials::create(
            repositories.as_ref(),
            NewCredential {
                id: format!("cred_kind_{index}"),
                staff_member_id: Some("stf_kinds".to_owned()),
                kind,
                material: kind.carries_material().then(|| format!("material-{index}")),
                issuer: (!kind.carries_material()).then(|| "https://idp.example.test".to_owned()),
                subject: (!kind.carries_material()).then(|| format!("subject-{index}")),
                must_change: false,
                expires_at: transient.then(|| now + time::Duration::minutes(10)),
                now,
            },
        )
        .await
        .with_context(|| {
            format!(
                "credentials_kind_is_known refuses {:?}, which CredentialKind spells — the \
                 Rust vocabulary and the CHECK have drifted apart",
                kind
            )
        })?;
    }

    // --- and the shapes the CHECKs exist to refuse --------------------------
    //
    // ON THEIR OWN SUBJECT, and that is not tidiness. The first draft of this
    // test put them on `stf_kinds`, which the loop above had just given one
    // credential of every kind — so a second `hotp` collided with
    // `credentials_one_singleton_kind_per_staff_member` and a second `oidc` at
    // the same issuer collided with `credentials_one_federated_link_per_issuer`.
    // Every `expect_err` below was satisfied by a UNIQUE INDEX, and the CHECK
    // each one names was never consulted at all.
    //
    // Measured: replacing the whole of
    // `credentials_federated_carries_identity_and_no_material` with `TRUE`
    // left this test GREEN. That mutation is the reason for both halves of the
    // fix — a fresh subject, and an assertion naming the constraint, so a case
    // that starts passing for the wrong reason says so instead of staying
    // quiet.
    Staff::create(
        repositories.as_ref(),
        NewStaff {
            id: "stf_shapes".to_owned(),
            merchant_id: "merchant_a".to_owned(),
            email: "shapes@example.test".to_owned(),
            display_name: "Grace".to_owned(),
            is_admin: false,
            now,
        },
    )
    .await?;

    let refused = async |new: NewCredential, constraint: &str| -> anyhow::Result<()> {
        let id = new.id.clone();
        let err = Credentials::create(repositories.as_ref(), new)
            .await
            .err()
            .with_context(|| format!("{id} must be refused, and by {constraint}"))?;
        let rendered = err.to_string();
        eprintln!("observed rejection: {rendered}");
        anyhow::ensure!(
            rendered.contains(constraint),
            "{id} was refused, but by something other than {constraint}: {rendered}. A case \
             that passes for the wrong reason is worse than one that fails."
        );
        Ok(())
    };

    // A secret-bearing kind with NO material: a credential that verifies
    // against nothing. THIS is what a nullable `material` column would
    // otherwise admit, and it is the whole reason the CHECK is per-kind
    // rather than the column being `NOT NULL`.
    refused(
        NewCredential {
            id: "cred_hollow".to_owned(),
            staff_member_id: Some("stf_shapes".to_owned()),
            kind: CredentialKind::Hotp,
            material: None,
            issuer: None,
            subject: None,
            must_change: false,
            expires_at: None,
            now,
        },
        "credentials_federated_carries_identity_and_no_material",
    )
    .await?;

    // A federated credential WITH a secret: an issuer crammed in beside
    // material is exactly the confusion the split exists to prevent.
    refused(
        NewCredential {
            id: "cred_confused".to_owned(),
            staff_member_id: Some("stf_shapes".to_owned()),
            kind: CredentialKind::Oidc,
            material: Some("a-secret-a-federated-credential-should-not-have".to_owned()),
            issuer: Some("https://other-idp.example.test".to_owned()),
            subject: Some("someone".to_owned()),
            must_change: false,
            expires_at: None,
            now,
        },
        "credentials_federated_carries_identity_and_no_material",
    )
    .await?;

    // And the other direction: a federated credential with no identity at
    // all, which would be a row that names nobody at no issuer.
    refused(
        NewCredential {
            id: "cred_anonymous".to_owned(),
            staff_member_id: Some("stf_shapes".to_owned()),
            kind: CredentialKind::Oidc,
            material: None,
            issuer: None,
            subject: None,
            must_change: false,
            expires_at: None,
            now,
        },
        "credentials_federated_carries_identity_and_no_material",
    )
    .await?;

    // A transient kind that never expires: a permanent bearer credential
    // sitting in an inbox.
    refused(
        NewCredential {
            id: "cred_forever".to_owned(),
            staff_member_id: Some("stf_shapes".to_owned()),
            kind: CredentialKind::MagicLink,
            material: Some("a-link-digest".to_owned()),
            issuer: None,
            subject: None,
            must_change: false,
            expires_at: None,
            now,
        },
        "credentials_transient_kinds_expire",
    )
    .await?;

    // Only a password may demand replacement.
    refused(
        NewCredential {
            id: "cred_mustchange".to_owned(),
            staff_member_id: Some("stf_shapes".to_owned()),
            kind: CredentialKind::Webauthn,
            material: Some("a-public-key".to_owned()),
            issuer: None,
            subject: None,
            must_change: true,
            expires_at: None,
            now,
        },
        "credentials_only_a_password_may_require_change",
    )
    .await?;

    // A counter below the seed.
    let err = sqlx::query(
        "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, subject,
             counter, must_change, expires_at, created_at, updated_at)
         VALUES ('cred_negative', 'stf_shapes', 'totp', 'x', NULL, NULL,
             -1, FALSE, NULL, now(), now())",
    )
    .execute(&_pool)
    .await
    .expect_err("a step is never negative")
    .to_string();
    eprintln!("observed rejection: {err}");
    assert!(
        err.contains("credentials_counter_is_not_negative"),
        "refused by the wrong constraint: {err}"
    );

    Ok(())
}

/// A subject may hold **zero** secret-bearing credentials, and nothing here
/// assumes otherwise.
///
/// Just-in-time SSO provisioning makes a staff member who has never had a
/// password and never will (ADR-0019 decision 7). The invariant that must NOT
/// exist is "every staff member has a credential", and the way to prove it
/// does not is to create one and read it back.
///
/// The decisive mutation: make `credentials.staff_member_id` the primary key
/// of a mandatory row, or add any `NOT EXISTS` trigger asserting a password —
/// this test is what would go red.
#[tokio::test]
async fn a_staff_member_may_hold_no_credential_at_all() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    Staff::create(
        repositories.as_ref(),
        NewStaff {
            id: "stf_sso".to_owned(),
            merchant_id: "merchant_a".to_owned(),
            email: "sso@example.test".to_owned(),
            display_name: "Provisioned".to_owned(),
            is_admin: false,
            now,
        },
    )
    .await
    .context("a staff member with no credential at all is a legal row")?;

    let row = Staff::find(repositories.as_ref(), "stf_sso")
        .await?
        .context("and reads back")?;
    assert!(row.is_active());

    for kind in CredentialKind::ALL {
        assert!(
            Credentials::find_for_staff_member(repositories.as_ref(), "stf_sso", kind)
                .await?
                .is_none(),
            "{kind:?}: `None` is an ORDINARY answer, not an error — a caller that treats it as \
             impossible panics on the first federated staff member"
        );
    }

    Ok(())
}

/// The one-of-a-kind rules on `staff_members`, at the repository: an address
/// is unique deployment-wide and is looked up **exactly**.
///
/// The exactness is the half worth pinning. `find_by_email` is a plain
/// `email = $1` with no `lower(...)`, deliberately — a functional predicate
/// would let a writer store a form the database and the reader disagreed
/// about — so the canonicalisation is the *caller's* job and
/// `staff_members_email_is_lower_case` is the backstop that refuses one who
/// forgot. This asserts the reader's half: a mixed-case lookup finds nothing.
#[tokio::test]
async fn a_staff_address_is_unique_and_looked_up_exactly() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    let new = |id: &str, email: &str| NewStaff {
        id: id.to_owned(),
        merchant_id: "merchant_a".to_owned(),
        email: email.to_owned(),
        display_name: "Ada".to_owned(),
        is_admin: false,
        now,
    };

    Staff::create(repositories.as_ref(), new("stf_one", "ada@example.test")).await?;

    let err = Staff::create(repositories.as_ref(), new("stf_two", "ada@example.test"))
        .await
        .expect_err("a second account for one address must fail, not overwrite the first");
    eprintln!("observed rejection: {err}");
    assert!(
        matches!(
            vpay_core::Classify::category(&err),
            vpay_core::Category::Conflict
        ),
        "a duplicate address is a conflict, not an outage: {err}"
    );

    assert!(
        Staff::find_by_email(repositories.as_ref(), "ada@example.test")
            .await?
            .is_some()
    );
    assert!(
        Staff::find_by_email(repositories.as_ref(), "Ada@Example.Test")
            .await?
            .is_none(),
        "the lookup is exact; canonicalising is the caller's job and \
         staff_members_email_is_lower_case is the backstop"
    );
    assert!(
        Staff::find_by_email(repositories.as_ref(), "nobody@example.test")
            .await?
            .is_none()
    );

    Ok(())
}

/// **`Staff::create` is a `create` and not an `upsert`**, and this is the case
/// where the difference is observable.
///
/// `Staff::create`'s own doc is careful about this and was written that way
/// after a mutation: swapping the builder for an `upsert` leaves
/// `a_staff_address_is_unique_and_looked_up_exactly` above green, because
/// `staff add` mints a fresh `stf_…` every time, so a second account for one
/// address conflicts on `staff_members_email_key` whichever builder is used.
/// The doc named the *other* case — a caller supplying an id already in the
/// table, where an upsert overwrites silently and a create raises — and
/// nothing asserted it, so the exp24 review's mutation M17 stayed uncaught.
/// This is that assertion.
///
/// It is a guard against a **second writer**, not a live one: nothing today
/// supplies its own id. That is exactly why it is worth pinning — the day
/// something does (an import, a restore, a second `staff add` shape), the
/// silent-overwrite failure is one staff member's identity replaced by
/// another's — and, by the cascade on `credentials.staff_member_id`, their
/// credentials deleted with it. No other check in this file would say a word
/// about it.
///
/// The decisive mutation: change `.create(...)` to
/// `.upsert(...)`/`.create_or_update(...)` in `vpay_db::staff` and the
/// `expect_err` below fails.
#[tokio::test]
async fn a_second_create_for_one_staff_id_is_refused_rather_than_overwriting() -> anyhow::Result<()>
{
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    let new = |email: &str, display: &str| NewStaff {
        // The SAME id both times. Two different addresses, so the email index
        // cannot be what refuses the second write and the builder choice is
        // the only thing left.
        id: "stf_collide".to_owned(),
        merchant_id: "merchant_a".to_owned(),
        email: email.to_owned(),
        display_name: display.to_owned(),
        is_admin: false,
        now,
    };

    Staff::create(repositories.as_ref(), new("ada@example.test", "Ada")).await?;

    let err = Staff::create(repositories.as_ref(), new("grace@example.test", "Grace")).await
    .expect_err(
        "a second create for an id already in the table must raise; an upsert here would          silently rewrite one person's password hash, email and second factor to another's",
    );
    eprintln!("observed rejection: {err}");
    assert!(
        matches!(
            vpay_core::Classify::category(&err),
            vpay_core::Category::Conflict
        ),
        "a duplicate primary key is a conflict, not an outage: {err}"
    );

    // The first row is untouched — the half an `Ok(())` would not have proved.
    let row = Staff::find(repositories.as_ref(), "stf_collide")
        .await?
        .expect("the original row is still there");
    assert_eq!(
        row.email, "ada@example.test",
        "the address was not rewritten"
    );
    assert_eq!(
        row.display_name, "Ada",
        "the row was not rewritten — this is the whole point of the builder choice. Since \
         ADR-0019 the password is not on this row to be rewritten; the credential it would \
         have taken with it is `a_credential_cannot_outlive_its_subject`'s cascade"
    );
    assert!(
        Staff::find_by_email(repositories.as_ref(), "grace@example.test")
            .await?
            .is_none(),
        "and the refused write left nothing behind"
    );

    Ok(())
}

/// The **statement** decides which invoice a settled intent pays — not the
/// caller's projection.
///
/// `apply_succeeded` takes the `invoice.paid` body as a parameter, because
/// `vpay-db` does not know the wire shape. That parameter is the one thing in
/// TX1 a caller supplies freely, so the question this case asks is: if the
/// caller hands over a projection of the **wrong** invoice, which row moves?
///
/// `mark_paid_for_intent_in_tx`'s `WHERE payment_intent_id = $1 AND status =
/// 'open'` is the answer: the intent's own invoice is flipped and no other
/// invoice is touched, whatever the body says. The event is then stamped with
/// the `merchant_id` and `object_id` of **the row the statement wrote**, so a
/// mismatched body cannot even mislabel the event's subject.
///
/// **The decisive mutation:** widen that `WHERE` to anything the caller can
/// influence — for instance keying the flip on an invoice id taken from the
/// event body — and the second assertion below finds `in_settle_other` paid
/// by an intent that was never bound to it.
#[tokio::test]
async fn a_settlement_pays_only_the_invoice_its_own_intent_is_bound_to() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    live_charge(
        repositories.as_ref(),
        "pi_settle_bound",
        "ch_settle_bound",
        "processing",
        "submitted",
    )
    .await?;
    repositories
        .insert(&fixture_intent("pi_settle_other", "XAF"))
        .await?;

    // Two open invoices of the same merchant, each bound to its own intent.
    // The ids differ in length because `open_invoice_for` derives the invoice
    // number from it, and `invoices_merchant_number_key` is unique per
    // merchant — two equal-length ids would collide on the fixture itself.
    open_invoice_for(&pool, "in_settle_bound", "pi_settle_bound").await?;
    open_invoice_for(&pool, "in_settle_other_x", "pi_settle_other").await?;

    // The caller's projection names the invoice this intent is NOT paying.
    let wrong_body = json!({
        "id": "in_settle_other_x",
        "object": "invoice",
        "status": "paid",
    });
    let settled = repositories
        .apply_succeeded(
            "ch_settle_bound",
            None,
            "evt_settle_bound_intent",
            &json!({ "id": "pi_settle_bound" }),
            Some(vpay_db::InvoicePaidEvent {
                event_id: "evt_settle_bound_invoice",
                data: &wrong_body,
            }),
        )
        .await?;
    assert!(settled.is_some(), "the charge settles");

    assert_eq!(
        invoice_state(&pool, "in_settle_bound").await?,
        ("paid".to_owned(), 5000, 0),
        "the invoice the intent is bound to is the one that is paid"
    );
    assert_eq!(
        invoice_state(&pool, "in_settle_other_x").await?,
        ("open".to_owned(), 0, 5000),
        "no invoice but the intent's own may be moved by its settlement"
    );

    // The event names the row the statement wrote, whatever the body said.
    let pending = repositories.pending_page(10).await?;
    let invoice_event = pending
        .iter()
        .find(|event| event.event_type == "invoice.paid")
        .context("the settlement emitted an invoice.paid")?;
    assert_eq!(
        invoice_event.object_id, "in_settle_bound",
        "`object_id` comes off the flipped row, not off the caller's body"
    );

    Ok(())
}

fn fixture_session(
    id: &str,
    merchant_id: &str,
    payment_intent_id: &str,
) -> vpay_db::NewCheckoutSession {
    vpay_db::NewCheckoutSession {
        id: id.to_owned(),
        merchant_id: merchant_id.to_owned(),
        payment_intent_id: payment_intent_id.to_owned(),
        livemode: false,
        ui_mode: "hosted".to_owned(),
        success_url: Some("https://merchant.example/ok".to_owned()),
        cancel_url: Some("https://merchant.example/no".to_owned()),
        return_url: None,
        customer_id: None,
        publishable_key: "pk_test_0123456789abcdef".to_owned(),
        client_secret_suffix: vpay_core::ids::client_secret_suffix(),
        return_token: vpay_core::ids::return_token(),
        expires_at: time::OffsetDateTime::now_utc() + time::Duration::hours(24),
        created_at: time::OffsetDateTime::now_utc(),
    }
}

/// An intent for an arbitrary merchant, so a second tenant can own one.
fn fixture_intent_for(id: &str, merchant_id: &str) -> vpay_db::NewPaymentIntent {
    vpay_db::NewPaymentIntent {
        merchant_id: merchant_id.to_owned(),
        ..fixture_intent(id, "XAF")
    }
}

/// `get_for_merchant` is merchant-scoped **in the statement**, and another
/// tenant's session is indistinguishable from a missing one.
///
/// THE MUTATION THIS REFUSES: delete
/// `.where_(checkout_session::merchant_id().eq(..))` from
/// `CheckoutSessions::get_for_merchant`. The method still compiles, still
/// answers the owner correctly, and every other test in this repository
/// stays green — while `GET /v1/checkout/sessions/{id}` starts handing any
/// merchant any other merchant's session, including its
/// `client_secret_suffix`, which confirms a payment with no merchant token.
///
/// That is why the assertion is `None` for the second tenant and not merely
/// `Some` for the first: a test that only checked the happy path would pass
/// under the mutation.
#[tokio::test]
async fn a_session_read_for_the_wrong_merchant_is_indistinguishable_from_a_missing_one()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent_for("pi_tenant_a", "merchant_a"))
        .await
        .context("merchant_a's intent inserts")?;
    CheckoutSessions::create(
        &*repositories,
        &fixture_session("cs_tenant_a", "merchant_a", "pi_tenant_a"),
    )
    .await
    .context("merchant_a's session is created")?;

    let mine = CheckoutSessions::get_for_merchant(&*repositories, "merchant_a", "cs_tenant_a")
        .await
        .context("the owning merchant's read must succeed")?;
    assert_eq!(
        mine.map(|row| row.id),
        Some("cs_tenant_a".to_owned()),
        "the owning merchant must be able to read its own session — if this is the assertion \
         that failed, the read is broken rather than leaky"
    );

    let theirs = CheckoutSessions::get_for_merchant(&*repositories, "merchant_b", "cs_tenant_a")
        .await
        .context("the read for another tenant must not error")?;
    assert!(
        theirs.is_none(),
        "another tenant read merchant_a's checkout session. The merchant_id predicate is gone \
         from the statement, and with it the property that makes a foreign id and a missing id \
         the same 404 — see vpay_db::checkout_sessions::get_for_merchant"
    );

    // And the unscoped read still sees it, so the `None` above is the tenant
    // predicate refusing rather than the row having failed to exist at all.
    // Without this, deleting the seed would also make the assertion pass.
    let unscoped = repositories
        .get_by_id_unscoped("cs_tenant_a")
        .await
        .context("the unscoped read must succeed")?;
    assert_eq!(
        unscoped.map(|row| row.merchant_id),
        Some("merchant_a".to_owned()),
        "the row must genuinely exist, or the refusal above proves nothing"
    );

    Ok(())
}

/// `find_open_by_intent` carries its `status = 'open'` predicate, and
/// `find_latest_by_intent` deliberately does not.
///
/// THE MUTATION THIS REFUSES, twice over:
///
///   * delete `.where_(checkout_session::status().eq(OPEN..))` from
///     `find_open_by_intent` — the confirm path would then treat an expired
///     session as live and drive a payer through a checkout that is over.
/// **What it does NOT refuse, corrected 2026-09-07 after the mutation was
/// actually run:** deleting `.order_by(checkout_session::seq().desc())` from
/// `latest_by_intent_query`. This test claimed to catch that and it does not
/// — measured, it stays GREEN. The live `checkout_sessions_intent_seq_idx` is
/// `(payment_intent_id, seq DESC)`, so Postgres answers an unordered
/// `LIMIT 1` out of that index in seq-descending order anyway and the right
/// row comes back for the wrong reason. That guarantee is asserted where it
/// is made instead, on the rendered SQL, by
/// `checkout_sessions::tests::the_latest_session_query_orders_by_seq_and_takes_one`
/// — which is red in a millisecond under the same mutation.
///
/// The `find_latest_by_intent` assertions below are kept anyway, because they
/// pin something that test cannot: that the query answers the newest session
/// **whatever its status**, which is a behaviour and not a statement shape.
///
/// The two are asserted together because the difference between them is the
/// point: `find_latest_by_intent` answering the expired session is CORRECT
/// (it is what lets a caller tell "no session was ever created" from "the
/// session that was created is over"), and `find_open_by_intent` answering it
/// is a defect.
#[tokio::test]
async fn the_open_session_read_filters_by_status_and_the_latest_read_orders_by_seq()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    seed_reference_data(repositories.as_ref()).await?;

    repositories
        .insert(&fixture_intent_for("pi_two_sessions", "merchant_a"))
        .await
        .context("the intent inserts")?;

    // The older session, then expired — `checkout_sessions_one_open_per_intent`
    // is a partial unique index over `status = 'open'`, so the first has to
    // stop being open before the second can be created. That is the real
    // sequence a merchant produces by abandoning a checkout and starting
    // another, not a contrivance to make the test work.
    CheckoutSessions::create(
        &*repositories,
        &fixture_session("cs_older", "merchant_a", "pi_two_sessions"),
    )
    .await
    .context("the first session is created")?;
    let expired = repositories
        .expire("merchant_a", "cs_older")
        .await
        .context("expiring the first session must not error")?;
    assert!(
        expired.is_some(),
        "the first session must actually expire, or the second create below fails on the \
         partial unique index and this test proves nothing"
    );
    CheckoutSessions::create(
        &*repositories,
        &fixture_session("cs_newer", "merchant_a", "pi_two_sessions"),
    )
    .await
    .context("the second session is created")?;

    // `seq` is what decides "latest", and it is what the mutation removes.
    // Asserted from the database rather than assumed, so a future change to
    // the identity column cannot make this test quietly meaningless.
    let seqs: Vec<(String, i64)> =
        sqlx::query_as("SELECT id, seq FROM checkout_sessions ORDER BY seq")
            .fetch_all(&pool)
            .await
            .context("reading the two sessions' seq values")?;
    assert_eq!(
        seqs.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        ["cs_older", "cs_newer"],
        "the fixture must have been created in the order this test assumes"
    );

    let open = vpay_db::CheckoutSessions::find_open_by_intent(&*repositories, "pi_two_sessions")
        .await
        .context("the open read must not error")?;
    assert_eq!(
        open.map(|row| row.id),
        Some("cs_newer".to_owned()),
        "find_open_by_intent answered something other than the one open session. If it \
         answered cs_older, the status predicate is gone and the confirm path can now drive a \
         payer through an expired checkout"
    );

    let latest = repositories
        .find_latest_by_intent("pi_two_sessions")
        .await
        .context("the latest read must not error")?;
    assert_eq!(
        latest.map(|row| row.id),
        Some("cs_newer".to_owned()),
        "find_latest_by_intent answered something other than the highest seq. NOTE: this \
         assertion does NOT catch a deleted ORDER BY — see this test's doc comment and \
         the_latest_session_query_orders_by_seq_and_takes_one, which does"
    );

    // The other direction, and the reason these two reads are not one method:
    // once the newest session is itself expired, `find_open_by_intent` must
    // answer nothing while `find_latest_by_intent` still names it.
    repositories
        .expire("merchant_a", "cs_newer")
        .await
        .context("expiring the second session must not error")?;

    assert!(
        vpay_db::CheckoutSessions::find_open_by_intent(&*repositories, "pi_two_sessions")
            .await
            .context("the open read must not error")?
            .is_none(),
        "every session on this intent is expired and find_open_by_intent still found one — the \
         status predicate is not in the statement"
    );
    assert_eq!(
        repositories
            .find_latest_by_intent("pi_two_sessions")
            .await
            .context("the latest read must not error")?
            .map(|row| row.id),
        Some("cs_newer".to_owned()),
        "find_latest_by_intent must still name the newest session whatever its status — that is \
         what lets a caller tell 'never created' from 'over'"
    );

    Ok(())
}

// ------------------------------------------------- rate_limit_windows ----
//
// Added by the exp36 review. `count_attempt` is one statement, and three of
// the things it decides are decided INSIDE it — whether the window has
// elapsed, what the answer resets to, and which rows the sweep takes. Nothing
// exercised any of them against a database: `vpay_api::staff::rate_limit`'s
// unit tests cover `Verdict::of`'s arithmetic over an integer the statement
// hands back, and the integration cases over a booted server all run inside
// one 300-second window, so a `CASE` that never reset would have passed every
// one of them and locked a deployment out of its own dashboard for good.

/// **A window that has elapsed is replaced, and the answer starts again at
/// one.**
///
/// The whole of "fixed window" lives in one `CASE` in `COUNT_ATTEMPT`, and
/// this is the only thing that runs it. `now` is a parameter of
/// `count_attempt` precisely so a test can be on the far side of a boundary
/// without waiting five minutes for it.
///
/// **The mutation:** drop the `window_started_at <= $4` arm from either
/// `CASE` — the counter then climbs for ever and the eleventh wrong password
/// anybody ever types is the last one that account can type. A limiter that
/// never forgets is the durable lockout ADR-0017 refuses.
#[tokio::test]
async fn an_elapsed_rate_limit_window_is_replaced_rather_than_extended() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let window = time::Duration::seconds(300);
    let start = time::OffsetDateTime::now_utc();
    let key = "a".repeat(64);

    for expected in 1..=3_i64 {
        let attempts = repositories
            .count_attempt(&key, "sign_in:email", window, start)
            .await?
            .attempts;
        assert_eq!(attempts, expected, "the position inside the first window");
    }

    // One second short of the boundary: still the same window.
    let attempts = repositories
        .count_attempt(
            &key,
            "sign_in:email",
            window,
            start + window - time::Duration::seconds(1),
        )
        .await?
        .attempts;
    assert_eq!(attempts, 4, "inside the window, the count carries on");

    // At the boundary the window has elapsed — `window_started_at <= now -
    // window` — and is replaced.
    let attempts = repositories
        .count_attempt(&key, "sign_in:email", window, start + window)
        .await?
        .attempts;
    assert_eq!(
        attempts, 1,
        "an elapsed window is a NEW window starting now, so the answer is 1. Anything else is a \
         counter that never forgets, which is a permanent lockout an attacker triggers by \
         guessing at somebody else's address"
    );

    Ok(())
}

/// **The `id` is the budget, and the `scope` column is a label that separates
/// nothing.**
///
/// Worth pinning in exactly this direction, because the opposite is the
/// natural misreading of a table with a `scope` column in it — and acting on
/// it (passing a raw email with two different scopes, say, to save a hash)
/// would silently merge two budgets into one. What keeps the three budgets
/// apart is that `vpay_api::staff::rate_limit` hashes `"<scope>:<value>"`
/// into the `id`; the column exists so an operator reading the table can tell
/// a per-email row from a per-address one, and for nothing else.
///
/// The other half is the ordinary one: two ids are two budgets, and spending
/// one moves nothing else.
#[tokio::test]
async fn the_rate_limit_id_is_the_budget_and_the_scope_column_is_only_a_label() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    let window = time::Duration::seconds(300);
    let now = time::OffsetDateTime::now_utc();
    let (one, two) = ("1".repeat(64), "2".repeat(64));

    for _ in 0..5 {
        repositories
            .count_attempt(&one, "sign_in:email", window, now)
            .await?;
    }
    assert_eq!(
        repositories
            .count_attempt(&two, "sign_in:email", window, now)
            .await?
            .attempts,
        1,
        "another key's first attempt is its first attempt"
    );
    assert_eq!(
        repositories
            .count_attempt(&one, "sign_in:address", window, now)
            .await?
            .attempts,
        6,
        "the SAME id under another scope is the SAME row. The scope column is not part of the \
         key, so a caller that stopped hashing the scope into the id would merge two budgets \
         into one and never notice"
    );

    let label: String = sqlx::query_scalar("SELECT scope FROM rate_limit_windows WHERE id = $1")
        .bind(&one)
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        label, "sign_in:email",
        "and the label a row was born with is the one it keeps — `ON CONFLICT DO UPDATE` does \
         not set it, so a row cannot come to disagree with the digest that named it"
    );

    Ok(())
}

/// **The table an unauthenticated caller populates is bounded, and here is
/// the bound.**
///
/// Migration 0038 and `vpay_db::rate_limits` both claim that a caller
/// spending fresh keys "drains the table faster than they fill it". That is
/// true in the limit and *not* true inside one window — nothing has elapsed
/// yet, so there is nothing to sweep — and the honest statement of the bound
/// is therefore **two rows per attempt for the width of one window, and then
/// flat**. This measures both halves rather than repeating the sentence.
///
/// 1000 fresh keys inside one window: 1000 rows, because the sweep can find
/// nothing elapsed to take. Then 40 attempts past the boundary, each removing
/// up to 32: the table collapses.
///
/// **The mutation:** delete the `LIMIT $5`'s companion — the `DELETE` — and
/// the second count stays at 1040.
#[tokio::test]
async fn the_rate_limit_table_grows_by_one_window_and_is_then_swept() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let window = time::Duration::seconds(300);
    let start = time::OffsetDateTime::now_utc();

    let count = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM rate_limit_windows")
            .fetch_one(&pool)
            .await
    };

    // A thousand keys nobody has ever seen, all inside one window. This is
    // what an attacker spending fresh addresses looks like.
    for n in 0..1000 {
        let key = format!("{n:064}");
        repositories
            .count_attempt(&key, "sign_in:address", window, start)
            .await?;
    }
    let filled = count(pool.clone()).await?;
    assert_eq!(
        filled, 1000,
        "inside one window nothing has elapsed, so the sweep takes nothing and the table holds \
         one row per key. That is the bound — two rows per attempt for the width of one window \
         — and it is not the same claim as `drains faster than they fill`"
    );

    // Past the boundary every one of those rows is elapsed. Each attempt
    // sweeps up to 32, and never the row it is about.
    let later = start + window + time::Duration::seconds(1);
    for n in 0..40 {
        let key = format!("{:064}", 100_000 + n);
        repositories
            .count_attempt(&key, "sign_in:address", window, later)
            .await?;
    }
    let swept = count(pool.clone()).await?;
    assert!(
        swept <= 60,
        "40 attempts sweeping up to 32 elapsed rows each must have drained 1000 stale rows; the \
         table holds {swept}. A table that does not drain is a disk-filling attack with a 401 in \
         front of it"
    );
    assert!(
        swept >= 40,
        "the sweep must never take the row the same statement is INSERTing — `id <> $1` — so the \
         40 live keys are all still there; found {swept}"
    );

    Ok(())
}

/// **A short-window scope's count never sweeps a longer-window row that is
/// still inside its own window.**
///
/// Before migration 0061 the sweep judged every row by the *calling* request's
/// window: a 60-second `lookup:merchant_key` (issue #56) deleted staff
/// `sign_in:email` rows (300 seconds) whose `window_started_at` was more than
/// 60 seconds old but still inside their own 300-second window, resetting their
/// brute-force budget the moment a merchant performed a lookup. `COUNT_ATTEMPT`
/// now stores each row's own `window_expires_at` and sweeps only rows whose own
/// expiry has passed.
///
/// **The mutation:** go back to `window_started_at <= $4` (the calling window's
/// horizon) in the sweep, and the `staff` row below is deleted by the lookup's
/// count — this test then fails on the `remaining == 1` assertion.
#[tokio::test]
async fn a_short_scope_count_never_sweeps_a_longer_scope_row_inside_its_own_window()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();
    let short_window = time::Duration::seconds(60);
    let long_window = time::Duration::seconds(300);

    let staff_key = "s".repeat(64);
    let lookup_key = "l".repeat(64);

    // A staff sign-in counter, opened now, live for 300 seconds.
    repositories
        .count_attempt(&staff_key, "sign_in:email", long_window, now)
        .await?;

    // 100 seconds later — inside the staff row's window (300s) but past a
    // 60-second window's end — a merchant performs a lookup. Its sweep must
    // not take the staff row.
    let later = now + time::Duration::seconds(100);
    repositories
        .count_attempt(&lookup_key, "lookup:merchant_key", short_window, later)
        .await?;

    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM rate_limit_windows WHERE id = $1")
            .bind(&staff_key)
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        remaining, 1,
        "the 300-second staff sign-in row must survive the 60-second lookup's sweep; the lookup \
         must only remove rows whose OWN window has elapsed"
    );

    // Once the staff row's own window has truly elapsed, a later count does
    // take it.
    let past = later + time::Duration::seconds(300);
    let _ = repositories
        .count_attempt(&staff_key, "sign_in:email", long_window, past)
        .await?;
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM rate_limit_windows WHERE id = $1")
        .bind(&staff_key)
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        after, 1,
        "the staff row is replaced (same id), not doubled, once its own window elapses"
    );

    Ok(())
}

// ----------------------------------------------------- envelope_nonces ----
//
// Every nonce below is drawn at run time by `fresh_envelope_nonce`, once per
// claim the test is about and then reused where the test needs the *same*
// value twice (a replay, a race). A literal would be a hard-coded nonce in the
// code's own words, which is what a static analyser reads it as, and it would
// also make two tests against one database collide on the id by accident.

/// `cose:<kid>:<cti>` in cratestack's own shape, 46 characters, new each call.
fn fresh_envelope_nonce() -> String {
    format!(
        "cose:{:08x}:{}",
        uuid::Uuid::new_v4().as_fields().0,
        uuid::Uuid::new_v4().simple()
    )
}

// The replay cache of the signed `/v1` transport (migration 0055, VP-3). The
// two unit tests in `src/envelope_nonces.rs` read the statement's text; these
// run it, because "atomic" and "spares a live row" are claims about Postgres.

/// First use is recorded, and the same nonce again inside its window is a
/// replay: `Ok(false)`, not an error, and the window is **not** extended by
/// the attempt (a replay that renewed the row would let a captured request keep
/// its own cache entry alive forever).
#[tokio::test]
async fn an_envelope_nonce_is_unseen_once_then_a_replay_and_the_replay_does_not_renew_it()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let first_window = time::OffsetDateTime::now_utc() + time::Duration::seconds(600);
    let nonce = fresh_envelope_nonce();
    let sibling = fresh_envelope_nonce();

    assert!(
        repositories
            .record_envelope_nonce_if_unseen(&nonce, first_window)
            .await?,
        "the first use of a nonce is unseen"
    );
    assert!(
        !repositories
            .record_envelope_nonce_if_unseen(&nonce, first_window + time::Duration::seconds(3600))
            .await?,
        "the second use inside the window is a replay"
    );

    let stored: time::OffsetDateTime =
        sqlx::query_scalar("SELECT expires_at FROM envelope_nonces WHERE id = $1")
            .bind(&nonce)
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        stored.unix_timestamp(),
        first_window.unix_timestamp(),
        "a refused replay must leave the live row exactly as it was"
    );

    // Another nonce of the same client is a different request.
    assert!(
        repositories
            .record_envelope_nonce_if_unseen(&sibling, first_window)
            .await?
    );
    Ok(())
}

/// A row whose window has closed and which the sweep has not reached yet is
/// taken over, not treated as a replay: `NonceStore`'s contract says entries
/// past `expires_at` stop counting, and a counter-shaped `cti` reuses small
/// values.
#[tokio::test]
async fn an_envelope_nonce_past_its_window_is_taken_over_rather_than_refused() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    let past = time::OffsetDateTime::now_utc() - time::Duration::seconds(5);
    let future = time::OffsetDateTime::now_utc() + time::Duration::seconds(600);
    let nonce = fresh_envelope_nonce();

    assert!(
        repositories
            .record_envelope_nonce_if_unseen(&nonce, past)
            .await?
    );
    assert!(
        repositories
            .record_envelope_nonce_if_unseen(&nonce, future)
            .await?,
        "an elapsed row is not a replay"
    );
    assert!(
        !repositories
            .record_envelope_nonce_if_unseen(&nonce, future)
            .await?,
        "and once taken over it is live again"
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM envelope_nonces WHERE id = $1")
        .bind(&nonce)
        .fetch_one(&pool)
        .await?;
    assert_eq!(rows, 1, "taken over in place, not duplicated");
    Ok(())
}

/// Atomicity, measured: ten replicas opening one captured request at once get
/// exactly one `true` between them.
#[tokio::test]
async fn concurrent_claims_of_one_envelope_nonce_yield_exactly_one_unseen() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let expires_at = time::OffsetDateTime::now_utc() + time::Duration::seconds(600);

    // Drawn once and shared: the point is ten claims of the SAME nonce.
    let nonce = fresh_envelope_nonce();
    const ATTEMPTS: usize = 10;
    let mut handles = Vec::with_capacity(ATTEMPTS);
    for _ in 0..ATTEMPTS {
        let repositories = Arc::clone(&repositories);
        let nonce = nonce.clone();
        handles.push(tokio::spawn(async move {
            repositories
                .record_envelope_nonce_if_unseen(&nonce, expires_at)
                .await
        }));
    }
    let mut unseen = 0;
    for handle in handles {
        if handle.await.context("a claim task panicked")?? {
            unseen += 1;
        }
    }
    assert_eq!(
        unseen, 1,
        "exactly one of {ATTEMPTS} simultaneous claims may be the first"
    );
    Ok(())
}

/// The sweep removes what closed longer ago than the retention, on the
/// database's clock, and nothing else.
#[tokio::test]
async fn the_envelope_nonce_sweep_takes_only_what_closed_before_the_retention() -> anyhow::Result<()>
{
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();
    let (long_gone, just_closed, live) = (
        fresh_envelope_nonce(),
        fresh_envelope_nonce(),
        fresh_envelope_nonce(),
    );
    for (id, offset) in [(&long_gone, -7200), (&just_closed, -10), (&live, 600)] {
        sqlx::query("INSERT INTO envelope_nonces (id, expires_at) VALUES ($1, $2)")
            .bind(id)
            .bind(now + time::Duration::seconds(offset))
            .execute(&pool)
            .await?;
    }

    let removed = repositories
        .delete_expired_envelope_nonces(std::time::Duration::from_secs(3600))
        .await?;
    assert_eq!(
        removed, 1,
        "only the row that closed two hours ago is past a one-hour retention"
    );

    let mut remaining: Vec<String> =
        sqlx::query_scalar("SELECT id FROM envelope_nonces ORDER BY id")
            .fetch_all(&pool)
            .await?;
    remaining.sort();
    let mut survivors = vec![just_closed, live];
    survivors.sort();
    assert_eq!(remaining, survivors);

    // Nothing left to take: a second sweep removes nothing.
    assert_eq!(
        repositories
            .delete_expired_envelope_nonces(std::time::Duration::from_secs(3600))
            .await?,
        0
    );
    Ok(())
}

/// The table refuses a key outside the column's CHECK (1 to 64 characters),
/// which is the bound the claim relies on, and the refusal is an error, never a
/// silent "unseen".
#[tokio::test]
async fn an_envelope_nonce_longer_than_the_checked_length_is_refused_by_the_table()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let too_long = "x".repeat(65);
    let outcome = repositories
        .record_envelope_nonce_if_unseen(&too_long, time::OffsetDateTime::now_utc())
        .await;
    assert!(
        outcome.is_err(),
        "a 65-character key must be refused, never silently admitted: {outcome:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// ADR-0030: staff single sign-on — the pending flow, the federated lookup, and
// the provisioning transaction.
// ---------------------------------------------------------------------------

fn sso_attempt(id_char: char, now: time::OffsetDateTime) -> vpay_db::NewSsoAttempt {
    vpay_db::NewSsoAttempt {
        id: id_char.to_string().repeat(64),
        state_hash: "s".repeat(64),
        nonce_hash: "n".repeat(64),
        code_verifier: "sealed-verifier".to_owned(),
        is_retry: false,
        now,
    }
}

/// A pending SSO flow is taken **exactly once**, and a second take finds
/// nothing — whichever way the second one arrives.
///
/// The decisive mutation: make `consume` read without deleting (or ignore the
/// delete's row count) and the second assertion reads `Some`.
#[tokio::test]
async fn a_pending_sso_flow_is_consumed_exactly_once() -> anyhow::Result<()> {
    use vpay_db::StaffSsoAttempts;
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    StaffSsoAttempts::create(repositories.as_ref(), sso_attempt('a', now)).await?;

    let first = StaffSsoAttempts::consume(repositories.as_ref(), &"a".repeat(64), now)
        .await?
        .context("the first take finds the flow")?;
    assert_eq!(first.code_verifier, "sealed-verifier");
    assert!(!first.is_retry);
    assert_eq!(
        first.expires_at - first.created_at,
        vpay_db::SSO_ATTEMPT_LIFETIME
    );

    assert!(
        StaffSsoAttempts::consume(repositories.as_ref(), &"a".repeat(64), now)
            .await?
            .is_none(),
        "a flow already taken is gone"
    );
    Ok(())
}

/// Two takes racing on one flow: exactly one wins. This is the
/// compare-and-swap, which no sequential test reaches.
#[tokio::test]
async fn racing_takes_of_one_sso_flow_yield_exactly_one_winner() -> anyhow::Result<()> {
    use vpay_db::StaffSsoAttempts;
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();
    StaffSsoAttempts::create(repositories.as_ref(), sso_attempt('b', now)).await?;

    let id = "b".repeat(64);
    let takes = futures_join_all((0..8).map(|_| {
        let repositories = Arc::clone(&repositories);
        let id = id.clone();
        tokio::spawn(async move {
            StaffSsoAttempts::consume(repositories.as_ref(), &id, now)
                .await
                .map(|row| row.is_some())
        })
    }))
    .await;

    let mut winners = 0;
    for take in takes {
        if take?? {
            winners += 1;
        }
    }
    assert_eq!(winners, 1, "eight racing callbacks, one flow: one winner");
    Ok(())
}

async fn futures_join_all<T>(
    handles: impl Iterator<Item = tokio::task::JoinHandle<T>>,
) -> Vec<Result<T, tokio::task::JoinError>> {
    let mut out = Vec::new();
    for handle in handles.collect::<Vec<_>>() {
        out.push(handle.await);
    }
    out
}

/// An expired flow is refused, and is gone afterwards; the sweep removes
/// expired rows and only those.
#[tokio::test]
async fn an_expired_sso_flow_is_refused_and_the_sweep_removes_only_expired_rows()
-> anyhow::Result<()> {
    use vpay_db::StaffSsoAttempts;
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    let long_ago = now - time::Duration::hours(1);
    StaffSsoAttempts::create(repositories.as_ref(), sso_attempt('c', long_ago)).await?;
    assert!(
        StaffSsoAttempts::consume(repositories.as_ref(), &"c".repeat(64), now)
            .await?
            .is_none(),
        "created an hour ago, lifetime ten minutes"
    );
    let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM staff_sso_attempts")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        remaining, 0,
        "an expired flow that is taken is deleted, not left behind"
    );

    StaffSsoAttempts::create(repositories.as_ref(), sso_attempt('d', long_ago)).await?;
    StaffSsoAttempts::create(repositories.as_ref(), sso_attempt('e', now)).await?;
    let swept = StaffSsoAttempts::sweep_expired_sso_attempts(repositories.as_ref(), now).await?;
    assert_eq!(swept, 1);
    assert!(
        StaffSsoAttempts::consume(repositories.as_ref(), &"e".repeat(64), now)
            .await?
            .is_some(),
        "the live flow survives the sweep"
    );
    Ok(())
}

/// The table's own CHECKs: digests are 64 characters, and a flow cannot
/// expire before it began.
#[tokio::test]
async fn the_sso_attempt_table_refuses_malformed_rows() -> anyhow::Result<()> {
    let (_container, _repositories, pool) = migrated_postgres().await?;

    for (name, sql) in [
        (
            "staff_sso_attempts_id_length",
            "INSERT INTO staff_sso_attempts VALUES ('short', repeat('s',64), repeat('n',64), 'v', false, now(), now() + interval '1 minute')",
        ),
        (
            "staff_sso_attempts_state_hash_length",
            "INSERT INTO staff_sso_attempts VALUES (repeat('a',64), 'short', repeat('n',64), 'v', false, now(), now() + interval '1 minute')",
        ),
        (
            "staff_sso_attempts_nonce_hash_length",
            "INSERT INTO staff_sso_attempts VALUES (repeat('a',64), repeat('s',64), 'short', 'v', false, now(), now() + interval '1 minute')",
        ),
        (
            "staff_sso_attempts_code_verifier_length",
            "INSERT INTO staff_sso_attempts VALUES (repeat('a',64), repeat('s',64), repeat('n',64), '', false, now(), now() + interval '1 minute')",
        ),
        (
            "staff_sso_attempts_lifetime_is_positive",
            "INSERT INTO staff_sso_attempts VALUES (repeat('a',64), repeat('s',64), repeat('n',64), 'v', false, now(), now() - interval '1 minute')",
        ),
    ] {
        let error = sqlx::query(sql).execute(&pool).await.expect_err(name);
        assert!(error.to_string().contains(name), "{name}: {error}");
    }
    Ok(())
}

fn federated(
    staff_id: &str,
    issuer: &str,
    subject: &str,
    now: time::OffsetDateTime,
) -> NewCredential {
    NewCredential {
        id: vpay_core::ids::credential_id(),
        staff_member_id: Some(staff_id.to_owned()),
        kind: CredentialKind::Oidc,
        material: None,
        issuer: Some(issuer.to_owned()),
        subject: Some(subject.to_owned()),
        must_change: false,
        expires_at: None,
        now,
    }
}

fn provisioned(id: &str, email: &str, now: time::OffsetDateTime) -> NewStaff {
    NewStaff {
        id: id.to_owned(),
        merchant_id: "merchant_a".to_owned(),
        email: email.to_owned(),
        display_name: "Provisioned".to_owned(),
        is_admin: false,
        now,
    }
}

/// `find_federated` answers on the **pair**, and on nothing else: the same
/// subject at another issuer is a different identity.
#[tokio::test]
async fn a_federated_link_is_found_by_issuer_and_subject_together() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();

    Staff::create(
        repositories.as_ref(),
        provisioned("stf_a", "a@example.test", now),
    )
    .await?;
    Credentials::create(
        repositories.as_ref(),
        federated(
            "stf_a",
            "https://idp.example.test/realms/staff",
            "sub-1",
            now,
        ),
    )
    .await?;

    let found = Credentials::find_federated(
        repositories.as_ref(),
        "https://idp.example.test/realms/staff",
        "sub-1",
    )
    .await?
    .context("the pair finds the link")?;
    assert_eq!(found.staff_member_id.as_deref(), Some("stf_a"));
    assert_eq!(found.material, None);

    for (issuer, subject) in [
        ("https://idp.example.test/realms/staff", "sub-2"),
        ("https://other.example.test/realms/staff", "sub-1"),
        ("https://idp.example.test/realms/staff/", "sub-1"),
    ] {
        assert!(
            Credentials::find_federated(repositories.as_ref(), issuer, subject)
                .await?
                .is_none(),
            "{issuer} / {subject} is not the linked identity"
        );
    }
    Ok(())
}

/// Provisioning is **atomic**: a member and their link commit together or not
/// at all. Both unique violations roll the whole thing back.
///
/// The decisive mutation: run the two inserts on the pool instead of the
/// transaction (`run` for `run_in_tx`), and the email-collision half leaves
/// nothing behind only by luck — the identity-collision half then leaves an
/// orphan member.
#[tokio::test]
async fn provisioning_a_federated_member_is_atomic() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    let now = time::OffsetDateTime::now_utc();
    let issuer = "https://idp.example.test/realms/staff";

    // Happy path: both rows.
    let outcome: TxOutcome<()> = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.provision_federated_staff_in_tx(
                    &provisioned("stf_one", "one@example.test", now),
                    federated("stf_one", issuer, "sub-1", now),
                )
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
            })
        })
        .await?;
    assert_eq!(outcome, TxOutcome::Commit(()));
    assert!(
        Staff::find(repositories.as_ref(), "stf_one")
            .await?
            .is_some()
    );
    assert!(
        Credentials::find_federated(repositories.as_ref(), issuer, "sub-1")
            .await?
            .is_some()
    );

    // Email already taken: refused, and the credential insert never ran.
    let error = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.provision_federated_staff_in_tx(
                    &provisioned("stf_two", "one@example.test", now),
                    federated("stf_two", issuer, "sub-2", now),
                )
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
            })
        })
        .await
        .expect_err("an address already in use must refuse the whole provisioning");
    assert!(
        matches!(
            error,
            vpay_db::DbError::Persistence(vpay_db::PersistenceError::Unique { .. })
        ),
        "{error:?}"
    );
    assert!(
        Staff::find(repositories.as_ref(), "stf_two")
            .await?
            .is_none()
    );
    assert!(
        Credentials::find_federated(repositories.as_ref(), issuer, "sub-2")
            .await?
            .is_none()
    );

    // Identity already linked (a concurrent first sign-in won): the NEW member
    // must not survive the failed link.
    let error = repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.provision_federated_staff_in_tx(
                    &provisioned("stf_three", "three@example.test", now),
                    federated("stf_three", issuer, "sub-1", now),
                )
                .await?;
                Ok::<_, vpay_db::DbError>(TxOutcome::Commit(()))
            })
        })
        .await
        .expect_err("an identity already linked must refuse the whole provisioning");
    assert!(
        matches!(
            error,
            vpay_db::DbError::Persistence(vpay_db::PersistenceError::Unique { .. })
        ),
        "{error:?}"
    );
    let orphans: i64 =
        sqlx::query_scalar("SELECT count(*) FROM staff_members WHERE id = 'stf_three'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(
        orphans, 0,
        "no member without the link that lets them sign in again"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// VP-6a: console keys (migration 0056) — a person's registered signing key.
// ---------------------------------------------------------------------------

/// A well-shaped key row for `staff`: the SEC1 point is not parsed here (that
/// is `vpay_api::console_keys`' job), only the table's shape rules are
/// exercised, so `ch` stands for both the point and the thumbprint. `ch` must
/// be a lower-case hex digit.
fn console_key(
    id: &str,
    staff: &str,
    ch: char,
    now: time::OffsetDateTime,
) -> vpay_db::NewConsoleKey {
    vpay_db::NewConsoleKey {
        id: id.to_owned(),
        staff_member_id: staff.to_owned(),
        public_key: format!("B{}", "A".repeat(86)),
        thumbprint: ch.to_string().repeat(64),
        label: None,
        lifetime: vpay_db::CONSOLE_KEY_LIFETIME,
        now,
    }
}

async fn staff_for_keys(repositories: &dyn Repositories, id: &str) -> anyhow::Result<()> {
    Staff::create(
        repositories,
        NewStaff {
            id: id.to_owned(),
            merchant_id: "merchant_a".to_owned(),
            email: format!("{id}@example.test"),
            display_name: "Ada".to_owned(),
            is_admin: false,
            now: time::OffsetDateTime::now_utc(),
        },
    )
    .await?;
    Ok(())
}

/// **A console key lives at most thirty days, and the database says so**
/// (owner ruling R3 as amended by [ADR-0038], issue #152), not only the Rust
/// constant.
///
/// Three layers, each with a mutation that was run: the ordinary pairing writes
/// `paired_at + 720 hours` (change `CONSOLE_KEY_LIFETIME` to 31 days and the
/// first assertion fails), a shorter break-glass life is stored as asked, and
/// `console_keys_lives_at_most_thirty_days` refuses a life above 720 hours or at
/// or below zero (drop the CHECK and the 744-hour and 0-hour rows below land; `'720 hours'` ->
/// `'721 hours'` in migration 0063 lands the 720-hours-and-one-microsecond row).
///
/// [ADR-0038]: ../../../../docs/adr/0038-break-glass-console-keys-are-bounded-and-audited.md
#[tokio::test]
async fn a_console_key_lives_at_most_thirty_days_and_the_database_says_so() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    staff_for_keys(repositories.as_ref(), "stf_keys").await?;
    let now = time::OffsetDateTime::now_utc();

    vpay_db::ConsoleKeys::pair_console_key(
        repositories.as_ref(),
        console_key("ck_one", "stf_keys", 'a', now),
    )
    .await?;
    let row = vpay_db::ConsoleKeys::find_console_key(repositories.as_ref(), &"a".repeat(64))
        .await?
        .context("the paired key reads back")?;
    assert_eq!(row.alg, vpay_db::ALG_ESP256);
    assert_eq!(
        row.expires_at - row.paired_at,
        time::Duration::days(30),
        "the ordinary pairing lives exactly thirty days"
    );
    assert_eq!(vpay_db::CONSOLE_KEY_LIFETIME, time::Duration::days(30));
    assert_eq!(vpay_db::BREAK_GLASS_KEY_LIFETIME, time::Duration::hours(24));
    assert_eq!(row.revoked_at, None);

    // A shorter break-glass life (#152) is a valid row: the constraint is an
    // upper bound, not an equality.
    let mut short = console_key("ck_short", "stf_keys", 'd', now);
    short.lifetime = vpay_db::BREAK_GLASS_KEY_LIFETIME;
    vpay_db::ConsoleKeys::pair_console_key(repositories.as_ref(), short).await?;
    let short_row = vpay_db::ConsoleKeys::find_console_key(repositories.as_ref(), &"d".repeat(64))
        .await?
        .context("the break-glass key reads back")?;
    assert_eq!(
        short_row.expires_at - short_row.paired_at,
        time::Duration::hours(24),
        "a break-glass key lives the shorter life it was paired with"
    );

    // The table's own bound, written around the repository so only the CHECK
    // decides: exactly 720 hours and a 29-day life are accepted, one microsecond
    // more than 720 hours is refused. `now()` is one value inside a statement,
    // so `expires_at - paired_at` is exactly the interval.
    let insert = |name: &'static str, thumbprint: char, interval: &'static str| {
        let pool = pool.clone();
        async move {
            // `AssertSqlSafe`: `interval` is one of the literals below.
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "INSERT INTO console_keys (id, staff_member_id, alg, public_key, thumbprint, label,
                     paired_at, expires_at, revoked_at)
                 VALUES ('{name}', 'stf_keys', 'esp256', 'B{a}', '{b}', NULL,
                     now(), now() + interval '{interval}', NULL)",
                a = "A".repeat(86),
                b = thumbprint.to_string().repeat(64),
            )))
            .execute(&pool)
            .await
        }
    };
    for (name, thumbprint, interval) in [("ck_720", 'e', "720 hours"), ("ck_29d", 'f', "696 hours")]
    {
        insert(name, thumbprint, interval)
            .await
            .unwrap_or_else(|error| panic!("{name} ({interval}) is within the bound: {error}"));
    }
    for (name, thumbprint, interval) in [
        ("ck_720_1us", '1', "720 hours 1 microsecond"),
        ("ck_31", '2', "744 hours"),
        ("ck_0", '3', "0 hours"),
        ("ck_neg", '4', "-1 hours"),
    ] {
        let error = insert(name, thumbprint, interval)
            .await
            .expect_err("a life above 720 hours or at or below zero is refused by the table");
        assert!(
            error
                .to_string()
                .contains("console_keys_lives_at_most_thirty_days"),
            "{name} ({interval}) was refused by the wrong constraint: {error}"
        );
    }
    Ok(())
}

/// **Liveness is `revoked_at IS NULL and expires_at > now`, read on every
/// call, with no cache** — the property "revocation takes effect on the next
/// request" and "an expired key stops authenticating" both rest on.
///
/// The decisive mutations, each **run**: drop the `revoked_at().is_null()`
/// filter from `live_console_keys_for_kid` (the revoked key is still returned);
/// drop the `expires_at().gt(now)` filter (the 31-day-old key is still
/// returned); change `gt` to `gte` and the boundary assertion fails.
#[tokio::test]
async fn a_console_key_is_live_until_it_expires_or_is_revoked() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    staff_for_keys(repositories.as_ref(), "stf_live").await?;
    let now = time::OffsetDateTime::now_utc();
    let repos = repositories.as_ref();

    // Paired 29 days ago: one day left. Paired 31 days ago: expired yesterday.
    vpay_db::ConsoleKeys::pair_console_key(
        repos,
        console_key("ck_fresh", "stf_live", 'a', now - time::Duration::days(29)),
    )
    .await?;
    let mut old = console_key("ck_old", "stf_live", 'a', now - time::Duration::days(31));
    old.thumbprint = format!("a{}", "c".repeat(63));
    vpay_db::ConsoleKeys::pair_console_key(repos, old).await?;

    let kid = "a".repeat(16);
    let live = vpay_db::ConsoleKeys::live_console_keys_for_kid(repos, &kid, now).await?;
    assert_eq!(
        live.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        ["ck_fresh"],
        "the key paired 31 days ago is expired and must not resolve"
    );

    // The instant of expiry is already expired.
    let fresh = vpay_db::ConsoleKeys::find_console_key(repos, &"a".repeat(64))
        .await?
        .context("fresh key")?;
    assert!(
        vpay_db::ConsoleKeys::live_console_keys_for_kid(repos, &kid, fresh.expires_at)
            .await?
            .is_empty(),
        "expires_at <= now is expired"
    );
    assert_eq!(
        vpay_db::ConsoleKeys::live_console_keys_for_kid(
            repos,
            &kid,
            fresh.expires_at - time::Duration::seconds(1)
        )
        .await?
        .len(),
        1
    );

    // Revocation: effective on the very next read, set once.
    assert!(vpay_db::ConsoleKeys::revoke_console_key(repos, &"a".repeat(64), now).await?);
    assert!(
        vpay_db::ConsoleKeys::live_console_keys_for_kid(repos, &kid, now)
            .await?
            .is_empty(),
        "a revoked key resolves to nothing on the next read"
    );
    let first = vpay_db::ConsoleKeys::find_console_key(repos, &"a".repeat(64))
        .await?
        .context("the row is never deleted")?
        .revoked_at
        .context("revoked_at is stamped")?;
    assert!(
        !vpay_db::ConsoleKeys::revoke_console_key(
            repos,
            &"a".repeat(64),
            now + time::Duration::hours(1)
        )
        .await?,
        "a second revoke changes nothing"
    );
    assert_eq!(
        vpay_db::ConsoleKeys::find_console_key(repos, &"a".repeat(64))
            .await?
            .and_then(|row| row.revoked_at),
        Some(first),
        "revoked_at keeps its first value"
    );
    assert!(!vpay_db::ConsoleKeys::revoke_console_key(repos, &"9".repeat(64), now).await?);
    Ok(())
}

/// A thumbprint is taken forever: a revoked or expired key cannot be paired
/// again, and `kid` lookups find every live candidate that shares the 8 bytes.
#[tokio::test]
async fn a_thumbprint_is_taken_for_good_and_a_kid_finds_every_live_candidate() -> anyhow::Result<()>
{
    let (_container, repositories, _pool) = migrated_postgres().await?;
    staff_for_keys(repositories.as_ref(), "stf_taken").await?;
    staff_for_keys(repositories.as_ref(), "stf_other").await?;
    let now = time::OffsetDateTime::now_utc();
    let repos = repositories.as_ref();

    vpay_db::ConsoleKeys::pair_console_key(repos, console_key("ck_first", "stf_taken", 'e', now))
        .await?;
    vpay_db::ConsoleKeys::revoke_console_key(repos, &"e".repeat(64), now).await?;
    let again = vpay_db::ConsoleKeys::pair_console_key(
        repos,
        console_key("ck_again", "stf_other", 'e', now),
    )
    .await
    .expect_err("a revoked thumbprint stays taken");
    assert!(
        matches!(
            again,
            vpay_db::DbError::Persistence(vpay_db::PersistenceError::Unique { .. })
        ),
        "{again:?}"
    );

    // Two different keys whose thumbprints share the same first 16 characters.
    let mut one = console_key("ck_kid_a", "stf_taken", '1', now);
    one.thumbprint = format!("{}{}", "1".repeat(16), "a".repeat(48));
    let mut two = console_key("ck_kid_b", "stf_other", '1', now);
    two.thumbprint = format!("{}{}", "1".repeat(16), "b".repeat(48));
    vpay_db::ConsoleKeys::pair_console_key(repos, one).await?;
    vpay_db::ConsoleKeys::pair_console_key(repos, two).await?;
    let found =
        vpay_db::ConsoleKeys::live_console_keys_for_kid(repos, &"1".repeat(16), now).await?;
    assert_eq!(
        found.len(),
        2,
        "the caller verifies each candidate's signature"
    );
    assert!(
        vpay_db::ConsoleKeys::live_console_keys_for_kid(repos, &"2".repeat(16), now)
            .await?
            .is_empty()
    );

    // A key for a member that does not exist is refused by the foreign key.
    let dangling = vpay_db::ConsoleKeys::pair_console_key(
        repos,
        console_key("ck_dangling", "stf_nobody", 'f', now),
    )
    .await
    .expect_err("the FK refuses a key for nobody");
    assert!(
        matches!(
            dangling,
            vpay_db::DbError::Persistence(vpay_db::PersistenceError::ForeignKey { .. })
        ),
        "{dangling:?}"
    );
    Ok(())
}

/// The table refuses every malformed row the repository could be handed by a
/// future bug: a compressed point, a wrong-length key, a thumbprint that is
/// not 64 lower-case hex characters, an algorithm that is not ESP256.
#[tokio::test]
async fn the_console_key_table_refuses_malformed_rows() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;
    staff_for_keys(repositories.as_ref(), "stf_shape").await?;
    let good_key = format!("B{}", "A".repeat(86));
    let good_thumb = "d".repeat(64);
    for (constraint, key, thumb, alg) in [
        // A compressed point is 33 bytes -> 44 characters.
        (
            "console_keys_public_key_shape",
            "A".repeat(44),
            good_thumb.clone(),
            "esp256",
        ),
        // First byte not 0x04: the first base64url character is not `B`.
        (
            "console_keys_public_key_shape",
            format!("C{}", "A".repeat(86)),
            good_thumb.clone(),
            "esp256",
        ),
        // One character short.
        (
            "console_keys_public_key_shape",
            format!("B{}", "A".repeat(85)),
            good_thumb.clone(),
            "esp256",
        ),
        // Padding is not base64url.
        (
            "console_keys_public_key_shape",
            format!("B{}=", "A".repeat(85)),
            good_thumb.clone(),
            "esp256",
        ),
        (
            "console_keys_thumbprint_format",
            good_key.clone(),
            "D".repeat(64),
            "esp256",
        ),
        (
            "console_keys_thumbprint_format",
            good_key.clone(),
            "d".repeat(63),
            "esp256",
        ),
        (
            "console_keys_alg_enum_check",
            good_key.clone(),
            good_thumb.clone(),
            "ed25519",
        ),
    ] {
        let error = sqlx::query(
            "INSERT INTO console_keys (id, staff_member_id, alg, public_key, thumbprint, label,
                 paired_at, expires_at, revoked_at)
             VALUES ('ck_bad', 'stf_shape', $1, $2, $3, NULL,
                 now(), now() + interval '720 hours', NULL)",
        )
        .bind(alg)
        .bind(&key)
        .bind(&thumb)
        .execute(&pool)
        .await
        .expect_err(constraint);
        assert!(
            error.to_string().contains(constraint),
            "{constraint}: refused by the wrong constraint: {error}"
        );
    }
    Ok(())
}

/// **Migration 0056 drops the password, TOTP, session, code and SSO state, and
/// keeps what is still used.**
///
/// A freshly migrated database has none of those rows, so the test builds the
/// world as it stood for real (migrations up to 0055, rows in every table the
/// migration drops or prunes) and only then applies 0056 — the trap
/// `migration_0044_moves_every_live_credential_unchanged` names.
///
/// The decisive mutations, each **run**: delete the `DELETE FROM credentials`
/// statement (the password row survives, and the new CHECK then fails the
/// migration itself — the good direction); widen that `DELETE` to every kind (the
/// federated link vanishes, and the last assertion fails); drop one of the three
/// `DROP TABLE`s (its table-existence assertion fails).
#[tokio::test]
async fn migration_0056_drops_the_sessions_and_keeps_the_federated_links() -> anyhow::Result<()> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts")?;
    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url).await.context("raw pool")?;

    let migrator = sqlx::migrate!("../../migrations");
    let mut applied = 0_u32;
    for migration in migrator.iter() {
        if migration.version > 55 {
            continue;
        }
        // `AssertSqlSafe`: the string is `backends/migrations/*.sql`, embedded
        // by `sqlx::migrate!` at compile time; no caller's value reaches it.
        sqlx::raw_sql(sqlx::AssertSqlSafe(migration.sql.as_str().to_owned()))
            .execute(&pool)
            .await
            .with_context(|| format!("applying migration {}", migration.version))?;
        applied += 1;
    }
    assert!(applied >= 55, "only {applied} migrations ran before 0056");

    // The pre-change world, in raw SQL: one member, a session, a code against
    // it, a pending SSO flow, and three credentials.
    for statement in [
        "INSERT INTO staff_members (id, merchant_id, email, display_name, status, is_admin,
             created_at, updated_at, last_sign_in_at)
         VALUES ('stf_old', 'merchant_a', 'old@example.test', 'Old', 'active', FALSE,
             now(), now(), now())",
        "INSERT INTO staff_sessions (id, staff_id, state, created_at, expires_at, last_seen_at)
         VALUES (repeat('a', 64), 'stf_old', 'authenticated', now(), now() + interval '1 hour', now())",
        "INSERT INTO oauth_authorization_codes (code_hash, client_id, staff_id, session_id,
             merchant_id, scope, code_challenge, code_challenge_method, redirect_uri,
             created_at, expires_at)
         VALUES (repeat('b', 64), 'dash', 'stf_old', repeat('a', 64), 'merchant_a', 's', 'c',
             'S256', 'http://localhost/cb', now(), now() + interval '1 minute')",
        "INSERT INTO staff_sso_attempts VALUES (repeat('c', 64), repeat('s', 64), repeat('n', 64),
             'v', false, now(), now() + interval '1 minute')",
        "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, subject, counter,
             must_change, expires_at, created_at, updated_at)
         VALUES ('cred_pw', 'stf_old', 'password', 'hash', NULL, NULL, 0, FALSE, NULL, now(), now()),
                ('cred_totp', 'stf_old', 'totp', 'seed', NULL, NULL, 5, FALSE, NULL, now(), now()),
                ('cred_link', 'stf_old', 'oidc', NULL, 'vaam', 'usr_1', 0, FALSE, NULL, now(), now())",
    ] {
        sqlx::query(statement)
            .execute(&pool)
            .await
            .with_context(|| format!("writing the pre-0056 world: {statement}"))?;
    }

    let change = migrator
        .iter()
        .find(|migration| migration.version == 56)
        .context("migration 0056 is in the embedded set")?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(change.sql.as_str().to_owned()))
        .execute(&pool)
        .await
        .context("migration 0056 applies to a database that has sessions, codes and passwords")?;

    for table in [
        "staff_sessions",
        "oauth_authorization_codes",
        "staff_sso_attempts",
    ] {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_name = $1)",
        )
        .bind(table)
        .fetch_one(&pool)
        .await?;
        assert!(!exists, "{table} survived migration 0056");
    }
    let console_keys: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_name = 'console_keys')",
    )
    .fetch_one(&pool)
    .await?;
    assert!(console_keys, "console_keys is created");

    let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM credentials ORDER BY kind")
        .fetch_all(&pool)
        .await?;
    assert_eq!(
        kinds,
        ["oidc"],
        "the password and the TOTP seed are deleted and the federated link — a public \
         identifier, and how a vaam-paired member is found again — is kept"
    );
    let members: i64 = sqlx::query_scalar("SELECT count(*) FROM staff_members")
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        members, 1,
        "the staff member survives; only how they proved who they are goes"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// VPA-2 (owner ruling R5): the human sign-in's persistence, restored by
// migration 0058. The sessions, the authorization codes and the SSO flows had
// their behavioural coverage in the sign-in integration suites, which went with
// the sign-in; these are the repository-level replacements, and each of them
// fails when the guard it names is removed.
// ---------------------------------------------------------------------------

/// A staff member for the session and code tests below.
async fn staff_for_sessions(repositories: &dyn Repositories, id: &str) -> anyhow::Result<()> {
    Staff::create(
        repositories,
        NewStaff {
            id: id.to_owned(),
            merchant_id: "merchant_a".to_owned(),
            email: format!("{id}@example.test"),
            display_name: "Ada".to_owned(),
            is_admin: false,
            now: time::OffsetDateTime::now_utc(),
        },
    )
    .await?;
    Ok(())
}

fn new_session(id_char: char, staff_id: &str, now: time::OffsetDateTime) -> vpay_db::NewSession {
    vpay_db::NewSession {
        id: id_char.to_string().repeat(64),
        staff_id: staff_id.to_owned(),
        state: vpay_db::SessionState::PendingTotp,
        now,
    }
}

/// **A session has two bounds, and an expired one is refused, not deleted.**
///
/// The absolute bound is twelve hours from creation and no use moves it; the
/// idle bound is thirty minutes from the last accepted request and `touch` moves
/// it. Both are enforced by `load` reading the row, so the row is still there
/// afterwards for an operator to read, and `touch` never moves the clock back.
/// Mutations that each fail it: `ABSOLUTE_LIFETIME` to 24 hours (the 12-hour
/// assertion), `IDLE_TIMEOUT` to 60 minutes (the 31-minute one), dropping the
/// `last_seen_at < now` filter in `touch` (the backwards touch), and deleting the
/// expired row in `load` (the final count).
#[tokio::test]
async fn a_session_has_two_bounds_and_an_expired_one_is_refused_not_deleted() -> anyhow::Result<()>
{
    use vpay_db::StaffSessions;
    let (_container, repositories, pool) = migrated_postgres().await?;
    let repositories = repositories.as_ref();
    staff_for_sessions(repositories, "stf_sess").await?;
    let t0 = time::OffsetDateTime::now_utc();
    let minutes = time::Duration::minutes;

    StaffSessions::create(repositories, new_session('a', "stf_sess", t0)).await?;
    let id = "a".repeat(64);

    let row = StaffSessions::load(repositories, &id, t0)
        .await?
        .context("a session just created is live")?;
    assert_eq!(row.state, vpay_db::SessionState::PendingTotp);
    assert_eq!(
        row.expires_at - row.created_at,
        time::Duration::hours(12),
        "the absolute bound is derived from the creation instant by the repository"
    );
    assert!(row.access_token.is_none() && row.access_token_expires_at.is_none());

    // The idle bound: thirty minutes since the last accepted request.
    assert!(
        StaffSessions::load(repositories, &id, t0 + minutes(29))
            .await?
            .is_some(),
        "29 idle minutes is inside the bound"
    );
    assert!(
        StaffSessions::load(repositories, &id, t0 + minutes(31))
            .await?
            .is_none(),
        "31 idle minutes is outside it"
    );

    // `touch` moves it, and a touch that would move the clock backwards is a no-op.
    assert!(StaffSessions::touch(repositories, &id, t0 + minutes(20)).await?);
    assert!(
        !StaffSessions::touch(repositories, &id, t0 + minutes(10)).await?,
        "a stamp earlier than the stored one must match nothing"
    );
    assert!(
        StaffSessions::load(repositories, &id, t0 + minutes(45))
            .await?
            .is_some(),
        "touched at +20, so +45 is 25 idle minutes"
    );

    // The absolute bound: no use moves it.
    let mut at = t0 + minutes(20);
    while at < t0 + time::Duration::hours(12) {
        at += minutes(25);
        StaffSessions::touch(repositories, &id, at).await?;
    }
    assert!(
        StaffSessions::load(repositories, &id, t0 + time::Duration::hours(12))
            .await?
            .is_none(),
        "a session in constant use is still refused at twelve hours"
    );

    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM staff_sessions WHERE id = $1")
        .bind(&id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        kept, 1,
        "an expired session is refused on read and left in place"
    );
    Ok(())
}

/// **Sign-in's second step is a compare-and-swap on the state, the token and its
/// expiry are one write, and sign-out is a revocation.**
///
/// `mark_authenticated` answers `true` once (a replayed TOTP step must not
/// promote twice); `record_access_token` writes `access_token` and
/// `access_token_expires_at` in one statement (migration 0040's paired CHECK is
/// then satisfied by construction); `delete` is idempotent and takes the token
/// with the row; `delete_others` keeps the caller's own session.
#[tokio::test]
async fn a_session_is_promoted_once_carries_its_token_and_is_revoked_by_deleting()
-> anyhow::Result<()> {
    use vpay_db::StaffSessions;
    let (_container, repositories, pool) = migrated_postgres().await?;
    let repositories = repositories.as_ref();
    staff_for_sessions(repositories, "stf_promote").await?;
    staff_for_sessions(repositories, "stf_other").await?;
    let t0 = time::OffsetDateTime::now_utc();

    for c in ['a', 'b', 'c'] {
        StaffSessions::create(repositories, new_session(c, "stf_promote", t0)).await?;
    }
    StaffSessions::create(repositories, new_session('d', "stf_other", t0)).await?;
    let a = "a".repeat(64);

    assert!(StaffSessions::mark_authenticated(repositories, &a, t0).await?);
    assert!(
        !StaffSessions::mark_authenticated(repositories, &a, t0).await?,
        "an already-authenticated session must not be promoted again"
    );
    assert_eq!(
        StaffSessions::load(repositories, &a, t0)
            .await?
            .context("live")?
            .state,
        vpay_db::SessionState::Authenticated
    );

    let expires = t0 + time::Duration::minutes(15);
    assert!(StaffSessions::record_access_token(repositories, &a, "h.p.s", expires, t0).await?);
    let row = StaffSessions::load(repositories, &a, t0)
        .await?
        .context("live")?;
    assert_eq!(row.access_token.as_deref(), Some("h.p.s"));
    assert_eq!(
        row.access_token_expires_at.map(|at| at.unix_timestamp()),
        Some(expires.unix_timestamp()),
        "the token and the instant it dies are one fact"
    );
    assert!(
        !StaffSessions::record_access_token(repositories, &"z".repeat(64), "x", expires, t0)
            .await?,
        "no such session"
    );

    // `delete_others` keeps the caller's session and nobody else's account.
    let gone = StaffSessions::delete_others(repositories, "stf_promote", &a).await?;
    assert_eq!(
        gone, 2,
        "b and c go; a is the caller's, d is another account's"
    );
    let left: Vec<String> = sqlx::query_scalar("SELECT id FROM staff_sessions ORDER BY id")
        .fetch_all(&pool)
        .await?;
    assert_eq!(left, [a.clone(), "d".repeat(64)]);

    // Sign-out is idempotent, and it takes the token with the row.
    assert!(StaffSessions::delete(repositories, &a).await?);
    assert!(
        !StaffSessions::delete(repositories, &a).await?,
        "signing out twice is not an error"
    );
    assert!(StaffSessions::load(repositories, &a, t0).await?.is_none());
    Ok(())
}

fn new_code(
    code_char: char,
    session_char: char,
    now: time::OffsetDateTime,
    lifetime: time::Duration,
) -> vpay_db::NewAuthorizationCode {
    vpay_db::NewAuthorizationCode {
        code_hash: code_char.to_string().repeat(64),
        row: vpay_db::AuthorizationCodeRow {
            client_id: "vpay-dashboard".to_owned(),
            staff_id: "stf_code".to_owned(),
            session_id: session_char.to_string().repeat(64),
            merchant_id: "merchant_a".to_owned(),
            scope: "dashboard:read".to_owned(),
            code_challenge: "challenge".to_owned(),
            code_challenge_method: "S256".to_owned(),
            redirect_uri: "https://dash.example.test/cb".to_owned(),
            nonce: Some("nonce".to_owned()),
            expires_at: now + lifetime,
        },
        now,
    }
}

/// **A code is spent once — even by eight racing callers, even when it is
/// expired — and signing out kills one in flight.**
///
/// The swap is `UPDATE … WHERE consumed_at IS NULL`; the loser and the expired
/// are the same `None`. Mutations that each fail it: removing the
/// `consumed_at().is_null()` filter (two winners in the race, a second
/// consume returns the row), moving the expiry check before the swap (the
/// expired code is then consumable twice without being spent), and dropping
/// `ON DELETE CASCADE` on `session_id` (the cascade assertion).
#[tokio::test]
async fn an_authorization_code_is_spent_exactly_once_and_dies_with_its_session()
-> anyhow::Result<()> {
    use vpay_db::{AuthorizationCodes, StaffSessions};
    let (_container, repositories, pool) = migrated_postgres().await?;
    staff_for_sessions(repositories.as_ref(), "stf_code").await?;
    let now = time::OffsetDateTime::now_utc();
    let minute = time::Duration::minutes(1);

    StaffSessions::create(repositories.as_ref(), new_session('a', "stf_code", now)).await?;
    StaffSessions::create(repositories.as_ref(), new_session('b', "stf_code", now)).await?;

    // Once.
    AuthorizationCodes::store_code(repositories.as_ref(), new_code('1', 'a', now, minute)).await?;
    let first = AuthorizationCodes::consume_code(repositories.as_ref(), &"1".repeat(64), now)
        .await?
        .context("a fresh code is exchangeable")?;
    assert_eq!(first.scope, "dashboard:read");
    assert_eq!(first.session_id, "a".repeat(64));
    assert!(
        AuthorizationCodes::consume_code(repositories.as_ref(), &"1".repeat(64), now)
            .await?
            .is_none(),
        "a spent code is the same answer as an unknown one"
    );

    // Eight racing callers: one winner.
    AuthorizationCodes::store_code(repositories.as_ref(), new_code('2', 'a', now, minute)).await?;
    let id = "2".repeat(64);
    let takes = futures_join_all((0..8).map(|_| {
        let repositories = Arc::clone(&repositories);
        let id = id.clone();
        tokio::spawn(async move {
            AuthorizationCodes::consume_code(repositories.as_ref(), &id, now)
                .await
                .map(|row| row.is_some())
        })
    }))
    .await;
    let mut winners = 0;
    for take in takes {
        if take?? {
            winners += 1;
        }
    }
    assert_eq!(winners, 1, "eight racing exchanges, one code: one winner");

    // Expired: refused, and spent by the attempt.
    AuthorizationCodes::store_code(repositories.as_ref(), new_code('3', 'a', now, minute)).await?;
    let late = now + minute + minute;
    assert!(
        AuthorizationCodes::consume_code(repositories.as_ref(), &"3".repeat(64), late)
            .await?
            .is_none()
    );
    let consumed: bool = sqlx::query_scalar(
        "SELECT consumed_at IS NOT NULL FROM oauth_authorization_codes WHERE code_hash = $1",
    )
    .bind("3".repeat(64))
    .fetch_one(&pool)
    .await?;
    assert!(
        consumed,
        "an expired code is still spent, so presenting it twice cannot be told from once"
    );

    // Signing out kills a code in flight.
    AuthorizationCodes::store_code(repositories.as_ref(), new_code('4', 'b', now, minute)).await?;
    assert!(StaffSessions::delete(repositories.as_ref(), &"b".repeat(64)).await?);
    assert!(
        AuthorizationCodes::consume_code(repositories.as_ref(), &"4".repeat(64), now)
            .await?
            .is_none(),
        "the code went with the session that issued it"
    );

    // A code for a session that is not there must not exist.
    let orphan =
        AuthorizationCodes::store_code(repositories.as_ref(), new_code('5', 'z', now, minute))
            .await;
    assert!(
        matches!(
            &orphan,
            Err(vpay_db::DbError::Persistence(
                vpay_db::PersistenceError::ForeignKey { .. }
            ))
        ),
        "session_id is a real foreign key: {orphan:?}"
    );
    Ok(())
}

/// Migration 0058 gives the three tables back **empty**, drops the retiring
/// constraint, and touches nothing 0056 kept.
///
/// Runs the migrations to 0057 by hand, seeds the world a deployment is in after
/// 0056 (a member, a vaam link, a console key), shows the database refusing a
/// password, applies 0058, and shows (a) the tables exist and are empty, (b) a
/// password and a TOTP seed are storable again, (c) the link, the console key
/// (by id, member and thumbprint) and the member are untouched, (d) every
/// constraint and index the originals shipped is present under the same name.
/// Delete the `DROP CONSTRAINT` and (b) fails; delete a `CREATE TABLE` and (a)
/// fails; rename a constraint and (d) fails; make 0058 drop `console_keys` and
/// (c) fails.
#[tokio::test]
async fn migration_0058_restores_the_three_tables_empty_and_keeps_what_0056_kept()
-> anyhow::Result<()> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts")?;
    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url).await.context("raw pool")?;

    let migrator = sqlx::migrate!("../../migrations");
    let apply = |version: i64| {
        let pool = pool.clone();
        let sql = migrator
            .iter()
            .find(|migration| migration.version == version)
            .map(|migration| migration.sql.as_str().to_owned());
        async move {
            let sql = sql.with_context(|| format!("migration {version} is embedded"))?;
            // `AssertSqlSafe`: `backends/migrations/*.sql`, embedded by
            // `sqlx::migrate!` at compile time; no caller's value reaches it.
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .with_context(|| format!("applying migration {version}"))?;
            anyhow::Ok(())
        }
    };
    for version in 1..=57 {
        apply(version).await?;
    }

    for statement in [
        "INSERT INTO staff_members (id, merchant_id, email, display_name, status, is_admin,
             created_at, updated_at)
         VALUES ('stf_kept', 'merchant_a', 'kept@example.test', 'Kept', 'active', FALSE,
             now(), now())",
        "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, subject, counter,
             must_change, expires_at, created_at, updated_at)
         VALUES ('cred_link', 'stf_kept', 'oidc', NULL, 'vaam', 'usr_1', 0, FALSE, NULL, now(), now())",
        // 0056's own table, holding a key: 0058 must leave it exactly as it is.
        "INSERT INTO console_keys (id, staff_member_id, alg, public_key, thumbprint, label,
             paired_at, expires_at, revoked_at)
         VALUES ('ck_kept', 'stf_kept', 'esp256', 'B' || repeat('A', 86), repeat('d', 64),
             'kept', now(), now() + interval '720 hours', NULL)",
    ] {
        sqlx::query(statement)
            .execute(&pool)
            .await
            .with_context(|| format!("writing the post-0056 world: {statement}"))?;
    }

    let retired_kind_insert = "INSERT INTO credentials (id, staff_member_id, kind, material, issuer,
             subject, counter, must_change, expires_at, created_at, updated_at)
         VALUES ('cred_pw', 'stf_kept', 'password', 'hash', NULL, NULL, 0, FALSE, NULL, now(), now())";
    let refused = sqlx::query(retired_kind_insert)
        .execute(&pool)
        .await
        .expect_err("0056 closes the password kind");
    assert_eq!(
        refused
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::constraint),
        Some("credentials_password_and_totp_are_retired")
    );

    apply(58).await?;

    for table in [
        "staff_sessions",
        "oauth_authorization_codes",
        "staff_sso_attempts",
    ] {
        // `AssertSqlSafe`: `table` is one of the three literals above.
        let rows: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(&pool)
                .await
                .with_context(|| format!("{table} exists after 0058"))?;
        assert_eq!(rows, 0, "{table} starts empty; nothing is restored into it");
    }

    sqlx::query(retired_kind_insert)
        .execute(&pool)
        .await
        .context("a password is storable again once 0058 drops the retiring constraint")?;
    sqlx::query(
        "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, subject,
             counter, must_change, expires_at, created_at, updated_at)
         VALUES ('cred_totp', 'stf_kept', 'totp', 'seed', NULL, NULL, 0, FALSE, NULL, now(), now())",
    )
    .execute(&pool)
    .await
    .context("and so is a TOTP seed")?;

    let link: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM credentials WHERE kind = 'oidc' AND issuer = 'vaam' AND subject = 'usr_1'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(link, 1, "the federated link 0056 kept is untouched");
    let kept_key: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT id, staff_member_id, thumbprint FROM console_keys WHERE revoked_at IS NULL",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        kept_key,
        [("ck_kept".to_owned(), "stf_kept".to_owned(), "d".repeat(64))],
        "the console key 0056 added is not 0058's to touch"
    );

    // (d) The shape: every constraint and index the originals shipped, by name.
    let mut names: Vec<(String, String)> = sqlx::query_as(
        "SELECT conrelid::regclass::text, conname::text FROM pg_constraint
          WHERE conrelid IN ('staff_sessions'::regclass, 'oauth_authorization_codes'::regclass,
                             'staff_sso_attempts'::regclass)
         UNION ALL
         SELECT tablename::text, indexname::text FROM pg_indexes
          WHERE tablename IN ('staff_sessions', 'oauth_authorization_codes', 'staff_sso_attempts')
            AND indexname NOT LIKE '%_pkey'",
    )
    .fetch_all(&pool)
    .await?;
    names.sort();
    let got: Vec<String> = names.into_iter().map(|(t, n)| format!("{t}.{n}")).collect();
    assert_eq!(
        got,
        [
            "oauth_authorization_codes.oauth_authorization_codes_code_hash_length",
            "oauth_authorization_codes.oauth_authorization_codes_expiry_idx",
            "oauth_authorization_codes.oauth_authorization_codes_method_is_s256",
            "oauth_authorization_codes.oauth_authorization_codes_pkey",
            "oauth_authorization_codes.oauth_authorization_codes_session_id_fkey",
            "oauth_authorization_codes.oauth_authorization_codes_session_idx",
            "oauth_authorization_codes.oauth_authorization_codes_staff_id_fkey",
            "staff_sessions.staff_sessions_expiry_idx",
            "staff_sessions.staff_sessions_id_length",
            "staff_sessions.staff_sessions_pkey",
            "staff_sessions.staff_sessions_staff_id_fkey",
            "staff_sessions.staff_sessions_staff_idx",
            "staff_sessions.staff_sessions_state_is_known",
            "staff_sessions.staff_sessions_token_expiry_is_paired",
            "staff_sso_attempts.staff_sso_attempts_code_verifier_length",
            "staff_sso_attempts.staff_sso_attempts_expires_idx",
            "staff_sso_attempts.staff_sso_attempts_id_length",
            "staff_sso_attempts.staff_sso_attempts_lifetime_is_positive",
            "staff_sso_attempts.staff_sso_attempts_nonce_hash_length",
            "staff_sso_attempts.staff_sso_attempts_pkey",
            "staff_sso_attempts.staff_sso_attempts_state_hash_length",
        ],
        "the constraints and indexes the three originals shipped, by name"
    );
    Ok(())
}

/// The operator's script the export-and-restore test below reads (the
/// deploy-and-rollback runbook's statements, kept in this repository), so the statements it
/// runs are the ones an operator is told to run.
const UPGRADE_RUNBOOK: &str =
    include_str!("../../../../deploy/operator-sql/credentials-export-restore.psql");

/// Every column of `credentials`, in table order. The restore names them in
/// both directions, and the test below proves this list is the whole table.
const CREDENTIAL_COLUMNS: &str = "id, staff_member_id, kind, material, issuer, subject, counter, \
     must_change, expires_at, created_at, updated_at";

/// The one line of the runbook that starts with `prefix`.
///
/// Exactly one, so a second copy of a statement cannot drift from the first
/// without this failing.
fn runbook_line(prefix: &str) -> anyhow::Result<&'static str> {
    let mut found = UPGRADE_RUNBOOK
        .lines()
        .filter(|line| line.starts_with(prefix));
    let line = found
        .next()
        .with_context(|| format!("the runbook has no line starting `{prefix}`"))?;
    anyhow::ensure!(
        found.next().is_none(),
        "the runbook has two lines starting `{prefix}`"
    );
    Ok(line)
}

/// The line directly above the one that starts with `prefix`.
///
/// The runbook pins the date style with a `SET` line above each statement that
/// writes or reads a timestamp; this is how the test proves the `SET` is there
/// and sits where `psql` will have run it before the `\copy`.
fn runbook_line_before(prefix: &str) -> anyhow::Result<&'static str> {
    let lines: Vec<&'static str> = UPGRADE_RUNBOOK.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.starts_with(prefix))
        .with_context(|| format!("the runbook has no line starting `{prefix}`"))?;
    at.checked_sub(1)
        .and_then(|above| lines.get(above))
        .copied()
        .with_context(|| format!("nothing above `{prefix}`"))
}

/// The `SET` every runbook block that touches a timestamp starts with.
const RUNBOOK_DATESTYLE: &str = "SET datestyle = ISO;";

/// What `psql` sends for a `\copy` line: the same `COPY`, with the client's
/// file replaced by the wire. `psql` does exactly this substitution.
fn copy_statement_for(psql_line: &str) -> anyhow::Result<String> {
    let body = psql_line
        .strip_prefix("\\copy ")
        .with_context(|| format!("not a \\copy line: {psql_line}"))?;
    let wire = if body.contains(" TO 'creds.csv' ") {
        body.replace(" TO 'creds.csv' ", " TO STDOUT ")
    } else {
        body.replace(" FROM 'creds.csv' ", " FROM STDIN ")
    };
    anyhow::ensure!(
        wire != body,
        "the line names neither TO nor FROM 'creds.csv': {psql_line}"
    );
    Ok(format!("COPY {wire}"))
}

/// Everything a `COPY ... TO STDOUT` streams, in one buffer.
async fn copy_out(connection: &mut sqlx::PgConnection, statement: &str) -> anyhow::Result<Vec<u8>> {
    use futures_util::StreamExt as _;

    let mut stream = connection
        .copy_out_raw(statement)
        .await
        .with_context(|| format!("starting {statement}"))?;
    let mut data = Vec::new();
    while let Some(chunk) = stream.next().await {
        data.extend_from_slice(&chunk.context("reading the COPY stream")?);
    }
    Ok(data)
}

/// Runs the runbook's `SET datestyle = ISO;` on `connection`, as `psql` does
/// before each of the operator's `\copy` lines.
async fn pin_datestyle(connection: &mut sqlx::PgConnection) -> anyhow::Result<()> {
    // `AssertSqlSafe`: a constant of this file, which the test above proves
    // is the line the runbook prints.
    sqlx::query(sqlx::AssertSqlSafe(RUNBOOK_DATESTYLE.to_owned()))
        .execute(connection)
        .await
        .context("the runbook's SET datestyle")?;
    Ok(())
}

/// A `COPY ... FROM STDIN` of `data`, answering the rows copied or the error
/// the server raised. A connection that got an error is not reusable, so each
/// caller that expects one opens its own.
async fn copy_in(
    connection: &mut sqlx::PgConnection,
    statement: &str,
    data: &[u8],
) -> Result<u64, sqlx::Error> {
    let mut copy = connection.copy_in_raw(statement).await?;
    copy.send(data).await?;
    copy.finish().await
}

/// **The credentials 0056 deletes can be exported before the upgrade and put
/// back after 0058, hashes and TOTP counters intact.**
///
/// This is the procedure in `docs/runbooks/deploy-and-rollback.md` §1 (steps 1,
/// 4, 5 and 6; steps 2 and 3 are operator actions): the test
/// reads that page and runs the statements it prints, so the page cannot say
/// one thing and the database do another. It builds the world as it stood at
/// 0055 (migrations recorded the ordinary way, so the runbook's own
/// `_sqlx_migrations` queries run), seeds a password and a TOTP seed with a
/// counter, a one-time password that must be changed, and an `oidc` link,
/// exports, applies 0056 to 0058, and shows:
///
/// 1. the loss is real: after 0058 only the `oidc` link is left, and the three
///    members are still there;
/// 2. the import is refused, whole, when a member has been given a newer
///    password since (the singleton-kind index), and inserts nothing for
///    anybody;
/// 3. the staging variant restores, per row, everything that can be restored
///    (Ada's two rows, identical by `to_jsonb`), keeps the newer password, skips
///    a member who has since been deleted instead of failing on the foreign
///    key, and its last query lists exactly the two rows it skipped;
/// 4. the plain import brings back every column of every row, byte for byte
///    (`to_jsonb` of the row), which includes the argon2id digest, the sealed
///    seed, `must_change`, the counter and both timestamps, and is refused by
///    the foreign key while a member is missing.
///
/// The mutations that make it worth having, each **run** and each red: drop
/// 0058's `DROP CONSTRAINT` (the import is refused by
/// `credentials_password_and_totp_are_retired`); leave a column out of the
/// import line of the runbook (the "names every column" assertion fails); let
/// the export `SELECT` stop at `password` (the export has two rows, not
/// three).
#[tokio::test]
async fn a_credential_export_taken_before_0056_is_restored_after_0058() -> anyhow::Result<()> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts")?;
    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url).await.context("raw pool")?;

    // The statements, as the operator reads them.
    let check_before = runbook_line("SELECT version FROM _sqlx_migrations WHERE version >= 56;")?;
    let check_after = runbook_line("SELECT max(version) FROM _sqlx_migrations;")?;
    let export = copy_statement_for(runbook_line("\\copy (SELECT ")?)?;
    let import = copy_statement_for(runbook_line("\\copy credentials (")?)?;
    let stage_table = runbook_line("CREATE TEMP TABLE credentials_restore")?;
    let stage_in = copy_statement_for(runbook_line("\\copy credentials_restore (")?)?;
    let stage_move = runbook_line("INSERT INTO credentials (")?;
    let stage_skipped =
        runbook_line("SELECT r.id, r.staff_member_id, r.kind FROM credentials_restore")?;
    for statement_start in [
        "\\copy (SELECT ",
        "\\copy credentials (",
        "CREATE TEMP TABLE credentials_restore",
    ] {
        assert_eq!(
            runbook_line_before(statement_start)?,
            RUNBOOK_DATESTYLE,
            "the runbook must pin the date style right above `{statement_start}`"
        );
    }

    // The old world: migrations through 0055, recorded the ordinary way.
    let migrator = sqlx::migrate!("../../migrations");
    migrator
        .run_to(55, &pool)
        .await
        .context("migrations through 0055")?;
    // The list is the whole table, in table order, and every statement names it.
    let actual: String = sqlx::query_scalar(
        "SELECT string_agg(column_name, ', ' ORDER BY ordinal_position)
           FROM information_schema.columns WHERE table_name = 'credentials'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        actual, CREDENTIAL_COLUMNS,
        "credentials gained or lost a column: update the runbook's lists and this constant"
    );
    for line in [&export, &import, &stage_in] {
        assert!(
            line.contains(CREDENTIAL_COLUMNS),
            "the runbook's statement does not name every column: {line}"
        );
    }
    // The staging move names the columns on both sides (`INSERT INTO credentials
    // (cols) SELECT cols`), so a column left out of either is a failure here
    // rather than a row restored with a NULL.
    assert_eq!(
        stage_move.matches(CREDENTIAL_COLUMNS).count(),
        2,
        "the runbook's staging INSERT must name every column, twice: {stage_move}"
    );
    assert!(
        stage_move.starts_with(&format!(
            "INSERT INTO credentials ({CREDENTIAL_COLUMNS}) SELECT {CREDENTIAL_COLUMNS} "
        )),
        "{stage_move}"
    );
    assert!(
        stage_move.contains("WHERE staff_member_id IN (SELECT id FROM staff_members)"),
        "the staging INSERT restores only the members who still exist: {stage_move}"
    );
    for statement in [
        "INSERT INTO staff_members (id, merchant_id, email, display_name, status, is_admin,
             created_at, updated_at)
         VALUES ('stf_ada', 'merchant_a', 'ada@example.test', 'Ada', 'active', FALSE, now(), now()),
                ('stf_ben', 'merchant_a', 'ben@example.test', 'Ben', 'active', FALSE, now(), now()),
                ('stf_cy',  'merchant_a', 'cy@example.test',  'Cy',  'active', FALSE, now(), now()),
                ('stf_dan', 'merchant_a', 'dan@example.test', 'Dan', 'active', FALSE, now(), now())",
        // An argon2id PHC string has commas in it, which is what makes the CSV
        // quoting part of what is proved.
        "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, subject, counter,
             must_change, expires_at, created_at, updated_at)
         VALUES
          ('cred_pw_ada', 'stf_ada', 'password',
           '$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo', NULL, NULL, 0, FALSE, NULL,
           '2026-03-01 10:11:12.123456+00', '2026-03-02 10:11:12.654321+00'),
          ('cred_totp_ada', 'stf_ada', 'totp', 'bm9uY2U6c2VhbGVkLXNlZWQ', NULL, NULL, 58123456,
           FALSE, NULL, '2026-03-01 10:15:00.000001+00', '2026-03-03 09:00:00.5+00'),
          ('cred_pw_ben', 'stf_ben', 'password',
           '$argon2id$v=19$m=19456,t=2,p=1$b3RoZXJzYWx0$b3RoZXJoYXNo', NULL, NULL, 0, TRUE, NULL,
           '2026-04-01 08:00:00+00', '2026-04-01 08:00:00+00'),
          ('cred_pw_dan', 'stf_dan', 'password',
           '$argon2id$v=19$m=19456,t=2,p=1$ZGFuc2FsdA$ZGFuaGFzaA', NULL, NULL, 0, FALSE, NULL,
           '2026-05-01 07:00:00+00', '2026-05-01 07:00:00+00'),
          ('cred_link_cy', 'stf_cy', 'oidc', NULL, 'https://vaam.example.test', 'usr_9', 0, FALSE,
           NULL, '2026-03-05 12:00:00+00', '2026-03-05 12:00:00+00')",
    ] {
        sqlx::query(statement)
            .execute(&pool)
            .await
            .with_context(|| format!("seeding the pre-0056 world: {statement}"))?;
    }
    // `AssertSqlSafe`: the statement is a line of the runbook this crate
    // embeds at compile time; no caller's value reaches it.
    let applied: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(check_before.to_owned()))
        .fetch_all(&pool)
        .await
        .context("the runbook's `has 0056 run?` query")?;
    assert!(
        applied.is_empty(),
        "the runbook's step 1 must find nothing before the upgrade: {applied:?}"
    );

    let snapshot = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT to_jsonb(c)::text FROM credentials c
              WHERE kind IN ('password', 'totp') ORDER BY id",
        )
        .fetch_all(&pool)
        .await
    };
    let before = snapshot().await?;
    assert_eq!(
        before.len(),
        4,
        "a password and a TOTP seed for Ada, a password each for Ben and Dan"
    );

    // STEP 4: export, on the old schema.
    let mut exporter = <sqlx::PgConnection as sqlx::Connection>::connect(&url).await?;
    pin_datestyle(&mut exporter).await?;
    let csv = copy_out(&mut exporter, &export).await?;
    exporter.close().await?;
    let csv_text = String::from_utf8(csv.clone()).context("the export is UTF-8")?;
    assert!(
        csv_text.starts_with(&format!("{CREDENTIAL_COLUMNS}\n").replace(", ", ",")),
        "the export starts with its header row: {csv_text}"
    );
    assert_eq!(
        csv_text.lines().count(),
        5,
        "a header and the four secret-bearing rows, and not the oidc link: {csv_text}"
    );

    // STEP 5: the upgrade.
    migrator
        .run_to(58, &pool)
        .await
        .context("migrations 0056 through 0058")?;
    let top: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(check_after.to_owned()))
        .fetch_one(&pool)
        .await?;
    assert!(top >= 58, "the runbook's step 5 query: {top}");

    // The loss is real, and it is only the secrets.
    let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM credentials ORDER BY kind")
        .fetch_all(&pool)
        .await?;
    assert_eq!(
        kinds,
        ["oidc"],
        "0056 deleted the passwords and the TOTP seed"
    );
    let members: i64 = sqlx::query_scalar("SELECT count(*) FROM staff_members")
        .fetch_one(&pool)
        .await?;
    assert_eq!(members, 4, "staff_members rows survive 0056");

    // STEP 6, refused: somebody was given a newer password since the upgrade.
    sqlx::query(
        "INSERT INTO credentials (id, staff_member_id, kind, material, issuer, subject, counter,
             must_change, expires_at, created_at, updated_at)
         VALUES ('cred_new_ben', 'stf_ben', 'password', 'newer-hash', NULL, NULL, 0, FALSE, NULL,
             now(), now())",
    )
    .execute(&pool)
    .await?;
    let mut importer = <sqlx::PgConnection as sqlx::Connection>::connect(&url).await?;
    pin_datestyle(&mut importer).await?;
    let refused = copy_in(&mut importer, &import, &csv)
        .await
        .expect_err("a member who holds a newer password cannot be given the old one beside it");
    assert_eq!(
        refused
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::constraint),
        Some("credentials_one_singleton_kind_per_staff_member"),
        "{refused}"
    );
    drop(importer);
    let secret_rows: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM credentials WHERE kind IN ('password', 'totp') ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        secret_rows,
        ["cred_new_ben"],
        "the import is one COPY: Ada's rows, which came first in the file, were not kept"
    );

    // Dan was deleted since the export: the foreign key would refuse his row.
    sqlx::query("DELETE FROM staff_members WHERE id = 'stf_dan'")
        .execute(&pool)
        .await?;

    // The staging variant: whatever can come back does, row by row. Ada's two
    // rows are restored, Ben keeps the newer password, and Dan's row is skipped
    // rather than failing the foreign key.
    let mut stager = <sqlx::PgConnection as sqlx::Connection>::connect(&url).await?;
    pin_datestyle(&mut stager).await?;
    sqlx::query(sqlx::AssertSqlSafe(stage_table.to_owned()))
        .execute(&mut stager)
        .await?;
    copy_in(&mut stager, &stage_in, &csv).await?;
    sqlx::query(sqlx::AssertSqlSafe(stage_move.to_owned()))
        .execute(&mut stager)
        .await?;
    let skipped: Vec<(String, String, String)> =
        sqlx::query_as(sqlx::AssertSqlSafe(stage_skipped.to_owned()))
            .fetch_all(&mut stager)
            .await
            .context("the runbook's query for the rows staging skipped")?;
    stager.close().await?;
    assert_eq!(
        skipped,
        [
            (
                "cred_pw_ben".to_owned(),
                "stf_ben".to_owned(),
                "password".to_owned()
            ),
            (
                "cred_pw_dan".to_owned(),
                "stf_dan".to_owned(),
                "password".to_owned()
            ),
        ],
        "the listing names Ben's password (a newer one is there) and Dan's (no such member)"
    );
    // Compared as whole rows (`to_jsonb`), not by id and material: a restore
    // that dropped a timestamp or the counter would pass the narrower check.
    let restored: Vec<String> = sqlx::query_scalar(
        "SELECT to_jsonb(c)::text FROM credentials c
          WHERE id IN ('cred_pw_ada', 'cred_totp_ada') ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    let exported_for_ada: Vec<String> = before
        .iter()
        .filter(|row| row.contains("\"staff_member_id\": \"stf_ada\""))
        .cloned()
        .collect();
    assert_eq!(
        exported_for_ada.len(),
        2,
        "the snapshot holds Ada's two rows"
    );
    assert_eq!(
        restored, exported_for_ada,
        "Ada's two rows are back exactly as exported"
    );
    let after_staging: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, material FROM credentials WHERE kind IN ('password', 'totp') ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        after_staging
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>(),
        ["cred_new_ben", "cred_pw_ada", "cred_totp_ada"],
        "Ada's two come back; Ben keeps the newer password; Dan's row is not restored"
    );
    assert_eq!(
        after_staging.first().map(|(_, material)| material.as_str()),
        Some("newer-hash")
    );

    // STEP 6, plain: first refused by the foreign key while Dan is missing ...
    sqlx::query("DELETE FROM credentials WHERE kind IN ('password', 'totp')")
        .execute(&pool)
        .await?;
    let mut importer = <sqlx::PgConnection as sqlx::Connection>::connect(&url).await?;
    pin_datestyle(&mut importer).await?;
    let refused = copy_in(&mut importer, &import, &csv)
        .await
        .expect_err("a row for a member who no longer exists is refused");
    assert_eq!(
        refused
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::constraint),
        Some("credentials_staff_member_id_fkey"),
        "{refused}"
    );
    drop(importer);
    // ... then applied, once nothing is in its way.
    sqlx::query(
        "INSERT INTO staff_members (id, merchant_id, email, display_name, status, is_admin,
             created_at, updated_at)
         VALUES ('stf_dan', 'merchant_a', 'dan@example.test', 'Dan', 'active', FALSE, now(), now())",
    )
    .execute(&pool)
    .await?;
    let mut importer = <sqlx::PgConnection as sqlx::Connection>::connect(&url).await?;
    pin_datestyle(&mut importer).await?;
    let copied = copy_in(&mut importer, &import, &csv)
        .await
        .context("the runbook's import applies to the upgraded database")?;
    importer.close().await?;
    assert_eq!(copied, 4);

    let after = snapshot().await?;
    assert_eq!(
        after, before,
        "every column of every exported row is back exactly as it was"
    );
    // The same, said in the terms the operator cares about.
    let (hash, counter, must_change): (String, i64, bool) = sqlx::query_as(
        "SELECT p.material, t.counter, b.must_change
           FROM credentials p, credentials t, credentials b
          WHERE p.id = 'cred_pw_ada' AND t.id = 'cred_totp_ada' AND b.id = 'cred_pw_ben'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        hash,
        "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo"
    );
    assert_eq!(
        counter, 58_123_456,
        "the replay guard's step is not reset to 0"
    );
    assert!(
        must_change,
        "a one-time password is still a one-time password"
    );
    let link: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM credentials WHERE kind = 'oidc' AND subject = 'usr_9'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(link, 1, "the oidc link was never touched");
    Ok(())
}

/// ADR-0020 §3, ISO 27001 A.12.4: `audit_events` integration tests.
///
/// Asserts:
/// 1. Appending an audit event succeeds and can be read back.
/// 2. Strict tenant scoping: querying tenant_a never returns tenant_b events.
/// 3. Bounded pagination: limit is respected.
/// 4. Vocabulary CHECK constraints refuse illegal actions and outcomes.
/// 5. Transactional append in UnitOfWork works.
#[tokio::test]
async fn audit_events_append_and_query_by_tenant() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;

    let now = time::OffsetDateTime::now_utc();
    let event1 = vpay_db::NewAuditEvent {
        id: "aud_011111111111111111111111".to_owned(),
        occurred_at: now,
        tenant: "merchant_test_a".to_owned(),
        actor_kind: "signer".to_owned(),
        actor_id: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        action: "account_holder:lookup".to_owned(),
        outcome: "initiated".to_owned(),
        target_class: "account_holder".to_owned(),
        target_repr: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_owned(),
        operation_id: "op_011111111111111111111111".to_owned(),
    };

    let appended1 = repositories.append_audit_event(&event1).await?;
    assert_eq!(appended1.id, event1.id);
    assert_eq!(appended1.tenant, event1.tenant);
    assert_eq!(appended1.outcome, "initiated");

    // Terminal row linked by operation_id
    let event2 = vpay_db::NewAuditEvent {
        id: "aud_022222222222222222222222".to_owned(),
        occurred_at: now + time::Duration::milliseconds(50),
        tenant: "merchant_test_a".to_owned(),
        actor_kind: "signer".to_owned(),
        actor_id: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        action: "account_holder:lookup".to_owned(),
        outcome: "found".to_owned(),
        target_class: "account_holder".to_owned(),
        target_repr: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_owned(),
        operation_id: "op_011111111111111111111111".to_owned(),
    };
    let appended2 = repositories.append_audit_event(&event2).await?;
    assert_eq!(appended2.id, event2.id);
    assert_eq!(appended2.outcome, "found");

    // Event for a different tenant
    let event_other_tenant = vpay_db::NewAuditEvent {
        id: "aud_033333333333333333333333".to_owned(),
        occurred_at: now,
        tenant: "merchant_test_b".to_owned(),
        actor_kind: "machine_token".to_owned(),
        actor_id: "client_12345".to_owned(),
        action: "account_holder:lookup".to_owned(),
        outcome: "not_found".to_owned(),
        target_class: "account_holder".to_owned(),
        target_repr: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_owned(),
        operation_id: "op_033333333333333333333333".to_owned(),
    };
    repositories.append_audit_event(&event_other_tenant).await?;

    // Query tenant A: must return exactly event2 and event1 (newest first), NEVER event_other_tenant
    let tenant_a_events = repositories
        .list_audit_events_by_tenant("merchant_test_a", 10)
        .await?;
    assert_eq!(tenant_a_events.len(), 2);
    assert_eq!(tenant_a_events.first().map(|e| &e.id), Some(&event2.id));
    assert_eq!(tenant_a_events.get(1).map(|e| &e.id), Some(&event1.id));

    // Limit is respected
    let bounded = repositories
        .list_audit_events_by_tenant("merchant_test_a", 1)
        .await?;
    assert_eq!(bounded.len(), 1);
    assert_eq!(bounded.first().map(|e| &e.id), Some(&event2.id));

    // Query tenant B: returns only event_other_tenant
    let tenant_b_events = repositories
        .list_audit_events_by_tenant("merchant_test_b", 10)
        .await?;
    assert_eq!(tenant_b_events.len(), 1);
    assert_eq!(
        tenant_b_events.first().map(|e| &e.id),
        Some(&event_other_tenant.id)
    );

    // Query non-existent tenant: returns empty list
    let empty_events = repositories
        .list_audit_events_by_tenant("merchant_unknown", 10)
        .await?;
    assert!(empty_events.is_empty());

    // CHECK constraint: unknown outcome is refused
    let invalid_outcome = vpay_db::NewAuditEvent {
        id: "aud_044444444444444444444444".to_owned(),
        occurred_at: now,
        tenant: "merchant_test_a".to_owned(),
        actor_kind: "signer".to_owned(),
        actor_id: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        action: "account_holder:lookup".to_owned(),
        outcome: "bogus_outcome".to_owned(),
        target_class: "account_holder".to_owned(),
        target_repr: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_owned(),
        operation_id: "op_044444444444444444444444".to_owned(),
    };
    let err = repositories
        .append_audit_event(&invalid_outcome)
        .await
        .expect_err("unknown outcome must fail CHECK");
    match err {
        vpay_db::DbError::Query(sqlx_err) => {
            let constraint = sqlx_err
                .as_database_error()
                .and_then(sqlx::error::DatabaseError::constraint);
            assert_eq!(constraint, Some("audit_events_outcome_is_known"));
        }
        other => panic!("expected DbError::Query with CHECK violation, got: {other:?}"),
    }

    // Append in transaction
    let tx_event = vpay_db::NewAuditEvent {
        id: "aud_055555555555555555555555".to_owned(),
        occurred_at: now + time::Duration::milliseconds(100),
        tenant: "merchant_test_a".to_owned(),
        actor_kind: "signer".to_owned(),
        actor_id: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        action: "account_holder:lookup".to_owned(),
        outcome: "rate_limited".to_owned(),
        target_class: "account_holder".to_owned(),
        target_repr: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_owned(),
        operation_id: "op_055555555555555555555555".to_owned(),
    };
    repositories
        .transaction(|tx| {
            let ev = tx_event.clone();
            Box::pin(async move {
                let row = tx.append_audit_event_in_tx(&ev).await?;
                Ok::<_, vpay_db::DbError>(vpay_db::TxOutcome::Commit(row))
            })
        })
        .await?;

    let after_tx = repositories
        .list_audit_events_by_tenant("merchant_test_a", 10)
        .await?;
    assert_eq!(after_tx.len(), 3);
    assert_eq!(after_tx.first().map(|e| &e.id), Some(&tx_event.id));

    Ok(())
}

/// `audit_events` is append-only **in the database**, not only by the Rust
/// convention that `vpay_db::audit_events` exposes no update or delete
/// (PR #396 review, P2). Migration 0060's triggers refuse `UPDATE`, `DELETE`
/// and `TRUNCATE` for the role the application runs as, and the row is
/// unchanged afterwards.
///
/// The decisive mutation: drop either trigger from 0060 and the matching
/// statement below succeeds.
#[tokio::test]
async fn the_audit_journal_refuses_update_delete_and_truncate() -> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let event = vpay_db::NewAuditEvent {
        id: "aud_0aaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
        occurred_at: time::OffsetDateTime::now_utc(),
        tenant: "merchant_append_only".to_owned(),
        actor_kind: "signer".to_owned(),
        actor_id: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
        action: "account_holder:lookup".to_owned(),
        outcome: "initiated".to_owned(),
        target_class: "account_holder".to_owned(),
        target_repr: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_owned(),
        operation_id: "op_0aaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
    };
    repositories.append_audit_event(&event).await?;

    for statement in [
        "UPDATE audit_events SET outcome = 'found' WHERE id = 'aud_0aaaaaaaaaaaaaaaaaaaaaaaa'",
        "UPDATE audit_events SET target_repr = 'rewritten'",
        "DELETE FROM audit_events WHERE id = 'aud_0aaaaaaaaaaaaaaaaaaaaaaaa'",
        "DELETE FROM audit_events",
        "TRUNCATE audit_events",
    ] {
        let error = sqlx::query(statement)
            .execute(&pool)
            .await
            .expect_err(statement);
        let database = error
            .as_database_error()
            .with_context(|| format!("{statement}: not a database error: {error}"))?;
        assert_eq!(
            database.code().as_deref(),
            Some("23001"),
            "{statement}: refused as restrict_violation by the trigger, not by anything else: \
             {database}"
        );
        assert!(
            database.message().contains("append-only"),
            "{statement}: the trigger's own message: {database}"
        );
    }

    let rows = repositories
        .list_audit_events_by_tenant("merchant_append_only", 10)
        .await?;
    assert_eq!(rows.len(), 1, "nothing was removed");
    assert_eq!(
        rows.first().map(|row| row.outcome.as_str()),
        Some("initiated"),
        "nothing was rewritten"
    );
    Ok(())
}

/// Migration 0061 gives every **in-flight** rate-limit row the expiry of its
/// own window, measured from its own start — it does not expire them all at
/// the instant the migration runs (PR #396 review, P2).
///
/// The migration as first written added the column `NOT NULL DEFAULT now()`
/// and then backfilled `WHERE window_expires_at IS NULL`, which matched no
/// row: the DEFAULT had already filled them all with the migration's own
/// instant. Every staff sign-in and change-password counter part-way through
/// its window was therefore reset at deploy. This test applies migrations up
/// to 0060, writes counters as the pre-0061 code wrote them, applies 0061, and
/// then counts one more attempt through the shipping statement: a budget
/// that survived the migration answers `attempts + 1`, a reset one answers 1.
///
/// The decisive mutation: restore the DEFAULT-then-`IS NULL` shape and the
/// in-flight row's expiry is the migration instant, so the count answers 1.
#[tokio::test]
async fn migration_0061_backfills_each_in_flight_window_from_its_own_start() -> anyhow::Result<()> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts")?;
    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url)
        .await
        .context("the raw pool connects")?;

    // --- the world as it was before 0061 -----------------------------------
    let migrator = sqlx::migrate!("../../migrations");
    let mut applied = 0_u32;
    for migration in migrator.iter() {
        if migration.version > 60 {
            continue;
        }
        // `AssertSqlSafe`: the string is `backends/migrations/*.sql`, embedded
        // by `sqlx::migrate!` at compile time from this repository's own
        // files. It interpolates nothing and no caller's value reaches it.
        sqlx::raw_sql(sqlx::AssertSqlSafe(migration.sql.as_str().to_owned()))
            .execute(&pool)
            .await
            .with_context(|| format!("applying migration {}", migration.version))?;
        applied += 1;
    }
    assert_eq!(applied, 60, "the pre-0061 schema was actually built");

    // An attacker two minutes into a five-minute sign-in window, nine
    // attempts spent; and a row whose window ended an hour ago.
    sqlx::query(
        "INSERT INTO rate_limit_windows (id, scope, window_started_at, attempts, updated_at) \
         VALUES (repeat('a', 64), 'sign_in:email', now() - interval '2 minutes', 9, now()), \
                (repeat('b', 64), 'sign_in:address', now() - interval '1 hour', 4, now())",
    )
    .execute(&pool)
    .await
    .context("writing counters in the pre-0061 shape")?;

    // --- the change under test ---------------------------------------------
    let zero_zero_six_one = migrator
        .iter()
        .find(|migration| migration.version == 61)
        .context("migration 0061 is in the embedded set")?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        zero_zero_six_one.sql.as_str().to_owned(),
    ))
    .execute(&pool)
    .await
    .context("migration 0061 applies to a table that already has rows")?;

    // Each row's expiry is its own start plus the 300-second staff window.
    let off_by: Vec<(String, i64)> = sqlx::query_as(
        "SELECT id, \
                CAST(EXTRACT(EPOCH FROM window_expires_at - window_started_at) AS BIGINT) \
           FROM rate_limit_windows ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        off_by,
        vec![("a".repeat(64), 300), ("b".repeat(64), 300)],
        "every pre-existing row expires window_started_at + 300 seconds"
    );

    let nullable: String = sqlx::query_scalar(
        "SELECT is_nullable FROM information_schema.columns \
          WHERE table_name = 'rate_limit_windows' AND column_name = 'window_expires_at'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(nullable, "NO", "the column ends NOT NULL");
    let default: Option<String> = sqlx::query_scalar(
        "SELECT column_default FROM information_schema.columns \
          WHERE table_name = 'rate_limit_windows' AND column_name = 'window_expires_at'",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(default, None, "and carries no DEFAULT (0034's rule)");

    // The behaviour that matters, through the shipping statement.
    let repositories = vpay_db::connect(&url).await?;
    let now = time::OffsetDateTime::now_utc();
    let in_flight = repositories
        .count_attempt(
            &"a".repeat(64),
            "sign_in:email",
            time::Duration::minutes(5),
            now,
        )
        .await?;
    assert_eq!(
        in_flight.attempts, 10,
        "the in-flight budget survived the migration: nine spent, this is the tenth"
    );
    let long_gone = repositories
        .count_attempt(
            &"b".repeat(64),
            "sign_in:address",
            time::Duration::minutes(5),
            now,
        )
        .await?;
    assert_eq!(long_gone.attempts, 1, "an elapsed window still restarts");
    Ok(())
}

/// Migration 0062 (issue #79, decision 4): every charge whose `payer_ref` is
/// a normalised MSISDN gets the first-three/last-two mask, **every other row
/// stays `NULL`**, and from then on the database refuses a mask that is not
/// exactly the mask of its own row's number.
///
/// Built the way the 0061 case is: migrations up to 0061 applied by hand,
/// rows written in each state a pre-0062 database can hold, then 0062 alone.
///
/// The states, and what each one proves:
///
/// | `payer_ref` | why it exists | after 0062 |
/// |---|---|---|
/// | `237671234567` | a push rail, normalised by `payer_fields` | `+237••••67` |
/// | `237671234567890` | the longest E.164 the rule admits | `+237••••90` |
/// | `NULL` | a redirect rail (Orange): vpay never learnt the number | `NULL` |
/// | `[redacted]` | a row erasure already reached (`erase_in_tx`) | `NULL` — never "unmasked" |
/// | `+237 671 23 45 67` | written verbatim before `payer_fields` normalised | `NULL` — not the normalised number |
/// | `237671234511`, mask `237671234511` | the unmasked number already in the masked column | `+237••••11` — cleared, then derived |
/// | `[redacted]`, mask `+2376••••567` | a mask left beside erasure's marker | `NULL` — cleared, and the migration still applies |
///
/// Each masked value is compared with
/// [`vpay_core::privacy::payer_msisdn_mask`] over the same input, so the SQL
/// backfill and the Rust writer are held to one answer, row by row — not
/// each to a literal that could be updated without the other.
///
/// The decisive mutations: drop the `~ '^[0-9]{8,15}$'` predicate and the
/// redacted row gets `+[re••••d]`-shaped garbage and the legacy row a mask of
/// the wrong string; drop the CHECK and the four refusals at the end are
/// accepted; drop the clearing UPDATE and the migration itself fails on the
/// two pre-existing masks.
#[tokio::test]
async fn migration_0062_backfills_the_payer_mask_and_leaves_the_rest_null() -> anyhow::Result<()> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts")?;
    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url)
        .await
        .context("the raw pool connects")?;

    // --- the world as it was before 0062 -----------------------------------
    let migrator = sqlx::migrate!("../../migrations");
    let mut applied = 0_u32;
    for migration in migrator.iter() {
        if migration.version > 61 {
            continue;
        }
        // `AssertSqlSafe`: `backends/migrations/*.sql`, embedded at compile
        // time by `sqlx::migrate!`; it interpolates nothing.
        sqlx::raw_sql(sqlx::AssertSqlSafe(migration.sql.as_str().to_owned()))
            .execute(&pool)
            .await
            .with_context(|| format!("applying migration {}", migration.version))?;
        applied += 1;
    }
    assert_eq!(applied, 61, "the pre-0062 schema was actually built");

    let repositories = vpay_db::connect(&url).await?;
    seed_reference_data(repositories.as_ref()).await?;

    // `(charge, payer_ref, payer_ref_masked before 0062)`. Nothing shipped
    // wrote the mask before 0062, so the first five carry NULL; the last two
    // carry a value something else put there, which must neither survive
    // nor stop the migration (its ADD CONSTRAINT would otherwise fail on
    // them, and with it every boot).
    let states: [(&str, Option<&str>, Option<&str>); 7] = [
        ("ch_mask_normalised", Some("237671234567"), None),
        ("ch_mask_longest", Some("237671234567890"), None),
        ("ch_mask_redirect", None, None),
        ("ch_mask_erased", Some(vpay_db::REDACTED), None),
        ("ch_mask_verbatim", Some("+237 671 23 45 67"), None),
        // The unmasked number itself, in the masked column.
        (
            "ch_mask_was_garbage",
            Some("237671234511"),
            Some("237671234511"),
        ),
        // A mask left beside erasure's marker.
        (
            "ch_mask_was_stale",
            Some(vpay_db::REDACTED),
            Some("+2376••••567"),
        ),
    ];
    for (charge, payer_ref, pre_existing_mask) in states {
        let intent = format!("pi_{charge}");
        repositories
            .insert(&fixture_intent(&intent, "XAF"))
            .await
            .with_context(|| format!("inserting {intent}"))?;
        // Raw, because the pre-0062 shape is the point: no CHECK yet, so
        // any value the column held is writable.
        sqlx::query(
            "INSERT INTO charges (id, payment_intent_id, provider_code, provider_reference_id, \
             state, amount, currency_code, payer_ref, payer_ref_masked) \
             VALUES ($1, $2, 'mtn_momo', gen_random_uuid(), 'submitted', 5000, 'XAF', $3, $4)",
        )
        .bind(charge)
        .bind(&intent)
        .bind(payer_ref)
        .bind(pre_existing_mask)
        .execute(&pool)
        .await
        .with_context(|| format!("writing {charge} in the pre-0062 shape"))?;
    }

    // --- the change under test ---------------------------------------------
    let zero_zero_six_two = migrator
        .iter()
        .find(|migration| migration.version == 62)
        .context("migration 0062 is in the embedded set")?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        zero_zero_six_two.sql.as_str().to_owned(),
    ))
    .execute(&pool)
    .await
    .context("migration 0062 applies to a table that already has rows, garbage masks included")?;

    for (charge, payer_ref, _) in states {
        let (stored_ref, masked): (Option<String>, Option<String>) =
            sqlx::query_as("SELECT payer_ref, payer_ref_masked FROM charges WHERE id = $1")
                .bind(charge)
                .fetch_one(&pool)
                .await?;
        assert_eq!(
            stored_ref.as_deref(),
            payer_ref,
            "{charge}: the backfill never rewrites the number itself"
        );
        assert_eq!(
            masked,
            payer_ref.and_then(vpay_core::privacy::payer_msisdn_mask),
            "{charge}: the SQL backfill and the Rust writer disagree"
        );
    }
    // And the literals, so the comparison above cannot pass by both sides
    // returning nothing.
    let masks: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT id, payer_ref_masked FROM charges ORDER BY id")
            .fetch_all(&pool)
            .await?;
    assert_eq!(
        masks,
        vec![
            ("ch_mask_erased".to_owned(), None),
            ("ch_mask_longest".to_owned(), Some("+237••••90".to_owned())),
            (
                "ch_mask_normalised".to_owned(),
                Some("+237••••67".to_owned())
            ),
            ("ch_mask_redirect".to_owned(), None),
            ("ch_mask_verbatim".to_owned(), None),
            (
                "ch_mask_was_garbage".to_owned(),
                Some("+237••••11".to_owned())
            ),
            ("ch_mask_was_stale".to_owned(), None),
        ],
        "a mask for exactly the three normalised numbers (one of them replacing the unmasked \
         number that was in the column), and NULL for the redirect rail, both erased rows and \
         the verbatim one"
    );

    // --- the CHECK, from now on --------------------------------------------
    for (what, statement) in [
        (
            "the unmasked number in the masked column",
            "UPDATE charges SET payer_ref_masked = payer_ref WHERE id = 'ch_mask_normalised'",
        ),
        (
            "an erasure that redacts the number and forgets its mask",
            "UPDATE charges SET payer_ref = '[redacted]' WHERE id = 'ch_mask_normalised'",
        ),
        (
            "a mask on a charge that has no number",
            "UPDATE charges SET payer_ref_masked = '+237••••67' WHERE id = 'ch_mask_redirect'",
        ),
        (
            "a mask in another shape (the one account_holders logs, +2376••••NNN)",
            "UPDATE charges SET payer_ref_masked = '+2376••••567' WHERE id = 'ch_mask_normalised'",
        ),
    ] {
        let error = sqlx::query(statement).execute(&pool).await.expect_err(what);
        let database = error
            .as_database_error()
            .with_context(|| format!("{what}: not a database error: {error}"))?;
        assert_eq!(
            database.code().as_deref(),
            Some("23514"),
            "{what}: {database}"
        );
        assert_eq!(
            database.constraint(),
            Some("payer_ref_masked_derives_from_payer_ref"),
            "{what}: refused by this CHECK and not another"
        );
    }

    // The control: erasure's own statement shape — the marker AND a NULL
    // mask, together — is accepted.
    sqlx::query(
        "UPDATE charges SET payer_ref = $1, payer_ref_masked = NULL \
         WHERE id = 'ch_mask_normalised'",
    )
    .bind(vpay_db::REDACTED)
    .execute(&pool)
    .await
    .context("an erasure that clears the mask beside the marker is legal")?;
    Ok(())
}

/// Migration 0064 (RFC-0009 Phase A2): `charges.provider_account_id` is
/// backfilled to `default` for every row that predates it, and carries **no**
/// column `DEFAULT` afterwards, so a writer that forgets the column is
/// refused by the database instead of silently recording `default`.
///
/// Built the way the 0062 case is: migrations up to 0063 applied by hand, a
/// charge written in the pre-0064 shape, then 0064 alone.
///
/// The decisive mutations: drop the `DEFAULT 'default'` from the `ADD COLUMN`
/// and the migration itself fails on the existing row; keep the column
/// `DEFAULT` (drop the `DROP DEFAULT`) and the final insert is accepted.
#[tokio::test]
async fn migration_0064_backfills_existing_charges_to_default_and_leaves_no_column_default()
-> anyhow::Result<()> {
    let container = vpay_testkit::containers::start_postgres_with_retry()
        .await
        .context("postgres:16-alpine container starts")?;
    let host = container.get_host().await.context("container host")?;
    let port = container
        .get_host_port_ipv4(5432)
        .await
        .context("container port")?;
    let url = format!("postgres://postgres:postgres@{host}:{port}/postgres");
    let pool = PgPool::connect(&url)
        .await
        .context("the raw pool connects")?;

    let migrator = sqlx::migrate!("../../migrations");
    let mut applied = 0_u32;
    for migration in migrator.iter() {
        if migration.version > 63 {
            continue;
        }
        // `AssertSqlSafe`: `backends/migrations/*.sql`, embedded at compile
        // time by `sqlx::migrate!`; it interpolates nothing.
        sqlx::raw_sql(sqlx::AssertSqlSafe(migration.sql.as_str().to_owned()))
            .execute(&pool)
            .await
            .with_context(|| format!("applying migration {}", migration.version))?;
        applied += 1;
    }
    assert_eq!(applied, 63, "the pre-0064 schema was actually built");

    let repositories = vpay_db::connect(&url).await?;
    seed_reference_data(repositories.as_ref()).await?;
    repositories
        .insert(&fixture_intent("pi_account_old", "XAF"))
        .await
        .context("inserting the intent")?;
    sqlx::query(
        "INSERT INTO charges (id, payment_intent_id, provider_code, provider_reference_id, \
         state, amount, currency_code) \
         VALUES ('ch_account_old', 'pi_account_old', 'mtn_momo', gen_random_uuid(), \
         'submitted', 5000, 'XAF')",
    )
    .execute(&pool)
    .await
    .context("writing a charge in the pre-0064 shape")?;

    let zero_zero_six_four = migrator
        .iter()
        .find(|migration| migration.version == 64)
        .context("migration 0064 is in the embedded set")?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        zero_zero_six_four.sql.as_str().to_owned(),
    ))
    .execute(&pool)
    .await
    .context("migration 0064 applies to a table that already has rows")?;

    let account: String =
        sqlx::query_scalar("SELECT provider_account_id FROM charges WHERE id = 'ch_account_old'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(account, "default", "an existing charge is backfilled");

    // From now on a writer must name the column.
    let error = sqlx::query(
        "INSERT INTO charges (id, payment_intent_id, provider_code, provider_reference_id, \
         state, amount, currency_code) \
         VALUES ('ch_account_new', 'pi_account_old', 'mtn_momo', gen_random_uuid(), \
         'submitted', 5000, 'XAF')",
    )
    .execute(&pool)
    .await
    .expect_err("an INSERT that omits provider_account_id is refused");
    let database = error
        .as_database_error()
        .with_context(|| format!("not a database error: {error}"))?;
    assert_eq!(database.code().as_deref(), Some("23502"), "{database}");
    Ok(())
}

/// `WebhookDeliveries::backlog` is the size of the *owed* work and the age of
/// its most overdue member: settled deliveries are not in it, a retry rung in
/// the future is pending but not overdue, and an empty table reads as zero
/// (the gauge sampler writes a zero for a table it read, never for one it
/// could not).
#[tokio::test]
async fn the_webhook_backlog_counts_only_pending_deliveries_and_clamps_lateness_at_zero()
-> anyhow::Result<()> {
    let (_container, repositories, pool) = migrated_postgres().await?;

    let empty = repositories.backlog().await?;
    assert_eq!(
        (empty.pending, empty.oldest_overdue_seconds),
        (0, 0.0),
        "an empty table is a backlog of nothing, read successfully"
    );

    let event = insert_event(
        repositories.as_ref(),
        &fixture_event("evt_backlog", "merchant_a"),
    )
    .await?;
    let mut ids = Vec::new();
    for endpoint in ["ep_overdue", "ep_later", "ep_settled"] {
        ids.push(
            create_delivery(
                repositories.as_ref(),
                &event.id,
                endpoint,
                "https://example.test/hook",
            )
            .await?
            .context("the delivery must be created")?,
        );
    }
    let [overdue, later, settled]: [uuid::Uuid; 3] = ids
        .try_into()
        .map_err(|_| anyhow::anyhow!("three fixture deliveries"))?;
    // Two pending: one whose rung was an hour ago, one whose rung is an hour away; and one settled.
    sqlx::query(
        "UPDATE webhook_deliveries SET next_attempt_at = now() - interval '1 hour' WHERE id = $1",
    )
    .bind(overdue)
    .execute(&pool)
    .await?;
    sqlx::query(
        "UPDATE webhook_deliveries SET next_attempt_at = now() + interval '1 hour' WHERE id = $1",
    )
    .bind(later)
    .execute(&pool)
    .await?;
    sqlx::query(
        "UPDATE webhook_deliveries SET state = 'succeeded', next_attempt_at = now() - interval '5 hours' WHERE id = $1",
    )
    .bind(settled)
    .execute(&pool)
    .await?;

    let backlog = repositories.backlog().await?;
    assert_eq!(backlog.pending, 2, "the settled delivery is not owed");
    assert!(
        (3_590.0..3_700.0).contains(&backlog.oldest_overdue_seconds),
        "about an hour overdue, and the five-hours-old settled row is not counted: {}",
        backlog.oldest_overdue_seconds
    );

    // Only the future rung left: pending, and not late.
    sqlx::query("UPDATE webhook_deliveries SET state = 'succeeded' WHERE id = $1")
        .bind(overdue)
        .execute(&pool)
        .await?;
    let waiting = repositories.backlog().await?;
    assert_eq!(waiting.pending, 1);
    assert_eq!(
        waiting.oldest_overdue_seconds, 0.0,
        "a retry rung in the future is not late, and the gauge never goes negative"
    );
    Ok(())
}

/// The pool is read from the pool's own counters: it needs no round trip,
/// `in_use` is what is checked out, and the maximum is the configured one.
#[tokio::test]
async fn the_pool_reading_counts_checked_out_connections_and_needs_no_round_trip()
-> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let stats = repositories.pool_stats();
    assert!(stats.max >= 1, "{stats:?}");
    assert!(stats.size >= 1, "migrating opened at least one: {stats:?}");
    assert_eq!(stats.in_use(), stats.size - stats.idle);
    assert!(stats.size <= stats.max, "{stats:?}");
    Ok(())
}

/// What the sampler's writers put into the facade: the backlog and the pool,
/// under the names of `vpay_core::metrics`, with `state` as the only label.
#[tokio::test]
async fn the_sampler_writes_the_backlog_and_the_pool_gauges() -> anyhow::Result<()> {
    let (_container, repositories, _pool) = migrated_postgres().await?;
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    let backlog = repositories.backlog().await?;
    let stats = repositories.pool_stats();
    // A local recorder is thread-local, so the (synchronous) writers run inside it and the reads outside.
    metrics::with_local_recorder(&recorder, || {
        vpay_db::gauges::record_pool(&stats);
        vpay_db::gauges::record_webhook_backlog(&backlog);
    });
    let body = handle.render();
    for expected in [
        "vpay_webhook_deliveries_pending 0",
        "vpay_webhook_oldest_pending_overdue_seconds 0",
        "vpay_db_pool_connections{state=\"idle\"}",
        "vpay_db_pool_connections{state=\"in_use\"}",
        "vpay_db_pool_max_connections ",
    ] {
        assert!(body.contains(expected), "{expected} in:\n{body}");
    }
    Ok(())
}

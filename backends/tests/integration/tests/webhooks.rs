//! Outbound webhooks end to end: fan-out, signing, the retry ladder, and
//! the `GET /v1/events` fallback a merchant reads when a delivery never
//! arrives.
//!
//! Every test here runs against a **real Postgres container** and a **real
//! WireMock container** standing in for a merchant's receiver — a host in
//! configuration, reached over HTTP exactly as a real merchant's endpoint
//! would be (ADR-0006 / AGENTS.md rule 1). Nothing is stubbed in-process,
//! and the bytes asserted on are read back out of the receiver's own request
//! journal (`GET /__admin/requests`), not out of the sender.
//!
//! # Why most tests drive the handlers directly, and one drives the loop
//!
//! `vpay_worker::webhooks::{handle_fan_out, handle_deliver}` are called here
//! with a `JobRow` claimed from the real `jobs` table. That is what makes the
//! ladder and the exhaustion cases possible at all: they need to stage a
//! delivery's `attempt` counter and step it one rung at a time, which a loop
//! running on its own schedule cannot be asked to do.
//!
//! It is not the whole of what this file proves, and it must not be. Calling
//! a handler proves the handler; it does not prove that anything in a running
//! process ever calls it — a `run_loop` that stopped seeding `fanout:events`,
//! or a `dispatch` arm that stopped routing `deliver_webhook`, would leave
//! every direct-call test here green and every merchant unnotified. So
//! `the_real_run_loop_delivers_a_backlog_event_to_the_receiver`
//! drives the *shipping* `vpay_worker::run_loop` — the same function
//! `vpay-worker-bin`'s `main` calls, with a real `EndpointRegistry` pointed
//! at the WireMock receiver — from an unfanned-out event all the way to a
//! POST in the receiver's journal, and nothing else in this file covers that
//! seam.
//!
//! # Signature parity is proved twice, in two languages
//!
//! The header vpay emits is fed to `vpay_sdk::webhooks::verify_at` (the Rust
//! SDK a merchant installs) and, in a subprocess, to `@vaam-apps/vpay-sdk`'s
//! `verifyWebhook` (the Node one). The two verifiers have different parse
//! paths — Node's `t` is a regex-checked string, Rust's is a checked
//! `i64` — so the Rust test alone cannot prove Node's. The Node case
//! **fails** rather than skips when `node` is missing; see
//! `node_verifier_available`.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

mod support;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::Context as _;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use serde_json::{Value, json};
use sqlx::PgPool;
use testcontainers::{ContainerAsync, GenericImage};
use testcontainers_modules::postgres::Postgres as PostgresImage;
use time::OffsetDateTime;
use vpay_config::{Config, CurrencyEntry, Deployment};
use vpay_db::{
    DeliveryRow, EventRow, JobRow, Jobs, NewEvent, Repositories, TxOutcome, UnitOfWork as _,
};
use vpay_worker::jobs::{FANOUT_DEDUPE_KEY, webhook_dedupe_key};
use vpay_worker::webhooks::{
    Endpoint, EndpointRegistry, event_bytes, handle_deliver, handle_fan_out, payload_sha256,
};
use vpay_worker::{Outcome, delivery_delay};

use support::{
    ensure_crypto_provider_installed, generate_key, merchant_client_with, migrated_postgres, serve,
    webhook_endpoint,
};

/// The tenant every event in this file belongs to, and the credential that
/// may read it. Never the same string: a query filtered by `client_id`
/// instead of `merchant_id` would otherwise pass every tenancy assertion.
const CLIENT_A: &str = "acme-cameroon";
const MERCHANT_A: &str = "acme-cameroon-tenant";
const CLIENT_B: &str = "other-merchant";
const MERCHANT_B: &str = "other-merchant-tenant";

/// The endpoint id and secret the configured receiver is registered under.
const ENDPOINT_ID: &str = "primary";
const SECRET: &str = "whsec_integration_primary";
/// The second secret, present only in the rotation test.
const SECRET_NEXT: &str = "whsec_integration_incoming";

/// The worker identity every `jobs::claim` in this file presents. One
/// string, because `finish`/`reschedule` refuse a lease held by anyone else
/// and a typo would look like a lease-reaping bug.
const WORKER: &str = "webhooks-integration";

/// The `Vpay-Signature` tolerance the SDKs default to
/// (`docs/flows/webhooks.md`). Used as-is: a test that widened it would stop
/// proving that the `t` vpay writes is a *current* timestamp.
const TOLERANCE: Duration = Duration::from_secs(300);

/// The WireMock root this suite bind-mounts — the same directory
/// `compose.e2e.yml` mounts into `wiremock-webhook`, so the mappings a
/// developer's stack answers with are the mappings these tests assert
/// against.
fn receiver_mappings_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../webhook-receiver/wiremock")
}

/// This test binary's Prometheus recorder, installed on first use.
///
/// A near-copy of `worker_e2e.rs`'s static of the same name, and duplicated
/// rather than shared for the same reason that one gives: each file under
/// `tests/` is its own binary, `metrics::set_global_recorder` succeeds
/// exactly once per process, and under `cargo nextest` that is once per
/// test — the property the exact-count assertions below rely on.
static METRICS: LazyLock<PrometheusHandle> = LazyLock::new(|| {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::set_global_recorder(recorder).expect("this test binary installs exactly one recorder");
    vpay_core::metrics::describe_all();
    handle
});

/// Serves the **shipping** observability router
/// (`vpay_api::observability`, the same function both `main.rs` files call)
/// on an ephemeral port, rendering [`METRICS`] — see `worker_e2e.rs`'s
/// identical helper for why this goes through a real socket rather than
/// `PrometheusHandle::render()` directly.
async fn serve_metrics() -> anyhow::Result<(SocketAddr, tokio::task::JoinHandle<()>)> {
    let handle = METRICS.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .context("binding the observability listener")?;
    let addr = listener.local_addr().context("reading the bound address")?;
    let task = tokio::spawn(async move {
        let _ = vpay_api::observability::serve(
            listener,
            move || handle.render(),
            std::future::pending::<()>(),
        )
        .await;
    });
    Ok((addr, task))
}

// ------------------------------------------------------------------ harness

/// Postgres, a receiver, and the endpoint registry pointed at it.
struct Harness {
    _postgres: ContainerAsync<PostgresImage>,
    _receiver: ContainerAsync<GenericImage>,
    repositories: Arc<dyn Repositories>,
    /// The plain `sqlx` pool, for the fixtures that read or force schema
    /// state no repository method owns.
    pool: PgPool,
    /// `http://127.0.0.1:<mapped>` — the receiver as seen from this process.
    receiver_url: String,
    /// Merchant A has one endpoint at `/webhooks`; merchant B has none.
    endpoints: EndpointRegistry,
}

impl Harness {
    /// A registry in which merchant A's endpoint carries `secrets`.
    ///
    /// Built from the *same* `(merchant_id, endpoints)` pairs the worker
    /// binary will project out of `vpay_api::ResourceConfig`, so a suite
    /// cannot register an endpoint shape the binary could not produce.
    fn registry_with_secrets(&self, secrets: &[&str]) -> EndpointRegistry {
        EndpointRegistry::from_pairs([(
            MERCHANT_A.to_owned(),
            vec![Endpoint {
                id: ENDPOINT_ID.to_owned(),
                url: format!("{}/webhooks", self.receiver_url),
                secrets: secrets.iter().map(|s| (*s).to_owned()).collect(),
            }],
        )])
    }

    /// A registry whose only endpoint is the flaky path.
    fn flaky_registry(&self) -> EndpointRegistry {
        EndpointRegistry::from_pairs([(
            MERCHANT_A.to_owned(),
            vec![Endpoint {
                id: ENDPOINT_ID.to_owned(),
                url: format!("{}/flaky", self.receiver_url),
                secrets: vec![SECRET.to_owned()],
            }],
        )])
    }
}

async fn harness() -> anyhow::Result<Harness> {
    ensure_crypto_provider_installed();

    let (postgres, repositories, pool) = migrated_postgres().await?;
    let receiver = vpay_testkit::containers::start_wiremock(&receiver_mappings_dir())
        .await
        .context("the merchant webhook receiver container starts")?;
    let receiver_url = format!(
        "http://127.0.0.1:{}",
        receiver
            .get_host_port_ipv4(8080)
            .await
            .context("the receiver's mapped port")?
    );

    let endpoints = EndpointRegistry::from_pairs([(
        MERCHANT_A.to_owned(),
        vec![Endpoint {
            id: ENDPOINT_ID.to_owned(),
            url: format!("{receiver_url}/webhooks"),
            secrets: vec![SECRET.to_owned()],
        }],
    )]);

    Ok(Harness {
        _postgres: postgres,
        _receiver: receiver,
        repositories,
        pool,
        receiver_url,
        endpoints,
    })
}

/// The egress policy this suite's deliveries run under.
///
/// `ALLOW_PRIVATE`, and it has to be: the receiver is a container this process
/// reaches at `127.0.0.1:<mapped>`, which `vpay_worker::ssrf` classifies as
/// loopback. That is the same reason `compose.e2e.yml`'s sandbox profile sets
/// `webhooks.allow_private_targets: true` for `wiremock-webhook` — the suite
/// and the stack are private receivers for the same reason, and the flag is
/// the config value both read (ADR-0003; livemode plus this value does not
/// boot).
///
/// It is **not** a way of switching the guard off for the suite: the guard
/// still resolves and still classifies, and
/// `a_delivery_to_a_private_address_is_refused_and_recorded_permanent` proves
/// the other verdict with `DENY_PRIVATE` against this same receiver.
///
/// There is no `delivery_client()` helper any more: since Step 8 the client is
/// built inside the handler, per delivery, pinned to that delivery's vetted
/// addresses (`vpay_worker::ssrf::pinned_client`), which is also where the two
/// budgets this helper used to single-source are now read.
fn delivery_egress() -> vpay_worker::EgressPolicy {
    vpay_worker::EgressPolicy::ALLOW_PRIVATE
}

// ------------------------------------------------------------- fixtures ---

/// Appends one `payment_intent.succeeded` event for `merchant_id`, in its
/// own transaction, exactly as `vpay_db::settlement` will.
async fn insert_event(
    repositories: &dyn Repositories,
    merchant_id: &str,
    object_id: &str,
) -> anyhow::Result<EventRow> {
    let row = repositories
        .transaction(|tx| {
            Box::pin(async move {
                let row = tx
                    .insert_in_tx(&NewEvent {
                        id: vpay_db::events::event_id(),
                        merchant_id: merchant_id.to_owned(),
                        livemode: false,
                        event_type: "payment_intent.succeeded".to_owned(),
                        object_id: object_id.to_owned(),
                        data: json!({
                            "id": object_id,
                            "object": "payment_intent",
                            "amount": 5000,
                            "currency": "eur",
                            "status": "succeeded",
                        }),
                    })
                    .await?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(row))
            })
        })
        .await?
        .into_inner();
    Ok(row)
}

/// Seeds the singleton fan-out job the worker binary seeds at boot, and
/// claims it — so the `JobRow` handed to `handle_fan_out` is a real row with
/// a real lease, not a struct literal.
///
/// Due at the **database's** `now()`, not this host's. `Jobs::claim` asks
/// `run_at <= now()` on the container's clock, and on Docker Desktop that
/// clock is a VM's: a row stamped with this process's "now" was not due until
/// the VM caught up, so a container even milliseconds behind made the claim
/// below come back empty (2026-09-23 — 1 and then 5 cases of this file, in
/// two full-workspace runs straight after a Docker Desktop restart). This
/// helper read `support::db_now` to avoid that; since the same day
/// (ADR-0026) the enqueue takes a delay from the database's clock and no
/// instant, so `Duration::ZERO` is the whole fix and there is nothing left to
/// read.
async fn claim_fanout_job(repositories: &dyn Repositories) -> anyhow::Result<JobRow> {
    repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.enqueue_in_tx(
                    "fan_out_events",
                    FANOUT_DEDUPE_KEY,
                    &json!({}),
                    Duration::ZERO,
                )
                .await?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(()))
            })
        })
        .await?;

    let job = Jobs::claim(repositories, WORKER)
        .await?
        .context("the fan-out job is claimable")?;
    // `claim` takes whichever job is due, and the fan-out handler enqueues
    // `deliver_webhook` rows due at once. A claim that grabbed
    // one of those would hand `handle_fan_out` the wrong row and fail
    // somewhere unrelated, so say so here instead.
    anyhow::ensure!(
        job.dedupe_key == FANOUT_DEDUPE_KEY,
        "claimed {} ({}) where the fan-out singleton was expected",
        job.dedupe_key,
        job.kind
    );
    Ok(job)
}

/// Claims the `deliver_webhook` job the fan-out enqueued for `delivery_id`.
///
/// By dedupe key rather than by `jobs::claim`, because `claim` takes
/// *whichever* job is due — including the fan-out job that is still
/// rescheduling itself — and a test that grabbed the wrong one would fail
/// somewhere unrelated to what it is asserting.
async fn claim_delivery_job(pool: &PgPool, delivery_id: uuid::Uuid) -> anyhow::Result<JobRow> {
    let key = webhook_dedupe_key(delivery_id);
    let row: JobRow = sqlx::query_as(
        "UPDATE jobs SET locked_at = now(), locked_by = $1, attempts = attempts + 1 \
         WHERE dedupe_key = $2 \
         RETURNING id, kind, dedupe_key, payload, run_at, attempts, locked_by, last_error",
    )
    .bind(WORKER)
    .bind(&key)
    .fetch_one(pool)
    .await
    .with_context(|| format!("a deliver_webhook job exists under {key}"))?;
    Ok(row)
}

/// Every `jobs` row's `(kind, dedupe_key)`, for counting.
async fn jobs_of_kind(pool: &PgPool, kind: &str) -> anyhow::Result<Vec<String>> {
    let keys: Vec<String> =
        sqlx::query_scalar("SELECT dedupe_key FROM jobs WHERE kind = $1 ORDER BY dedupe_key")
            .bind(kind)
            .fetch_all(pool)
            .await?;
    Ok(keys)
}

async fn fanout_state(pool: &PgPool, event_id: &str) -> anyhow::Result<String> {
    Ok(
        sqlx::query_scalar("SELECT fanout_state FROM events WHERE id = $1")
            .bind(event_id)
            .fetch_one(pool)
            .await?,
    )
}

/// Forces a delivery's `attempt` to `value` — how the exhaustion case is
/// staged.
///
/// Writing the counter directly is the only honest way to reach the last
/// rung: the alternative is eight real attempts separated by up to 24 hours
/// of `next_attempt_at`, which is not a test. What it stages is exactly the
/// state seven recorded failures leave behind, and nothing else about the
/// row is touched.
async fn force_attempt(pool: &PgPool, delivery_id: uuid::Uuid, value: i32) -> anyhow::Result<()> {
    sqlx::query("UPDATE webhook_deliveries SET attempt = $2 WHERE id = $1")
        .bind(delivery_id)
        .bind(value)
        .execute(pool)
        .await?;
    Ok(())
}

// ------------------------------------------------- the receiver's journal --

/// One request the receiver recorded: the exact body bytes and the headers.
#[derive(Debug, Clone)]
struct Recorded {
    body: Vec<u8>,
    headers: BTreeMap<String, String>,
    url: String,
}

impl Recorded {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// `^t=\d+,v1=[0-9a-f]{64}(,v1=[0-9a-f]{64})*$` — Stripe's documented
/// `Stripe-Signature` grammar, as a matcher.
///
/// The strictness is the point, and every part of it is a real failure mode
/// of a signer: a `t` with a sign or an offset (`t=+1753401600`) is what a
/// re-rendered timestamp looks like, uppercase hex is what a different
/// `hex::encode` produces, and a truncated digest is what a `[..32]` slice
/// produces. Any of the three verifies fine in vpay's own SDKs and is refused
/// by Stripe's.
fn matches_stripe_signature_grammar(header: &str) -> bool {
    let mut parts = header.split(',');

    let Some(timestamp) = parts.next().and_then(|part| part.strip_prefix("t=")) else {
        return false;
    };
    if timestamp.is_empty() || !timestamp.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }

    let mut signatures = 0_usize;
    for part in parts {
        let Some(digest) = part.strip_prefix("v1=") else {
            return false;
        };
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return false;
        }
        signatures += 1;
    }
    // At least one `v1=`: `t=1753401600` alone matches every other rule here
    // and carries no signature at all.
    signatures >= 1
}

/// Reads WireMock's request journal.
///
/// This is what makes the signature assertions real: the bytes and the
/// header come back from the *receiver*, over HTTP, exactly as a merchant's
/// own server would have seen them. Re-signing in the test and comparing
/// would only prove that one function agrees with itself.
async fn journal(receiver_url: &str) -> anyhow::Result<Vec<Recorded>> {
    let body: Value = reqwest::get(format!("{receiver_url}/__admin/requests"))
        .await?
        .json()
        .await?;
    let entries = body
        .get("requests")
        .and_then(Value::as_array)
        .context("WireMock's journal has a `requests` array")?;

    let mut out = Vec::new();
    for entry in entries {
        let request = entry
            .get("request")
            .context("a journal entry has a request")?;
        if request.get("method").and_then(Value::as_str) != Some("POST") {
            continue;
        }
        let headers = request
            .get("headers")
            .and_then(Value::as_object)
            .map(|map| {
                map.iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.to_ascii_lowercase(), v.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        out.push(Recorded {
            body: request
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .as_bytes()
                .to_vec(),
            headers,
            url: request
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        });
    }
    // WireMock returns newest first; chronological order is what a ladder
    // assertion reads.
    out.reverse();
    Ok(out)
}

// ------------------------------------------------------------- fan-out ----

/// One delivery row and one job per (event, endpoint), the event flipped to
/// `done` — and running the pass a second time changes nothing.
///
/// Idempotency here is not a nicety: the fan-out's transaction *is* the
/// crash-safety mechanism, so a second pass over an already-fanned-out event
/// is what a crashed-and-restarted worker does. Deleting
/// `mark_fanned_out_in_tx` from the handler makes this test fail with two
/// deliveries and two jobs, which is exactly the duplicate webhook a
/// merchant would see.
#[tokio::test]
async fn fan_out_creates_one_delivery_and_one_job_per_endpoint_and_is_idempotent() {
    let h = harness().await.expect("harness");
    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_fanout")
        .await
        .expect("an event to fan out");
    assert_eq!(
        fanout_state(&h.pool, &event.id).await.expect("state"),
        "pending",
        "an event is born pending or nothing would ever deliver it"
    );

    let job = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    let outcome = handle_fan_out(h.repositories.as_ref(), &h.endpoints, &job)
        .await
        .expect("the first pass succeeds");
    assert!(
        matches!(outcome, Outcome::RescheduleAfter(_)),
        "the fan-out pass reschedules itself rather than finishing: {outcome:?}"
    );

    let deliveries = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries");
    assert_eq!(deliveries.len(), 1, "one endpoint, one delivery");
    let created = deliveries.first().expect("one delivery").clone();
    assert_eq!(created.endpoint_id, ENDPOINT_ID);
    assert_eq!(created.state, "pending");
    assert_eq!(created.attempt, 0);
    assert_eq!(
        created.url,
        format!("{}/webhooks", h.receiver_url),
        "the URL is denormalised onto the row for forensics (migration 0022)"
    );
    assert_eq!(
        fanout_state(&h.pool, &event.id).await.expect("state"),
        "done"
    );

    let jobs = jobs_of_kind(&h.pool, "deliver_webhook")
        .await
        .expect("jobs");
    assert_eq!(jobs, vec![webhook_dedupe_key(created.id)]);

    // The replay. The event is `done`, so `pending_page` no longer returns
    // it and nothing at all should change.
    let outcome = handle_fan_out(h.repositories.as_ref(), &h.endpoints, &job)
        .await
        .expect("the second pass succeeds");
    assert!(matches!(outcome, Outcome::RescheduleAfter(_)));

    let after = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries");
    assert_eq!(after, deliveries, "a second pass created a second delivery");
    assert_eq!(
        jobs_of_kind(&h.pool, "deliver_webhook")
            .await
            .expect("jobs"),
        jobs,
        "a second pass enqueued a second job"
    );
}

/// A merchant with **no** configured endpoints still has their events marked
/// `done`, with zero deliveries.
///
/// Leaving them `pending` so that "someone might configure an endpoint
/// later" would grow `events_pending_idx` (migration 0018) without bound and
/// re-scan the same rows on every pass, forever.
#[tokio::test]
async fn an_event_for_a_merchant_with_no_endpoints_is_still_fanned_out() {
    let h = harness().await.expect("harness");
    let event = insert_event(h.repositories.as_ref(), MERCHANT_B, "pi_no_endpoints")
        .await
        .expect("an event");

    let job = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &h.endpoints, &job)
        .await
        .expect("the pass succeeds");

    assert_eq!(
        fanout_state(&h.pool, &event.id).await.expect("state"),
        "done",
        "an event nobody has an endpoint for must not stay in the backlog"
    );
    assert!(
        h.repositories
            .for_event(&event.id)
            .await
            .expect("deliveries")
            .is_empty()
    );
    assert!(
        jobs_of_kind(&h.pool, "deliver_webhook")
            .await
            .expect("jobs")
            .is_empty()
    );
}

// ---------------------------------------------------- signature parity ----

/// Fans out and delivers one event, and hands back what the receiver saw.
async fn deliver_one(
    h: &Harness,
    endpoints: &EndpointRegistry,
    object_id: &str,
) -> (EventRow, DeliveryRow, Recorded) {
    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, object_id)
        .await
        .expect("an event");
    let job = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), endpoints, &job)
        .await
        .expect("fan-out");

    let delivery = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery");
    let job = claim_delivery_job(&h.pool, delivery.id)
        .await
        .expect("the delivery job");

    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), endpoints, &job)
        .await
        .expect("the delivery handler ran");
    assert!(
        matches!(outcome, Outcome::Done),
        "a 2xx receiver ends the job: {outcome:?}"
    );

    let recorded = journal(&h.receiver_url)
        .await
        .expect("the receiver's journal")
        .pop()
        .expect("the receiver recorded a POST");
    let delivery = h
        .repositories
        .get(delivery.id)
        .await
        .expect("the delivery row")
        .expect("the delivery still exists");

    (event, delivery, recorded)
}

/// The bytes the receiver got verify against the Rust SDK a merchant
/// installs, and one flipped byte does not.
///
/// The negative half is what makes the positive half mean anything: a
/// verifier that returned `Ok` unconditionally would pass the first
/// assertion.
#[tokio::test]
async fn the_delivered_signature_verifies_with_the_shipping_rust_sdk() {
    let h = harness().await.expect("harness");
    let (event, delivery, recorded) = deliver_one(&h, &h.endpoints, "pi_rust_parity").await;

    assert_eq!(recorded.url, "/webhooks");
    assert_eq!(
        recorded.header("vpay-event-id"),
        Some(event.id.as_str()),
        "the convenience header carries the event id merchants dedupe on"
    );
    assert_eq!(
        recorded.header("content-type").map(|v| v
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned()),
        Some("application/json".to_owned())
    );

    let signature = recorded
        .header("vpay-signature")
        .expect("the delivery carried a Vpay-Signature");

    // The Stripe-named header, which is the whole of what a merchant needs to
    // hand this request to `stripe.webhooks.constructEvent`. Asserted on the
    // *receiver's* copy and asserted byte-identical: the deliverer sends one
    // computed value under two names, and a build that recomputed the second
    // one would emit a different `t` and fail every merchant verifying
    // through the Stripe SDK while this suite's Vpay-Signature assertions
    // stayed green.
    let stripe_signature = recorded
        .header("stripe-signature")
        .expect("the delivery carried a Stripe-Signature");
    assert_eq!(
        stripe_signature, signature,
        "Stripe-Signature must be byte-identical to Vpay-Signature"
    );

    // And it matches Stripe's documented grammar. `t=` then the unix seconds,
    // then one or more `v1=` values of exactly 64 lowercase hex characters —
    // a SHA-256 digest. Transcribed from Stripe's "Verify webhook
    // signatures" documentation rather than from our own signer, so a signer
    // that started emitting uppercase hex, a `+HH:MM` offset in `t`, or a
    // `v0=` scheme would fail here instead of at a merchant.
    //
    // Written as a hand-rolled matcher rather than a `regex` dependency this
    // suite does not otherwise have; the grammar is small enough that the
    // matcher is readable and the alternative is a crate in the graph for one
    // assertion.
    assert!(
        matches_stripe_signature_grammar(signature),
        "the signature header does not match ^t=\\d+,v1=[0-9a-f]{{64}}(,v1=[0-9a-f]{{64}})*$: \
         {signature}"
    );

    let verified = vpay_sdk::webhooks::verify(&recorded.body, signature, SECRET, TOLERANCE)
        .expect("the shipping Rust SDK verifies the header vpay emitted");
    assert_eq!(verified.id, event.id);
    assert_eq!(verified.kind, "payment_intent.succeeded");
    assert_eq!(
        verified.data.object.get("id"),
        Some(&json!("pi_rust_parity"))
    );

    // One byte, and the signature no longer covers the body.
    let mut tampered = recorded.body.clone();
    let last = tampered.last_mut().expect("a non-empty body");
    *last ^= 0x20;
    let error = vpay_sdk::webhooks::verify(&tampered, signature, SECRET, TOLERANCE)
        .expect_err("a tampered body must not verify");
    assert!(
        matches!(
            error,
            vpay_sdk::Error::Webhook(vpay_sdk::WebhookError::SignatureMismatch)
        ),
        "{error:?}"
    );

    // And the row says what happened.
    assert_eq!(delivery.state, "succeeded");
    assert_eq!(delivery.status_code, Some(200));
    assert_eq!(
        delivery.attempt, 0,
        "a first-attempt success failed nothing"
    );
    assert_eq!(
        delivery.payload_sha256.as_deref(),
        Some(payload_sha256(&event_bytes(&event).expect("renders")).as_str()),
        "the stored digest is the digest of the bytes that went out"
    );
}

/// The same header, verified by the **Node** SDK a merchant installs, in a
/// subprocess.
///
/// # Why this cannot be a fixture
///
/// Feeding `@vaam-apps/vpay-sdk` its own test vectors would prove the Node SDK agrees
/// with itself. What has to be proved is that the bytes *this server* emits
/// are accepted there — the two verifiers parse `t` differently (Node:
/// `/^\d+$/` over the literal text; Rust: a checked `i64`), and only a real
/// delivery exercises both.
///
/// # Why a missing `node` is a failure and never a skip
///
/// A skip is how this suite would go green while proving nothing, which is
/// the failure mode `CLAUDE.md` names first. `VPAY_REQUIRE_NODE=1` (set in
/// CI's `rust` job) makes the message say so explicitly; without it the test
/// still fails, just with a message that also tells a developer how to get
/// `node`.
#[tokio::test]
async fn the_delivered_signature_verifies_with_the_shipping_node_sdk() {
    let h = harness().await.expect("harness");
    let (event, _delivery, recorded) = deliver_one(&h, &h.endpoints, "pi_node_parity").await;
    let signature = recorded
        .header("vpay-signature")
        .expect("the delivery carried a Vpay-Signature")
        .to_owned();

    let verified = verify_with_node(&recorded.body, &signature, SECRET)
        .expect("the shipping Node SDK verifies the header vpay emitted");
    assert_eq!(
        verified.get("id").and_then(Value::as_str),
        Some(event.id.as_str())
    );
    assert_eq!(
        verified.get("type").and_then(Value::as_str),
        Some("payment_intent.succeeded")
    );

    // The decisive negative, run through the same subprocess: the wrong
    // secret must be refused. Without it, a `verifyWebhook` that ignored the
    // signature entirely would pass the assertion above.
    let error = verify_with_node(&recorded.body, &signature, "whsec_the_wrong_secret")
        .expect_err("the Node verifier must refuse a signature it cannot reproduce");
    assert!(
        error.contains("WebhookSignatureError") || error.contains("signature"),
        "the Node failure should be a signature refusal, got: {error}"
    );
}

/// Two configured secrets produce two `v1=` values, and **each one**
/// verifies independently.
///
/// That is the whole of what a rotation needs: while both are configured, a
/// receiver still holding the old secret and one that has taken the new one
/// both succeed, so the cutover has no window in which deliveries fail.
#[tokio::test]
async fn a_rotation_signs_with_both_secrets_and_either_one_verifies() {
    let h = harness().await.expect("harness");
    let endpoints = h.registry_with_secrets(&[SECRET, SECRET_NEXT]);
    let (event, _delivery, recorded) = deliver_one(&h, &endpoints, "pi_rotation").await;

    let signature = recorded
        .header("vpay-signature")
        .expect("a Vpay-Signature")
        .to_owned();
    assert_eq!(
        signature.matches("v1=").count(),
        2,
        "two configured secrets must produce two v1= values: {signature}"
    );
    // The grammar's repeating half. A one-secret header exercises only
    // `t=…,v1=…`; this is the case that pins `(,v1=…)*`, which is the shape a
    // merchant mid-rotation actually receives.
    assert!(
        matches_stripe_signature_grammar(&signature),
        "a rotation's two-signature header must still match Stripe's grammar: {signature}"
    );
    assert_eq!(
        recorded.header("stripe-signature"),
        Some(signature.as_str()),
        "both v1= values must reach the Stripe-named header too"
    );

    for (index, secret) in [SECRET, SECRET_NEXT].into_iter().enumerate() {
        let verified = vpay_sdk::webhooks::verify(&recorded.body, &signature, secret, TOLERANCE)
            .unwrap_or_else(|error| {
                panic!("secrets[{index}] must verify independently: {error:?}")
            });
        assert_eq!(verified.id, event.id);
    }

    // A third party's secret still does not.
    assert!(
        vpay_sdk::webhooks::verify(
            &recorded.body,
            &signature,
            "whsec_not_configured",
            TOLERANCE
        )
        .is_err()
    );
}

// --------------------------------------------------------- the ladder -----

/// Three refusals then a success: `attempt` counts up, each
/// `next_attempt_at` is `now + delivery_delay(attempt_before)`, and the
/// delivery ends `succeeded`.
///
/// The deltas are asserted against `delivery_delay` itself rather than
/// against transcribed numbers, because the ladder in
/// `docs/flows/webhooks.md` is one table and a second copy here would be a
/// second thing to keep in step. What *is* transcribed is the first rung —
/// ten seconds — so a `delivery_delay` that returned `Some(ZERO)` for
/// everything could not pass.
#[tokio::test]
async fn the_ladder_walks_delivery_delay_and_then_succeeds() {
    let h = harness().await.expect("harness");
    let endpoints = h.flaky_registry();
    let (metrics_addr, metrics_task) = serve_metrics().await.expect("the metrics listener");

    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_flaky")
        .await
        .expect("an event");
    let fanout = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &endpoints, &fanout)
        .await
        .expect("fan-out");
    let delivery_id = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery")
        .id;

    assert_eq!(
        delivery_delay(0),
        Some(Duration::from_secs(10)),
        "the first rung of docs/flows/webhooks.md's ladder"
    );

    for rung in 0_u32..3 {
        let job = claim_delivery_job(&h.pool, delivery_id)
            .await
            .expect("the delivery job");
        // The database's clock, because `next_attempt_at` is written on it
        // since 2026-09-23 (ADR-0026): a host-clock `before` would put the
        // skew between the two into `delta` below.
        let before = support::db_now(&h.pool)
            .await
            .expect("the database's clock");
        let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &endpoints, &job)
            .await
            .expect("the handler ran");

        let expected = delivery_delay(rung).expect("rung {rung} is on the ladder");
        assert!(
            matches!(outcome, Outcome::RescheduleAfter(delay) if delay == expected),
            "rung {rung}: {outcome:?} is not RescheduleAfter({expected:?})"
        );

        let row = h
            .repositories
            .get(delivery_id)
            .await
            .expect("the delivery row")
            .expect("it still exists");
        assert_eq!(
            row.attempt,
            i32::try_from(rung).expect("a small rung") + 1,
            "rung {rung}: `attempt` counts failures so far"
        );
        assert_eq!(row.state, "pending", "rung {rung}: still owed an attempt");
        assert_eq!(row.status_code, Some(500), "rung {rung}");
        assert_eq!(
            row.response_excerpt.as_deref(),
            Some("receiver is having a bad day"),
            "rung {rung}: the receiver's own words reach the runbook column"
        );

        // `next_attempt_at` is the database's `now() + delivery_delay(rung)`,
        // allowing for the time the handler itself took.
        let scheduled = row
            .next_attempt_at
            .expect("a pending row names its next attempt");
        let delta = scheduled - before;
        let expected = time::Duration::try_from(expected).expect("the rung fits");
        assert!(
            delta >= expected && delta <= expected + time::Duration::seconds(30),
            "rung {rung}: next_attempt_at is {delta:?} out, expected about {expected:?}"
        );

        // The loop would reschedule the job; this does the same write so the
        // next claim is a real reclaim rather than a second lease.
        // The loop would reschedule the job by the delay the handler asked
        // for; `Duration::ZERO` here so the next claim in this test is
        // immediate. The *row* still carries the real `next_attempt_at`,
        // which is the value asserted above — the job's `run_at` is the
        // loop's bookkeeping, not the delivery's schedule.
        h.repositories
            .reschedule(job.id, WORKER, Duration::ZERO, Some("receiver refused"))
            .await
            .expect("the job reschedules");
    }

    // The fourth attempt: the receiver has recovered.
    let job = claim_delivery_job(&h.pool, delivery_id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &endpoints, &job)
        .await
        .expect("the handler ran");
    assert!(matches!(outcome, Outcome::Done), "{outcome:?}");

    let row = h
        .repositories
        .get(delivery_id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(row.state, "succeeded");
    assert_eq!(row.status_code, Some(200));
    assert_eq!(row.attempt, 3, "three failures, then a success");

    // Four POSTs really did leave this process.
    let posts = journal(&h.receiver_url).await.expect("journal");
    assert_eq!(posts.len(), 4, "one POST per attempt");
    let first_body = posts.first().expect("at least one POST").body.clone();
    assert!(
        posts.iter().all(|post| post.body == first_body),
        "every attempt must send byte-identical bytes — that is what payload_sha256 asserts"
    );

    // The metrics half: three failed attempts and one success, each counted
    // at the seam in `vpay_worker::webhooks::handle_deliver` /
    // `record_failure` after the row's write commits — the exact counts a
    // single delivery walking three rungs and then succeeding must produce.
    let scrape = reqwest::get(format!("http://{metrics_addr}/metrics"))
        .await
        .expect("scraping /metrics off the observability listener")
        .text()
        .await
        .expect("reading the scrape body");
    assert!(
        scrape.contains(r#"vpay_webhook_deliveries_total{outcome="retry"} 3"#),
        "three refused attempts, three retry increments:\n{scrape}"
    );
    assert!(
        scrape.contains(r#"vpay_webhook_deliveries_total{outcome="succeeded"} 1"#),
        "the fourth attempt succeeded, exactly once:\n{scrape}"
    );
    metrics_task.abort();
}

/// A delivery that has already failed every rung is `exhausted`, and the job
/// is done rather than rescheduled.
///
/// `attempt = 7` is the state seven recorded failures leave behind: the
/// ladder has seven rungs (`delivery_delay(7) == None`), so the eighth
/// failure has nowhere left to go. The merchant is never told about this
/// event by vpay — the `alert = true` log line and this row are the whole of
/// what happens, which is why the row is asserted rather than assumed.
#[tokio::test]
async fn a_delivery_past_the_last_rung_is_exhausted_and_not_rescheduled() {
    let h = harness().await.expect("harness");
    let endpoints = h.flaky_registry();
    let (metrics_addr, metrics_task) = serve_metrics().await.expect("the metrics listener");

    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_exhausted")
        .await
        .expect("an event");
    let fanout = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &endpoints, &fanout)
        .await
        .expect("fan-out");
    let delivery_id = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery")
        .id;

    assert_eq!(
        delivery_delay(7),
        None,
        "the ladder has exactly seven rungs"
    );
    force_attempt(&h.pool, delivery_id, 7)
        .await
        .expect("staging seven recorded failures");

    let job = claim_delivery_job(&h.pool, delivery_id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &endpoints, &job)
        .await
        .expect("the handler ran");
    assert!(
        matches!(outcome, Outcome::Done),
        "an exhausted delivery is finished, not retried: {outcome:?}"
    );

    let row = h
        .repositories
        .get(delivery_id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(row.state, "exhausted");
    assert_eq!(row.attempt, 8);
    assert_eq!(
        row.next_attempt_at, None,
        "an exhausted delivery must not claim a next attempt it will never make"
    );

    let scrape = reqwest::get(format!("http://{metrics_addr}/metrics"))
        .await
        .expect("scraping /metrics off the observability listener")
        .text()
        .await
        .expect("reading the scrape body");
    assert!(
        scrape.contains(r#"vpay_webhook_deliveries_total{outcome="exhausted"} 1"#),
        "the eighth failure exhausts the ladder and must count as exhausted, not retry:\n{scrape}"
    );
    metrics_task.abort();
}

/// **A delivery that fails for the last time against an endpoint whose URL
/// carries a receiver credential never copies that credential into the log
/// or the row** (issue #147, RFC-0002 PR 4).
///
/// Whether a webhook URL may carry a query at all is RFC-0002 D4 and is open;
/// until it is answered vpay accepts one, so the representations it renders
/// must not repeat it. Two sinks, each through the shipping handler: the
/// `alert = true` line `record_failure` writes when the ladder is exhausted
/// (which logged `url = %delivery.url` in full), and the
/// `webhook_deliveries.response_excerpt` the attempt stores (which held
/// reqwest's `for url (…)` with the whole URL). Both directions: the token,
/// its key and the path never appear, and the endpoint's origin and the
/// delivery id — the correlation an operator needs — do.
///
/// The endpoint is a closed loopback port, so the attempt is a real transport
/// failure and needs no receiver container.
#[tokio::test]
async fn an_exhausted_delivery_never_logs_or_stores_the_endpoints_query() {
    const TOKEN: &str = "secref08-receiver-token";
    let logs = CapturedLog::default();
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_ansi(false)
            .finish(),
    );
    ensure_crypto_provider_installed();
    let (_postgres, repositories, pool) = migrated_postgres().await.expect("postgres");
    let endpoints = EndpointRegistry::from_pairs([(
        MERCHANT_A.to_owned(),
        vec![Endpoint {
            id: ENDPOINT_ID.to_owned(),
            url: format!("http://127.0.0.1:1/hooks/acct-path-canary?vpay_token={TOKEN}"),
            secrets: vec![SECRET.to_owned()],
        }],
    )]);

    let event = insert_event(repositories.as_ref(), MERCHANT_A, "pi_query_secret")
        .await
        .expect("an event");
    let fanout = claim_fanout_job(repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(repositories.as_ref(), &endpoints, &fanout)
        .await
        .expect("fan-out");
    let delivery = repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery");
    assert!(
        delivery.url.contains(TOKEN),
        "the fixture must store the credential-bearing URL, as vpay does while D4 is open"
    );
    force_attempt(&pool, delivery.id, 7)
        .await
        .expect("staging seven recorded failures");

    let job = claim_delivery_job(&pool, delivery.id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(repositories.as_ref(), delivery_egress(), &endpoints, &job)
        .await
        .expect("the handler ran");
    assert!(matches!(outcome, Outcome::Done), "{outcome:?}");

    let row = repositories
        .get(delivery.id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(
        row.state, "exhausted",
        "the last rung must have been walked"
    );
    let excerpt = row.response_excerpt.unwrap_or_default();
    let captured = logs.text();
    assert!(
        captured.contains("exhausted the retry ladder") && captured.contains("alert=true"),
        "the alert line must have been written, or the assertions below are vacuous:\n{captured}"
    );
    for (sink, text) in [("log", captured.as_str()), ("excerpt", excerpt.as_str())] {
        for literal in [TOKEN, "vpay_token", "acct-path-canary"] {
            assert!(
                !text.contains(literal),
                "the {sink} leaked {literal:?}:\n{text}"
            );
        }
        assert!(
            text.contains("127.0.0.1:1"),
            "the {sink} must still name the endpoint's origin:\n{text}"
        );
    }
    assert!(
        captured.contains(&delivery.id.to_string()),
        "correlation by delivery id must survive:\n{captured}"
    );
}

// -------------------------------------------------------- GET /v1/events --

/// The merchant surface, over the real router: newest first, cursors, and
/// another merchant's events invisible in both directions.
///
/// Driven through the shipping Rust SDK for the list (`client.events()`,
/// which had no route to call until this step) and through a raw request for
/// the retrieve, which the SDK does not implement.
#[tokio::test]
async fn events_are_listed_newest_first_scoped_to_the_merchant() {
    ensure_crypto_provider_installed();
    let (_postgres, repositories, _pool) = migrated_postgres().await.expect("postgres");

    let (server_pem, _) = generate_key();
    let (_pem_a, jwks_a) = generate_key();
    let (_pem_b, jwks_b) = generate_key();

    let served = serve(&repositories, &server_pem, move |base_url| {
        events_config(
            base_url,
            jwks_a.clone(),
            jwks_b.clone(),
            &[vpay_api::SCOPE_PAYMENTS_READ],
        )
    })
    .await
    .expect("a server");

    // Three of A's, one of B's, in a known order. Named rather than
    // indexed: `newest` and `oldest` are what the assertions are about, and
    // a positional `mine[2]` would also be a `clippy::indexing_slicing`
    // denial (this workspace does not exempt tests from that one).
    let oldest = insert_event(repositories.as_ref(), MERCHANT_A, "pi_1")
        .await
        .expect("an event");
    let middle = insert_event(repositories.as_ref(), MERCHANT_A, "pi_2")
        .await
        .expect("an event");
    let newest = insert_event(repositories.as_ref(), MERCHANT_A, "pi_3")
        .await
        .expect("an event");
    let theirs = insert_event(repositories.as_ref(), MERCHANT_B, "pi_theirs")
        .await
        .expect("an event");

    let client = vpay_sdk::Client::builder(&served.base_url)
        .credentials(support::sealed::sdk_credentials(CLIENT_A))
        .server_keys(support::sealed::sdk_server_keys())
        .build()
        .expect("the SDK client builds");

    let page = client
        .events()
        .list(vpay_sdk::ListEventsParams::default())
        .await
        .expect("GET /v1/events answers");
    assert_eq!(page.object, "list");
    assert_eq!(page.url, "/v1/events");
    assert!(!page.has_more);
    let ids: Vec<&str> = page.data.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![newest.id.as_str(), middle.id.as_str(), oldest.id.as_str()],
        "newest first"
    );
    assert!(
        !ids.contains(&theirs.id.as_str()),
        "another merchant's event must not appear: {ids:?}"
    );

    // Cursors. `limit=1` then `starting_after` walks the same order.
    let first = client
        .events()
        .list(vpay_sdk::ListEventsParams {
            limit: Some(1),
            ..Default::default()
        })
        .await
        .expect("a one-row page");
    assert_eq!(
        first.data.first().map(|event| event.id.as_str()),
        Some(newest.id.as_str())
    );
    assert_eq!(first.data.len(), 1);
    assert!(first.has_more, "two more of this merchant's events exist");

    let second = client
        .events()
        .list(vpay_sdk::ListEventsParams {
            limit: Some(1),
            starting_after: Some(newest.id.clone()),
            ..Default::default()
        })
        .await
        .expect("the next page");
    assert_eq!(second.data.len(), 1);
    assert_eq!(
        second.data.first().map(|event| event.id.as_str()),
        Some(middle.id.as_str())
    );

    let back = client
        .events()
        .list(vpay_sdk::ListEventsParams {
            ending_before: Some(middle.id.clone()),
            ..Default::default()
        })
        .await
        .expect("the previous page");
    assert_eq!(
        back.data.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
        vec![newest.id.as_str()],
        "paging backwards returns the same order"
    );

    // The envelope the deliverer signs is the envelope this serves.
    let delivered =
        String::from_utf8(event_bytes(&newest).expect("the worker's renderer accepts the row"))
            .expect("JSON is UTF-8");
    let served_body: Value = serde_json::to_value(page.data.first().expect("a first event"))
        .expect("the SDK's Event serialises");
    let delivered_value: Value = serde_json::from_str(&delivered).expect("valid JSON");
    assert_eq!(
        served_body.get("id"),
        delivered_value.get("id"),
        "the list and the webhook must describe the same event"
    );
    assert_eq!(served_body.get("data"), delivered_value.get("data"));

    // Retrieve, and a foreign id.
    let http = support::sealed::SealedHttp::new();

    let response = http
        .get(format!("{}/v1/events/{}", served.base_url, oldest.id))
        .signed_by(CLIENT_A)
        .send()
        .await
        .expect("the retrieve answers");
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.expect("a JSON body");
    assert_eq!(
        body.get("id").and_then(Value::as_str),
        Some(oldest.id.as_str())
    );
    assert_eq!(body.get("object").and_then(Value::as_str), Some("event"));

    let response = http
        .get(format!("{}/v1/events/{}", served.base_url, theirs.id))
        .signed_by(CLIENT_A)
        .send()
        .await
        .expect("the retrieve answers");
    assert_eq!(
        response.status(),
        404,
        "another merchant's event id must be indistinguishable from one that does not exist"
    );
    let body: Value = response.json().await.expect("a JSON body");
    assert_eq!(
        body.pointer("/error/code").and_then(Value::as_str),
        Some("resource_missing")
    );

    served.server.abort();
}

/// A credential registered for no scope cannot read events, and one
/// registered for `payments:read` can.
///
/// The pair is the assertion: a `403` for an unscoped client proves nothing
/// on its own — an endpoint that 403'd everybody would also pass.
#[tokio::test]
async fn reading_events_requires_a_scope() {
    ensure_crypto_provider_installed();
    let (_postgres, repositories, _pool) = migrated_postgres().await.expect("postgres");

    let (server_pem, _) = generate_key();
    let (_pem_a, jwks_a) = generate_key();
    let (_pem_b, jwks_b) = generate_key();

    let served = serve(&repositories, &server_pem, move |base_url| {
        events_config(base_url, jwks_a.clone(), jwks_b.clone(), &[])
    })
    .await
    .expect("a server");

    insert_event(repositories.as_ref(), MERCHANT_A, "pi_scope")
        .await
        .expect("an event");

    let client = vpay_sdk::Client::builder(&served.base_url)
        .credentials(support::sealed::sdk_credentials(CLIENT_A))
        .server_keys(support::sealed::sdk_server_keys())
        .build()
        .expect("the SDK client builds");

    let error = client
        .events()
        .list(vpay_sdk::ListEventsParams::default())
        .await
        .expect_err("a client registered for no scope may not read events");
    match error {
        vpay_sdk::Error::Api { status, code, .. } => {
            assert_eq!(status, 403);
            assert_eq!(code.as_deref(), Some("forbidden"));
        }
        other => panic!("expected a 403, got {other:?}"),
    }

    // The same request from a client registered for `payments:read` — the
    // only difference between the two answers is the registration's scope,
    // which is where a signed call's scopes live (there is no token to carry
    // one).
    let response = support::sealed::SealedHttp::new()
        .get(format!("{}/v1/events", served.base_url))
        .signed_by(CLIENT_B)
        .send()
        .await
        .expect("the list answers");
    assert_eq!(response.status(), 200);

    served.server.abort();
}

// --------------------------------------------- payment_intent.canceled ----

/// A cancel emits **exactly one** `payment_intent.canceled`, and it walks the
/// whole outbox to the receiver.
///
/// # What this is the first evidence of
///
/// `payment_intent.canceled` has been in `type_is_a_documented_event` since
/// migration `0018`, in this document's vocabulary, and in both merchant
/// SDKs — and until 2026-09-10 **nothing wrote it** (issue #57). Cancelling
/// moved the row to `canceled` on a pooled statement and told nobody, so a
/// shop that settles from signed events could not reach a cancelled order at
/// all. This case drives the shipping route through the shipping SDK, then
/// the shipping fan-out and delivery handlers, and reads the bytes back out
/// of the receiver's own journal.
///
/// # The three things it separates
///
/// 1. **one event, from the transition's own transaction.** The event's
///    `data.object` is the intent as committed — `status: "canceled"` — and
///    not a projection of the request.
/// 2. **a refused cancel writes nothing.** The second cancel is a `409`, and
///    the event count does not move. Writing the event outside
///    `cancel_with_event`'s transaction — or before its `Ok(None)` check —
///    makes this the assertion that fails, with two events for one cancel.
/// 3. **an intent with a live charge is refused, and emits nothing.** That
///    is the `NOT EXISTS` guard, and it is the case where an event would be
///    a webhook for a cancel that did not happen.
///
/// The body carries **no `client_secret`**: `cancel` answers
/// `SecretRendering::Omit` and the event renders the same fourteen-key object
/// (this said "twelve-key" until 2026-09-23, and "thirteen-key" until
/// 2026-10-24),
/// so the payer credential cannot reach a body that is stored, signed and
/// replayed on every rung of the ladder.
#[tokio::test]
async fn a_cancel_emits_one_payment_intent_canceled_and_it_reaches_the_receiver() {
    let h = harness().await.expect("harness");

    let (server_pem, _) = generate_key();
    let (_pem_a, jwks_a) = generate_key();
    let receiver_url = h.receiver_url.clone();
    let served = serve(&h.repositories, &server_pem, move |base_url| {
        cancel_config(base_url, jwks_a, &receiver_url)
    })
    .await
    .expect("a server");

    let client = vpay_sdk::Client::builder(&served.base_url)
        .credentials(support::sealed::sdk_credentials(CLIENT_A))
        .server_keys(support::sealed::sdk_server_keys())
        .build()
        .expect("the SDK client builds");

    let intent = client
        .payment_intents()
        .create(cancel_test_intent(), vpay_sdk::RequestOptions::new())
        .await
        .expect("creating the intent to cancel");
    assert_eq!(
        events_for_object(&h.pool, &intent.id)
            .await
            .expect("events"),
        Vec::<(String, Value)>::new(),
        "a create emits nothing — `payment_intent.created` is one of the documented types \
         nothing writes (docs/flows/webhooks.md)"
    );

    let canceled = client
        .payment_intents()
        .cancel(&intent.id, vpay_sdk::RequestOptions::new())
        .await
        .expect("cancelling a fresh intent");
    assert_eq!(canceled.status, vpay_sdk::IntentStatus::Canceled);

    let emitted = events_for_object(&h.pool, &intent.id)
        .await
        .expect("events");
    let (kind, data) = match emitted.as_slice() {
        [one] => one.clone(),
        other => panic!("a cancel must emit exactly one event, got {other:?}"),
    };
    assert_eq!(kind, "payment_intent.canceled");
    // `events.data` is the wire **object** itself; the `data: { object: … }`
    // envelope is put around it at delivery (`vpay_worker::webhooks::event_bytes`)
    // and by `GET /v1/events`. Asserting on the stored column is asserting on
    // what the transition committed.
    assert_eq!(
        data.get("status"),
        Some(&json!("canceled")),
        "the body is the row this transaction wrote, not the row the request read: {data}"
    );
    assert_eq!(data.get("id"), Some(&json!(intent.id)));
    assert_eq!(data.get("object"), Some(&json!("payment_intent")));
    assert_eq!(
        data.get("client_secret"),
        None,
        "an event body is stored, signed, delivered at-least-once and replayed; a payer \
         credential in one outlives every window it was minted for: {data}"
    );

    // AND THE TWO WRITES SHARE ONE TRANSACTION, observably.
    //
    // Postgres' `now()` is `transaction_timestamp()`: it is fixed at the
    // *start of the transaction* and every call inside one returns the same
    // instant. The cancel statement sets `payment_intents.updated_at =
    // now()` and the `events` row takes `created_at`'s `DEFAULT now()`
    // (migration `0018`), so the two are bit-identical **iff** they were
    // written in the same transaction.
    //
    // This is the assertion that catches "write the canceled event outside
    // the cancel transaction". Committing the cancel and then opening a
    // second transaction for the event leaves the happy path looking
    // identical in every other respect — one event, right type, right body —
    // and makes this one fail, because the second transaction takes its own
    // `now()`. Measured rather than assumed: the two timestamps below are
    // read straight out of the two tables.
    let (canceled_at, emitted_at) = cancel_and_event_timestamps(&h.pool, &intent.id)
        .await
        .expect("the intent's updated_at and its event's created_at");
    assert_eq!(
        canceled_at, emitted_at,
        "`now()` is the transaction's start instant, so the status flip and the event row \
         carry the same one only when they are one transaction (issue #57). If these differ, \
         the event has been moved out of `cancel_with_event`'s unit of work and a crash \
         between the two commits leaves a canceled intent nobody is told about"
    );

    // The refused cancel. The compare-and-swap matches nothing, the
    // transaction is abandoned, and no second event describes a withdrawal
    // that did not happen.
    let error = client
        .payment_intents()
        .cancel(&intent.id, vpay_sdk::RequestOptions::new())
        .await
        .expect_err("a canceled intent cannot be canceled again");
    match error {
        vpay_sdk::Error::Api { status, .. } => assert_eq!(status, 409),
        other => panic!("expected a vpay API error envelope, got {other:?}"),
    }
    assert_eq!(
        events_for_object(&h.pool, &intent.id)
            .await
            .expect("events")
            .len(),
        1,
        "a cancel the database refused must write no event"
    );

    // An intent the rail may still be acting on: refused by the `NOT EXISTS`
    // guard, and silent for the same reason.
    let in_flight = client
        .payment_intents()
        .create(cancel_test_intent(), vpay_sdk::RequestOptions::new())
        .await
        .expect("creating the intent whose charge is live");
    insert_live_charge(&h.pool, &in_flight.id)
        .await
        .expect("the charge a confirm commits before submitting");
    let error = client
        .payment_intents()
        .cancel(&in_flight.id, vpay_sdk::RequestOptions::new())
        .await
        .expect_err("an intent with a live charge must not be cancellable");
    match error {
        vpay_sdk::Error::Api { status, .. } => assert_eq!(status, 409),
        other => panic!("expected a vpay API error envelope, got {other:?}"),
    }
    assert_eq!(
        events_for_object(&h.pool, &in_flight.id)
            .await
            .expect("events"),
        Vec::<(String, Value)>::new(),
        "a cancel refused because a rail may hold the payment must emit nothing at all"
    );

    // And the one event that was written walks the outbox exactly as every
    // other type does: same fan-out pass, same delivery handler, same
    // signature, read back out of the receiver.
    let endpoints = h.registry_with_secrets(&[SECRET]);
    let job = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &endpoints, &job)
        .await
        .expect("fan-out");

    let event_id = single_event_id(&h.pool, &intent.id)
        .await
        .expect("the canceled event's id");
    let delivery = h
        .repositories
        .for_event(&event_id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery for one endpoint");
    let job = claim_delivery_job(&h.pool, delivery.id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &endpoints, &job)
        .await
        .expect("the delivery handler ran");
    assert!(
        matches!(outcome, Outcome::Done),
        "a 2xx receiver ends the job: {outcome:?}"
    );

    let recorded = journal(&h.receiver_url)
        .await
        .expect("the receiver's journal")
        .pop()
        .expect("the receiver recorded a POST");
    let signature = recorded
        .header("vpay-signature")
        .expect("the delivery carried a Vpay-Signature");
    let verified = vpay_sdk::webhooks::verify(&recorded.body, signature, SECRET, TOLERANCE)
        .expect("the shipping Rust SDK verifies the header vpay emitted");
    assert_eq!(verified.id, event_id);
    assert_eq!(
        verified.kind, "payment_intent.canceled",
        "the type a merchant's handler branches on"
    );
    assert_eq!(
        vpay_sdk::KnownEventType::from_wire(&verified.kind),
        Some(vpay_sdk::KnownEventType::PaymentIntentCanceled),
        "the SDK's vocabulary has carried this variant since it was written; this is the \
         first delivery that ever reached it"
    );
    assert_eq!(verified.data.object.get("status"), Some(&json!("canceled")));

    served.server.abort();
}

/// Every `(type, data)` this merchant has about one object, oldest first.
///
/// Read straight out of Postgres rather than through `GET /v1/events`: what
/// is being asserted is what the *transition's transaction* committed, and a
/// read through the API would also be exercising the list's own rendering.
async fn events_for_object(pool: &PgPool, object_id: &str) -> anyhow::Result<Vec<(String, Value)>> {
    let rows: Vec<(String, Value)> =
        sqlx::query_as("SELECT type, data FROM events WHERE object_id = $1 ORDER BY seq")
            .bind(object_id)
            .fetch_all(pool)
            .await?;
    Ok(rows)
}

/// `payment_intents.updated_at` and the single event's `events.created_at`,
/// for one object.
///
/// Both columns are written by `now()` — the first explicitly, the second by
/// migration `0018`'s `DEFAULT` — and `now()` in Postgres is
/// `transaction_timestamp()`, which is why comparing them says something
/// about *transactions* rather than about clocks.
async fn cancel_and_event_timestamps(
    pool: &PgPool,
    intent_id: &str,
) -> anyhow::Result<(OffsetDateTime, OffsetDateTime)> {
    let updated_at: OffsetDateTime =
        sqlx::query_scalar("SELECT updated_at FROM payment_intents WHERE id = $1")
            .bind(intent_id)
            .fetch_one(pool)
            .await?;
    let created_at: OffsetDateTime =
        sqlx::query_scalar("SELECT created_at FROM events WHERE object_id = $1")
            .bind(intent_id)
            .fetch_one(pool)
            .await?;
    Ok((updated_at, created_at))
}

/// The `evt_…` of the single event about `object_id`, or an error naming how
/// many there were instead.
async fn single_event_id(pool: &PgPool, object_id: &str) -> anyhow::Result<String> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM events WHERE object_id = $1 ORDER BY seq")
            .bind(object_id)
            .fetch_all(pool)
            .await?;
    match ids.as_slice() {
        [one] => Ok(one.clone()),
        other => anyhow::bail!("expected exactly one event about {object_id}, found {other:?}"),
    }
}

/// A charge in `submitting` for `intent_id` — the row a confirm commits
/// *before* it calls the rail.
///
/// Written with raw SQL rather than by confirming, because this suite starts
/// no rail stub and the charge's *state* is the whole of what the cancel
/// guard reads. `provider_code` and `currency_code` are foreign keys, so the
/// values are the ones `cancel_config` reconciled.
async fn insert_live_charge(pool: &PgPool, intent_id: &str) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO charges \
            (id, payment_intent_id, provider_code, provider_account_id, provider_reference_id, \
             state, amount, currency_code) \
         VALUES ($1, $2, 'mtn_momo', 'default', $3, 'submitting', 5000, 'XAF')",
    )
    .bind(format!("ch_{}", uuid::Uuid::new_v4().simple()))
    .bind(intent_id)
    .bind(uuid::Uuid::new_v4())
    .execute(pool)
    .await?;
    Ok(())
}

/// The intent the cancel case creates: the smallest one this deployment
/// accepts, on the one rail it configures.
fn cancel_test_intent() -> vpay_sdk::CreatePaymentIntentParams {
    vpay_sdk::CreatePaymentIntentParams {
        amount: 5000,
        currency: "xaf".to_owned(),
        payment_method_types: vec![vpay_sdk::PaymentMethodType::MtnMomo],
        metadata: BTreeMap::new(),
        description: None,
        customer: None,
    }
}

/// The configuration the cancel case boots: merchant A, one endpoint at the
/// **real** receiver container, one currency, one rail.
///
/// The rail is configured and unreachable on purpose. Nothing here confirms
/// anything — a cancel never opens a socket to a rail — but `charges`
/// carries a foreign key onto `providers`, and `payment_method_types` is
/// checked against the configured rails at create. So the rail has to exist
/// in configuration and does not have to answer.
fn cancel_config(base_url: &str, jwks_a: Value, receiver_url: &str) -> Config {
    Config {
        deployment: Deployment {
            name: "webhooks-cancel".to_owned(),
            livemode: false,
            public_base_url: base_url.to_owned(),
            surfaces: None,
            legal_entity: None,
        },
        providers: vec![vpay_config::ProviderHost {
            code: "mtn_momo".to_owned(),
            enabled: true,
            host: vpay_config::HostEntry {
                url: "http://127.0.0.1:1".to_owned(),
                label: "unreachable-by-design".to_owned(),
            },
            settings: BTreeMap::from([
                ("target_environment".to_owned(), "sandbox".to_owned()),
                (
                    "api_user".to_owned(),
                    "11111111-2222-3333-4444-555555555555".to_owned(),
                ),
            ]),
            callback_url: None,
            currency: "XAF".to_owned(),
            credentials: BTreeMap::from([
                (
                    "subscription_key".to_owned(),
                    "stub-subscription-key".to_owned(),
                ),
                ("api_key".to_owned(), "stub-api-key".to_owned()),
            ]),
            display_name: None,
            callbacks: None,
        }],
        currencies: vec![CurrencyEntry {
            code: "XAF".to_owned(),
            exponent: 0,
        }],
        merchant_clients: vec![merchant_client_with(
            CLIENT_A,
            MERCHANT_A,
            jwks_a,
            &[
                vpay_api::SCOPE_PAYMENTS_WRITE,
                vpay_api::SCOPE_PAYMENTS_READ,
            ],
            vec![webhook_endpoint(
                ENDPOINT_ID,
                &format!("{receiver_url}/webhooks"),
                &[SECRET],
            )],
            // No publishable keys: nothing here reaches `/v1/browser`.
            Vec::new(),
        )],
        webhooks: vpay_config::WebhookPolicy::default(),
        checkout: vpay_config::CheckoutConfig::default(),
        dashboard: None,
        service_clients: Vec::new(),
        dashboard_client: None,
        staff_auth: None,
        privacy: Default::default(),
        routing: Default::default(),
        auth: Default::default(),
    }
}

// ------------------------------ payment_intent.payment_failed, at submit ---

/// The documentation MSISDN `wiremock/mtn/mappings/requesttopay.json` answers
/// `400 PAYER_NOT_FOUND` to, matched on the outgoing body's
/// `$.payer.partyId`.
///
/// The payer is the only part of a confirm's rail request a merchant can
/// choose, so it is the only way to reach a rail's decline branch from the
/// API without a test seam in shipping code —
/// `confirm_rails::UNKNOWN_PAYER_MSISDN`'s reason, and the same number —
/// including why it is `"237670000400"` and not the `2376000000xx`
/// documentation block: see that constant's own doc.
const UNKNOWN_PAYER_MSISDN: &str = "237670000400";

/// The `wiremock/{rail}` root the conformance suite and `compose.yml` both
/// mount, so a stub fixed in one place is fixed everywhere.
fn rail_mappings_dir(rail: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../conformance/wiremock")
        .join(rail)
}

/// A decline **at submit** emits exactly one `payment_intent.payment_failed`,
/// and it walks the whole outbox to the receiver.
///
/// # Why this case exists, and what it is not a duplicate of
///
/// `confirm_rails::a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read`
/// proves the write: the charge, `last_payment_error`, and one event, all in
/// `persist_decline`'s own transaction. It stops at the `events` row, because
/// that harness boots no receiver.
///
/// The branch that added the event (issue #57) argued the rest — "the fan-out
/// is type-agnostic, so it would deliver too" — and said in
/// `docs/flows/webhooks.md` that it was an argument and not a measurement.
/// This is the measurement. It matters because the argument is not quite
/// free: `handle_fan_out` reads `events` by `seq` and branches on nothing,
/// but the *body* this path writes is rendered by `vpay-api` rather than by
/// `vpay_db::settlement`, and it is the only `payment_intent.payment_failed`
/// body in the system with that provenance. A delivery is what proves the
/// bytes a merchant's verifier receives are well-formed and carry the
/// failure a merchant branches on.
///
/// # The money invariants it pins, at the same time
///
/// A payment the rail refused outright must leave: the intent back at
/// `requires_payment_method` (the lifecycle has no `failed` status) carrying
/// `last_payment_error`; **one** charge row, terminal; **one** event; and no
/// `client_secret` anywhere in a body that is stored, signed and replayed.
#[tokio::test]
async fn a_submit_decline_emits_one_payment_failed_and_it_reaches_the_receiver() {
    let h = harness().await.expect("harness");
    let mtn = vpay_testkit::containers::start_wiremock(&rail_mappings_dir("mtn"))
        .await
        .expect("the MTN stub container starts");
    let mtn_url = format!(
        "http://127.0.0.1:{}",
        mtn.get_host_port_ipv4(8080)
            .await
            .expect("the MTN stub's mapped port")
    );

    let (server_pem, _) = generate_key();
    let (_pem_a, jwks_a) = generate_key();
    let receiver_url = h.receiver_url.clone();
    let served = serve(&h.repositories, &server_pem, move |base_url| {
        decline_config(base_url, jwks_a, &receiver_url, &mtn_url)
    })
    .await
    .expect("a server");

    let client = vpay_sdk::Client::builder(&served.base_url)
        .credentials(support::sealed::sdk_credentials(CLIENT_A))
        .server_keys(support::sealed::sdk_server_keys())
        .build()
        .expect("the SDK client builds");

    let intent = client
        .payment_intents()
        .create(cancel_test_intent(), vpay_sdk::RequestOptions::new())
        .await
        .expect("creating the intent the rail will refuse");

    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            vpay_sdk::ConfirmPaymentIntentParams::mtn_momo(UNKNOWN_PAYER_MSISDN),
            vpay_sdk::RequestOptions::new(),
        )
        .await
        .expect_err("the rail refuses this payer at submit");
    match error {
        vpay_sdk::Error::Api { status, .. } => assert_eq!(
            status, 409,
            "the rail answered and its answer was `no`; that is not a 5xx"
        ),
        other => panic!("expected a vpay API error envelope, got {other:?}"),
    }

    // THE MONEY INVARIANTS, read out of Postgres rather than off a response.
    let after = client
        .payment_intents()
        .retrieve(&intent.id)
        .await
        .expect("re-reading the refused intent");
    assert_eq!(
        after.status,
        vpay_sdk::IntentStatus::RequiresPaymentMethod,
        "the lifecycle has no `failed` status: a declined intent goes back with an error"
    );
    assert_eq!(
        after.last_payment_error.as_ref().map(|e| e.code.as_str()),
        Some("invalid_payer"),
        "the code a merchant branches on is on the object"
    );
    let charges: i64 =
        sqlx::query_scalar("SELECT count(*) FROM charges WHERE payment_intent_id = $1")
            .bind(&intent.id)
            .fetch_one(&h.pool)
            .await
            .expect("counting the charges");
    assert_eq!(charges, 1, "one charge per intent, forever");

    let emitted = events_for_object(&h.pool, &intent.id)
        .await
        .expect("events");
    let (kind, data) = match emitted.as_slice() {
        [one] => one.clone(),
        other => panic!("a decline at submit must emit exactly one event, got {other:?}"),
    };
    assert_eq!(kind, "payment_intent.payment_failed");
    assert_eq!(
        data.pointer("/last_payment_error/code"),
        Some(&json!("invalid_payer")),
        "the event body carries the failure, so a webhook-driven merchant needs no second \
         call: {data}"
    );
    assert_eq!(
        data.get("client_secret"),
        None,
        "an event body is stored, signed, delivered at-least-once and replayed: {data}"
    );

    // AND IT IS DELIVERED. The same fan-out pass, the same delivery handler,
    // the same signature, read back out of the receiver's own journal — the
    // step `docs/flows/webhooks.md` recorded as an argument until this case.
    let endpoints = h.registry_with_secrets(&[SECRET]);
    let job = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &endpoints, &job)
        .await
        .expect("fan-out");

    let event_id = single_event_id(&h.pool, &intent.id)
        .await
        .expect("the failed event's id");
    let delivery = h
        .repositories
        .for_event(&event_id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery for one endpoint");
    let job = claim_delivery_job(&h.pool, delivery.id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &endpoints, &job)
        .await
        .expect("the delivery handler ran");
    assert!(
        matches!(outcome, Outcome::Done),
        "a 2xx receiver ends the job: {outcome:?}"
    );

    let recorded = journal(&h.receiver_url)
        .await
        .expect("the receiver's journal")
        .pop()
        .expect("the receiver recorded a POST");
    let signature = recorded
        .header("vpay-signature")
        .expect("the delivery carried a Vpay-Signature");
    let verified = vpay_sdk::webhooks::verify(&recorded.body, signature, SECRET, TOLERANCE)
        .expect("the shipping Rust SDK verifies the header vpay emitted");
    assert_eq!(verified.id, event_id);
    assert_eq!(
        verified.kind, "payment_intent.payment_failed",
        "the same type the worker's poll path emits for the same outcome — a merchant has \
         one branch, not two (docs/flows/webhooks.md)"
    );
    assert_eq!(
        vpay_sdk::KnownEventType::from_wire(&verified.kind),
        Some(vpay_sdk::KnownEventType::PaymentIntentPaymentFailed),
    );
    assert_eq!(
        verified.data.object.pointer("/last_payment_error/code"),
        Some(&json!("invalid_payer")),
        "the failure survives the whole outbox: render, store, fan out, sign, deliver, verify"
    );

    served.server.abort();
}

/// [`cancel_config`], with the MTN host pointed at a stub that will answer.
///
/// The rail has to be reachable here where the cancel case's does not: this
/// case's whole subject is what the rail's refusal writes.
fn decline_config(base_url: &str, jwks_a: Value, receiver_url: &str, mtn_url: &str) -> Config {
    let mut config = cancel_config(base_url, jwks_a, receiver_url);
    if let Some(rail) = config.providers.first_mut() {
        rail.host.url = mtn_url.to_owned();
        rail.host.label = "mtn-wiremock".to_owned();
    }
    config
}

// ------------------------------------------------------------- plumbing ---

/// The configuration both `/v1/events` tests boot: two merchants, no rails,
/// one currency.
///
/// No providers, deliberately: nothing here confirms anything, and a rail
/// would only add a WireMock container to a test about a read path.
fn events_config(base_url: &str, jwks_a: Value, jwks_b: Value, scopes: &[&str]) -> Config {
    Config {
        deployment: Deployment {
            name: "webhooks-test".to_owned(),
            livemode: false,
            public_base_url: base_url.to_owned(),
            surfaces: None,
            legal_entity: None,
        },
        providers: Vec::new(),
        currencies: vec![CurrencyEntry {
            code: "EUR".to_owned(),
            exponent: 2,
        }],
        merchant_clients: vec![
            merchant_client_with(
                CLIENT_A,
                MERCHANT_A,
                jwks_a,
                scopes,
                vec![webhook_endpoint(
                    ENDPOINT_ID,
                    "http://receiver.internal/webhooks",
                    &[SECRET],
                )],
                // No publishable keys: nothing in this suite reaches
                // `/v1/browser`, and `client_secret` must never appear in an
                // event body — which `no_event_body_carries_a_client_secret`
                // in `browser_checkout.rs` is what proves.
                Vec::new(),
            ),
            merchant_client_with(
                CLIENT_B,
                MERCHANT_B,
                jwks_b,
                &[vpay_api::SCOPE_PAYMENTS_READ],
                Vec::new(),
                Vec::new(),
            ),
        ],
        webhooks: vpay_config::WebhookPolicy::default(),
        checkout: vpay_config::CheckoutConfig::default(),
        dashboard: None,
        service_clients: Vec::new(),
        dashboard_client: None,
        staff_auth: None,
        privacy: Default::default(),
        routing: Default::default(),
        auth: Default::default(),
    }
}

// --------------------------------------------------------- the Node SDK ---

/// The repository root, from this crate's manifest directory.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// `node` on `PATH`, or an explanation of why the test is about to fail.
///
/// Never `Ok(skip)`. `VPAY_REQUIRE_NODE=1` only changes the *message*: CI
/// sets it so a runner that lost its Node install says so plainly, and a
/// developer without it gets told how to get one. Either way the test fails,
/// because a skipped parity test is a parity claim nobody checked.
fn node_verifier_available() -> Result<(), String> {
    let required = std::env::var("VPAY_REQUIRE_NODE").as_deref() == Ok("1");
    match Command::new("node").arg("--version").output() {
        Ok(output) if output.status.success() => Ok(()),
        other => Err(if required {
            format!(
                "VPAY_REQUIRE_NODE=1 and `node` is not usable ({other:?}). This job is the \
                 evidence that the header vpay emits is accepted by @vaam-apps/vpay-sdk; without node \
                 there is no such evidence."
            )
        } else {
            format!(
                "`node` is not on PATH ({other:?}). This test proves cross-language webhook \
                 signature parity and cannot be skipped: install Node (.nvmrc pins the \
                 version) and run `pnpm --filter @vaam-apps/vpay-sdk build`."
            )
        }),
    }
}

/// Verifies `body`/`signature` with the built `@vaam-apps/vpay-sdk`, in a subprocess.
///
/// Returns the parsed event on success, or the verifier's own stderr on
/// failure — which is what the negative case asserts against.
///
/// The body and the header go through **temporary files**, not through
/// argv: the body is JSON containing quotes and braces, and a shell-quoting
/// mistake would corrupt exactly the bytes the signature covers, turning a
/// parity failure into a quoting failure nobody could tell apart.
fn verify_with_node(body: &[u8], signature: &str, secret: &str) -> Result<Value, String> {
    node_verifier_available()?;

    let root = repo_root();
    let dist = root.join("sdks/nodejs/dist/webhooks.js");
    if !dist.is_file() {
        // Built on demand rather than assumed: CI builds it in the `rust`
        // job before nextest, and a developer running this suite for the
        // first time should not have to know that.
        let built = Command::new("pnpm")
            .args(["--filter", "@vaam-apps/vpay-sdk", "build"])
            .current_dir(&root)
            .output()
            .map_err(|error| {
                format!(
                    "sdks/nodejs/dist is absent and `pnpm --filter @vaam-apps/vpay-sdk build` could not \
                     run ({error}). CI builds it in the `rust` job before nextest; run it by \
                     hand, or `cargo xtask build-sdk-node`."
                )
            })?;
        if !built.status.success() {
            return Err(format!(
                "`pnpm --filter @vaam-apps/vpay-sdk build` failed:\n{}",
                String::from_utf8_lossy(&built.stderr)
            ));
        }
    }

    let dir = std::env::temp_dir().join(format!("vpay-webhook-parity-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body_path = dir.join("body.json");
    let header_path = dir.join("signature.txt");
    let secret_path = dir.join("secret.txt");
    std::fs::write(&body_path, body).map_err(|e| e.to_string())?;
    std::fs::write(&header_path, signature).map_err(|e| e.to_string())?;
    std::fs::write(&secret_path, secret).map_err(|e| e.to_string())?;

    // `verifyWebhook` from the built package, over the exact bytes. `rawBody`
    // is read as a Buffer, never as a re-serialised object: a
    // parse-and-reserialise is the single most common way a merchant breaks
    // their own verification, and a test that did it would hide the case.
    //
    // A dynamic `import()` rather than `require`: `@vaam-apps/vpay-sdk` is
    // `"type": "module"`, so its `dist/` is ESM and `require` of it throws
    // `ERR_REQUIRE_ESM` — which would fail this test for a module-format
    // reason and read exactly like a signature failure. `pathToFileURL`
    // because an ESM specifier is a URL, not a path.
    let script = format!(
        "const {{ readFileSync }} = require('node:fs');\
         const {{ pathToFileURL }} = require('node:url');\
         import(pathToFileURL({dist:?}).href).then(({{ verifyWebhook }}) => {{\
           const event = verifyWebhook({{\
             rawBody: readFileSync({body:?}),\
             signatureHeader: readFileSync({header:?}, 'utf8'),\
             secret: readFileSync({secret:?}, 'utf8'),\
           }});\
           process.stdout.write(JSON.stringify(event));\
         }}).catch((error) => {{\
           process.stderr.write(String(error && error.name) + ': ' + String(error && error.message));\
           process.exit(1);\
         }});",
        dist = dist.to_string_lossy(),
        body = body_path.to_string_lossy(),
        header = header_path.to_string_lossy(),
        secret = secret_path.to_string_lossy(),
    );

    let output = Command::new("node")
        .arg("-e")
        .arg(&script)
        .current_dir(&root)
        .output()
        .map_err(|error| format!("running node: {error}"));
    let _ = std::fs::remove_dir_all(&dir);
    let output = output?;

    if !output.status.success() {
        return Err(format!(
            "node exited {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("node printed something that is not an event: {error}"))
}

// ------------------------------------------------ fan-out isolation -------

/// One merchant's un-insertable event must not stop every other merchant's.
///
/// # Why this is the failure it is
///
/// The drain is a **singleton**: one `fanout:events` job carries every
/// merchant's backlog, ordered by `events.seq` across all of them. Before the
/// fix `handle_fan_out` propagated the first event's error out of the loop, so
/// one merchant's bad row was a total webhook outage for everyone behind it —
/// and permanently, because a failed event stays `pending` and heads the very
/// next page. Nothing recovers from that on its own.
///
/// # How exactly one event is made to fail, without a test double
///
/// `EndpointRegistry::from_pairs` is shipping code and takes the strings it is
/// given. Merchant A's endpoint is registered with a 65-character id — one
/// past `webhook_deliveries`' `endpoint_id_length` CHECK (migration 0022) — so
/// `create_in_tx` is refused by Postgres for A's event and by nothing for B's.
/// That is a real `DbError` from a real constraint, not an injected fault.
///
/// `vpay_config::validate_webhook_endpoints` now refuses that id at boot, so
/// a *deployment* cannot reach this state through configuration any more. The
/// registry can still be built with it, and more to the point the failure
/// being isolated is any per-event failure at all — a transient Postgres
/// error, a serialisation failure, a constraint added later. The 65-character
/// id is simply the one that is deterministic.
///
/// # Revert proof
///
/// Put the `?` back on `fan_out_one` in `handle_fan_out` and this test fails
/// twice over: the pass returns `Err` instead of `Ok`, and merchant B's event
/// is still `pending` with nothing delivered.
///
/// One pass is also the first rung of `fanout_attempts` (migration 0024), so
/// this test additionally pins what a *single* failure does: count one, stay
/// `pending`, and **not** alert.
/// `a_permanently_unfannable_event_is_abandoned_after_five_passes_and_alerts_once`
/// is the other end of the same ladder.
#[tokio::test]
async fn one_merchants_unfannable_event_does_not_block_another_merchants() {
    let logs = CapturedLog::default();
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_ansi(false)
            .finish(),
    );

    let h = harness().await.expect("harness");

    // One past `endpoint_id_length`. Registered through the same constructor
    // the worker binary uses.
    let doomed_endpoint_id = "p".repeat(65);
    let endpoints = EndpointRegistry::from_pairs([
        (
            MERCHANT_A.to_owned(),
            vec![Endpoint {
                id: doomed_endpoint_id.clone(),
                url: format!("{}/webhooks", h.receiver_url),
                secrets: vec![SECRET.to_owned()],
            }],
        ),
        (
            MERCHANT_B.to_owned(),
            vec![Endpoint {
                id: ENDPOINT_ID.to_owned(),
                url: format!("{}/webhooks", h.receiver_url),
                secrets: vec![SECRET.to_owned()],
            }],
        ),
    ]);

    // A's event first, so it is first in `pending_page`'s `seq` order. That
    // ordering is what makes this a test of isolation rather than of luck.
    let blocked = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_blocked")
        .await
        .expect("merchant A's event");
    let behind_it = insert_event(h.repositories.as_ref(), MERCHANT_B, "pi_behind_it")
        .await
        .expect("merchant B's event");
    assert!(
        blocked.seq < behind_it.seq,
        "the failing event must come first in the page, or this proves nothing"
    );

    let job = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    let outcome = handle_fan_out(h.repositories.as_ref(), &endpoints, &job)
        .await
        .expect("one event's failure must not fail the pass");
    assert!(
        matches!(outcome, Outcome::RescheduleAfter(_)),
        "a page with failures still reschedules: {outcome:?}"
    );

    // The failing event is untouched and will be retried on the next pass.
    assert_eq!(
        fanout_state(&h.pool, &blocked.id).await.expect("state"),
        "pending",
        "the failing event's transaction rolled back whole, so it is still owed a fan-out"
    );
    assert!(
        h.repositories
            .for_event(&blocked.id)
            .await
            .expect("deliveries")
            .is_empty(),
        "a rolled-back fan-out must leave no half-written delivery"
    );

    // The one behind it went through.
    assert_eq!(
        fanout_state(&h.pool, &behind_it.id).await.expect("state"),
        "done",
        "merchant B's event was blocked by merchant A's"
    );
    let delivery = h
        .repositories
        .for_event(&behind_it.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("merchant B's event produced a delivery");
    assert_eq!(
        jobs_of_kind(&h.pool, "deliver_webhook")
            .await
            .expect("jobs"),
        vec![webhook_dedupe_key(delivery.id)]
    );

    // And it really is deliverable: the bytes reach the receiver.
    let job = claim_delivery_job(&h.pool, delivery.id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &endpoints, &job)
        .await
        .expect("the delivery handler ran");
    assert!(matches!(outcome, Outcome::Done), "{outcome:?}");
    let recorded = journal(&h.receiver_url)
        .await
        .expect("the receiver's journal")
        .pop()
        .expect("the receiver recorded merchant B's POST");
    assert_eq!(
        recorded.header("vpay-event-id"),
        Some(behind_it.id.as_str())
    );

    // The failure was counted against the event (migration 0024). One pass,
    // one attempt — and the event is still `pending`, because one failure is
    // a long way from the ceiling.
    assert_eq!(
        fanout_attempts(&h.pool, &blocked.id)
            .await
            .expect("fanout_attempts"),
        1,
        "one failed pass must count exactly one attempt against the event"
    );

    // The log line. Nothing else will ever say this happened — the drain
    // returned `Ok` and the job rescheduled normally — so the line itself is
    // part of the contract. It is a `WARN` and carries **no** `alert`: this
    // event is retried in five seconds, and alerting on every pass is what
    // turned one poisoned event into an unbounded page storm.
    let captured = logs.text();
    assert!(
        !captured.contains("alert=true"),
        "a fan-out failure with attempts left must not alert; captured:\n{captured}"
    );
    assert!(
        captured.contains(&blocked.id),
        "the warning must name the event that failed; captured:\n{captured}"
    );
    assert!(
        captured.contains(MERCHANT_A),
        "the warning must name the merchant whose event failed; captured:\n{captured}"
    );
    assert!(
        !captured.contains(SECRET),
        "no log line may carry a signing secret; captured:\n{captured}"
    );
}

/// A permanently unfannable event is abandoned after
/// `FANOUT_MAX_ATTEMPTS` passes, leaves the backlog, and alerts **once**.
///
/// # The failure this closes
///
/// Isolating a per-event failure (the test above) is not enough on its own.
/// `events::pending_page` orders by `seq`, so a `pending` event that can never
/// be fanned out is at the head of *every* subsequent page: it re-raises its
/// alert every five seconds and holds one of `FAN_OUT_PAGE`'s hundred slots
/// forever. A hundred of them stop the drain for every merchant, and an alert
/// that fires forever is one an operator mutes.
///
/// # What is asserted, and why each part is needed
///
/// Five passes over the *same* failing event — the same 65-character endpoint
/// id, the same real `endpoint_id_length` CHECK. Then:
///
/// * `fanout_attempts = 5` and `fanout_state = 'failed'`: the counter reached
///   the ceiling and the state moved;
/// * the event is **gone from `pending_page`**, which is what stops it
///   holding a slot and being retried;
/// * exactly **one** line in the whole five-pass capture carries
///   `alert=true`, and it is the transition. Four warnings preceded it. This
///   is the assertion the whole change exists for: without the counter the
///   same capture holds five alerts, and with a hundred such events it holds
///   five hundred, per pass, forever.
///
/// # Revert proof
///
/// Delete the increment (the `fanout_attempts + 1` in
/// `vpay_db::events::record_fanout_failure`) and this test fails on the very
/// first assertion — the count stays 0, the state stays `pending`, the event
/// is still in `pending_page` and no alert is ever raised. Removing only the
/// `CASE` that flips the state fails it on `fanout_state`.
#[tokio::test]
async fn a_permanently_unfannable_event_is_abandoned_after_five_passes_and_alerts_once() {
    let logs = CapturedLog::default();
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_ansi(false)
            .finish(),
    );

    let h = harness().await.expect("harness");

    // One past `endpoint_id_length` (migration 0022) — a real constraint
    // refusing a real insert, for the reason the test above gives.
    let endpoints = EndpointRegistry::from_pairs([(
        MERCHANT_A.to_owned(),
        vec![Endpoint {
            id: "p".repeat(65),
            url: format!("{}/webhooks", h.receiver_url),
            secrets: vec![SECRET.to_owned()],
        }],
    )]);

    let doomed = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_doomed")
        .await
        .expect("an event");

    let job = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    for pass in 1..=vpay_worker::FANOUT_MAX_ATTEMPTS {
        handle_fan_out(h.repositories.as_ref(), &endpoints, &job)
            .await
            .unwrap_or_else(|error| panic!("pass {pass} must not fail the job: {error}"));
    }

    assert_eq!(
        fanout_attempts(&h.pool, &doomed.id)
            .await
            .expect("fanout_attempts"),
        vpay_worker::FANOUT_MAX_ATTEMPTS,
        "five failed passes must count five attempts"
    );
    assert_eq!(
        fanout_state(&h.pool, &doomed.id).await.expect("state"),
        "failed",
        "the fifth failure must abandon the event"
    );
    assert!(
        h.repositories
            .for_event(&doomed.id)
            .await
            .expect("deliveries")
            .is_empty(),
        "every pass rolled back whole, so there is no half-written delivery"
    );

    // Out of the backlog — the property that stops it holding a page slot.
    let backlog = h.repositories.pending_page(100).await.expect("the backlog");
    assert!(
        !backlog.iter().any(|event| event.id == doomed.id),
        "an abandoned event must leave pending_page, or it heads every page forever"
    );

    // And a sixth pass is silent: it does not see the event at all.
    let before = logs.text().len();
    handle_fan_out(h.repositories.as_ref(), &endpoints, &job)
        .await
        .expect("a pass over an empty backlog");
    assert_eq!(
        logs.text().len(),
        before,
        "a pass after the abandonment must say nothing about the event"
    );

    let captured = logs.text();
    assert_eq!(
        captured.matches("alert=true").count(),
        1,
        "exactly one alert for the whole life of a poisoned event; captured:\n{captured}"
    );
    assert!(
        captured.contains("has been abandoned"),
        "the alert must say the event was abandoned; captured:\n{captured}"
    );
    assert!(
        captured.contains(&doomed.id),
        "the alert must name the event; captured:\n{captured}"
    );
    // The four that preceded it were warnings, and they are the early signal
    // an operator sees before the alert.
    assert_eq!(
        captured
            .matches("it stays pending and the rest of the page continues")
            .count(),
        4,
        "four warnings then one alert; captured:\n{captured}"
    );
    assert!(
        !captured.contains(SECRET),
        "no log line may carry a signing secret; captured:\n{captured}"
    );
}

/// `events.fanout_attempts` for one event — migration 0024's counter.
///
/// Read with SQL rather than through `EventRow`, which deliberately does not
/// carry the column: no reader of an event branches on it, and the writer
/// gets the new value back from its own `RETURNING`.
async fn fanout_attempts(pool: &PgPool, event_id: &str) -> anyhow::Result<i32> {
    let attempts: i32 = sqlx::query_scalar("SELECT fanout_attempts FROM events WHERE id = $1")
        .bind(event_id)
        .fetch_one(pool)
        .await
        .context("reading events.fanout_attempts")?;
    Ok(attempts)
}

/// The worker's `tracing` output, captured for one test.
///
/// `set_default` rather than `set_global_default`: the guard is thread-local
/// and `#[tokio::test]` runs the body on a current-thread runtime, so the
/// handler being awaited emits on this thread — and no other test in this
/// binary is affected however it is run.
#[derive(Clone, Default)]
struct CapturedLog(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl CapturedLog {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().expect("the capture buffer is not poisoned"))
            .into_owned()
    }
}

impl std::io::Write for CapturedLog {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("the capture buffer is not poisoned")
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLog {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

// --------------------------------------------- the delivery backstop ------

/// A delivery whose `deliver_webhook` job was deleted is found by
/// `scan_deliveries` and delivered — and one whose job still exists is left
/// alone.
///
/// # What this covers that the queue does not
///
/// The fan-out enqueues a delivery's job in the transaction that creates the
/// row, so the two cannot disagree at birth. They can afterwards: an operator
/// **deleting** a stuck row, or a `jobs` truncation during an incident.
/// Before migration 0023 such a delivery was owed an attempt that nothing
/// would ever make, `pending_due` existed with no caller, and the merchant was
/// never told about the payment behind it.
///
/// A **dead-lettered** job is deliberately not in that list, and never was
/// recovered by this scan: parking keeps the `dedupe_key`, so the re-enqueue
/// is a no-op. `a_dead_lettered_delivery_job_is_not_resurrected_by_the_scan`
/// is the case that pins that, and this one's `DELETE` is what the scan
/// actually covers.
///
/// The second delivery is not decoration — it is what stops this passing for
/// the wrong reason. A scan that simply re-enqueued everything `pending`
/// would satisfy the first half and would also drag every rung of the retry
/// ladder back to now.
///
/// # Revert proof
///
/// Two of them. Delete the `JobKind::ScanDeliveries` seed from
/// `run_loop::seed_singletons` and `worker_recovery`'s
/// `the_housekeeping_jobs_are_seeded_once_and_reschedule_themselves` fails on
/// three rows where four are expected. Drop the never-attempted arm from
/// `pending_due` and this test fails: the stranded delivery is never
/// re-enqueued and never reaches the receiver.
#[tokio::test]
async fn the_backstop_re_enqueues_a_delivery_whose_job_vanished() {
    let h = harness().await.expect("harness");
    let lease = vpay_worker::RecoveryPolicy::default().lease;

    let stranded_event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_stranded")
        .await
        .expect("an event");
    let attended_event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_attended")
        .await
        .expect("an event");

    let fanout = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &h.endpoints, &fanout)
        .await
        .expect("fan-out");

    let stranded = h
        .repositories
        .for_event(&stranded_event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery");
    let attended = h
        .repositories
        .for_event(&attended_event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery");

    // Operator error, or a truncated `jobs` table: the delivery survives and
    // its job does not. Deleted directly, because that is exactly what leaves
    // the state this scan exists for — and deliberately **not** dead-lettered,
    // which leaves a different state the scan cannot fix (see the next test).
    sqlx::query("DELETE FROM jobs WHERE dedupe_key = $1")
        .bind(webhook_dedupe_key(stranded.id))
        .execute(&h.pool)
        .await
        .expect("deleting the delivery's job");
    // And it has been sitting there longer than a claim could legitimately be
    // outstanding, which is what tells the scan the job is gone rather than
    // merely unclaimed.
    sqlx::query(
        "UPDATE webhook_deliveries SET created_at = now() - interval '1 hour' WHERE id = $1",
    )
    .bind(stranded.id)
    .execute(&h.pool)
    .await
    .expect("ageing the stranded delivery");

    let scan = claim_scan_deliveries_job(h.repositories.as_ref(), &h.pool)
        .await
        .expect("the backstop job");
    let outcome = vpay_worker::handle_scan_deliveries(h.repositories.as_ref(), lease, &scan)
        .await
        .expect("the backstop ran");
    assert!(
        matches!(outcome, Outcome::RescheduleAfter(_)),
        "the backstop reschedules itself rather than finishing: {outcome:?}"
    );

    let jobs = jobs_of_kind(&h.pool, "deliver_webhook")
        .await
        .expect("jobs");
    assert!(
        jobs.contains(&webhook_dedupe_key(stranded.id)),
        "the stranded delivery must get its job back: {jobs:?}"
    );
    assert_eq!(
        jobs.iter()
            .filter(|key| **key == webhook_dedupe_key(attended.id))
            .count(),
        1,
        "the attended delivery must keep exactly one job — every insert is ON CONFLICT DO \
         NOTHING, so the backstop never produces a second: {jobs:?}"
    );

    // The recovered delivery really is delivered.
    let job = claim_delivery_job(&h.pool, stranded.id)
        .await
        .expect("the re-enqueued delivery job");
    let outcome = handle_deliver(
        h.repositories.as_ref(),
        delivery_egress(),
        &h.endpoints,
        &job,
    )
    .await
    .expect("the delivery handler ran");
    assert!(matches!(outcome, Outcome::Done), "{outcome:?}");

    let row = h
        .repositories
        .get(stranded.id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(row.state, "succeeded");
    let delivered_ids: Vec<Option<String>> = journal(&h.receiver_url)
        .await
        .expect("journal")
        .iter()
        .map(|post| post.header("vpay-event-id").map(str::to_owned))
        .collect();
    assert_eq!(
        delivered_ids,
        vec![Some(stranded_event.id.clone())],
        "exactly the recovered event reached the receiver"
    );
}

/// A delivery whose job was **dead-lettered** is *not* resurrected by the
/// scan — and the scan says so.
///
/// # Why this is the behaviour and not a bug
///
/// `vpay_db::jobs::dead_letter` parks a job at `run_at = 'infinity'` and keeps
/// its `dedupe_key`. That is what the backstop's
/// `INSERT … ON CONFLICT (dedupe_key) DO NOTHING` collides with, so the pass
/// is a no-op for exactly these rows. Deliberate: a `deliver_webhook` job is
/// parked for a `Poisoned` reason — an event that will not render, a body
/// whose digest no longer matches what was signed — and none of them is fixed
/// by trying again. A scan that un-parked it would re-run the same failure
/// every ten minutes forever, which is the hot loop `vpay_db::jobs`' own
/// module comment refuses.
///
/// The documentation used to claim the opposite ("a job an operator deleted,
/// one that was dead-lettered…"), in `webhooks.rs`, `jobs.rs`, migration
/// `0023`, `docs/status.md`, `docs/flows/webhooks.md` and the test above's own
/// comment. This test is what stops that claim coming back: it fails the
/// moment the scan starts resurrecting a parked job.
///
/// # What is asserted
///
/// After a pass over an aged, `pending` delivery whose job is parked:
///
/// * the job is **still** at `'infinity'` — nothing un-parked it;
/// * the delivery is **still** `pending`, and nothing was delivered;
/// * one `WARN` names it, so the state has an observer other than an operator
///   running `SELECT * FROM jobs WHERE run_at = 'infinity'` by hand. That line
///   is the whole mitigation, so it is asserted rather than assumed.
#[tokio::test]
async fn a_dead_lettered_delivery_job_is_not_resurrected_by_the_scan() {
    let logs = CapturedLog::default();
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_ansi(false)
            .finish(),
    );

    let h = harness().await.expect("harness");
    let lease = vpay_worker::RecoveryPolicy::default().lease;

    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_parked")
        .await
        .expect("an event");
    let fanout = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &h.endpoints, &fanout)
        .await
        .expect("fan-out");
    let delivery = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery");

    // Parked through the shipping write, not by a hand-rolled UPDATE: what is
    // being tested is the interaction between `dead_letter` and the scan's
    // enqueue, so a test that wrote `run_at = 'infinity'` itself could keep
    // passing after `dead_letter` changed.
    let job = claim_delivery_job(&h.pool, delivery.id)
        .await
        .expect("the delivery job");
    assert!(
        h.repositories
            .dead_letter(job.id, WORKER, "event will not render")
            .await
            .expect("parking the delivery job"),
        "the worker holding the lease must be able to park it"
    );
    // Older than any legitimate claim, so `pending_due` returns it — the scan
    // has to *see* the row for "it does not recover it" to mean anything.
    sqlx::query(
        "UPDATE webhook_deliveries SET created_at = now() - interval '1 hour' WHERE id = $1",
    )
    .bind(delivery.id)
    .execute(&h.pool)
    .await
    .expect("ageing the delivery");
    assert!(
        h.repositories
            .pending_due(lease, 100)
            .await
            .expect("pending_due")
            .iter()
            .any(|row| row.id == delivery.id),
        "the scan must be able to see the row, or this test proves nothing"
    );

    let scan = claim_scan_deliveries_job(h.repositories.as_ref(), &h.pool)
        .await
        .expect("the backstop job");
    let outcome = vpay_worker::handle_scan_deliveries(h.repositories.as_ref(), lease, &scan)
        .await
        .expect("the backstop ran");
    assert!(
        matches!(outcome, Outcome::RescheduleAfter(_)),
        "the backstop reschedules itself: {outcome:?}"
    );

    // The row is untouched: still parked, still owed an attempt nothing will
    // make.
    let parked: bool = sqlx::query_scalar(
        "SELECT run_at = 'infinity'::TIMESTAMPTZ FROM jobs WHERE dedupe_key = $1",
    )
    .bind(webhook_dedupe_key(delivery.id))
    .fetch_one(&h.pool)
    .await
    .expect("the parked job is still there");
    assert!(
        parked,
        "the backstop must not un-park a dead-lettered delivery job"
    );
    assert_eq!(
        h.repositories
            .get(delivery.id)
            .await
            .expect("the delivery row")
            .expect("it still exists")
            .state,
        "pending",
        "the delivery stays pending; nothing about it was resolved"
    );
    assert!(
        journal(&h.receiver_url).await.expect("journal").is_empty(),
        "nothing may reach the receiver — the job that would have sent it is parked"
    );

    // The one thing the scan *does* do about it.
    let captured = logs.text();
    assert!(
        captured.contains("dead-lettered (parked) delivery job"),
        "the scan must name a pending delivery whose job is parked; captured:\n{captured}"
    );
    assert!(
        captured.contains(&webhook_dedupe_key(delivery.id)),
        "the warning must name the delivery; captured:\n{captured}"
    );
}

/// Seeds and claims the `scan_deliveries` singleton, exactly as
/// `run_loop::seed_singletons` seeds it.
async fn claim_scan_deliveries_job(
    repositories: &dyn Repositories,
    pool: &PgPool,
) -> anyhow::Result<JobRow> {
    repositories
        .transaction(|tx| {
            Box::pin(async move {
                tx.enqueue_in_tx(
                    "scan_deliveries",
                    vpay_worker::jobs::SCAN_DELIVERIES_DEDUPE_KEY,
                    &json!({}),
                    Duration::ZERO,
                )
                .await?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(()))
            })
        })
        .await?;

    let row: JobRow = sqlx::query_as(
        "UPDATE jobs SET locked_at = now(), locked_by = $1, attempts = attempts + 1 \
         WHERE dedupe_key = $2 \
         RETURNING id, kind, dedupe_key, payload, run_at, attempts, locked_by, last_error",
    )
    .bind(WORKER)
    .bind(vpay_worker::jobs::SCAN_DELIVERIES_DEDUPE_KEY)
    .fetch_one(pool)
    .await
    .context("the scan_deliveries job is claimable")?;
    Ok(row)
}

// ------------------------------------------------ through the real loop ---

/// The shipping `run_loop` takes an event from the backlog all the way to a
/// POST at a merchant's receiver, with nothing driving it by hand.
///
/// # Why this test exists at all
///
/// Every other case in this file calls `handle_fan_out` / `handle_deliver`
/// directly, which proves the handlers and nothing about the process. A
/// `run_loop` that stopped seeding `fanout:events`, or a `dispatch` arm that
/// stopped routing `deliver_webhook`, would leave all of them green and every
/// merchant unnotified — which is precisely the shape of failure this
/// repository exists to refuse. So this one starts the same function
/// `vpay-worker-bin`'s `main` calls, with a real `EndpointRegistry` pointed at
/// the WireMock receiver, and asserts on the receiver's own journal.
///
/// # What it deliberately does not include
///
/// The `confirm → settle` prefix. The event here is written with
/// `vpay_db::events::insert_in_tx` — the exact call `vpay_db::settlement`
/// makes inside the settlement transaction — rather than produced by a real
/// rail settlement, which would need this file to stand up a payment API, an
/// MTN WireMock and an adapter to prove a seam `worker_e2e.rs` already proves
/// (`wait_for_fanout`, on a real confirm) and that `cargo xtask demo`'s step 7 proves
/// end to end through the shipping binaries. What is unproven anywhere else,
/// and is proven here, is everything from the backlog onwards.
///
/// # Bounded, and it fails rather than hanging
///
/// The wait is a deadline over the receiver's journal, and running out of it
/// is an assertion failure that names the state it saw. The loop is then shut
/// down through its own signal, so the drain path this test rides is the one
/// a `SIGTERM` takes.
#[tokio::test(flavor = "multi_thread")]
async fn the_real_run_loop_delivers_a_backlog_event_to_the_receiver() {
    /// A ceiling, not an expectation: the drain is seeded at `run_at = now()`
    /// and the delivery job is enqueued in the transaction that creates the
    /// row, so a healthy loop finishes this in well under a second. The
    /// margin is for container scheduling.
    const DELIVERY_TIMEOUT: Duration = Duration::from_secs(30);

    let h = harness().await.expect("harness");
    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_through_the_loop")
        .await
        .expect("an event settlement would have written");

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let repositories = Arc::clone(&h.repositories);
    let endpoints = std::sync::Arc::new(h.endpoints.clone());
    let loop_handle = tokio::spawn(async move {
        vpay_worker::run_loop(
            repositories,
            // No rails: nothing in this test confirms a charge, and a
            // `poll_charge` job never exists. The webhook path reads neither.
            std::sync::Arc::new(vpay_worker::Adapters::new()),
            std::sync::Arc::new(vpay_worker::RailConfigs::new()),
            vpay_worker::RecoveryPolicy::default(),
            endpoints,
            delivery_egress(),
            std::sync::Arc::new(vpay_worker::CallbackPlan::none()),
            1,
            Duration::from_secs(5),
            "webhooks-run-loop".to_owned(),
            async move {
                // A dropped sender is also a shutdown: if this test panics
                // before signalling, the loop still stops rather than the
                // task outliving the run.
                let _ = shutdown_rx.await;
            },
        )
        .await
    });

    let deadline = std::time::Instant::now() + DELIVERY_TIMEOUT;
    let delivered = loop {
        let posts = journal(&h.receiver_url).await.expect("the journal reads");
        if let Some(post) = posts.into_iter().next_back() {
            break post;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the shipping run_loop did not deliver event {} within {DELIVERY_TIMEOUT:?}. The \
             usual causes are that `seed_singletons` no longer seeds `fanout:events`, or that \
             `handlers::dispatch` no longer routes `deliver_webhook`. The event's fan-out \
             state was {:?}.",
            event.id,
            fanout_state(&h.pool, &event.id).await,
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    };

    let _ = shutdown_tx.send(());
    let report = loop_handle.await.expect("the loop task did not panic");
    assert!(
        report.claimed > 0,
        "the loop claimed nothing, so whatever delivered was not it: {report:?}"
    );

    assert_eq!(
        delivered.header("vpay-event-id"),
        Some(event.id.as_str()),
        "the receiver got the event the backlog held"
    );
    let signature = delivered
        .header("vpay-signature")
        .expect("the loop's delivery carried a Vpay-Signature");
    let verified = vpay_sdk::webhooks::verify(&delivered.body, signature, SECRET, TOLERANCE)
        .expect("the bytes the shipping loop sent verify with the shipping SDK");
    assert_eq!(verified.id, event.id);

    // And the durable record agrees with the receiver.
    let delivery = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("the loop's fan-out created a delivery");
    assert_eq!(delivery.state, "succeeded");
    assert_eq!(delivery.status_code, Some(200));
    assert_eq!(
        fanout_state(&h.pool, &event.id).await.expect("state"),
        "done"
    );
}

// -------------------------------------- the branch that sends nothing -----

/// An endpoint configuration no longer describes is a recorded failed
/// attempt — with **no** `payload_sha256`, because nothing was rendered or
/// signed.
///
/// # Why the digest is the assertion
///
/// `webhook_deliveries.payload_sha256` means "the digest of the exact bytes
/// signed by the first attempt that **rendered and signed a body**" —
/// migration 0024's corrected `COMMENT`; 0022's said "the first attempt",
/// which this very branch makes untrue — and the delivery handler compares
/// every later attempt's re-rendered body against it, treating a difference
/// as `Poisoned`. Stamping it on an attempt that produced no signed body
/// makes the column say something untrue about a delivery that has still
/// never been signed, and silently converts the first *real* attempt's
/// mismatch check from "did the renderer change?" into a comparison against
/// a body that never existed.
///
/// Note what this is **not**: a transport failure passes `Some`, because
/// those bytes were rendered and signed before the socket was ever opened.
/// Only "nothing to sign with" stores nothing.
///
/// # Revert proof
///
/// Pass `Some(&sha)` instead of `None` at the "endpoint is not configured"
/// branch in `handle_deliver` and this test fails on the digest.
#[tokio::test]
async fn a_delivery_with_no_configured_endpoint_records_a_failure_and_no_digest() {
    let h = harness().await.expect("harness");
    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, "pi_unconfigured")
        .await
        .expect("an event");

    // Fanned out while the endpoint is configured, so the delivery row is a
    // real one; then the registry stops describing it, which is what a
    // rollout that briefly serves an older configuration looks like.
    let fanout = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &h.endpoints, &fanout)
        .await
        .expect("fan-out");
    let delivery = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery");

    let forgotten = EndpointRegistry::from_pairs(std::iter::empty::<(String, Vec<Endpoint>)>());
    let job = claim_delivery_job(&h.pool, delivery.id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &forgotten, &job)
        .await
        .expect("the delivery handler ran");
    assert!(
        matches!(outcome, Outcome::RescheduleAfter(delay) if delay == delivery_delay(0)
            .expect("the first rung")),
        "an unconfigured endpoint is an ordinary failed attempt on the ladder, not an \
         exhaustion and not an error: {outcome:?}"
    );

    let row = h
        .repositories
        .get(delivery.id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(row.attempt, 1, "the attempt is recorded");
    assert_eq!(row.state, "pending", "and another one is still owed");
    assert_eq!(
        row.status_code, None,
        "no request was made, so there is no status to have heard"
    );
    assert_eq!(
        row.payload_sha256, None,
        "nothing was sent, so there is no digest of sent bytes to record"
    );

    assert!(
        journal(&h.receiver_url)
            .await
            .expect("the journal reads")
            .is_empty(),
        "an unsigned webhook must never leave the process — a receiver may not act on one"
    );
}

// ------------------------------------------------------ the egress guard ---

/// A registry whose only endpoint is `url`, signed with [`SECRET`].
///
/// The endpoint URL is what the guard vets, so the cases below vary exactly
/// that and nothing else — same merchant, same id, same secret, same receiver
/// container.
fn registry_at(url: &str) -> EndpointRegistry {
    EndpointRegistry::from_pairs([(
        MERCHANT_A.to_owned(),
        vec![Endpoint {
            id: ENDPOINT_ID.to_owned(),
            url: url.to_owned(),
            secrets: vec![SECRET.to_owned()],
        }],
    )])
}

/// Fans out `object_id` and hands back the `deliver_webhook` job for its one
/// delivery, claimed — the state every case below starts from.
///
/// The singleton fan-out job's lease is released first, because these cases
/// run **two** passes in one test and `handle_fan_out` does not settle its own
/// row: in a running worker `run_loop` calls `jobs::reschedule` afterwards,
/// and a test that drives the handler directly has to do the equivalent or the
/// second `jobs::claim` finds a job that is still leased to the first pass.
async fn delivery_job_for(
    h: &Harness,
    endpoints: &EndpointRegistry,
    object_id: &str,
) -> (EventRow, DeliveryRow, JobRow) {
    let event = insert_event(h.repositories.as_ref(), MERCHANT_A, object_id)
        .await
        .expect("an event");
    sqlx::query("UPDATE jobs SET locked_at = NULL, locked_by = NULL WHERE dedupe_key = $1")
        .bind(FANOUT_DEDUPE_KEY)
        .execute(&h.pool)
        .await
        .expect("the singleton's lease is released, as the loop would");
    let fanout = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), endpoints, &fanout)
        .await
        .expect("fan-out");
    let delivery = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery");
    let job = claim_delivery_job(&h.pool, delivery.id)
        .await
        .expect("the delivery job");
    (event, delivery, job)
}

/// **The whole of lane B, against a real receiver: the same address, both
/// verdicts.**
///
/// The receiver container answers on `127.0.0.1:<mapped>`, which
/// `vpay_worker::ssrf` classifies as loopback — the same class the compose
/// stack's `wiremock-webhook` would be, and the same class
/// `169.254.169.254` and a Postgres service on `10/8` fall into. So one
/// harness proves both halves:
///
/// * under `EgressPolicy::DENY_PRIVATE` (what a deployment gets by default,
///   and the only thing livemode may have) the delivery is refused
///   **permanently** — `state = 'exhausted'` on the first attempt, no next
///   attempt, and no digest, because nothing was rendered into a signed body
///   that left the process;
/// * under `EgressPolicy::ALLOW_PRIVATE` (`webhooks.allow_private_targets`,
///   which `config/application-sandbox.yml` sets and livemode cannot) the
///   *same URL* is delivered and answered `200`.
///
/// # The decisive assertion is the receiver's own journal
///
/// A row saying `exhausted` proves what vpay wrote down, not what it sent. So
/// the refusal is checked against `GET /__admin/requests` — the merchant-side
/// view — and the journal must hold **exactly one** POST at the end of the
/// test: the allowed one. A guard that recorded a refusal and sent the
/// request anyway would leave two, and that is precisely the failure a
/// classifier bypass produces (see the revert proof in
/// `docs/plans/step8-notes/lane-b.md`).
#[tokio::test]
async fn a_delivery_to_a_private_address_is_refused_permanently_and_delivered_when_allowed() {
    let h = harness().await.expect("harness");
    let endpoints = registry_at(&format!("{}/webhooks", h.receiver_url));

    // --- refused -----------------------------------------------------------
    let (event, delivery, job) = delivery_job_for(&h, &endpoints, "pi_ssrf_refused").await;
    let outcome = handle_deliver(
        h.repositories.as_ref(),
        vpay_worker::EgressPolicy::DENY_PRIVATE,
        &endpoints,
        &job,
    )
    .await
    .expect("a refused target is not a job failure");
    assert!(
        matches!(outcome, Outcome::Done),
        "a refused target must end the job rather than reschedule it: {outcome:?}"
    );

    let row = h
        .repositories
        .get(delivery.id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(
        row.state, "exhausted",
        "a refused target is permanent — the ladder exists to outlast an outage, and this \
         is not one"
    );
    assert_eq!(
        row.attempt, 1,
        "refused on the first attempt, not the eighth"
    );
    assert_eq!(
        row.next_attempt_at, None,
        "a refused delivery must not claim a next attempt it will never make"
    );
    assert_eq!(
        row.status_code, None,
        "nothing answered, because nothing was asked"
    );
    assert_eq!(
        row.payload_sha256, None,
        "the guard runs before the body is signed, so there are no signed bytes to be the \
         digest of"
    );
    let excerpt = row
        .response_excerpt
        .clone()
        .expect("the refusal is recorded where an operator reads it");
    assert!(
        excerpt.starts_with("ssrf_blocked: "),
        "the reason a runbook greps for: {excerpt}"
    );
    assert!(
        excerpt.contains("loopback"),
        "the reason must name the class that fired: {excerpt}"
    );
    assert!(
        !excerpt.contains("127.0.0.1"),
        "the recorded reason must not answer `what is reachable from inside this \
         deployment?`: {excerpt}"
    );

    assert!(
        journal(&h.receiver_url)
            .await
            .expect("the journal reads")
            .is_empty(),
        "the receiver was POSTed to despite the refusal — the guard recorded a decision it \
         did not enforce"
    );

    // The job is finished, and re-running it changes nothing: `record_*`'s
    // `state = 'pending'` guard is what makes a second pass a no-op rather
    // than a second refusal.
    let again = handle_deliver(
        h.repositories.as_ref(),
        vpay_worker::EgressPolicy::DENY_PRIVATE,
        &endpoints,
        &job,
    )
    .await
    .expect("a second pass over a settled delivery is not an error");
    assert!(matches!(again, Outcome::Done));
    assert_eq!(
        h.repositories
            .get(delivery.id)
            .await
            .expect("the delivery row")
            .expect("it still exists")
            .attempt,
        1,
        "an exhausted delivery must not be re-attempted"
    );

    // --- allowed -----------------------------------------------------------
    let (allowed_event, allowed_delivery, allowed_job) =
        delivery_job_for(&h, &endpoints, "pi_ssrf_allowed").await;
    let outcome = handle_deliver(
        h.repositories.as_ref(),
        vpay_worker::EgressPolicy::ALLOW_PRIVATE,
        &endpoints,
        &allowed_job,
    )
    .await
    .expect("the delivery handler ran");
    assert!(
        matches!(outcome, Outcome::Done),
        "the same address, allowed, is an ordinary delivery: {outcome:?}"
    );

    let row = h
        .repositories
        .get(allowed_delivery.id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(row.state, "succeeded");
    assert_eq!(row.status_code, Some(200));
    assert_eq!(
        row.payload_sha256.as_deref(),
        Some(payload_sha256(&event_bytes(&allowed_event).expect("renders")).as_str()),
        "the delivered bytes are the signed bytes"
    );

    let recorded = journal(&h.receiver_url).await.expect("the journal reads");
    assert_eq!(
        recorded.len(),
        1,
        "exactly one POST reached the receiver: the allowed one. The refused delivery for \
         event `{}` must not appear, and the allowed one must",
        event.id
    );
    let sent = recorded.first().expect("one recorded POST");
    assert_eq!(sent.url, "/webhooks");
    assert_eq!(
        sent.header("vpay-event-id"),
        Some(allowed_event.id.as_str()),
        "and it is the allowed event, not the refused one"
    );
}

/// The guard classifies what the host **resolved to**, not what it was
/// written as.
///
/// This is the case a substring check on the URL cannot answer and the reason
/// `vpay_config::validate_webhook_url`'s four host markers are not SSRF
/// protection: `localhost` here is a *name*, and a merchant can just as
/// easily register a name of their own that has an `A` record for
/// `169.254.169.254`. The endpoint is the same receiver container as every
/// other test in this file, reached by a different spelling — so a refusal
/// here is the resolution step and nothing else.
///
/// The `.invalid` half is the other half of the same rule, and the one that
/// would be easy to get wrong: a host that does not resolve at all is a
/// **transient** failure that walks `delivery_delay`, because a resolver
/// outage must not cost a merchant their event on the first attempt.
#[tokio::test]
async fn a_host_that_resolves_to_a_private_address_is_refused_and_an_unresolvable_one_retries() {
    let h = harness().await.expect("harness");
    let port = h
        .receiver_url
        .rsplit(':')
        .next()
        .expect("the harness url carries a port")
        .to_owned();

    let by_name = registry_at(&format!("http://localhost:{port}/webhooks"));
    let (_, delivery, job) = delivery_job_for(&h, &by_name, "pi_ssrf_by_name").await;
    let outcome = handle_deliver(
        h.repositories.as_ref(),
        vpay_worker::EgressPolicy::DENY_PRIVATE,
        &by_name,
        &job,
    )
    .await
    .expect("a refused target is not a job failure");
    assert!(matches!(outcome, Outcome::Done), "{outcome:?}");

    let row = h
        .repositories
        .get(delivery.id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(
        row.state, "exhausted",
        "a name resolving to loopback is refused exactly as the literal is"
    );
    assert!(
        row.response_excerpt
            .as_deref()
            .is_some_and(
                |excerpt| excerpt.starts_with("ssrf_blocked: ") && excerpt.contains("loopback")
            ),
        "the class comes from the resolved address: {:?}",
        row.response_excerpt
    );
    assert!(
        journal(&h.receiver_url)
            .await
            .expect("the journal reads")
            .is_empty(),
        "the receiver answers on this address under both spellings; a POST here would mean \
         the name was never resolved before connecting"
    );

    // And a host that resolves to nothing is not the same thing at all.
    // `.invalid` is reserved by RFC 2606 and resolves nowhere.
    let unresolvable = registry_at("https://receiver.invalid/webhooks");
    let (_, transient, job) = delivery_job_for(&h, &unresolvable, "pi_ssrf_unresolvable").await;
    let outcome = handle_deliver(
        h.repositories.as_ref(),
        vpay_worker::EgressPolicy::DENY_PRIVATE,
        &unresolvable,
        &job,
    )
    .await
    .expect("an unresolvable host is not a job failure either");
    assert!(
        matches!(outcome, Outcome::RescheduleAfter(delay) if delay == delivery_delay(0)
            .expect("the first rung")),
        "a resolver failure must walk the ladder, not exhaust the delivery: {outcome:?}"
    );
    let row = h
        .repositories
        .get(transient.id)
        .await
        .expect("the delivery row")
        .expect("it still exists");
    assert_eq!(row.state, "pending", "another attempt is still owed");
    assert!(
        row.response_excerpt
            .as_deref()
            .is_some_and(|excerpt| excerpt.starts_with("delivery_target_unavailable: ")),
        "an unresolvable host is not recorded as a blocked one: {:?}",
        row.response_excerpt
    );
}

/// The number `vpay-server worker`'s boot guard enforces, measured against a
/// real pool instead of derived on paper (issue #63).
///
/// # What the guard is
///
/// `worker::boot` refuses a `--worker-concurrency` above
/// `vpay_db::MAX_CONNECTIONS / 2`, because `create_in_tx` on the `Existing`
/// branch holds **two** pooled connections at once: its own transaction's, and
/// the one CrateStack's `upsert_do_nothing_authorize.rs` takes to re-check the
/// update policy (docs/reference/vpay-db.md § CrateStack). That arithmetic was
/// written down in `docs/plans/exp18-notes/opus-review.md` §3 and never run.
/// This runs it.
///
/// # The three things it measures, and why each is here
///
/// 1. **The ceiling is what the code says it is.** `max_safe` is computed from
///    the exported constant, not typed in, so raising `MAX_CONNECTIONS`
///    without revisiting this case cannot leave a stale 5 behind.
/// 2. **At the ceiling, nothing queues.** `max_safe` transactions are opened
///    and held on a barrier — so every one of them really is holding a
///    connection — and then asked for their second *simultaneously*, while the
///    lease reaper, the crash-recovery path issue #63 names, runs its own
///    query against the same pool. All of it completes.
/// 3. **The failure it guards against is real, and this is its control.** With
///    all `MAX_CONNECTIONS` connections pinned, that same reaper call fails,
///    and fails by *timing out* rather than with some other error. Without
///    this half, step 2 passing would be equally consistent with a pool that
///    is not bounded at all.
///
/// # What it therefore says about the number, which is not what the issue said
///
/// The issue's arithmetic — at a concurrency of 10, ten fan-outs want twenty
/// of these ten connections — describes a state a worker cannot reach:
/// `fan_out_events` is a **singleton** job (`vpay_worker::jobs::FANOUT_DEDUPE_KEY`,
/// one row, claimed under a lease), so at most **one** fan-out is in flight
/// per process however high `--worker-concurrency` is set, and the second
/// connection is held for the width of the policy probe rather than the width
/// of the transaction. That is why step 2 passes with the reaper alongside.
///
/// `MAX_CONNECTIONS / 2` is therefore a *conservative* ceiling rather than a
/// measured cliff, and this case is what keeps that sentence honest: step 3
/// shows the cliff exists, step 2 shows the ceiling is on the safe side of it.
///
/// **How far on the safe side was measured, 2026-09-10**, with this same
/// shape run at several widths (the probe is in
/// `docs/plans/exp45-worker-pool-bound-notes/opus-review.md`, not in this
/// file):
///
/// ```text
/// simultaneous fan-outs   4       5       6       8       10
/// slowest second acquire  10 ms   7 ms    0.8 ms  1.8 ms  5.002 s (timeout)
/// lease reaper            ok      ok      ok      ok      timed out
/// ```
///
/// Nothing queues until **`MAX_CONNECTIONS`** transactions are open at once —
/// not `MAX_CONNECTIONS / 2` — because the second connection is released as
/// soon as the policy probe answers, so one free connection serves every
/// waiting probe in milliseconds. The measured cliff is therefore *higher*
/// than the guard's ceiling, which is the direction that makes the guard safe
/// to keep. Whether it should be tightened instead to `(MAX_CONNECTIONS - 2) / 2`,
/// reserving one connection each for the reaper and the gauge loop, was asked
/// and answered by the `n = 5` column: the reaper was served in 1.2 ms. Moving
/// either number is the maintainer's, in
/// `docs/plans/exp45-worker-pool-bound-notes/opus-review.md`.
///
/// # Why the transactions are driven here rather than through `handle_fan_out`
///
/// Because the singleton is exactly the point: `handle_fan_out` cannot be made
/// to run `max_safe` times at once through the queue, and a version of this
/// test that pretended otherwise would be measuring a state that does not
/// exist. What is driven instead is `create_in_tx` at the same seam
/// `fan_out_one` uses, in the same transaction shape, with the same
/// already-committed row underneath it.
#[tokio::test]
async fn the_boot_guards_maximum_concurrency_fits_the_pool_and_a_saturated_one_starves_the_reaper()
{
    /// The lease the reaper is asked to enforce. Long enough that it reaps
    /// nothing in this test: the answer under scrutiny is whether the query
    /// runs at all, not what it finds.
    const LEASE: Duration = Duration::from_secs(300);

    let h = harness().await.expect("harness");
    let pool_max = usize::try_from(vpay_db::MAX_CONNECTIONS).expect("MAX_CONNECTIONS fits a usize");
    let max_safe = pool_max / 2;
    assert!(
        max_safe > 0,
        "a pool of {pool_max} leaves no concurrency for the guard to allow"
    );

    // Every task needs its own event carrying an already-committed delivery
    // for the same endpoint: that committed row is what makes the second
    // `create_in_tx` take the `Existing` branch — the two-connection one —
    // rather than inserting.
    let url = format!("{}/webhooks", h.receiver_url);
    let mut event_ids = Vec::with_capacity(max_safe);
    for i in 0..max_safe {
        let event = insert_event(h.repositories.as_ref(), MERCHANT_A, &format!("pi_pool_{i}"))
            .await
            .expect("an event to fan out");
        let staged_id = event.id.clone();
        let staged_url = url.clone();
        h.repositories
            .transaction(|tx| {
                Box::pin(async move {
                    let created = tx
                        .create_in_tx(&staged_id, ENDPOINT_ID, &staged_url)
                        .await?;
                    assert!(
                        created.is_some(),
                        "the first creation must insert, or the re-run below is not on the \
                         Existing branch and this test measures nothing"
                    );
                    Ok::<_, anyhow::Error>(TxOutcome::Commit(()))
                })
            })
            .await
            .expect("the delivery this test re-creates");
        event_ids.push(event.id);
    }

    // ---- at the ceiling: `max_safe` fan-outs, simultaneously ----
    //
    // Two barriers rather than a sleep. `open` releases only once every task
    // holds a transaction, so the `create_in_tx` calls below really do ask for
    // their second connection at the same time rather than tidily one after
    // another; `finish` keeps those transactions open until the reaper's own
    // query has been answered.
    let open = Arc::new(tokio::sync::Barrier::new(max_safe + 1));
    let finish = Arc::new(tokio::sync::Barrier::new(max_safe + 1));
    let mut fan_outs = Vec::with_capacity(max_safe);
    for event_id in event_ids {
        let repositories = Arc::clone(&h.repositories);
        let open = Arc::clone(&open);
        let finish = Arc::clone(&finish);
        let url = url.clone();
        fan_outs.push(tokio::spawn(async move {
            repositories
                .transaction(|tx| {
                    Box::pin(async move {
                        open.wait().await;
                        let again = tx.create_in_tx(&event_id, ENDPOINT_ID, &url).await;
                        finish.wait().await;
                        // Abandoned rather than committed: the connections are
                        // the point, and a rollback leaves the fixture as the
                        // assertions below expect it.
                        Ok::<_, anyhow::Error>(TxOutcome::Abandon(again))
                    })
                })
                .await
                .map(TxOutcome::into_inner)
        }));
    }

    open.wait().await;
    let started = std::time::Instant::now();
    let reaped = h.repositories.reap_expired_leases(LEASE).await;
    let waited = started.elapsed();
    finish.wait().await;

    assert!(
        reaped.is_ok(),
        "at the guard's maximum concurrency the crash-recovery reaper must still get a \
         connection; it answered {reaped:?} after {waited:?}"
    );
    for fan_out in fan_outs {
        let created = fan_out
            .await
            .expect("a fan-out task must not panic")
            .expect("a fan-out transaction at the guard's maximum must not fail to open")
            .expect("a re-creation at the guard's maximum must not fail");
        assert!(
            created.is_none(),
            "a re-creation over a committed row is the Existing branch, which answers None"
        );
    }

    // ---- the control: a pool with nothing left ----
    //
    // `MAX_CONNECTIONS` transactions, all pinned. This is the state issue
    // #63's arithmetic fears, staged directly rather than through a
    // concurrency the queue cannot actually produce.
    let pinned = Arc::new(tokio::sync::Barrier::new(pool_max + 1));
    let release = Arc::new(tokio::sync::Barrier::new(pool_max + 1));
    let mut holders = Vec::with_capacity(pool_max);
    for _ in 0..pool_max {
        let repositories = Arc::clone(&h.repositories);
        let pinned = Arc::clone(&pinned);
        let release = Arc::clone(&release);
        holders.push(tokio::spawn(async move {
            repositories
                .transaction(|_tx| {
                    Box::pin(async move {
                        pinned.wait().await;
                        release.wait().await;
                        Ok::<_, anyhow::Error>(TxOutcome::Abandon(()))
                    })
                })
                .await
        }));
    }

    pinned.wait().await;
    let started = std::time::Instant::now();
    let starved = h.repositories.reap_expired_leases(LEASE).await;
    let waited = started.elapsed();
    release.wait().await;
    for holder in holders {
        holder
            .await
            .expect("a holding task must not panic")
            .expect("a pinned transaction must not fail");
    }

    let error = starved.expect_err(
        "with every pooled connection held, the reaper cannot run: if this is Ok, the pool is no \
         longer bounded by MAX_CONNECTIONS and the boot guard is guarding nothing",
    );
    assert!(
        error.to_string().contains("timed out"),
        "the failure must be the acquire timeout, not some other storage error: {error}"
    );
    assert!(
        waited >= Duration::from_secs(4),
        "the reaper must have waited out `pool.rs`'s ACQUIRE_TIMEOUT (5 s) before failing, which \
         is what makes this a starved pool rather than a refused query; it waited {waited:?}"
    );
}

// ------------------------------------------- an erasure under a live delivery

/// **A customer erased while one of its own events is mid-ladder is still
/// delivered** — and the body that arrives is the redacted one.
///
/// # The collision this pins, and why nothing else could see it
///
/// `vpay_db::customers::erase_in_tx` rewrites `events.data` for every
/// `customer.*` event of the erased object, which is the whole point of the
/// erasure: `events` is never pruned and it held the largest surviving copy
/// of the payer.
///
/// `webhook_deliveries.payload_sha256` (migration `0022`) is the digest the
/// **first signed attempt** recorded, and `refuse_a_re_rendered_body` compares
/// every later attempt's freshly-rendered bytes against it. The envelope is
/// re-rendered per attempt rather than stored, so that column is the only
/// thing standing between a merchant and two different bodies under one event
/// id.
///
/// Put the two together and a delivery that failed its first attempt — a
/// receiver having a bad day, which is the case the ladder exists for — is
/// **dead-lettered** the moment the payer is erased, with an operator-facing
/// message blaming "a renderer changed under a live delivery". The merchant
/// never learns the customer was deleted, and un-parking a dead letter is
/// manual (`docs/runbooks/webhook-delivery-failures.md`).
///
/// Every existing test in this file delivers on the first attempt, and every
/// test in `customers.rs` runs with no endpoints configured
/// (`support::no_webhook_endpoints`), so neither suite has a delivery in
/// flight when an erasure lands. This is the seam.
///
/// # What it asserts, in the order that makes each one mean something
///
/// 1. the first attempt fails against the flaky receiver and **records a
///    digest** — without that the guard has nothing to fire on and the rest
///    of this test is vacuous;
/// 2. the body that went out carried the payer's name, so the erasure below
///    is really changing the bytes;
/// 3. the erasure runs and anonymises the customer;
/// 4. the next attempt is `Outcome::Done` and **not** an error. Restoring the
///    `payload_sha256` clear in `redact_stored_copies` turns this line into
///    `JobError::Poisoned`, which is the mutation this case is for;
/// 5. the receiver's second body is the redacted object — the payer's name is
///    gone from the wire, not merely from the row.
#[tokio::test]
async fn an_erasure_mid_ladder_redelivers_the_redacted_body_instead_of_dead_lettering() {
    const PAYER: &str = "Ada Ngo Quibblewort";
    let h = harness().await.expect("harness");

    // A customer and its `customer.created`, written the way
    // `POST /v1/customers` writes them: one transaction, the event's `data`
    // the rendered object.
    let customer_id = "cus_midladder00000000000".to_owned();
    let event = h
        .repositories
        .transaction(|tx| {
            let customer_id = customer_id.clone();
            Box::pin(async move {
                let row = tx
                    .insert_customer_in_tx(&vpay_db::NewCustomer {
                        id: customer_id.clone(),
                        merchant_id: MERCHANT_A.to_owned(),
                        livemode: false,
                        name: Some(PAYER.to_owned()),
                        email: None,
                        phone: None,
                        address: vpay_db::CustomerAddress::default(),
                        metadata: json!({}),
                        created_at: OffsetDateTime::now_utc(),
                    })
                    .await?;
                let event = tx
                    .insert_in_tx(&NewEvent {
                        id: vpay_db::events::event_id(),
                        merchant_id: row.merchant_id.clone(),
                        livemode: row.livemode,
                        event_type: "customer.created".to_owned(),
                        object_id: row.id.clone(),
                        data: json!({
                            "id": row.id,
                            "object": "customer",
                            "name": row.name,
                            "email": null,
                            "phone": null,
                            "address": null,
                            "metadata": {},
                            "created": 1_753_401_600,
                            "livemode": false,
                        }),
                    })
                    .await?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(event))
            })
        })
        .await
        .expect("the customer and its event")
        .into_inner();

    let flaky = h.flaky_registry();
    let fanout = claim_fanout_job(h.repositories.as_ref())
        .await
        .expect("the fan-out job");
    handle_fan_out(h.repositories.as_ref(), &flaky, &fanout)
        .await
        .expect("fan-out");
    let delivery_id = h
        .repositories
        .for_event(&event.id)
        .await
        .expect("deliveries")
        .pop()
        .expect("one delivery")
        .id;

    // 1. One failed attempt against the flaky path, which is what records the
    //    digest. A delivery that never got that far has nothing to compare.
    let job = claim_delivery_job(&h.pool, delivery_id)
        .await
        .expect("the delivery job");
    let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &flaky, &job)
        .await
        .expect("the first attempt runs");
    assert!(
        matches!(outcome, Outcome::RescheduleAfter(_)),
        "the flaky receiver must leave this delivery owed another attempt: {outcome:?}"
    );
    let staged = h
        .repositories
        .get(delivery_id)
        .await
        .expect("the delivery row")
        .expect("it exists");
    let first_digest = staged
        .payload_sha256
        .clone()
        .expect("the first signed attempt records the digest the guard compares against");
    assert_eq!(staged.state, "pending", "still owed an attempt");

    // 2. And those bytes carried the payer. If they did not, the erasure
    //    below would change nothing and step 4 could not fail.
    let sent = journal(&h.receiver_url)
        .await
        .expect("the receiver's journal")
        .pop()
        .expect("the flaky path recorded the POST");
    let sent_body = String::from_utf8_lossy(&sent.body).into_owned();
    assert!(
        sent_body.contains(PAYER),
        "the first attempt must have carried the payer's name, or this test is not about an \
         erasure changing a body in flight: {sent_body}"
    );

    // 3. The erasure, exactly as `DELETE /v1/customers/{id}` runs it.
    let now = OffsetDateTime::now_utc();
    h.repositories
        .transaction(|tx| {
            let customer_id = customer_id.clone();
            Box::pin(async move {
                let row = tx
                    .lock_customer_for_update(MERCHANT_A, &customer_id)
                    .await?
                    .expect("the customer this test created");
                let redacted = row.redacted(now);
                let data = json!({
                    "id": redacted.id,
                    "object": "customer",
                    "name": redacted.name,
                    "email": redacted.email,
                    "phone": redacted.phone,
                    "address": null,
                    "metadata": {},
                    "created": 1_753_401_600,
                    "livemode": false,
                    "deleted": true,
                });
                tx.erase_customer_in_tx(&row, now, &vpay_db::events::event_id(), &data)
                    .await?;
                Ok::<_, anyhow::Error>(TxOutcome::Commit(()))
            })
        })
        .await
        .expect("the erasure");

    // The bytes really did move: the same event now renders to a different
    // digest, which is precisely what `refuse_a_re_rendered_body` refuses.
    let after = vpay_db::Events::get_by_id(h.repositories.as_ref(), MERCHANT_A, &event.id)
        .await
        .expect("the event row")
        .expect("the event survives its object");
    let redacted_digest = payload_sha256(&event_bytes(&after).expect("it renders"));
    assert_ne!(
        redacted_digest, first_digest,
        "the erasure must have rewritten this event's body, or nothing here is under test"
    );

    // 4. The rest of the ladder runs. Every remaining attempt must be
    //    `Ok(..)`; without the `payload_sha256` clear in
    //    `vpay_db::customers::redact_stored_copies` the very next one is
    //    `Err(JobError::Poisoned)` — "a renderer changed under a live
    //    delivery" — and the delivery is parked for a human.
    //
    //    The flaky mapping answers 500 three times and 200 thereafter, so
    //    two more failures and then the success; the loop is bounded rather
    //    than counted, because what is under test is that none of them is an
    //    error, not how many 500s the fixture has left.
    let mut attempts = 0;
    loop {
        attempts += 1;
        assert!(
            attempts <= 5,
            "the flaky receiver recovers within the ladder"
        );
        let job = claim_delivery_job(&h.pool, delivery_id)
            .await
            .expect("the delivery job");
        let outcome = handle_deliver(h.repositories.as_ref(), delivery_egress(), &flaky, &job)
            .await
            .expect(
                "an erasure vpay performed on purpose must not dead-letter the delivery that \
                 tells the merchant about it",
            );
        match outcome {
            Outcome::Done => break,
            Outcome::RescheduleAfter(_) => {
                h.repositories
                    .reschedule(job.id, WORKER, Duration::ZERO, Some("receiver refused"))
                    .await
                    .expect("the job reschedules");
            }
        }
    }

    // 5. And what arrived is the redacted object.
    let delivered = journal(&h.receiver_url)
        .await
        .expect("the receiver's journal")
        .pop()
        .expect("the second POST");
    let delivered_body = String::from_utf8_lossy(&delivered.body).into_owned();
    assert!(
        !delivered_body.contains(PAYER),
        "the redelivered body still names the payer vpay erased: {delivered_body}"
    );
    assert!(
        delivered_body.contains(vpay_db::REDACTED),
        "the redelivered body should carry the marker in place of the payer: {delivered_body}"
    );
    assert_eq!(
        h.repositories
            .get(delivery_id)
            .await
            .expect("the delivery row")
            .expect("it exists")
            .payload_sha256
            .as_deref(),
        Some(redacted_digest.as_str()),
        "the successful attempt re-stamps the digest with what it actually sent"
    );
}

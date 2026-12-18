//! `POST /v1/payment_intents/{id}/confirm` against a **rail**, end to end:
//! the real `vpay_api::router` on a real socket, over a real Postgres, with
//! the shipping `vpay-adapter-*` crates talking HTTP to a real WireMock
//! container per rail.
//!
//! `payment_intents.rs` covers the surface — validation, tenancy,
//! idempotency, paging — and stops where a rail begins. This file is the
//! other half, and it exists because Step 3 made a confirm able to
//! *succeed*: the four outcomes below are the whole of what a confirm can
//! now do, and each one is a different set of committed rows.
//!
//! | outcome | intent | charge | `provider_requests` |
//! |---|---|---|---|
//! | push accepted | `processing` | `submitted` | answered, no `error_kind` |
//! | redirect accepted | `requires_action` | `submitted` + `redirect_url` | answered, no `error_kind` |
//! | declined at submit | `requires_payment_method` + `last_payment_error` | `failed` + `failure_code` | answered, `charge_declined` |
//! | rail unreachable | unchanged | `submitting` | **un**answered |
//!
//! The last row is the one worth stating out loud: an attempt with no HTTP
//! status is the encoding for "we do not know what the rail did", and it is
//! what `docs/flows/crash-safety.md`'s recovery table reads. A confirm that
//! could not reach a rail must leave exactly the state a crash would.
//!
//! # No test doubles, and what that costs
//!
//! The rails are stubbed as WireMock **hosts in configuration** (ADR-0006):
//! the adapter builds its own HTTP client, resolves its own token, and sends
//! the same bytes it would send to MTN. Nothing here replaces the adapter,
//! the client, or the port. The stubs are the same
//! `backends/tests/conformance/wiremock/{mtn,orange}` directories
//! `compose.yml` bind-mounts and the conformance suite starts, referenced by
//! path rather than copied — a mapping fixed for one is fixed for all three.
//!
//! # Which stub answers, and why the reference is not fixed
//!
//! The conformance suite selects a stubbed response by *reference*, because
//! it constructs the `ChargeRef` itself. A confirm cannot: the
//! `provider_reference_id` is minted inside the handler
//! (`Uuid::new_v4()`, before the charge is committed), and a seam to fix it
//! from a test would be a code path that exists only outside production —
//! the thing `AGENTS.md`'s first rule forbids.
//!
//! It needs none. Both rails' mapping directories already carry a
//! reference-independent happy path, and those are the stubs that answer
//! every accepted confirm here:
//!
//! * MTN — `requesttopay.json`'s *"requestToPay accepted (202, empty body —
//!   the id is the caller's)"*, `priority: 10`, matching `POST
//!   /collection/v1_0/requesttopay` with no header matcher. The
//!   lower-priority mappings all pin a specific `X-Reference-Id`, so a
//!   server-generated one falls through to it.
//! * Orange — `webpayment.json`'s *"webpayment: accepted, with a pay_token
//!   derived from the order_id"*, `priority: 5`, matching the URL only and
//!   templating `pay_token`/`payment_url` from the request's own `order_id`.
//!   That is what lets [`redirect_confirm_commits_the_rails_material_before_it_answers`]
//!   assert the exact URL a random reference produces.
//!
//! Neither decline case needs a fixed reference, and they are two different
//! failures that were once conflated under one name:
//!
//! * [`credentials_the_rail_refuses_are_a_page_and_a_terminal_charge`] is
//!   driven by *credentials*, with the `bad-key` subscription key
//!   `token.json` answers `401` to — the same value the conformance suite's
//!   `Credentials::Rejected` uses, and the way this actually happens in
//!   production, on the day a key rotates. It never reaches `requestToPay`
//!   at all: it fails at the token call, and its taxonomy code is
//!   `provider_account_blocked`, whose documented handling is "page
//!   yourself".
//! * [`a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read`]
//!   is a real decline *at submit*, and it is steered by the one field of
//!   the outgoing rail request a merchant controls: the MSISDN. It confirms
//!   with `payment_method_data[mtn_momo][msisdn]=`[`UNKNOWN_PAYER_MSISDN`],
//!   which `requesttopay.json` matches on `$.payer.partyId` (`priority: 5`,
//!   under the reference-keyed stubs and over the catch-all 202) and
//!   answers `400 PAYER_NOT_FOUND` to — `invalid_payer` in the taxonomy.
//!
//! Both had to be here. Until the Step 3 review only the first existed, and
//! it was named as though it covered the second, so nothing in this
//! repository exercised an end-to-end confirm in which the *rail* declined
//! the payment itself.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde_json::Value;
use sqlx::PgPool;
use std::sync::Arc;
use testcontainers::{ContainerAsync, GenericImage};
use testcontainers_modules::postgres::Postgres as PostgresImage;
use vpay_config::{Config, CurrencyEntry, Deployment, HostEntry, ProviderHost};
use vpay_db::Repositories;
use vpay_sdk::{
    ConfirmPaymentIntentParams, CreatePaymentIntentParams, IntentStatus, PaymentMethodType,
    RequestOptions,
};

mod support;
use support::sealed::SealedHttp;

use support::{
    ensure_crypto_provider_installed, generate_key, merchant_client_with_publishable_keys,
    migrated_postgres, serve, serve_with_adapters,
};

/// The merchant every test acts as, and the tenant it acts for.
const CLIENT_A: &str = "acme-cameroon";
const MERCHANT_A: &str = "acme-cameroon-tenant";

const PUSH_RAIL: &str = "mtn_momo";
const REDIRECT_RAIL: &str = "orange_money";

/// XAF for both rails here, so the charge-vs-rail currency rule
/// (`vpay_api`'s `currencies_agree`) is satisfied by every test that is not
/// about it. [`a_rail_that_settles_in_another_currency_is_refused_before_any_charge`]
/// stands a rail up on EUR precisely to trip it.
const CURRENCY: &str = "xaf";
const AMOUNT: i64 = 5000;

/// A documentation MSISDN, not anyone's. Nothing stubs it specifically, so
/// it falls through to the catch-all 202 every accepted confirm here uses.
const MSISDN: &str = "237670000000";

/// The documentation MSISDN `wiremock/mtn/mappings/requesttopay.json` answers
/// `400 PAYER_NOT_FOUND` to, matched on the outgoing body's
/// `$.payer.partyId`.
///
/// The payer is the only part of a confirm's rail request a *merchant* can
/// choose — `provider_reference_id` is minted inside the handler — so it is
/// the only way to reach a rail's decline branch from the API without a test
/// seam in shipping code.
/// A syntactically real Cameroon mobile number (region `CM`, prefix `67`,
/// which `phonenumber` resolves to a valid `Mobile`) that the MTN WireMock
/// stub still treats as unregistered — see
/// `backends/tests/conformance/wiremock/mtn/mappings/requesttopay.json`'s
/// `"a payer the rail does not know"` mapping.
///
/// **Was `"237600000400"`** — a synthetic "documentation MSISDN" in the
/// `2376000000xx` block the wider conformance/demo-walk steering scheme
/// uses. That block predates real phone validation and is not a valid
/// number under any real Cameroon numbering plan (`phonenumber` answers
/// `is_valid() == false` for the whole `2376000000xx` family, hex letters or
/// not) — server-enforced real validation
/// (`vpay_api::v1::payer_fields::resolve_payer_fields`) now refuses it
/// *before* the rail is ever asked, which turned this test's expected `409`
/// (a rail decline) into a `400` (a format refusal) the day that validation
/// landed.
///
/// **This is not the only place the same block breaks.** `examples/merchant-
/// demo`'s step 4 and `backends/tests/conformance/wiremock/mtn/mappings/
/// demo-outcomes.json` / `requesttopay-scenario.json` steer MTN's settle /
/// decline / timeout scenarios by MSISDN through this same real confirm
/// path, using the same `2376000000xx` block (some entries with hex
/// letters, which do not even parse as a number at all). Those are left
/// exactly as they were: redesigning that whole steering scheme — new
/// real-shaped numbers, updated WireMock mappings in more than one file,
/// updated prose in several places, a re-walked `cargo xtask demo-walk` — is a
/// separate, deliberately deferred piece of work, not folded into this
/// one-number fix.
const UNKNOWN_PAYER_MSISDN: &str = "237670000400";

/// Where the merchant asks Orange to send the payer back.
const RETURN_URL: &str = "https://shop.example/order/1234/return";

/// The publishable key merchant A's registration carries, and therefore the
/// one every checkout session of theirs pins into the URLs vpay mints
/// (`?key=`). A session cannot be created for a tenant with none.
const PK_A: &str = "pk_test_acmecameroonsandbox01";

/// Where this deployment serves `frontends/apps/checkout`. Nothing here
/// fetches it: what is under test is the exact string vpay hands the *rail*,
/// which is built from this and never resolved by vpay itself.
const CHECKOUT_BASE: &str = "https://checkout.vpay.test";

/// A hosted session's two destinations, which the checkout page forwards a
/// payer to **after** it has read the outcome — not what the rail is told.
const SUCCESS_URL: &str = "https://shop.example/ok?sid={CHECKOUT_SESSION_ID}";
const CANCEL_URL: &str = "https://shop.example/cancel";

/// The subscription key `wiremock/mtn/mappings/token.json` answers `401` to.
const REJECTED_SUBSCRIPTION_KEY: &str = "bad-key";

/// A port nothing listens on. Connection refused is the same
/// `ProviderError::Transport` / `Category::Rail` answer an HTTP `503`
/// produces — the adapter's own 503 mapping is proven against a stub in
/// `backends/tests/conformance/tests/adapter_conformance.rs`
/// (`an_unavailable_rail_is_a_transport_error_never_a_decline`); what this
/// file proves is what the *confirm path* does with that category, which is
/// the same for both.
const UNREACHABLE_RAIL: &str = "http://127.0.0.1:1";

/// The `wiremock/{rail}` root the conformance suite and `compose.yml` both
/// use. Referenced across the workspace rather than copied: a stub fixed in
/// one place is fixed everywhere it is mounted.
fn mappings_dir(rail: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../conformance/wiremock")
        .join(rail)
}

// ------------------------------------------------------------------ harness

/// A running vpay server with both rails stubbed, its database, and the
/// merchant's credentials.
struct Harness {
    _postgres: ContainerAsync<PostgresImage>,
    _mtn: ContainerAsync<GenericImage>,
    _orange: ContainerAsync<GenericImage>,
    server: tokio::task::JoinHandle<()>,
    repositories: Arc<dyn Repositories>,
    /// The plain `sqlx` pool, for the fixtures that read or force schema
    /// state no repository method owns.
    pool: PgPool,
    base_url: String,
    /// Where each rail's stub is listening, for the second servers below.
    mtn_url: String,
    orange_url: String,
    /// The Orange stub's bare origin — `orange_url` minus the
    /// `/orange-money-webpay/{env}` prefix that is part of the *configured*
    /// base URL and not of the container. Two things need it and neither can
    /// derive it: the admin request journal, and the stub's hosted page,
    /// whose `payment_url` the rail templates with a fixed `localhost:8082`
    /// (the port `compose.yml` publishes) that no container-per-test run can
    /// honour.
    orange_origin: String,
    jwks_a: Value,
    server_pem: String,
}

impl Harness {
    fn a(&self) -> vpay_sdk::Client {
        self.client_for(&self.base_url)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    fn client_for(&self, base_url: &str) -> vpay_sdk::Client {
        vpay_sdk::Client::builder(base_url)
            .credentials(support::sealed::sdk_credentials(CLIENT_A))
            .server_keys(support::sealed::sdk_server_keys())
            .build()
            .expect("the SDK client builds from a base URL and a credential")
    }

    async fn shutdown(self) {
        self.server.abort();
    }
}

/// How a rail is configured for one server: where it is, what currency it
/// settles in, and whether its credentials are the ones the stub accepts.
///
/// A struct rather than four positional arguments because every test below
/// varies exactly one of them, and a test that silently varied two would be
/// proving something other than it claims.
#[derive(Debug, Clone)]
struct RailSetup {
    base_url: String,
    currency: String,
    subscription_key: String,
}

impl RailSetup {
    fn working(base_url: &str) -> Self {
        Self {
            base_url: base_url.to_owned(),
            currency: "XAF".to_owned(),
            subscription_key: "stub-subscription-key".to_owned(),
        }
    }
}

/// The configuration a server boots with: two rails, one merchant, one
/// currency, `livemode: false`.
///
/// Shaped exactly like `config/application.yml`'s — including the settings
/// and credentials keys `vpay_config`'s `REQUIRED_RAIL_KEYS` insists on, so
/// a configuration this suite accepts is one that would load from a file.
fn config_with(base_url: &str, jwks_a: Value, mtn: &RailSetup, orange: &RailSetup) -> Config {
    Config {
        deployment: Deployment {
            name: "confirm-rails".to_owned(),
            livemode: false,
            public_base_url: base_url.to_owned(),
            surfaces: None,
            legal_entity: None,
        },
        providers: vec![
            ProviderHost {
                code: PUSH_RAIL.to_owned(),
                enabled: true,
                host: HostEntry {
                    url: mtn.base_url.clone(),
                    label: "mtn-wiremock".to_owned(),
                },
                settings: BTreeMap::from([
                    ("target_environment".to_owned(), "sandbox".to_owned()),
                    (
                        "api_user".to_owned(),
                        "11111111-2222-3333-4444-555555555555".to_owned(),
                    ),
                ]),
                callback_url: None,
                currency: mtn.currency.clone(),
                credentials: BTreeMap::from([
                    ("subscription_key".to_owned(), mtn.subscription_key.clone()),
                    ("api_key".to_owned(), "stub-api-key".to_owned()),
                ]),
                display_name: None,
                callbacks: None,
            },
            ProviderHost {
                code: REDIRECT_RAIL.to_owned(),
                enabled: true,
                host: HostEntry {
                    url: orange.base_url.clone(),
                    label: "orange-wiremock".to_owned(),
                },
                settings: BTreeMap::from([
                    ("env".to_owned(), "dev".to_owned()),
                    ("lang".to_owned(), "en".to_owned()),
                ]),
                callback_url: None,
                currency: orange.currency.clone(),
                credentials: BTreeMap::from([
                    ("merchant_key".to_owned(), "stub-merchant-key".to_owned()),
                    ("client_id".to_owned(), "stub-client-id".to_owned()),
                    ("client_secret".to_owned(), "stub-client-secret".to_owned()),
                ]),
                display_name: None,
                callbacks: None,
            },
        ],
        currencies: vec![
            CurrencyEntry {
                code: "XAF".to_owned(),
                exponent: 0,
            },
            CurrencyEntry {
                code: "EUR".to_owned(),
                exponent: 2,
            },
        ],
        // With a publishable key and a checkout app, because a checkout
        // session cannot exist without either: every URL vpay mints for one
        // carries `?key=`, and the session's return page is built on
        // `checkout.public_base_url`. Neither changes anything for the
        // merchant-driven confirms in this file — they only make the
        // session-driven ones possible.
        merchant_clients: vec![merchant_client_with_publishable_keys(
            CLIENT_A,
            MERCHANT_A,
            jwks_a,
            &[PK_A],
        )],
        webhooks: vpay_config::WebhookPolicy::default(),
        checkout: vpay_config::CheckoutConfig {
            public_base_url: Some(CHECKOUT_BASE.to_owned()),
            ..Default::default()
        },
        dashboard: None,
        service_clients: Vec::new(),
        dashboard_client: None,
        staff_auth: None,
        privacy: Default::default(),
        routing: Default::default(),
        auth: Default::default(),
    }
}

/// The same deployment with the `checkout:` block deleted — an operator who
/// removed the key while sessions were still open.
///
/// A second builder rather than a parameter on [`config_with`], so every
/// other test in this file keeps reading as one call and the one case that
/// cares names what it removed.
fn config_without_checkout(
    base_url: &str,
    jwks_a: Value,
    mtn: &RailSetup,
    orange: &RailSetup,
) -> Config {
    Config {
        checkout: vpay_config::CheckoutConfig::default(),
        ..config_with(base_url, jwks_a, mtn, orange)
    }
}

/// Boots Postgres, both rail stubs, and a server wired to all three.
async fn harness() -> anyhow::Result<Harness> {
    ensure_crypto_provider_installed();

    let (postgres, repositories, pool) = migrated_postgres().await?;

    let mtn = vpay_testkit::containers::start_wiremock(&mappings_dir("mtn"))
        .await
        .context("the MTN stub container starts")?;
    let orange = vpay_testkit::containers::start_wiremock(&mappings_dir("orange"))
        .await
        .context("the Orange stub container starts")?;

    let mtn_url = format!(
        "http://127.0.0.1:{}",
        mtn.get_host_port_ipv4(8080)
            .await
            .context("the MTN stub's mapped port")?
    );
    // The `/orange-money-webpay/{env}` prefix is part of the configured base
    // URL (`docs/flows/adapter-orange-money.md`), exactly as
    // `config/application.yml` writes it.
    let orange_origin = format!(
        "http://127.0.0.1:{}",
        orange
            .get_host_port_ipv4(8080)
            .await
            .context("the Orange stub's mapped port")?
    );
    let orange_url = format!("{orange_origin}/orange-money-webpay/dev");

    let (server_pem, _server_jwks) = generate_key();
    let (_pem_a, jwks_a) = generate_key();

    let mtn_setup = RailSetup::working(&mtn_url);
    let orange_setup = RailSetup::working(&orange_url);
    let jwks_for_server = jwks_a.clone();
    let served = serve(&repositories, &server_pem, |base_url| {
        config_with(base_url, jwks_for_server, &mtn_setup, &orange_setup)
    })
    .await?;

    Ok(Harness {
        _postgres: postgres,
        _mtn: mtn,
        _orange: orange,
        server: served.server,
        repositories,
        pool,
        base_url: served.base_url,
        mtn_url,
        orange_url,
        orange_origin,
        jwks_a,
        server_pem,
    })
}

/// A payment intent for `rail`, in the currency both rails settle in.
fn create_params(rail: PaymentMethodType) -> CreatePaymentIntentParams {
    CreatePaymentIntentParams {
        amount: AMOUNT,
        currency: CURRENCY.to_owned(),
        payment_method_types: vec![rail],
        metadata: BTreeMap::new(),
        description: None,
        customer: None,
    }
}

/// The `ApiError` fields a test cares about.
fn api_error(error: vpay_sdk::Error) -> (u16, String, Option<String>, Option<String>) {
    match error {
        vpay_sdk::Error::Api {
            status,
            kind,
            code,
            param,
            ..
        } => (status, kind, code, param),
        other => panic!("expected a vpay API error envelope, got {other:?}"),
    }
}

/// The status and the *sentence*, for the cases where the sentence is the
/// thing under test.
///
/// A separate helper rather than a fifth element on [`api_error`]: only two
/// cases below care what the message says, and widening the tuple would make
/// every other call site carry a `_` for it.
fn api_error_message(error: vpay_sdk::Error) -> (u16, String) {
    match error {
        vpay_sdk::Error::Api {
            status, message, ..
        } => (status, message),
        other => panic!("expected a vpay API error envelope, got {other:?}"),
    }
}

/// The charge row a confirm left behind, in the columns these tests assert
/// on. Read straight from Postgres with its own statement, never through
/// `vpay_db::charges` and never from a response body: the whole question
/// this suite answers is what is *committed*, and a read that went through
/// the same repository as the write would prove only that the two agree.
#[derive(Debug, sqlx::FromRow)]
struct StoredCharge {
    id: String,
    state: String,
    provider_ref_extra: Option<Value>,
    redirect_url: Option<String>,
    return_url: Option<String>,
    failure_code: Option<String>,
    failure_raw: Option<String>,
    payer_ref: Option<String>,
    payer_ref_masked: Option<String>,
}

async fn stored_charge(pool: &PgPool, payment_intent_id: &str) -> anyhow::Result<StoredCharge> {
    sqlx::query_as::<_, StoredCharge>(
        "SELECT id, state::TEXT AS state, provider_ref_extra, redirect_url, return_url, \
         failure_code::TEXT AS failure_code, failure_raw, payer_ref, payer_ref_masked \
         FROM charges WHERE payment_intent_id = $1",
    )
    .bind(payment_intent_id)
    .fetch_one(pool)
    .await
    .context("reading the charge a confirm committed")
}

/// The single attempt recorded for a charge: its status, its `error_kind`,
/// and whether it was ever answered.
async fn stored_attempt(
    pool: &PgPool,
    charge_id: &str,
) -> anyhow::Result<(Option<i32>, Option<String>, bool)> {
    let row: (Option<i32>, Option<String>, Option<time::OffsetDateTime>) = sqlx::query_as(
        "SELECT status_code, error_kind, responded_at FROM provider_requests \
         WHERE charge_id = $1 ORDER BY id",
    )
    .bind(charge_id)
    .fetch_one(pool)
    .await
    .context("reading the provider_requests row a confirm wrote")?;
    Ok((row.0, row.1, row.2.is_some()))
}

/// How many seconds until the charge's `poll_charge` job is claimable —
/// negative once it already is.
///
/// Measured by **Postgres**, on the same statement that reads the row: the
/// value under test is `jobs.run_at`, which Postgres wrote from its own
/// `now()`, and a comparison against this host's clock would be a comparison
/// between two clocks. `docs/reference/vpay-worker.md` §"Both ages are
/// measured by one clock" is the same rule for the same reason, one crate
/// over.
///
/// The `dedupe_key` is spelled out rather than imported because that is
/// exactly the contract being checked: `vpay_api`'s `poll_dedupe_key`, the
/// callback route and `vpay_worker::jobs::poll_dedupe_key` must all produce
/// this one string, and a test that asked one of them would not notice if
/// they stopped agreeing.
async fn poll_job_due_in_seconds(pool: &PgPool, charge_id: &str) -> anyhow::Result<f64> {
    sqlx::query_scalar::<_, f64>(
        "SELECT EXTRACT(EPOCH FROM (run_at - now()))::DOUBLE PRECISION \
         FROM jobs WHERE kind = 'poll_charge' AND dedupe_key = $1",
    )
    .bind(format!("poll:{charge_id}"))
    .fetch_one(pool)
    .await
    .context("reading the run_at of the poll job the confirm enqueued")
}

/// The `last_payment_error_{code,message}` column pair a decline stamped on
/// the intent.
///
/// Read from Postgres rather than from the rendered object because the two
/// are different claims: the object could render a code it derived, and the
/// `lpe_paired` CHECK is about what is *stored*.
async fn stored_payment_error(
    pool: &PgPool,
    payment_intent_id: &str,
) -> anyhow::Result<(Option<String>, Option<String>)> {
    sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT last_payment_error_code::TEXT, last_payment_error_message \
         FROM payment_intents WHERE id = $1",
    )
    .bind(payment_intent_id)
    .fetch_one(pool)
    .await
    .context("reading the payment error a decline stamped on the intent")
}

/// Every `events` row about one payment intent, newest last.
///
/// Exists for the assertion in
/// [`a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read`]:
/// a decline at submit is a terminal transition, and since 2026-09-10
/// (issue #57) it emits exactly one `payment_intent.payment_failed`. The
/// *count* is the point — a second one would be a duplicate a merchant would
/// have to dedupe, and none at all is the bug this closed.
async fn event_types_for(pool: &PgPool, object_id: &str) -> anyhow::Result<Vec<String>> {
    sqlx::query_scalar::<_, String>("SELECT type FROM events WHERE object_id = $1 ORDER BY seq")
        .bind(object_id)
        .fetch_all(pool)
        .await
        .context("reading the events a decline did or did not write")
}

/// `payment_intents.updated_at` and the single event's `events.created_at`.
///
/// Both are written by `now()`, which in Postgres is
/// `transaction_timestamp()` — so comparing them is a question about
/// transactions, not about clocks. See the assertion that uses it.
async fn decline_timestamps(
    pool: &PgPool,
    intent_id: &str,
) -> anyhow::Result<(time::OffsetDateTime, time::OffsetDateTime)> {
    let updated_at: time::OffsetDateTime =
        sqlx::query_scalar("SELECT updated_at FROM payment_intents WHERE id = $1")
            .bind(intent_id)
            .fetch_one(pool)
            .await
            .context("reading the intent's updated_at")?;
    let created_at: time::OffsetDateTime =
        sqlx::query_scalar("SELECT created_at FROM events WHERE object_id = $1")
            .bind(intent_id)
            .fetch_one(pool)
            .await
            .context("reading the event's created_at")?;
    Ok((updated_at, created_at))
}

/// The `data` of the single `events` row about one object.
///
/// Errors rather than panics when there is not exactly one, so a caller's `?`
/// reports the count instead of a bare `unwrap` on an empty vector — and so
/// the "exactly one" claim is made by this helper as well as by the
/// assertion above it.
async fn event_data_for(pool: &PgPool, object_id: &str) -> anyhow::Result<serde_json::Value> {
    let rows: Vec<serde_json::Value> =
        sqlx::query_scalar("SELECT data FROM events WHERE object_id = $1 ORDER BY seq")
            .bind(object_id)
            .fetch_all(pool)
            .await
            .context("reading the event body a decline wrote")?;
    match rows.as_slice() {
        [one] => Ok(one.clone()),
        other => anyhow::bail!("expected exactly one event about {object_id}, found {other:?}"),
    }
}

async fn charge_count(pool: &PgPool, payment_intent_id: &str) -> anyhow::Result<i64> {
    sqlx::query_scalar::<_, i64>("SELECT count(*) FROM charges WHERE payment_intent_id = $1")
        .bind(payment_intent_id)
        .fetch_one(pool)
        .await
        .context("counting charges")
}

// ------------------------------------------------------------------ test 1

/// A push confirm the rail accepts: `200`, `processing`, and the three rows
/// that make it true.
///
/// This is the first test in this repository in which a payment intent
/// reaches `processing` — before Step 3 no confirm could return anything but
/// an error (`docs/flows/payment-lifecycle.md`'s Status section said so in
/// as many words). So it asserts the whole committed state and not just the
/// status: a `200` whose charge is still `submitting` would be a rendered
/// optimism, which is the failure mode `CLAUDE.md` names first.
#[tokio::test]
async fn a_push_confirm_the_rail_accepts_moves_the_intent_to_processing() -> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;
    assert_eq!(intent.status, IntentStatus::RequiresPaymentMethod);
    assert_eq!(
        intent.payment_method_details, None,
        "an intent with no charge has nothing to describe"
    );

    let confirmed = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            RequestOptions::new(),
        )
        .await
        .context("the MTN stub's catch-all 202 accepts any reference")?;

    assert_eq!(
        confirmed.status,
        IntentStatus::Processing,
        "a push rail's payer is prompted on their handset; there is nothing for a browser to do"
    );
    assert_eq!(
        confirmed.next_action, None,
        "next_action is redirect-only (docs/flows/payment-lifecycle.md)"
    );
    assert_eq!(confirmed.last_payment_error, None);

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(
        charge.state, "submitted",
        "the charge moved out of `submitting`: the rail has it"
    );
    assert_eq!(
        charge.redirect_url, None,
        "a push rail hands back no URL, and none may be invented"
    );

    // ADR-0029 D6: a rail code is that rail, pinned, exactly as before method
    // types existed. The router never saw this confirm, so it wrote no
    // decision; the charge still records the network, because `mtn_momo`
    // serves exactly one.
    assert_eq!(
        stored_rail_and_type(&harness.pool, &intent.id).await?,
        (PUSH_RAIL.to_owned(), Some("mtn_wallet".to_owned()))
    );
    assert!(
        stored_decision(&harness.pool, &intent.id).await?.is_none(),
        "a confirm by rail code is not routed, so it has no routing_decisions row"
    );
    // Migration 0054: the intent copies both, and `/v1` shows them — the
    // type because `mtn_momo` serves exactly one, the rail because it is the
    // charge's.
    assert_eq!(
        confirmed.payment_method_details,
        Some(vpay_sdk::PaymentMethodDetails {
            method_type: Some("mtn_wallet".to_owned()),
            rail: PUSH_RAIL.to_owned(),
        }),
        "a rail-code confirm on a rail serving one type names that type and the rail"
    );
    assert_the_intent_copies_its_charge(&harness.pool, &intent.id).await?;
    assert_eq!(
        charge.provider_ref_extra,
        Some(serde_json::json!({})),
        "MTN returns no key material; an empty document says the rail answered, where NULL \
         would be indistinguishable from a charge that was never submitted"
    );

    // **And the worker may ask the rail about it now.** The charge is
    // `submitted` and settleable the instant this response exists, so the
    // one thing that must not be true of its poll job is that it is
    // scheduled for later.
    //
    // This is the assertion that fails if `persist_submitted`'s
    // `pull_forward_in_tx` is deleted: `insert_charge` commits the job at
    // `now() + POLL_AFTER_CONFIRM_GRACE` (so that a worker cannot claim it
    // while this very confirm still holds the charge in `submitting`), and
    // the compare-and-swap above is what makes it runnable again. Without
    // that write a settled-in-milliseconds payment waits out the grace, and
    // a worker that claimed the job during the confirm waits out the whole
    // sixty-second recovery window — measured on 2026-09-16 at 56 s of dead
    // time per payment, against a real stack, from
    // `sdks/rust/tests/live_refunds.rs`.
    let due_in = poll_job_due_in_seconds(&harness.pool, &charge.id).await?;
    assert!(
        due_in <= 0.0,
        "the confirm is finished with this charge, so its poll job must be claimable now; \
         it is {due_in}s away"
    );

    let (status_code, error_kind, answered) = stored_attempt(&harness.pool, &charge.id).await?;
    assert!(
        answered,
        "the rail answered, so the attempt is answered — this is the row a recovery sweep uses \
         to tell `we heard back` from `we do not know`"
    );
    assert_eq!(
        status_code,
        Some(vpay_db::provider_requests::STATUS_CODE_NOT_CARRIED_BY_THE_PORT),
        "the port does not carry the rail's HTTP status, so the sentinel is recorded rather \
         than a plausible-looking 202"
    );
    assert_eq!(
        error_kind, None,
        "an accepted submit records no failure label"
    );

    // And the object is reproducible: a later GET says the same thing.
    let retrieved = client
        .payment_intents()
        .retrieve(&intent.id)
        .await
        .context("re-reading the confirmed intent")?;
    // `client_secret` is the one field that must differ, by design (Step
    // 5c's D2, `vpay_api::model::PaymentIntentWithSecret`): `confirm` is
    // deliberately `SecretRendering::Omit` (the merchant already holds the
    // credential from `create` and a browser never reaches this route), and
    // `retrieve` is `SecretRendering::Include`. Asserted explicitly, on both
    // sides, before the rest of the object is compared with the field
    // normalised out — a blanket `assert_eq!` here would either miss a
    // regression in the asymmetry itself or fail on the asymmetry every
    // time, and neither is what "reproducible" is supposed to mean.
    assert_eq!(
        confirmed.client_secret, None,
        "confirm must not repeat a credential the merchant already holds"
    );
    assert!(
        retrieved.client_secret.is_some(),
        "retrieve must render the credential a browser needs to confirm"
    );
    let mut retrieved_without_secret = retrieved.clone();
    retrieved_without_secret.client_secret = None;
    assert_eq!(
        retrieved_without_secret, confirmed,
        "the confirm's response and a later retrieve must be the same object apart from \
         client_secret"
    );

    harness.shutdown().await;
    Ok(())
}

/// The payer number as a payer types it: a `+`, the country code, and
/// separators. Digits chosen so that the first three and last two
/// (`237`/`67`) differ from the first four and last three (`2376`/`567`) a
/// different mask rule would keep, and so that no MTN stub keys on it — the
/// catch-all `202` answers.
const TYPED_MSISDN: &str = "+237 6 71 23 45 67";

/// Issue #79 decision 4, end to end: a push confirm writes
/// `charges.payer_ref_masked` — the first three and last two digits of the
/// **normalised** number — in the same row as the number, before the rail is
/// called.
///
/// Read from Postgres after the response, so the mask is what was committed.
/// The number is typed with a `+` and separators, so a mask taken from the
/// raw input (`+23••••67`, or a refusal) rather than from `payer_fields`'
/// normalised value fails here. Writing `None` again in `open_charge` — the
/// state this column was in from migration 0004 until 2026-11-17 — fails the
/// first assertion.
#[tokio::test]
async fn a_push_confirm_writes_the_payer_mask_from_the_normalised_number() -> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;
    let confirmed = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(TYPED_MSISDN),
            RequestOptions::new(),
        )
        .await
        .context("the MTN stub's catch-all 202 accepts this number")?;
    assert_eq!(confirmed.status, IntentStatus::Processing);

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(
        charge.payer_ref_masked.as_deref(),
        Some("+237••••67"),
        "the first three and last two digits of the normalised number, four bullets between"
    );
    assert_eq!(
        charge.payer_ref.as_deref(),
        Some("237671234567"),
        "the number the mask was taken from is the normalised one the rail was given"
    );
    assert_eq!(
        charge.payer_ref_masked,
        vpay_core::privacy::payer_msisdn_mask("237671234567"),
        "one mask function, so the confirm path and migration 0062's backfill agree"
    );

    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------------------------ test 2

/// A redirect confirm: `200`, `requires_action`, `next_action.redirect_to_url`
/// — and the charge row **already** holding the rail's `pay_token` and URL
/// when the response arrives.
///
/// This is the API half of `docs/flows/crash-safety.md`'s "the commit is the
/// gate on the redirect". The database is queried *after* the response has
/// been received and parsed, so a `redirect_url` found there cannot have
/// been written afterwards: the merchant could not have been handed a URL
/// before the row existed. Deleting the charge update makes this a `500`
/// with no `next_action` at all rather than a `200` with an uncommitted
/// URL — see `vpay_api`'s `submitted_response`.
///
/// The URL asserted is the one `webpayment.json` templates from the
/// `order_id` the *server* generated, which is also how this test knows the
/// reference actually reached the rail.
#[tokio::test]
async fn redirect_confirm_commits_the_rails_material_before_it_answers() -> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    let confirmed = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::orange_money(RETURN_URL),
            RequestOptions::new(),
        )
        .await
        .context("the Orange stub's 201 accepts any order_id")?;

    assert_eq!(confirmed.status, IntentStatus::RequiresAction);

    let (url, return_url) = match confirmed.next_action.clone() {
        Some(vpay_sdk::NextAction::RedirectToUrl { redirect_to_url }) => {
            (redirect_to_url.url, redirect_to_url.return_url)
        }
        other => panic!("a redirect rail must answer with a next_action, got {other:?}"),
    };
    assert_eq!(
        return_url.as_deref(),
        Some(RETURN_URL),
        "the return_url a merchant sent must come back on the action they act on"
    );

    // The proof, taken after the response was in hand.
    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(charge.state, "submitted");
    assert_eq!(
        charge.redirect_url.as_deref(),
        Some(url.as_str()),
        "the URL the merchant was given is the URL the database already held"
    );
    assert_eq!(
        charge.return_url.as_deref(),
        Some(RETURN_URL),
        "the merchant's return_url is a column, written before the rail was called"
    );
    // Issue #79: a redirect rail's payer authenticates with the rail and vpay
    // never learns the number, so there is nothing to mask — and the mask is
    // NULL rather than something derived from the URL or the token.
    assert_eq!(
        (
            charge.payer_ref.as_deref(),
            charge.payer_ref_masked.as_deref()
        ),
        (None, None),
        "a redirect rail has no payer number and therefore no payer mask"
    );
    let pay_token = charge
        .provider_ref_extra
        .as_ref()
        .and_then(|extra| extra.get("pay_token"))
        .and_then(Value::as_str)
        .expect("the rail's key material is committed with the URL, not after it");
    assert!(
        url.contains(pay_token),
        "the stub derives both from the order_id, so a URL that did not carry the committed \
         token would mean the two came from different calls: {url} / {pay_token}"
    );

    let (status_code, error_kind, answered) = stored_attempt(&harness.pool, &charge.id).await?;
    assert!(answered);
    assert_eq!(
        status_code,
        Some(vpay_db::provider_requests::STATUS_CODE_NOT_CARRIED_BY_THE_PORT)
    );
    assert_eq!(error_kind, None);

    // Reproducible: the same next_action comes back from a plain GET,
    // rendered from the charge row rather than remembered.
    let retrieved = client
        .payment_intents()
        .retrieve(&intent.id)
        .await
        .context("re-reading the intent in requires_action")?;
    // `client_secret` is the one field that must differ, by design (Step
    // 5c's D2, `vpay_api::model::PaymentIntentWithSecret`) — see the
    // matching comment in `a_push_confirm_the_rail_accepts_moves_the_intent_
    // to_processing` for why a blanket `assert_eq!` here is wrong now that
    // the SDK models the field at all.
    assert_eq!(
        confirmed.client_secret, None,
        "confirm must not repeat a credential the merchant already holds"
    );
    assert!(
        retrieved.client_secret.is_some(),
        "retrieve must render the credential a browser needs to confirm"
    );
    let mut retrieved_without_secret = retrieved.clone();
    retrieved_without_secret.client_secret = None;
    assert_eq!(
        retrieved_without_secret, confirmed,
        "a merchant who lost the confirm's response must be able to read the same action back \
         (apart from client_secret)"
    );

    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------------------- test 2(bis)

/// How many requests the Orange stub recorded matching a WireMock request
/// pattern.
///
/// The rail's own journal, over its admin API. It is the only witness for
/// what vpay *sent*: the confirm's response says where the payer should go
/// next, and the charge row says what was committed, but neither can tell a
/// `return_url` that reached Orange from one that was dropped on the way.
///
/// The count is dug out by hand for the same reason the conformance suite's
/// twin does it — the body is `{"count": N, …}`, one integer after one key —
/// and because a `serde_json` parse here would say "the shape changed" where
/// this says "the rail was told the wrong thing".
async fn orange_requests_matching(harness: &Harness, pattern: &str) -> anyhow::Result<usize> {
    stub_requests_matching(&harness.orange_origin, pattern).await
}

/// [`orange_requests_matching`] against any stub's origin: Notch Pay's, for
/// the method-type cases, which assert the channel vpay *sent*.
async fn stub_requests_matching(origin: &str, pattern: &str) -> anyhow::Result<usize> {
    let text = reqwest::Client::new()
        .post(format!("{origin}/__admin/requests/count"))
        .body(pattern.to_owned())
        .send()
        .await
        .context("the stub's admin API answers")?
        .text()
        .await
        .context("the count response is readable")?;
    let (_, after) = text
        .split_once("\"count\"")
        .with_context(|| format!("no count in the admin response: {text}"))?;
    let digits: String = after
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits
        .parse()
        .with_context(|| format!("count is not a number in: {text}"))
}

/// A direct `/v1` confirm sends the **merchant's** `return_url` to the rail.
///
/// This is browser-checkout's D4 closed at the rail end, end to end and
/// through the shipping code: the merchant's URL is validated by
/// `checked_return_url`, committed to `charges.return_url`, resolved by
/// `vpay_api::v1::return_trip` (no checkout session drives this charge, so
/// the merchant's own value is the answer), carried on
/// `vpay_provider::ChargeRef::return_url`, and sent by
/// `vpay-adapter-orange-money` as both `return_url` and `cancel_url`.
///
/// The conformance case asserts the same property one layer down, with a
/// `ChargeRef` it builds itself. This one is the layer that could not be
/// asserted there: that the value the *merchant* sent is the value that
/// reaches the rail, across the whole confirm path, with the reference and
/// the row it was committed under. Before 2026-09-04 every assertion in the
/// conformance suite and in this file passed while the rail was being told a
/// deployment-wide URL out of `settings.return_url`.
///
/// `cancel_url` gets the same value on purpose — vpay cannot yet tell "paid"
/// from "gave up" on the way back, and the outcome comes from the
/// authenticated status query.
#[tokio::test]
async fn a_direct_confirm_sends_the_merchants_return_url_to_the_rail() -> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::orange_money(RETURN_URL),
            RequestOptions::new(),
        )
        .await
        .context("the Orange stub accepts the submit")?;

    // Pinned to the reference the server minted, so this cannot be satisfied
    // by some other request in the journal.
    let charge = stored_charge(&harness.pool, &intent.id).await?;
    let reference: String = sqlx::query_scalar::<_, uuid::Uuid>(
        "SELECT provider_reference_id FROM charges WHERE id = $1",
    )
    .bind(&charge.id)
    .fetch_one(&harness.pool)
    .await
    .context("reading the reference the confirm submitted under")?
    .to_string();

    let pattern = format!(
        r#"{{"method":"POST","urlPathPattern":"/orange-money-webpay/[^/]+/v1/webpayment",
             "bodyPatterns":[
               {{"matchesJsonPath":{{"expression":"$.order_id","equalTo":"{reference}"}}}},
               {{"matchesJsonPath":{{"expression":"$.return_url","equalTo":"{RETURN_URL}"}}}},
               {{"matchesJsonPath":{{"expression":"$.cancel_url","equalTo":"{RETURN_URL}"}}}}]}}"#
    );
    assert_eq!(
        orange_requests_matching(&harness, &pattern).await?,
        1,
        "the rail was not told the merchant's return_url ({RETURN_URL}) for reference \
         {reference}; a payer it redirected would come back somewhere this merchant did \
         not choose"
    );

    harness.shutdown().await;
    Ok(())
}

/// `POST /v1/checkout/sessions` for an intent, as the merchant's own server
/// does it, answering the session id.
///
/// Raw HTTP for [`Harness::bearer`]'s reason: `vpay-sdk` models no
/// `checkout.sessions` resource yet.
async fn create_hosted_session(harness: &Harness, intent_id: &str) -> anyhow::Result<String> {
    let response = SealedHttp::new()
        .post(harness.url("/v1/checkout/sessions"))
        .signed_by(CLIENT_A)
        .header("idempotency-key", uuid::Uuid::new_v4().to_string())
        .form(&[
            ("payment_intent", intent_id),
            ("success_url", SUCCESS_URL),
            ("cancel_url", CANCEL_URL),
        ])
        .send()
        .await
        .context("creating a hosted checkout session")?;
    let status = response.status().as_u16();
    let body: Value = response.json().await.context("the body is JSON")?;
    anyhow::ensure!(status == 201, "creating a hosted session: {body:#}");
    body.get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .with_context(|| format!("the create must answer a session id: {body:#}"))
}

/// The session's `return_token`, read straight out of Postgres.
///
/// It is deliberately on no response: vpay builds the one URL that carries it
/// and hands that to the **rail**, so a merchant never sees it and there is
/// nothing on the wire to read it from. Going to the column is what lets this
/// file assert the exact bytes Orange was told.
async fn session_return_token(pool: &PgPool, session_id: &str) -> anyhow::Result<String> {
    let (token,): (String,) =
        sqlx::query_as("SELECT return_token FROM checkout_sessions WHERE id = $1")
            .bind(session_id)
            .fetch_one(pool)
            .await
            .context("reading the session's return token")?;
    Ok(token)
}

/// The `provider_reference_id` a confirm submitted a charge under.
async fn submitted_reference(pool: &PgPool, charge_id: &str) -> anyhow::Result<String> {
    Ok(sqlx::query_scalar::<_, uuid::Uuid>(
        "SELECT provider_reference_id FROM charges WHERE id = $1",
    )
    .bind(charge_id)
    .fetch_one(pool)
    .await
    .context("reading the reference the confirm submitted under")?
    .to_string())
}

/// Every `webpayment` submit in the Orange stub's journal, whatever its body.
const WEBPAYMENTS: &str =
    r#"{"method":"POST","urlPathPattern":"/orange-money-webpay/[^/]+/v1/webpayment"}"#;

/// A confirm on an intent an **open checkout session** drives sends vpay's
/// own return page to the rail — not the merchant's `return_url`.
///
/// This is the seam lane 2 left open and lane 1 could not close: lane 2 built
/// `vpay_api::v1::return_trip` with a session branch that answered `None`
/// unconditionally (there was no `checkout_sessions` table), and lane 1
/// landed the table, `find_open_by_intent` and
/// `CheckoutSessionRow::return_page_url` without the file that joins them
/// being on its branch. Between the two, a session-driven payer would have
/// been redirected to the *merchant's* URL: the checkout page would never see
/// them again, the session would stay `open` forever, and the merchant's own
/// page would be asked "did they pay?" by a browser holding no credential
/// that could answer. Nothing would have logged a thing.
///
/// The merchant sends its own `return_url` on the confirm anyway, and it must
/// **lose** — which is the precedence `return_url_for_charge` encodes and the
/// reason the negative assertion below is here as well as the positive one. A
/// payer who came through vpay's checkout has to come back to vpay, which
/// reads the intent's real status and only then forwards them (D5's
/// `{CHECKOUT_SESSION_ID}` substitution happens there).
///
/// **Revert-proof.** Make `SessionReturnPage::session_return_url` answer
/// `Ok(None)` and this case fails on the first assertion: the rail is told
/// `https://shop.example/order/1234/return` instead of the session's page.
#[tokio::test]
async fn a_session_driven_confirm_sends_vpays_return_page_to_the_rail() -> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;
    let session_id = create_hosted_session(&harness, &intent.id).await?;
    let token = session_return_token(&harness.pool, &session_id).await?;

    client
        .payment_intents()
        .confirm(
            &intent.id,
            // The merchant's own URL, which the session's page beats.
            ConfirmPaymentIntentParams::orange_money(RETURN_URL),
            RequestOptions::new(),
        )
        .await
        .context("the Orange stub accepts the submit")?;

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    let reference = submitted_reference(&harness.pool, &charge.id).await?;

    // Byte for byte what `CheckoutSessionRow::return_page_url` builds — the
    // token that authorises the return read, then the publishable key the
    // page needs before it can resolve a tenant. Written out here rather than
    // called, so a change to that method has to be made twice on purpose.
    let expected = format!("{CHECKOUT_BASE}/c/{session_id}/return?t={token}&key={PK_A}");

    let pattern = |url: &str| {
        format!(
            r#"{{"method":"POST","urlPathPattern":"/orange-money-webpay/[^/]+/v1/webpayment",
                 "bodyPatterns":[
                   {{"matchesJsonPath":{{"expression":"$.order_id","equalTo":"{reference}"}}}},
                   {{"matchesJsonPath":{{"expression":"$.return_url","equalTo":"{url}"}}}},
                   {{"matchesJsonPath":{{"expression":"$.cancel_url","equalTo":"{url}"}}}}]}}"#
        )
    };

    assert_eq!(
        orange_requests_matching(&harness, &pattern(&expected)).await?,
        1,
        "the rail was not told vpay's return page for reference {reference} (the expected URL \
         carries the return token and is not printed); a payer it redirected would land on the \
         merchant's site with the session still open"
    );
    assert_eq!(
        orange_requests_matching(&harness, &pattern(RETURN_URL)).await?,
        0,
        "the merchant's own return_url must not reach the rail when a session drives the \
         charge: it would forward the payer one step too early"
    );

    // And it is what was **committed**, not something resolved on the way to
    // the rail: `charges.return_url` is the one column that feeds the rail
    // call, `next_action.redirect_to_url.return_url` on every later read, and
    // any resubmit the worker would make. A row that disagreed with the
    // journal above would mean a merchant polling their own intent is shown a
    // URL no payer was ever sent to.
    assert_eq!(
        charge.return_url.as_deref(),
        Some(expected.as_str()),
        "the committed row must carry the URL the rail was told"
    );

    harness.shutdown().await;
    Ok(())
}

/// The browser session read, as vpay's own checkout page makes it — the one
/// call that hands the page the intent's `client_secret`.
async fn browser_session_read(harness: &Harness, session_id: &str) -> anyhow::Result<Value> {
    let secret = {
        let (suffix,): (String,) =
            sqlx::query_as("SELECT client_secret_suffix FROM checkout_sessions WHERE id = $1")
                .bind(session_id)
                .fetch_one(&harness.pool)
                .await
                .context("reading the session's own credential half")?;
        format!("{session_id}_secret_{suffix}")
    };

    let response = reqwest::Client::new()
        .get(harness.url(&format!("/v1/browser/checkout/sessions/{session_id}")))
        .query(&[("key", PK_A), ("client_secret", secret.as_str())])
        .send()
        .await
        .context("the browser session read")?;
    anyhow::ensure!(
        response.status().as_u16() == 200,
        "the session read must succeed: {}",
        response.text().await.unwrap_or_default()
    );
    response.json().await.context("the body is JSON")
}

/// The page's own Orange confirm: an instrument, a credential, and **no
/// `return_url`**.
async fn browser_confirm(
    harness: &Harness,
    intent_id: &str,
    intent_secret: &str,
    return_url: Option<&str>,
) -> anyhow::Result<(u16, Value)> {
    let mut body = format!(
        "key={PK_A}&client_secret={intent_secret}&payment_method_data[type]={REDIRECT_RAIL}"
    );
    if let Some(url) = return_url {
        body.push_str("&return_url=");
        body.push_str(url);
    }
    let response = reqwest::Client::new()
        .post(harness.url(&format!("/v1/browser/payment_intents/{intent_id}/confirm")))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .context("the browser confirm")?;
    let status = response.status().as_u16();
    let value: Value = response.json().await.context("the body is JSON")?;
    Ok((status, value))
}

/// vpay's own checkout page confirms an Orange payment **without** sending a
/// `return_url`, and the rail is told the session's return page.
///
/// This is the case Step 9 exists for and the one that did not work: the page
/// (`frontends/apps/checkout`) has no merchant URL to send — the URL it would
/// send is the one it is already standing on — so it posts the instrument and
/// the credential and nothing else. `payer_instrument` answered
/// `400 invalid_param: return_url` to exactly that request, so the hosted
/// Orange flow could not complete at all.
///
/// The rule is unchanged for every confirm with no session: this test asserts
/// that too, on the same route and the same rail, so "we made `return_url`
/// optional" cannot be what makes the first half pass.
///
/// **Revert-proof.** Remove the session branch from `payer_instrument` and
/// the first half fails with `400`; make it a fallback rather than a
/// precedence and `a_session_driven_confirm_sends_vpays_return_page_to_the_rail`
/// fails instead.
#[tokio::test]
async fn a_browser_confirm_under_a_session_needs_no_return_url() -> anyhow::Result<()> {
    let harness = harness().await?;

    let intent = harness
        .a()
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent the page will drive")?;
    let session_id = create_hosted_session(&harness, &intent.id).await?;
    let token = session_return_token(&harness.pool, &session_id).await?;

    let view = browser_session_read(&harness, &session_id).await?;
    let intent_secret = view
        .pointer("/payment_intent/client_secret")
        .and_then(Value::as_str)
        .context("the session read hands the page the intent's credential")?
        .to_owned();

    let (status, body) = browser_confirm(&harness, &intent.id, &intent_secret, None).await?;
    assert_eq!(
        status, 200,
        "vpay's own page sends no return_url; refusing it is refusing hosted checkout: {body:#}"
    );

    let expected = format!("{CHECKOUT_BASE}/c/{session_id}/return?t={token}&key={PK_A}");
    assert_eq!(
        body.pointer("/next_action/redirect_to_url/return_url")
            .and_then(Value::as_str),
        Some(expected.as_str()),
        "the response must echo the URL the payer will actually come back to: {body:#}"
    );

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    let reference = submitted_reference(&harness.pool, &charge.id).await?;
    let pattern = format!(
        r#"{{"method":"POST","urlPathPattern":"/orange-money-webpay/[^/]+/v1/webpayment",
             "bodyPatterns":[
               {{"matchesJsonPath":{{"expression":"$.order_id","equalTo":"{reference}"}}}},
               {{"matchesJsonPath":{{"expression":"$.return_url","equalTo":"{expected}"}}}}]}}"#
    );
    assert_eq!(
        orange_requests_matching(&harness, &pattern).await?,
        1,
        "the rail must be told the session's return page for reference {reference}"
    );

    // The rule with no session is exactly what it was.
    let bare = harness
        .a()
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("creating an intent with no session")?;
    let bare_secret = bare
        .client_secret
        .clone()
        .context("create renders the intent's credential")?;
    let (status, body) = browser_confirm(&harness, &bare.id, &bare_secret, None).await?;
    assert_eq!(
        status, 400,
        "a redirect confirm with no session still needs somewhere to send the payer: {body:#}"
    );
    assert_eq!(
        body.pointer("/error/param").and_then(Value::as_str),
        Some("return_url"),
        "and it must name the parameter: {body:#}"
    );

    harness.shutdown().await;
    Ok(())
}

/// A session-driven confirm on a deployment whose checkout app has been
/// **removed** is refused, rather than falling back to the merchant's URL.
///
/// A session cannot be created without `checkout.public_base_url` — `create`
/// answers `checkout_not_configured` first
/// (`a_deployment_without_a_checkout_app_refuses_to_create_a_session`, in
/// `tests/checkout_sessions.rs`) — so the only way to stand in this branch is
/// the one this test stages: an operator deleting the key while sessions are
/// open. The second server over the same database is what makes that a
/// configuration change rather than a test seam, exactly as
/// `credentials_the_rail_refuses_are_a_page_and_a_terminal_charge` does.
///
/// The alternative — quietly using `charges.return_url` — is the failure lane
/// 2's note names: the payer is forwarded one step too early and nothing
/// reports it. A `500` naming the missing key is loud, and no rail has been
/// called when it fires, which the journal assertion below is what proves.
///
/// The charge row is left `submitting` with a poll job, which is where *any*
/// failure between the durable write and the rail call leaves it
/// (`docs/flows/crash-safety.md`) — the confirm path commits the charge
/// first on purpose. Nothing new is claimed about that here; the recovery
/// pass fails a redirect charge that was never submitted.
#[tokio::test]
async fn a_session_driven_confirm_is_refused_when_the_checkout_app_is_gone() -> anyhow::Result<()> {
    let harness = harness().await?;

    let intent = harness
        .a()
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;
    let session_id = create_hosted_session(&harness, &intent.id).await?;

    // Every submit this stub has seen, before the attempt — the assertion at
    // the end is that this number does not move. Counted rather than pinned
    // to a reference, because the whole claim is that no charge row (and so
    // no reference) is ever created.
    let submits_before = orange_requests_matching(&harness, WEBPAYMENTS).await?;

    // The redeploy: same database, same merchant, no `checkout:` block.
    let mtn = RailSetup::working(&harness.mtn_url);
    let orange = RailSetup::working(&harness.orange_url);
    let jwks_a = harness.jwks_a.clone();
    let served = serve(&harness.repositories, &harness.server_pem, |base_url| {
        config_without_checkout(base_url, jwks_a, &mtn, &orange)
    })
    .await?;

    let error = harness
        .client_for(&served.base_url)
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::orange_money(RETURN_URL),
            RequestOptions::new(),
        )
        .await
        .expect_err("a session with no page to return to cannot be confirmed");
    let (status, _kind, code, _param) = api_error(error);
    assert_eq!(
        status, 500,
        "a deployment that cannot serve its own return page is misconfigured, not a merchant \
         error and not a retryable one"
    );
    assert_eq!(
        code.as_deref(),
        Some("checkout_not_configured"),
        "the same code `create` answers, so an SDK branches on one value"
    );

    // Nothing was written and nothing was called. The lookup runs *before*
    // the charge is committed, so a deployment that can no longer serve its
    // own return page costs no charge row — unlike a failure after
    // `open_attempt`, which would leave one in `submitting` for the recovery
    // pass to fail.
    let (charges,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM charges WHERE payment_intent_id = $1")
            .bind(&intent.id)
            .fetch_one(&harness.pool)
            .await
            .context("counting the charges the refused confirm left behind")?;
    assert_eq!(
        charges, 0,
        "a confirm refused before the rail is resolved must leave no charge"
    );
    assert_eq!(
        orange_requests_matching(&harness, WEBPAYMENTS).await?,
        submits_before,
        "the refusal must happen before the rail is called: no payer may be sent to a page \
         this deployment no longer serves"
    );

    let (status,): (String,) = sqlx::query_as("SELECT status FROM checkout_sessions WHERE id = $1")
        .bind(&session_id)
        .fetch_one(&harness.pool)
        .await
        .context("reading the session the refused confirm left behind")?;
    assert_eq!(
        status, "open",
        "the refusal changes nothing about the session; restoring the configuration is what \
         fixes it"
    );

    served.server.abort();
    harness.shutdown().await;
    Ok(())
}

/// The stub's hosted page sends a payer to the URLs *that* submit carried —
/// and it now sends them **through the rail's own container** to get there.
///
/// The other half of the redirect leg: `submit` tells the rail where the
/// payer goes, and this is a payer's browser being told the same thing by the
/// rail's page. Nothing in this repository could follow a `payment_url`
/// before Step 9 — the URL pointed at `/stub-hosted-page/…` and no mapping
/// served it, so a payer got the stub's 404.
///
/// **What changed on 2026-09-10 (issue #58), and why this case is stronger
/// for it.** Until then the page's two links pointed *straight* at the
/// merchant's URL, and this case asserted the two `href`s. That made the
/// links a dead end for the stub: a payer who used one never touched the
/// container again, so the stub could not tell a payer who had paid from one
/// who had wandered off, and the demo's Orange test numbers lost the race to
/// the worker's first poll. The links now go to `/stub-hosted-page/{token}/pay`
/// and `…/cancel` on the same container, which `302` to the two URLs the
/// submit carried.
///
/// So this asserts the redirect rather than the `href`, which is the better
/// assertion of the two: the `Location` a payer's browser is actually sent to
/// is the thing that matters, and an `href` is only evidence about it. The
/// URLs are still `RETURN_URL` for both, because
/// `vpay-adapter-orange-money` sends the charge's single `return_url` as both
/// `return_url` and `cancel_url` — Orange's page distinguishes paid from
/// cancelled and vpay cannot.
///
/// Two deliberate limits, both properties of the *stub* and not of vpay:
///
/// * the page renders the two URLs out of its own query string, because
///   WireMock's templating cannot reach the journal of the submit that minted
///   the token. `wiremock/orange/mappings/stub-hosted-page.json` says so at
///   length, and says what the real Orange page does instead.
/// * `payment_url`'s host is the fixed `localhost:8082` `compose.yml`
///   publishes, which a container on a random mapped port cannot be. The path
///   and query are what carry the meaning, so they are what is taken; the
///   origin is this container's.
#[tokio::test]
async fn the_stub_hosted_page_links_to_the_return_url_the_submit_carried() -> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    let confirmed = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::orange_money(RETURN_URL),
            RequestOptions::new(),
        )
        .await
        .context("the Orange stub accepts the submit")?;

    let Some(vpay_sdk::NextAction::RedirectToUrl { redirect_to_url }) = confirmed.next_action
    else {
        panic!("a redirect rail must answer with a next_action");
    };

    // The rail's own URL, on the container actually serving it.
    let hosted = redirect_to_url.url;
    let (_, path_and_query) = hosted
        .split_once("/stub-hosted-page/")
        .unwrap_or_else(|| panic!("the rail's payment_url must be the stub's page: {hosted}"));
    let page = reqwest::Client::new()
        .get(format!(
            "{}/stub-hosted-page/{path_and_query}",
            harness.orange_origin
        ))
        .send()
        .await
        .context("the stub's hosted page answers")?;
    assert_eq!(
        page.status().as_u16(),
        200,
        "a payer following the URL vpay handed them must reach a page"
    );
    let html = page.text().await.context("the page body is readable")?;

    // A client that does NOT follow redirects, so the `Location` is readable.
    // `reqwest`'s default follows up to ten, and the tenth would be the
    // merchant's own site — which nothing in this suite serves, so the case
    // would fail on a connection error rather than on what it is about.
    let browser = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("a no-redirect client builds")?;

    for id in ["pay", "cancel"] {
        let href = href_of(&html, id);
        assert!(
            href.starts_with("/stub-hosted-page/"),
            "the page's {id} control must go back through the rail's own container — a link \
             straight to the merchant is a payer the rail never hears from again: {href}"
        );
        let followed = browser
            .get(format!("{}{href}", harness.orange_origin))
            .send()
            .await
            .with_context(|| format!("the stub answers the {id} control"))?;
        assert_eq!(
            followed.status().as_u16(),
            302,
            "the {id} control must send the payer somewhere"
        );
        assert_eq!(
            followed
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok()),
            Some(RETURN_URL),
            "the {id} control must land where THIS charge's submit said"
        );
    }

    harness.shutdown().await;
    Ok(())
}

/// The `href` of the link with this `id`, out of the stub's rendered page.
fn href_of(page: &str, id: &str) -> String {
    let anchor = format!(r#"<a id="{id}" href=""#);
    let (_, rest) = page
        .split_once(&anchor)
        .unwrap_or_else(|| panic!("no link with id={id} on the page: {page}"));
    let (href, _) = rest
        .split_once('"')
        .unwrap_or_else(|| panic!("unterminated href for id={id}: {page}"));
    // The one HTML entity the stub's template writes by hand, between this
    // container's own two query parameters.
    href.replace("&amp;", "&")
}

/// **The payer's window, in seconds, against the ladder that consumes it.**
///
/// Issue #58 asks for a bounded chain of `PENDING` answers "chosen against the
/// worker's poll backoff so a payer has ≥ 30 s to click". Two numbers decide
/// whether that is true, and they live in two files that know nothing about
/// each other:
///
/// * how many polls the stub answers `PENDING` for — a chain of scenario
///   states in `wiremock/orange/mappings/stub-hosted-page.json`;
/// * how far apart those polls are — [`vpay_worker::poll_delay`].
///
/// Either can be changed alone, and the failure is silent in both directions:
/// shorten the chain and a payer is settled out from under; shorten the ladder
/// and the same chain buys them a fraction of the time it used to. Neither
/// shows up as a failing test anywhere else, because no other case looks at
/// both. This one multiplies them out.
///
/// It reads the chain out of the mapping file rather than being told it, so
/// there is nothing to keep in step by hand: the conformance suite's own
/// `PENDING_POLLS_ON_THE_HOSTED_PAGE` is a *copy* of that number, and this is
/// the check on the number itself.
///
/// No container, no Postgres, no rail — it is arithmetic over a JSON document
/// and a pure function.
#[test]
fn the_pending_chain_gives_a_payer_at_least_thirty_seconds() -> anyhow::Result<()> {
    let mappings = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../conformance/wiremock/orange/mappings/stub-hosted-page.json");
    let document: Value = serde_json::from_str(
        &std::fs::read_to_string(&mappings)
            .with_context(|| format!("reading {}", mappings.display()))?,
    )
    .context("the stub's hosted-page mappings are JSON")?;

    // Every mapping that answers a status query PENDING *because a payer is on
    // the page*: the chain, and nothing else. Counted from the mapping's own
    // `requiredScenarioState`, so a rung deleted from the chain is a rung
    // missing from this count.
    let chain = document
        .get("mappings")
        .and_then(Value::as_array)
        .context("the document must carry mappings")?
        .iter()
        .filter(|mapping| {
            mapping
                .get("requiredScenarioState")
                .and_then(Value::as_str)
                .is_some_and(|state| state.starts_with("payer-on-page-"))
                && mapping
                    .pointer("/response/body")
                    .and_then(Value::as_str)
                    .is_some_and(|body| body.contains("PENDING"))
        })
        .count();
    assert!(
        chain > 0,
        "no PENDING chain in {} — a payer on the rail's page would be settled out from \
         under by the first poll, which is exactly the bug issue #58 is about",
        mappings.display()
    );

    // The chain answers polls 0..chain-1 PENDING, so the terminal answer lands
    // on poll `chain`, which the ladder schedules `poll_delay(0) + … +
    // poll_delay(chain - 1)` after the first one. The first poll is enqueued at
    // `now()` by the confirm handler — `poll_delay(0)` is the delay before the
    // SECOND attempt, not the first — so this sum is the whole of the window.
    let window: std::time::Duration = (0..chain)
        .map(|attempt| vpay_worker::poll_delay(u32::try_from(attempt).unwrap_or(u32::MAX)))
        .sum();

    assert!(
        window >= std::time::Duration::from_secs(30),
        "a payer gets {window:?} on the rail's hosted page before the stub expires it; \
         issue #58 asks for at least 30s. Either the chain in {} got shorter or \
         vpay_worker::poll_delay did.",
        mappings.display()
    );
    Ok(())
}

// ------------------------------------------------------------------ test 3

/// Credentials the rail refuses: `409 charge_declined`, a **failed** charge
/// carrying `provider_account_blocked`, and an intent still
/// confirmable-in-shape but carrying `last_payment_error`.
///
/// # What this is, and what it is not
///
/// It was called `a_rail_that_declines_at_submit_fails_the_charge_and_
/// records_why` until the Step 3 review, and that name claimed more than
/// the body proves. Nothing here reaches `requestToPay`: the rotated
/// subscription key fails at the **token** call, the stub answers `401`,
/// and the adapter maps that to `Rejected { provider_account_blocked }` —
/// "*your* partner account is blocked. Page yourself"
/// (`docs/flows/failures.md`). That is an operator's outage, in which every
/// charge on this rail is failing and no payer can do anything about it. A
/// payer *decline* is
/// [`a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read`],
/// which is a different code, a different severity and a different
/// on-call answer.
///
/// What both share, and what this case pins, is the confirm path's
/// treatment of a rail *decision* as a business outcome rather than a
/// system failure: a `409` the merchant can act on, a terminal charge, and
/// the taxonomy recorded rather than the rail's words. The `failure_code`
/// assertion below is `provider_account_blocked` precisely so the two cases
/// cannot silently become the same test.
///
/// The second server is what makes this a configuration change rather than
/// a test seam: same database, same merchant, one wrong credential.
#[tokio::test]
async fn credentials_the_rail_refuses_are_a_page_and_a_terminal_charge() -> anyhow::Result<()> {
    let harness = harness().await?;

    let mut rejected = RailSetup::working(&harness.mtn_url);
    rejected.subscription_key = REJECTED_SUBSCRIPTION_KEY.to_owned();
    let orange = RailSetup::working(&harness.orange_url);
    let jwks_a = harness.jwks_a.clone();
    let served = serve(&harness.repositories, &harness.server_pem, |base_url| {
        config_with(base_url, jwks_a, &rejected, &orange)
    })
    .await?;
    let client = harness.client_for(&served.base_url);

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            RequestOptions::new(),
        )
        .await
        .expect_err("credentials the rail rejects cannot produce a submitted charge");
    let (status, kind, code, _param) = api_error(error);
    assert_eq!(
        status, 409,
        "a decline is the caller's state to act on, not a 5xx: the rail answered"
    );
    assert_eq!(kind, "invalid_request_error");
    assert_eq!(
        code.as_deref(),
        Some("charge_declined"),
        "one code per outcome — `provider_unavailable` means `502, we are retrying`"
    );

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(
        charge.state, "failed",
        "the rail decided; the charge is terminal"
    );
    assert_eq!(
        charge.failure_code.as_deref(),
        Some("provider_account_blocked"),
        "the taxonomy, not the rail's words (docs/flows/failures.md)"
    );
    assert!(
        charge
            .failure_raw
            .as_ref()
            .is_some_and(|raw| !raw.is_empty()),
        "the rail's own reason is kept for whoever fixes the mapping table"
    );

    let (status_code, error_kind, answered) = stored_attempt(&harness.pool, &charge.id).await?;
    assert!(answered, "a decline is an answer");
    assert_eq!(
        status_code,
        Some(vpay_db::provider_requests::STATUS_CODE_NOT_CARRIED_BY_THE_PORT)
    );
    assert_eq!(
        error_kind.as_deref(),
        Some("charge_declined"),
        "the attempt records the error's own classification, so an operator counting rail \
         failures and a merchant reading an envelope never see one word meaning two things"
    );

    let after = client
        .payment_intents()
        .retrieve(&intent.id)
        .await
        .context("re-reading the intent after the decline")?;
    assert_eq!(
        after.status,
        IntentStatus::RequiresPaymentMethod,
        "the lifecycle has no `failed` status: a declined intent goes back with an error"
    );
    let last = after
        .last_payment_error
        .as_ref()
        .expect("a declined intent carries why");
    assert_eq!(last.code, "provider_account_blocked");
    assert!(
        !last.message.contains("invalid_client"),
        "the rail's raw words are logged, never rendered to a merchant \
         (docs/flows/errors.md): {}",
        last.message
    );

    // And one charge per intent, forever: the intent is not re-confirmable
    // even though its status invites it.
    let again = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            RequestOptions::new(),
        )
        .await
        .expect_err("a failed charge is still a charge");
    assert_eq!(api_error(again).0, 409);
    assert_eq!(charge_count(&harness.pool, &intent.id).await?, 1);

    served.server.abort();
    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------------------- test 3(bis)

/// The rail declining the **payment**, at `requestToPay`, for a payer it has
/// no record of: `409 charge_declined`, `invalid_payer` on the charge, and
/// an intent the merchant can read the reason off and re-attempt with a
/// different instrument.
///
/// # Why this case exists separately
///
/// Until the Step 3 review the only "decline" in this file was
/// [`credentials_the_rail_refuses_are_a_page_and_a_terminal_charge`], which
/// never reaches `requestToPay` — it fails at the token call with our own
/// credentials, and `provider_account_blocked` is an operator's page. So
/// nothing proved that a confirm whose *submit* the rail refuses commits
/// the same four things, and the difference is not cosmetic: the taxonomy
/// code, the severity, the person who has to act and the sentence the
/// merchant reads are all different.
///
/// # How the stub is steered without a test seam
///
/// The reference cannot be chosen (see the module doc), but the *payer*
/// can: it comes from `payment_method_data[mtn_momo][msisdn]` on the
/// merchant's own request and reaches the rail as `payer.partyId`. So this
/// confirms with [`UNKNOWN_PAYER_MSISDN`], which `requesttopay.json`
/// matches on that JSON path and answers `400 PAYER_NOT_FOUND` to. No
/// configuration is changed and no second server is needed: this is the
/// ordinary harness, the shipping adapter, and a payer the rail rejects.
///
/// # The two strings
///
/// `charges.failure_raw` keeps the rail's own words, because
/// `docs/flows/failures.md` needs an unmapped reason to survive for whoever
/// fixes the mapping table. `payment_intents.last_payment_error_message` is
/// rendered to the *merchant*, so it must be `public_message()` and must not
/// carry `PAYER_NOT_FOUND` — a rail's vocabulary reaching a merchant through
/// a side door is exactly what `docs/flows/errors.md` forbids. Both halves
/// are asserted below, on the same decline, which is the only way to see
/// that they are different strings.
#[tokio::test]
async fn a_payer_the_rail_does_not_know_is_a_decline_the_merchant_can_read() -> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(UNKNOWN_PAYER_MSISDN),
            RequestOptions::new(),
        )
        .await
        .expect_err("a payer the rail has no record of cannot produce a submitted charge");
    let (status, kind, code, message) = match error {
        vpay_sdk::Error::Api {
            status,
            kind,
            code,
            message,
            ..
        } => (status, kind, code, message),
        other => panic!("expected a vpay API error envelope, got {other:?}"),
    };
    assert_eq!(
        status, 409,
        "the rail answered and its answer was `no`: that is the caller's state to act on, \
         not a 5xx claiming vpay failed"
    );
    assert_eq!(kind, "invalid_request_error");
    assert_eq!(
        code.as_deref(),
        Some("charge_declined"),
        "one code per outcome, whatever the rail's own vocabulary was"
    );
    assert!(
        !message.contains("PAYER_NOT_FOUND"),
        "the rail's words are logged, never rendered to a merchant \
         (docs/flows/errors.md): {message}"
    );

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(
        charge.state, "failed",
        "the rail decided about this payment; the charge is terminal"
    );
    assert_eq!(
        charge.failure_code.as_deref(),
        Some("invalid_payer"),
        "MTN's PAYER_NOT_FOUND maps through docs/flows/adapter-mtn-momo.md's table. Not \
         `provider_account_blocked`: that is the credentials case, and if these two ever \
         agree one of them has stopped testing what it says"
    );
    assert!(
        charge
            .failure_raw
            .as_ref()
            .is_some_and(|raw| raw.contains("PAYER_NOT_FOUND")),
        "the rail's own reason is kept where an operator fixing the mapping table will \
         find it: {:?}",
        charge.failure_raw
    );

    let (status_code, error_kind, answered) = stored_attempt(&harness.pool, &charge.id).await?;
    assert!(answered, "a decline is an answer");
    assert_eq!(
        status_code,
        Some(vpay_db::provider_requests::STATUS_CODE_NOT_CARRIED_BY_THE_PORT)
    );
    assert_eq!(
        error_kind.as_deref(),
        Some("charge_declined"),
        "the attempt records the error's own classification, so an operator counting rail \
         failures and a merchant reading an envelope never see one word meaning two things"
    );

    // The committed columns, read straight from Postgres rather than off the
    // rendered object: `last_payment_error` is a column *pair*, and the
    // CHECK that keeps them paired is only meaningful if something asserts
    // what was actually written.
    let (error_code, error_message) = stored_payment_error(&harness.pool, &intent.id).await?;
    assert_eq!(
        error_code.as_deref(),
        Some("invalid_payer"),
        "the intent carries the same taxonomy code as its charge"
    );
    let error_message = error_message.expect("the pair is written together or not at all");
    assert_eq!(
        error_message, "The payment was declined (invalid_payer).",
        "the merchant-facing half is the error's public_message(), verbatim"
    );

    let after = client
        .payment_intents()
        .retrieve(&intent.id)
        .await
        .context("re-reading the intent after the decline")?;
    assert_eq!(
        after.status,
        IntentStatus::RequiresPaymentMethod,
        "the lifecycle has no `failed` status: a declined intent goes back with an error, \
         and this payer may well succeed on a new intent with a different MSISDN"
    );
    assert_eq!(
        after.next_action, None,
        "a push rail that declined has nothing for a browser to do"
    );
    assert_eq!(
        after.payment_method_details,
        Some(vpay_sdk::PaymentMethodDetails {
            method_type: Some("mtn_wallet".to_owned()),
            rail: PUSH_RAIL.to_owned(),
        }),
        "a declined charge is still the intent's one charge, forever: its rail and type stay"
    );
    assert_the_intent_copies_its_charge(&harness.pool, &intent.id).await?;
    let last = after
        .last_payment_error
        .as_ref()
        .expect("a declined intent carries why");
    assert_eq!(last.code, "invalid_payer");
    assert_eq!(
        last.message, error_message,
        "the object renders the column, rather than re-deriving a sentence"
    );

    // One charge per intent, forever — and because that charge is terminal,
    // the advice is the one that says a retry is a new intent. The *live*
    // wording (`do not create a new PaymentIntent`) belongs to
    // `an_unreachable_rail_leaves_the_charge_where_recovery_expects_it`, and
    // handing it out here would tell a merchant to poll a charge that is
    // never going to change.
    let again = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            RequestOptions::new(),
        )
        .await
        .expect_err("a failed charge is still a charge");
    let (status, message) = api_error_message(again);
    assert_eq!(status, 409);
    assert!(
        message.contains("create a new payment intent to try again"),
        "a terminal charge is the case where that advice is safe: nothing is in flight to \
         duplicate: {message}"
    );
    assert!(
        !message.contains("do not create a new PaymentIntent"),
        "and the live-charge wording must not reach a merchant whose charge has settled: \
         {message}"
    );
    assert_eq!(charge_count(&harness.pool, &intent.id).await?, 1);

    // ONE EVENT, AND EXACTLY ONE — the change of 2026-09-10 (issue #57).
    //
    // This assertion read `Vec::<String>::new()` until then, and the comment
    // above it said so at length: `persist_decline` wrote the charge and
    // `last_payment_error` and no event, `payment_intent.payment_failed` was
    // written only by `vpay_db::settlement::apply_failed` on the worker's
    // poll path, and a decline the rail made *at submit* was the one terminal
    // outcome no signed event reported. `examples/shop` advertised MTN
    // `237600000400` as a test number whose order stays `unpaid` for ever
    // because of it.
    //
    // The event now commits in `persist_decline`'s own transaction, so the
    // charge, the `last_payment_error` this test already asserted, and the
    // event are one write. The assertion is inverted rather than deleted, and
    // it is inverted to an **exact** list: the mutation it exists to catch is
    // dropping the `insert_in_tx` (back to an empty vector), and the one
    // beside it is emitting twice — once here and once from a later poll —
    // which is a duplicate webhook rather than a missing one.
    assert_eq!(
        event_types_for(&harness.pool, &intent.id).await?,
        vec!["payment_intent.payment_failed".to_owned()],
        "a decline at submit emits exactly one payment_intent.payment_failed, in the same \
         transaction as the charge and the last_payment_error above (issue #57). An empty \
         vector here means the insert_in_tx in `persist_decline` is gone and a \
         webhook-driven merchant is once again never told"
    );

    // And the body is the intent **as committed** — back at
    // `requires_payment_method` with the merchant-facing half of
    // `last_payment_error` on it, which is the whole reason a merchant can
    // act on this delivery without a second call. `data` is the wire object
    // itself; the `data: { object: … }` envelope is put around it at
    // delivery.
    let data = event_data_for(&harness.pool, &intent.id).await?;
    assert_eq!(data.get("id"), Some(&serde_json::json!(intent.id)));
    assert_eq!(
        data.get("status"),
        Some(&serde_json::json!("requires_payment_method")),
        "the lifecycle has no `failed` status; the event says what the object says: {data}"
    );
    assert_eq!(
        data.pointer("/last_payment_error/code"),
        Some(&serde_json::json!("invalid_payer")),
        "the code a merchant branches on travels in the event, not only in the 409: {data}"
    );
    assert_eq!(
        data.pointer("/last_payment_error/message"),
        Some(&serde_json::json!(error_message.as_str())),
        "the same public sentence the column holds — the rail's own words stay out: {data}"
    );
    assert_eq!(
        data.get("client_secret"),
        None,
        "an event body is stored, signed and replayed; a payer credential must not be in \
         one: {data}"
    );
    assert_eq!(
        data.get("payment_method_details"),
        Some(&serde_json::json!({ "type": "mtn_wallet", "rail": PUSH_RAIL })),
        "the snapshot is rendered from the row, so the charge's rail and type travel in the \
         webhook body too: {data}"
    );

    // AND THE THREE WRITES SHARE ONE TRANSACTION, observably.
    //
    // Postgres' `now()` is `transaction_timestamp()` — fixed at the start of
    // the transaction, identical for every call inside one.
    // `record_payment_error` sets `payment_intents.updated_at = now()` and
    // the `events` row takes `created_at`'s `DEFAULT now()` (migration
    // `0018`), so the two agree to the microsecond **iff** they were written
    // together.
    //
    // This is the assertion that catches an event moved out of
    // `persist_decline`'s unit of work: the merchant-visible result would be
    // unchanged — same charge, same `last_payment_error`, same one event —
    // and a crash between two commits would be a decline no webhook ever
    // reported, which is the state this whole change exists to end.
    let (stamped_at, emitted_at) = decline_timestamps(&harness.pool, &intent.id).await?;
    assert_eq!(
        stamped_at, emitted_at,
        "the last_payment_error stamp and the event must carry one transaction's `now()` \
         (issue #57)"
    );

    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------------------------ test 4

/// A decline whose **settlement** the database refuses leaves the attempt
/// **unanswered**, so recovery still polls and resubmits it instead of advancing
/// it.
///
/// `finish_confirm` used to record the attempt answered (`0` +
/// `charge_declined`) and *then* call `persist_decline`. Two commits, so any
/// failure of the second — a deadlock, a pool timeout, a connection that went
/// away, or a crash — left a `submitting` charge beside an answered `submit`
/// row. `recovery_step` reads that pair as `Advance` ("the rail accepted it"),
/// so a charge the rail had **declined** was moved to `submitted` and polled
/// until the 24-hour horizon. It is reachable without a crash, which is what
/// this case shows: the refused write is an ordinary `DbError`.
///
/// The order is now the worker's (`vpay_worker::handlers::submit_again`): fail
/// the charge, *then* record the row. A refused settlement therefore returns
/// before the row is touched, and what is left is exactly the state a crash
/// before the answer would leave — `submitting` and unanswered — which the
/// recovery table already resolves (the worker's `worker_recovery.rs` case
/// `a_declined_submit_whose_settlement_was_lost_is_failed_by_the_worker`).
///
/// # Why the failure is injected in Postgres
///
/// As `payment_intents.rs`'s `a_failed_store_releases_the_key_so_the_retry_re_executes`
/// says at length: the honest way to make a real write fail is to make the real
/// database refuse it. The trigger fires only for the `UPDATE … SET state =
/// 'failed'` that `mark_failed` issues, so the charge insert, the `submitting`
/// state and the attempt row's insert are untouched, and the server never
/// learns anything is unusual.
///
/// Decisive: swap the two calls in `finish_confirm` back and the attempt
/// assertion fails — the row is answered beside a `submitting` charge.
#[tokio::test]
async fn a_decline_the_database_refuses_to_settle_leaves_the_attempt_unanswered()
-> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    sqlx::raw_sql(
        "CREATE FUNCTION refuse_failed_charge() RETURNS trigger AS $$ \
         BEGIN RAISE EXCEPTION 'injected: failing a charge was refused'; END; \
         $$ LANGUAGE plpgsql; \
         CREATE TRIGGER refuse_failed_charge BEFORE UPDATE ON charges \
         FOR EACH ROW WHEN (NEW.state = 'failed') EXECUTE FUNCTION refuse_failed_charge();",
    )
    .execute(&harness.pool)
    .await
    .context("installing the fault injection must succeed")?;

    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(UNKNOWN_PAYER_MSISDN),
            RequestOptions::new(),
        )
        .await
        .expect_err("a decline that could not be settled is not a decline the merchant can read");
    let (status, _kind, _code, _param) = api_error(error);
    assert_eq!(
        status,
        vpay_core::Category::Storage.http_status(),
        "the settlement is vpay's to write; failing to write it is vpay's failure and is \
         reported as one, not as the rail's decline"
    );

    sqlx::raw_sql("DROP TRIGGER refuse_failed_charge ON charges;")
        .execute(&harness.pool)
        .await
        .context("lifting the fault injection must succeed")?;

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(
        charge.state, "submitting",
        "nothing was settled, so the charge is where a crash would have left it"
    );

    let (status_code, error_kind, answered) = stored_attempt(&harness.pool, &charge.id).await?;
    assert_eq!(
        (status_code, error_kind.as_deref(), answered),
        (None, None, false),
        "an answered row beside a `submitting` charge is what recovery reads as `Advance`, \
         moving a charge the rail declined to `submitted`; the row must stay pending until \
         the charge has been failed"
    );
    let latest = harness
        .repositories
        .latest_submit_attempt(&charge.id)
        .await
        .context("the read recovery makes")?
        .context("the confirm left no attempt row")?;
    assert_eq!(
        latest.status_code, None,
        "`SubmitAttempt::Unanswered` is what `recovery_step` must see"
    );

    let after = client
        .payment_intents()
        .retrieve(&intent.id)
        .await
        .context("re-reading the intent")?;
    assert_eq!(after.status, IntentStatus::RequiresPaymentMethod);
    assert_eq!(
        after.last_payment_error, None,
        "the refused transaction took the error stamp with it"
    );
    assert!(
        event_types_for(&harness.pool, &intent.id).await?.is_empty(),
        "and the event, which commits in the same transaction"
    );

    harness.shutdown().await;
    Ok(())
}

/// An attempt row that cannot be **completed** after the decline has been
/// settled does not turn the decline into a `500`.
///
/// With the order fixed (fail the charge, then record the row), the second
/// write is audit only: the charge is terminal, the intent carries the reason,
/// the event is committed, and `recovery_step` never reads a `submit` row for a
/// `failed` charge. The merchant's answer is therefore the decline, which is
/// what is committed, and a lost audit row is logged, not raised. Before the
/// reorder this write came *first*, so refusing it returned a `500` with the
/// charge still `submitting` — a different outcome, now unreachable.
///
/// The row is left unanswered, which is honest: nothing recorded the answer.
/// Injected as above, on the `UPDATE` only, so `insert_pending` still runs.
///
/// Decisive: put the `?` back on the `record_response` after `persist_decline`
/// and the `409` assertion fails with a `500`.
#[tokio::test]
async fn an_attempt_row_that_cannot_be_completed_after_a_settled_decline_is_still_the_decline()
-> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    sqlx::raw_sql(
        "CREATE FUNCTION refuse_attempt_completion() RETURNS trigger AS $$ \
         BEGIN RAISE EXCEPTION 'injected: completing an attempt row was refused'; END; \
         $$ LANGUAGE plpgsql; \
         CREATE TRIGGER refuse_attempt_completion BEFORE UPDATE ON provider_requests \
         FOR EACH ROW EXECUTE FUNCTION refuse_attempt_completion();",
    )
    .execute(&harness.pool)
    .await
    .context("installing the fault injection must succeed")?;

    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(UNKNOWN_PAYER_MSISDN),
            RequestOptions::new(),
        )
        .await
        .expect_err("a payer the rail has no record of cannot produce a submitted charge");
    let (status, kind, code, _param) = api_error(error);
    assert_eq!(
        (status, kind.as_str(), code.as_deref()),
        (409, "invalid_request_error", Some("charge_declined")),
        "the decline was settled; the merchant is told the decline, not that vpay failed"
    );

    sqlx::raw_sql("DROP TRIGGER refuse_attempt_completion ON provider_requests;")
        .execute(&harness.pool)
        .await
        .context("lifting the fault injection must succeed")?;

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(charge.state, "failed");
    assert_eq!(charge.failure_code.as_deref(), Some("invalid_payer"));
    assert_eq!(
        event_types_for(&harness.pool, &intent.id).await?,
        vec!["payment_intent.payment_failed".to_owned()],
        "the merchant is told once, in the settlement's own transaction"
    );
    let (status_code, error_kind, answered) = stored_attempt(&harness.pool, &charge.id).await?;
    assert_eq!(
        (status_code, error_kind.as_deref(), answered),
        (None, None, false),
        "the audit row could not be completed, and says so by staying pending"
    );

    harness.shutdown().await;
    Ok(())
}

/// A rail that cannot be reached: the `Category::Rail` answer, and **nothing
/// moved**.
///
/// The charge stays `submitting` and the attempt stays unanswered, which is
/// precisely the row pair `docs/flows/crash-safety.md`'s recovery table
/// reads as "POST issued, response lost — go and poll". Advancing the charge
/// here, or failing it, would be a claim about what the rail did with a
/// request we never learned the fate of.
///
/// The retry is the second half: the idempotency key is *released* on a
/// `5xx` (`vpay_api`'s `PostRequest::finish`), so the same call re-executes
/// rather than being answered "still in progress" for 24 hours — and what
/// stops it double-charging is the unique index, which answers `409`.
#[tokio::test]
async fn an_unreachable_rail_leaves_the_charge_where_recovery_expects_it() -> anyhow::Result<()> {
    let harness = harness().await?;

    let unreachable = RailSetup::working(UNREACHABLE_RAIL);
    let orange = RailSetup::working(&harness.orange_url);
    let jwks_a = harness.jwks_a.clone();
    let served = serve(&harness.repositories, &harness.server_pem, |base_url| {
        config_with(base_url, jwks_a, &unreachable, &orange)
    })
    .await?;
    let client = harness.client_for(&served.base_url);

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;

    let options = RequestOptions::new().with_idempotency_key("confirm-unreachable-rail");
    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            options.clone(),
        )
        .await
        .expect_err("a rail nothing is listening on cannot accept a charge");
    let (status, kind, code, _param) = api_error(error);
    assert_eq!(
        status, 502,
        "the rail is the failing party, and the worker is what retries it"
    );
    assert_eq!(kind, "api_error");
    assert_eq!(code.as_deref(), Some("provider_unavailable"));

    let charge = stored_charge(&harness.pool, &intent.id).await?;
    assert_eq!(
        charge.state, "submitting",
        "we do not know whether the rail saw the request, so the charge stays where a \
         recovery pass will find it"
    );
    assert_eq!(charge.failure_code, None, "nothing declined anything");

    let (status_code, error_kind, answered) = stored_attempt(&harness.pool, &charge.id).await?;
    assert!(
        !answered,
        "no answer was received, and the row must not claim one"
    );
    assert_eq!(status_code, None);
    assert_eq!(error_kind.as_deref(), Some("provider_unavailable"));

    // **The grace, on the one path that leaves it in place.** This confirm
    // never reached `persist_submitted`, so nothing pulled the poll job
    // forward and it is still where `insert_charge` put it: a
    // `POLL_AFTER_CONFIRM_GRACE` out, not claimable now. Committing it at
    // `now()` — which is what this path did until 2026-09-16 — is what let a
    // busy worker claim a charge's poll job *inside* the confirm that was
    // creating it, see a `submitting` row it cannot tell from a crash, and
    // park it for the rest of the recovery window without asking the rail
    // anything.
    //
    // A ceiling and a floor, because both halves are a claim: nothing sooner
    // (the race is open again) and nothing later (a genuinely crashed
    // confirm must still be looked at inside `RecoveryPolicy`'s window). The
    // floor is generous about the seconds this test itself spent between the
    // enqueue and this read.
    let due_in = poll_job_due_in_seconds(&harness.pool, &charge.id).await?;
    assert!(
        due_in > 5.0 && due_in <= 20.0,
        "a confirm that never reached the rail must leave its poll job a grace away, not \
         claimable while another confirm could still be running; it is {due_in}s away"
    );

    let after = client
        .payment_intents()
        .retrieve(&intent.id)
        .await
        .context("re-reading the intent after the unreachable rail")?;
    assert_eq!(after.status, IntentStatus::RequiresPaymentMethod);
    assert_eq!(after.last_payment_error, None);
    assert_eq!(after.next_action, None);

    // The retry re-executes rather than replaying a stored 502 — and meets
    // the unique index, which is what actually prevents the second charge.
    let retried = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            options,
        )
        .await
        .expect_err("the retry re-executes and meets the existing charge");
    let (status, message) = api_error_message(retried);
    assert_eq!(
        status, 409,
        "the key was released, so this is the confirm running again — not a replayed 502"
    );
    // And the *sentence* is the finding this test exists to pin. The charge
    // it met is `submitting`: the rail may be holding this payment, because
    // "the response was lost" is not "the request was never received"
    // (docs/flows/crash-safety.md's recovery table). Answering this merchant
    // with "create a new payment intent to try again" — which is what this
    // 409 said until the Step 3 security review — is an instruction to
    // prompt the payer's handset a second time for the same money.
    assert!(
        message.contains("do not create a new PaymentIntent"),
        "a 409 over a live charge must not invite a second one: {message}"
    );
    assert!(
        message.contains(&intent.id),
        "and it must say what to poll: {message}"
    );
    assert!(
        !message.contains("create a new payment intent to try again"),
        "the terminal-charge advice must not reach a merchant whose charge is submitting: \
         {message}"
    );
    assert_eq!(charge_count(&harness.pool, &intent.id).await?, 1);

    served.server.abort();
    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------------------------ test 5

/// A rail that settles in another currency is refused **before** a charge
/// exists.
///
/// `config/application.yml` ships exactly this shape: MTN on EUR (its
/// sandbox rejects XAF) and Orange on XAF. Without this rule a confirm sent
/// an XAF amount to a rail that would read it as EUR — and a rail that
/// simply believes the number charges a payer 5,000 of the wrong unit.
///
/// The `param` is `payment_method_data[type]` rather than `currency`
/// because the currency is fixed at creation: the rail is the part of this
/// request the caller can still change.
///
/// `count(*) = 0` is the load-bearing assertion. A check that ran after the
/// insert would leave a `submitting` charge nothing will ever answer for,
/// and "one charge per intent, forever" means the merchant could not then
/// confirm on the right rail either.
#[tokio::test]
async fn a_rail_that_settles_in_another_currency_is_refused_before_any_charge() -> anyhow::Result<()>
{
    let harness = harness().await?;

    let mtn = RailSetup::working(&harness.mtn_url);
    let mut eur_orange = RailSetup::working(&harness.orange_url);
    eur_orange.currency = "EUR".to_owned();
    let jwks_a = harness.jwks_a.clone();
    let served = serve(&harness.repositories, &harness.server_pem, |base_url| {
        config_with(base_url, jwks_a, &mtn, &eur_orange)
    })
    .await?;
    let client = harness.client_for(&served.base_url);

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::OrangeMoney),
            RequestOptions::new(),
        )
        .await
        .context("an XAF intent for a rail that now settles in EUR")?;

    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::orange_money(RETURN_URL),
            RequestOptions::new(),
        )
        .await
        .expect_err("a XAF intent may not be charged on a EUR rail");
    let (status, kind, _code, param) = api_error(error);
    assert_eq!(status, 400);
    assert_eq!(kind, "invalid_request_error");
    assert_eq!(param.as_deref(), Some("payment_method_data[type]"));

    assert_eq!(
        charge_count(&harness.pool, &intent.id).await?,
        0,
        "the refusal happens before any charge is inserted, so the intent is still confirmable \
         on a rail that settles in its currency"
    );

    // Which it is: the same intent confirms on the XAF rail.
    let confirmed = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            RequestOptions::new(),
        )
        .await;
    // The intent was created naming `orange_money` only, so this is refused
    // by the *rails the intent allows* rule rather than by currency — the
    // point is only that nothing about the first refusal consumed the
    // intent's one charge.
    assert_eq!(
        api_error(confirmed.expect_err("the intent names only orange_money")).1,
        "invalid_request_error"
    );
    assert_eq!(charge_count(&harness.pool, &intent.id).await?, 0);

    served.server.abort();
    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------------------------ test 6

/// A `return_url` the merchant cannot be allowed to store, refused **before
/// any charge exists** and as a `400` naming the field.
///
/// Two things are wrong with the values below, and they fail differently:
///
/// * `javascript:` is a scheme a browser *executes* rather than navigates
///   to. It is persisted on `charges.return_url` and rendered straight back
///   as `next_action.redirect_to_url.return_url` on every later read of the
///   intent, so a merchant's checkout — or this project's own dashboard —
///   would put it in front of a person. Migration `0019`'s
///   `return_url_is_a_web_url` refuses it at the column as a backstop.
/// * a URL past 2048 characters trips `return_url_length`, and until the
///   Step 3 security review that is exactly what happened: the value reached
///   the insert, Postgres refused it, and the merchant was told with a `503`
///   that vpay was unavailable and to retry — for a field they got wrong,
///   and after a `provider_requests` row had been opened.
///
/// `charge_count == 0` is the load-bearing half. A check that ran after the
/// insert would leave a `submitting` charge nothing will ever answer for,
/// and "one charge per intent, forever" means the merchant could not then
/// confirm the intent correctly either.
#[tokio::test]
async fn a_return_url_that_is_not_a_bounded_web_url_is_refused_before_any_charge()
-> anyhow::Result<()> {
    let harness = harness().await?;
    let client = harness.a();

    for (return_url, why) in [
        (
            "javascript:alert(document.cookie)".to_owned(),
            "a scheme a browser executes",
        ),
        ("shop.example/return".to_owned(), "no scheme at all"),
        (
            format!("https://shop.example/{}", "x".repeat(2_048)),
            "past the column's 2048-character ceiling",
        ),
    ] {
        let intent = client
            .payment_intents()
            .create(
                create_params(PaymentMethodType::OrangeMoney),
                RequestOptions::new(),
            )
            .await
            .context("creating the intent to confirm")?;

        let error = client
            .payment_intents()
            .confirm(
                &intent.id,
                ConfirmPaymentIntentParams::orange_money(return_url.clone()),
                RequestOptions::new(),
            )
            .await
            .expect_err(&format!("{why}: this return_url must not be accepted"));
        let (status, kind, _code, param) = api_error(error);

        assert_eq!(
            status, 400,
            "{why}: the merchant's field is wrong, so this is theirs to fix — not a 503 \
             saying vpay is unavailable"
        );
        assert_eq!(kind, "invalid_request_error");
        assert_eq!(
            param.as_deref(),
            Some("return_url"),
            "{why}: the envelope must name the field"
        );
        assert_eq!(
            charge_count(&harness.pool, &intent.id).await?,
            0,
            "{why}: refused before the insert, so the intent's one charge is still available"
        );
    }

    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------- a two-step rail (ADR-0032)

/// Notch Pay's code, the one rail whose adapter declares
/// `SubmitSteps::PrepareThenSubmit`.
const TWO_STEP_RAIL: &str = "notchpay";

/// A server with the Notch Pay stub alone, and the real `notchpay` adapter
/// measured, as `vpay-server` links it.
///
/// Its own harness rather than a third container in [`harness`]: only the
/// two cases below confirm against Notch Pay, and every other case here would
/// pay for a container it never calls. The keys are the conformance suite's
/// `test_`-named stand-ins, which `payments-initialize.json` accepts by
/// presence.
struct TwoStepHarness {
    _postgres: ContainerAsync<PostgresImage>,
    _notchpay: ContainerAsync<GenericImage>,
    server: tokio::task::JoinHandle<()>,
    pool: PgPool,
    base_url: String,
    /// The stub's origin, for its admin API.
    stub_origin: String,
}

impl TwoStepHarness {
    fn a(&self) -> vpay_sdk::Client {
        vpay_sdk::Client::builder(&self.base_url)
            .credentials(support::sealed::sdk_credentials(CLIENT_A))
            .server_keys(support::sealed::sdk_server_keys())
            .build()
            .expect("the SDK client builds from a base URL and a credential")
    }

    /// How many requests the stub recorded matching a WireMock request
    /// pattern.
    async fn requests_matching(&self, pattern: Value) -> anyhow::Result<u64> {
        let counted: Value = reqwest::Client::new()
            .post(format!("{}/__admin/requests/count", self.stub_origin))
            .json(&pattern)
            .send()
            .await
            .context("the stub's admin API answers")?
            .json()
            .await
            .context("the count is JSON")?;
        counted
            .get("count")
            .and_then(Value::as_u64)
            .context("the admin answer carries a count")
    }

    async fn shutdown(self) {
        self.server.abort();
    }
}

async fn two_step_harness() -> anyhow::Result<TwoStepHarness> {
    ensure_crypto_provider_installed();

    let (postgres, repositories, pool) = migrated_postgres().await?;
    let notchpay = vpay_testkit::containers::start_wiremock(&mappings_dir(TWO_STEP_RAIL))
        .await
        .context("the Notch Pay stub container starts")?;
    let stub_origin = format!(
        "http://127.0.0.1:{}",
        notchpay
            .get_host_port_ipv4(8080)
            .await
            .context("the Notch Pay stub's mapped port")?
    );

    let (server_pem, _server_jwks) = generate_key();
    let (_pem_a, jwks_a) = generate_key();
    let rail_url = stub_origin.clone();
    let served = support::serve_with_adapters(
        &repositories,
        &server_pem,
        |base_url| {
            let unused = RailSetup::working(UNREACHABLE_RAIL);
            Config {
                providers: vec![ProviderHost {
                    code: TWO_STEP_RAIL.to_owned(),
                    enabled: true,
                    host: HostEntry {
                        url: rail_url,
                        label: "notchpay-wiremock".to_owned(),
                    },
                    settings: BTreeMap::from([("channel".to_owned(), "cm.mobile".to_owned())]),
                    callback_url: None,
                    currency: "XAF".to_owned(),
                    credentials: BTreeMap::from([
                        (
                            "public_key".to_owned(),
                            "stub-public-key-test_0001".to_owned(),
                        ),
                        (
                            "private_key".to_owned(),
                            "stub-private-key-test_0002".to_owned(),
                        ),
                    ]),
                    display_name: None,
                    callbacks: None,
                }],
                ..config_with(base_url, jwks_a, &unused, &unused)
            }
        },
        || {
            let http = vpay_provider::http::client_with_timeouts(
                vpay_provider::DEFAULT_CONNECT_TIMEOUT,
                vpay_provider::DEFAULT_REQUEST_TIMEOUT,
            )
            .expect("the vendored-roots client builds");
            vpay_api::v1::boot::adapters_by_code(vec![
                Box::new(vpay_adapter_notchpay::Adapter::new(http))
                    as Box<dyn vpay_provider::ProviderAdapter>,
            ])
        },
    )
    .await?;

    Ok(TwoStepHarness {
        _postgres: postgres,
        _notchpay: notchpay,
        server: served.server,
        pool,
        base_url: served.base_url,
        stub_origin,
    })
}

/// A confirmed intent's charge: its id, state, key material and the
/// reference it was submitted under.
async fn two_step_charge(
    pool: &PgPool,
    payment_intent_id: &str,
) -> anyhow::Result<(String, String, Option<Value>, uuid::Uuid)> {
    sqlx::query_as(
        "SELECT id, state::TEXT, provider_ref_extra, provider_reference_id \
         FROM charges WHERE payment_intent_id = $1",
    )
    .bind(payment_intent_id)
    .fetch_one(pool)
    .await
    .context("reading the charge a confirm committed")
}

/// Every attempt row of a charge, oldest first: operation, status, label.
async fn attempts_in_order(
    pool: &PgPool,
    charge_id: &str,
) -> anyhow::Result<Vec<(String, Option<i32>, Option<String>)>> {
    sqlx::query_as(
        "SELECT operation, status_code, error_kind FROM provider_requests \
         WHERE charge_id = $1 ORDER BY id",
    )
    .bind(charge_id)
    .fetch_all(pool)
    .await
    .context("reading the attempt rows")
}

/// A confirm on a two-step rail is two calls with a commit between them
/// (ADR-0032): `prepare` (Notch Pay's initialize) and its row, the `trx.…`
/// committed on the charge, then the `submit` row and `submit` (process, the
/// prompt) by that reference.
///
/// Asserted from what was committed and what the rail received: one
/// initialize and one process in the stub's journal, and two attempt rows in
/// that order, both answered.
#[tokio::test]
async fn a_two_step_confirm_prepares_commits_and_then_prompts() -> anyhow::Result<()> {
    let harness = two_step_harness().await?;
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::NotchPay),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;
    let confirmed = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::notchpay(MSISDN),
            RequestOptions::new(),
        )
        .await
        .context("the Notch Pay stub initializes and processes any reference")?;
    assert_eq!(confirmed.status, IntentStatus::Processing);
    // A rail-code confirm on a rail serving two types records no type
    // (migration 0053), and the intent says so rather than guessing one.
    assert_eq!(
        confirmed.payment_method_details,
        Some(vpay_sdk::PaymentMethodDetails {
            method_type: None,
            rail: "notchpay".to_owned(),
        }),
        "the rail, and a null type: `notchpay` alone does not say which network paid"
    );
    assert_eq!(
        stored_intent_rail_and_type(&harness.pool, &intent.id).await?,
        (Some("notchpay".to_owned()), None)
    );

    let (charge_id, state, ref_extra, reference) =
        two_step_charge(&harness.pool, &intent.id).await?;
    assert_eq!(state, "submitted");
    assert_eq!(
        ref_extra,
        Some(serde_json::json!({ "notchpay_reference": format!("trx.test_{reference}") })),
        "the reference Notch Pay issued at initialize, the only one it answers for"
    );
    let answered = Some(vpay_db::provider_requests::STATUS_CODE_NOT_CARRIED_BY_THE_PORT);
    assert_eq!(
        attempts_in_order(&harness.pool, &charge_id).await?,
        vec![
            ("prepare".to_owned(), answered, None),
            ("submit".to_owned(), answered, None),
        ],
        "a prepare, then a submit: the submit row is written only once the reference is \
         committed, which is what makes `no submit row` mean `never prompted`"
    );
    assert_eq!(
        harness
            .requests_matching(serde_json::json!({ "method": "POST", "url": "/payments" }))
            .await?,
        1,
        "one initialize"
    );
    assert_eq!(
        harness
            .requests_matching(serde_json::json!({
                "method": "POST",
                "url": format!("/payments/trx.test_{reference}"),
            }))
            .await?,
        1,
        "one process, by the committed reference"
    );

    // Issue #79: Notch Pay is a push rail with a normalised MSISDN, so its
    // charge carries the payer mask exactly as MTN's does — written in the
    // charge insert, before the prepare call.
    let masked: Option<String> =
        sqlx::query_scalar("SELECT payer_ref_masked FROM charges WHERE id = $1")
            .bind(&charge_id)
            .fetch_one(&harness.pool)
            .await?;
    assert_eq!(
        masked,
        vpay_core::privacy::payer_msisdn_mask(MSISDN),
        "a Notch Pay charge carries the payer mask"
    );
    assert!(masked.is_some(), "and the mask is not absent");

    harness.shutdown().await;
    Ok(())
}

/// The property ADR-0032 exists for, read off the rows a failed prompt
/// leaves: when the process call does not come back, the charge **already
/// holds** Notch Pay's reference.
///
/// The stub's process is made to answer `503` (a mapping added over its admin
/// API, above the accepting one), so the confirm answers `502` and leaves
/// the charge `submitting` beside an unanswered `submit` row — the recovery
/// state. Before ADR-0032 that charge held nothing, and nothing could read
/// it again; now the reference was committed before the prompt was sent, so
/// the worker's poll reads the payment by it.
#[tokio::test]
async fn a_two_step_confirm_whose_prompt_fails_still_holds_the_rails_reference()
-> anyhow::Result<()> {
    let harness = two_step_harness().await?;
    let added = reqwest::Client::new()
        .post(format!("{}/__admin/mappings", harness.stub_origin))
        .json(&serde_json::json!({
            "priority": 1,
            "request": { "method": "POST", "urlPathPattern": "/payments/trx\\.test_.+" },
            "response": { "status": 503 }
        }))
        .send()
        .await
        .context("adding the failing process to the stub")?;
    anyhow::ensure!(
        added.status().is_success(),
        "WireMock refused the mapping: {}",
        added.status()
    );
    let client = harness.a();

    let intent = client
        .payment_intents()
        .create(
            create_params(PaymentMethodType::NotchPay),
            RequestOptions::new(),
        )
        .await
        .context("creating the intent to confirm")?;
    let error = client
        .payment_intents()
        .confirm(
            &intent.id,
            ConfirmPaymentIntentParams::notchpay(MSISDN),
            RequestOptions::new(),
        )
        .await
        .expect_err("a process that answers 503 is not an accepted confirm");
    let (status, _, code, _) = api_error(error);
    assert_eq!(
        (status, code.as_deref()),
        (502, Some("provider_unavailable")),
        "the rail could not be finished with: the outcome is unknown"
    );

    let (charge_id, state, ref_extra, reference) =
        two_step_charge(&harness.pool, &intent.id).await?;
    assert_eq!(state, "submitting", "the recovery state");
    assert_eq!(
        ref_extra,
        Some(serde_json::json!({ "notchpay_reference": format!("trx.test_{reference}") })),
        "committed before the prompt was sent, so the charge can be read by it"
    );
    let answered = Some(vpay_db::provider_requests::STATUS_CODE_NOT_CARRIED_BY_THE_PORT);
    assert_eq!(
        attempts_in_order(&harness.pool, &charge_id).await?,
        vec![
            ("prepare".to_owned(), answered, None),
            (
                "submit".to_owned(),
                None,
                Some("provider_unavailable".to_owned())
            ),
        ],
        "the prepare answered, the prompt not: recovery reads the submit row and polls"
    );

    harness.shutdown().await;
    Ok(())
}

// ------------------------------------------------------ payment-method types
//
// ADR-0029 D6, D7 and D10, and RFC-0008 as revised on 2026-10-23: a confirm
// naming a payment-method type (`mtn_wallet`, `orange_wallet`) is routed to
// the highest-scored rail that can take it, and the decision is committed
// with the charge. The formula is `provisional-1`, a configured weight per
// rail (100 unless `routing.weights` says otherwise), ties to the lower rail
// code. These cases assert the rows, not the response alone, because the
// decision is on no `/v1` object (D10).

/// The configured weight's breakdown for a candidate scoring `points`.
fn scored(rail: &str, points: i64) -> Value {
    serde_json::json!({
        "rail": rail,
        "score": {
            "total": points,
            "parts": [{ "component": "configured_weight", "points": points }],
        },
    })
}

/// A rail the router excluded, and why.
fn excluded(rail: &str, reason: &str) -> Value {
    serde_json::json!({ "rail": rail, "excluded": reason })
}

/// A form `POST` to `{base_url}{path}` as merchant A, answering the status
/// and the JSON body.
///
/// Raw HTTP where the SDK says it cannot go (`docs/sdks/parity.md`, dated
/// 2026-10-23): `ConfirmPaymentIntentParams` names rail codes only, so it
/// sends neither a method-type confirm nor its pin, and the SDK's closed
/// `PaymentMethodType` cannot spell a reserved or unknown type.
///
/// The body is written by hand, brackets bare, as both SDKs write it
/// (`create_payment_intent_body_matches_the_node_sdk_byte_for_byte`):
/// `reqwest`'s `form` would percent-encode them, and `vpay_api::form` treats
/// only a bare bracket as structure, so it would read
/// `payment_method_data%5Btype%5D` as one flat key. Every value sent here is
/// plain ASCII with nothing to encode.
async fn post_form(
    base_url: &str,
    path: &str,
    form: &[(&str, &str)],
) -> anyhow::Result<(u16, Value)> {
    let body = form
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    let response = SealedHttp::new()
        .post(format!("{base_url}{path}"))
        .signed_by(CLIENT_A)
        .header("idempotency-key", uuid::Uuid::new_v4().to_string())
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .with_context(|| format!("POST {path}"))?;
    let status = response.status().as_u16();
    let body = response.json().await.context("the body is JSON")?;
    Ok((status, body))
}

/// `body[key]` as a string, for asserting on an envelope or an object.
fn str_at<'a>(body: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter()
        .try_fold(body, |value, key| value.get(*key))
        .and_then(Value::as_str)
}

/// The rail and method type of the one charge on an intent.
async fn stored_rail_and_type(
    pool: &PgPool,
    payment_intent_id: &str,
) -> anyhow::Result<(String, Option<String>)> {
    sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT provider_code, method_type FROM charges WHERE payment_intent_id = $1",
    )
    .bind(payment_intent_id)
    .fetch_one(pool)
    .await
    .context("reading the charge's rail and method type")
}

/// The intent's own copy of its charge's rail and type (migration `0054`),
/// read from the row rather than off a rendered object.
async fn stored_intent_rail_and_type(
    pool: &PgPool,
    payment_intent_id: &str,
) -> anyhow::Result<(Option<String>, Option<String>)> {
    sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT charge_rail, charge_method_type FROM payment_intents WHERE id = $1",
    )
    .bind(payment_intent_id)
    .fetch_one(pool)
    .await
    .context("reading the intent's charge_rail and charge_method_type")
}

/// Migration `0054`'s invariant, asserted from the database: an intent with
/// a charge carries that charge's `provider_code` and `method_type`, exactly
/// — what `/v1` renders as `payment_method_details`.
async fn assert_the_intent_copies_its_charge(
    pool: &PgPool,
    payment_intent_id: &str,
) -> anyhow::Result<()> {
    let (rail, method_type) = stored_rail_and_type(pool, payment_intent_id).await?;
    assert_eq!(
        stored_intent_rail_and_type(pool, payment_intent_id).await?,
        (Some(rail), method_type),
        "the intent's charge_rail/charge_method_type must be its one charge's, copied in the \
         transaction that opened it"
    );
    Ok(())
}

/// One `routing_decisions` row, in the columns these cases assert on.
#[derive(Debug, sqlx::FromRow)]
struct StoredDecision {
    method_type: String,
    chosen_rail: String,
    pinned_rail: Option<String>,
    considered: Value,
    formula: String,
    config_version: String,
}

/// The decision committed with an intent's charge, if the router made one.
async fn stored_decision(
    pool: &PgPool,
    payment_intent_id: &str,
) -> anyhow::Result<Option<StoredDecision>> {
    sqlx::query_as::<_, StoredDecision>(
        "SELECT d.method_type, d.chosen_rail, d.pinned_rail, d.considered, d.formula, \
         d.config_version \
         FROM routing_decisions d JOIN charges c ON c.id = d.charge_id \
         WHERE c.payment_intent_id = $1",
    )
    .bind(payment_intent_id)
    .fetch_optional(pool)
    .await
    .context("reading the routing decision")
}

/// Every adapter this file's rails need, Notch Pay's included: the
/// shipping crates, on the client both binaries build.
fn three_rail_adapters() -> BTreeMap<String, Box<dyn vpay_provider::ProviderAdapter>> {
    let http = vpay_provider::http::client_with_timeouts(
        vpay_provider::DEFAULT_CONNECT_TIMEOUT,
        vpay_provider::DEFAULT_REQUEST_TIMEOUT,
    )
    .expect("the vendored-roots client builds");
    vpay_api::v1::boot::adapters_by_code(vec![
        Box::new(vpay_adapter_mtn_momo::Adapter::new(http.clone())),
        Box::new(vpay_adapter_orange_money::Adapter::new(http.clone())),
        Box::new(vpay_adapter_notchpay::Adapter::new(http)),
    ])
}

/// Notch Pay on its stub, with the conformance suite's test-marked keys and
/// the one channel setting a rail-code charge uses.
fn notchpay_rail(origin: &str) -> ProviderHost {
    ProviderHost {
        code: "notchpay".to_owned(),
        enabled: true,
        host: HostEntry {
            url: origin.to_owned(),
            label: "notchpay-wiremock".to_owned(),
        },
        settings: BTreeMap::from([("channel".to_owned(), "cm.mobile".to_owned())]),
        callback_url: None,
        currency: "XAF".to_owned(),
        credentials: BTreeMap::from([
            (
                "public_key".to_owned(),
                "stub-public-key-test_0001".to_owned(),
            ),
            (
                "private_key".to_owned(),
                "stub-private-key-test_0002".to_owned(),
            ),
        ]),
        display_name: None,
        callbacks: None,
    }
}

/// A WireMock request pattern for a Notch Pay `process` call on `channel`.
fn notchpay_process_on(channel: &str) -> String {
    serde_json::json!({
        "method": "POST",
        "urlPathPattern": "/payments/trx\\..+",
        "bodyPatterns": [{
            "matchesJsonPath": { "expression": "$.channel", "equalTo": channel },
        }],
    })
    .to_string()
}

#[tokio::test]
async fn a_method_type_confirm_is_routed_and_commits_its_decision_with_the_charge()
-> anyhow::Result<()> {
    let harness = harness().await?;

    let intent = harness
        .a()
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnWallet),
            RequestOptions::new(),
        )
        .await
        .context("an enabled rail serves mtn_wallet in XAF, so the create is accepted")?;
    assert_eq!(intent.payment_method_types, vec!["mtn_wallet".to_owned()]);

    let (status, body) = post_form(
        &harness.base_url,
        &format!("/v1/payment_intents/{}/confirm", intent.id),
        &[
            ("payment_method_data[type]", "mtn_wallet"),
            ("payment_method_data[mtn_wallet][msisdn]", MSISDN),
        ],
    )
    .await?;
    assert_eq!(status, 200, "{body:#}");
    assert_eq!(str_at(&body, &["status"]), Some("processing"));
    assert_eq!(
        body.get("payment_method_types"),
        Some(&serde_json::json!(["mtn_wallet"])),
        "the object still says what the merchant asked for"
    );
    // ADR-0029 D10 as amended on 2026-10-24: the outcome is on `/v1`, the
    // decision record (below) is not.
    assert_eq!(
        body.get("payment_method_details"),
        Some(&serde_json::json!({ "type": "mtn_wallet", "rail": PUSH_RAIL })),
        "a routed charge names the type the payer chose and the rail that won: {body:#}"
    );
    assert!(
        body.get("considered").is_none() && body.pointer("/payment_method_details/score").is_none(),
        "the ranking never reaches the object: {body:#}"
    );

    assert_eq!(
        stored_rail_and_type(&harness.pool, &intent.id).await?,
        (PUSH_RAIL.to_owned(), Some("mtn_wallet".to_owned())),
        "the only rail here serving mtn_wallet took it, and the charge records the network"
    );
    assert_the_intent_copies_its_charge(&harness.pool, &intent.id).await?;
    let decision = stored_decision(&harness.pool, &intent.id)
        .await?
        .context("a routed charge commits with its decision, in one transaction")?;
    assert_eq!(decision.method_type, "mtn_wallet");
    assert_eq!(decision.chosen_rail, PUSH_RAIL);
    assert_eq!(decision.pinned_rail, None);
    assert_eq!(decision.formula, "provisional-1");
    assert!(
        decision.config_version.len() == 16
            && decision
                .config_version
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "16 lowercase hex digits, as the config_version_shape CHECK requires: {}",
        decision.config_version
    );
    assert_eq!(
        decision.considered,
        Value::Array(vec![
            scored(PUSH_RAIL, 100),
            excluded(REDIRECT_RAIL, "does_not_serve"),
        ]),
        "every rail considered, the candidate with its breakdown and the other with its reason"
    );

    harness.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn the_highest_score_wins_a_pin_overrides_it_and_notch_pay_is_told_the_network()
-> anyhow::Result<()> {
    let harness = harness().await?;
    let notchpay = vpay_testkit::containers::start_wiremock(&mappings_dir("notchpay"))
        .await
        .context("the Notch Pay stub container starts")?;
    let notchpay_origin = format!(
        "http://127.0.0.1:{}",
        notchpay
            .get_host_port_ipv4(8080)
            .await
            .context("the Notch Pay stub's mapped port")?
    );

    // Three rails: `mtn_momo` and `notchpay` both serve `mtn_wallet`, and the
    // operator weighs Notch Pay at 300 for it. `orange_wallet` keeps the
    // default 100 on both of its rails.
    let mtn = RailSetup::working(&harness.mtn_url);
    let orange = RailSetup::working(&harness.orange_url);
    let jwks_a = harness.jwks_a.clone();
    let origin = notchpay_origin.clone();
    let served = serve_with_adapters(
        &harness.repositories,
        &harness.server_pem,
        |base_url| {
            let mut config = config_with(base_url, jwks_a, &mtn, &orange);
            config.providers.push(notchpay_rail(&origin));
            config.routing = vpay_config::Routing {
                weights: vec![vpay_config::RoutingWeight {
                    rail: "notchpay".to_owned(),
                    method_type: Some("mtn_wallet".to_owned()),
                    weight: 300,
                }],
            };
            config
        },
        three_rail_adapters,
    )
    .await?;
    let client = harness.client_for(&served.base_url);
    let confirm = |intent_id: String, form: Vec<(&'static str, &'static str)>| {
        let base_url = served.base_url.clone();
        async move {
            post_form(
                &base_url,
                &format!("/v1/payment_intents/{intent_id}/confirm"),
                &form,
            )
            .await
        }
    };
    let create = |method_type: PaymentMethodType| {
        let client = client.clone();
        async move {
            client
                .payment_intents()
                .create(create_params(method_type), RequestOptions::new())
                .await
                .context("creating an intent for a method type this deployment serves")
        }
    };

    // 1. The highest score wins: Notch Pay at 300 over MTN's own API at 100,
    //    and Notch Pay is told the network, `cm.mtn`, not `cm.mobile`.
    let first = create(PaymentMethodType::MtnWallet).await?;
    let (status, body) = confirm(
        first.id.clone(),
        vec![
            ("payment_method_data[type]", "mtn_wallet"),
            ("payment_method_data[mtn_wallet][msisdn]", MSISDN),
        ],
    )
    .await?;
    assert_eq!(status, 200, "{body:#}");
    assert_eq!(str_at(&body, &["status"]), Some("processing"));
    assert_eq!(
        stored_rail_and_type(&harness.pool, &first.id).await?,
        ("notchpay".to_owned(), Some("mtn_wallet".to_owned()))
    );
    assert_eq!(
        body.get("payment_method_details"),
        Some(&serde_json::json!({ "type": "mtn_wallet", "rail": "notchpay" })),
        "the rail that won the ranking: {body:#}"
    );
    assert_the_intent_copies_its_charge(&harness.pool, &first.id).await?;
    let decision = stored_decision(&harness.pool, &first.id)
        .await?
        .context("the routed charge's decision")?;
    assert_eq!(decision.chosen_rail, "notchpay");
    assert_eq!(decision.pinned_rail, None);
    assert_eq!(
        decision.considered,
        Value::Array(vec![
            scored("notchpay", 300),
            scored(PUSH_RAIL, 100),
            excluded(REDIRECT_RAIL, "does_not_serve"),
        ]),
        "ranked by score, the loser kept with its own breakdown"
    );
    assert_eq!(
        stub_requests_matching(&notchpay_origin, &notchpay_process_on("cm.mtn")).await?,
        1,
        "Notch Pay's channel follows the payer's network (RFC-0012 step 8)"
    );

    // 2. A pin wins over the ranking, and is recorded as a pin.
    let second = create(PaymentMethodType::MtnWallet).await?;
    let (status, body) = confirm(
        second.id.clone(),
        vec![
            ("payment_method_data[type]", "mtn_wallet"),
            ("payment_method_data[mtn_wallet][msisdn]", MSISDN),
            ("payment_method_options[mtn_wallet][rail]", PUSH_RAIL),
        ],
    )
    .await?;
    assert_eq!(status, 200, "{body:#}");
    assert_eq!(
        stored_rail_and_type(&harness.pool, &second.id).await?,
        (PUSH_RAIL.to_owned(), Some("mtn_wallet".to_owned()))
    );
    assert_eq!(
        body.get("payment_method_details"),
        Some(&serde_json::json!({ "type": "mtn_wallet", "rail": PUSH_RAIL })),
        "a pinned confirm names the pinned rail: {body:#}"
    );
    assert_the_intent_copies_its_charge(&harness.pool, &second.id).await?;
    let decision = stored_decision(&harness.pool, &second.id)
        .await?
        .context("a pinned confirm is still routed, and still recorded")?;
    assert_eq!(decision.chosen_rail, PUSH_RAIL);
    assert_eq!(decision.pinned_rail.as_deref(), Some(PUSH_RAIL));
    assert_eq!(
        decision.considered,
        Value::Array(vec![
            scored(PUSH_RAIL, 100),
            excluded("notchpay", "not_pinned"),
            excluded(REDIRECT_RAIL, "does_not_serve"),
        ]),
        "the pin is a filter, so the higher-weighted rail is excluded rather than outscored"
    );

    // 3. A pin that cannot take the payment is refused, naming itself, and
    //    is never a fallback to another rail.
    let third = create(PaymentMethodType::MtnWallet).await?;
    let (status, body) = confirm(
        third.id.clone(),
        vec![
            ("payment_method_data[type]", "mtn_wallet"),
            ("payment_method_data[mtn_wallet][msisdn]", MSISDN),
            ("payment_method_options[mtn_wallet][rail]", REDIRECT_RAIL),
        ],
    )
    .await?;
    assert_eq!(status, 400, "{body:#}");
    assert_eq!(
        str_at(&body, &["error", "param"]),
        Some("payment_method_options[mtn_wallet][rail]")
    );
    assert_eq!(charge_count(&harness.pool, &third.id).await?, 0);
    assert_eq!(
        stored_intent_rail_and_type(&harness.pool, &third.id).await?,
        (None, None),
        "a refused pin opened no charge, so the intent names no rail"
    );

    // 4. A tie goes to the lower rail code: `notchpay` before
    //    `orange_money`, both at 100. So this `orange_wallet` payment is a
    //    push through Notch Pay, which is told `cm.orange`.
    let fourth = create(PaymentMethodType::OrangeWallet).await?;
    let (status, body) = confirm(
        fourth.id.clone(),
        vec![
            ("payment_method_data[type]", "orange_wallet"),
            ("payment_method_data[orange_wallet][msisdn]", MSISDN),
        ],
    )
    .await?;
    assert_eq!(status, 200, "{body:#}");
    assert_eq!(str_at(&body, &["status"]), Some("processing"));
    assert_eq!(
        body.get("payment_method_details"),
        Some(&serde_json::json!({ "type": "orange_wallet", "rail": "notchpay" })),
        "{body:#}"
    );
    assert_the_intent_copies_its_charge(&harness.pool, &fourth.id).await?;
    let decision = stored_decision(&harness.pool, &fourth.id)
        .await?
        .context("the orange_wallet decision")?;
    assert_eq!(
        decision.considered,
        Value::Array(vec![
            scored("notchpay", 100),
            scored(REDIRECT_RAIL, 100),
            excluded(PUSH_RAIL, "does_not_serve"),
        ])
    );
    assert_eq!(
        stub_requests_matching(&notchpay_origin, &notchpay_process_on("cm.orange")).await?,
        1
    );

    served.server.abort();
    harness.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn a_type_this_deployment_cannot_take_is_a_400_naming_the_parameter() -> anyhow::Result<()> {
    let harness = harness().await?;
    let create = |method_type: &'static str, currency: &'static str| {
        let base_url = harness.base_url.clone();
        async move {
            post_form(
                &base_url,
                "/v1/payment_intents",
                &[
                    ("amount", "5000"),
                    ("currency", currency),
                    ("payment_method_types[0]", method_type),
                ],
            )
            .await
        }
    };

    // Reserved spellings are refused as reserved, not as unknown: a merchant
    // reading the message learns they are coming, not that they are typos.
    for reserved in ["card", "bank_transfer"] {
        let (status, body) = create(reserved, CURRENCY).await?;
        assert_eq!(status, 400, "{reserved}: {body:#}");
        assert_eq!(
            str_at(&body, &["error", "param"]),
            Some("payment_method_types")
        );
        assert!(
            str_at(&body, &["error", "message"]).is_some_and(|m| m.contains("reserved")),
            "{reserved}: {body:#}"
        );
    }
    let (status, body) = create("paypal_wallet", CURRENCY).await?;
    assert_eq!(status, 400, "{body:#}");
    assert_eq!(
        str_at(&body, &["error", "param"]),
        Some("payment_method_types")
    );
    // A type both rails serve, in a currency neither settles: refused at the
    // create, where a rail code is only refused at the confirm.
    let (status, body) = create("mtn_wallet", "eur").await?;
    assert_eq!(status, 400, "{body:#}");
    assert_eq!(
        str_at(&body, &["error", "param"]),
        Some("payment_method_types")
    );

    // A type the intent was not created with, and options that are not a
    // pin, are refused before any charge exists.
    let intent = harness
        .a()
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnWallet),
            RequestOptions::new(),
        )
        .await?;
    let confirm_path = format!("/v1/payment_intents/{}/confirm", intent.id);
    let (status, body) = post_form(
        &harness.base_url,
        &confirm_path,
        &[
            ("payment_method_data[type]", "orange_wallet"),
            ("payment_method_data[orange_wallet][msisdn]", MSISDN),
        ],
    )
    .await?;
    assert_eq!(status, 400, "{body:#}");
    assert_eq!(
        str_at(&body, &["error", "param"]),
        Some("payment_method_data[type]")
    );
    let (status, body) = post_form(
        &harness.base_url,
        &confirm_path,
        &[
            ("payment_method_data[type]", "mtn_wallet"),
            ("payment_method_data[mtn_wallet][msisdn]", MSISDN),
            ("payment_method_options[mtn_wallet][speed]", "fast"),
        ],
    )
    .await?;
    assert_eq!(status, 400, "{body:#}");
    assert_eq!(
        str_at(&body, &["error", "param"]),
        Some("payment_method_options[mtn_wallet]")
    );
    assert_eq!(charge_count(&harness.pool, &intent.id).await?, 0);

    harness.shutdown().await;
    Ok(())
}

/// RFC-0009 § 5 (Phase A): two `merchant_id`s sharing one `legal_entity` boot,
/// take a payment for each, and record `provider_account_id = 'default'` and
/// each merchant's own `merchant_id`.
#[tokio::test]
async fn two_merchants_of_one_legal_entity_record_default_provider_account_id() -> anyhow::Result<()>
{
    const CLIENT_B: &str = "confirm-rails-b";
    const MERCHANT_B: &str = "merchant-confirm-rails-b";
    const PK_B: &str = "pk_test_confirmrailsmerchantb1";

    ensure_crypto_provider_installed();

    let (_postgres, repositories, pool) = migrated_postgres().await?;
    let mtn = vpay_testkit::containers::start_wiremock(&mappings_dir("mtn"))
        .await
        .context("the MTN stub container starts")?;
    let orange = vpay_testkit::containers::start_wiremock(&mappings_dir("orange"))
        .await
        .context("the Orange stub container starts")?;

    let mtn_url = format!(
        "http://127.0.0.1:{}",
        mtn.get_host_port_ipv4(8080)
            .await
            .context("the MTN stub's mapped port")?
    );
    let orange_origin = format!(
        "http://127.0.0.1:{}",
        orange
            .get_host_port_ipv4(8080)
            .await
            .context("the Orange stub's mapped port")?
    );
    let orange_url = format!("{orange_origin}/orange-money-webpay/dev");

    let (server_pem, _server_jwks) = generate_key();
    let (_pem_a, jwks_a) = generate_key();
    let (_pem_b, jwks_b) = generate_key();

    let mtn_setup = RailSetup::working(&mtn_url);
    let orange_setup = RailSetup::working(&orange_url);
    let jwks_a_for_server = jwks_a.clone();
    let jwks_b_for_server = jwks_b.clone();
    let served = serve(&repositories, &server_pem, |base_url| {
        let mut config = config_with(base_url, jwks_a_for_server, &mtn_setup, &orange_setup);
        config.deployment.legal_entity = Some(vpay_config::LegalEntity {
            id: "acme-sarl".to_owned(),
            name: Some("ACME SARL".to_owned()),
        });
        if let Some(first) = config.merchant_clients.first_mut() {
            first.legal_entity = Some("acme-sarl".to_owned());
        }
        let mut second =
            merchant_client_with_publishable_keys(CLIENT_B, MERCHANT_B, jwks_b_for_server, &[PK_B]);
        second.legal_entity = Some("acme-sarl".to_owned());
        config.merchant_clients.push(second);
        config
    })
    .await?;

    let client_a = vpay_sdk::Client::builder(&served.base_url)
        .credentials(support::sealed::sdk_credentials(CLIENT_A))
        .server_keys(support::sealed::sdk_server_keys())
        .build()?;
    let client_b = vpay_sdk::Client::builder(&served.base_url)
        .credentials(support::sealed::sdk_credentials(CLIENT_B))
        .server_keys(support::sealed::sdk_server_keys())
        .build()?;

    let intent_a = client_a
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await?;
    let confirmed_a = client_a
        .payment_intents()
        .confirm(
            &intent_a.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            RequestOptions::new(),
        )
        .await?;
    assert_eq!(confirmed_a.status, IntentStatus::Processing);

    let intent_b = client_b
        .payment_intents()
        .create(
            create_params(PaymentMethodType::MtnMomo),
            RequestOptions::new(),
        )
        .await?;
    let confirmed_b = client_b
        .payment_intents()
        .confirm(
            &intent_b.id,
            ConfirmPaymentIntentParams::mtn_momo(MSISDN),
            RequestOptions::new(),
        )
        .await?;
    assert_eq!(confirmed_b.status, IntentStatus::Processing);

    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT pi.merchant_id, c.provider_code, c.provider_account_id \
         FROM charges c \
         JOIN payment_intents pi ON pi.id = c.payment_intent_id \
         WHERE pi.id IN ($1, $2) \
         ORDER BY pi.created_at",
    )
    .bind(&intent_a.id)
    .bind(&intent_b.id)
    .fetch_all(&pool)
    .await?;

    assert_eq!(
        rows,
        vec![
            (
                MERCHANT_A.to_owned(),
                PUSH_RAIL.to_owned(),
                vpay_core::DEFAULT_PROVIDER_ACCOUNT_ID.to_owned(),
            ),
            (
                MERCHANT_B.to_owned(),
                PUSH_RAIL.to_owned(),
                vpay_core::DEFAULT_PROVIDER_ACCOUNT_ID.to_owned(),
            ),
        ]
    );

    served.server.abort();
    Ok(())
}

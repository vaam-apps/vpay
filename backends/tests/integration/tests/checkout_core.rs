//! The native checkout sheet's core, run against a real vpay server.
//!
//! `sdks/tauri/tauri-plugin-vpay-checkout/core` (crate `vpay-checkout-core`)
//! draws the payer's sheet on a phone. Its own tests drive it with a fake
//! vpay, which proves the core agrees with itself and nothing about vpay.
//! This file is the other half: the real `vpay_api::router` on a real socket,
//! over a real Postgres, with the shipping MTN adapter talking to a WireMock
//! container, and the core's real `Api` over its real reqwest transport
//! reading the session and confirming the intent as a payer's phone would.
//!
//! ```text
//!   merchant (signed /v1)               payer's phone (core's `Api`, no credential
//!                                        but a publishable key and a client secret)
//!   POST /v1/payment_intents     ->
//!   POST /v1/checkout/sessions   ->  cs_..._secret_...
//!                                    GET  /v1/browser/checkout/sessions/{cs}
//!                                    POST /v1/browser/payment_intents/{pi}/confirm
//!                                    GET  /v1/browser/payment_intents/{pi}
//! ```
//!
//! Two sessions are exercised, because a deployment offers mobile money in
//! two spellings: a payment-method type (`mtn_wallet`, which the router turns
//! into a rail, ADR-0029) and a rail code (`mtn_momo`).

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde_json::Value;
use testcontainers::{ContainerAsync, GenericImage};
use testcontainers_modules::postgres::Postgres as PostgresImage;
use vpay_checkout_core::api::{Api, ApiError};
use vpay_checkout_core::transport::ReqwestTransport;
use vpay_config::{CheckoutConfig, Config, CurrencyEntry, Deployment, HostEntry, ProviderHost};

mod support;
use support::sealed::SealedHttp;
use support::{
    ensure_crypto_provider_installed, generate_key, merchant_client_with_checkout,
    migrated_postgres, serve,
};

const CLIENT: &str = "acme-cameroon";
const MERCHANT: &str = "acme-cameroon-tenant";
const PK: &str = "pk_test_acmecameroonsandbox01";
const ORIGIN: &str = "https://shop.acme.example";
const CHECKOUT_BASE: &str = "https://checkout.vpay.test";
const SUCCESS_URL: &str = "https://shop.acme.example/ok?sid={CHECKOUT_SESSION_ID}";
const CANCEL_URL: &str = "https://shop.acme.example/cancel";
const AMOUNT: i64 = 1000;
/// A documentation MSISDN nothing stubs, so the rail answers its catch-all `202`.
const MSISDN: &str = "237670000000";

struct Harness {
    _postgres: ContainerAsync<PostgresImage>,
    _mtn: ContainerAsync<GenericImage>,
    server: tokio::task::JoinHandle<()>,
    base_url: String,
}

fn mtn_mappings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance/wiremock/mtn")
}

fn config(base_url: &str, mtn_url: &str, jwks: Value) -> Config {
    Config {
        deployment: Deployment {
            name: "checkout-core".to_owned(),
            livemode: false,
            public_base_url: base_url.to_owned(),
            surfaces: None,
            legal_entity: None,
        },
        providers: vec![ProviderHost {
            code: "mtn_momo".to_owned(),
            enabled: true,
            host: HostEntry {
                url: mtn_url.to_owned(),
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
        merchant_clients: vec![merchant_client_with_checkout(
            CLIENT,
            MERCHANT,
            jwks,
            &[PK],
            &[ORIGIN],
        )],
        webhooks: vpay_config::WebhookPolicy::default(),
        checkout: CheckoutConfig {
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

async fn harness() -> anyhow::Result<Harness> {
    ensure_crypto_provider_installed();
    let (postgres, repositories, _pool) = migrated_postgres().await?;
    let mtn = vpay_testkit::containers::start_wiremock(&mtn_mappings())
        .await
        .context("the MTN stub container starts")?;
    let mtn_url = format!(
        "http://127.0.0.1:{}",
        mtn.get_host_port_ipv4(8080)
            .await
            .context("the MTN stub's mapped port")?
    );
    let (server_pem, _) = generate_key();
    let (_pem, jwks) = generate_key();
    let served = serve(&repositories, &server_pem, |base_url| {
        config(base_url, &mtn_url, jwks)
    })
    .await?;
    Ok(Harness {
        _postgres: postgres,
        _mtn: mtn,
        server: served.server,
        base_url: served.base_url,
    })
}

/// A merchant creating a hosted checkout session the way a merchant's server
/// does: a payment intent offering `method`, then a session on it. Returns the
/// session's `client_secret`, the only thing a payer's phone is handed.
async fn hosted_session(h: &Harness, method: &str) -> anyhow::Result<String> {
    let intent: Value = SealedHttp::new()
        .post(format!("{}/v1/payment_intents", h.base_url))
        .signed_by(CLIENT)
        .header("idempotency-key", uuid::Uuid::new_v4().to_string())
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!(
            "amount={AMOUNT}&currency=xaf&payment_method_types[0]={method}"
        ))
        .send()
        .await
        .context("creating a payment intent")?
        .json()
        .await?;
    let intent_id = intent
        .get("id")
        .and_then(Value::as_str)
        .with_context(|| format!("an intent id: {intent:#}"))?;
    let response = SealedHttp::new()
        .post(format!("{}/v1/checkout/sessions", h.base_url))
        .signed_by(CLIENT)
        .header("idempotency-key", uuid::Uuid::new_v4().to_string())
        .form(&[
            ("payment_intent", intent_id),
            ("ui_mode", "hosted"),
            ("success_url", SUCCESS_URL),
            ("cancel_url", CANCEL_URL),
        ])
        .send()
        .await
        .context("creating a checkout session")?;
    let status = response.status().as_u16();
    let body: Value = response.json().await?;
    anyhow::ensure!(status == 201, "creating a session: {body:#}");
    body.get("client_secret")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .with_context(|| format!("a session client_secret: {body:#}"))
}

/// Reads the session and confirms the way the sheet does once the payer has
/// picked `method` and typed a number, asserting the intent moves on.
async fn pay_with(h: &Harness, method: &str) -> anyhow::Result<()> {
    let secret = hosted_session(h, method).await?;
    let transport = ReqwestTransport::new().map_err(|_| anyhow::anyhow!("transport"))?;
    let api = Api {
        transport: &transport,
        base_url: &h.base_url,
        key: PK,
    };

    let session = api
        .read_session(&secret)
        .await
        .map_err(|e| anyhow::anyhow!("read_session: {e:?}"))?;
    let rails = session.rails.context("the session lists its rails")?;
    let rail = rails
        .iter()
        .find(|r| r.code == method)
        .with_context(|| format!("the session offers `{method}`"))?;
    assert_eq!(rail.flow, "push");
    assert!(rail.fields.iter().all(|f| f.kind == "phone"));
    let intent_secret = session
        .payment_intent
        .client_secret
        .context("the session's intent carries its client_secret")?;

    let confirmed = api
        .confirm(&intent_secret, &rail.code, MSISDN)
        .await
        .map_err(|e| anyhow::anyhow!("confirm: {e:?}"))?;
    assert_eq!(confirmed.status, "processing");

    let read = api
        .read_intent(&intent_secret)
        .await
        .map_err(|e| anyhow::anyhow!("read_intent: {e:?}"))?;
    assert_eq!(read.status, "processing");

    // A payer who taps twice is refused, and the refusal keeps its reason.
    match api.confirm(&intent_secret, &rail.code, MSISDN).await {
        Err(ApiError::Rejected(Some(code))) => assert_eq!(code, "invalid_state"),
        other => panic!("a second confirm must be a coded refusal, got {other:?}"),
    }
    Ok(())
}

#[tokio::test]
async fn the_core_pays_a_payment_method_type_session_against_a_real_vpay() -> anyhow::Result<()> {
    let h = harness().await?;
    let result = pay_with(&h, "mtn_wallet").await;
    h.server.abort();
    result
}

#[tokio::test]
async fn the_core_pays_a_rail_code_session_against_a_real_vpay() -> anyhow::Result<()> {
    let h = harness().await?;
    let result = pay_with(&h, "mtn_momo").await;
    h.server.abort();
    result
}

//! The shared adapter conformance suite.
//!
//! ONE suite, parameterised over every adapter. Adding a rail means making this
//! pass — not writing a new suite. That is the real test of whether the
//! provider port is a port or just a folder.
//!
//! STATUS: every case in this file runs. Nothing here is `#[ignore]`d — the
//! wire-level cases were ignored only while `mtn_momo`'s and `orange_money`'s
//! `submit`/`query_status`/`parse_callback` were `NotImplemented` tokens, and
//! Step 3 built them. A test is ignored in this repo only while the behaviour
//! it describes is unbuilt (`cargo xtask verify-ignored` holds the count at zero for
//! this suite), so a green run here means these assertions were made against a
//! real container, not skipped. The refund cases are the newest example and
//! the one worth knowing about. `mtn_momo::refund` kept a `NotImplemented`
//! token until 2026-09-15, when MTN's Disbursements `transfer` call was
//! written (RFC-0003 § 5) — so the MTN cases now drive a real call at a real
//! stub rather than asserting a token. **They prove the adapter, not the
//! rail**: nothing in this repository has ever called MTN's Disbursements
//! product and a stub faithful to MTN's documentation but not to MTN would
//! pass every one. `orange_money::refund` is still a `NotImplemented` token,
//! since 2026-09-15, because an Orange refund is an outbound transfer this
//! repository has no specification for (RFC-0003 § 5), and
//! [`a_rail_without_the_refund_capability_answers_unsupported`] asserts
//! exactly that — never `Unsupported` — rather than being ignored for it.
//! See `docs/status.md`.
//!
//! The wire-level cases were written *before* the adapters, deliberately: this
//! file was the specification the MTN and Orange implementers coded against,
//! and a specification that is only written after the fact is a description.
//!
//! # How a rail is stubbed
//!
//! A real `wiremock/wiremock` container per rail, started by
//! `vpay_testkit::containers::start_wiremock` from the same
//! `wiremock/{rail}/mappings` directory `compose.yml` bind-mounts
//! (ADR-0006: a stub rail is a WireMock *host in configuration*, reached over
//! HTTP exactly as a real rail is). The Rust `wiremock` crate — an in-process
//! double that would replace the adapter's own transport — must never appear
//! in this package's manifest.
//!
//! # The mapping contract each rail must satisfy
//!
//! Every case below selects its stubbed response by *reference*: MTN matches
//! it on the `X-Reference-Id` header, Orange on the body's `order_id` (which
//! is `ChargeRef::reference_id` rendered as a string, per
//! `docs/flows/adapter-orange-money.md`), and Notch Pay on the initialize
//! body's `reference` and, since 2026-10-21, the `trx.test_{reference}` its
//! stub mints for the process and read paths (`docs/flows/adapter-notchpay.md`).
//! So every rail's mapping directory stubs the *same* UUIDs, and adding a
//! rail means adding one mappings directory and one row per table function
//! rather than editing a case — which is what `notchpay` did on 2026-10-20,
//! with one suite change RFC-0010 section 8 had named in advance
//! ([`callback_url_pattern`] became an `Option`):
//!
//! | constant | what the rail's mappings must do |
//! |---|---|
//! | [`REF_ACCEPTED`] | accept the submit (MTN 202, Orange 201 with a `pay_token` + `payment_url`) |
//! | [`REF_DUPLICATE`] | report the reference as already existing, twice, and *name the same payment* both times — a push rail with no key material at all (MTN 409 `RESOURCE_ALREADY_EXIST`), a redirect rail with the token it already minted for that reference. A redirect rail's pair must be a WireMock **scenario**, so the second answer is served by a mapping that could have differed (Orange: `webpayment.json`'s `orange-duplicate-order`) |
//! | [`REF_UNKNOWN`] | answer the status query with 404 |
//! | [`REF_UNAVAILABLE`] | answer the status query 503 |
//! | [`REF_SLOW`] | answer the status query after a `fixedDelayMilliseconds` well above [`SHORT_REQUEST_TIMEOUT`] |
//! | [`REF_SCENARIO`] | a WireMock scenario: first status query `PENDING`, second `SUCCESSFUL` |
//! | [`REF_REDIRECT`] | answer the **submit** `307` with `Location: `[`REDIRECT_TARGET`], and stub that path with the rail's *accepted* answer |
//! | [`REF_HUGE`] | answer the status query `200` with a valid body padded past [`vpay_provider::http::MAX_RAIL_BODY_BYTES`] |
//! | each rail's decline table | answer the status query with that rail's documented failure reason |
//!
//! The account-holder cases (issue #47) are the one family that steers on a
//! **payer reference** rather than on a charge reference, because
//! `ProviderAdapter::account_holder_name` takes no charge at all — it is a
//! stateless read of a number. A rail that declares
//! [`Capabilities::supports_account_holder_lookup`] must stub, on whatever
//! endpoint its own protocol documents:
//!
//! | constant | what the rail's mappings must do |
//! |---|---|
//! | [`MSISDN_REGISTERED`] | name a holder |
//! | [`MSISDN_UNREGISTERED`] | report that it has no record — the rail's own "not found" |
//! | [`MSISDN_SLOW`] | answer after a `fixedDelayMilliseconds` well above [`SHORT_REQUEST_TIMEOUT`] |
//! | [`MSISDN_HUGE`] | answer with a valid body padded past [`vpay_provider::http::MAX_RAIL_BODY_BYTES`] |
//! | [`MSISDN_FULL_OF_PII`] | answer with a **named** holder buried in as much other personal data as the rail could plausibly carry |
//!
//! A rail that declares the capability `false` stubs none of them: every one
//! of those cases asserts [`ProviderError::Unsupported`] for it instead, out
//! of the same shared body, so "Orange has no such API" is checked rather
//! than skipped.
//!
//! and each rail supplies one `ProviderConfig` whose credentials are wrong, to
//! prove a credential failure is not reported as a payer's problem.
//!
//! # What a conformance charge stands for
//!
//! [`Rail::charge`] builds the [`ChargeRef`] every case operates on, and it is
//! deliberately not an *empty* charge: it stands in for a charge whose `submit`
//! has already run, because that is the only kind of charge a `query_status`
//! ever sees in production. So it carries the key material that rail's `submit`
//! would have returned, from the per-rail table [`submitted_key_material`],
//! and a `payer_ref` selected by capability:
//!
//! - a **push** rail prompts the payer's own instrument, so it needs a
//!   `payer_ref`. MTN is addressed by the reference we generated and carries
//!   nothing else; Notch Pay is addressed by the `trx.…` *it* returned at
//!   initialize, so `ref_extra` carries a `notchpay_reference` (since
//!   2026-10-21; until then the table was chosen by flow, push meaning
//!   empty).
//! - a **redirect** rail is addressed by the token *it* returned at submit —
//!   the rail will not answer for our reference alone — so `ref_extra` carries
//!   a `pay_token`.
//!
//! Handing a rail addressed by its own token a charge with none is not a
//! "reference the rail has never heard of": it is key material we lost for a
//! charge the rail may well have settled, which is why the adapters answer
//! `ProviderError::NeedsReconciliation` (`Config` until 2026-10-23,
//! vaam-apps/vpay#313) and never `ChargeStatus::NotFound`
//! (`docs/flows/crash-safety.md`). Seeding it here keeps
//! [`not_found_is_never_on_its_own_a_failure`] a test of the rail's 404 and
//! not an accidental test of our own missing-token branch — that branch has
//! its own unit test in each adapter crate.
//!
//! `return_url` is the one field [`Rail::charge`] deliberately does **not**
//! select by capability: every conformance charge carries one, push rail
//! included. The core fills it for any charge whose merchant sent one and
//! leaves it to the *adapter* to decide whether its rail has a use for it (D2
//! of `docs/plans/2026-09-04-step9-hosted-checkout.md`). A push rail's case
//! would be vacuous if the field were `None` — "MTN sent no return URL"
//! proves nothing when there was none to send — so
//! [`the_submit_tells_the_rail_where_to_send_the_payer_back`] hands both
//! rails the same URL and asserts that only the redirect rail's wire carries
//! it.
//!
//! Only `pay_token`. Orange's `submit` also returns a `notif_token`, but no
//! adapter call *reads* one from a `ChargeRef` — it arrives on the inbound
//! notification and is checked there, and `parse_callback` takes a body, not a
//! charge. Seeding one here would put a value in front of the assertions that
//! nothing under test consumes, which is how a suite starts describing a
//! contract it does not check.
//!
//! No stub selects on the token's *value* (see the header comment in
//! `wiremock/orange/mappings/transactionstatus.json`), so the seeded value only
//! has to be present and non-blank; it is derived from the reference so a
//! captured request body says which case sent it. A rail that did key its
//! status read on an opaque token would need its cases to `submit` first, and
//! the day one is added, this is the helper that has to change.

// `clippy.toml`'s `allow-expect-in-tests` covers `#[test]` bodies and
// `#[cfg(test)]` modules; the helpers below sit at the top level of an
// integration-test crate, which clippy does not treat as "in test". The same
// crate-level allow the integration suite carries, for the same reason: a
// failing assertion SHOULD panic, that is how a test reports (ADR-0007).
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rstest::rstest;
use testcontainers::{ContainerAsync, GenericImage};
use uuid::Uuid;
use vpay_core::{Currency, FailureCode, Money, ProviderFlow};
use vpay_provider::{
    CallbackCheck, CallbackRequest, CallbackUrlMode, CallbackVerdict, Capabilities, ChargeRef,
    ChargeStatus, EndpointCheck, EndpointState, PriorSubmits, ProviderAdapter, ProviderConfig,
    ProviderError, RefundDestination, RefundTarget, SubmitSteps, Submitted,
};
use vpay_testkit::containers::start_wiremock;

/// The rails this workspace ships, as the *only* place a rail's name
/// appears in a test body. Everything else branches on capability values, per
/// ADR-0002.
///
/// `NotchPay` since 2026-10-20 (RFC-0012 step 3). Its row proves the adapter
/// against a stub transcribed from Notch Pay's `openapi.yaml` 2.1.0, and
/// nothing about Notch Pay. This suite never calls it; the sandbox was called
/// through the adapter on 2026-10-21 (RFC-0012 step 5), from a runbook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RailUnderTest {
    MtnMomo,
    OrangeMoney,
    NotchPay,
}

fn adapters() -> Vec<Box<dyn ProviderAdapter>> {
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    vec![
        Box::new(vpay_adapter_mtn_momo::Adapter::new(http.clone())),
        Box::new(vpay_adapter_orange_money::Adapter::new(http.clone())),
        Box::new(vpay_adapter_notchpay::Adapter::new(http)),
    ]
}

// ---------------------------------------------------------------------------
// Capability-level cases. These run: they need no rail, only the port.
// ---------------------------------------------------------------------------

/// Proves no adapter advertises partial refunds without refunds — a pair the
/// core branches on and would never be able to satisfy. Needs no rail: it is a
/// statement about what the port *declares*, and it is checked for every
/// adapter in the workspace, so a rail added tomorrow is covered without
/// touching this file.
///
/// # This absorbed `refund_is_refused_when_the_capability_is_absent`
///
/// That case asserted the same implication behind an
/// `if !supports_refunds` guard, and on 2026-09-15 RFC-0003 § 5 flipped
/// `orange_money` — the workspace's last rail declaring `false` — so its whole
/// body stopped executing. It was deleted on review the same day rather than
/// documented in place: a case that runs and asserts nothing is the shape
/// `CLAUDE.md` names, and this one reached it by drift rather than by intent.
///
/// **No rule was retired, which is the only reason deleting it was safe.**
/// This case holds the same implication unconditionally, on every rail, with
/// no guard to go dead. `partial_refunds_imply_refunds` in `vpay-provider`
/// pins that [`Capabilities::is_coherent`] actually refuses the bad pair, so
/// this cannot pass by the helper being weakened, and
/// `partial_refunds_without_refunds_is_rejected_by_the_database` in
/// `postgres_smoke.rs` proves migration `0002`'s CHECK fires on the same
/// pair. The deleted case was a strict subset of the three.
#[test]
fn every_adapter_declares_coherent_capabilities() {
    for a in adapters() {
        let c: Capabilities = a.capabilities();
        assert!(
            c.is_coherent(),
            "{}: partial refunds without refunds",
            a.code()
        );
        // RFC-0014 § 2: a check on a rail that never calls back is one boot
        // refuses (`ConfigError::IncoherentCallbackCheck`).
        assert!(
            c.callback_check_is_coherent(),
            "{}: a callback check without delivers_callbacks",
            a.code()
        );
    }
}

/// Every rail declares the payment-method types it serves (ADR-0029 D6,
/// RFC-0008 as revised on 2026-10-23), and the declarations are exactly the
/// vocabulary table in `docs/plans/2026-10-23-method-type-routing.md`.
///
/// Coherent means at least one: boot refuses an enabled rail serving none
/// (`ConfigError::RailServesNoMethodType`). Exact, because the router reads
/// nothing else to decide which rail may take an `mtn_wallet` payment: a rail
/// that stopped declaring a type would silently drop out of every routed
/// confirm for it, and one that started would join them unreviewed.
#[test]
fn every_adapter_declares_the_method_types_it_serves() {
    let served: BTreeMap<&str, Vec<&str>> = adapters()
        .iter()
        .map(|a| {
            let c = a.capabilities();
            assert!(
                c.method_types_are_coherent(),
                "{}: declares no payment-method type",
                a.code()
            );
            (
                a.code(),
                c.method_types.iter().map(|t| t.as_wire_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        served,
        BTreeMap::from([
            ("mtn_momo", vec!["mtn_wallet"]),
            ("notchpay", vec!["mtn_wallet", "orange_wallet"]),
            ("orange_money", vec!["orange_wallet"]),
        ])
    );
}

/// **Every shipping rail's `refund_destination` agrees with what its
/// `parse_destination` does** — a `Required` rail has overridden it, an
/// `Origin` rail has left the port's `Unsupported` alone.
///
/// # What this case was, and what it cost to relax
///
/// Until 2026-10-17 this was
/// `no_shipping_rail_returns_a_refund_to_the_paying_instrument`, and it
/// asserted a fact rather than a rule: every rail this workspace ships
/// declared [`RefundDestination::Required`]. The fact was load-bearing.
/// `vpay_api::v1::refunds::resolve_destination` refuses a `destination` sent
/// to an `Origin` rail, and merging that arm into the one above it —
/// `(Origin, _) => Ok(None)`, which accepts the payee and silently drops it —
/// compiled and failed **exactly one** test in the workspace, a unit test on
/// a hand-written fake (measured 2026-09-16). A fixture `Origin` rail was
/// refused here, and still is: this suite parameterises over the rails that
/// actually ship, and a rail that ships nowhere would make every case here
/// answer a question about a fake. So the case pinned the premise and its
/// message named three debts to pay before an `Origin` rail could be
/// admitted.
///
/// **Paid on 2026-10-17 (RFC-0010 § 7, step 1)**, which is the only reason
/// this assertion changed:
///
/// 1. `an_origin_rail_refuses_a_destination_through_the_route` in
///    `backends/tests/integration/tests/refunds.rs` sends a `destination` to
///    an `Origin` rail through `POST /v1/refunds`, against a real Postgres
///    and the real handler, and asserts the `400`, the parameter, the error
///    type, that no row was written and that the rail was never asked;
/// 2. `a_refund_without_a_destination_succeeds_on_an_origin_rail_and_names_the_payment`,
///    beside it, drives the `Ok` arm — and holds the core change that came
///    with it: the refund's `ChargeRef::ref_extra` carries the charge's
///    `provider_txn_id`, which a rail that refunds by naming the payment
///    cannot do without;
/// 3. RFC-0003 § 1 says so, in a dated note.
///
/// The `Origin` rail those two cases drive lives in that test binary and
/// nowhere else, for ADR-0006's reason; it is not this suite's, and this
/// suite's `adapters()` still builds only what ships. What survives here is
/// the rule the fact was standing in for, checked on every shipping rail and
/// on the next one without touching this file: a rail's declaration and its
/// parser must agree. `a_required_rail_parses_its_own_destination` holds the
/// `Required` half in depth; this case holds both halves in one line each,
/// so that the first `Origin` rail (RFC-0010) is admitted by it rather than
/// fought by it.
///
/// Added by review, 2026-09-16; rewritten 2026-10-17.
/// `a_destination_is_offered_exactly_when_the_capability_demands_one` is the
/// neighbouring case that pins this file's own `Origin` branch.
#[test]
fn every_shipping_rails_refund_destination_agrees_with_its_parser() {
    let mut payee = serde_json::Map::new();
    payee.insert(
        "msisdn".to_owned(),
        serde_json::Value::String(REFUND_PAYEE.to_owned()),
    );

    for a in adapters() {
        let parsed = a.parse_destination(&payee);
        match a.capabilities().refund_destination {
            RefundDestination::Required => assert!(
                !matches!(parsed, Err(ProviderError::Unsupported)),
                "{} declares RefundDestination::Required and takes the port's default \
                 `parse_destination`. A rail that refunds by transfer owns its payee's wire \
                 shape; see `a_required_rail_parses_its_own_destination`.",
                a.code()
            ),
            RefundDestination::Origin => assert!(
                matches!(parsed, Err(ProviderError::Unsupported)),
                "{} declares RefundDestination::Origin and parses a destination anyway. A \
                 rail that returns money to the instrument that paid has no payee to parse, \
                 and the core never calls this on it; an override here is a payee invented \
                 for a refund nobody nominated one for.",
                a.code()
            ),
        }
    }
}

/// Proves the code a `ProviderConfig` selects an adapter by is unambiguous.
/// Two rails sharing one would route a merchant's charges to whichever the
/// registry happened to insert last, silently and per-deployment.
#[test]
fn adapter_codes_are_unique() {
    let mut codes: Vec<_> = adapters().iter().map(|a| a.code()).collect();
    codes.sort_unstable();
    let before = codes.len();
    codes.dedup();
    assert_eq!(before, codes.len(), "duplicate adapter codes: {codes:?}");
}

/// Proves `parse_callback` fails closed on a body carrying no identifiers.
/// `{}` is the shape of an unauthenticated POST from anyone who can reach the
/// callback URL, and an `Ok` would hand the reconciler a charge reference the
/// adapter invented. Either a real parse error or a `NotImplemented` token is
/// acceptable — what is refused is a plausible success.
#[test]
fn unimplemented_operations_never_fabricate_success() {
    for a in adapters() {
        match a.parse_callback(b"{}") {
            Err(ProviderError::NotImplemented(_)) => {}
            Err(_) => {}
            Ok(_) => panic!("{}: parse_callback returned Ok from a stub", a.code()),
        }
    }
}

// ---------------------------------------------------------------------------
// Wire-level cases, against a real WireMock container per rail.
//
// These were `#[ignore]`d while the adapters were `NotImplemented` tokens, so
// a green `cargo nextest run` never implied they had passed. Step 3 removed
// the tokens, so the same change removed the `#[ignore]`s and dropped this
// suite's `expected_ignored` to zero: an ignored test here would now be
// hiding a regression rather than declaring an absence, and `cargo xtask
// verify-ignored` fails if the count and the recipe disagree.
//
// Each case runs twice, once per rail, against that rail's own stub container.
// Nothing below branches on `RailUnderTest` inside a test body — rail
// differences are either capability values (`flow`, `supports_refunds`) or
// table data (`documented_declines`, `documented_callback_body`). If a case
// ever needs `if rail == MtnMomo` to pass, the port has leaked and that is the
// finding, not the fix.
// ---------------------------------------------------------------------------

/// A submit the rail accepts.
const REF_ACCEPTED: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0202);
/// A reference the rail has already seen — a duplicate submit.
const REF_DUPLICATE: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_00dd);
/// A reference the rail has no record of.
const REF_UNKNOWN: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0404);
/// A reference whose status query the rail answers 503.
const REF_UNAVAILABLE: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_05aa);
/// A reference whose status query the rail answers *slowly*.
const REF_SLOW: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0560);
/// A reference under a WireMock scenario: `PENDING`, then `SUCCESSFUL`.
const REF_SCENARIO: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0ce0);
/// A reference whose **submit** the rail answers with a `307` redirect.
const REF_REDIRECT: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0302);
/// A reference whose status query the rail answers with an oversized body.
const REF_HUGE: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0b16);
/// Notch Pay only: a `complete` read whose `amounts.total` is short of the
/// charge, transcribed from the sandbox's 2026-10-21 "insufficient funds"
/// read. In the decline block's range, past every rail's decline rows.
const REF_SHORT_COLLECTION: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0f10);

// The account-holder family (issue #47). Digits only, all of them, and that
// is not cosmetic: `GET /v1/account_holders` validates Cameroon E.164
// server-side, so a hex-lettered steering number of the kind
// `requesttopay.json` uses could never reach this port method from the API.
// A conformance suite that steered on one would be exercising a path no
// caller has.

/// A number the rail knows and will name a holder for.
const MSISDN_REGISTERED: &str = "237600000200";
/// A number the rail has no record of.
const MSISDN_UNREGISTERED: &str = "237600000404";
/// A number whose lookup the rail answers *slowly* — past
/// [`SHORT_REQUEST_TIMEOUT`].
const MSISDN_SLOW: &str = "237600000560";
/// A number whose lookup the rail answers with an oversized body.
const MSISDN_HUGE: &str = "237600000616";
/// A number whose holder the rail describes in far more detail than a name.
const MSISDN_FULL_OF_PII: &str = "237600000700";

/// The name [`MSISDN_REGISTERED`]'s holder is registered under, as the
/// mapping spells it.
const REGISTERED_HOLDER_NAME: &str = "David Mbarga";

/// Everything [`MSISDN_FULL_OF_PII`]'s body carries **besides** the name,
/// each of which must be absent from the returned value and from every log
/// line the call produced.
///
/// A list rather than one string, because the failure this guards against is
/// partial: an adapter that projected `given_name`, `family_name` *and*
/// `birthdate` would pass a test that only looked for an address.
const PERSONAL_DATA_THE_RAIL_SENDS: [&str; 8] = [
    "1988-04-17",
    "en_CM",
    "FEMALE",
    "ACTIVE",
    "mtn-customer-9f2c41",
    "amina.nkeng@example.test",
    "12 Avenue Kennedy, Yaounde",
    "CM-ID-0099887766",
];

/// The name that body *does* carry, kept apart from the list above because
/// the two assertions differ: this one must reach the caller and must not
/// reach a log.
const PII_HOLDER_NAME: &str = "Amina Nkeng";

/// The same name as the **two halves the rail sends it in**, which is the
/// only form in which it can actually leak.
///
/// Asserting on [`PII_HOLDER_NAME`] alone was a hole, found by mutation on
/// 2026-09-06: a `tracing::debug!(?parsed)` of the adapter's wire type
/// printed `given_name: Some("Amina"), family_name: Some("Nkeng")` — the
/// name, in an operator's log — and the joined string it greps for never
/// appeared, so the case passed. The adapter joins the halves; MTN never
/// sends them joined, so a leak is a leak of the halves.
const PII_HOLDER_NAME_HALVES: [&str; 2] = ["Amina", "Nkeng"];

/// Where the core says this charge's payer goes when a rail's page is done
/// with them — the merchant's own site here, which is the case that closes
/// browser-checkout's D4.
///
/// A URL on nobody's real domain, and deliberately *not* under the stub's own
/// origin: it has to be visibly not-vpay's, so a rail (or an adapter) that
/// substituted the callback URL or the base URL would fail on the value
/// rather than pass on a coincidence.
const RETURN_URL: &str = "https://shop.example/order/1234/return";

/// Where [`REF_REDIRECT`]'s `Location` points, on the rail's own stub.
///
/// Both rails' mappings stub this path with the answer that means *accepted*,
/// so a followed redirect fails [`redirects_are_refused_and_never_followed`]
/// twice over: once because `submit` would return `Ok`, and once because the
/// request would appear in the stub's journal.
const REDIRECT_TARGET: &str = "/__never-followed/00000000-0000-0000-0000-000000000302";

/// The request deadline the timeout case asks for. Two orders of magnitude
/// below the delay its mapping must impose, so the assertion is about the
/// deadline firing and not about a slow CI machine.
const SHORT_REQUEST_TIMEOUT: Duration = Duration::from_millis(100);

/// Everything a case needs to talk to one rail: the adapter, a
/// [`ProviderConfig`] pointing at that rail's freshly started stub, and the
/// container itself — which must stay alive for the duration of the test,
/// because dropping it stops and removes the stub.
struct Rail {
    /// Which rail this is, for the per-rail data tables only
    /// ([`submitted_key_material`] among them); never branched on in a case.
    under_test: RailUnderTest,
    adapter: Box<dyn ProviderAdapter>,
    config: ProviderConfig,
    /// `http://127.0.0.1:{mapped port}` — the stub's origin, which is *not*
    /// derivable from `config.base_url` (Orange's carries a path prefix).
    /// Only [`requests_recorded_for`] uses it, to reach the admin API.
    stub_origin: String,
    /// Held, not read. `ContainerAsync::drop` stops the container.
    _container: ContainerAsync<GenericImage>,
}

impl Rail {
    /// A submit as the core makes it (ADR-0032): on a
    /// [`SubmitSteps::PrepareThenSubmit`] rail, `prepare` first, from the
    /// charge with none of the rail's key material — as `vpay-api`'s confirm
    /// opens it — then `submit` with what `prepare` returned; on a
    /// [`SubmitSteps::One`] rail, `submit` alone. Branched on the capability,
    /// never on the rail.
    ///
    /// `prepare`'s refusal is returned as the submit's would be: it is the
    /// answer the confirm gives the merchant either way.
    async fn submit_as_the_core(&self, charge: &ChargeRef) -> Result<Submitted, ProviderError> {
        let charge = match self.adapter.capabilities().submit_steps {
            SubmitSteps::One => charge.clone(),
            SubmitSteps::PrepareThenSubmit => {
                let mut opened = charge.clone();
                opened.ref_extra.clear();
                let ref_extra = self
                    .adapter
                    .prepare(&opened, &self.config, PriorSubmits::None)
                    .await?;
                ChargeRef {
                    ref_extra,
                    ..opened
                }
            }
        };
        self.adapter.submit(&charge, &self.config).await
    }

    /// A charge on this rail as it looks *after* `submit` — see "What a
    /// conformance charge stands for" in the module doc for why that is the
    /// right stand-in, and why the redirect branch below is not optional.
    fn charge(&self, reference_id: Uuid) -> ChargeRef {
        let flow = self.adapter.capabilities().flow;
        ChargeRef {
            reference_id,
            method_type: None,
            amount: Money::new(5_000, self.config.currency).expect("non-negative"),
            payer_ref: match flow {
                // A push rail prompts a payer's own instrument, so it needs
                // one; a redirect rail authenticates the payer itself and may
                // never learn who they are.
                ProviderFlow::Push => Some("237600000000".to_owned()),
                ProviderFlow::Redirect => None,
            },
            // Whatever this rail's `submit` returns as key material: see
            // [`submitted_key_material`]. Selected by rail, not by flow, since
            // 2026-10-21: Notch Pay is a push rail addressed by its own token.
            ref_extra: submitted_key_material(self.under_test, reference_id),
            // Not selected by flow, unlike the two fields above — see "What a
            // conformance charge stands for" in the module doc.
            return_url: Some(RETURN_URL.to_owned()),
        }
    }
}

/// Where a rail's WireMock mappings live: the same directories `compose.yml`
/// bind-mounts, so a mapping fixed for the compose stack is fixed for CI too.
fn mappings_dir(rail: RailUnderTest) -> PathBuf {
    let dir = match rail {
        RailUnderTest::MtnMomo => "mtn",
        RailUnderTest::OrangeMoney => "orange",
        RailUnderTest::NotchPay => "notchpay",
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("wiremock")
        .join(dir)
}

/// Starts `rail`'s stub and builds the adapter and configuration that point at
/// it.
///
/// `credentials` is a parameter rather than a constant so one shared helper
/// serves both the "everything is configured correctly" cases and the
/// bad-credentials case — the latter is the same rail, same stub, one wrong
/// value, which is exactly how it happens in production.
async fn start(rail: RailUnderTest, credentials: Credentials, request_timeout: Duration) -> Rail {
    let container = start_wiremock(&mappings_dir(rail))
        .await
        .expect("the rail stub starts");
    let port = container
        .get_host_port_ipv4(8080)
        .await
        .expect("the stub's mapped host port");
    let host = format!("http://127.0.0.1:{port}");

    // The process's ordinary client, built exactly as a binary builds it at
    // boot: the *production* defaults, and deliberately not `request_timeout`.
    //
    // That is what makes `an_unavailable_rail_is_a_transport_error_never_a_decline`
    // a real gate. With the short deadline on the client, a rail adapter that
    // ignored `ProviderConfig::request_timeout` entirely still passed —
    // reqwest's client-level timeout fired for it, and the case proved
    // nothing about the adapter. Orange did ignore it, on both its token call
    // and every payment call, and this suite said it was fine. With the short
    // deadline on the `ProviderConfig` alone, the only thing that can make
    // that case pass is the adapter applying the configured deadline per
    // request.
    let http = vpay_provider::http::client_with_timeouts(
        vpay_provider::DEFAULT_CONNECT_TIMEOUT,
        vpay_provider::DEFAULT_REQUEST_TIMEOUT,
    )
    .expect("the vendored-roots client builds");

    let (adapter, config): (Box<dyn ProviderAdapter>, ProviderConfig) = match rail {
        RailUnderTest::MtnMomo => (
            Box::new(vpay_adapter_mtn_momo::Adapter::new(http)),
            ProviderConfig {
                base_url: host.clone(),
                callback_url: format!("{host}/provider/mtn_momo/callback"),
                // EUR: MTN's sandbox rejects XAF (docs/flows/money.md), and
                // the stub mirrors the sandbox.
                currency: Currency::Eur,
                settings: BTreeMap::from([
                    ("target_environment".to_owned(), "sandbox".to_owned()),
                    (
                        "api_user".to_owned(),
                        "11111111-2222-3333-4444-555555555555".to_owned(),
                    ),
                    // A different UUID from the Collections one, so a
                    // Disbursements call that fell back to the charge path's
                    // API user would mint under the wrong Basic username.
                    (
                        "disbursement_api_user".to_owned(),
                        "66666666-7777-8888-9999-000000000000".to_owned(),
                    ),
                ]),
                credentials: match credentials {
                    Credentials::Valid => BTreeMap::from([
                        (
                            "subscription_key".to_owned(),
                            "stub-subscription-key".to_owned(),
                        ),
                        ("api_key".to_owned(), "stub-api-key".to_owned()),
                        // The **Disbursements** half. Every value differs
                        // from its Collections twin on purpose: the stub's
                        // `transfer` mapping matches on the disbursement
                        // subscription key and on the bearer minted from
                        // `/disbursement/token/`, so an adapter that reused
                        // the charge path's credentials or its cached bearer
                        // gets a 404 from WireMock rather than a 202. That
                        // is the only witness this suite has for "the refund
                        // used a disbursement-scoped token".
                        //
                        // No deployment holds a REAL Disbursements
                        // credential (`docs/status.md`) — these are stub
                        // values for a stub product, `config/application.yml`
                        // carries the keys unpopulated, and the only other
                        // place they are populated at all is the e2e/demo
                        // stack, with stubs of its own aimed at WireMock.
                        (
                            "disbursement_subscription_key".to_owned(),
                            "stub-disbursement-subscription-key".to_owned(),
                        ),
                        (
                            "disbursement_api_key".to_owned(),
                            "stub-disbursement-api-key".to_owned(),
                        ),
                    ]),
                    // The value the MTN mappings answer 401 to.
                    Credentials::Rejected => BTreeMap::from([
                        ("subscription_key".to_owned(), "bad-key".to_owned()),
                        ("api_key".to_owned(), "stub-api-key".to_owned()),
                        (
                            "disbursement_subscription_key".to_owned(),
                            "bad-key".to_owned(),
                        ),
                        (
                            "disbursement_api_key".to_owned(),
                            "stub-disbursement-api-key".to_owned(),
                        ),
                    ]),
                },
                connect_timeout: vpay_provider::DEFAULT_CONNECT_TIMEOUT,
                request_timeout,
            },
        ),
        RailUnderTest::OrangeMoney => (
            Box::new(vpay_adapter_orange_money::Adapter::new(http)),
            ProviderConfig {
                // The `/orange-money-webpay/{env}` prefix is part of the
                // configured base URL (docs/flows/adapter-orange-money.md);
                // the token endpoint sits at the host root, which the adapter
                // derives.
                base_url: format!("{host}/orange-money-webpay/dev"),
                callback_url: format!("{host}/provider/orange_money/callback"),
                currency: Currency::Xaf,
                settings: BTreeMap::from([
                    ("env".to_owned(), "dev".to_owned()),
                    ("lang".to_owned(), "en".to_owned()),
                ]),
                credentials: BTreeMap::from([
                    ("merchant_key".to_owned(), "stub-merchant-key".to_owned()),
                    (
                        "client_id".to_owned(),
                        match credentials {
                            Credentials::Valid => "stub-client-id".to_owned(),
                            // The value the Orange mappings answer 401 to.
                            Credentials::Rejected => "expired-client-id".to_owned(),
                        },
                    ),
                    ("client_secret".to_owned(), "stub-client-secret".to_owned()),
                ]),
                connect_timeout: vpay_provider::DEFAULT_CONNECT_TIMEOUT,
                request_timeout,
            },
        ),
        RailUnderTest::NotchPay => (
            Box::new(vpay_adapter_notchpay::Adapter::new(http)),
            ProviderConfig {
                // One host for Notch Pay's sandbox and its production, so
                // no path prefix (RFC-0012 section 2).
                base_url: host.clone(),
                callback_url: format!("{host}/provider/notchpay/callback"),
                currency: Currency::Xaf,
                settings: BTreeMap::from([
                    ("channel".to_owned(), "cm.mobile".to_owned()),
                    ("description".to_owned(), "Payment".to_owned()),
                ]),
                // Named so a secret scanner cannot mistake them for a real
                // provider's keys; `test_` is all the livemode rule reads.
                credentials: BTreeMap::from([
                    (
                        "public_key".to_owned(),
                        match credentials {
                            Credentials::Valid => "stub-public-key-test_0001".to_owned(),
                            // The value the Notch Pay mappings answer 401 to.
                            Credentials::Rejected => "bad-key".to_owned(),
                        },
                    ),
                    (
                        "private_key".to_owned(),
                        "stub-private-key-test_0002".to_owned(),
                    ),
                ]),
                connect_timeout: vpay_provider::DEFAULT_CONNECT_TIMEOUT,
                request_timeout,
            },
        ),
    };

    Rail {
        under_test: rail,
        adapter,
        config,
        stub_origin: host,
        _container: container,
    }
}

/// How many requests this rail's stub has recorded for `path`.
///
/// WireMock's own request journal, over its admin API — the only witness
/// available for a request the code under test was supposed **not** to make.
/// Asserting on the adapter's return value alone cannot distinguish "the
/// redirect was refused" from "the redirect was followed and the answer was
/// then rejected for some other reason"; the journal can.
///
/// Every case starts its own container, so the journal is empty at the top of
/// a test and needs no reset.
///
/// The count is dug out of the JSON by hand rather than with `serde_json`:
/// this package deliberately carries the smallest dev-dependency set that
/// still lets it talk to a real rail stub, and the response body is
/// `{"count": N, "requestJournalDisabled": false}` — one integer, after one
/// key.
async fn requests_recorded_for(rail: &Rail, path: &str) -> usize {
    requests_matching(rail, &format!(r#"{{"method":"ANY","url":"{path}"}}"#)).await
}

/// How many requests this rail's stub has recorded matching an arbitrary
/// WireMock request pattern.
///
/// [`requests_recorded_for`]'s general form, extracted when
/// [`the_submit_tells_the_rail_where_to_call_back`] needed to ask about a
/// *header* on one rail and a *body field* on the other. The pattern itself
/// is rail-specific data ([`callback_url_pattern`]) for the same reason
/// [`documented_declines`] is: one shared assertion, one table row per rail,
/// and no `if rail == …` in a test body.
///
/// Same hand-rolled count extraction as its caller, and for the same reason
/// — see that function.
async fn requests_matching(rail: &Rail, pattern: &str) -> usize {
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let body = pattern.to_owned();
    let text = http
        .post(format!("{}/__admin/requests/count", rail.stub_origin))
        .body(body)
        .send()
        .await
        .expect("the stub's admin API answers")
        .text()
        .await
        .expect("the count response is readable");

    let (_, after) = text
        .split_once("\"count\"")
        .unwrap_or_else(|| panic!("no count in the admin response: {text}"));
    let digits: String = after
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("count is not a number in: {text}"))
}

/// Whether the configuration handed to the adapter is the one the rail
/// accepts.
#[derive(Debug, Clone, Copy)]
enum Credentials {
    Valid,
    Rejected,
}

/// One decline, as the stub is configured to produce it.
struct DocumentedDecline {
    /// The reference whose WireMock mapping answers with this reason.
    reference: Uuid,
    /// The rail's own word, exactly as its mapping spells it. Asserted to
    /// survive into `ChargeStatus::Failed`'s `raw`, because the taxonomy code
    /// is what a merchant integrates against and this is the only thing left
    /// for an operator reading a `failure_raw`.
    reason: &'static str,
    /// What the core must make of it.
    code: FailureCode,
}

/// The key material each rail's `submit` returns for `reference_id`, which
/// [`Rail::charge`] seeds into its post-submit stand-in. Rail-specific data,
/// like [`documented_declines`]; the cases branch on none of it.
///
/// - `mtn_momo`: nothing. MTN is addressed by the reference we generated.
/// - `orange_money`: the `pay_token` Orange minted. Its read will not answer
///   for our reference alone.
/// - `notchpay`: Notch Pay's own reference, under `notchpay_reference`. Its
///   sandbox answered `404` to every process and read by ours on 2026-10-21
///   (RFC-0012 § 10 item 2). Its stub mints `trx.test_{reference_id}`.
///
/// Until 2026-10-21 this was chosen by flow (push: empty, redirect: a
/// token), which Notch Pay, a push rail addressed by its own token, broke.
fn submitted_key_material(rail: RailUnderTest, reference_id: Uuid) -> BTreeMap<String, String> {
    match rail {
        RailUnderTest::MtnMomo => BTreeMap::new(),
        RailUnderTest::OrangeMoney => {
            BTreeMap::from([("pay_token".to_owned(), format!("pay-{reference_id}"))])
        }
        RailUnderTest::NotchPay => BTreeMap::from([(
            vpay_adapter_notchpay::NOTCHPAY_REFERENCE.to_owned(),
            format!("trx.test_{reference_id}"),
        )]),
    }
}

/// The declines each rail documents, one row per mapped rail reason.
///
/// Rail-specific *data*, one shared test body — the line that keeps this a
/// port test. The rows are `docs/flows/adapter-mtn-momo.md`'s and
/// `docs/flows/adapter-orange-money.md`'s mapping tables; a rail that grows a
/// documented reason grows a row here and a mapping in its own directory.
///
/// **Every mapped reason has a row, since 2026-09-10 (issue #59).** It used
/// to have three of MTN's nine and one of Orange's two, which meant the
/// tables in the flow docs were mostly transcription nothing drove over a
/// socket. `the_declines_prove_every_code_each_rail_can_produce` is what
/// keeps that from happening again.
fn documented_declines(rail: RailUnderTest) -> Vec<DocumentedDecline> {
    // `0f__` is this suite's decline block; the digits after it are arbitrary
    // and only have to agree with the rail's mapping directory.
    let row = |low: u128, reason: &'static str, code: FailureCode| DocumentedDecline {
        reference: Uuid::from_u128(low),
        reason,
        code,
    };
    match rail {
        RailUnderTest::MtnMomo => vec![
            row(0x0f01, "NOT_ENOUGH_FUNDS", FailureCode::InsufficientFunds),
            row(
                0x0f02,
                "COULD_NOT_PERFORM_TRANSACTION",
                FailureCode::PayerTimeout,
            ),
            row(0x0f03, "NOT_ALLOWED", FailureCode::ProviderAccountBlocked),
            row(0x0f04, "EXPIRED", FailureCode::PayerTimeout),
            row(0x0f05, "PAYMENT_NOT_APPROVED", FailureCode::PayerDeclined),
            row(0x0f06, "APPROVAL_REJECTED", FailureCode::PayerDeclined),
            row(0x0f07, "PAYER_NOT_FOUND", FailureCode::InvalidPayer),
            row(
                0x0f08,
                "PAYER_LIMIT_REACHED",
                FailureCode::PayerLimitReached,
            ),
            row(
                0x0f09,
                "SENDER_ACCOUNT_NOT_ACTIVE",
                FailureCode::PayerAccountBlocked,
            ),
            row(0x0f0a, "PAYEE_NOT_FOUND", FailureCode::InvalidPayee),
            row(
                0x0f0b,
                "PAYEE_NOT_ALLOWED_TO_RECEIVE",
                FailureCode::PayeeAccountBlocked,
            ),
            row(
                0x0f0c,
                "SERVICE_UNAVAILABLE",
                FailureCode::ProviderUnavailable,
            ),
            // The deliberate fallback: published by MTN, mapped by nobody,
            // and here to prove the raw reason survives the flattening.
            row(0x0f0d, "TRANSACTION_CANCELED", FailureCode::ProviderError),
        ],
        RailUnderTest::OrangeMoney => vec![
            row(0x0f01, "EXPIRED", FailureCode::PayerTimeout),
            // Orange documents no sub-reason for `FAILED`, so the status
            // string itself is the whole of the rail's own word.
            row(0x0f02, "FAILED", FailureCode::ProviderError),
        ],
        // RFC-0012 section 4. Notch Pay's read names no failure reason, so
        // its status word is the whole of what it says. On 2026-10-21 the
        // sandbox read `failed`, `expired` and `canceled` for its failure,
        // timeout and canceled-by-user numbers, and nothing more; `canceled`
        // became `payer_declined` on that evidence, as section 4 said it
        // would. `rejected` and `abandoned` were not observed.
        RailUnderTest::NotchPay => vec![
            row(0x0f01, "failed", FailureCode::ProviderError),
            row(0x0f02, "canceled", FailureCode::PayerDeclined),
            row(0x0f03, "rejected", FailureCode::ProviderError),
            row(0x0f04, "expired", FailureCode::PayerTimeout),
            row(0x0f05, "abandoned", FailureCode::PayerTimeout),
        ],
    }
}

/// Every [`FailureCode`] the rail under test declares it can produce.
///
/// Read from the adapter's own `PRODUCED_FAILURE_CODES` rather than repeated
/// here: this suite asserting its own copy of a list would be the failure
/// mode the list exists against.
fn declared_failure_codes(rail: RailUnderTest) -> &'static [FailureCode] {
    match rail {
        RailUnderTest::MtnMomo => &vpay_adapter_mtn_momo::PRODUCED_FAILURE_CODES,
        RailUnderTest::OrangeMoney => &vpay_adapter_orange_money::PRODUCED_FAILURE_CODES,
        RailUnderTest::NotchPay => &vpay_adapter_notchpay::PRODUCED_FAILURE_CODES,
    }
}

/// The notification body each rail is documented to POST to its callback URL.
///
/// Rail-specific data again: the bodies are transcribed from each rail's flow
/// doc, and the shared assertion is that neither one yields a *status* — only
/// identifiers.
fn documented_callback_body(rail: RailUnderTest, reference: Uuid) -> Vec<u8> {
    match rail {
        RailUnderTest::MtnMomo => format!(
            r#"{{"externalId":"{reference}","amount":"5000","currency":"EUR",
                "payer":{{"partyIdType":"MSISDN","partyId":"237600000000"}},
                "status":"SUCCESSFUL","financialTransactionId":"1234567890"}}"#
        )
        .into_bytes(),
        RailUnderTest::OrangeMoney => format!(
            r#"{{"order_id":"{reference}","status":"SUCCESS","txnid":"stub-txn",
                "notif_token":"stub-notif-token","pay_token":"stub-pay-token"}}"#
        )
        .into_bytes(),
        // The Webhooks API's "Webhook Event Object". Its `data.status` says
        // complete, and the adapter does not read it.
        RailUnderTest::NotchPay => format!(
            r#"{{"id":"evt.test_0001","type":"payment.complete","created_at":"2026-10-20T10:00:00Z",
                "data":{{"id":"pay.test_0001","reference":"{reference}","amount":5000,
                "currency":"XAF","status":"complete"}}}}"#
        )
        .into_bytes(),
    }
}

/// Where each rail is documented to carry vpay's callback URL on a `submit`,
/// as a WireMock request pattern over that rail's submit endpoint.
///
/// Rail-specific *data*, one shared test body — the same line
/// [`documented_declines`] and [`documented_callback_body`] hold. Both rails'
/// protocol is push-then-callback and both carry the URL per request, but
/// they carry it in different *places*: MTN in the `X-Callback-Url` header
/// (`docs/flows/adapter-mtn-momo.md`), Orange in the request body's
/// `notif_url` (`docs/flows/adapter-orange-money.md`). A `Capabilities` value
/// could say *whether* a rail takes a per-request callback URL
/// (`delivers_callbacks`, which both set) but not *where* it puts it — that
/// is wire shape, and wire shape belongs to the adapter and to the mapping
/// directory. So it is a table row, exactly as a decline vocabulary is.
///
/// The pattern asserts the URL vpay was configured with arrived **verbatim**,
/// not merely that some URL did: `ProviderConfig::callback_url` is what
/// `vpay_config::ProviderHost::effective_callback_url` derives, and an
/// adapter that sent its `base_url`, an empty string or a hard-coded
/// constant would satisfy a presence check and be exactly as broken.
///
/// # `None`: registered out of band
///
/// RFC-0010 section 8's change, made by the first adapter that needed it
/// (`notchpay`, 2026-10-20). Some rails take no callback URL on a request at
/// all: the URL is registered with the account once, by the merchant in the
/// provider's dashboard until RFC-0013 lands. For those the shared case
/// asserts the callback URL appears **nowhere** in the stub's journal — the
/// stronger statement `return_url_pattern` already makes on a push rail —
/// because an adapter that sent it anyway would be sending it somewhere the
/// rail's protocol does not read, which on Notch Pay is call 1's `callback`
/// field: a *browser* redirect.
fn callback_url_pattern(rail: RailUnderTest, callback_url: &str) -> Option<String> {
    match rail {
        RailUnderTest::MtnMomo => Some(format!(
            r#"{{"method":"POST","urlPath":"/collection/v1_0/requesttopay",
                 "headers":{{"X-Callback-Url":{{"equalTo":"{callback_url}"}}}}}}"#
        )),
        RailUnderTest::OrangeMoney => Some(format!(
            r#"{{"method":"POST","urlPathPattern":"/orange-money-webpay/[^/]+/v1/webpayment",
                 "bodyPatterns":[{{"matchesJsonPath":
                   {{"expression":"$.notif_url","equalTo":"{callback_url}"}}}}]}}"#
        )),
        RailUnderTest::NotchPay => None,
    }
}

/// Where each rail is documented to carry the **payee** on a refund, as a
/// WireMock request pattern over that rail's refund endpoint — or `None` for
/// a rail with no refund API.
///
/// Rail-specific *data*, one shared body, the line [`callback_url_pattern`]
/// holds. The pattern pins three things at once, and each of them is a
/// distinct way to send the money somewhere nobody nominated:
///
/// * the **endpoint** — MTN's refund is a different *product*, so a request
///   at `/collection/…` is the wrong API entirely;
/// * the **reference** — the refund's own, in `X-Reference-Id`, so a transfer
///   addressed by a freshly minted id (which a crash would then lose) does
///   not match;
/// * the **payee**, at `$.payee.partyId`, in the canonical digits-only shape.
///   `$.payer.partyId` would not match, and neither would the merchant's
///   `+`-prefixed spelling.
///
/// `None` for Orange because Orange has no refund API at all
/// ([`claims_refunds`] asserts that separately); the day RFC-0003 § 5's
/// transfer is written, this is one of the places that has to grow a row.
fn refund_body_pattern(rail: RailUnderTest, reference: Uuid) -> Option<String> {
    match rail {
        RailUnderTest::MtnMomo => Some(format!(
            r#"{{"method":"POST","urlPath":"/disbursement/v1_0/transfer",
                 "headers":{{"X-Reference-Id":{{"equalTo":"{reference}"}}}},
                 "bodyPatterns":[{{"matchesJsonPath":
                   {{"expression":"$.payee.partyId","equalTo":"{REFUND_PAYEE_CANONICAL}"}}}}]}}"#
        )),
        RailUnderTest::OrangeMoney => None,
        // An `Origin` rail names the payment, not a payee, and Notch Pay's
        // refund is a declared token (RFC-0012 section 7); the refund cases
        // meet the token before they would read this.
        RailUnderTest::NotchPay => None,
    }
}

/// Where each rail is documented to carry the **payer's** return URL on a
/// `submit`, as a WireMock request pattern — or `None` for a rail that has no
/// browser step and must carry it nowhere.
///
/// Rail-specific *data*, the same line [`callback_url_pattern`] holds, and the
/// two are not the same question: that one is where the rail talks to *us*
/// (`notif_url` / `X-Callback-Url`, one value per deployment), this one is
/// where the rail sends the *payer* (one value per charge, D2 of
/// `docs/plans/2026-09-04-step9-hosted-checkout.md`). A rail could get one
/// right and the other wrong.
///
/// `None` is MTN's answer and it is not "unknown": a push rail prompts a
/// handset and never opens a browser, so there is no field for a return URL
/// to be right or wrong in. The absence is asserted by the shared body's
/// journal check rather than by a pattern, because a pattern can only say
/// what a request *does* contain.
///
/// Orange's pattern pins **both** `return_url` and `cancel_url` to the same
/// value, which is what the adapter sends: vpay cannot yet tell "the payer
/// paid" from "the payer gave up" on the way back — the outcome comes from
/// the authenticated status query — so two different URLs would be a
/// distinction nothing checks.
fn return_url_pattern(rail: RailUnderTest, return_url: &str) -> Option<String> {
    match rail {
        RailUnderTest::MtnMomo | RailUnderTest::NotchPay => None,
        RailUnderTest::OrangeMoney => Some(format!(
            r#"{{"method":"POST","urlPathPattern":"/orange-money-webpay/[^/]+/v1/webpayment",
                 "bodyPatterns":[
                   {{"matchesJsonPath":{{"expression":"$.return_url","equalTo":"{return_url}"}}}},
                   {{"matchesJsonPath":{{"expression":"$.cancel_url","equalTo":"{return_url}"}}}}]}}"#
        )),
    }
}

/// The stub's whole request journal, as text.
///
/// [`requests_matching`] can only ask what a request *contains*; this is what
/// a case needs to assert a value reached the rail **nowhere at all** — not in
/// a body, not in a header, not in a query string. The journal is the only
/// witness for a negative, exactly as it is for the redirect that must never
/// be followed.
///
/// Returned unparsed on purpose: the assertion is a substring search for one
/// URL, and this package deliberately carries no JSON dependency (see
/// [`requests_matching`]).
async fn recorded_requests(rail: &Rail) -> String {
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    http.get(format!("{}/__admin/requests", rail.stub_origin))
        .send()
        .await
        .expect("the stub's admin API answers")
        .text()
        .await
        .expect("the journal is readable")
}

/// Every `submit` tells the rail where to send the **payer** — and only a rail
/// that has a browser to send them in.
///
/// # Why this is a conformance case
///
/// Because "the payer came back to the wrong place" is invisible from inside
/// an adapter and invisible from the payment's own outcome. The charge
/// settles either way: the status query is what moves money, and a payer
/// stranded on Orange's thank-you screen has still paid. What breaks is the
/// merchant's order flow, and it breaks in production, in a browser, for
/// somebody who has already been charged.
///
/// Until 2026-09-04 `vpay-adapter-orange-money` read `return_url` and
/// `cancel_url` from *deployment* settings, falling back to the notification
/// endpoint — one answer per deployment to a per-charge question. The
/// merchant's own `return_url` was validated, stored on `charges`, echoed
/// back to them on `next_action`, and never sent to the rail that would act
/// on it (`docs/flows/browser-checkout.md`'s D4). Every wire assertion in
/// this suite passed throughout.
///
/// # The two halves, and why the second one is the sharp one
///
/// [`return_url_pattern`] pins the exact value on the rail that carries it.
/// The journal check then says the value appears **nowhere** on a rail whose
/// flow gives it no browser — a stronger statement than any request pattern
/// can make, and the reason [`Rail::charge`] fills `return_url` on a push
/// charge too. `flow` is a capability value, so the branch is the one
/// ADR-0002 allows; the rail's name appears nowhere in this body.
///
/// The mappings hold the same contract from the other direction:
/// `webpayment.json` **requires** an `http(s)` `return_url` and `cancel_url`
/// on every accepted submit, so an adapter that stopped sending them gets a
/// 404 rather than an accepted payment.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn the_submit_tells_the_rail_where_to_send_the_payer_back(
    #[case] rail_under_test: RailUnderTest,
) {
    let rail = start(rail_under_test, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_ACCEPTED);
    assert_eq!(
        charge.return_url.as_deref(),
        Some(RETURN_URL),
        "the case is vacuous unless the core actually filled the field"
    );

    rail.submit_as_the_core(&charge)
        .await
        .expect("an accepted submit must be Ok");

    if let Some(pattern) = return_url_pattern(rail_under_test, RETURN_URL) {
        assert_eq!(
            requests_matching(&rail, &pattern).await,
            1,
            "{}: the rail received no submit carrying {RETURN_URL} where its protocol \
             documents one; a payer this rail redirects would come back somewhere this \
             merchant did not choose",
            rail.adapter.code(),
        );
    }

    let carries_the_payer = matches!(rail.adapter.capabilities().flow, ProviderFlow::Redirect);
    assert_eq!(
        recorded_requests(&rail).await.contains(RETURN_URL),
        carries_the_payer,
        "{}: a rail with flow {:?} must {} the payer's return URL, and the journal says \
         otherwise",
        rail.adapter.code(),
        rail.adapter.capabilities().flow,
        if carries_the_payer {
            "carry"
        } else {
            "never see"
        },
    );
}

/// Every `submit` tells the rail where to call back, with the URL this
/// deployment was configured with.
///
/// # Why this is a conformance case and not an adapter unit test
///
/// Because the failure it exists to catch is invisible from inside an
/// adapter. Both rails' documented protocol is push-then-callback; polling
/// alone settles a payment perfectly well (Step 4 proves it), so an adapter
/// that quietly stopped sending its callback URL would pass every other
/// assertion in this suite, settle every payment in
/// `backends/tests/integration`, and be discovered only by an MTN sandbox
/// registration failing or by a production deployment whose settlements were
/// all ten seconds late. The only witness is what the rail *received*, which
/// is what WireMock's request journal is.
///
/// The mappings assert the same thing a second way and from the other
/// direction: `requesttopay.json`'s catch-all and `webpayment.json`'s both
/// **require** the callback URL to match, so an adapter that stopped sending
/// it fails to match any mapping and gets a 404 rather than an accepted
/// submit. That belt is deliberate — this case is the braces, and it is the
/// half that names the exact value.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn the_submit_tells_the_rail_where_to_call_back(#[case] rail_under_test: RailUnderTest) {
    let rail = start(rail_under_test, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_ACCEPTED);

    // RFC-0013 § 8: the census below is the capability's, not a list kept
    // beside it. A rail that changes how it learns its URL changes both, or
    // this fails before the submit is made.
    assert_eq!(
        callback_url_pattern(rail_under_test, &rail.config.callback_url).is_none(),
        rail.adapter.capabilities().callback_url_mode == CallbackUrlMode::Registered,
        "{}: a rail is told its callback URL on a submit exactly when it declares \
         CallbackUrlMode::PerRequest",
        rail.adapter.code()
    );

    // The path `vpay_api::provider_callback` mounts, which is also what
    // `ProviderHost::effective_callback_url` derives — `start` builds this
    // config the same way, so a change to either end shows up here as a
    // mismatch rather than as a silent agreement.
    assert!(
        rail.config
            .callback_url
            .ends_with(&format!("/provider/{}/callback", rail.adapter.code())),
        "the configuration under test must carry the route vpay actually mounts, got {}",
        rail.config.callback_url
    );

    rail.submit_as_the_core(&charge)
        .await
        .expect("an accepted submit must be Ok");

    match callback_url_pattern(rail_under_test, &rail.config.callback_url) {
        Some(pattern) => assert_eq!(
            requests_matching(&rail, &pattern).await,
            1,
            "{}: the rail received no submit carrying {} where its protocol documents one; \
             a rail told nothing can only ever be settled by the poll ladder",
            rail.adapter.code(),
            rail.config.callback_url
        ),
        // Registered out of band (RFC-0010 section 8): the URL must reach
        // the rail nowhere at all on a submit.
        None => assert!(
            !recorded_requests(&rail)
                .await
                .contains(&rail.config.callback_url),
            "{}: a rail whose callback URL is registered with the account must not be sent \
             {} on a submit",
            rail.adapter.code(),
            rail.config.callback_url
        ),
    }
}

/// RFC-0013 § 8's second rule: `ensure_callback_endpoint` answers
/// `Unsupported` exactly on the rails that declare `PerRequest`, and answers
/// about the account on the ones that declare `Registered`.
///
/// Asked with `write: false`, so a registered rail lists and creates nothing:
/// Notch Pay's stub answers the empty list, and the answer is `Missing`. The
/// create path is `backends/tests/integration/tests/callback_registration.rs`'s,
/// against the same mappings.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn the_endpoint_check_is_unsupported_exactly_on_a_per_request_rail(
    #[case] rail_under_test: RailUnderTest,
) {
    let rail = start(rail_under_test, Credentials::Valid, Duration::from_secs(10)).await;
    let marker = format!("vpay:conformance:{}:default", rail.adapter.code());
    let answer = rail
        .adapter
        .ensure_callback_endpoint(
            &EndpointCheck {
                marker: &marker,
                write: false,
            },
            &rail.config,
        )
        .await;

    match rail.adapter.capabilities().callback_url_mode {
        CallbackUrlMode::PerRequest => assert!(
            matches!(answer, Err(ProviderError::Unsupported)),
            "{} is told its URL per request and has no endpoint to check, got {answer:?}",
            rail.adapter.code()
        ),
        CallbackUrlMode::Registered => {
            let report = answer.unwrap_or_else(|error| {
                panic!(
                    "{} registers its URL with the account and must answer about it: {error}",
                    rail.adapter.code()
                )
            });
            assert_eq!(report.state, EndpointState::Missing);
            assert!(report.retirable.is_empty());
        }
    }
}

/// Proves an accepted submit is `Ok` on both rails, and that the shape of what
/// comes back follows the *declared flow* rather than the rail's name: a push
/// rail returns no redirect URL, and a redirect rail returns one together with
/// the `pay_token` that addresses it, in the same value — so a caller cannot
/// end up holding the URL without the token
/// (`docs/flows/crash-safety.md`). This is the adapter-level half of the
/// guarantee whose other half is the `confirm` handler's transaction boundary;
/// see the note at the foot of this file.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn submit_returns_a_reference_and_a_flow_shaped_result(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_ACCEPTED);

    let submitted = rail
        .submit_as_the_core(&charge)
        .await
        .expect("an accepted submit must be Ok");

    // The one place the two flows differ, expressed as a branch on a
    // *capability* rather than on a rail name.
    // Every key the rail is addressed by comes back from `submit`, on either
    // flow: a charge that cannot be read again is lost (crash-safety.md).
    for key in rail.charge(REF_ACCEPTED).ref_extra.keys() {
        assert!(
            submitted.ref_extra.contains_key(key),
            "submit must return `{key}`, the key material this rail is addressed by: {:?}",
            submitted.ref_extra
        );
    }
    match rail.adapter.capabilities().flow {
        ProviderFlow::Push => assert_eq!(
            submitted.redirect_url, None,
            "a push rail prompts the payer on their handset; there is nowhere to redirect"
        ),
        ProviderFlow::Redirect => {
            assert!(
                submitted.redirect_url.is_some(),
                "a redirect rail must return the hosted page to send the payer to"
            );
            assert!(
                submitted.ref_extra.contains_key("pay_token"),
                "the key material must come back in the same value as the URL, so a caller \
                 cannot hold one without the other (docs/flows/crash-safety.md)"
            );
        }
    }
}

/// Proves a second submit of the same reference — what a crash between
/// persisting the reference and reading the rail's answer leaves behind — is
/// reported as submitted, not as an error and not as a decline, **and that
/// the second answer names the same payment as the first**.
///
/// Both rails must land on `Ok`; that is what makes recovery safe to
/// re-submit the reference it already durably holds. But `Ok` twice is not
/// on its own evidence, and on the redirect rail it was not: the second half
/// of the guarantee is that the retry does not create a *second* payment on
/// the rail under the same reference. Each flow states that differently, and
/// each is asserted below on capability rather than on a rail name:
///
/// * **push** — the duplicate must come back with exactly the key material
///   the charge already holds. On MTN, addressed by the reference we hold,
///   that is none, and none may be invented. On Notch Pay, addressed by its
///   own `trx.…`, it is the `notchpay_reference` the charge holds, read back
///   by it (a charge holding none is `notchpay_a_duplicate_it_cannot_resolve_fails_closed`).
/// * **redirect** — the rail is addressed by the token *it* minted, so the
///   duplicate must come back with the token already minted for this
///   `order_id`. A second, different `pay_token` would mean two hosted pages
///   for one reference: the first one, whose URL the merchant may already
///   have handed the payer, is then a page we can no longer poll for.
///
/// # What makes the redirect half decisive
///
/// Nothing, while `REF_DUPLICATE` fell through to `webpayment.json`'s
/// priority-5 catch-all: that mapping templates `pay_token` from the
/// request's own `order_id`, so two submits of one reference agreed by
/// construction and this case could not have failed however the adapter
/// behaved — the Orange half was the accepted case run twice. It now has a
/// WireMock *scenario* of its own, which advances state on the first submit
/// and serves the second from a separate mapping that could answer anything.
/// It answers `pay-dup-1` both times on purpose, and returning `pay-dup-2`
/// from the `resubmitted` mapping fails the assertion below — checked by
/// hand, and recorded in that mapping's `metadata`.
///
/// The push half is weaker on purpose, because the port makes it so: a
/// `Submitted` carries no HTTP status, so nothing observable here separates
/// MTN's `409 RESOURCE_ALREADY_EXIST` from the catch-all `202` — deleting
/// the 409 mapping would leave this case green. What the 409 *means* is
/// pinned where the status is still visible, by
/// `vpay_adapter_mtn_momo`'s `a_duplicate_reference_is_a_success_not_an_error`
/// over `submit_outcome`. This case's job on a push rail is the other half:
/// that whatever the rail answered, no key material was invented or lost.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn duplicate_submit_reports_submitted_not_an_error(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_DUPLICATE);

    // Idempotency on our reference is what makes a same-reference retry safe
    // after a crash: the rail says "I already have that one", and that is a
    // success, not a decline.
    let first = rail
        .adapter
        .submit(&charge, &rail.config)
        .await
        .expect("the first submit must be Ok");
    let second = rail
        .adapter
        .submit(&charge, &rail.config)
        .await
        .expect("a duplicate submission must be reported as Submitted, never as an error");

    match rail.adapter.capabilities().flow {
        ProviderFlow::Push => {
            assert_eq!(
                second.ref_extra, charge.ref_extra,
                "a push rail's duplicate answer carries exactly the key material the charge \
                 already holds: none on a rail addressed by our reference (MTN), and the \
                 rail's own reference on one addressed by that (Notch Pay). Anything else \
                 would put something in `provider_ref_extra` that names nothing"
            );
            assert_eq!(
                second.redirect_url, None,
                "there is nowhere to send a payer whose handset is already being prompted"
            );
        }
        ProviderFlow::Redirect => {
            let first_token = first
                .ref_extra
                .get("pay_token")
                .expect("a redirect rail's accepted submit returns the token that addresses it");
            let second_token = second
                .ref_extra
                .get("pay_token")
                .expect("a duplicate submit must still return the token, not an empty map");
            assert_eq!(
                first_token, second_token,
                "a repeated order_id must re-issue the token already minted for it. Two \
                 different tokens would be two hosted pages for one reference, and the first \
                 — whose URL the merchant may already have given the payer — would be one we \
                 can no longer poll for (docs/flows/crash-safety.md)"
            );
        }
    }
}

/// Proves a 404 on a status read becomes [`ChargeStatus::NotFound`] and never
/// a failure. The distinction the recovery story rests on: a push rail can
/// answer 404 for a charge it is about to accept, so failing here would
/// abandon a payment that is still in flight.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn not_found_is_never_on_its_own_a_failure(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_UNKNOWN);

    let status = rail
        .adapter
        .query_status(&charge, &rail.config)
        .await
        .expect("a rail with no record of a reference must answer, not error");

    // The distinction the whole recovery story rests on: "I have no record"
    // is not "it failed". A push rail can answer 404 for a charge it is about
    // to accept (docs/flows/crash-safety.md), and failing the charge here
    // would lose a payment that is still in flight.
    assert_eq!(status, ChargeStatus::NotFound);
    assert!(
        !matches!(status, ChargeStatus::Failed { .. }),
        "NotFound must never be reported as a failure"
    );
}

/// Notch Pay only: an initialize `409` for a charge that holds no Notch Pay
/// reference, when a submit may have prompted for it
/// ([`PriorSubmits::Some`]: a charge the one-call build before ADR-0032
/// submitted), is [`ProviderError::NeedsReconciliation`] — never a reference
/// to commit, never a decline (`Malformed` until 2026-10-23,
/// vaam-apps/vpay#313).
///
/// Rail-specific on purpose. Notch Pay finds a payment by its own reference
/// only (`GET /payments?search=` did not match ours in the sandbox on
/// 2026-10-21), so a retry that lost the initialize answer cannot find the
/// payment again. Failing closed leaves the charge's fate unknown for an
/// operator: the maintainer's decision, 2026-10-21. MTN and Orange resolve
/// the same `409` by our reference or by the token, so they have no such case.
#[tokio::test]
async fn notchpay_a_duplicate_a_submit_may_have_prompted_for_fails_closed() {
    let rail = start(
        RailUnderTest::NotchPay,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let mut charge = rail.charge(REF_DUPLICATE);
    charge.ref_extra.clear();

    let outcome = rail
        .adapter
        .prepare(&charge, &rail.config, PriorSubmits::Some)
        .await;

    assert!(
        matches!(outcome, Err(ProviderError::NeedsReconciliation { .. })),
        "an unresolvable 409 a submit may have prompted for must be NeedsReconciliation, \
         never a reference or a decline, and not Malformed, which a later submit could \
         resolve: {outcome:?}"
    );
}

/// Notch Pay only: the same `409` with **no** submit ever recorded
/// ([`PriorSubmits::None`]) is the crash ADR-0032 made safe — an initialize
/// whose answer was lost, and nobody asked Notch Pay to prompt for it. It is
/// a clean decline, `provider_unavailable`, so the payer can try again on a
/// new charge, and the stub is asked nothing after the initialize.
#[tokio::test]
async fn notchpay_a_duplicate_no_submit_prompted_for_is_a_clean_decline() {
    let rail = start(
        RailUnderTest::NotchPay,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let mut charge = rail.charge(REF_DUPLICATE);
    charge.ref_extra.clear();

    let outcome = rail
        .adapter
        .prepare(&charge, &rail.config, PriorSubmits::None)
        .await;

    assert!(
        matches!(
            outcome,
            Err(ProviderError::Rejected {
                code: FailureCode::ProviderUnavailable,
                ..
            })
        ),
        "a 409 no submit ever prompted for is a decline the payer can retry: {outcome:?}"
    );
    assert_eq!(
        requests_matching(&rail, r#"{"method":"ANY","urlPattern":".*"}"#).await,
        1,
        "the initialize, and nothing after it: no process call for a payment nobody \
         was asked to pay"
    );
}

/// Notch Pay only: an Orange number sent on `cm.mtn` — a payer who chose MTN
/// and typed the other network's number — is refused at process with a
/// `422` naming only `phone`, as the sandbox answered on 2026-10-23
/// (`docs/status/verification/2026-10-23-notchpay-sandbox-two-step-and-channels.md`).
/// It is `invalid_payer`, the payer's to fix by choosing again, never
/// `provider_error`, which pages. The stub's mapping matches the channel and
/// the number's prefix, so this case also proves the routed charge was sent
/// `cm.mtn`.
#[tokio::test]
async fn notchpay_a_number_on_the_other_network_is_an_invalid_payer() {
    let rail = start(
        RailUnderTest::NotchPay,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let mut charge = rail.charge(REF_ACCEPTED);
    charge.method_type = Some(vpay_core::routing::MethodType::MtnWallet);
    charge.payer_ref = Some("237690000000".to_owned());

    let outcome = rail.adapter.submit(&charge, &rail.config).await;

    assert!(
        matches!(
            outcome,
            Err(ProviderError::Rejected {
                code: FailureCode::InvalidPayer,
                ..
            })
        ),
        "an Orange number on cm.mtn is the payer's to fix: {outcome:?}"
    );
}

/// ADR-0032's census: `prepare` answers `Unsupported` exactly on the rails
/// that declare [`SubmitSteps::One`], and on a
/// [`SubmitSteps::PrepareThenSubmit`] rail returns the key material that
/// rail is addressed by — what `submit` then needs, and what the charge holds
/// afterwards ([`submitted_key_material`]).
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn prepare_is_unsupported_exactly_on_a_one_step_rail(#[case] rail_under_test: RailUnderTest) {
    let rail = start(rail_under_test, Credentials::Valid, Duration::from_secs(10)).await;
    let mut charge = rail.charge(REF_ACCEPTED);
    charge.ref_extra.clear();

    let answer = rail
        .adapter
        .prepare(&charge, &rail.config, PriorSubmits::None)
        .await;

    match rail.adapter.capabilities().submit_steps {
        SubmitSteps::One => {
            assert!(
                matches!(answer, Err(ProviderError::Unsupported)),
                "{} creates and prompts in one call and has nothing to prepare, got {answer:?}",
                rail.adapter.code()
            );
            assert_eq!(
                requests_matching(&rail, r#"{"method":"ANY","urlPattern":".*"}"#).await,
                0,
                "{}: the port's default asks the rail nothing",
                rail.adapter.code()
            );
        }
        SubmitSteps::PrepareThenSubmit => {
            let ref_extra = answer.unwrap_or_else(|error| {
                panic!(
                    "{} prepares a payment before the prompt and must answer: {error}",
                    rail.adapter.code()
                )
            });
            assert_eq!(
                ref_extra,
                submitted_key_material(rail_under_test, REF_ACCEPTED),
                "{}: prepare returns exactly the key material the rail is addressed by",
                rail.adapter.code()
            );
        }
    }
}

/// Notch Pay only: a `complete` read that collected less than the charge is
/// [`ProviderError::NeedsReconciliation`], never [`ChargeStatus::Succeeded`]
/// (`Malformed` until 2026-10-23, vaam-apps/vpay#313).
///
/// Rail-specific on purpose. Notch Pay's sandbox read its "insufficient
/// funds" test number as `complete` on 2026-10-21, with `amount` 107 and
/// `amounts.total` 105 (`docs/status/verification/2026-10-21-notchpay-sandbox-run.md`).
/// Neither other rail reports a collected total distinct from the requested
/// amount, so there is no shared shape to assert. The stub is that read's
/// shape, scaled to this suite's 5000 XAF charge.
#[tokio::test]
async fn notchpay_a_complete_that_collected_less_than_the_charge_is_never_a_success() {
    let rail = start(
        RailUnderTest::NotchPay,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let charge = rail.charge(REF_SHORT_COLLECTION);

    let outcome = rail.adapter.query_status(&charge, &rail.config).await;

    assert!(
        matches!(outcome, Err(ProviderError::NeedsReconciliation { .. })),
        "a complete for 4980 of 5000 XAF must be NeedsReconciliation, never a success: \
         {outcome:?}"
    );
}

/// Proves each rail's *documented* decline reasons land on the taxonomy code
/// its flow doc promises, and that the rail's own words survive in `raw` for
/// an operator to read. One shared body over per-rail data
/// ([`documented_declines`]) — the line that keeps this a port test instead of
/// two rail suites in one file.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_declined_charge_maps_to_the_documented_failure_code(
    #[case] rail_under_test: RailUnderTest,
) {
    let rail = start(rail_under_test, Credentials::Valid, Duration::from_secs(10)).await;

    for decline in documented_declines(rail_under_test) {
        let DocumentedDecline {
            reference,
            reason,
            code: expected,
        } = decline;
        let charge = rail.charge(reference);
        let status = rail
            .adapter
            .query_status(&charge, &rail.config)
            .await
            .expect("a documented decline is an answer, not a transport failure");

        match status {
            ChargeStatus::Failed { code, raw } => {
                assert_eq!(code, expected, "{reason} ({reference}) mapped to {code}");
                // Naming the reason, not merely `!raw.is_empty()`: the weaker
                // assertion passed for every row of a table in which two
                // reasons' stubs had been transposed, because both were
                // non-empty. An operator reading `failure_raw` needs the word
                // the rail actually said.
                assert!(
                    raw.contains(reason),
                    "the rail's own reason must be carried through for an operator; \
                     expected {reason:?} inside {raw:?}"
                );
            }
            other => panic!("{reason} ({reference}) expected a decline, got {other:?}"),
        }
    }
}

/// **The doc's table is the table this suite proves** (issue #59).
///
/// The case above proves each row it is given. This proves the rows are all
/// of them: every code a rail declares it can produce is reached by a real
/// decline over a real socket, or by the one case that drives the path which
/// has no decline at all.
///
/// The gap it closes is the one that made issue #59 findable only by reading:
/// `FailureCode::PayerDeclined` was in the core, in the SDK types and in the
/// shop's buyer copy, and no adapter emitted it. Nothing failed, because
/// nothing compared a promise to a producer.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
fn the_declines_prove_every_code_each_rail_can_produce(#[case] rail: RailUnderTest) {
    let mut proven: Vec<FailureCode> = documented_declines(rail)
        .into_iter()
        .map(|decline| decline.code)
        .collect();

    // `provider_account_blocked` is the rail refusing *our* credentials, an
    // HTTP 401/403 with no reason string and so no row in any decline table.
    // `bad_credentials_are_not_reported_as_a_payer_problem` is the case that
    // drives it, on both rails.
    proven.push(FailureCode::ProviderAccountBlocked);

    // Notch Pay's `provider_unavailable` is `prepare`'s `409` for a reference
    // no submit was ever made for (ADR-0032): a refused initialize, not a
    // read, so it has no row in the decline table either.
    // `notchpay_a_duplicate_no_submit_prompted_for_is_a_clean_decline` is
    // the case that drives it.
    if rail == RailUnderTest::NotchPay {
        proven.push(FailureCode::ProviderUnavailable);
    }

    // Notch Pay's `invalid_payer` is a process `422` naming only the payer's
    // phone — a number the chosen network does not take (2026-10-23) — so a
    // refused submit, not a read, and no row in the decline table.
    // `notchpay_a_number_on_the_other_network_is_an_invalid_payer` is the case
    // that drives it.
    if rail == RailUnderTest::NotchPay {
        proven.push(FailureCode::InvalidPayer);
    }

    proven.sort_unstable_by_key(|code| code.as_str());
    proven.dedup();

    let mut declared = declared_failure_codes(rail).to_vec();
    declared.sort_unstable_by_key(|code| code.as_str());
    declared.dedup();

    assert_eq!(
        proven, declared,
        "{rail:?}: every code the adapter declares must have a conformance case, and \
         no case may prove a code the adapter does not declare"
    );
}

/// Proves both ways a rail can be unreachable — an explicit 503, and an answer
/// slower than the configured request deadline — surface as
/// [`ProviderError::Transport`] classified `Category::Rail`, which is what
/// makes the worker retry rather than the merchant start a new intent. A rail
/// that is down, reported as a decline, would fail live charges and page
/// nobody.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn an_unavailable_rail_is_a_transport_error_never_a_decline(#[case] rail: RailUnderTest) {
    use vpay_core::{Category, Classify as _};

    let rail = start(rail, Credentials::Valid, SHORT_REQUEST_TIMEOUT).await;

    for (reference, what) in [(REF_UNAVAILABLE, "a 503"), (REF_SLOW, "a timeout")] {
        let charge = rail.charge(reference);
        let error = rail
            .adapter
            .query_status(&charge, &rail.config)
            .await
            .expect_err(&format!("{what} must be an error, not a status"));

        // The distinction that decides whether the worker retries or the
        // merchant starts a new intent. A rail that is down must never look
        // like a payer who was declined.
        assert!(
            matches!(error, ProviderError::Transport { .. }),
            "{what} must be a Transport error, got {error:?}"
        );
        assert_eq!(error.category(), Category::Rail);
    }
}

/// Proves credentials the rail rejects come back as
/// `Rejected { ProviderAccountBlocked }` at `Severity::Page`. Same rail, same
/// stub, one wrong value — which is exactly how it happens in production, on
/// the day a key rotates. Reported as an ordinary decline, a total outage
/// would sit unnoticed among payers' insufficient funds.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn bad_credentials_are_not_reported_as_a_payer_problem(#[case] rail: RailUnderTest) {
    use vpay_core::{Classify as _, Severity};

    let rail = start(rail, Credentials::Rejected, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_ACCEPTED);

    let error = rail
        .submit_as_the_core(&charge)
        .await
        .expect_err("credentials the rail rejects cannot produce a submitted charge");

    // Every charge on this rail is failing and no payer can fix it, so it
    // pages (docs/flows/failures.md). Reporting it as `InsufficientFunds` or
    // as a generic decline would bury an outage among ordinary declines.
    match &error {
        ProviderError::Rejected { code, .. } => {
            assert_eq!(*code, FailureCode::ProviderAccountBlocked);
            assert_eq!(error.severity(), Severity::Page);
        }
        other => panic!("expected a ProviderAccountBlocked rejection, got {other:?}"),
    }
}

/// Proves each rail's documented notification body parses to the reference it
/// is about, and that it yields *no status* — structurally, because
/// `CallbackRef` has no such field. "Callbacks are hints": only the
/// authenticated status query moves money, and the type assertion below is
/// what stops compiling the day someone adds a status field.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_callback_body_round_trips_to_identifiers_only(#[case] rail_under_test: RailUnderTest) {
    // No container: parsing a callback body is pure, and must stay pure — the
    // port's `parse_callback` is synchronous precisely so an adapter cannot
    // reach the network while "parsing" an unauthenticated request.
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let adapter: Box<dyn ProviderAdapter> = match rail_under_test {
        RailUnderTest::MtnMomo => Box::new(vpay_adapter_mtn_momo::Adapter::new(http)),
        RailUnderTest::OrangeMoney => Box::new(vpay_adapter_orange_money::Adapter::new(http)),
        RailUnderTest::NotchPay => Box::new(vpay_adapter_notchpay::Adapter::new(http)),
    };

    let parsed = adapter
        .parse_callback(&documented_callback_body(rail_under_test, REF_ACCEPTED))
        .expect("a documented notification body must parse");

    assert_eq!(
        parsed.reference_id, REF_ACCEPTED,
        "a callback must identify the charge it is about"
    );
    // That `CallbackRef` carries no status is structural — it has no such
    // field — and this line is what would stop compiling if one were added.
    // "Callbacks are hints"; only the authenticated status query moves money.
    let _: &vpay_provider::RefExtra = &parsed.ref_extra;
}

/// The signing secret this suite configures on every rail for the callback
/// check (RFC-0014): fixture-shaped, so nothing mistakes it for a real
/// provider's (Notch Pay's are `hsk_test_…`).
const CALLBACK_SIGNING_SECRET: &str = "stub-signing-secret-test_0003";

/// How each rail **signs** a callback, as data: the headers a rail that signs
/// would send with `body`, signed under `secret`; `None` for a rail that
/// signs nothing.
///
/// Rail-specific data, one shared test body, on [`documented_callback_body`]'s
/// terms. The signer is `vpay_provider::callback::hmac_sha256_hex`, the
/// function the check is proven against, so this table and the adapter
/// cannot each carry their own HMAC.
///
/// Notch Pay's row is its documentation's scheme (`x-notch-signature`, hex
/// HMAC-SHA256 of the raw body under the endpoint's Hash Key), **not** a
/// webhook Notch Pay was seen to send: RFC-0012 § 10 item 7 is that
/// measurement, and `docs/status/verification/2026-10-23-webhook-signatures.md`
/// says it is open.
fn documented_callback_signature(
    rail: RailUnderTest,
    secret: &str,
    body: &[u8],
) -> Option<vpay_provider::callback::HeaderMap> {
    match rail {
        // MTN signs nothing (`docs/flows/adapter-mtn-momo.md`); Orange's
        // `notif_token` is in the body and its check is not built.
        RailUnderTest::MtnMomo | RailUnderTest::OrangeMoney => None,
        RailUnderTest::NotchPay => {
            let signature = vpay_provider::callback::hmac_sha256_hex(secret.as_bytes(), body)
                .expect("HMAC takes a key of any length");
            let mut headers = vpay_provider::callback::HeaderMap::new();
            headers.insert(
                "x-notch-signature",
                vpay_provider::callback::HeaderValue::from_str(&signature)
                    .expect("hex is a header value"),
            );
            Some(headers)
        }
    }
}

/// RFC-0014 § 8's table function: a callback the rail did not sign is
/// refused by every rail whose adapter declares a check, and every other
/// rail says plainly that it checked nothing.
///
/// Branched on [`CallbackCheck`], never on the rail. For a `Signature` rail:
/// a forged signature, a missing one, and a genuine one over a body altered
/// after signing are each `Invalid`; the genuine one is `Verified`; and with
/// no secret configured the answer is `NoSecret`, whatever the header says.
/// For a `None` rail, the same requests are each `NotChecked`, with a secret
/// configured that it must not read.
///
/// **Mutation-checked** (`docs/status/verification/2026-10-23-webhook-signatures.md`):
/// a Notch Pay `verify_callback` that always answers `Verified` fails the
/// forged row, and one that answers the port's default fails the genuine one.
///
/// No container: the check is pure CPU over what arrived, and must stay so.
/// The configuration points at a closed port, so a check that reached for
/// the rail would fail to connect rather than pass.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_forged_callback_is_refused_by_a_rail_that_checks(
    #[case] rail_under_test: RailUnderTest,
) {
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let adapter: Box<dyn ProviderAdapter> = match rail_under_test {
        RailUnderTest::MtnMomo => Box::new(vpay_adapter_mtn_momo::Adapter::new(http)),
        RailUnderTest::OrangeMoney => Box::new(vpay_adapter_orange_money::Adapter::new(http)),
        RailUnderTest::NotchPay => Box::new(vpay_adapter_notchpay::Adapter::new(http)),
    };
    let check = adapter.capabilities().callback_check;
    let body = documented_callback_body(rail_under_test, REF_ACCEPTED);
    let genuine = documented_callback_signature(rail_under_test, CALLBACK_SIGNING_SECRET, &body);
    assert_eq!(
        genuine.is_some(),
        check == CallbackCheck::Signature,
        "{}: a rail that declares a signature check must have a signing row here, and only one",
        adapter.code()
    );
    let forged = documented_callback_signature(rail_under_test, "forger-secret-test_0004", &body)
        .unwrap_or_default();

    let config_with = |secret: Option<&str>| ProviderConfig {
        base_url: "http://127.0.0.1:1".to_owned(),
        callback_url: format!("http://127.0.0.1:1/provider/{}/callback", adapter.code()),
        currency: Currency::Xaf,
        settings: BTreeMap::new(),
        credentials: secret
            .map(|secret| {
                BTreeMap::from([(
                    vpay_provider::CALLBACK_SIGNING_SECRET.to_owned(),
                    secret.to_owned(),
                )])
            })
            .unwrap_or_default(),
        connect_timeout: SHORT_REQUEST_TIMEOUT,
        request_timeout: SHORT_REQUEST_TIMEOUT,
    };
    let configured = config_with(Some(CALLBACK_SIGNING_SECRET));
    let unconfigured = config_with(None);
    let charge = ChargeRef {
        reference_id: REF_ACCEPTED,
        method_type: None,
        amount: Money::new(5_000, Currency::Xaf).expect("non-negative"),
        payer_ref: Some("237600000000".to_owned()),
        ref_extra: submitted_key_material(rail_under_test, REF_ACCEPTED),
        return_url: None,
    };
    let verdict =
        |headers, body, config| verdict_of(adapter.as_ref(), &charge, headers, body, config);

    let none = vpay_provider::callback::HeaderMap::new();
    let mut altered = body.clone();
    altered.extend_from_slice(b" ");
    let genuine_headers = genuine.clone().unwrap_or_default();
    let refused = [
        ("a forged signature", &forged, &body),
        ("no signature", &none, &body),
        ("a body altered after signing", &genuine_headers, &altered),
    ];

    match check {
        CallbackCheck::Signature => {
            for (what, headers, body) in refused {
                let answer = verdict(headers, body, &configured).await;
                assert!(
                    matches!(answer, CallbackVerdict::Invalid(_)),
                    "{}: {what} must be refused, got {answer:?}",
                    adapter.code()
                );
                assert!(!answer.admits_pull_forward());
            }
            assert_eq!(
                verdict(&genuine_headers, &body, &configured).await,
                CallbackVerdict::Verified,
                "{}: the rail's own signature must verify",
                adapter.code()
            );
            for headers in [&genuine_headers, &forged, &none] {
                assert_eq!(
                    verdict(headers, &body, &unconfigured).await,
                    CallbackVerdict::NoSecret,
                    "{}: no secret configured is NoSecret, whatever the header says",
                    adapter.code()
                );
            }
        }
        CallbackCheck::None => {
            for (what, headers, body) in refused {
                assert_eq!(
                    verdict(headers, body, &configured).await,
                    CallbackVerdict::NotChecked,
                    "{}: {what}: a rail that checks nothing must say so",
                    adapter.code()
                );
            }
        }
        CallbackCheck::BodyToken => panic!(
            "{}: no rail declared BodyToken when this case was written; add its rows (a stored \
             and a received token, equal and unequal) before declaring it",
            adapter.code()
        ),
    }
}

/// One callback check, as the route asks it.
async fn verdict_of(
    adapter: &dyn ProviderAdapter,
    charge: &ChargeRef,
    headers: &vpay_provider::callback::HeaderMap,
    body: &[u8],
    config: &ProviderConfig,
) -> CallbackVerdict {
    let request = CallbackRequest {
        headers,
        body,
        received_at: std::time::SystemTime::now(),
    };
    adapter.verify_callback(&request, charge, config).await
}

/// A payee's number that belongs to nobody, as a merchant sends it.
///
/// One constant rather than a literal per case, because every assertion about
/// it is a *negative* one — "this string must not appear in an error, a log
/// line or a metric label" — and a second spelling is a second string those
/// assertions would not be looking for.
const DOCUMENTATION_MSISDN: &str = "+237600000200";

/// The same payee as [`DOCUMENTATION_MSISDN`], in the shape the rail is
/// given: `RefundTarget::mobile_money` canonicalises to digits only, no `+`,
/// matching the `partyId` both adapters already send on the charge path.
///
/// Two constants because the boundary between them is what the maintainer
/// decided on 2026-09-15, and a test that used one string for both would not
/// notice if the canonicalisation stopped happening. The negative assertions
/// below check **both**: a redaction that hid the `+` form and printed the
/// digits would have leaked the number just the same.
const DOCUMENTATION_MSISDN_CANONICAL: &str = "237600000200";

/// A destination for whatever the rail under test declares it needs, built
/// from the capability value alone.
///
/// This is the branch the core makes (RFC-0003 § 1), written once here so
/// that no case in this file has to know which rail wants a payee — which is
/// the same rule the production code is held to, and the reason the suite can
/// be parameterised over both rails at all.
///
/// The number is [`DOCUMENTATION_MSISDN`] and belongs to nobody. It is passed
/// to rails whose `refund` is unbuilt, so nothing is ever sent anywhere.
fn destination_for(destination: RefundDestination) -> Option<RefundTarget> {
    match destination {
        RefundDestination::Required => Some(
            RefundTarget::mobile_money(DOCUMENTATION_MSISDN)
                .expect("the documentation MSISDN is a valid payee"),
        ),
        // Not "no destination handy": an `Origin` rail returns money to the
        // instrument that paid, and offering it a payee would be asking it to
        // ignore one.
        RefundDestination::Origin => None,
    }
}

/// Pins the helper above, because nothing else can.
///
/// Both rails this workspace carries declare `Required`, so the `Origin` arm
/// has no caller in this file and the `Required` arm is passed to two
/// `refund` implementations that ignore their argument — both of them unbuilt
/// `NotImplemented` tokens since RFC-0003 § 5. Measured on 2026-09-15:
/// with the `Required` arm returning `None`, all 54 cases in this suite still
/// passed. This case is what makes the helper a claim rather than a comment,
/// and the per-rail half is asserted in
/// [`a_rail_without_the_refund_capability_answers_unsupported`] against the
/// adapter's own declaration rather than against this table.
#[test]
fn a_destination_is_offered_exactly_when_the_capability_demands_one() {
    assert!(
        destination_for(RefundDestination::Required).is_some(),
        "a Required rail must be handed a payee (RFC-0003 section 1)"
    );
    assert!(
        destination_for(RefundDestination::Origin).is_none(),
        "an Origin rail returns money to the instrument that paid; offering \
         it a payee would be asking it to ignore one"
    );
}

/// A rail that demands a payee parses one out of its **own** wire shape, and
/// refuses an empty sub-map.
///
/// RFC-0003 open question 4, decided 2026-09-15: the adapter owns the wire
/// keys, symmetric with `parse_callback`, so that a future non-mobile-money
/// upstream costs no core change. This case is the cross-rail half of that
/// contract — each adapter's own suite pins its key and its refusals; what is
/// asserted here is the property no adapter can assert about itself, that a
/// rail declaring `Required` has actually *overridden* the port's default
/// instead of inheriting its `Unsupported`.
///
/// No container: parsing a merchant's parameters is pure, and
/// `parse_destination` is synchronous precisely so it cannot become anything
/// else.
///
/// Both arms assert. Both rails this workspace carries declare `Required`
/// today, so the `Origin` arm has no case running against it — it is written
/// as an assertion rather than an early return so that a rail added or
/// flipped tomorrow is checked rather than silently skipped.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
fn a_required_rail_parses_its_own_destination(#[case] rail_under_test: RailUnderTest) {
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let adapter: Box<dyn ProviderAdapter> = match rail_under_test {
        RailUnderTest::MtnMomo => Box::new(vpay_adapter_mtn_momo::Adapter::new(http)),
        RailUnderTest::OrangeMoney => Box::new(vpay_adapter_orange_money::Adapter::new(http)),
        RailUnderTest::NotchPay => Box::new(vpay_adapter_notchpay::Adapter::new(http)),
    };

    // The rail's own wire keys are the adapter's business, so this suite
    // cannot spell them. It builds the map the *merchant* sends — which is
    // how the number arrives — and asks the adapter what it makes of it.
    let mut documented = serde_json::Map::new();
    documented.insert(
        "msisdn".to_owned(),
        serde_json::Value::String(DOCUMENTATION_MSISDN.to_owned()),
    );

    // The capability, never the code (ADR-0002): the same branch the core
    // makes before it decides whether to call at all.
    match adapter.capabilities().refund_destination {
        RefundDestination::Required => {
            let parsed = adapter
                .parse_destination(&documented)
                .unwrap_or_else(|error| {
                    panic!(
                        "a rail declaring Required must override parse_destination; taking the \
                     port's default answers {error:?}"
                    )
                });
            assert_eq!(
                parsed.msisdn(),
                DOCUMENTATION_MSISDN_CANONICAL,
                "the payee the merchant nominated is the payee the adapter carries, in the \
                 canonical shape the rail is given"
            );

            // A well-formed string that is not a usable payee. Every rail
            // refuses it, and none of them decides that for itself: the
            // refusal comes from `RefundTarget::mobile_money`, which is the
            // whole point of the constructor being fallible (maintainer's
            // decision, 2026-09-15). The bare national form is the case that
            // matters — `GET /v1/account_holders` accepts it, because it
            // knows it is in Cameroon, and a market-agnostic crate with no
            // country must not guess one for money going out.
            for not_a_payee in ["600000200", "not a phone number", "+0600000200", "+1234567"] {
                let mut map = serde_json::Map::new();
                map.insert(
                    "msisdn".to_owned(),
                    serde_json::Value::String(not_a_payee.to_owned()),
                );
                let refused = adapter.parse_destination(&map);
                assert!(
                    matches!(refused, Err(ProviderError::Malformed { .. })),
                    "{not_a_payee:?} is not a payee any rail may be given: {refused:?}"
                );
                let refused = refused.expect_err("refused just above");
                for rendered in [format!("{refused}"), format!("{refused:?}")] {
                    assert!(
                        !rendered.contains(not_a_payee),
                        "a refusal must name the rule, never the number: {rendered}"
                    );
                }
            }

            // The decisive one. An empty sub-map is what
            // `destination[<rail_code>]` with nothing under it produces, and
            // an `Ok` here is a refund addressed to nobody.
            let refused = adapter.parse_destination(&serde_json::Map::new());
            assert!(
                matches!(refused, Err(ProviderError::Malformed { .. })),
                "an empty destination is Malformed, never a silent success: {refused:?}"
            );
            // A refusal that had the number in scope. Asserting this
            // against the *empty*-map refusal above would have been
            // unfalsifiable — the number was never handed in, so no
            // implementation could have echoed it. Measured on 2026-09-15:
            // with both adapters appending `{raw:?}` to their message, that
            // version of this assertion still passed. This key is one no
            // rail uses, so every adapter refuses and every refusal is one
            // that held the payee's number a moment earlier.
            let mut wrong_key = serde_json::Map::new();
            wrong_key.insert(
                "not_a_key_any_rail_names".to_owned(),
                serde_json::Value::String(DOCUMENTATION_MSISDN.to_owned()),
            );
            let refused = adapter.parse_destination(&wrong_key);
            assert!(
                matches!(refused, Err(ProviderError::Malformed { .. })),
                "a destination under a key no rail names is Malformed: {refused:?}"
            );
            let refused = refused.expect_err("refused just above");
            for rendered in [format!("{refused}"), format!("{refused:?}")] {
                for spelling in [DOCUMENTATION_MSISDN, DOCUMENTATION_MSISDN_CANONICAL] {
                    assert!(
                        !rendered.contains(spelling),
                        "no refusal may echo a payee's number, in either spelling: {rendered}"
                    );
                }
            }
        }
        RefundDestination::Origin => {
            // Nothing to parse: money goes back the way it came. The port's
            // default is the permanent answer, and the core is meant to have
            // refused the request before this was ever reachable.
            let refused = adapter.parse_destination(&documented);
            assert!(
                matches!(refused, Err(ProviderError::Unsupported)),
                "an Origin rail has no destination to parse: {refused:?}"
            );
        }
    }
}

/// A refund reference the rail accepts.
///
/// Deliberately **not** [`REF_ACCEPTED`]: the refund path's reference is the
/// refund's own (`Adapter::refund` § "Which reference the transfer carries"),
/// and a suite that reused the charge's would be modelling the very
/// confusion RFC-0003 leaves open.
const REF_REFUND_ACCEPTED: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0d02);

/// The payee a refund is addressed to in the cases below, in the shape a
/// merchant sends it. Belongs to nobody; it is the account-holder family's
/// registered-holder number.
const REFUND_PAYEE: &str = "+237600000200";

/// The same payee in the canonical rail-facing shape
/// [`RefundTarget::mobile_money`] produces.
const REFUND_PAYEE_CANONICAL: &str = "237600000200";

/// A payee the rail has no record of. The account-holder family's "no
/// record" number, reused so one table answers both questions.
const REFUND_PAYEE_UNREGISTERED: &str = "+237600000404";

/// Whether the rail under test can actually execute a refund — and, when it
/// cannot, the assertion that it says so in the one way that is honest for
/// its reason.
///
/// [`claims_account_holder_lookup`]'s shape, for the same reason: the wire
/// cases below must not be *silently* skipped on a rail that cannot refund,
/// they must **assert** the absence. A rail that builds its refund tomorrow
/// starts running every one of them without an edit here.
///
/// # Three states, not two — and why the third exists
///
/// This helper tested one thing until 2026-09-15: `supports_refunds`. That was
/// enough while the workspace's two rails were "MTN, whose refund was a token"
/// and "Orange, which declared `supports_refunds: false`". Both halves moved
/// that day, on two different branches, and the pair they left behind is one
/// this helper could not express:
///
/// | Rail           | `supports_refunds` | `refund`                                 |
/// | -------------- | ------------------ | ---------------------------------------- |
/// | `mtn_momo`     | `true`             | written — MTN's Disbursements `transfer` |
/// | `orange_money` | `true`             | `NotImplemented("orange_money::refund")` |
///
/// Orange's flag flipped because RFC-0003 § 5 decided an Orange refund *is* an
/// outbound transfer — the rail refunds, and `Unsupported` would be a lie
/// about Orange — while the call itself is unbuilt because this repository has
/// no Orange transfer specification. So "advertises refunds" stopped implying
/// "has a refund to exercise", and the wire cases below, which drive a real
/// call at a real container, would otherwise run against a rail that answers a
/// token: gating them on the capability alone made
/// [`a_duplicate_refund_reference_is_accepted_and_never_paid_twice`] fail on
/// `orange_money` the moment the two branches were brought together.
///
/// The third state is **not** a silent skip. A rail that declares the
/// capability and has not built the call owes a `NotImplemented` token naming
/// *itself* — never `Unsupported`, which would be a claim about the rail, and
/// never `Ok`, which would be a refund nobody made. That is asserted here, on
/// the same rail and through the same container the wire cases use, so the
/// `orange_money` parameterisation of every case below still proves something.
/// The behavioural contract as a whole stays in
/// [`a_rail_without_the_refund_capability_answers_unsupported`].
async fn claims_refunds(rail: &Rail, destination: Option<&RefundTarget>) -> bool {
    let charge = rail.charge(REF_ACCEPTED);
    let outcome = rail
        .adapter
        .refund(&charge, charge.amount, destination, &rail.config)
        .await;

    if !rail.adapter.capabilities().supports_refunds {
        assert!(
            matches!(outcome, Err(ProviderError::Unsupported)),
            "{}: a rail with no refund API must answer Unsupported, not NotImplemented and \
             certainly not Ok: {outcome:?}",
            rail.adapter.code(),
        );
        return false;
    }

    // Declared, and unbuilt. The token names this rail, for the reason
    // `a_rail_without_the_refund_capability_answers_unsupported` gives:
    // `verify-status` compares token strings and cannot tell which adapter
    // answered one, so a copy-pasted token would keep that gate green while
    // the status page named the wrong rail's gap.
    if let Err(ProviderError::NotImplemented(token)) = &outcome {
        assert_eq!(
            *token,
            format!("{}::refund", rail.adapter.code()),
            "{}: an unbuilt refund declares its own rail",
            rail.adapter.code(),
        );
        return false;
    }

    // Declared and built. Whatever else the probe answered is the stub's
    // business and the cases below make their own call; what is refused here
    // is the one answer a rail advertising refunds must never give.
    assert!(
        !matches!(outcome, Err(ProviderError::Unsupported)),
        "{}: a rail advertising supports_refunds must not answer Unsupported: {outcome:?}",
        rail.adapter.code(),
    );
    true
}

/// The payee, parsed through the adapter's **own** `parse_destination` rather
/// than built by this suite.
///
/// That is the path a merchant's `destination[<rail_code>]` actually takes,
/// and it means these cases exercise the wire key the adapter owns as well as
/// the transfer it produces. `None` on a rail that returns money to the
/// instrument that paid.
fn refund_destination(rail: &Rail, msisdn: &str) -> Option<RefundTarget> {
    match rail.adapter.capabilities().refund_destination {
        RefundDestination::Required => {
            let mut raw = serde_json::Map::new();
            raw.insert(
                "msisdn".to_owned(),
                serde_json::Value::String(msisdn.to_owned()),
            );
            Some(
                rail.adapter
                    .parse_destination(&raw)
                    .expect("a Required rail parses the documentation payee"),
            )
        }
        RefundDestination::Origin => None,
    }
}

/// **The refund wire case.** A rail that refunds is asked to, against a real
/// container, and answers that it accepted the transfer.
///
/// # What an `Ok` here proves that no unit test can
///
/// MTN's stub answers `202` on `/disbursement/v1_0/transfer` **only** when
/// the request carries the bearer minted from `/disbursement/token/` and the
/// per-product `Ocp-Apim-Subscription-Key`
/// (`wiremock/mtn/mappings/transfer.json`). Anything else — the Collections
/// bearer the adapter already has cached from an earlier call in the same
/// process, the Collections subscription key, a plural path segment — matches
/// no mapping, WireMock answers 404, and the adapter raises
/// `ProviderError::Config`. So the `Ok` is the assertion that the refund was
/// minted and addressed under the *right product*, which is the whole of what
/// "a separate subscription key and a separately-scoped token" means.
///
/// The `submit` before it is not decoration: it puts a **Collections** bearer
/// in the adapter's cache first, so this case fails if the refund reuses it.
/// Without that line the adapter's cache is empty and the wrong-scope bug is
/// unreachable.
///
/// # What it does NOT prove
///
/// That MTN behaves this way. Nothing in this repository has ever called
/// MTN's Disbursements product; the stub is a transcription of MTN's
/// published `Transfer` operation and a stub faithful to the documentation
/// but not to the rail would pass. `docs/flows/adapter-mtn-momo.md` § "Not
/// proven" and `docs/status.md` say so in the same words.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_refund_on_a_rail_that_refunds_reaches_the_rail_and_is_accepted(
    #[case] rail: RailUnderTest,
) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let destination = refund_destination(&rail, REFUND_PAYEE);
    if !claims_refunds(&rail, destination.as_ref()).await {
        return;
    }

    // Warm the charge path's token cache first — see the doc comment. A
    // refund that reused this bearer would be sending a Collections-scoped
    // token to a money-out endpoint, and that is the mutation this line
    // makes reachable.
    let charge = rail.charge(REF_ACCEPTED);
    rail.submit_as_the_core(&charge)
        .await
        .expect("the charge path still works");

    let refund_charge = rail.charge(REF_REFUND_ACCEPTED);
    let refunded = rail
        .adapter
        .refund(
            &refund_charge,
            refund_charge.amount,
            destination.as_ref(),
            &rail.config,
        )
        .await
        .unwrap_or_else(|error| {
            panic!(
                "{}: the rail accepted nothing — a 404 here means the request did not match \
                 the disbursement-scoped mapping, i.e. the wrong product's credentials or \
                 the wrong token: {error:?}",
                rail.adapter.code(),
            )
        });

    // Issue #46's distinction, on the one path that could ever fill it.
    // `None` is "the rail did not report a fee"; `Some(0)` would be "the rail
    // said it was free". MTN's documented transfer response carries no fee
    // field, so `None` is the only honest answer and an adapter that
    // invented a zero would be putting a number in a settlement statement.
    assert!(
        refunded.fee.is_none(),
        "{}: no rail in this workspace reports a refund fee, and an unreported fee is None \
         and never Some(0): {:?}",
        rail.adapter.code(),
        refunded.fee,
    );
}

/// The payee the merchant nominated is the payee **on the wire**, and the
/// charge's payer is not.
///
/// Asserted against the stub's own request journal rather than against the
/// return value, because the return value cannot tell the two apart: a 202 is
/// a 202 whoever the money was addressed to. This is the case that would
/// catch a `refund` that reached for `charge.payer_ref` — which on a
/// third-party refund is a different human — or that sent `payer` instead of
/// `payee`, or that sent the merchant's `+`-prefixed spelling where the rail
/// takes digits.
///
/// The pattern is rail-specific *data* ([`refund_body_pattern`]), one shared
/// body, exactly as [`callback_url_pattern`] is.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn the_refund_is_addressed_to_the_payee_the_merchant_nominated(
    #[case] rail_under_test: RailUnderTest,
) {
    let rail = start(rail_under_test, Credentials::Valid, Duration::from_secs(10)).await;
    let destination = refund_destination(&rail, REFUND_PAYEE);
    if !claims_refunds(&rail, destination.as_ref()).await {
        return;
    }

    let charge = rail.charge(REF_REFUND_ACCEPTED);
    rail.adapter
        .refund(&charge, charge.amount, destination.as_ref(), &rail.config)
        .await
        .expect("the rail accepts the transfer");

    let Some(pattern) = refund_body_pattern(rail_under_test, REF_REFUND_ACCEPTED) else {
        panic!(
            "{}: a rail that refunds owes this suite a request pattern for its refund body",
            rail.adapter.code(),
        );
    };
    assert_eq!(
        requests_matching(&rail, &pattern).await,
        1,
        "{}: the refund the rail received did not carry the nominated payee, in the \
         canonical shape, under the reference the core supplied",
        rail.adapter.code(),
    );
}

/// A payee the rail has no record of is a **decline**, not a transport
/// failure and not an accepted transfer.
///
/// The distinction issue #47's whole account-holder lookup exists around,
/// reached here from the other end: the rail itself saying "no such party".
/// Reported as `Rejected` with the rail's own word preserved, so an operator
/// reading a `failure_raw` sees what MTN said.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_refund_to_a_payee_the_rail_rejects_is_a_decline_and_never_an_accepted_transfer(
    #[case] rail: RailUnderTest,
) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let destination = refund_destination(&rail, REFUND_PAYEE_UNREGISTERED);
    if !claims_refunds(&rail, destination.as_ref()).await {
        return;
    }

    let charge = rail.charge(REF_REFUND_ACCEPTED);
    let outcome = rail
        .adapter
        .refund(&charge, charge.amount, destination.as_ref(), &rail.config)
        .await;

    let Err(ProviderError::Rejected { code, message, .. }) = &outcome else {
        panic!(
            "{}: a payee the rail refuses is a decision the rail made, not a transport \
             failure and emphatically not an accepted transfer: {outcome:?}",
            rail.adapter.code(),
        );
    };
    assert_eq!(
        *code,
        FailureCode::InvalidPayee,
        "{}: {message}",
        rail.adapter.code(),
    );
    // A refusal must never echo the payee's number, in either spelling —
    // `ProviderError`'s context is rendered into every log line it reaches.
    for rendered in [format!("{outcome:?}"), message.clone()] {
        for spelling in [REFUND_PAYEE_UNREGISTERED, "237600000404"] {
            assert!(
                !rendered.contains(spelling),
                "{}: a refusal carried the payee's number: {rendered}",
                rail.adapter.code(),
            );
        }
    }
}

/// A refund reference the rail has already seen is reported as **accepted**,
/// which is what makes a retry after a crash safe rather than a second
/// payout.
///
/// The money-out twin of `duplicate_submit_reports_submitted_not_an_error`,
/// and the more dangerous of the two: reporting this as a failure would have
/// a caller re-instruct a transfer the rail already holds.
///
/// See `Adapter::refund` § "Which reference the transfer carries" for the
/// invariant this rests on — it is safe because the reference is the
/// *refund's* own, and RFC-0003 records that the core has not yet been
/// written to guarantee it.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_duplicate_refund_reference_is_accepted_and_never_paid_twice(
    #[case] rail: RailUnderTest,
) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let destination = refund_destination(&rail, REFUND_PAYEE);
    if !claims_refunds(&rail, destination.as_ref()).await {
        return;
    }

    let charge = rail.charge(REF_DUPLICATE);
    let refunded = rail
        .adapter
        .refund(&charge, charge.amount, destination.as_ref(), &rail.config)
        .await;
    assert!(
        refunded.is_ok(),
        "{}: a reference the rail already holds means the transfer was already instructed; \
         an error here makes a crash-retry pay the payee twice: {refunded:?}",
        rail.adapter.code(),
    );
}

/// **The privacy case, on the money-out path.** A refund that reaches a real
/// rail stub puts the payee's number in no log line, in either spelling.
///
/// `RefundTarget`'s redacting `Debug` is only half the guarantee: it stops a
/// `{:?}` and does nothing about a `%destination.msisdn()`, which is one line
/// and looks helpful. The only witness for "it was not logged" is what was
/// logged, so this installs a scoped subscriber over the call and greps —
/// [`an_account_holder_body_of_personal_data_yields_a_name_and_leaks_nothing`]'s
/// reasoning, applied where the number is a *payee's* rather than a payer's.
///
/// Both spellings, because a message that hid the `+` form and printed the
/// canonical digits would have leaked the number just the same.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_refund_never_puts_the_payees_number_in_a_log_line(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let destination = refund_destination(&rail, REFUND_PAYEE);
    if !claims_refunds(&rail, destination.as_ref()).await {
        return;
    }

    let sink = CapturedLog::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(sink.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();

    let charge = rail.charge(REF_REFUND_ACCEPTED);
    // `set_default`, not `with_default`: the call is async and the guard has
    // to be held across the `.await`.
    let guard = tracing::subscriber::set_default(subscriber);
    let outcome = rail
        .adapter
        .refund(&charge, charge.amount, destination.as_ref(), &rail.config)
        .await;
    drop(guard);

    outcome.expect("the rail accepts the transfer");

    let logged = sink.contents();
    assert!(
        !logged.is_empty(),
        "{}: nothing was captured at all, so every assertion below would pass vacuously — \
         the adapter logs at least one debug line per rail call",
        rail.adapter.code(),
    );
    for spelling in [REFUND_PAYEE, REFUND_PAYEE_CANONICAL] {
        assert!(
            !logged.contains(spelling),
            "{}: the payee's number reached a log line as `{spelling}`:\n{logged}",
            rail.adapter.code(),
        );
    }
}

/// The behavioural half of the refund contract, on a configured rail.
///
/// Proves a rail with no refund API answers the permanent
/// [`ProviderError::Unsupported`] — not `NotImplemented`, because there is
/// nothing to build — and that a rail which *does* advertise refunds never
/// answers `Unsupported` and, while its call is unbuilt, names *itself* in
/// the token it answers instead. One rail still carries such a token —
/// `orange_money::refund`, since 2026-09-15 — and this case is what keeps it
/// honest, which is why it runs rather than being `#[ignore]`d for it.
///
/// # Which arm runs, and the one that no longer does
///
/// Until 2026-09-15 the `Unsupported` arm ran on `orange_money`, the
/// workspace's one rail declaring `supports_refunds: false`. RFC-0003 § 5
/// flipped that flag — an Orange refund is an outbound transfer, so the rail
/// can refund and it is vpay that has not built the call — and **no rail in
/// this workspace now declares the capability off**. That arm still asserts;
/// it simply has nothing to assert against, exactly like the `Origin` arm of
/// [`a_required_rail_parses_its_own_destination`], and it is kept for the
/// same reason: a rail added or flipped tomorrow is checked rather than
/// silently skipped.
///
/// Deleting it would have made this suite green while retiring a rule nobody
/// decided to retire. Keeping it is not the same as still proving it, so the
/// property it exercised — the port's `refund` default is `Unsupported` —
/// moved to `a_rail_with_no_refund_api_takes_the_default_and_answers_unsupported`
/// in `vpay-provider`, on a stub that overrides nothing. What that unit test
/// cannot recover is the *configured-rail* half: this case reached a real
/// adapter through a real container, and no adapter is left to reach.
///
/// The name still says `without_the_refund_capability`, which now describes
/// the arm that does not run. It is kept because three live pages and a dated
/// verification record cite it by name; renaming it would orphan those
/// references, including a record that must not be rewritten.
///
/// # What the live arm is worth, and what it stopped being worth
///
/// It is the assertion that catches this very change half-done: flipping
/// `supports_refunds` to `true` without overriding `refund` leaves the
/// adapter answering the port's `Unsupported`, and fails here.
///
/// _(Until 2026-09-15 the `mtn_momo` case also kept that rail's
/// `NotImplemented` token honest while Disbursements was unbuilt. That token
/// is retired and the call is written, so on MTN what is left here is the
/// weaker half: whatever a refunding rail answers, it is not "this rail
/// cannot refund". The *stronger* claim — that the refund reaches a rail and
/// is accepted — is
/// [`a_refund_on_a_rail_that_refunds_reaches_the_rail_and_is_accepted`],
/// which is a wire case against a container. On `orange_money` the token arm
/// above is still the live assertion.)_
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_rail_without_the_refund_capability_answers_unsupported(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_ACCEPTED);
    let amount = charge.amount;

    // The destination is chosen from the rail's *capability*, never from its
    // code (ADR-0002) — the same branch the core will make. A `Required` rail
    // gets a payee; an `Origin` rail gets none, because sending one would be
    // a destination the rail was never told about.
    let destination = destination_for(rail.adapter.capabilities().refund_destination);
    // The invariant the core owes `ProviderAdapter::refund`: a destination is
    // present exactly when the rail declares `Required`. Asserted against the
    // adapter's own capability, not against `destination_for`'s table, so an
    // inverted helper is a failure here rather than an argument two unbuilt
    // `refund` bodies silently discard.
    assert_eq!(
        destination.is_some(),
        rail.adapter.capabilities().refund_destination == RefundDestination::Required,
        "a payee is supplied exactly when the capability demands one (RFC-0003 section 1)"
    );
    let outcome = rail
        .adapter
        .refund(&charge, amount, destination.as_ref(), &rail.config)
        .await;

    if rail.adapter.capabilities().supports_refunds {
        // A rail that *can* refund must not claim the operation is
        // unsupported — whatever else it answers while the call is unbuilt.
        assert!(
            !matches!(outcome, Err(ProviderError::Unsupported)),
            "a rail advertising supports_refunds must not answer Unsupported: {outcome:?}"
        );
        // And when what it answers is a token, the token names *this* rail.
        // `verify-status` matches `docs/status.md`'s bullets against these
        // strings verbatim and cannot tell which rail a token came from, so
        // a copy-pasted `mtn_momo::refund` in the Orange adapter would keep
        // that gate green while the status page named the wrong rail's gap.
        if let Err(ProviderError::NotImplemented(token)) = &outcome {
            assert!(
                token.starts_with(&format!("{}::", rail.adapter.code())),
                "an unbuilt refund declares its own rail: {} answered {token:?}",
                rail.adapter.code()
            );
        }
    } else {
        // `Unsupported`, not `NotImplemented`: there is nothing to build. The
        // rail has no refund API, the capability says so, and the core is
        // meant to have branched before it ever called (ADR-0002).
        assert!(
            matches!(outcome, Err(ProviderError::Unsupported)),
            "a rail with no refund API must answer Unsupported, not NotImplemented: {outcome:?}"
        );
    }
}

/// Proves `query_status` reports what the rail says *now* and never caches its
/// first answer: one charge, two calls, `Pending` then a success, through a
/// WireMock scenario. The poll ladder in `docs/flows/reconciler.md` is built
/// entirely on that property.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn pending_then_successful_walks_the_scenario(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_SCENARIO);

    let first = rail
        .adapter
        .query_status(&charge, &rail.config)
        .await
        .expect("the first status query answers");
    let second = rail
        .adapter
        .query_status(&charge, &rail.config)
        .await
        .expect("the second status query answers");

    // `query_status` must stay callable and must report what the rail says
    // *now*, not a cached first answer — the poll ladder in
    // docs/flows/reconciler.md is built entirely on that.
    assert_eq!(first, ChargeStatus::Pending);
    assert!(
        matches!(second, ChargeStatus::Succeeded { .. }),
        "the scenario's second answer must be a success: {second:?}"
    );
}

/// Proves a rail's `3xx` is **refused**, and — decisively — that the
/// `Location` is never requested.
///
/// The finding this pins: reqwest follows up to ten redirects by default and
/// strips only `Authorization`, `Cookie` and `Proxy-Authorization` on a
/// cross-host hop. Every header a rail adapter actually authenticates with is
/// therefore replayed — MTN's `Ocp-Apim-Subscription-Key`,
/// `X-Target-Environment`, `X-Reference-Id`, `X-Callback-Url` — and a 307 or
/// 308 replays the request *body*, which on Orange's `webpayment` carries
/// `merchant_key`. A rail answering `302 Location: https://attacker.example/`
/// would have been handed a merchant's rail credentials and the identity of a
/// live charge.
///
/// Two independent assertions, because the return value alone is not enough:
/// a followed redirect could plausibly still end in an error, and the
/// assertion would pass while the credentials had already left. So the stubs
/// answer the `Location` with the rail's **accepted** status, which makes a
/// followed redirect an `Ok(Submitted)` the `expect_err` catches, and the
/// stub's own request journal is then asked whether the path was ever
/// requested at all. The journal is the decisive one.
///
/// `Malformed`, and nothing else. This accepted `Malformed | Transport`
/// until the Step 3 review, on the reasoning that where a 3xx lands is a
/// detail of each adapter's own table. Both adapters now answer it from an
/// explicit `status.is_redirection()` arm, on every call, so the
/// alternative bought nothing and cost the assertion its edge: `Transport`
/// is the *retryable* category (`docs/flows/errors.md`), and a rail
/// answering 3xx is a rail to stop and look at, not one to poll again on a
/// ladder. Accepting both classifications meant this case could not tell
/// the two apart — including for a rail added tomorrow, which is the whole
/// point of a conformance suite.
///
/// What that does **not** claim, because it is not true of either adapter
/// today: that deleting the arm would make this case fail. MTN's
/// `submit_outcome` falls through to a `Malformed` catch-all, so the
/// classification survives the deletion; Orange's `webpayment` falls
/// through to `Rejected { provider_error }`, which this case has always
/// caught. The narrowing is about what the suite *permits* a rail to do,
/// and it was checked to be non-vacuous by temporarily answering
/// `Transport` from MTN's `submit_outcome` redirect arm and watching the
/// `mtn_momo` half of this case fail on exactly that value.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn redirects_are_refused_and_never_followed(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_REDIRECT);

    let error = rail
        .submit_as_the_core(&charge)
        .await
        .expect_err("a redirect is not an accepted charge; the rail pointed elsewhere");

    assert!(
        matches!(error, ProviderError::Malformed { .. }),
        "a 3xx must not be read as a decline, an acceptance, or a retryable transport \
         failure. `Transport` is the category the worker retries on a ladder, and a rail \
         answering redirects is one to stop and look at — its charge's fate is unknown, \
         which is what `Malformed` says: {error:?}"
    );
    assert_eq!(
        requests_recorded_for(&rail, REDIRECT_TARGET).await,
        0,
        "the Location was requested: the rail's credentials and this charge's identity \
         were replayed at whatever host answered it"
    );
}

/// Proves a rail cannot decide how much memory this process allocates.
///
/// `Response::text()`/`bytes()` read to end of stream. One worker task per
/// charge, each willing to buffer whatever a rail sends, is a memory
/// exhaustion whose size the peer chooses — and the peer here is a host
/// reached over the internet, which on a bad day is a load balancer's error
/// page and on a worse one is not the rail at all.
///
/// The stubbed body is a *valid, successful* status padded past the cap, so
/// the case cannot pass for the wrong reason: without the bound the adapter
/// would parse it and answer `Succeeded`. The assertion on the message is
/// what makes this a test of the **cap** rather than of any old parse
/// failure — the error has to name the limit that was hit.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn an_oversized_rail_body_is_refused_at_the_cap(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    let charge = rail.charge(REF_HUGE);

    let error = rail
        .adapter
        .query_status(&charge, &rail.config)
        .await
        .expect_err("a body past the cap must not be buffered and parsed");

    let message = error.to_string();
    match &error {
        ProviderError::Malformed { .. } => assert!(
            message.contains(&vpay_provider::http::MAX_RAIL_BODY_BYTES.to_string()),
            "the refusal must name the cap it hit, so an operator can tell it from any \
             other parse failure: {message}"
        ),
        other => panic!("expected Malformed naming the body cap, got {other:?}"),
    }
}

// --------------------------------------------------------------------------
// Account-holder lookups (issue #47).
//
// Five cases, each parameterised over both rails out of ONE body. Nothing
// below branches on `RailUnderTest`: the branch is
// `capabilities().supports_account_holder_lookup`, a capability *value*, so
// "Orange has no such API" is asserted rather than skipped, and a third rail
// added tomorrow is covered by declaring the flag and adding one mappings
// file. The pattern is exactly the one
// `a_rail_without_the_refund_capability_answers_unsupported` already sets.
// --------------------------------------------------------------------------

/// Asserts the shared refusal a rail without the capability must produce,
/// and answers whether the caller should go on.
///
/// A helper rather than a copied four-line `if` in each case below, because
/// the refusal is the *same* contract every time and a copy is what
/// eventually says `NotImplemented` in one case and `Unsupported` in
/// another. Returns `true` when this rail does claim the capability and the
/// case's real assertions should run.
///
/// `Unsupported` and never `NotImplemented`: there is nothing for Orange to
/// build. Its Web Payment product documents no account-holder API, so the
/// capability is a permanent answer the core branches on (ADR-0002), and a
/// `NotImplemented` token would claim work someone owes.
async fn claims_account_holder_lookup(rail: &Rail) -> bool {
    if rail.adapter.capabilities().supports_account_holder_lookup {
        return true;
    }
    let outcome = rail
        .adapter
        .account_holder_name(MSISDN_REGISTERED, &rail.config)
        .await;
    assert!(
        matches!(outcome, Err(ProviderError::Unsupported)),
        "{}: a rail with no account-holder API must answer Unsupported, not NotImplemented \
         and certainly not Ok(None): {outcome:?}",
        rail.adapter.code(),
    );
    false
}

/// A number the rail knows comes back as a **name**, projected out of
/// whatever else the rail's body carried.
///
/// The `Ok(Some(..))` half of the three-way answer. The stub sends MTN's
/// documented six-field body (`wiremock/mtn/mappings/basicuserinfo.json`),
/// four fields of which have no home in the adapter's wire type — so a rail
/// that grew a seventh field would be dropped by the same rule, without an
/// edit here.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn an_account_holder_lookup_returns_a_name_and_nothing_else(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    if !claims_account_holder_lookup(&rail).await {
        return;
    }

    let holder = rail
        .adapter
        .account_holder_name(MSISDN_REGISTERED, &rail.config)
        .await
        .expect("a number the rail knows is an answer, not a failure")
        .expect("and the rail named its holder");

    assert_eq!(holder.name(), REGISTERED_HOLDER_NAME);

    // The struct has one field and its `Debug` redacts it, so there is no
    // rendering in which a birthdate, a locale or a gender could appear.
    // Asserted rather than assumed: this is the whole privacy claim.
    let rendered = format!("{holder:?}");
    for dropped in ["1970-01-01", "fr_CM", "MALE", "ACTIVE"] {
        assert!(
            !rendered.contains(dropped),
            "{}: {dropped} survived the projection into {rendered}",
            rail.adapter.code(),
        );
    }
    assert!(
        !rendered.contains(REGISTERED_HOLDER_NAME),
        "{}: AccountHolder's Debug must redact the name, so a `{{:?}}` cannot leak it: \
         {rendered}",
        rail.adapter.code(),
    );
}

/// A number the rail has no record of is `Ok(None)` — **an answer**, not an
/// error, and not a fabricated name.
///
/// The distinction the whole method exists for: `Ok(None)` is a fact about
/// the *number*, which a caller may act on (issue #47's nominated-refund
/// name match refuses on it). Every other non-answer is an `Err`, and
/// [`a_lookup_that_cannot_reach_the_rail_is_never_reported_as_a_missing_holder`]
/// is the case that pins the other side of it.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_number_the_rail_has_no_record_of_is_not_an_error(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    if !claims_account_holder_lookup(&rail).await {
        return;
    }

    let outcome = rail
        .adapter
        .account_holder_name(MSISDN_UNREGISTERED, &rail.config)
        .await;

    match outcome {
        Ok(None) => {}
        Ok(Some(holder)) => panic!(
            "{}: the rail has no record of {MSISDN_UNREGISTERED} and the adapter named \
             somebody anyway: {holder:?}",
            rail.adapter.code(),
        ),
        Err(error) => panic!(
            "{}: 'no such holder' is an answer, not a failure — a caller cannot tell this \
             apart from an outage if it arrives as an error: {error:?}",
            rail.adapter.code(),
        ),
    }
}

/// A rail that cannot be *asked* is an error carrying a readable source
/// chain — never `Ok(None)`.
///
/// # Why this is the sharp one
///
/// `Ok(None)` reaches issue #47's caller as "this number is not registered",
/// which refuses a buyer's nominated refund destination on the strength of a
/// lookup that never happened. Reported honestly as a transport failure the
/// same caller refuses too — but a support ticket about it says "vpay could
/// not reach MTN" instead of "your account does not exist", and only one of
/// those two is fixable.
///
/// Steered by a **timeout** rather than a 503 on purpose: a rail that
/// answered badly produces a `Transport` with no `source`, while a deadline
/// that fires produces one carrying the `reqwest` error, and the assertion
/// below walks it with [`vpay_core::error::source_chain`]. `reqwest`'s own
/// `Display` for a timeout stops at "error sending request for url (…)" —
/// the word *timeout* is one link further down, which is exactly the
/// diagnosis an operator needs and exactly what flattening the error into a
/// string throws away.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn a_lookup_that_cannot_reach_the_rail_is_never_reported_as_a_missing_holder(
    #[case] rail: RailUnderTest,
) {
    use vpay_core::{Category, Classify as _};

    let rail = start(rail, Credentials::Valid, SHORT_REQUEST_TIMEOUT).await;
    if !claims_account_holder_lookup(&rail).await {
        return;
    }

    let error = rail
        .adapter
        .account_holder_name(MSISDN_SLOW, &rail.config)
        .await
        .expect_err("a deadline that fires is a failure, and must not be Ok(None)");

    assert!(
        matches!(error, ProviderError::Transport { .. }),
        "{}: a rail we could not finish talking to is a Transport error: {error:?}",
        rail.adapter.code(),
    );
    // `Category::Rail` is what makes the `/v1` boundary answer 502 rather
    // than a 200 with nulls — the derivation ADR-0011 puts in one place.
    assert_eq!(error.category(), Category::Rail);

    let chain = vpay_core::error::source_chain(&error);
    assert!(
        !chain.is_empty(),
        "{}: the reqwest error must stay reachable through source(), not be flattened into \
         the message: {error} / chain {chain:?}",
        rail.adapter.code(),
    );
}

/// A lookup body past the cap is refused at the cap, naming it.
///
/// The same bound `an_oversized_rail_body_is_refused_at_the_cap` proves for
/// a status query, on the one endpoint a **merchant** can provoke directly:
/// `GET /v1/account_holders` turns one inbound request into one rail call,
/// so without the bound the rail would choose how much memory an
/// unauthenticated-to-it peer allocates, once per request rather than once
/// per charge.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn an_oversized_account_holder_body_is_refused_at_the_cap(#[case] rail: RailUnderTest) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    if !claims_account_holder_lookup(&rail).await {
        return;
    }

    let error = rail
        .adapter
        .account_holder_name(MSISDN_HUGE, &rail.config)
        .await
        .expect_err("a body past the cap must not be buffered and parsed");

    let message = error.to_string();
    match &error {
        ProviderError::Malformed { .. } => assert!(
            message.contains(&vpay_provider::http::MAX_RAIL_BODY_BYTES.to_string()),
            "the refusal must name the cap it hit: {message}"
        ),
        other => panic!("expected Malformed naming the body cap, got {other:?}"),
    }
}

/// **The privacy case.** A rail body full of a real person's details yields
/// a name, and puts none of it — the name included — in a log line.
///
/// # Why the assertion is on captured output and not on the call site
///
/// "We did not log it" is only checkable by looking at what was logged.
/// A test that asserted the adapter calls no `tracing` macro would pass the
/// day someone logged the body from a different macro, from a helper, or
/// from `reqwest` itself; a scoped subscriber over the call is the only
/// witness that cannot be talked around. `with_max_level(TRACE)` so a
/// *negative* assertion cannot pass because an event was filtered out, and
/// `with_ansi(false)` so a colour escape cannot sit between a field name and
/// its value and defeat a `contains`.
///
/// # The two halves
///
/// The name must reach the caller — the route needs it — and must not reach
/// the log. Everything else in the body must reach neither. The stub sends
/// five fields MTN does not even document (`sub`, `email`, `address`,
/// `national_id`, `phone_number`) precisely so the projection is proven
/// against a rail that changed, not only against the one that was written
/// down.
#[rstest]
#[case::mtn_momo(RailUnderTest::MtnMomo)]
#[case::orange_money(RailUnderTest::OrangeMoney)]
#[case::notchpay(RailUnderTest::NotchPay)]
#[tokio::test]
async fn an_account_holder_body_of_personal_data_yields_a_name_and_leaks_nothing(
    #[case] rail: RailUnderTest,
) {
    let rail = start(rail, Credentials::Valid, Duration::from_secs(10)).await;
    if !claims_account_holder_lookup(&rail).await {
        return;
    }

    let sink = CapturedLog::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(sink.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();

    // `set_default` and not `with_default`: the call is `async`, and a
    // closure returning a future would install the subscriber only while the
    // future is *built*. The guard has to be held across the `.await`.
    let guard = tracing::subscriber::set_default(subscriber);
    let outcome = rail
        .adapter
        .account_holder_name(MSISDN_FULL_OF_PII, &rail.config)
        .await;
    drop(guard);

    let holder = outcome
        .expect("a number the rail knows is an answer")
        .expect("and the rail named its holder");
    assert_eq!(
        holder.name(),
        PII_HOLDER_NAME,
        "{}: the name is the one thing this call is for",
        rail.adapter.code(),
    );

    for leaked in PERSONAL_DATA_THE_RAIL_SENDS {
        assert!(
            !format!("{holder:?}").contains(leaked),
            "{}: {leaked} reached the returned value",
            rail.adapter.code(),
        );
    }

    let logged = sink.contents();
    assert!(
        !logged.is_empty(),
        "{}: nothing was captured at all, so every assertion below would pass vacuously — \
         the adapter logs at least one debug line per rail call",
        rail.adapter.code(),
    );
    for leaked in PERSONAL_DATA_THE_RAIL_SENDS {
        assert!(
            !logged.contains(leaked),
            "{}: {leaked} reached a log line:\n{logged}",
            rail.adapter.code(),
        );
    }
    assert!(
        !logged.contains(PII_HOLDER_NAME),
        "{}: the holder's NAME reached a log line — the one thing \
         docs/flows/account-holder-lookup.md forbids outright:\n{logged}",
        rail.adapter.code(),
    );
    // **Each half on its own**, because the joined form is one the rail
    // never sends and a leak therefore never takes. See
    // `PII_HOLDER_NAME_HALVES` for the mutation that got past the assertion
    // above.
    for half in PII_HOLDER_NAME_HALVES {
        assert!(
            !logged.contains(half),
            "{}: `{half}` — half of the holder's name, which is the form the rail sends \
             it in — reached a log line:\n{logged}",
            rail.adapter.code(),
        );
    }
    assert!(
        !logged.contains(MSISDN_FULL_OF_PII),
        "{}: the payer's number reached a log line unmasked; only `/v1`'s masked form may \
         be logged:\n{logged}",
        rail.adapter.code(),
    );
}

/// An in-memory `tracing` sink, for the case above.
///
/// The same shape `vpay_api`'s `test_log` module uses, and it is duplicated
/// rather than shared for a structural reason: that one is `#[cfg(test)]`
/// inside `vpay-api`, which is a *library*, so nothing outside that crate's
/// own test build can name it. Lifting it into `vpay-testkit` was the
/// alternative and is worse — the testkit is a dependency of shipping
/// crates' dev-builds and this is nine lines of `io::Write`.
///
/// The `Arc<Mutex<..>>` is not incidental: `MakeWriter` hands out a fresh
/// writer per event, so the buffer has to be shared by handle for the caller
/// to read back what every event wrote.
#[derive(Clone, Default)]
struct CapturedLog(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl CapturedLog {
    /// Everything written so far, lossily decoded. A poisoned mutex is read
    /// through rather than treated as a failure: a panic on another thread
    /// is a test failure whose own assertion reports it far better than
    /// "poisoned mutex" would, and losing the captured output at that moment
    /// would hide the log line that explains it.
    fn contents(&self) -> String {
        self.0.lock().map_or_else(
            |poisoned| String::from_utf8_lossy(&poisoned.into_inner()).into_owned(),
            |bytes| String::from_utf8_lossy(&bytes).into_owned(),
        )
    }
}

impl std::io::Write for CapturedLog {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.0.lock() {
            Ok(mut sink) => sink.write(buf),
            Err(poisoned) => poisoned.into_inner().write(buf),
        }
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

// `redirect_rails_commit_ref_extra_before_returning_a_url` used to live here
// and has been deleted rather than ported. It asserted an ordering this layer
// cannot observe: whether `provider_ref_extra` was *committed* before a
// `redirect_url` reached a caller is a property of the `confirm` handler's
// transaction boundary, not of an adapter — an adapter has no database and
// returns both values in one `Submitted`. Its real home is
// `backends/tests/integration/tests/payment_intents.rs`, asserting that after
// a confirm answering `next_action.redirect_to_url` the `charges` row already
// carries a non-NULL `provider_ref_extra`, and that a confirm whose post-submit
// UPDATE fails answers 500 with no `next_action`. The adapter-level half of the
// guarantee is `submit_returns_a_reference_and_a_flow_shaped_result` above:
// the rail cannot hand back a URL without the token beside it.

/// Every other wire-level case above steers by *reference*: `Rail::charge`
/// hands `query_status` a manufactured `ChargeRef` with a fixed placeholder
/// payer (`237600000000`) and lets the reference pick which stubbed answer
/// comes back. MTN's three documentation-MSISDN scenarios
/// (`requesttopay-scenario.json`'s `mtn-e2e-poll`, `demo-outcomes.json`'s
/// `mtn-demo-decline` and `mtn-demo-expiry`) steer the opposite way — on the
/// **submit**'s body, `$.payer.partyId` — because that is the one field of an
/// end-to-end confirm a payer actually controls; MTN's status query is a `GET`
/// carrying no body, so nothing about *it* can be steered. Every other case in
/// this file is therefore silent about whether that steering still works,
/// which is what this one exists to check, and for real: `submit` is called
/// here, not skipped.
///
/// The three MSISDNs are `237600000ce0`, `237600000f01` and `237600000f02` —
/// except this case sends their **digits-only twins**, `237600000100`,
/// `237600000101` and `237600000102`. The hex originals carry a letter so a
/// WireMock mapping can key on them, which is exactly why a real payer can
/// never send one: `frontends/apps/checkout/src/lib/msisdn.ts` validates
/// Cameroon E.164 (`237` + `6` + eight digits) and refuses a letter as it
/// refuses any other non-digit (`docs/plans/step9-notes/lane-3.md` #4c). The
/// three mappings above now match *either* PartyId, by regex, into the exact
/// same scenario — so this case is the proof that the number a real phone
/// form accepts reaches the identical walk the hex documentation number
/// always has, not a second, differently-tested path. The full steering
/// table for both families is `docs/plans/step9-notes/lane-2b.md`.
///
/// MTN only, deliberately not parameterised over `RailUnderTest`: Orange is a
/// redirect rail whose submit body carries no MSISDN at all (`order_id`
/// selects everything), so there is nothing on that rail for a payer's typed
/// phone number to steer.
/// **Two of the cases have no hex twin, and are here anyway.** The name of
/// this test is about where the numbers came from, not about what it is for:
/// what it actually proves is that every MSISDN a payer can *type* reaches the
/// outcome this repository promises for it. A digits-only number added after
/// the checkout page's validator existed has no twin to agree with, and is
/// exactly the kind of number that needs driving over a socket — it is the
/// only spelling anything will ever send.
///
/// `237600000503` (2026-09-06, exp22) was the first such row: added for
/// `examples/shop`'s test-number panel, it arms `mtn-demo-unavailable`, whose
/// status mapping answers a **200 with a `FAILED` body carrying MTN's
/// documented `SERVICE_UNAVAILABLE` reason** — not an HTTP 503, which would be
/// a transport failure the poll ladder retries for hours rather than an
/// outcome. That distinction is the reason this case names
/// `ProviderUnavailable` rather than expecting an `Err`.
///
/// `237600000103` (2026-09-10, exp48, [issue
/// #59](https://github.com/vaam-apps/vpay/issues/59)) is the second, and it
/// was **added to this case list on 2026-09-11, by the review of that
/// branch**. exp48 shipped the number, its `mtn-demo-refused` mapping and
/// four documents promising that typing it reaches `payer_declined` — and no
/// case here, on the stated grounds that a row with no hex twin does not
/// belong in this test. `237600000503` had been sitting three lines below that
/// sentence since exp22. So the one core failure code that had just stopped
/// being unreachable was, for the length of that branch, reachable only
/// according to prose: `examples/shop`'s vitest proved a mapping *mentions*
/// the number, and nothing proved the mapping *answers*. That is the shape of
/// issue #59 itself, one layer down.
#[rstest]
#[case::settles("237600000100", None)]
#[case::insufficient_funds("237600000101", Some((FailureCode::InsufficientFunds, "NOT_ENOUGH_FUNDS")))]
#[case::payer_timeout("237600000102", Some((FailureCode::PayerTimeout, "COULD_NOT_PERFORM_TRANSACTION")))]
#[case::payer_declined("237600000103", Some((FailureCode::PayerDeclined, "PAYMENT_NOT_APPROVED")))]
#[case::provider_unavailable("237600000503", Some((FailureCode::ProviderUnavailable, "SERVICE_UNAVAILABLE")))]
#[tokio::test]
async fn a_digits_only_msisdn_reaches_the_same_walk_as_its_hex_twin(
    #[case] msisdn: &str,
    #[case] expected_decline: Option<(FailureCode, &str)>,
) {
    let rail = start(
        RailUnderTest::MtnMomo,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;

    // Not `rail.charge(reference)`: that helper hard-codes the placeholder
    // payer this case exists to steer away from. The reference is a fresh
    // random UUID, exactly as `vpay_api`'s confirm handler mints one before
    // committing a charge (the reason the *reference* cannot be the steering
    // field the three mappings above document).
    let charge = ChargeRef {
        reference_id: Uuid::new_v4(),
        method_type: None,
        amount: Money::new(5_000, rail.config.currency).expect("non-negative"),
        payer_ref: Some(msisdn.to_owned()),
        ref_extra: BTreeMap::new(),
        return_url: Some(RETURN_URL.to_owned()),
    };

    let submitted = rail
        .adapter
        .submit(&charge, &rail.config)
        .await
        .unwrap_or_else(|error| {
            panic!(
                "msisdn {msisdn}: MTN accepts every one of these submits \
             — the steering happens after, on query_status — got {error:?}"
            )
        });
    assert!(
        submitted.redirect_url.is_none(),
        "msisdn {msisdn}: a push rail's submit carries no redirect"
    );

    match expected_decline {
        None => {
            let first = rail
                .adapter
                .query_status(&charge, &rail.config)
                .await
                .unwrap_or_else(|error| {
                    panic!("msisdn {msisdn}: the first status query answers, got {error:?}")
                });
            assert_eq!(first, ChargeStatus::Pending, "msisdn {msisdn}: first query");
            let second = rail
                .adapter
                .query_status(&charge, &rail.config)
                .await
                .expect("the second status query answers");
            assert!(
                matches!(second, ChargeStatus::Succeeded { .. }),
                "msisdn {msisdn}: expected to settle on the second query, got {second:?}"
            );
        }
        Some((expected, expected_reason)) => {
            let status = rail
                .adapter
                .query_status(&charge, &rail.config)
                .await
                .unwrap_or_else(|error| {
                    panic!(
                        "msisdn {msisdn}: a documented decline is an answer, not a transport \
                         failure: {error:?}"
                    )
                });
            match status {
                ChargeStatus::Failed { code, raw } => {
                    assert_eq!(code, expected, "msisdn {msisdn} mapped to {code}");
                    // Naming the reason rather than `!raw.is_empty()`, which is
                    // what this asserted until 2026-09-11: the weak form passes
                    // for a stub answering a *different* reason that happens to
                    // share a taxonomy code, and `237600000103` and
                    // `237600000102` are exactly such a pair — `payer_declined`
                    // and `payer_timeout` are distinct, but `PAYMENT_NOT_APPROVED`
                    // and `APPROVAL_REJECTED` are not, and the runbook, the shop
                    // README and `demo-outcomes.json` all name a specific one.
                    assert!(
                        raw.contains(expected_reason),
                        "msisdn {msisdn}: the rail's own reason must be carried through for an \
                         operator; expected {expected_reason:?} inside {raw:?}"
                    );
                }
                other => panic!("msisdn {msisdn}: expected a decline, got {other:?}"),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The redirect rail's hosted page, and the payer's window on it (issue #58).
// ---------------------------------------------------------------------------

/// How many `transactionstatus` polls the stub answers `PENDING` while a payer
/// is standing on its hosted page, before it gives up on them and expires the
/// page.
///
/// It is the length of the chain of scenario states in
/// `wiremock/orange/mappings/stub-hosted-page.json`, and it is a **const here
/// and a chain there**, which means this file alone cannot stop the two
/// drifting: shorten the chain and change this number to match and every case
/// below still passes. What cannot be satisfied that way is
/// `the_pending_chain_gives_a_payer_at_least_thirty_seconds` in
/// `backends/tests/integration/tests/confirm_rails.rs`, which reads the
/// mapping file itself and multiplies it out against `vpay_worker::poll_delay`.
/// That is where the *size* of this number is argued; here it only has to be
/// the same number the stub uses.
const PENDING_POLLS_ON_THE_HOSTED_PAGE: usize = 4;

/// The `href` of the link with this `id` on the stub's hosted page.
///
/// Deliberately parsed out of the rendered page rather than constructed:
/// the property under test in [`the_payers_exit_from_the_hosted_page_decides_the_charge`]
/// is that *the page's own control* is what reaches the stub. Building the URL
/// here would leave that case passing for a page whose links had been pointed
/// straight back at the merchant again — which is exactly the state this
/// change moved away from, and exactly the mutation the case is armed against.
fn href_of(page: &str, id: &str) -> String {
    let anchor = format!(r#"<a id="{id}" href=""#);
    let (_, rest) = page
        .split_once(&anchor)
        .unwrap_or_else(|| panic!("no link with id={id} on the page: {page}"));
    let (href, _) = rest
        .split_once('"')
        .unwrap_or_else(|| panic!("unterminated href for id={id}: {page}"));
    // The one entity the template writes by hand, between this container's own
    // two query parameters. Everything else in the href is percent-encoded, so
    // nothing else can appear escaped — see the mapping's own comment, which
    // records that WireMock 3.9.2 does not escape a stache at all.
    href.replace("&amp;", "&")
}

/// A charge on the redirect rail as `submit` leaves it: the `pay_token` the
/// rail minted, and the merchant's own return URL.
///
/// Returns the charge, the page's path-and-query on the stub, and the page
/// itself. Shared by the cases below because each of them needs the same
/// three steps first — submit, follow the `payment_url`, read the page — and
/// a copy of them in each would be one more place for the arming step to be
/// dropped from.
async fn a_payer_lands_on_the_rails_page(rail: &Rail) -> (ChargeRef, String, String) {
    a_payer_lands_on_the_rails_page_returning_to(rail, RETURN_URL).await
}

/// [`a_payer_lands_on_the_rails_page`], for a charge whose merchant asked for
/// the payer to be sent back to `return_url` rather than to [`RETURN_URL`].
async fn a_payer_lands_on_the_rails_page_returning_to(
    rail: &Rail,
    return_url: &str,
) -> (ChargeRef, String, String) {
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let (charge, redirect) = a_redirect_charge_is_submitted(rail, 5_000, return_url).await;

    // The rail's own URL, on the container actually serving it — the same
    // substitution `the_stub_hosted_page_links_to_the_return_url_the_submit_carried`
    // makes, and for the same reason: `payment_url` names the fixed
    // `localhost:8082` that `compose.yml` publishes, which a container on a
    // random mapped port is not. The path and query carry the meaning.
    let (_, path_and_query) = redirect
        .split_once("/stub-hosted-page/")
        .unwrap_or_else(|| panic!("the payment_url must be the stub's page: {redirect}"));

    let page = http
        .get(format!(
            "{}/stub-hosted-page/{path_and_query}",
            rail.stub_origin
        ))
        .send()
        .await
        .expect("the stub's hosted page answers")
        .text()
        .await
        .expect("the page body is readable");

    (charge, path_and_query.to_owned(), page)
}

/// Submits a charge of `amount_minor` on the redirect rail, and returns it as
/// the confirm handler would commit it together with the `payment_url` the
/// rail answered.
async fn a_redirect_charge_is_submitted(
    rail: &Rail,
    amount_minor: i64,
    return_url: &str,
) -> (ChargeRef, String) {
    let mut charge = ChargeRef {
        reference_id: Uuid::new_v4(),
        method_type: None,
        amount: Money::new(amount_minor, rail.config.currency).expect("non-negative"),
        payer_ref: None,
        ref_extra: BTreeMap::new(),
        return_url: Some(return_url.to_owned()),
    };

    let submitted = rail
        .adapter
        .submit(&charge, &rail.config)
        .await
        .unwrap_or_else(|error| panic!("the submit is accepted, got {error:?}"));
    // What `vpay_api`'s confirm handler commits before it answers: a redirect
    // rail's status read is addressed by the `pay_token` the rail handed back,
    // not by the reference we generated, and a charge that has not stored it
    // cannot be asked about at all (`crash-safety.md`). Taken from the submit
    // rather than manufactured, because that is the value under test.
    charge.ref_extra = submitted.ref_extra.clone();
    let redirect = submitted
        .redirect_url
        .expect("a redirect rail's submit carries a URL");
    (charge, redirect)
}

/// `query_status`, insisting the rail answered rather than failed.
async fn status_of(rail: &Rail, charge: &ChargeRef, what: &str) -> ChargeStatus {
    rail.adapter
        .query_status(charge, &rail.config)
        .await
        .unwrap_or_else(|error| {
            panic!("{what}: a documented outcome is an answer, not a transport failure: {error:?}")
        })
}

/// **The charge nobody is paying still settles**, one rung later than it used
/// to — which is the whole price of the payer's window, and the thing this
/// case exists to keep bounded.
///
/// `stub-hosted-page.json` answers the *first* `transactionstatus` after an
/// accepted submit `PENDING` unconditionally, so that a payer's browser has
/// the whole first rung of `vpay_worker::poll_delay` (ten seconds) to reach
/// the hosted page in rather than the ~400 ms it had before. That is a
/// deliberate cost paid by every Orange charge in this repository, and the
/// mutation it must not become is "PENDING for ever": a stub that never
/// settled a charge nobody had looked at would hang `worker_e2e`, the demo
/// and every reconciliation case, slowly and at a distance.
///
/// So: exactly one `PENDING`, then the answer the catch-all always gave.
///
/// Orange only. There is no hosted page on a push rail, so there is no window
/// to open and MTN's timings are untouched by all of this.
#[tokio::test]
async fn a_charge_no_payer_has_looked_at_is_pending_once_and_then_settles() {
    let rail = start(
        RailUnderTest::OrangeMoney,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;

    let mut charge = ChargeRef {
        reference_id: Uuid::new_v4(),
        method_type: None,
        amount: Money::new(5_000, rail.config.currency).expect("non-negative"),
        payer_ref: None,
        ref_extra: BTreeMap::new(),
        return_url: Some(RETURN_URL.to_owned()),
    };
    let submitted = rail
        .adapter
        .submit(&charge, &rail.config)
        .await
        .expect("the submit is accepted");
    charge.ref_extra = submitted.ref_extra.clone();

    assert_eq!(
        status_of(&rail, &charge, "the first poll").await,
        ChargeStatus::Pending,
        "the rung that removes the race must be answered even though no browser \
         has been anywhere near this charge"
    );
    let settled = status_of(&rail, &charge, "the second poll").await;
    assert!(
        matches!(settled, ChargeStatus::Succeeded { .. }),
        "a charge nobody is paying must still settle on the next rung, got {settled:?}"
    );
}

/// **The payer's window is bounded.** A payer who lands on the rail's page and
/// then does nothing gets `PENDING` a fixed number of times and then the page
/// expires — `EXPIRED`, which is `payer_timeout`.
///
/// Both halves are the point:
///
/// * `PENDING` at all, because that is what did not happen before 2026-09-10
///   and is why the demo's Orange test numbers did not work from a browser
///   (issue #58). Shorten the chain to zero and the first assertion below
///   fails on a `Succeeded`.
/// * bounded, because the alternative shape — arm on the page's `GET` and
///   disarm on the way out — has no way to disarm for a payer who closes the
///   tab, and would leave that charge polling `PENDING` up the whole
///   twenty-four-hour ladder in `docs/flows/reconciler.md`. Delete the
///   expiry mapping and the last assertion fails on a `Pending`.
///
/// It says nothing about *how long* the chain is in seconds; that belongs
/// with the ladder and is asserted in `backends/tests/integration`.
#[tokio::test]
async fn the_hosted_pages_pending_chain_is_bounded_and_ends_in_an_expiry() {
    let rail = start(
        RailUnderTest::OrangeMoney,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let (charge, _, page) = a_payer_lands_on_the_rails_page(&rail).await;
    assert!(
        page.contains(r#"<a id="pay""#),
        "the payer must have something to click: {page}"
    );
    // The stub's two known limits, on the page a payer is actually looking at
    // rather than only in the mapping's `metadata` — which nothing renders.
    // Asserted on the id and not on the prose so that rewording is free and
    // deleting the section is not: a limit recorded where no reader reaches it
    // is a limit nobody knows about, and both of these are reachable from the
    // demo (one Orange charge overlapping another; a `return_url` carrying a
    // double quote, which `vpay_api::v1::payment_intents::checked_return_url`
    // would accept). See the mapping's own metadata for both arguments.
    assert!(
        page.contains(r#"id="stub-limits""#),
        "the stub's limits must be visible ON the stub's page: {page}"
    );

    for poll in 1..=PENDING_POLLS_ON_THE_HOSTED_PAGE {
        let status = status_of(&rail, &charge, &format!("poll {poll}")).await;
        assert_eq!(
            status,
            ChargeStatus::Pending,
            "poll {poll} of {PENDING_POLLS_ON_THE_HOSTED_PAGE}: a payer is on the page and \
             this charge is not settled"
        );
    }

    match status_of(&rail, &charge, "the poll after the chain").await {
        ChargeStatus::Failed { code, raw } => {
            assert_eq!(
                code,
                FailureCode::PayerTimeout,
                "a page a payer never finished is a page that aged out"
            );
            assert!(
                !raw.is_empty(),
                "the rail's own word must reach an operator"
            );
        }
        other => panic!("the chain must be bounded; got {other:?} on the poll after it"),
    }
}

/// **The payer's own exit decides the charge**, and it is the *page's* links
/// that carry them there.
///
/// This is the half of issue #58 the bounded chain alone does not give. A
/// chain that ran to its end whatever the payer did would settle a paid
/// charge as `payer_timeout` a minute and a half after the payer clicked
/// "Pay". So each of the page's two controls arms a terminal answer, and the
/// very next status query gets it:
///
/// | the payer clicked | the rail then says | the core reads |
/// |---|---|---|
/// | `#pay` | `SUCCESS` | `Succeeded` |
/// | `#cancel` | `EXPIRED` | `Failed(payer_timeout)` |
///
/// `EXPIRED` for a cancel, and not a `CANCELLED` of this repository's own
/// invention: Orange documents five statuses and that is not one of them
/// (`docs/flows/adapter-orange-money.md`). A payer who abandons the page is a
/// page that ends unpaid.
///
/// Two mutations this is armed against, and neither is subtle:
///
/// * point the page's links back at the return URL — which is what they were
///   until 2026-09-10 — and the link never touches the stub, nothing is
///   armed, and the `Pay` case fails on the `Pending` the chain keeps giving.
///   The href is *parsed out of the page* rather than built here precisely so
///   that this is what happens.
/// * drop the arming and keep the redirect, and the `Cancel` case fails: the
///   chain carries on as though nobody had clicked anything.
#[rstest]
#[case::pay("pay", None)]
#[case::cancel("cancel", Some(FailureCode::PayerTimeout))]
#[tokio::test]
async fn the_payers_exit_from_the_hosted_page_decides_the_charge(
    #[case] link_id: &str,
    #[case] expected_decline: Option<FailureCode>,
) {
    let rail = start(
        RailUnderTest::OrangeMoney,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let (charge, _, page) = a_payer_lands_on_the_rails_page(&rail).await;

    assert_eq!(
        status_of(&rail, &charge, link_id).await,
        ChargeStatus::Pending,
        "{link_id}: the payer is still reading the page"
    );

    // The page's own control, followed the way a browser would — except that
    // `vpay_provider::http::client` does not follow redirects, which is a
    // reqwest default it removes on purpose and is exactly what this needs:
    // the 302's `Location` is assertable, and nothing in this suite serves it.
    let href = href_of(&page, link_id);
    assert!(
        href.starts_with("/stub-hosted-page/"),
        "{link_id}: the page's control must go through the rail's own container — a link \
         straight to the merchant is a payer the rail never hears from again: {href}"
    );
    let clicked = http
        .get(format!("{}{href}", rail.stub_origin))
        .send()
        .await
        .expect("the stub answers the payer's click");
    assert_eq!(
        clicked.status().as_u16(),
        302,
        "{link_id}: the rail sends the payer back"
    );
    assert_eq!(
        clicked
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok()),
        Some(RETURN_URL),
        "{link_id}: back to the URL THIS submit carried, not a constant"
    );

    let status = status_of(&rail, &charge, link_id).await;
    match (expected_decline, status) {
        (None, ChargeStatus::Succeeded { .. }) => {}
        (Some(expected), ChargeStatus::Failed { code, raw }) => {
            assert_eq!(code, expected, "{link_id} mapped to {code}");
            assert!(
                !raw.is_empty(),
                "{link_id}: the rail's own status must be carried through for an operator"
            );
        }
        (expected, other) => {
            panic!("{link_id}: expected {expected:?}, got {other:?}")
        }
    }
}

/// The **redirect** rail's answer to the same question: a payer typing a
/// documented test number on the rail's own page, and the charge failing the
/// way that number says it should.
///
/// It exists because the mechanism is genuinely different from MTN's and the
/// difference is the interesting part. MTN is a push rail, so the MSISDN is a
/// field of the merchant's own submit and
/// [`a_digits_only_msisdn_reaches_the_same_walk_as_its_hex_twin`] steers on
/// `$.payer.partyId`. Orange never sees a number at all: `webpayment` carries
/// `order_id`, `amount` and three URLs, the payer types their number on
/// Orange's page after the charge is already submitted, and vpay learns the
/// outcome only from `transactionstatus`. So the demo steers Orange from the
/// stub's **hosted page** — a form that arms a scenario and redirects — and
/// this case drives exactly that path: submit, follow the `payment_url`, ask
/// once while the payer is still on the page, post the form, then ask again.
///
/// What it proves:
///
/// * that the mappings added for the shop's Orange test numbers are wired to
///   each other — the page renders the form, `/pay` arms the scenario and
///   answers a 302 to the URL *this* submit carried, and the next
///   `query_status` maps to the code the shop's README advertises. Delete any
///   one of them and this fails.
/// * that the payer had a charge left to decide when they got there. The
///   `Pending` assertion below is the one that was impossible before
///   2026-09-10: this stub answered the first `transactionstatus` `SUCCESS`,
///   about 449 ms after the submit against the ~12 s a payer took to reach
///   the form (measured on the demo stack on 2026-09-06), and a run that
///   typed `237600000400` came back **paid**. Shorten the payer's window to
///   nothing and that assertion fails here, in a suite with no worker in it —
///   which is the point of asserting it here rather than only in a browser.
///
/// What it still does not prove is anything about the *wall clock*: there is
/// no worker in this suite and nothing is racing the payer. The seconds are
/// argued in `backends/tests/integration` against `vpay_worker::poll_delay`,
/// and watched happen in `frontends/tests/e2e`.
///
/// Orange only, for the mirror of the reason its MTN counterpart is MTN only:
/// there is no hosted page on a push rail for a payer to type into.
#[rstest]
#[case::settles("237600000000", None)]
#[case::payer_timeout("237600000102", Some(FailureCode::PayerTimeout))]
#[case::refused("237600000400", Some(FailureCode::ProviderError))]
#[tokio::test]
async fn a_test_number_typed_on_the_rails_hosted_page_reaches_the_documented_outcome(
    #[case] msisdn: &str,
    #[case] expected_decline: Option<FailureCode>,
) {
    let rail = start(
        RailUnderTest::OrangeMoney,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let (charge, _, page) = a_payer_lands_on_the_rails_page(&rail).await;

    assert!(
        page.contains(r#"<button id="pay-with-number" type="submit">"#),
        "msisdn {msisdn}: the page must carry the form a payer types a test number into: {page}"
    );
    // WireMock's `urlEncode` is `java.net.URLEncoder`: this is RETURN_URL with
    // `:` and `/` escaped, and nothing a browser would read as markup.
    assert_eq!(
        hidden_input_of(&page, "return"),
        "https%3A%2F%2Fshop.example%2Forder%2F1234%2Freturn",
        "msisdn {msisdn}: the form must carry THIS charge's return URL, not a constant, and \
         percent-encoded (issue #106): {page}"
    );

    assert_eq!(
        status_of(&rail, &charge, msisdn).await,
        ChargeStatus::Pending,
        "msisdn {msisdn}: the charge must still be undecided while the payer is typing — \
         this is the assertion issue #58 was about"
    );

    // The page's OWN form, submitted the way a browser submits it — since
    // issue #106 the hidden inputs carry the return URL percent-encoded and the
    // stub decodes it on the way out, so a URL built here from the
    // `payment_url` would test a request no browser makes.
    let submitted_form = http
        .get(the_test_number_form_submission(&rail, &page, msisdn))
        .send()
        .await
        .expect("the stub answers the form submission");
    assert_eq!(
        submitted_form.status().as_u16(),
        302,
        "msisdn {msisdn}: paying on the rail's page sends the payer back"
    );
    assert_eq!(
        submitted_form
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok()),
        Some(RETURN_URL),
        "msisdn {msisdn}: back to the URL THIS submit carried, not a constant"
    );

    let status = status_of(&rail, &charge, msisdn).await;
    match (expected_decline, status) {
        (None, ChargeStatus::Succeeded { .. }) => {}
        (Some(expected), ChargeStatus::Failed { code, raw }) => {
            assert_eq!(code, expected, "msisdn {msisdn} mapped to {code}");
            assert!(
                !raw.is_empty(),
                "msisdn {msisdn}: the rail's own status must be carried through for an operator"
            );
        }
        (expected, other) => {
            panic!("msisdn {msisdn}: expected {expected:?}, got {other:?}")
        }
    }
}

// ---------------------------------------------------------------------------
// The hosted page's form, and the priority ladder under the payer's actions
// (issue #106).
// ---------------------------------------------------------------------------

/// A return URL carrying every character that used to break the stub page's
/// form: a double quote (which closed the hidden input's `value` attribute),
/// angle brackets, an ampersand and a space.
///
/// `vpay_api::v1::payment_intents::checked_return_url` checks the scheme and
/// the length and nothing else, so `/v1` accepts this URL and the Orange
/// adapter forwards it to the rail byte for byte.
const HOSTILE_RETURN_URL: &str =
    r#"https://shop.example/order/1234/return?note="paid"&next=<b>bold</b> now"#;

/// The `value` of the hidden input named `name` on the stub's page, exactly as
/// the page wrote it — read up to the first `"`, which is where a browser's
/// parser ends the attribute too. A value that carried a raw quote is
/// therefore read back truncated here, as it would be in a browser.
fn hidden_input_of(page: &str, name: &str) -> String {
    let marker = format!(r#"<input type="hidden" name="{name}" value=""#);
    let (_, rest) = page
        .split_once(&marker)
        .unwrap_or_else(|| panic!("no hidden input named {name} on the page: {page}"));
    let (value, _) = rest
        .split_once('"')
        .unwrap_or_else(|| panic!("unterminated value for hidden input {name}: {page}"));
    value.to_owned()
}

/// The `application/x-www-form-urlencoded` serializer from the WHATWG URL
/// standard — what a browser does to a GET form's fields: ASCII alphanumerics
/// and `*-._` stay, a space becomes `+`, and every other byte of the UTF-8
/// encoding is percent-encoded.
///
/// Written out here because reqwest 0.13 puts `RequestBuilder::query` behind a
/// feature this workspace does not enable, and the property under test is
/// exactly this second encoding: the hidden inputs hold a percent-encoded
/// string, and the browser encodes it *again* on submit.
fn form_urlencoded(pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (index, (name, value)) in pairs.iter().enumerate() {
        if index > 0 {
            out.push('&');
        }
        for (position, text) in [name, value].into_iter().enumerate() {
            if position > 0 {
                out.push('=');
            }
            for byte in text.bytes() {
                match byte {
                    b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                        out.push(char::from(byte));
                    }
                    b' ' => out.push('+'),
                    other => out.push_str(&format!("%{other:02X}")),
                }
            }
        }
    }
    out
}

/// The URL a browser requests when a payer types `msisdn` into the stub page's
/// test-number form and submits it: the form's own `action`, and its two
/// hidden inputs and the number, form-encoded in document order.
///
/// Built from the page, not from the `payment_url`, for the reason
/// [`href_of`] parses the links: the property under test is that the page's
/// *own* control gets the payer back to the merchant.
fn the_test_number_form_submission(rail: &Rail, page: &str, msisdn: &str) -> String {
    let marker = r#"<form id="test-number-form" method="get" action=""#;
    let (_, rest) = page
        .split_once(marker)
        .unwrap_or_else(|| panic!("no test-number form on the page: {page}"));
    let (action, _) = rest
        .split_once('"')
        .unwrap_or_else(|| panic!("unterminated form action: {page}"));
    let return_value = hidden_input_of(page, "return");
    let cancel_value = hidden_input_of(page, "cancel");
    let query = form_urlencoded(&[
        ("return", &return_value),
        ("cancel", &cancel_value),
        ("msisdn", msisdn),
    ]);
    format!("{}{action}?{query}", rail.stub_origin)
}

/// **A return URL with a quote in it can no longer inject into the rail's
/// page, and still gets the payer home** — issue #106's item 2.
///
/// Until 2026-11-17 the stub page's two hidden inputs were written
/// `value="{{request.query.return}}"`, and WireMock 3.9.2 does not escape a
/// stache: a quote in the merchant's `return_url` closed the attribute and the
/// rest of the URL became markup. Now every attribute that carries the URL is
/// `{{{urlEncode …}}}`, and the form's arm of `/pay` decodes the one extra
/// layer a GET form adds on submit.
///
/// Both halves are asserted, because each is a way to get this wrong:
///
/// * the URL's raw bytes appear nowhere on the page. Revert the hidden inputs
///   to the bare stache and this fails first.
/// * the form, submitted as a browser submits it, lands on the original URL
///   byte for byte. Encode the inputs without the form's decoding arm and the
///   Location is the percent-encoded string instead. The two links are
///   followed as well, so this is the whole page's round trip.
#[tokio::test]
async fn a_hostile_return_url_survives_the_form_on_the_rails_page() {
    let rail = start(
        RailUnderTest::OrangeMoney,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");
    let (_, _, page) =
        a_payer_lands_on_the_rails_page_returning_to(&rail, HOSTILE_RETURN_URL).await;

    assert!(
        !page.contains(HOSTILE_RETURN_URL),
        "the merchant's return URL must reach the page percent-encoded, never raw — a raw \
         quote closes the attribute it is written into: {page}"
    );

    let form = http
        .get(the_test_number_form_submission(
            &rail,
            &page,
            "237600000000",
        ))
        .send()
        .await
        .expect("the stub answers the form submission");
    assert_eq!(form.status().as_u16(), 302, "the form sends the payer back");
    assert_eq!(
        form.headers()
            .get("location")
            .and_then(|value| value.to_str().ok()),
        Some(HOSTILE_RETURN_URL),
        "the form must land the payer on the merchant's URL byte for byte"
    );

    for link_id in ["pay", "cancel"] {
        let clicked = http
            .get(format!("{}{}", rail.stub_origin, href_of(&page, link_id)))
            .send()
            .await
            .expect("the stub answers the payer's click");
        assert_eq!(clicked.status().as_u16(), 302, "{link_id}: a redirect");
        assert_eq!(
            clicked
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok()),
            Some(HOSTILE_RETURN_URL),
            "{link_id}: the link must land the payer on the merchant's URL byte for byte"
        );
    }
}

/// **The payer's actions sit below every demo mapping** — the ladder issue
/// #106 decided, read out of the two mapping files rather than restated.
///
/// "The payer's actions" are every `GET` on the hosted page's `/pay` or
/// `/cancel`, and every mapping that answers from a scenario state one of
/// those arms. Each must carry a priority numerically *greater* than every
/// priority in `demo-outcomes.json` (WireMock: lower wins). Two things follow,
/// and both are the point:
///
/// * a click on one charge's page can never pay — or expire — a charge whose
///   amount the demo steers (`5001`, `5002`, priority 4). At 3 it could:
///   measured by the sabotage review on 2026-09-10, and driven against a real
///   container by
///   [`a_click_on_one_charges_page_does_not_decide_a_demo_amounts_charge`];
/// * a documented test number typed into the form (priority 3) always wins
///   over the form's own catch-all arm.
///
/// No container: it is arithmetic over two JSON documents, and it fails the
/// moment either file moves under the other.
#[test]
fn the_payers_actions_on_the_hosted_page_sit_below_every_demo_mapping() {
    let dir = mappings_dir(RailUnderTest::OrangeMoney).join("mappings");
    let read = |file: &str| -> Vec<serde_json::Value> {
        let path = dir.join(file);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
        let document: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{} is not JSON: {error}", path.display()));
        document
            .get("mappings")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_else(|| panic!("{} carries no mappings", path.display()))
    };
    let text_at = |mapping: &serde_json::Value, pointer: &str| -> Option<String> {
        mapping
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .map(ToOwned::to_owned)
    };
    // Explicit, never WireMock's default of 5: a ladder argued in comments
    // must not rest on a number nobody wrote down.
    let priority_of = |mapping: &serde_json::Value| -> u64 {
        mapping
            .get("priority")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or_else(|| panic!("this mapping states no priority: {mapping}"))
    };

    let demo = read("demo-outcomes.json");
    assert!(
        demo.iter()
            .any(|mapping| mapping.pointer("/request/bodyPatterns").is_some()),
        "demo-outcomes.json must still carry its amount-keyed mappings — the floor below \
         would otherwise be measured against nothing that matters"
    );
    let floor = demo
        .iter()
        .map(priority_of)
        .max()
        .unwrap_or_else(|| panic!("demo-outcomes.json carries no mappings"));

    let page = read("stub-hosted-page.json");
    let clicks: Vec<&serde_json::Value> = page
        .iter()
        .filter(|mapping| {
            text_at(mapping, "/request/method").as_deref() == Some("GET")
                && text_at(mapping, "/request/urlPathPattern")
                    .is_some_and(|path| path.ends_with("/pay") || path.ends_with("/cancel"))
        })
        .collect();
    for exit in ["/pay", "/cancel"] {
        assert!(
            clicks.iter().any(|mapping| {
                text_at(mapping, "/request/urlPathPattern").is_some_and(|path| path.ends_with(exit))
            }),
            "stub-hosted-page.json no longer answers {exit} — this ladder has lost an exit"
        );
    }
    let armed: BTreeSet<String> = clicks
        .iter()
        .filter_map(|mapping| text_at(mapping, "/newScenarioState"))
        .collect();
    let answers: Vec<&serde_json::Value> = page
        .iter()
        .filter(|mapping| {
            text_at(mapping, "/requiredScenarioState").is_some_and(|state| armed.contains(&state))
        })
        .collect();
    for state in &armed {
        assert!(
            answers.iter().any(|mapping| {
                text_at(mapping, "/requiredScenarioState").as_deref() == Some(state.as_str())
            }),
            "a click arms `{state}` and no mapping answers from it"
        );
    }

    for mapping in clicks.iter().chain(answers.iter()) {
        let name = text_at(mapping, "/name").unwrap_or_default();
        let priority = priority_of(mapping);
        assert!(
            priority > floor,
            "`{name}` is priority {priority}; every payer action must sit strictly below \
             every mapping in demo-outcomes.json (its lowest-ranked is {floor}), or a click \
             on one charge's page can decide a charge the demo documents (issue #106)"
        );
    }
}

/// **A click on one charge's page does not decide a charge whose amount the
/// demo steers** — the third measurement of the 2026-09-10 sabotage review,
/// closed by issue #106's decision.
///
/// Two Orange charges in flight on one stub: a bystander at a demo amount,
/// then a charge whose payer lands on the page and clicks. The stub's scenario
/// is one per container and is keyed on nothing per charge, so the click arms
/// a terminal answer for *whichever charge asks next*. That much is not
/// fixable in WireMock. What the ladder decides is who wins when the bystander
/// asks first:
///
/// | click | bystander | at priority 3 (before) | at 5 (now) |
/// |---|---|---|---|
/// | `#pay` | `5001` | `SUCCESS` — **paid** | `EXPIRED` — `payer_timeout` |
/// | `#cancel` | `5002` | `EXPIRED` — `payer_timeout` | `FAILED` — `provider_error` |
///
/// and the clicked charge, which is still armed because an amount-keyed
/// answer moves no scenario, then gets its own click's answer.
#[rstest]
#[case::pay("pay", 5_001, FailureCode::PayerTimeout, None)]
#[case::cancel(
    "cancel",
    5_002,
    FailureCode::ProviderError,
    Some(FailureCode::PayerTimeout)
)]
#[tokio::test]
async fn a_click_on_one_charges_page_does_not_decide_a_demo_amounts_charge(
    #[case] link_id: &str,
    #[case] demo_amount: i64,
    #[case] demo_answer: FailureCode,
    #[case] clicked_answer: Option<FailureCode>,
) {
    let rail = start(
        RailUnderTest::OrangeMoney,
        Credentials::Valid,
        Duration::from_secs(10),
    )
    .await;
    let http = vpay_provider::http::client().expect("the vendored-roots client builds");

    let (bystander, _) = a_redirect_charge_is_submitted(&rail, demo_amount, RETURN_URL).await;
    let (clicked, _, page) = a_payer_lands_on_the_rails_page(&rail).await;
    let click = http
        .get(format!("{}{}", rail.stub_origin, href_of(&page, link_id)))
        .send()
        .await
        .expect("the stub answers the payer's click");
    assert_eq!(click.status().as_u16(), 302, "{link_id}: a redirect");

    match status_of(&rail, &bystander, "the bystander").await {
        ChargeStatus::Failed { code, .. } => assert_eq!(
            code, demo_answer,
            "{link_id} on another charge's page must not decide a {demo_amount} charge"
        ),
        other => panic!(
            "{link_id} on another charge's page decided a {demo_amount} charge: expected \
             Failed({demo_answer}), got {other:?}"
        ),
    }

    match (clicked_answer, status_of(&rail, &clicked, link_id).await) {
        (None, ChargeStatus::Succeeded { .. }) => {}
        (Some(expected), ChargeStatus::Failed { code, .. }) => {
            assert_eq!(
                code, expected,
                "{link_id}: the clicked charge mapped to {code}"
            );
        }
        (expected, other) => panic!(
            "{link_id}: the clicked charge is still armed and gets its own answer: expected \
             {expected:?}, got {other:?}"
        ),
    }
}

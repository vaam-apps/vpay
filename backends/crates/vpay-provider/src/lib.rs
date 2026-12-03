//! The provider port: the single interface every payment rail implements.
//!
//! The core decides what a payment *means*; an adapter decides how to say it on
//! the wire. If `if provider == "mtn_momo"` appears anywhere outside an adapter
//! crate, the port is wrong — fix the port, not the caller.
//!
//! See `docs/adr/0002-provider-port.md` and `docs/flows/provider-port.md`.
//!
//! Four modules carry what belongs to *every* rail rather than to any one
//! of them, so that no adapter holds a copy of a cross-rail concern:
//! [`http`] (the outbound client and the bounded body read), [`token`] (the
//! bearer cache and its credential fingerprint), [`measured`] (the counter
//! and histogram a rail call is recorded on) and [`callback`] (what a
//! callback carries besides identifiers, and the one HMAC comparison,
//! RFC-0014). `docs/reference/rails.md` says why each lives here and what
//! each adapter deliberately keeps for itself. _(It said "Three modules"
//! until 2026-10-23.)_
//!
//! `#[warn(clippy::missing_errors_doc)]` is on the crate rather than in
//! `Cargo.toml`: cargo refuses `[lints.clippy]` beside `[lints] workspace =
//! true` ("cannot override `workspace.lints` in `lints`"), and copying the
//! workspace's thirteen lints in here to add a fourteenth is how the two
//! sets drift. Every public fallible item in this crate therefore carries an
//! `# Errors` section, and `cargo clippy -- -D warnings` fails if one stops.
#![warn(clippy::missing_errors_doc)]

pub mod callback;
pub mod http;
pub mod measured;
pub mod token;

pub use callback::{
    CALLBACK_SIGNING_SECRET, CALLBACK_SIGNING_SECRET_PREVIOUS, CallbackCheck, CallbackRequest,
    CallbackVerdict, SigningKey,
};
pub use measured::Measured;

use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Debug;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use vpay_core::privacy::{SafeUrl, Secret};
use vpay_core::{FailureCode, Money, ProviderFlow};

/// Where a refund on this rail sends the money.
///
/// The capability the core branches on so that "does this refund need a
/// payee?" never becomes `if provider == "mtn_momo"` (ADR-0002). It is a
/// fact about the *rail's product*, not about vpay's progress on it: a rail
/// whose refund call this repository has not written still declares the
/// destination its refund would need, because that is what the merchant-facing
/// validation is derived from and it does not change when the adapter is
/// finished.
///
/// `rename_all` for [`Capabilities`]' reason — this is vpay's own shape, not
/// a rail's — and `cargo xtask verify-serde` refuses a serialisable type in
/// this crate that spells it any other way.
///
/// There is deliberately **no** third variant for "this rail cannot refund at
/// all". That is [`Capabilities::supports_refunds`], and duplicating it here
/// would create two places to answer one question and a way for them to
/// disagree. See [`Capabilities::refund_destination`] for what the value means
/// on a rail that refunds nothing.
///
/// RFC-0003 § 1 is the design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefundDestination {
    /// Money returns to the instrument that paid and the rail needs no payee
    /// — a card, a wallet.
    ///
    /// The core refuses a refund request that *carries* a [`RefundTarget`]
    /// on such a rail. Accepting one and dropping it would tell a merchant
    /// their nominated payee had been honoured when the rail was never told
    /// about it.
    Origin,
    /// Returning money is an outbound transfer and the rail needs an explicit
    /// payee — every mobile-money rail vpay carries.
    ///
    /// The core refuses a refund request without a [`RefundTarget`] before it
    /// calls [`ProviderAdapter::refund`], so an adapter on such a rail is
    /// entitled to assume the `destination` it is handed is `Some`.
    Required,
}

/// How a rail learns where to send its callbacks (RFC-0013 § 8).
///
/// The capability the core branches on so that "does vpay register an
/// endpoint with this rail?" never becomes `if provider == "notchpay"`
/// (ADR-0002). Not persisted, on
/// [`refund_destination`](Capabilities::refund_destination)'s terms: no
/// column in `providers`, because nothing reads a capability out of that
/// table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallbackUrlMode {
    /// The URL travels on every submit (`X-Callback-Url`, `notif_url`). The
    /// core never asks this rail about endpoints, and
    /// [`ProviderAdapter::ensure_callback_endpoint`] keeps its `Unsupported`
    /// default.
    PerRequest,
    /// The URL is registered with the provider account, out of band, and
    /// vpay's `ensure_callbacks` pass keeps one endpoint of its own there.
    Registered,
}

/// What vpay's `ensure_callbacks` pass does on a rail's account when the
/// deployment's configuration leaves `providers[].callbacks.register` unset
/// (RFC-0013 § 2, amended 2026-10-23).
///
/// Declared by the adapter ([`ProviderAdapter::default_callback_registration`])
/// so that "this rail's endpoint is the operator's to register" never becomes
/// `if provider == "notchpay"` in the binary that builds the pass's plan
/// (ADR-0002). An explicit `register:` always wins over it. Two values, not
/// the configuration's three: no rail declares `check` as its default, and a
/// variant nothing produces is a claim nothing tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallbackRegistrationDefault {
    /// List the account's endpoints and create vpay's if it is missing:
    /// RFC-0013's default, which the maintainer asked for on 2026-10-22 ("be
    /// done automatically").
    Ensure,
    /// Ask the account nothing. The operator registers vpay's callback URL
    /// with the rail (in its dashboard) or sets `register: ensure`.
    Off,
}

/// How many calls it takes this rail to put a payment in front of a payer,
/// and so whether the core must commit something the rail issued *between*
/// them (ADR-0032).
///
/// The capability the core branches on so that "call `prepare` first" never
/// becomes `if provider == "notchpay"` (ADR-0002). Not persisted, on
/// [`CallbackUrlMode`]'s terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmitSteps {
    /// One call. [`ProviderAdapter::submit`] creates the payment and, on a
    /// push rail, prompts the payer, and the rail is addressed by vpay's own
    /// reference or by key material `submit` returns before anyone can act
    /// on it. [`ProviderAdapter::prepare`] keeps its `Unsupported` default
    /// and the core never calls it. `mtn_momo` and `orange_money`.
    One,
    /// Two calls. The rail issues its own reference when the payment is
    /// created and answers for no other, so the core calls
    /// [`ProviderAdapter::prepare`] (create, no prompt), commits the key
    /// material it returns on the charge, and only then calls
    /// [`ProviderAdapter::submit`] (the prompt). A crash between the two
    /// leaves a charge whose payer was provably never asked, where one call
    /// left one that may have been. `notchpay`.
    PrepareThenSubmit,
}

/// What the core knows about a charge's earlier submits, handed to
/// [`ProviderAdapter::prepare`] because only the core keeps the evidence
/// (`provider_requests`).
///
/// The adapter needs it for one decision: a rail that answers "a payment
/// with this reference already exists" to a `prepare` that holds none of the
/// rail's key material. With [`PriorSubmits::None`] that payment was created
/// by an earlier `prepare` whose answer was lost, and nothing has asked the
/// rail to prompt for it. With [`PriorSubmits::Some`] an earlier build's
/// one-call submit may have prompted the payer (ADR-0032 § "The build in
/// flight across the deploy").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorSubmits {
    /// No `submit` attempt has ever been recorded for this charge. The core
    /// records one before every call to [`ProviderAdapter::submit`], and
    /// under [`SubmitSteps::PrepareThenSubmit`] only once `prepare`'s key
    /// material is committed, so the rail has never been asked to prompt.
    None,
    /// At least one `submit` attempt was recorded, so the rail may have
    /// prompted the payer.
    Some,
}

/// Static declaration of what a rail can do.
///
/// The core reads these instead of special-casing a provider code.
///
/// `rename_all` because this is *vpay's* own shape, not a rail's: it is
/// projected into `/v1` responses and into configuration, and the attribute
/// is what keeps a field added as `supportsRefunds` from becoming public
/// API. The adapters' `wire.rs` types carry the opposite rule, for the
/// opposite reason — see either one's module header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Capabilities {
    pub flow: ProviderFlow,
    pub supports_refunds: bool,
    pub supports_partial_refunds: bool,
    pub delivers_callbacks: bool,
    pub requires_ip_allowlist: bool,
    /// Whether this rail exposes a registered-account-holder name for a
    /// payer reference at all.
    ///
    /// The flag the core branches on so that refusing a lookup never needs
    /// `if provider == "…"` (ADR-0002), exactly as `supports_refunds` does.
    /// It is a statement about the *rail*, not about vpay: a rail that has
    /// the API but whose adapter has not written it declares `true` and
    /// overrides [`ProviderAdapter::account_holder_name`] with its own
    /// [`ProviderError::NotImplemented`] token, so `verify-status` sees the
    /// gap rather than `Unsupported` hiding it as a fact about MTN.
    ///
    /// Deliberately **not** persisted: unlike the four flags above it has no
    /// column in `providers` (migration `0002`) and no field on
    /// `vpay_db::ProviderSeed`. Nothing reads a capability out of that table
    /// — `vpay_api` resolves an adapter in-process and asks it — so a column
    /// would be a second copy of an answer the linked code already owns, and
    /// a migration on the strength of it would claim a durability this
    /// capability does not need. `docs/flows/account-holder-lookup.md`
    /// records the decision.
    pub supports_account_holder_lookup: bool,
    /// Whether a refund on this rail needs a payee, and therefore whether the
    /// core demands, refuses or ignores a `destination` on `POST /v1/refunds`
    /// (RFC-0003 § 1).
    ///
    /// **Read only when [`supports_refunds`](Capabilities::supports_refunds)
    /// is true.** On a rail that cannot refund at all the value is inert —
    /// no code path reaches it — and it is still required to be a truthful
    /// statement about the rail's refund product, because that is the field
    /// the moment `supports_refunds` flips. `orange_money` was exactly that
    /// case until 2026-09-15: it declared [`RefundDestination::Required`]
    /// while `supports_refunds` was still `false`, because an Orange refund
    /// *is* a transfer back and the flag was what was behind, not the
    /// destination. RFC-0003 § 5 then flipped the flag, `Required` did not
    /// move, and this value is no longer inert on any rail this workspace
    /// carries — **both** declare `supports_refunds: true`, so the paragraph
    /// above now describes a case with no live example rather than one.
    ///
    /// That is also why **no coherence rule pairs with this field** — see
    /// [`Capabilities::is_coherent`], which says why at length.
    ///
    /// Deliberately **not persisted**, on
    /// [`supports_account_holder_lookup`](Capabilities::supports_account_holder_lookup)'s
    /// terms: no column in `providers`, no field on `vpay_db::ProviderSeed`.
    /// Nothing reads a capability out of that table — `vpay_api` resolves an
    /// adapter in-process and asks it — so a column would be a second copy of
    /// an answer the linked code already owns.
    pub refund_destination: RefundDestination,
    /// Whether the rail is told its callback URL on each submit or keeps it
    /// registered with the account (RFC-0013 § 8).
    ///
    /// **Read only when [`delivers_callbacks`](Capabilities::delivers_callbacks)
    /// is true**, and [`Capabilities::callbacks_are_coherent`] refuses
    /// [`CallbackUrlMode::Registered`] on a rail that delivers none: an
    /// endpoint nothing would ever call is not worth a write to someone's
    /// account.
    pub callback_url_mode: CallbackUrlMode,
    /// Whether the core calls [`ProviderAdapter::prepare`] and commits what it
    /// returns before calling [`ProviderAdapter::submit`] (ADR-0032).
    pub submit_steps: SubmitSteps,
    /// The payment-method types this rail serves: what a payer chooses
    /// (`mtn_wallet`, `orange_wallet`), as opposed to the rail that processes
    /// it (ADR-0029 D6, D12).
    ///
    /// The router reads it to find a method type's candidates
    /// (`vpay_core::routing::route`), so a rail serving nothing is reachable
    /// only by its own code in `payment_method_types`, which is what every
    /// intent before 2026-10-23 carries (D6's backward compatibility).
    /// [`Capabilities::method_types_are_coherent`] refuses that on a rail a
    /// deployment enables, because a rail no method type can reach is one the
    /// payer's choice can never land on.
    ///
    /// ADR-0029 D2 named RFC-0010 as this capability's first consumer. It is
    /// `notchpay`, the first rail to serve two types: an aggregator is where a
    /// method type and a rail stop being the same thing.
    ///
    /// Deliberately **not persisted**, on
    /// [`supports_account_holder_lookup`](Capabilities::supports_account_holder_lookup)'s
    /// terms.
    pub method_types: vpay_core::routing::MethodTypes,
    /// What vpay's adapter checks on this rail's callbacks before the route
    /// pulls a poll forward (RFC-0014 § 2).
    ///
    /// A statement about vpay's adapter, not about the rail: see
    /// [`CallbackCheck`]. Boot reads it to decide whether a livemode
    /// deployment without a [`CALLBACK_SIGNING_SECRET`] may start, and
    /// [`Capabilities::callback_check_is_coherent`] refuses a check on a rail
    /// that delivers no callbacks.
    ///
    /// Deliberately **not persisted**, on
    /// [`supports_account_holder_lookup`](Capabilities::supports_account_holder_lookup)'s
    /// terms.
    pub callback_check: CallbackCheck,
}

impl Capabilities {
    /// Invariant mirrored by a CHECK constraint in the schema: see
    /// `partial_refunds_imply_refunds` in
    /// `backends/migrations/0002_create-providers.sql`, proven to fire by
    /// `partial_refunds_without_refunds_is_rejected_by_the_database` in
    /// `backends/tests/integration/tests/postgres_smoke.rs`. This Rust check
    /// runs independently — belt and braces, not a substitute for the DB
    /// constraint or vice versa.
    ///
    /// # Why [`refund_destination`](Capabilities::refund_destination) is not
    /// in this rule
    ///
    /// The obvious candidate — "a rail that cannot refund must declare
    /// [`RefundDestination::Origin`]" — was considered and refused, for three
    /// reasons (RFC-0003 § 1):
    ///
    /// 1. **It was false on a live rail.** `orange_money` declared `Required`
    ///    with `supports_refunds: false`: the rail's refunds *are* transfers
    ///    and it is vpay that has not built them. A rule demanding `Origin`
    ///    there would have forced the declaration to lie, and would have
    ///    flipped back the day `supports_refunds` did — which it did, on
    ///    2026-09-15 (RFC-0003 § 5). This reason has now expired exactly as
    ///    the paragraph below predicted; it is left in place rather than
    ///    deleted because it is the evidence that the refusal was not a
    ///    guess.
    /// 2. **Neither value means anything when refunds are off.** `Origin` is
    ///    no more "the unread value" than `Required` is, so the rule would be
    ///    picking an arbitrary sentinel and calling it coherence.
    /// 3. **There is nothing to mirror it with.** The rule above is one half
    ///    of a pair whose other half is a CHECK constraint on `providers`,
    ///    and `refund_destination` has no column there and is not meant to
    ///    (see the field). A Rust-only "coherence" rule with no database half
    ///    would be a different kind of thing wearing this method's name.
    ///
    /// Reason 1 had a shelf life and was the weakest of the three: it stopped
    /// being true on 2026-09-15, when RFC-0003 § 5 flipped `orange_money`'s
    /// `supports_refunds`. Nothing fired on *this* text when it did — the
    /// tripwire in that adapter's tests fired on the flag, and this paragraph
    /// was found stale by review afterwards, which is the cost of a comment
    /// that predicts its own expiry without a gate behind it. The decision
    /// survives on reasons 2 and 3, which do not depend on what any rail
    /// declares today. Reason 2 in particular is an argument about the
    /// field's **type** rather than about this method: a two-variant enum has
    /// no honest value for a rail with no refund product at all, which an
    /// `Option<RefundDestination>` would, and that is a modelling question
    /// RFC-0003 does not answer and this change deliberately did not decide.
    ///
    /// `a_refund_destination_is_inert_to_coherence` pins that decision, and
    /// what would have to change before it may be reversed.
    #[must_use]
    pub const fn is_coherent(&self) -> bool {
        !self.supports_partial_refunds || self.supports_refunds
    }

    /// A rail that registers its callback URL must deliver callbacks
    /// (RFC-0013 § 8).
    ///
    /// A method of its own rather than a second clause in
    /// [`Capabilities::is_coherent`], whose documentation explains why that
    /// method holds only a rule mirrored by a CHECK constraint. This one has
    /// no database half — `callback_url_mode` is not persisted — and it is
    /// still worth refusing at boot, because the alternative is a worker
    /// writing an endpoint into a merchant's provider account that nothing
    /// will ever call. Boot refuses a configured rail that fails it with
    /// `ConfigError::IncoherentCallbackMode`.
    #[must_use]
    pub const fn callbacks_are_coherent(&self) -> bool {
        !matches!(self.callback_url_mode, CallbackUrlMode::Registered) || self.delivers_callbacks
    }

    /// A rail serves at least one payment-method type (ADR-0029 D6).
    ///
    /// A method of its own for [`Capabilities::callbacks_are_coherent`]'s
    /// reason: it has no database half. Boot refuses an **enabled** rail that
    /// fails it with `ConfigError::RailServesNoMethodType`, because a payer
    /// who chooses a network could never be routed to it, and a rail-code
    /// intent is the only way it would ever be charged.
    #[must_use]
    pub const fn method_types_are_coherent(&self) -> bool {
        !self.method_types.is_empty()
    }

    /// A rail that delivers no callbacks checks none (RFC-0014 § 2).
    ///
    /// A method of its own for [`Capabilities::callbacks_are_coherent`]'s
    /// reason: it has no database half. Boot refuses a configured rail that
    /// fails it with `ConfigError::IncoherentCallbackCheck`, because a check
    /// on callbacks that never arrive would make boot demand a signing secret
    /// nothing will ever read. The other direction — a check that answers
    /// `Invalid` to a forged callback — is the conformance suite's
    /// `a_forged_callback_is_refused_by_a_rail_that_checks`.
    #[must_use]
    pub const fn callback_check_is_coherent(&self) -> bool {
        self.delivers_callbacks || matches!(self.callback_check, CallbackCheck::None)
    }
}

/// One `ensure_callbacks` pass's question to one rail account (RFC-0013 § 8).
///
/// The URL is [`ProviderConfig::callback_url`], the one every callback for
/// this rail is posted to, so it is not repeated here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointCheck<'a> {
    /// `vpay:{deployment}:{rail}:{account}` — what makes an endpoint vpay's,
    /// and this deployment's. An endpoint without it is never modified.
    pub marker: &'a str,
    /// `false` in `check` mode: list and report, never write.
    pub write: bool,
}

/// What one rail account's endpoints look like after an `ensure_callbacks`
/// pass asked about them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointState {
    /// vpay's endpoint is present and right, or was just put right.
    Present { endpoint_id: String, repaired: bool },
    /// Created by this call.
    Created { endpoint_id: String },
    /// vpay's endpoint is present and is not what vpay asked for — an event
    /// type missing, say — and this adapter cannot put it right. Reported,
    /// never repaired by deleting and recreating, because a provider that
    /// does not refuse a duplicate URL would then deliver twice.
    Drifted { endpoint_id: String, detail: String },
    /// An endpoint at vpay's URL that vpay did not create, left exactly as
    /// found (RFC-0013 § 3).
    Foreign { endpoint_id: String },
    /// No endpoint at vpay's URL, and `write` was false.
    Missing,
}

/// [`ProviderAdapter::ensure_callback_endpoint`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointReport {
    pub state: EndpointState,
    /// Endpoint ids carrying this deployment's marker that RFC-0013 § 3
    /// would retire — superseded (at another URL) or duplicates of the
    /// current one — and that this adapter left in place.
    ///
    /// Empty on a rail that retires them itself. Notch Pay's `DELETE`
    /// answered `404` for endpoints its own list returned (2026-10-21,
    /// RFC-0012 § 10 item 20), so its adapter only reports them.
    pub retirable: Vec<String>,
}

/// A phone number [`PayerField`] must be a valid number of, and the kind a
/// rail's product actually asks the payer for.
///
/// Only [`Mobile`](Self::Mobile) exists today because MTN Collections is the
/// only rail that declares a payer field at all — this is not "every kind
/// libphonenumber knows about", it is "the kinds a rail's payer field has
/// been proven to need". Add a variant when a second rail proves it needs
/// one, on `docs/status.md`'s rule against building ahead of a real caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhonePayerType {
    /// A handset the rail can prompt or dial — the only kind a mobile-money
    /// collection has ever needed.
    Mobile,
}

/// What a [`PayerField`] demands of the value at that key, and the data a
/// generic validator needs to enforce it without knowing which rail it is
/// looking at (ADR-0002 again, applied to a payer field rather than to a
/// provider code).
///
/// `#[serde(tag = "type")]` on this and `#[serde(flatten)]` on the field
/// that carries it (see [`PayerField::kind`]) is what produces the flat wire
/// shape `docs/reference/rails.md` documents —
/// `{"type": "phone", "region": "CM", "phone_type": "mobile"}` merged into
/// the same object as `name`, `required` and `label_key` — rather than a
/// nested nested object a client would have to know to unwrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PayerFieldKind {
    /// A phone number, validated with `phonenumber` against `region` (an
    /// ISO 3166-1 alpha-2 country code, e.g. `"CM"`) and required to be of
    /// `phone_type`.
    ///
    /// `region` is on the *field*, never in `vpay_api` as a literal: the
    /// adapter is the only thing that knows which country a rail's product
    /// serves, and a market-agnostic validator that read a country off
    /// anything else would be the next rail's country silently assumed —
    /// [`RefundTarget::mobile_money`]'s reasoning, applied to a payer rather
    /// than a payee.
    Phone {
        /// ISO 3166-1 alpha-2, e.g. `"CM"`. `&'static str` because every
        /// caller of this type today is a `const` declared in an adapter
        /// crate; a deployment cannot override it (that would be exactly
        /// the YAML-claims-a-capability hazard `vpay_config::ProviderHost`'s
        /// own `enabled` field doc warns about, transplanted to a field).
        region: &'static str,
        phone_type: PhonePayerType,
    },
}

/// One field a payer must (or may) fill in before a rail can be confirmed
/// against, declared by the adapter and enforced generically by
/// `vpay_api::v1::payment_intents`'s confirm path.
///
/// This is the whole "rail spec" the payer-facing checkout session response
/// is built from (`vpay_api::model::RailSpec`) — a native client renders
/// `fields` with no `if code == "mtn_momo"` anywhere in it, and the server
/// enforces exactly the same declaration at confirm, so the two can never
/// drift apart the way a hand-maintained client-side form and a hand-checked
/// server-side one could.
///
/// Every field is `&'static str`/`Copy`: an adapter declares its fields as a
/// `const` slice (see `vpay-adapter-mtn-momo::PAYER_FIELDS`), never builds
/// one from deployment configuration — a payer field is a fact about the
/// rail's product, exactly like [`Capabilities`], not a fact a YAML file
/// could plausibly override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PayerField {
    /// The key under `payment_method_data[<rail code>][<name>]` this field
    /// reads — `"msisdn"` for MTN's payer number.
    pub name: &'static str,
    #[serde(flatten)]
    pub kind: PayerFieldKind,
    /// Whether confirm must refuse a missing or blank value. Every field
    /// declared today is required — there is no rail with an optional
    /// payer field yet — but the type carries the flag rather than assuming
    /// it, because "every field so far is required" is a fact about today's
    /// two rails and not a rule the port should encode structurally.
    pub required: bool,
    /// The i18n key a client looks up to label this field's input —
    /// `"msisdn.label"`, never rendered text, so the payer sheet can
    /// localise it without a round trip to vpay.
    pub label_key: &'static str,
}

/// Rail-supplied key material the core must persist to query status later —
/// Orange's `pay_token`, for instance. Opaque to the core.
pub type RefExtra = BTreeMap<String, String>;

/// What a charge looks like to an adapter. Deliberately minimal.
#[derive(Clone)]
pub struct ChargeRef {
    /// The reference *we* generated, durable before any network call.
    pub reference_id: Uuid,
    pub amount: Money,
    /// Payer instrument. `None` on redirect rails, where the payer
    /// authenticates with the rail and we may never learn who they are.
    pub payer_ref: Option<String>,
    /// Rail key material captured from a previous `submit`, if any — and,
    /// on a [`refund`](ProviderAdapter::refund) since 2026-10-17, the
    /// charge's own recorded `provider_txn_id` under the key
    /// `provider_txn_id`, when the charge has one. That method's docs say
    /// which kind of rail reads it.
    pub ref_extra: RefExtra,
    /// Where a redirect rail must send the payer's browser when its own page
    /// is done with them. `None` on a push rail, which has no browser.
    ///
    /// **The core fills this, never an adapter** (D2 of
    /// `docs/plans/2026-09-04-step9-hosted-checkout.md`). It is one of two
    /// values, decided per charge by `vpay_api`'s confirm path:
    ///
    /// * the vpay page that receives the payer for the **checkout session**
    ///   driving this charge, when one does — `{checkout.public_base_url}/c/{cs_id}/return?t=…`;
    /// * otherwise the **merchant's own** `charges.return_url`, the URL they
    ///   sent on `confirm` and which is echoed back to them as
    ///   `next_action.redirect_to_url.return_url`.
    ///
    /// Before this field existed, `vpay-adapter-orange-money` answered a
    /// per-charge question out of *deployment* configuration
    /// (`settings.return_url`, falling back to the callback URL), so every
    /// payer on a deployment was returned to the same place whatever the
    /// merchant had asked for. Interpolating the charge into `ProviderConfig`
    /// instead was rejected: it would make deployment configuration
    /// charge-dependent.
    ///
    /// An adapter on a push rail must ignore it — see
    /// `the_submit_tells_the_rail_where_to_send_the_payer_back` in
    /// `backends/tests/conformance`, which asserts MTN's body carries no
    /// return URL at all.
    pub return_url: Option<String>,
    /// The payment-method type the payer chose (ADR-0029 D6), when the
    /// charge was routed by one, or when its rail serves exactly one.
    ///
    /// **The core fills this, never an adapter**, from `charges.method_type`.
    /// An adapter serving several types reads it to tell the rail which
    /// network to prompt: `notchpay` sends `cm.mtn` or `cm.orange` for it
    /// (RFC-0012 delivery step 8). `None` is a charge confirmed by the rail's
    /// own code on a rail serving several types, for which the adapter keeps
    /// its configured behaviour (`notchpay`: `settings.channel`, `cm.mobile`).
    pub method_type: Option<vpay_core::routing::MethodType>,
}

/// Redacts [`ChargeRef::payer_ref`], [`ChargeRef::return_url`] and
/// [`ChargeRef::ref_extra`], leaving every other field visible (RFC-0002 PR 3,
/// issue #147).
///
/// [`ChargeRef`] **derived** its `Debug` until this impl. `payer_ref` is the
/// payer's instrument (`payer_msisdn`), `return_url` can carry a
/// `{checkout.public_base_url}/c/{cs_id}/return?t=…` whose query is the
/// return token (`webhook_url` element) — and this type is exactly what the
/// adapters hold in the frame that makes the rail call, so a derived `Debug`
/// put both in every error chain and `tracing` event around a rail call.
/// `ref_extra` is the same live credential in another pocket: it is where a
/// redirect rail's `pay_token` is captured ([`vpay-adapter-orange-money`]'s
/// `mapping.rs`), the very token `crash-safety` insists be committed before
/// it is handed anywhere, so it prints through [`Secret`] — the inventory
/// classifies `sys_provider_ref` `control: none` (its *erasure* semantics),
/// but a payment credential in a log is a payment credential regardless.
/// `return_url` prints through [`SafeUrl`]: the host is the useful half, the
/// query is the credential-bearing half. `reference_id` and `amount` stay
/// visible — they are the charge's own facts, not the payer's.
impl fmt::Debug for ChargeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChargeRef")
            .field("reference_id", &self.reference_id)
            .field("amount", &self.amount)
            .field("payer_ref", &self.payer_ref.as_deref().map(Secret::new))
            .field("ref_extra", &Secret::new(&self.ref_extra))
            .field("return_url", &self.return_url.as_deref().map(SafeUrl::new))
            .finish()
    }
}

#[derive(Clone)]
pub struct Submitted {
    /// Key material the core must commit. On a redirect rail this MUST be
    /// committed before `redirect_url` is handed to anyone.
    pub ref_extra: RefExtra,
    /// Present iff the rail's flow is [`ProviderFlow::Redirect`].
    pub redirect_url: Option<String>,
}

/// Redacts [`Submitted::redirect_url`] and [`Submitted::ref_extra`], leaving
/// every other field visible (RFC-0002 PR 3, issue #147).
///
/// [`Submitted`] **derived** its `Debug` until this impl. On a redirect rail
/// the rail answers with a URL whose query carries the token that completes
/// the payment — Orange's `pay_token`, the exact credential `crash-safety`
/// insists be committed *before* it is handed anywhere
/// ([`docs/flows/crash-safety.md`](../../../../docs/flows/crash-safety.md)).
/// A derived `Debug` put that token in every log around a `submit` that
/// returned one — twice over, because the same token is captured in
/// `ref_extra` beside the URL, and both print through [`Secret`]/[`SafeUrl`]
/// for the same reason [`ChargeRef`]'s impl gives.
impl fmt::Debug for Submitted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Submitted")
            .field("ref_extra", &Secret::new(&self.ref_extra))
            .field(
                "redirect_url",
                &self.redirect_url.as_deref().map(SafeUrl::new),
            )
            .finish()
    }
}

/// Where a [`RefundDestination::Required`] rail must send the money.
///
/// # Opaque to the core, and built by the adapter
///
/// The core never constructs one and never reads one. Its entire business
/// with a destination is **presence**: it checks that a refund on a
/// `Required` rail carries one and that a refund on an `Origin` rail does
/// not, hands the uninterpreted `destination[<rail_code>]` sub-map to
/// [`ProviderAdapter::parse_destination`], and passes the result through
/// untouched to [`ProviderAdapter::refund`]. A core code path that branched
/// on what is inside would have put the rail's shape back in the core, which
/// is what ADR-0002 exists to prevent.
///
/// This *was* the core's job, and RFC-0003 open question 4 decided against it
/// on 2026-09-15 — the reasoning is worth keeping because it is what the next
/// shape will be argued from. The analogy with [`RefExtra`] is the frame:
/// `RefExtra` is untyped and travels adapter → core → adapter, so a rail with
/// new key material costs no change to this crate and none to the core. A
/// destination travels merchant → core → adapter, so *something* has to turn
/// `destination[<rail_code>][…]` into one of these. Had that something been
/// the core, ADR-0002 would still have held — no rail-code branch — but a
/// bank-account upstream would then have cost a **core** change, because the
/// core would have learned a second set of wire keys. Putting it on the
/// adapter, symmetric with [`ProviderAdapter::parse_callback`], is what makes
/// a second destination shape genuinely zero-core-change.
///
/// What is *not* decided is the shape itself: that is RFC-0003 open question
/// 3, and it belongs with whoever has the upstream that needs it.
///
/// # Why one shape, and no bank-account variant
///
/// RFC-0003 open question 3 is unanswered: designing a non-mobile-money
/// destination now means modelling an upstream nobody has chosen, and the
/// shape that gets guessed is the shape every adapter then has to match. Both
/// rails vpay carries are mobile money, so this carries a canonical MSISDN
/// and nothing else. A second shape arrives as a second constructor and a
/// second accessor, added by whoever has a rail that needs one — the change
/// is breaking either way, and it is more honest made against a real rail
/// than guessed at here.
///
/// # Why the field is private, and why [`Debug`] redacts
///
/// A refund destination is a third party's phone number. RFC-0003 rejected
/// carrying it in `metadata` on exactly that ground: metadata is deliberately
/// out of reach of customer erasure (`docs/api/README.md`) and is already
/// inside every signed webhook vpay delivers, so a payer's number parked
/// there outlives an erasure request. A type that left the number one `{:?}`
/// away from a log line would reintroduce the leak the wire shape was chosen
/// to avoid — and its retention is RFC-0003 open question 2, **undecided**,
/// which is the strongest possible argument for keeping the number out of
/// places nobody decided to put it. [`AccountHolder`] carries the same
/// treatment for the same reason.
///
/// There is deliberately no `Serialize`/`Deserialize` derive either. A
/// destination reaches this type from parsed form parameters, and a serde
/// impl would make "persist it" and "put it in an event payload" one derive
/// away while the retention question is still open.
#[derive(Clone, PartialEq, Eq)]
pub struct RefundTarget {
    msisdn: String,
}

/// Redacts the number, on [`AccountHolder`]'s terms and for its reason.
///
/// A masked number for an operator — `+2376••••200` — is written once, by the
/// `/v1` layer that knows a merchant asked, exactly as
/// `docs/flows/account-holder-lookup.md` has it. This impl is what stops a
/// `tracing::debug!(?destination)` anywhere else from printing the whole
/// thing, including through an enclosing `Some(..)` or `Ok(..)`.
impl std::fmt::Debug for RefundTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefundTarget")
            .field("msisdn", &"[redacted]")
            .finish()
    }
}

/// Why a string was refused as a payee's MSISDN.
///
/// # Every variant is a unit variant, and that is the design
///
/// An error about a phone number is the single easiest place to leak one:
/// the offending value is right there in scope, and `ProviderError`'s
/// `context` — which this ends up inside — is rendered into every log line it
/// reaches. A variant carrying the input would make that leak a `#[derive]`
/// away. There is nothing here to carry it, so no rendering of this type can
/// print a number, and `an_invalid_msisdn_never_names_the_number_it_refused`
/// holds that shut.
///
/// The cost is that an integrator is told *which rule* their number broke and
/// not *what they sent*. That is the right trade for a third party's phone
/// number, and it is the same trade [`RefundTarget`]'s redacting [`Debug`]
/// already makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum InvalidMsisdn {
    /// No leading `+`. See [`RefundTarget::mobile_money`] § "Why the `+` is
    /// required": this crate has no country to attach to a bare national
    /// number, and guessing one sends money to a different country's
    /// subscriber.
    #[error("a refund destination must be a full international number written with its `+`")]
    NotInternational,
    /// Something that is neither a digit, the leading `+`, nor one of the
    /// separators a caller may type.
    #[error("a refund destination must contain only digits, separators and a leading `+`")]
    NotADigitString,
    /// Outside E.164's 15-digit ceiling, or below the floor that catches a
    /// truncated number.
    #[error("a refund destination must be between 8 and 15 digits long")]
    WrongLength,
    /// `+0…`. No E.164 country code begins with zero, so this is a national
    /// trunk prefix that survived a merchant's `+` being prepended.
    #[error("a refund destination must not begin with a national trunk prefix, `0`")]
    TrunkPrefix,
}

/// Every variant is the caller's own input being wrong, which is
/// [`Category::InvalidRequest`] and nothing else: no rail was contacted, no
/// credential was read, no state was consulted. Written out rather than
/// wildcarded — a wildcard would hand a future variant the *caller's fault*
/// verdict, and the point of `#[non_exhaustive]` here is that the next
/// variant may not deserve it.
///
/// [`Category::InvalidRequest`]: vpay_core::Category::InvalidRequest
impl vpay_core::Classify for InvalidMsisdn {
    fn category(&self) -> vpay_core::Category {
        match self {
            Self::NotInternational
            | Self::NotADigitString
            | Self::WrongLength
            | Self::TrunkPrefix => vpay_core::Category::InvalidRequest,
        }
    }

    fn code(&self) -> &'static str {
        match self {
            Self::NotInternational => "destination_not_international",
            Self::NotADigitString => "destination_not_a_digit_string",
            Self::WrongLength => "destination_wrong_length",
            Self::TrunkPrefix => "destination_trunk_prefix",
        }
    }

    fn retry(&self) -> vpay_core::Retry {
        // Never. The same number will break the same rule forever; only the
        // caller sending a different one resolves this.
        vpay_core::Retry::Never
    }

    fn severity(&self) -> vpay_core::Severity {
        // A merchant's typo is not an operator's problem.
        vpay_core::Severity::Info
    }

    fn public_message(&self) -> String {
        // The rule, never the number. `Display` is written to name which rule
        // broke and never to echo the input, which is the same trade
        // `RefundTarget`'s redacting `Debug` makes — so this is safe to
        // return verbatim, and an integrator finally learns what to fix.
        self.to_string()
    }
}

/// E.164's ceiling: fifteen digits including the country code (ITU-T E.164,
/// § 6.2). A sixteenth digit is not a number anywhere.
const E164_MAX_DIGITS: usize = 15;

/// A floor, not a validity oracle. Eight digits is the shortest number in
/// service internationally, so this catches a truncated or half-pasted value
/// and nothing subtler — no digit-count rule can catch a single-digit typo,
/// which is why `account_holder_name` exists on the rails that have it.
const E164_MIN_DIGITS: usize = 8;

/// Bounds the input before it is walked, on
/// `vpay_api::v1::account_holders::canonical_msisdn`'s reasoning and with its
/// number: past this, a caller is not mistyping a phone number.
const MAX_MSISDN_INPUT_CHARS: usize = 32;

impl RefundTarget {
    /// Builds the mobile-money destination: a payee's MSISDN, canonicalised.
    ///
    /// # Fallible on purpose, and the asymmetry that makes it so
    ///
    /// Maintainer's decision, 2026-09-15. Until then this was infallible on
    /// [`AccountHolder::new`]'s terms and both adapters applied the *confirm*
    /// path's rule — `payer_instrument` accepts any non-whitespace string and
    /// hands it to the rail. Those two cases are not symmetric. A mistyped
    /// **payer** number fails the charge and the money never moves. A
    /// mistyped **payee** number sends real money to whoever actually owns
    /// that number, and it does not come back.
    ///
    /// So the rule lives here, next to the type it guards, and the
    /// canonicaliser is private: the only way to obtain a [`RefundTarget`] is
    /// through this constructor, so no adapter can construct an invalid one
    /// and none has to re-spell the rule.
    ///
    /// # What is accepted, and the shape it comes out in
    ///
    /// A leading `+`, ASCII digits, and the separator set a caller actually
    /// types — ASCII space, tab, hyphen, dot, parentheses, and the two spaces
    /// a phone keypad or a French locale inserts. So `+237 6 00 00 02 00`,
    /// `+237-600-000-200` and `+237600000200` are one destination.
    ///
    /// What comes out is **digits only, no `+`**: `237600000200`. That is not
    /// E.164's own rendering, and it is deliberate —
    /// [`msisdn`](RefundTarget::msisdn) is documented as "what the adapter
    /// must spell on its rail", `payer.partyId` is `237600000000` in
    /// `vpay-adapter-mtn-momo` and in every conformance mapping, and
    /// `vpay_api::v1::account_holders::canonical_msisdn` already produces that
    /// same twelve-digit form for a payer. One spelling in the workspace.
    ///
    /// # Why the `+` is required, when `canonical_msisdn` does not require one
    ///
    /// Because that function knows it is in Cameroon and this crate does not.
    /// `canonical_msisdn` accepts a bare `6XXXXXXXX` and prefixes `237`,
    /// which is correct there and unavailable here: `vpay-provider` carries no
    /// `CM_COUNTRY_CODE` and must not acquire one, because a market-agnostic
    /// crate that hardcodes one market is how the *next* rail's country gets
    /// silently assumed. Read as an international number instead,
    /// `600000200` is nine digits beginning with country code `6` — a real
    /// prefix, belonging to Malaysia — so accepting it would not be lenient,
    /// it would be a different payee in a different country.
    ///
    /// Requiring the `+` makes the merchant say which. The cost is a real
    /// asymmetry to state plainly: `GET /v1/account_holders` accepts
    /// `600000200` and a refund destination does not. It is asymmetric in the
    /// safe direction — a lookup that guesses wrong returns the wrong name, a
    /// transfer that guesses wrong sends the money — and it is the reason the
    /// Cameroon-specific rule stayed in `vpay-api` rather than moving down
    /// here. `docs/status/backend.md` records it.
    ///
    /// Named for the shape rather than `new` so that a future non-mobile-money
    /// destination is a sibling constructor, not a silent change of meaning to
    /// this one.
    ///
    /// # Errors
    ///
    /// [`InvalidMsisdn`], whose every variant is a unit variant so that no
    /// refusal can carry the number it refused.
    ///
    /// ```
    /// use vpay_provider::{InvalidMsisdn, RefundTarget};
    ///
    /// // The three spellings a merchant types are one destination, and the
    /// // rail-facing form has no `+`.
    /// for spelling in ["+237600000200", "+237 6 00 00 02 00", "+237-600-000-200"] {
    ///     let destination = RefundTarget::mobile_money(spelling)?;
    ///     assert_eq!(destination.msisdn(), "237600000200");
    /// }
    ///
    /// // A bare national number is ambiguous to a crate with no country.
    /// assert_eq!(
    ///     RefundTarget::mobile_money("600000200"),
    ///     Err(InvalidMsisdn::NotInternational)
    /// );
    /// assert_eq!(
    ///     RefundTarget::mobile_money("not a phone number"),
    ///     Err(InvalidMsisdn::NotInternational)
    /// );
    /// // And no refusal names what it refused.
    /// let refused = RefundTarget::mobile_money("+23760000020x").unwrap_err();
    /// assert!(!format!("{refused}").contains("23760000020"));
    /// # Ok::<(), InvalidMsisdn>(())
    /// ```
    pub fn mobile_money(msisdn: impl AsRef<str>) -> Result<Self, InvalidMsisdn> {
        Ok(Self {
            msisdn: canonical_msisdn(msisdn.as_ref())?,
        })
    }

    /// The payee's MSISDN, as the adapter must spell it on its rail.
    ///
    /// # Errors
    ///
    /// None — but the caller inherits an obligation the type cannot enforce,
    /// [`AccountHolder::name`]'s: this is a third party's phone number and
    /// must not be logged unmasked, nor used as a metric label.
    ///
    /// ```
    /// use vpay_provider::RefundTarget;
    ///
    /// let destination = RefundTarget::mobile_money("+237600000000")?;
    /// // Canonical, and in the shape a rail's `partyId` takes: no `+`.
    /// assert_eq!(destination.msisdn(), "237600000000");
    /// // Debug redacts: a `{:?}` of a destination — or of anything holding
    /// // one, such as the `Option` the port passes it in — never prints it.
    /// assert_eq!(
    ///     format!("{destination:?}"),
    ///     r#"RefundTarget { msisdn: "[redacted]" }"#
    /// );
    /// assert!(!format!("{:?}", Some(&destination)).contains("237600000000"));
    /// # Ok::<(), vpay_provider::InvalidMsisdn>(())
    /// ```
    #[must_use]
    pub fn msisdn(&self) -> &str {
        &self.msisdn
    }
}

/// E.164 in, `237600000200` out — the whole rule
/// [`RefundTarget::mobile_money`] enforces, and private so that it is the
/// only way in.
///
/// Deliberately **not** a port of
/// `vpay_api::v1::account_holders::canonical_msisdn`, though it shares that
/// function's separator set and input bound on purpose: sharing the
/// *specification* is what keeps a merchant's three spellings resolving the
/// same way on both surfaces, while sharing the *code* would have meant
/// moving `CM_COUNTRY_CODE` into a market-agnostic crate. The one behavioural
/// difference is the one that decision is about, and it is stated on the
/// constructor: no bare national form here, because there is no country to
/// attach it to.
fn canonical_msisdn(input: &str) -> Result<String, InvalidMsisdn> {
    /// Separators a caller may send, matching
    /// `vpay_api::v1::account_holders::canonical_msisdn`'s set and the
    /// checkout page's: ASCII space, tab, hyphen, dot, parentheses, and the
    /// two spaces a phone keypad or a French locale inserts (U+00A0, U+202F).
    /// Written as escapes because a literal one is invisible in a diff.
    const SEPARATORS: [char; 8] = [' ', '\t', '-', '.', '(', ')', '\u{00a0}', '\u{202f}'];

    let trimmed = input.trim();
    if trimmed.chars().count() > MAX_MSISDN_INPUT_CHARS {
        return Err(InvalidMsisdn::WrongLength);
    }
    let Some(rest) = trimmed.strip_prefix('+') else {
        return Err(InvalidMsisdn::NotInternational);
    };

    let mut digits = String::with_capacity(E164_MAX_DIGITS);
    for character in rest.chars() {
        if character.is_ascii_digit() {
            digits.push(character);
        } else if SEPARATORS.contains(&character) {
            // Dropped.
        } else {
            // A letter, a second `+`, punctuation: not a phone number. The
            // hex steering numbers the WireMock mappings key on
            // (`237600000f01`) are refused here for exactly this reason.
            return Err(InvalidMsisdn::NotADigitString);
        }
    }

    if digits.len() < E164_MIN_DIGITS || digits.len() > E164_MAX_DIGITS {
        return Err(InvalidMsisdn::WrongLength);
    }
    if digits.starts_with('0') {
        return Err(InvalidMsisdn::TrunkPrefix);
    }
    Ok(digits)
}

/// What a rail answered when asked to return money.
///
/// # Why not [`Submitted`]
///
/// `refund` returned `Submitted` until 2026-09-05 (issue #46). That type
/// carries `redirect_url`, which a refund can never have — no payer's
/// browser is involved in giving money back — so every adapter had to
/// answer `None` to a question nobody could ask. Splitting the two is what
/// lets [`fee`](Refunded::fee) exist here without also appearing on the
/// charge path, where the rail's charge fee is a *different* number with a
/// different owner.
///
/// # There is no status here, and that is a fact about the port
///
/// A rail may answer a refund *asynchronously* — MTN's Disbursements
/// `transfer` answers `202 ACCEPTED` and settles later — and this type has no
/// field that could say so, because [`ProviderAdapter`] has no refund status
/// read to fill one. An `Ok(Refunded)` means **the rail accepted the
/// instruction**, never that the payee has the money, and a caller that
/// stores `succeeded` on one is asserting something no rail response has
/// said. See [`ProviderAdapter::refund`] § "An `Ok` is an *acceptance*" and
/// RFC-0003 open question 8. _(Added on review, 2026-09-15, when the first
/// adapter to implement `refund` landed.)_
#[derive(Debug, Clone)]
pub struct Refunded {
    /// Key material the core must commit, exactly as on [`Submitted`]: a
    /// refund is addressed on the rail by a reference this side generated
    /// before the call (`docs/flows/crash-safety.md`).
    pub ref_extra: RefExtra,
    /// What the rail charged **us** to move the money, in the refund's own
    /// currency — never a second currency, and never a float
    /// (`docs/flows/money.md`).
    ///
    /// `None` means the rail did not report a fee, and `Some(zero)` means it
    /// reported that the movement was free. Those are different answers and
    /// must stay different all the way to the merchant's `refund.fee`: an
    /// adapter that collapsed "unknown" into `0` would put an invented number
    /// in a settlement statement, which is the exact failure issue #46 was
    /// filed about (an integrator hardcoding `provider_fee_minor: 0`).
    ///
    /// **No adapter populates this today**, and none may until it has a real
    /// rail response carrying a fee — see `docs/status.md`. `Money` rather
    /// than `i64` so the currency travels with the amount and a fee in the
    /// wrong currency cannot be silently rendered as minor units of the
    /// refund's.
    pub fee: Option<Money>,
}

/// The authoritative status read. Never derived from a callback body.
#[derive(Clone, PartialEq, Eq)]
pub enum ChargeStatus {
    Pending,
    Succeeded {
        provider_txn_id: Option<String>,
    },
    Failed {
        code: FailureCode,
        raw: String,
    },
    /// The rail has no record. Never on its own grounds to fail a charge —
    /// see `docs/flows/crash-safety.md`.
    NotFound,
}

/// Redacts [`ChargeStatus::Failed`]'s rail text, leaving the failure code
/// visible (RFC-0002 PR 3, issue #147).
///
/// [`ChargeStatus`] **derived** its `Debug` until this impl. `raw` is the
/// rail's own words for a failure — the `rail_failure_text` inventory
/// element — and rail-authored prose quotes the payer back. This enum is
/// what the worker holds while it decides what a charge's status read
/// means, so a derived `Debug` put the rail's words in every `tracing` event
/// and error chain around a status poll. `code` stays visible with the
/// `PaymentIntentRow` impl's reason: it is vpay's own closed `FailureCode`
/// vocabulary, never rail text.
impl fmt::Debug for ChargeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pending => f.debug_tuple("ChargeStatus").field(&"Pending").finish(),
            Self::Succeeded { provider_txn_id } => f
                .debug_struct("ChargeStatus::Succeeded")
                .field("provider_txn_id", provider_txn_id)
                .finish(),
            Self::Failed { code, raw } => f
                .debug_struct("ChargeStatus::Failed")
                .field("code", code)
                .field("raw", &Secret::new(raw))
                .finish(),
            Self::NotFound => f.debug_tuple("ChargeStatus").field(&"NotFound").finish(),
        }
    }
}

/// The registered holder of a payer reference on a rail — **a name, and
/// nothing else**.
///
/// # Why a struct with one field, and why that field is all there is
///
/// MTN's `basicuserinfo` answers an OIDC-shaped body: `given_name`,
/// `family_name`, `birthdate`, `locale`, `gender`, `status`
/// (`docs/flows/adapter-mtn-momo.md`). Every field but the two names is
/// personal data vpay has no use for, so the *port* is where the projection
/// happens: an adapter that deserialised the whole body into a type this
/// crate exposed would put a third party's date of birth one `{:?}` away
/// from a log line, and no amount of care at the call sites would take it
/// back out. Returning `String` would have said the same thing, but a named
/// type is what makes "we return a name" a fact a reader of the trait can
/// see, and gives the redacting [`Debug`] below somewhere to live.
///
/// The one field is private, so the only way to read it is
/// [`AccountHolder::name`] — a call site that wants the name has to ask for
/// it by name, which is the point.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountHolder {
    name: String,
}

/// Redacts the name, for [`ProviderConfig`]'s reason: a value that lives
/// inside a `Result` a handler may log is one `{:?}` from a log line, and a
/// third party's name in a log is exactly what
/// `docs/flows/account-holder-lookup.md` forbids.
///
/// This is belt, not braces: the route logs no name at all, and
/// `an_account_holder_body_of_personal_data_yields_a_name_and_leaks_nothing`
/// in the conformance suite is
/// what proves it. This impl is what stops a *future* `tracing::debug!(?holder)`
/// from silently undoing that.
impl std::fmt::Debug for AccountHolder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountHolder")
            .field("name", &"[redacted]")
            .finish()
    }
}

impl AccountHolder {
    /// The registered name, as the rail spells it.
    ///
    /// # Errors
    ///
    /// None — but the caller inherits an obligation the type cannot enforce:
    /// this value is a third party's name and must not be logged, stored or
    /// counted as a metric label.
    ///
    /// ```
    /// use vpay_provider::AccountHolder;
    ///
    /// let holder = AccountHolder::new("David Mbarga");
    /// assert_eq!(holder.name(), "David Mbarga");
    /// // Debug redacts: a `{:?}` of a holder — or of anything holding one,
    /// // such as an `Ok(Some(..))` — can never print the name.
    /// assert_eq!(format!("{holder:?}"), r#"AccountHolder { name: "[redacted]" }"#);
    /// assert!(!format!("{:?}", Some(holder)).contains("David"));
    /// ```
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Builds one from a name an adapter has already projected out of its
    /// rail's body.
    ///
    /// Public because an adapter is a separate crate; there is deliberately
    /// no constructor taking a whole rail response, so the projection
    /// happens in the adapter that knows the rail's shape and the discarded
    /// fields never cross this boundary at all.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// What a rail admitted on [ADR-0031]'s second limb lets a third party do on
/// the merchant's account, declared by the adapter so the process can say so
/// at boot.
///
/// ADR-0031 amended ADR-0029 D1's third rule: a status read authenticated by
/// a key the provider calls *public* is admissible when vpay keeps that key
/// server-side and the key's other powers are recorded as the merchant's
/// accepted exposure. This is that record, in the one place the binary can
/// read it without knowing which rail it is looking at (ADR-0002). Boot logs
/// it for every **configured** rail that declares one
/// (`vpay_api::boot::warn_about_accepted_exposures`).
///
/// Every field is `&'static str` and names things, never values: a key is
/// referred to by its configuration name, so nothing built from this can
/// print a credential.
///
/// No `Serialize`: it is a boot-time statement for an operator, not part of
/// any wire, and `verify-serde` would otherwise ask it to promise a spelling.
///
/// [ADR-0031]: ../../../../docs/adr/0031-a-status-read-authenticated-by-a-server-side-key.md
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedExposure {
    /// The `credentials` key whose value the provider calls public and
    /// accepts on the status read, e.g. `"public_key"`. The name, never the
    /// value.
    pub credential: &'static str,
    /// Every operation the provider documents that credential as permitting,
    /// in plain words an operator can read in a log line.
    pub operations: &'static [&'static str],
    /// The page that explains the exposure. Since the docs left the repository
    /// on 2026-12-03, a permalink at the last commit that holds it; a
    /// repository-relative path before.
    pub document: &'static str,
}

/// Identifiers extracted from a callback. Deliberately *not* a status: the core
/// will not trust anything read off an unauthenticated request.
#[derive(Debug, Clone)]
pub struct CallbackRef {
    pub reference_id: Uuid,
    /// May repair a charge whose `ref_extra` write was lost.
    pub ref_extra: RefExtra,
}

/// The foreign error an adapter is holding when it gives up on a rail.
///
/// A closed enum, not `Box<dyn Error>`: ADR-0011 says a foreign error is
/// wrapped with `#[source]` and never boxed, and there are exactly two an
/// adapter can be holding at that point.
///
/// Each variant's `Display` names *which stage* failed and nothing else —
/// deliberately not `#[error(transparent)]`, which would forward `source()`
/// past the library error and put it out of reach of a downcast. Rendered
/// through [`vpay_core::error::source_chain`] a timeout reads "sending the
/// request: error sending request for url (…): operation timed out", where
/// `reqwest`'s own `Display` stops at the first of those.
///
/// `Debug` is **hand-written** below: the `reqwest::Error` inside prints the
/// request URL, which can hold a payer's MSISDN or a payment token. And the
/// `From<reqwest::Error>` impl is hand-written too, for the `Display` half of
/// the same leak: it passes the error through [`http::redact_url`], so the
/// `for url (…)` reqwest's `Display` ends in names the rail's origin and
/// nothing after it (issue #147, RFC-0002 PR 4). Every adapter reaches this
/// variant through [`ProviderError::transport_from`] /
/// [`ProviderError::malformed_from`], which take `impl Into<RailFailure>` —
/// i.e. through that impl.
#[derive(thiserror::Error)]
#[non_exhaustive]
pub enum RailFailure {
    /// DNS, connect, TLS, or a deadline from [`ProviderConfig`].
    ///
    /// Build it with `RailFailure::from(error)` (or `?`), not by naming the
    /// variant: the `From` impl is where the URL is redacted.
    #[error("sending the request")]
    Http(#[source] reqwest::Error),
    /// The response body could not be read within its bound.
    #[error("reading the response")]
    Body(#[from] http::HttpBodyError),
}

/// Prints each stage's `reqwest::Error` through [`http::RedactedReqwest`] and
/// delegates the body error to [`http::HttpBodyError`]'s own redacting impl
/// (issue #147, found in review of PR #268).
///
/// [`RailFailure`] **derived** its `Debug` until this impl, so
/// [`ProviderError::Transport`]'s and [`ProviderError::Malformed`]'s `source`
/// printed `reqwest::Error`'s own `Debug` — and that prints the request URL.
/// MTN's account-holder URL carries the payer's MSISDN in its path. This
/// closes the **`Debug`** path only; the `Display` chain still ends in
/// reqwest's `for url (…)`, which is recorded as open.
/// Redacts the URL on the way in — see [`RailFailure`]'s own doc and
/// [`http::redact_url`].
impl From<reqwest::Error> for RailFailure {
    fn from(error: reqwest::Error) -> Self {
        Self::Http(http::redact_url(error))
    }
}

impl fmt::Debug for RailFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(error) => f
                .debug_tuple("RailFailure::Http")
                .field(&http::RedactedReqwest(error))
                .finish(),
            Self::Body(error) => f.debug_tuple("RailFailure::Body").field(error).finish(),
        }
    }
}

#[derive(thiserror::Error)]
pub enum ProviderError {
    /// The rail could not be reached, or could not be finished with.
    ///
    /// `context` is the adapter's own sentence — which rail, which
    /// operation, which status — and is what `Display` renders. `source` is
    /// the library error underneath, when there is one; a rail that
    /// *answered* `HTTP 500` produces no foreign error and leaves it `None`.
    #[error("transport error talking to the rail: {context}")]
    Transport {
        /// Which rail, doing what. Never a secret.
        context: String,
        /// The `reqwest`/body error this was raised from, if any.
        #[source]
        source: Option<RailFailure>,
    },
    /// The rail decided against the request.
    ///
    /// `message` is the rail's own words — the `rail_failure_text` inventory
    /// element — and is **not** in `Display` (issue #147, RFC-0002 PR 4).
    /// Rail-authored prose can quote the payer back, and `Display` is what
    /// every `ApiError`/`JobError` log line, `jobs.last_error` and the
    /// worker's `job failed: …` line render: copies the personal-data
    /// inventory does not govern. The words are kept in the columns it does
    /// (`charges.failure_raw`, `refunds.failure_raw`, `control: redact`),
    /// written by the settle paths that match this variant by name, and an
    /// operator reads them there. `code` is vpay's own closed vocabulary and
    /// stays.
    ///
    /// `context` is the **adapter's** own sentence, when it has one worth an
    /// operator's alert — which rail, which operation, which HTTP status
    /// (`mtn_momo: the rail refused our credentials (HTTP 403)`). It is in
    /// `Display`, under the same rule as [`ProviderError::Transport`]'s
    /// `context`: never rail-authored text, never a payer's identifier.
    /// Splitting it from `message` is what lets a `ProviderAccountBlocked`
    /// page still say 401 or 403 while the rail's words stay out of the log
    /// (review of issue #147's PR 4). `None` for a decline whose only
    /// description is the rail's.
    #[error("rail rejected the request: {code}{}", context.as_deref().map(|c| format!(" — {c}")).unwrap_or_default())]
    Rejected {
        code: FailureCode,
        message: String,
        context: Option<String>,
    },
    /// The rail answered something this adapter cannot act on.
    ///
    /// Same two fields, same rule, as [`ProviderError::Transport`].
    #[error("could not parse the rail's response: {context}")]
    Malformed {
        /// What could not be parsed, and by which rail. Never a secret.
        context: String,
        /// The body error this was raised from, if any. A `serde_json`
        /// failure is *not* one: the parse error's own text is already the
        /// whole diagnostic and belongs in `context`, where an operator
        /// reading a log line sees it.
        #[source]
        source: Option<RailFailure>,
    },
    /// A charge only a person can settle with the rail: the adapter
    /// understood where it stands, and asking the same question again
    /// cannot change it.
    ///
    /// Not [`ProviderError::Malformed`], whose meaning is the opposite one —
    /// an answer this adapter could not read, which a later read may well
    /// fix, so the poll ladder keeps asking quietly. This one is terminal on
    /// the rail's side and unknowable on ours: a payment the rail reports
    /// as collected for a sum that is not the charge's, or a payment the
    /// rail holds under our reference that vpay can no longer address. It
    /// is never a decline, because money may have moved, and never a
    /// success, because vpay cannot say whose money or how much. Usually the
    /// rail answered; once it is raised before any request, for a charge
    /// whose rail key material is gone and which the rail therefore cannot
    /// be asked about.
    ///
    /// The worker escalates the charge to `unresolved` on the first answer
    /// that raises this — polled hourly, alerting, never parked and never
    /// terminal — rather than at the 24-hour horizon
    /// (`vpay_worker::handlers`, `docs/flows/reconciler.md`; vaam-apps/vpay#313).
    #[error("the charge needs an operator to reconcile it with the rail: {context}")]
    NeedsReconciliation {
        /// What the rail said and why it cannot be acted on, by which rail.
        /// The adapter's own sentence: never a secret, never rail prose.
        context: String,
    },
    #[error("adapter configuration is invalid: {0}")]
    Config(String),
    /// Returned by an operation this rail does not support.
    ///
    /// Two facts, and they decide different columns. The *request* cannot
    /// proceed and never will on this rail, so the category is
    /// [`vpay_core::Category::Conflict`] — 409, and a merchant reading the
    /// envelope learns the truth. But the core is supposed to branch on
    /// [`Capabilities`] before it ever calls (ADR-0002), so reaching this
    /// arm at all means *our* check was skipped: the severity is therefore
    /// overridden to [`vpay_core::Severity::Error`] rather than the
    /// `Conflict` default of `Info`, so it shows up in a log an operator
    /// reads instead of being counted alongside merchants' typos.
    #[error("operation not supported by this rail")]
    Unsupported,
    /// Not yet built. This is NOT a mock: it never pretends to succeed.
    /// Every occurrence must appear in `docs/status.md`.
    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
}

/// Redacts [`ProviderError::Rejected`]'s rail text, leaving every other
/// variant rendered in full (RFC-0002 PR 3, issue #147).
///
/// [`ProviderError`] **derived** its `Debug` until this impl. `Rejected`'s
/// `message` is the rail's own words for a rejection — the
/// `rail_failure_text` inventory element — and rail-authored prose quotes
/// the payer back; it is the same text `PaymentIntentRow`'s impl redacts
/// and the erasure path rewrites (issue #211). This enum is wrapped by
/// `vpay_api::ApiError` and `vpay_worker::JobError`, so the whole error
/// chain's `Debug` prints the rail's words anywhere a `{err:?}` lands in a
/// tracing event or a log. `Rejected`'s `code` stays visible for the
/// `PaymentIntentRow` impl's reason: it is vpay's own closed `FailureCode`
/// vocabulary, never rail text. The `Transport`/`Malformed`/`NeedsReconciliation`
/// `context` and `Config` string are the adapter's own sentences — operator diagnostics,
/// never a payer's identifier or a live credential — and stay visible, as
/// their `Display` already renders them.
impl fmt::Debug for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport { context, source } => f
                .debug_struct("ProviderError::Transport")
                .field("context", context)
                .field("source", source)
                .finish(),
            Self::Rejected {
                code,
                message,
                context,
            } => f
                .debug_struct("ProviderError::Rejected")
                .field("code", code)
                .field("message", &Secret::new(message))
                .field("context", context)
                .finish(),
            Self::Malformed { context, source } => f
                .debug_struct("ProviderError::Malformed")
                .field("context", context)
                .field("source", source)
                .finish(),
            Self::NeedsReconciliation { context } => f
                .debug_struct("ProviderError::NeedsReconciliation")
                .field("context", context)
                .finish(),
            Self::Config(message) => f
                .debug_tuple("ProviderError::Config")
                .field(message)
                .finish(),
            Self::Unsupported => f.write_str("ProviderError::Unsupported"),
            Self::NotImplemented(what) => f
                .debug_tuple("ProviderError::NotImplemented")
                .field(what)
                .finish(),
        }
    }
}

impl vpay_core::Classify for RailFailure {
    /// Both stages are the rail's behaviour, never ours.
    ///
    /// It is only ever reached through a [`ProviderError::Transport`] or
    /// [`ProviderError::Malformed`], both of which are already
    /// [`vpay_core::Category::Rail`], so this exists to say the same thing
    /// where `cargo xtask verify-errors` can check it rather than to give a
    /// boundary a second opinion — matching
    /// [`http::HttpBodyError`]'s own impl, which classifies the inner half
    /// of `RailFailure::Body` identically.
    fn category(&self) -> vpay_core::Category {
        vpay_core::Category::Rail
    }
}

impl ProviderError {
    /// A transport failure with no foreign error behind it — a rail that
    /// answered, badly.
    ///
    /// ```
    /// use vpay_provider::ProviderError;
    ///
    /// let error = ProviderError::transport("mtn_momo: requesttopay answered HTTP 503");
    /// assert_eq!(
    ///     error.to_string(),
    ///     "transport error talking to the rail: mtn_momo: requesttopay answered HTTP 503"
    /// );
    /// assert!(
    ///     std::error::Error::source(&error).is_none(),
    ///     "a rail that answered has no library error behind it to attach"
    /// );
    /// ```
    #[must_use]
    pub fn transport(context: impl Into<String>) -> Self {
        Self::Transport {
            context: context.into(),
            source: None,
        }
    }

    /// A transport failure raised *from* a `reqwest` or body error, which
    /// stays reachable through [`std::error::Error::source`].
    ///
    /// `Display` still renders `context` alone. That is the point: the
    /// sentence stays one line an operator can read, and the leaf reaches a
    /// log through [`vpay_core::error::source_chain`] rather than by being
    /// `format!`ed into the sentence, where nothing could match on it again.
    ///
    /// ```
    /// use vpay_provider::ProviderError;
    /// use vpay_provider::http::{HttpBodyError, MAX_RAIL_BODY_BYTES};
    ///
    /// let error = ProviderError::transport_from(
    ///     "orange_money: reading the token response",
    ///     HttpBodyError::TooLarge { max: MAX_RAIL_BODY_BYTES },
    /// );
    /// assert_eq!(
    ///     error.to_string(),
    ///     "transport error talking to the rail: orange_money: reading the token response"
    /// );
    ///
    /// let stage = std::error::Error::source(&error).expect("the cause is attached");
    /// assert_eq!(stage.to_string(), "reading the response");
    /// let leaf = std::error::Error::source(stage).expect("and the leaf under it");
    /// assert_eq!(leaf.to_string(), format!("the response exceeded {MAX_RAIL_BODY_BYTES} bytes"));
    /// ```
    #[must_use]
    pub fn transport_from(context: impl Into<String>, source: impl Into<RailFailure>) -> Self {
        Self::Transport {
            context: context.into(),
            source: Some(source.into()),
        }
    }

    /// An unparseable answer, described by `context` alone.
    ///
    /// The constructor a `serde_json` failure uses: that error's own text is
    /// the whole diagnostic and belongs in `context`, not on a `source`
    /// nobody would print.
    ///
    /// ```
    /// use vpay_core::Classify as _;
    /// use vpay_provider::ProviderError;
    ///
    /// let error = ProviderError::malformed("mtn_momo: unknown status WHAT");
    /// assert_eq!(
    ///     error.to_string(),
    ///     "could not parse the rail's response: mtn_momo: unknown status WHAT"
    /// );
    /// // Not a decline: an answer we cannot read says nothing about whether
    /// // the payment happened, so it is the rail's category and the worker
    /// // resolves it by asking again.
    /// assert_eq!(error.category(), vpay_core::Category::Rail);
    /// assert_eq!(error.code(), "provider_error");
    /// ```
    #[must_use]
    pub fn malformed(context: impl Into<String>) -> Self {
        Self::Malformed {
            context: context.into(),
            source: None,
        }
    }

    /// An unparseable answer raised from a body error.
    ///
    /// The oversize-body arm of [`http::read_rail_body`]: the cap is named in
    /// `context` because it is the whole diagnostic and `Display` must carry
    /// it, and the [`http::HttpBodyError`] is attached anyway so a caller can
    /// still tell an oversize body from a truncated one.
    ///
    /// ```
    /// use vpay_provider::ProviderError;
    /// use vpay_provider::http::{HttpBodyError, MAX_RAIL_BODY_BYTES};
    ///
    /// let error = ProviderError::malformed_from(
    ///     format!("orange_money: the response exceeded {MAX_RAIL_BODY_BYTES} bytes"),
    ///     HttpBodyError::TooLarge { max: MAX_RAIL_BODY_BYTES },
    /// );
    /// assert!(error.to_string().contains(&MAX_RAIL_BODY_BYTES.to_string()));
    /// assert!(std::error::Error::source(&error).is_some());
    /// ```
    #[must_use]
    pub fn malformed_from(context: impl Into<String>, source: impl Into<RailFailure>) -> Self {
        Self::Malformed {
            context: context.into(),
            source: Some(source.into()),
        }
    }

    /// The rail refusing **this deployment's own** credentials:
    /// [`FailureCode::ProviderAccountBlocked`], with the adapter's sentence as
    /// both the stored `message` and the `Display`-visible `context`.
    ///
    /// The one constructor for that refusal, so every adapter's page carries
    /// which rail, which operation and which HTTP status — 401 and 403 mean
    /// different fixes — while no rail-authored text reaches `Display`
    /// (review of issue #147's PR 4). `context` must be the adapter's own
    /// words; a rail's body belongs in a separate `message`, built by hand.
    ///
    /// ```
    /// use vpay_provider::ProviderError;
    ///
    /// let error = ProviderError::credentials_refused("mtn_momo: the rail refused our credentials (HTTP 403)");
    /// assert_eq!(
    ///     error.to_string(),
    ///     "rail rejected the request: provider_account_blocked — \
    ///      mtn_momo: the rail refused our credentials (HTTP 403)"
    /// );
    /// ```
    #[must_use]
    pub fn credentials_refused(context: impl Into<String>) -> Self {
        let context = context.into();
        Self::Rejected {
            code: FailureCode::ProviderAccountBlocked,
            message: context.clone(),
            context: Some(context),
        }
    }

    /// An answer `serde_json` could not decode, described **without any
    /// value the rail sent**.
    ///
    /// `serde_json`'s own message quotes the offending scalar —
    /// `invalid type: string "+237670000000", expected u64` — and a rail's
    /// body is where a payer's number, a holder's name and a token live. That
    /// message used to be `format!`ed into `context` by both shipping
    /// adapters, which put it in the `Display` every `ApiError`/`JobError`
    /// log line and `jobs.last_error` render (issue #147, RFC-0002 PR 4).
    /// This keeps what an operator can act on — which answer, serde's
    /// [`serde_json::error::Category`], the line and column, and the *field
    /// name* when serde says one is missing (a name from this adapter's own
    /// wire struct, never the rail's data) — and nothing else. `vpay-notchpay`
    /// drops the serde error entirely for the same reason; this is the same
    /// rule with the position kept.
    ///
    /// ```
    /// use vpay_provider::ProviderError;
    ///
    /// #[derive(Debug, serde::Deserialize)]
    /// struct Wire {
    ///     #[allow(dead_code)]
    ///     amount: u64,
    /// }
    ///
    /// let serde_error = serde_json::from_str::<Wire>(r#"{"amount":"+237670000000"}"#)
    ///     .expect_err("a string where a number belongs");
    /// assert!(serde_error.to_string().contains("+237670000000"), "serde quotes it");
    ///
    /// let error = ProviderError::malformed_json("mtn_momo: status response", &serde_error);
    /// let text = error.to_string();
    /// assert!(!text.contains("237670000000"), "{text}");
    /// assert!(text.contains("mtn_momo: status response"), "{text}");
    /// assert!(text.contains("line 1 column"), "{text}");
    ///
    /// // A missing field is named: the name is ours, not the rail's data.
    /// let missing = serde_json::from_str::<Wire>("{}").expect_err("no amount");
    /// let text = ProviderError::malformed_json("orange_money: status", &missing).to_string();
    /// assert!(text.contains("missing field `amount`"), "{text}");
    /// ```
    #[must_use]
    pub fn malformed_json(context: impl fmt::Display, error: &serde_json::Error) -> Self {
        use serde_json::error::Category;

        let message = error.to_string();
        // `missing field `x`` names a field of the adapter's own wire struct;
        // every other message serde writes may quote the rail's value.
        let named = message
            .strip_prefix("missing field `")
            .and_then(|rest| rest.split_once('`'))
            .map(|(field, _)| field);
        let kind = match error.classify() {
            Category::Io => "an I/O error",
            Category::Syntax => "a syntax error",
            Category::Data => "a data error",
            Category::Eof => "a truncated body",
        };
        let what = named.map_or_else(
            || format!("{kind}, value withheld"),
            |field| format!("missing field `{field}`"),
        );
        Self::malformed(format!(
            "{context}: {what} at line {} column {}",
            error.line(),
            error.column()
        ))
    }

    /// An answer the adapter understood, refused, and that asking again
    /// cannot change: a person must reconcile the charge with the rail.
    ///
    /// ```
    /// use vpay_core::Classify as _;
    /// use vpay_provider::ProviderError;
    ///
    /// let error = ProviderError::needs_reconciliation(
    ///     "notchpay: complete, and amounts.total is not this charge's amount",
    /// );
    /// // The rail's category, as a `Malformed` is: never a decline, so the
    /// // merchant is told the outcome is not known yet and is not to retry.
    /// assert_eq!(error.category(), vpay_core::Category::Rail);
    /// // But its own code, and `Error` rather than `Warn`: this one does not
    /// // heal itself, and the worker escalates the charge on it at once.
    /// assert_eq!(error.code(), "charge_needs_reconciliation");
    /// assert_eq!(error.severity(), vpay_core::Severity::Error);
    /// // And the merchant never sees the adapter's sentence.
    /// assert!(!error.public_message().contains("amounts.total"));
    /// ```
    #[must_use]
    pub fn needs_reconciliation(context: impl Into<String>) -> Self {
        Self::NeedsReconciliation {
            context: context.into(),
        }
    }
}

impl vpay_core::Classify for ProviderError {
    fn category(&self) -> vpay_core::Category {
        use vpay_core::Category;
        match self {
            // The rail could not be reached or spoke gibberish. The worker's
            // poll ladder retries these (docs/flows/reconciler.md); nobody
            // else should, and a merchant re-submitting would risk a double
            // charge on a push rail (docs/flows/crash-safety.md).
            Self::Transport { .. } | Self::Malformed { .. } => Category::Rail,
            // The rail's category too, and for the same reason a merchant
            // must not re-submit: the money's fate is the rail's, and it is
            // not known here. What differs is the code, the severity and
            // what the worker does with it (the variant's own doc comment).
            Self::NeedsReconciliation { .. } => Category::Rail,
            // A rail *decision*, not a rail *failure*: the charge is
            // declined, the intent goes back to requires_payment_method with
            // `last_payment_error`, and the merchant starts a new intent.
            // Classified as Conflict (the charge's state now forbids
            // retrying it) with `Retry::NewAttempt` below.
            Self::Rejected { .. } => Category::Conflict,
            Self::Config(_) => Category::Configuration,
            // The request cannot proceed on this rail, so 409 — whose *bug*
            // it is (ours) is carried by the severity override below, not by
            // the category. See the variant's own doc comment.
            Self::Unsupported => Category::Conflict,
            Self::NotImplemented(_) => Category::NotImplemented,
        }
    }

    fn code(&self) -> &'static str {
        match self {
            Self::Transport { .. } => "provider_unavailable",
            Self::Malformed { .. } => "provider_error",
            // Beside `charge_declined` and the worker's `charge_unresolved`:
            // it names the charge's condition, not the rail's health, and an
            // operator grouping `provider_requests.error_kind` must be able to
            // tell "an answer we could not read" from "an answer we could".
            Self::NeedsReconciliation { .. } => "charge_needs_reconciliation",
            // A constant, *not* the `FailureCode`'s own string. The two
            // vocabularies overlap: `FailureCode::ProviderUnavailable`
            // renders `provider_unavailable`, which is also
            // `Category::Rail`'s default code — the one `Transport` emits
            // with a 502 and "we are retrying this". A merchant branching on
            // the envelope's `code` would then see the same token for "the
            // rail is down, we will retry" (502) and "your charge was
            // declined, start a new intent" (409). One code per outcome:
            // `charge_declined` says the outcome, and the specific
            // `FailureCode` reaches the merchant through the charge's own
            // `failure_code` field (docs/flows/failures.md) and through the
            // public message below.
            Self::Rejected { .. } => "charge_declined",
            Self::Config(_) => "misconfigured",
            Self::Unsupported => "operation_unsupported_by_rail",
            Self::NotImplemented(_) => "not_implemented",
        }
    }

    fn retry(&self) -> vpay_core::Retry {
        match self {
            // "Retry means a new PaymentIntent" (docs/flows/payment-lifecycle.md).
            Self::Rejected { .. } => vpay_core::Retry::NewAttempt,
            // Exhaustive rather than a wildcard: a new variant must state
            // its retry policy here, not inherit one silently from whatever
            // category it happened to pick.
            // `Category::Rail`'s `AfterBackoff`, kept: the worker escalates
            // before this policy is read, and anything that does read it
            // (the API's `Stripe-Should-Retry`) must say what a `Malformed`
            // says.
            Self::Transport { .. }
            | Self::Malformed { .. }
            | Self::NeedsReconciliation { .. }
            | Self::Config(_)
            | Self::Unsupported
            | Self::NotImplemented(_) => self.category().default_retry(),
        }
    }

    fn severity(&self) -> vpay_core::Severity {
        use vpay_core::Severity;
        match self {
            // A decline is a business outcome, and `Category::Conflict`
            // would log every one of them at `Info`. Most of them should be:
            // an insufficient balance is the payer's problem and a gateway
            // sees thousands a day. But the taxonomy already carries its own
            // policy (docs/flows/failures.md), and two of its codes are not
            // about the payer at all, so the severity follows the
            // `FailureCode` rather than the category.
            Self::Rejected { code, .. } => match code {
                // "**Your** partner account is blocked … Page yourself" —
                // docs/flows/failures.md. Every charge on this rail is
                // failing and no payer can fix it.
                vpay_core::FailureCode::ProviderAccountBlocked => Severity::Page,
                // The rail is down, or the adapter's mapping table has
                // drifted behind it ("`provider_error` is an alert, not a
                // resting place" — same doc). Degraded and self-healing, or
                // degraded and needing a mapping fix: `Warn` either way.
                vpay_core::FailureCode::ProviderUnavailable
                | vpay_core::FailureCode::ProviderError => Severity::Warn,
                // Everything else is about this payer or this merchant's
                // configuration, and is the caller's to act on.
                vpay_core::FailureCode::InsufficientFunds
                | vpay_core::FailureCode::PayerTimeout
                | vpay_core::FailureCode::PayerDeclined
                | vpay_core::FailureCode::InvalidPayer
                | vpay_core::FailureCode::PayerLimitReached
                | vpay_core::FailureCode::PayerAccountBlocked
                | vpay_core::FailureCode::InvalidPayee
                | vpay_core::FailureCode::PayeeAccountBlocked => Severity::Info,
            },
            // Overrides `Conflict`'s `Info`: the 409 is honest about the
            // request, but reaching this arm means the core did not check
            // `Capabilities` first, and that is ours to fix. See the
            // variant's doc comment.
            Self::Unsupported => Severity::Error,
            // Overrides `Rail`'s `Warn`, which means "degraded but
            // self-healing" — the one thing this is not. `Error`, the line
            // `vpay_worker`'s `decision` reads for `alert: true`, and the
            // severity of the 24-hour escalation it now replaces for this
            // charge. Not `Page`: nothing is lost or corrupt, it needs a
            // person today (vaam-apps/vpay#313).
            Self::NeedsReconciliation { .. } => Severity::Error,
            Self::Transport { .. }
            | Self::Malformed { .. }
            | Self::Config(_)
            | Self::NotImplemented(_) => self.category().default_severity(),
        }
    }

    fn public_message(&self) -> String {
        match self {
            // The taxonomy's meaning is public by design; the rail's raw
            // reason string is not — it is stored on the charge or refund,
            // never logged (not even via Display, since issue #147's PR 4)
            // and never sent.
            // The `FailureCode` moves here now that the envelope's `code` is
            // a constant, so a merchant still learns *why* without the two
            // vocabularies colliding on one field.
            Self::Rejected { code, .. } => format!("The payment was declined ({code})."),
            Self::Unsupported => "This rail does not support the requested operation.".to_owned(),
            // Not `Rail`'s generic "temporarily unavailable … will be
            // retried": nothing will be retried into a different answer.
            // "Another payment", not "this request": `Stripe-Should-Retry`
            // still says `true`, as for a `Malformed`, because replaying the
            // same request under its `Idempotency-Key` replays this answer
            // and charges nobody. Still no rail text and no amount.
            Self::NeedsReconciliation { .. } => "The payment's outcome could not be confirmed \
                 with the rail and is being reconciled; do not start another payment for it."
                .to_owned(),
            Self::Transport { .. }
            | Self::Malformed { .. }
            | Self::Config(_)
            | Self::NotImplemented(_) => self.category().generic_message().to_owned(),
        }
    }
}

/// Opaque per-merchant, per-rail configuration handed to the adapter.
///
/// `PartialEq`/`Eq` so a test can assert what a deployment's YAML projects
/// onto the port as one value rather than field by field — a per-field
/// comparison silently stops covering a field the moment one is added, which
/// is exactly how `connect_timeout` would have gone unasserted.
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    pub base_url: String,
    pub callback_url: String,
    pub currency: vpay_core::Currency,
    /// Non-secret, adapter-defined.
    pub settings: BTreeMap<String, String>,
    /// Decrypted immediately before use, adapter-defined.
    pub credentials: BTreeMap<String, String>,
    /// How long the TCP+TLS handshake to this rail may take.
    ///
    /// On the *config*, not on the client, because one `reqwest::Client` is
    /// shared by every adapter in the process — a per-rail deadline on the
    /// client would mean a connection pool per rail. Always
    /// [`DEFAULT_CONNECT_TIMEOUT`] for a config built from YAML; there is no
    /// knob, and `docs/reference/rails.md` says why.
    pub connect_timeout: Duration,
    /// The whole-request deadline: handshake, send, and reading the response
    /// body. [`DEFAULT_REQUEST_TIMEOUT`], on the same terms as
    /// `connect_timeout` above.
    pub request_timeout: Duration,
}

/// Hand-written so a `{:?}` of a config — or of anything that embeds one,
/// such as `vpay_api`'s `RailConfig`/`ResourceConfig` — can never print a
/// rail credential. Keys stay visible (an operator needs to see which key is
/// missing), values are replaced, exactly as `vpay_config::ProviderHost` does
/// on the way in. Pinned by `debug_output_never_contains_a_credential_value`.
impl std::fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let redacted: BTreeMap<&str, &str> = self
            .credentials
            .keys()
            .map(|key| (key.as_str(), "[redacted]"))
            .collect();
        f.debug_struct("ProviderConfig")
            .field("base_url", &self.base_url)
            .field("callback_url", &self.callback_url)
            .field("currency", &self.currency)
            .field("settings", &self.settings)
            .field("credentials", &redacted)
            .field("connect_timeout", &self.connect_timeout)
            .field("request_timeout", &self.request_timeout)
            .finish()
    }
}

/// Resolves the [`ProviderConfig`] for a charge's `(provider_code, provider_account_id)`
/// (RFC-0009 § 3).
///
/// In Phase A only [`vpay_core::DEFAULT_PROVIDER_ACCOUNT_ID`] (`default`) exists;
/// any other `provider_account_id` returns [`ProviderError::Config`] naming the
/// id, never falling back to another account.
///
/// # Errors
/// [`ProviderError::Config`] if `provider_account_id` is not configured or `code`
/// has no rail-level configuration.
pub fn resolve_account_config<'a>(
    code: &str,
    provider_account_id: &str,
    default_config: Option<&'a ProviderConfig>,
) -> Result<&'a ProviderConfig, ProviderError> {
    if provider_account_id != vpay_core::DEFAULT_PROVIDER_ACCOUNT_ID {
        return Err(ProviderError::Config(format!(
            "provider account `{provider_account_id}` on rail `{code}` is not configured"
        )));
    }
    default_config.ok_or_else(|| {
        ProviderError::Config(format!(
            "rail `{code}` has no configuration on this deployment"
        ))
    })
}

/// The handshake budget every deployment gets.
///
/// Long enough for a TLS handshake to a rail in the same region, short
/// enough that a black-holed host fails fast instead of parking a worker
/// task for a minute.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The whole-request budget every deployment gets.
///
/// Generous rather than tight on purpose: both rails' submits are
/// synchronous calls into someone else's payment stack, and a deadline that
/// fires on a rail that *did* accept the charge leaves a payer prompted for
/// a charge we recorded as a transport failure. `docs/reference/rails.md`.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Every rail implements exactly this.
///
/// `query_status` takes the whole [`ChargeRef`], not just an id: some rails
/// need the amount and their own token to answer.
///
/// # The error surface
///
/// Which [`ProviderError`] each operation may raise. The table is the
/// contract — a caller branches on it, and
/// [`Classify`](vpay_core::Classify) turns each row into one status, one
/// retry policy and one severity, at the boundary and nowhere else
/// (ADR-0011). "May" is the operative word: an adapter that never has a
/// credential to read may never raise [`ProviderError::Config`], but no
/// adapter may raise a variant this table does not give it.
///
/// | Variant | `prepare` | `submit` | `query_status` | `parse_callback` | `parse_destination` | `refund` | `account_holder_name` | `ensure_callback_endpoint` | what it means |
/// |---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|---|
/// | [`Config`](ProviderError::Config) | ✓ | ✓ | ✓ | | | ✓ | ✓ | ✓ | a credential, setting or URL this deployment did not supply, or supplied unusably. Stops the poll ladder: no retry against the rail can fix it |
/// | [`Rejected`](ProviderError::Rejected) | ✓ | ✓ | ✓ | | | ✓ | ✓ | ✓ | the rail *decided*. On `submit`/`refund` that includes a payer decline; on `prepare` it is a payment the rail would not create, or one it holds that vpay can prove was never put in front of the payer ([`PriorSubmits::None`]), which fails the charge so the payer can try again; on `query_status`, `account_holder_name` and `ensure_callback_endpoint` only the rail refusing **our** partner credentials, because none of them carries a payment to decline |
/// | [`Transport`](ProviderError::Transport) | ✓ | ✓ | ✓ | | | ✓ | ✓ | ✓ | the rail could not be reached or could not be finished with — DNS, TLS, a deadline, a 5xx, a body that failed mid-stream. The charge's fate is **unknown**, which is why the worker resolves it by asking again and a merchant must not re-submit |
/// | [`Malformed`](ProviderError::Malformed) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | the rail answered something this adapter cannot act on: an undocumented status string, a 3xx (never followed), a body past [`http::MAX_RAIL_BODY_BYTES`], or on `parse_callback` a body that names no charge of ours. Twice it is not the rail at all: on `parse_destination` it is the *merchant's* parameters, and on any call that puts a caller's value in a URL path it is that value being empty or only dots, which [`http::path_segment`] refuses before anything is sent. Same answer for the same reason — nothing was asked of anyone and nothing can be acted on. Also an unknown fate, never a decline, and one a later read **may** change, which is why it rides the ladder quietly |
/// | [`NeedsReconciliation`](ProviderError::NeedsReconciliation) | ✓ | ✓ | ✓ | | | | | | a charge only a person can settle, because asking again **cannot** change the answer: the rail reported a `complete` for a sum that is not the charge's; or it refused a `prepare` as a duplicate of a payment vpay cannot find again and an earlier submit may have prompted for ([`PriorSubmits::Some`]); or the charge has lost the rail's key material, so the rail cannot be asked at all (that one is raised before any request). Never a decline and never a success. The worker escalates the charge to `unresolved` on the first one (vaam-apps/vpay#313); only `notchpay` raises it today |
/// | [`Unsupported`](ProviderError::Unsupported) | ✓ | | | | ✓ | ✓ | ✓ | ✓ | this rail has no such API, permanently — on `prepare`, a [`SubmitSteps::One`] rail. The core is supposed to have branched on [`Capabilities`] first |
/// | [`NotImplemented`](ProviderError::NotImplemented) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | unbuilt work, and it says so rather than fabricating a success. Every token appears in `docs/status.md`, which `cargo xtask verify-status` enforces |
///
/// The two blank columns are as load-bearing as the ticks. `parse_callback`
/// and `parse_destination` are the only pure functions in the table: neither
/// opens a socket, neither reads a credential, and neither relays anything a
/// rail decided — so `Config`, `Rejected` and `Transport` are not merely
/// unused there, they would be untrue.
///
/// There is deliberately **no** `ProviderError::retryable()`: retry policy is
/// [`Classify::retry`](vpay_core::Classify::retry) and a second oracle beside
/// it is what ADR-0011 exists to prevent.
///
/// # Why `#[async_trait]`, and why the two `parse_*` methods are not async
///
/// A trait with a native `async fn` is not dyn-safe, and this port is *only*
/// ever used as `Box<dyn ProviderAdapter>` — which is what keeps
/// `if provider == "mtn_momo"` structurally impossible outside an adapter
/// crate (ADR-0002). Implementors must write `#[async_trait]` too; the cost
/// is one boxed future per rail call, against a network round trip.
///
/// `parse_callback` stays synchronous so that it *cannot* make a network
/// call: a callback is a hint, and an adapter that could fetch something
/// while "parsing" one could smuggle a status out of an unauthenticated
/// request (`docs/flows/reconciler.md`). `parse_destination` is synchronous
/// on the same terms — it reads a merchant's parameters, and an adapter that
/// could call a rail while "parsing" them would turn one refund request into
/// an unbounded number of outbound calls.
#[async_trait]
pub trait ProviderAdapter: Debug + Send + Sync {
    /// Stable code, equal to the `payment_method_types` value.
    fn code(&self) -> &'static str;

    fn capabilities(&self) -> Capabilities;

    /// Creates the payment on the rail **without** putting it in front of
    /// the payer, and returns the key material the rail issued for it — the
    /// first of a [`SubmitSteps::PrepareThenSubmit`] rail's two calls
    /// (ADR-0032).
    ///
    /// Called only on a rail that declares
    /// [`SubmitSteps::PrepareThenSubmit`], and only for a `submitting` charge
    /// that holds none of the rail's key material yet. The core records a
    /// `prepare` attempt before the call, commits the returned [`RefExtra`]
    /// on the charge after it, and calls [`submit`](ProviderAdapter::submit)
    /// only once that commit is durable — so `submit`'s `charge.ref_extra`
    /// always carries what this returned.
    ///
    /// Idempotent on `charge.reference_id` in the sense `submit` is: a
    /// second `prepare` of a reference the rail already holds must not
    /// create a second payment. What it returns instead depends on `prior`
    /// (see [`PriorSubmits`]).
    ///
    /// # Errors
    ///
    /// The default is [`ProviderError::Unsupported`]: a [`SubmitSteps::One`]
    /// rail creates and prompts in one call, which is a permanent answer and
    /// not unbuilt work, and the core never calls it there.
    ///
    /// An implementation raises [`ProviderError::Config`] for a credential,
    /// setting or payer this deployment did not supply, **before** any
    /// request; [`ProviderError::Rejected`] when the rail refused to create
    /// the payment or refused our credentials — or when it holds a payment
    /// under this reference that vpay can prove no `submit` ever prompted
    /// ([`PriorSubmits::None`]), which fails the charge so the payer can try
    /// again on a new one; [`ProviderError::NeedsReconciliation`] for the
    /// same answer with [`PriorSubmits::Some`], where an earlier build's
    /// one-call submit may have prompted; [`ProviderError::Transport`] and
    /// [`ProviderError::Malformed`] as for `submit`. Nothing is ever sent to
    /// the payer by this call, so none of them means money moved.
    async fn prepare(
        &self,
        _charge: &ChargeRef,
        _config: &ProviderConfig,
        _prior: PriorSubmits,
    ) -> Result<RefExtra, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// Asks the rail to take a payment.
    ///
    /// Idempotent on `charge.reference_id`. A duplicate submission MUST be
    /// reported as [`Submitted`], never as an error — that is what makes
    /// same-reference retry safe after a crash.
    ///
    /// On a [`SubmitSteps::PrepareThenSubmit`] rail this is the second call,
    /// the one that prompts the payer, and `charge.ref_extra` carries what
    /// [`prepare`](ProviderAdapter::prepare) returned: the core commits that
    /// before it calls this (ADR-0032).
    ///
    /// # Errors
    ///
    /// [`ProviderError::Config`] for a credential or URL this deployment did
    /// not supply; [`ProviderError::Rejected`] when the rail declined the
    /// charge or refused our partner credentials;
    /// [`ProviderError::Transport`] when the rail could not be reached or
    /// finished with; [`ProviderError::Malformed`] for an answer the adapter
    /// cannot act on; [`ProviderError::NotImplemented`] if the rail is
    /// unbuilt. Never [`ProviderError::Unsupported`] — a rail that cannot
    /// take a payment is not a rail. See the trait's error-surface table.
    ///
    /// The last two of those leave the charge's fate **unknown**, and that is
    /// the distinction the whole port is arranged around: only
    /// `Rejected` says the money did not move.
    async fn submit(
        &self,
        charge: &ChargeRef,
        config: &ProviderConfig,
    ) -> Result<Submitted, ProviderError>;

    /// The authoritative read, and the only thing that moves money.
    ///
    /// Must remain callable indefinitely, long after any prompt expired.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Config`] for a missing credential — or, on a rail
    /// that needs key material from `submit`, a `ref_extra` that no longer
    /// carries it, which is a case for a human and not for the poll ladder;
    /// [`ProviderError::Rejected`] **only** when the rail refuses our own
    /// credentials; [`ProviderError::Transport`] and
    /// [`ProviderError::Malformed`] as for [`submit`](ProviderAdapter::submit);
    /// [`ProviderError::NotImplemented`] if the rail is unbuilt.
    ///
    /// A rail that has no record of the charge is **not** an error:
    /// [`ChargeStatus::NotFound`] is the answer, because a push rail can say
    /// that about a charge it is about to accept. Neither is a decline —
    /// that is [`ChargeStatus::Failed`].
    async fn query_status(
        &self,
        charge: &ChargeRef,
        config: &ProviderConfig,
    ) -> Result<ChargeStatus, ProviderError>;

    /// Extracts identifiers from a callback body. Returning a status here is
    /// a design error.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Malformed`], and in practice nothing else: this
    /// touches no network, holds no credential and reads no configuration,
    /// so there is no transport to fail and no decision to relay. A body that
    /// is not parseable, or that names no charge this deployment could have
    /// generated, must be refused rather than attributed to something.
    fn parse_callback(&self, body: &[u8]) -> Result<CallbackRef, ProviderError>;

    /// Whether this callback is the rail's own (RFC-0014 § 2).
    ///
    /// Called by `vpay_api::provider_callback` **after**
    /// [`parse_callback`](ProviderAdapter::parse_callback) and after the
    /// charge is found: the charge is how a per-payment token is found
    /// (Orange's `notif_token`), and under RFC-0009 the secret belongs to the
    /// charge's account, so neither is known before parsing. `parse_callback`
    /// stays exactly what its contract says — no network, no credential, no
    /// configuration.
    ///
    /// The verdict decides one thing: whether the route pulls the poll
    /// forward. **It never decides a status**, and nothing it returns reaches
    /// the charge row; the authenticated
    /// [`query_status`](ProviderAdapter::query_status) is still the only
    /// thing that moves money (module docs of [`callback`]).
    ///
    /// The default answers [`CallbackVerdict::NotChecked`], which is the
    /// truth for a rail that signs nothing (MTN) and for one whose check is
    /// not built; such an adapter declares [`CallbackCheck::None`]. An adapter
    /// that overrides this declares the check it makes, and compares a MAC
    /// with [`callback::hmac_sha256_hex_matches`], never its own `==`.
    ///
    /// **An adapter that declares a check and keeps this default fails
    /// closed.** The route treats `NotChecked` from a rail whose
    /// [`Capabilities::callback_check`] is not [`CallbackCheck::None`] as
    /// [`CallbackVerdict::Unavailable`] and logs an `error`: boot would have
    /// demanded the rail's secret and accepted it, and without that rule
    /// every forged callback would then pull a poll forward. _(Added
    /// 2026-10-23, from the RFC-0014 security review.)_
    ///
    /// Infallible by type: a check that could not complete is
    /// [`CallbackVerdict::Unavailable`], not an error, because the route's
    /// answer to the rail is `202` whatever the verdict (RFC-0014 § 3).
    async fn verify_callback(
        &self,
        _request: &CallbackRequest<'_>,
        _charge: &ChargeRef,
        _config: &ProviderConfig,
    ) -> CallbackVerdict {
        CallbackVerdict::NotChecked
    }

    /// Turns this rail's own `destination[<rail_code>][…]` sub-map into a
    /// [`RefundTarget`].
    ///
    /// The symmetry with [`parse_callback`](ProviderAdapter::parse_callback)
    /// is the whole point. There, an adapter turns *its* wire shape into a
    /// port type and the core never learns the rail's field names; here the
    /// values travel the other way — merchant → core → adapter — and the
    /// same rule applies. That is what makes a future non-mobile-money
    /// upstream a zero-core-change addition rather than a core that has
    /// learned a second set of wire keys. RFC-0003 open question 4, decided
    /// 2026-09-15.
    ///
    /// # What `raw` is, and what the core has already done to it
    ///
    /// `raw` is the **rail-scoped inner map**: the value of
    /// `destination[<rail_code>]`, with the rail code already stripped. That
    /// outer key is vpay's own envelope — it is a [`code`](ProviderAdapter::code),
    /// which is core knowledge by definition, and it is spelled the same way
    /// on the confirm path's `payment_method_data[<code>]` — so a
    /// `destination` naming no rail, or naming one as something that is not
    /// an object, is the core's refusal and never reaches here. Everything
    /// *inside* is the rail's, and an implementation of this method is the
    /// only code in the workspace entitled to know those names.
    ///
    /// The core has also already checked
    /// [`Capabilities::refund_destination`], so this is called on a
    /// [`Required`](RefundDestination::Required) rail and not on an
    /// [`Origin`](RefundDestination::Origin) one (ADR-0002: the capability,
    /// never the code).
    ///
    /// Synchronous for `parse_callback`'s reason: parsing caller-supplied
    /// values must not be able to reach the network.
    ///
    /// # What an [`Origin`](RefundDestination::Origin) rail answers, and why
    /// there is a default at all
    ///
    /// [`ProviderError::Unsupported`], by taking this default and writing
    /// nothing — exactly as such a rail already does for
    /// [`refund`](ProviderAdapter::refund) and
    /// [`account_holder_name`](ProviderAdapter::account_holder_name), and for
    /// their reason: "this rail has no such API, permanently", a fact the
    /// core branched on before it could call. A rail that returns money to
    /// the instrument that paid has no destination to parse at all, so there
    /// is no body it could honestly be made to write.
    ///
    /// `parse_callback` has no default because every rail has a callback
    /// shape: leaving it abstract costs an adapter nothing it did not already
    /// owe. A destination shape is conditional on a capability, so a required
    /// method here would make every `Origin` rail hand-write the same
    /// `Err(ProviderError::Unsupported)` — and give it the opportunity to
    /// write `Ok` of an invented payee instead, which is the failure this
    /// default removes rather than documents.
    ///
    /// A `Required` rail that takes the default is a bug in *that adapter*
    /// and not a fact about the rail. `a_required_rail_parses_its_own_destination`
    /// in `backends/tests/conformance` is what refuses it, on the adapter's
    /// own declaration rather than on a table in the test.
    ///
    /// # Errors
    ///
    /// [`ProviderError::Malformed`] for a sub-map missing this rail's key, or
    /// carrying it as something unusable — an empty map included. It is never
    /// an `Ok` with no payee: a refund that reached the rail with a silently
    /// dropped destination is money sent somewhere nobody nominated.
    ///
    /// In practice nothing else, on `parse_callback`'s reasoning: this
    /// touches no network, holds no credential and reads no configuration, so
    /// there is no transport to fail and no rail decision to relay.
    /// [`ProviderError::Unsupported`] is the default above, and
    /// [`ProviderError::NotImplemented`] is open to a `Required` rail whose
    /// parser is unbuilt on every other method's terms — no adapter in this
    /// workspace raises one.
    ///
    /// **The error must not carry the number.** A destination is a third
    /// party's phone number, a parse failure is the exact moment an adapter
    /// is tempted to echo its input back, and `ProviderError`'s `context` is
    /// rendered into every log line this error reaches. Name the key that was
    /// wrong, never the value that was in it — [`RefundTarget`]'s redacting
    /// [`Debug`] is undone by one `{input}` in a format string.
    ///
    /// # The caller must translate this error, not forward it
    ///
    /// Added on review, 2026-09-15, because the trap is one a handler author
    /// will not see: `Malformed` is the only honest *variant* available here
    /// (RFC-0003 open question 5 left inventing one to the first adapter that
    /// makes a real transfer), but its **classification** is written for a
    /// rail that answered gibberish, and this is the one call site where no
    /// rail answered anything. Forwarded to `vpay_api` unchanged it becomes,
    /// via [`Classify`](vpay_core::Classify):
    ///
    /// * [`Category::Rail`](vpay_core::Category::Rail) — HTTP **502**, for a
    ///   merchant's typo in their own request parameters;
    /// * the envelope message
    ///   `"The payment rail is temporarily unavailable. The charge will be
    ///   retried."` — `public_message` is the category's canned sentence for
    ///   this variant, so the parameter name an adapter carefully put in
    ///   `context` reaches the operator's log and **never the integrator**;
    /// * [`Retry::AfterBackoff`](vpay_core::Retry::AfterBackoff) — an SDK
    ///   honouring it retries a request that can never succeed;
    /// * `Severity::Warn` and the code `provider_error`, so a merchant's
    ///   mistake is counted against the rail's error budget.
    ///
    /// So the `POST /v1/refunds` handler RFC-0003 § 2 owes must map this to
    /// `ApiError::invalid_param("destination", …)` — a 400 naming the
    /// parameter, which is exactly what the confirm path's `payer_instrument`
    /// already answers for `payment_method_data`. `a_malformed_destination_is_classified_as_a_rail_fault`
    /// pins the classification above so this note cannot quietly stop being
    /// true.
    fn parse_destination(
        &self,
        _raw: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<RefundTarget, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// Returns part or all of a settled charge.
    ///
    /// Only called when [`Capabilities::supports_refunds`] is true.
    ///
    /// # `destination`, and the invariant the core owes
    ///
    /// `destination` is `Some` **exactly when** this rail declares
    /// [`RefundDestination::Required`]. The core has already refused the two
    /// combinations that do not reach here — a `Required` rail with no payee,
    /// and an [`Origin`](RefundDestination::Origin) rail sent one — on the
    /// capability value alone and never on a rail code (ADR-0002, RFC-0003
    /// § 1). An adapter is entitled to that and does not re-check it.
    ///
    /// What an adapter should do if the invariant is ever *broken* — a
    /// `Required` rail handed `None` — **is
    /// [`ProviderError::Config`]**, settled on 2026-09-15 by
    /// `vpay_adapter_mtn_momo`'s `refund`, the first adapter in this
    /// workspace to make a real transfer call (RFC-0003 § 5, open question
    /// 6). Not [`ProviderError::Rejected`], which blames a rail that was
    /// never asked; not [`ProviderError::Malformed`], which is about an
    /// answer and there is no answer; not [`ProviderError::Unsupported`] or
    /// [`ProviderError::NotImplemented`], which on a rail that refunds are
    /// both lies. `Config` is not a perfect fit — no *configuration* is
    /// wrong — and it is the closest true sentence the enum offers; what
    /// actually matters is its classification, which stops the poll ladder,
    /// pages, and never reaches a payer as a decline.
    ///
    /// _(This paragraph said the question was "deliberately not settled here"
    /// and named itself as what must be replaced when an adapter decided.
    /// That adapter landed on 2026-09-15 and this replacement was written on
    /// review the same day.)_
    ///
    /// The type does not enforce it because it cannot: one trait serves both
    /// kinds of rail, so the parameter is an `Option` and the guarantee is the
    /// caller's.
    ///
    /// # What `charge.ref_extra` carries here, since 2026-10-17
    ///
    /// Not the key material a `submit` captured. The core
    /// (`vpay_api::v1::refunds`, RFC-0010 § 7) builds a refund's
    /// [`ChargeRef`] with `ref_extra` holding **one** entry — the charge's
    /// recorded rail transaction id, the `provider_txn_id` of its
    /// [`ChargeStatus::Succeeded`], under the key `provider_txn_id`, spelled
    /// once as `vpay_api::v1::refunds::REFUND_PROVIDER_TXN_ID_KEY` — or
    /// nothing at all when the charge recorded none. A `Required` rail
    /// addresses a payee and ignores it; both shipping adapters do, and a
    /// `Required` adapter that reads it is a bug in that adapter. An
    /// [`Origin`](RefundDestination::Origin) rail returns money by naming
    /// the payment to the rail, so it reads it, and when the key is
    /// **missing** it answers [`ProviderError::Config`] on the reasoning of
    /// the paragraph above: a settled charge whose rail id was never
    /// recorded is a case for a human, never an invented id and never a
    /// decline.
    ///
    /// _(Until 2026-10-17 `ref_extra` was empty on every refund, "because a
    /// refund carries no key material from a submit" — true of every refund
    /// the two shipping rails make, and the reason no `Origin` rail could
    /// have been written against this port as it stood.)_
    ///
    /// # An `Ok` is an *acceptance*. It is not a settlement
    ///
    /// **Read this before writing anything that turns a `Refunded` into a
    /// stored status.** [`Refunded`] has no status field and this trait has
    /// no refund status read — there is no `query_refund_status` to pair with
    /// [`query_status`](ProviderAdapter::query_status). So the strongest
    /// thing an adapter can mean by `Ok` is *the rail took the instruction*,
    /// and on the one rail that implements this it is literally so: MTN's
    /// Disbursements `transfer` answers `202 ACCEPTED` with an empty body and
    /// its outcome is read back from
    /// `GET /disbursement/v1_0/transfer/{referenceId}`, a call vpay does not
    /// make.
    ///
    /// A caller that writes `refunds.status = 'succeeded'` on an `Ok` is
    /// therefore telling a merchant money moved on the strength of a response
    /// that did not say so. `pending` is what an `Ok` supports. RFC-0003 open
    /// question 8 carries this, and it stays open because closing it needs a
    /// refund poll ladder that does not exist — which is work, not a doc
    /// comment.
    ///
    /// **The caller exists now and honours this.** `vpay_api::v1::refunds`
    /// calls `refund` since 2026-09-16 (RFC-0003 § 2) and leaves the row
    /// `pending` on an `Ok`; its step-7 doc is the long version of the
    /// paragraph above, and the integration case
    /// `a_refund_is_created_pending_and_the_rail_is_instructed` is what fails
    /// if that changes.
    ///
    /// _(Added on review 2026-09-15, this read "nothing calls `refund` today,
    /// so this is a trap set for the `POST /v1/refunds` handler and not a
    /// live defect". The handler landed the next day and the sentence was
    /// never re-read. It is kept here because the trap is the reason the
    /// paragraph is worded as strongly as it is.)_
    ///
    /// # Errors
    ///
    /// The default is [`ProviderError::Unsupported`], not
    /// [`ProviderError::NotImplemented`]: a rail with no refund API is a
    /// *permanent* answer the core can branch on via
    /// [`Capabilities::supports_refunds`], not unbuilt work. An adapter whose
    /// rail *does* refund but which has not written it must override this
    /// with its own [`ProviderError::NotImplemented`] token, so
    /// `verify-status` can see it and `docs/status.md` must list it.
    ///
    /// An implemented refund raises the same set as
    /// [`submit`](ProviderAdapter::submit).
    async fn refund(
        &self,
        _charge: &ChargeRef,
        _amount: Money,
        _destination: Option<&RefundTarget>,
        _config: &ProviderConfig,
    ) -> Result<Refunded, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// The registered account holder's name for `msisdn`, when the rail
    /// exposes one.
    ///
    /// Only called when [`Capabilities::supports_account_holder_lookup`] is
    /// true. Touches no charge and writes nothing: it is a *stateless* read
    /// of the rail, and `docs/flows/account-holder-lookup.md` is the policy
    /// around it — name only, never persisted, never logged.
    ///
    /// # The three answers, and why the middle one is the sharp one
    ///
    /// * `Ok(Some(holder))` — the rail knows this number and named its
    ///   holder.
    /// * `Ok(None)` — **the rail has no record**, and nothing else. It is
    ///   not "we could not ask", not "the rail was down" and not "we have no
    ///   credential": every one of those is an `Err`, classified through
    ///   ADR-0011 so the boundary answers 502/500 rather than a 200 a caller
    ///   would read as "no such holder".
    /// * `Err(..)` — see the table below.
    ///
    /// The distinction is the whole point of the method. The caller this
    /// exists for (issue #47) refuses a nominated refund destination whose
    /// name it cannot match, and it must be able to tell a number that is
    /// not registered from a lookup that never happened — the first is the
    /// payer's problem and the second is ours.
    ///
    /// # Errors
    ///
    /// The default is [`ProviderError::Unsupported`], on exactly
    /// [`refund`](ProviderAdapter::refund)'s terms: a rail with no
    /// account-holder API is a *permanent* answer the core branches on via
    /// the capability, not unbuilt work. An adapter whose rail *does* expose
    /// one but which has not written it must override this with its own
    /// [`ProviderError::NotImplemented`] token, so `verify-status` can see
    /// it and `docs/status.md` must list it.
    ///
    /// An implemented lookup raises [`ProviderError::Config`] for a
    /// credential this deployment did not supply,
    /// [`ProviderError::Rejected`] when the rail refuses **our** partner
    /// credentials, [`ProviderError::Transport`] when the rail could not be
    /// reached or finished with, and [`ProviderError::Malformed`] for an
    /// answer it cannot act on — including a body past
    /// [`http::MAX_RAIL_BODY_BYTES`] — or for an `msisdn` that is empty or
    /// only dots, which [`http::path_segment`] refuses before any request.
    /// Never a decline: there is no payment here to decline.
    async fn account_holder_name(
        &self,
        _msisdn: &str,
        _config: &ProviderConfig,
    ) -> Result<Option<AccountHolder>, ProviderError> {
        Err(ProviderError::Unsupported)
    }

    /// What a payer must fill in before this rail can be confirmed against —
    /// the whole payer-facing "rail spec" (`vpay_api::model::RailSpec`) and
    /// the whole confirm-time validation, both driven off this one
    /// declaration so the two cannot drift apart.
    ///
    /// The default is the empty slice, so every existing adapter keeps
    /// compiling without an override — and the empty slice is also the
    /// *correct* answer for a redirect rail: `orange_money` authenticates
    /// the payer on its own hosted page and vpay never collects an
    /// instrument for it, so it declares no fields rather than overriding
    /// this to return `&[]` explicitly.
    ///
    /// `&'static [PayerField]` rather than `Vec<PayerField>`: every
    /// implementor declares this as a `const`, because a payer field is a
    /// fact about the rail's *product* and never about one deployment's
    /// configuration — [`PayerFieldKind::Phone`]'s `region` doc says why a
    /// value here must never be read out of `ProviderConfig`.
    fn payer_fields(&self) -> &'static [PayerField] {
        &[]
    }

    /// What this rail's status-read key lets someone other than vpay do on
    /// the merchant's account, when the rail was admitted on ADR-0031's
    /// second limb — a key the provider itself calls public.
    ///
    /// `None` is the default and the right answer for every rail whose read
    /// is authenticated by a secret, which is every rail but one today. An
    /// adapter on the second limb **must** override it: ADR-0031 condition 4
    /// makes the declaration part of the admission, and an adapter that
    /// accepted the exposure without declaring it would be way B done
    /// silently.
    ///
    /// Synchronous and configuration-free: it is a fact about the provider's
    /// product, like [`Capabilities`], and the boot warning that reads it
    /// must not be able to reach the network.
    fn accepted_exposure(&self) -> Option<AcceptedExposure> {
        None
    }

    /// What the `ensure_callbacks` pass does on this rail's account when the
    /// deployment's `providers[].callbacks.register` is unset (RFC-0013 § 2,
    /// amended 2026-10-23).
    ///
    /// [`CallbackRegistrationDefault::Ensure`] is the default and RFC-0013's
    /// own. An adapter overrides it with `Off` when the rail's endpoint API
    /// is known not to produce a working endpoint, so that vpay writes to a
    /// merchant's account only when an operator asked it to. Read only for a
    /// [`CallbackUrlMode::Registered`] rail: the pass never asks a
    /// `PerRequest` one, whatever this says.
    ///
    /// Synchronous and configuration-free, on
    /// [`accepted_exposure`](ProviderAdapter::accepted_exposure)'s terms: a
    /// fact about the provider's product, read once at boot.
    fn default_callback_registration(&self) -> CallbackRegistrationDefault {
        CallbackRegistrationDefault::Ensure
    }

    /// Makes sure this rail account has one callback endpoint vpay created,
    /// at [`ProviderConfig::callback_url`], subscribed to the rail's charge
    /// events (RFC-0013 §§ 1–3).
    ///
    /// Called only when [`Capabilities::callback_url_mode`] is
    /// [`CallbackUrlMode::Registered`], by the worker's `ensure_callbacks`
    /// job and by `vpay-server callbacks ensure`, under one transaction-scoped
    /// advisory lock so two passes never both create. The adapter knows the
    /// wire; the core knows when, under which lock, and with which marker.
    ///
    /// The rules every implementation keeps:
    ///
    /// * **List before create**, every page. A provider that does not refuse a
    ///   duplicate URL would otherwise gain an endpoint at every worker start.
    /// * **Never modify or delete an endpoint without
    ///   [`EndpointCheck::marker`].** One at vpay's URL without it is
    ///   [`EndpointState::Foreign`], and nothing is created beside it.
    /// * **At most one create per call, and never a retry of it.** On a rail
    ///   with no idempotency key, a create whose answer was lost is found by
    ///   the next pass's list, by its marker.
    /// * **Nothing when [`EndpointCheck::write`] is false.**
    ///
    /// # Errors
    ///
    /// The default is [`ProviderError::Unsupported`], on
    /// [`refund`](ProviderAdapter::refund)'s terms: a
    /// [`CallbackUrlMode::PerRequest`] rail has nothing to register, which is
    /// a permanent answer and not unbuilt work. An adapter that declares
    /// [`CallbackUrlMode::Registered`] and has not written this must override
    /// it with its own [`ProviderError::NotImplemented`] token, which
    /// `docs/status.md` then lists.
    ///
    /// An implementation raises [`ProviderError::Config`] for a credential
    /// or URL this deployment did not supply, or that the rail refused as a
    /// callback URL; [`ProviderError::Rejected`] only when the rail refuses
    /// **our** credentials; [`ProviderError::Transport`] when it could not be
    /// reached or finished with; and [`ProviderError::Malformed`] for an
    /// answer it cannot act on. None of them is a statement about a charge.
    async fn ensure_callback_endpoint(
        &self,
        _check: &EndpointCheck<'_>,
        _config: &ProviderConfig,
    ) -> Result<EndpointReport, ProviderError> {
        Err(ProviderError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use vpay_core::{Category, Classify as _, Retry, Severity};

    use super::*;

    /// Every code in the taxonomy, so the severity table below cannot pass
    /// by only exercising the rows someone remembered. `docs/flows/failures.md`
    /// is the list; adding a code there means adding it here.
    const EVERY_FAILURE_CODE: [FailureCode; 11] = [
        FailureCode::InsufficientFunds,
        FailureCode::PayerTimeout,
        FailureCode::PayerDeclined,
        FailureCode::InvalidPayer,
        FailureCode::PayerLimitReached,
        FailureCode::PayerAccountBlocked,
        FailureCode::InvalidPayee,
        FailureCode::PayeeAccountBlocked,
        FailureCode::ProviderAccountBlocked,
        FailureCode::ProviderUnavailable,
        FailureCode::ProviderError,
    ];

    fn rejected(code: FailureCode) -> ProviderError {
        ProviderError::Rejected {
            context: None,
            code,
            message: "the rail's own words".to_owned(),
        }
    }

    /// The collision this constant exists to prevent: `FailureCode`'s
    /// strings and `Category`'s default codes are two vocabularies that
    /// overlap, and the envelope's `code` field can only carry one meaning.
    #[test]
    fn a_decline_has_one_code_of_its_own_and_never_borrows_the_rails() {
        for code in EVERY_FAILURE_CODE {
            assert_eq!(rejected(code).code(), "charge_declined", "{code}");
        }
        // Same `code` string, wildly different meaning: 502 "we are
        // retrying" vs. 409 "start a new intent". They must not collide.
        assert_eq!(
            ProviderError::transport("timeout".to_owned()).code(),
            "provider_unavailable"
        );
        assert_eq!(
            ProviderError::malformed("not json".to_owned()).code(),
            "provider_error"
        );
        assert_eq!(
            FailureCode::ProviderUnavailable.as_str(),
            "provider_unavailable",
            "if this ever stops overlapping, the constant above is still right but this test's premise changed"
        );
    }

    #[test]
    fn a_decline_names_the_failure_code_in_the_message_a_merchant_sees() {
        assert_eq!(
            rejected(FailureCode::InsufficientFunds).public_message(),
            "The payment was declined (insufficient_funds)."
        );
        // The rail's own reason string crosses into neither half: not the
        // merchant's, and — since issue #147's PR 4 — not `Display` either,
        // which is what reaches a log line. It lives in `failure_raw`.
        let e = rejected(FailureCode::PayerDeclined);
        assert!(!e.to_string().contains("the rail's own words"));
        assert!(e.to_string().contains("payer_declined"));
        assert!(!e.public_message().contains("the rail's own words"));
    }

    /// `Conflict` defaults to `Info`, which is right for a payer's declined
    /// charge and wrong for a blocked partner account. The taxonomy already
    /// carries that policy (`docs/flows/failures.md`); this asserts the
    /// severity follows it rather than the category.
    #[test]
    fn a_declines_severity_follows_the_failure_codes_own_policy() {
        assert_eq!(Category::Conflict.default_severity(), Severity::Info);

        // "Page yourself" — every charge on the rail is failing.
        assert_eq!(
            rejected(FailureCode::ProviderAccountBlocked).severity(),
            Severity::Page
        );
        // Degraded, or an adapter mapping that has drifted: warn.
        assert_eq!(
            rejected(FailureCode::ProviderUnavailable).severity(),
            Severity::Warn
        );
        assert_eq!(
            rejected(FailureCode::ProviderError).severity(),
            Severity::Warn
        );
        // Everything else is the payer's or the merchant's, and a gateway
        // sees thousands a day.
        for code in EVERY_FAILURE_CODE {
            let expected = match code {
                FailureCode::ProviderAccountBlocked => Severity::Page,
                FailureCode::ProviderUnavailable | FailureCode::ProviderError => Severity::Warn,
                _ => Severity::Info,
            };
            assert_eq!(rejected(code).severity(), expected, "{code}");
        }
    }

    #[test]
    fn a_decline_is_a_conflict_the_caller_must_start_over_from() {
        for code in EVERY_FAILURE_CODE {
            let e = rejected(code);
            assert_eq!(e.category(), Category::Conflict, "{code}");
            assert_eq!(e.retry(), Retry::NewAttempt, "{code}");
        }
    }

    /// 409 for the merchant, `Error` for us: the request genuinely cannot
    /// proceed, *and* the core skipped the capability check it is supposed
    /// to branch on (ADR-0002). Logging it at `Conflict`'s default `Info`
    /// would bury our own bug among merchants' typos.
    #[test]
    fn an_unsupported_operation_answers_409_but_is_logged_as_our_bug() {
        let e = ProviderError::Unsupported;
        assert_eq!(e.category(), Category::Conflict);
        assert_eq!(e.category().http_status(), 409);
        assert_eq!(Category::Conflict.default_severity(), Severity::Info);
        assert_eq!(e.severity(), Severity::Error);
        assert_eq!(e.retry(), Retry::Never);
    }

    #[test]
    fn partial_refunds_imply_refunds() {
        let bad = Capabilities {
            flow: ProviderFlow::Push,
            supports_refunds: false,
            supports_partial_refunds: true,
            delivers_callbacks: true,
            requires_ip_allowlist: false,
            supports_account_holder_lookup: false,
            refund_destination: RefundDestination::Required,
            callback_url_mode: CallbackUrlMode::PerRequest,
            submit_steps: SubmitSteps::One,
            callback_check: CallbackCheck::None,
            method_types: vpay_core::routing::MethodTypes::of(&vpay_core::routing::MethodType::ALL),
        };
        assert!(!bad.is_coherent());
    }

    /// RFC-0013 § 8: a rail that registers its callback URL must deliver
    /// callbacks, and a per-request rail is coherent either way.
    #[test]
    fn a_registered_callback_url_requires_a_rail_that_delivers_callbacks() {
        let base = Capabilities {
            flow: ProviderFlow::Push,
            supports_refunds: false,
            supports_partial_refunds: false,
            delivers_callbacks: true,
            requires_ip_allowlist: false,
            supports_account_holder_lookup: false,
            refund_destination: RefundDestination::Origin,
            callback_url_mode: CallbackUrlMode::Registered,
            submit_steps: SubmitSteps::One,
            callback_check: CallbackCheck::None,
            method_types: vpay_core::routing::MethodTypes::of(&vpay_core::routing::MethodType::ALL),
        };
        assert!(base.callbacks_are_coherent());
        let silent = Capabilities {
            delivers_callbacks: false,
            ..base
        };
        assert!(!silent.callbacks_are_coherent());
        for delivers_callbacks in [false, true] {
            let per_request = Capabilities {
                delivers_callbacks,
                callback_url_mode: CallbackUrlMode::PerRequest,
                submit_steps: SubmitSteps::One,
                callback_check: CallbackCheck::None,
                method_types: vpay_core::routing::MethodTypes::of(
                    &vpay_core::routing::MethodType::ALL,
                ),
                ..base
            };
            assert!(per_request.callbacks_are_coherent());
        }
        // The two rules are independent: neither method answers for the other.
        assert!(silent.is_coherent());
    }

    #[test]
    fn a_callback_url_mode_spells_itself_in_snake_case() {
        assert_eq!(
            serde_json::to_value(CallbackUrlMode::PerRequest).expect("serialises"),
            serde_json::json!("per_request")
        );
        assert_eq!(
            serde_json::to_value(CallbackUrlMode::Registered).expect("serialises"),
            serde_json::json!("registered")
        );
    }

    /// ADR-0032's capability, spelled as `verify-serde` requires.
    #[test]
    fn a_submit_steps_spells_itself_in_snake_case() {
        assert_eq!(
            serde_json::to_value(SubmitSteps::One).expect("serialises"),
            serde_json::json!("one")
        );
        assert_eq!(
            serde_json::to_value(SubmitSteps::PrepareThenSubmit).expect("serialises"),
            serde_json::json!("prepare_then_submit")
        );
    }

    /// Pins the decision recorded on [`Capabilities::is_coherent`]: no
    /// coherence rule pairs with `refund_destination`, in either direction.
    ///
    /// This is not a tautology dressed as a test. It is the assertion that
    /// fails the moment somebody adds such a rule, and the place they will
    /// read *why* they must not add a Rust-only one: this field has no column
    /// in `providers` and no CHECK to mirror it, unlike
    /// `partial_refunds_imply_refunds` above. Reversing the decision means
    /// adding the column and the migration first — and then this test is
    /// deleted rather than weakened.
    ///
    /// The second row below — `Required` with `supports_refunds: false` — was
    /// `orange_money`'s live declaration until 2026-09-15, when RFC-0003 § 5
    /// flipped that flag to `true`. It is the pair the obvious rule would
    /// have refused, and this case still covers it because the matrix is
    /// exhaustive over both fields rather than over what any rail ships.
    #[test]
    fn a_refund_destination_is_inert_to_coherence() {
        let base = Capabilities {
            flow: ProviderFlow::Push,
            supports_refunds: false,
            supports_partial_refunds: false,
            delivers_callbacks: true,
            requires_ip_allowlist: false,
            supports_account_holder_lookup: false,
            refund_destination: RefundDestination::Origin,
            callback_url_mode: CallbackUrlMode::PerRequest,
            submit_steps: SubmitSteps::One,
            callback_check: CallbackCheck::None,
            method_types: vpay_core::routing::MethodTypes::of(&vpay_core::routing::MethodType::ALL),
        };

        for supports_refunds in [false, true] {
            for destination in [RefundDestination::Origin, RefundDestination::Required] {
                let capabilities = Capabilities {
                    supports_refunds,
                    refund_destination: destination,
                    ..base
                };
                assert!(
                    capabilities.is_coherent(),
                    "no refund destination makes a rail incoherent on its own: {capabilities:?}"
                );
            }
        }
    }

    /// The wire spelling is `snake_case`, like every other vpay-owned type —
    /// `verify-serde` checks the *attribute* is present, and this checks it
    /// produces the tokens the RFC's wire shape is written in.
    #[test]
    fn a_refund_destination_spells_itself_in_snake_case() {
        assert_eq!(
            serde_json::to_string(&RefundDestination::Origin).expect("serialises"),
            r#""origin""#
        );
        assert_eq!(
            serde_json::to_string(&RefundDestination::Required).expect("serialises"),
            r#""required""#
        );
        assert_eq!(
            serde_json::from_str::<RefundDestination>(r#""required""#).expect("deserialises"),
            RefundDestination::Required
        );
    }

    /// A payee's phone number must not reach a log through a `{:?}`, whatever
    /// it is nested in. RFC-0003 rejected `metadata.payee_number` on exactly
    /// this ground and the replacement must not reintroduce it.
    #[test]
    fn a_refund_destination_never_prints_the_payees_number() {
        let destination =
            RefundTarget::mobile_money("+237600000200").expect("a documentation MSISDN");
        // Canonical: the `+` a merchant must send is not what a rail is told.
        assert_eq!(destination.msisdn(), "237600000200");

        for rendered in [
            format!("{destination:?}"),
            format!("{:?}", Some(&destination)),
            format!("{:?}", Ok::<_, ()>(Some(destination.clone()))),
        ] {
            assert!(!rendered.contains("237600000200"), "{rendered}");
            assert!(rendered.contains("[redacted]"), "{rendered}");
        }
    }

    /// One payee, every spelling a merchant types, one string on the rail.
    ///
    /// The separator set is deliberately the same as
    /// `vpay_api::v1::account_holders::canonical_msisdn`'s and the checkout
    /// page's, so a number a payer enters on the page is a number a merchant
    /// can name as a payee. What the three surfaces share is the
    /// specification, not the code — see `canonical_msisdn` in this crate for
    /// why sharing the code would have meant moving `CM_COUNTRY_CODE` into a
    /// market-agnostic crate.
    #[test]
    fn every_spelling_of_one_payee_canonicalises_to_one_string() {
        for spelling in [
            "+237600000200",
            "  +237600000200  ",
            "+237 600 000 200",
            "+237-600-000-200",
            "+237.600.000.200",
            "+(237)600000200",
            "+237\u{00a0}600\u{202f}000\u{00a0}200",
        ] {
            let parsed = RefundTarget::mobile_money(spelling)
                .unwrap_or_else(|error| panic!("{spelling:?} must parse: {error}"));
            assert_eq!(parsed.msisdn(), "237600000200", "{spelling:?}");
        }
    }

    /// What is refused, and with which reason.
    ///
    /// The bare national form is the one worth staring at. `600000200` is
    /// what `GET /v1/account_holders` accepts — correctly, because it knows
    /// it is in Cameroon — and read as an international number it is nine
    /// digits under country code `6`, which is Malaysia. Accepting it here
    /// would not be leniency, it would be a different subscriber in a
    /// different country receiving a refund.
    #[test]
    fn a_number_that_is_not_an_unambiguous_payee_is_refused() {
        for (input, expected) in [
            // No `+`: this crate has no country to attach.
            ("600000200", InvalidMsisdn::NotInternational),
            ("237600000200", InvalidMsisdn::NotInternational),
            ("", InvalidMsisdn::NotInternational),
            ("   ", InvalidMsisdn::NotInternational),
            ("not a phone number", InvalidMsisdn::NotInternational),
            // Past the `+`, anything that is not a digit or a separator.
            ("+237600000f01", InvalidMsisdn::NotADigitString),
            ("++237600000200", InvalidMsisdn::NotADigitString),
            ("+237600000200x", InvalidMsisdn::NotADigitString),
            ("+٢٣٧٦٠٠٠٠٠٢٠٠", InvalidMsisdn::NotADigitString),
            // E.164's ceiling and a floor against a truncated paste.
            ("+2376000002001234", InvalidMsisdn::WrongLength),
            ("+2376000", InvalidMsisdn::WrongLength),
            ("+", InvalidMsisdn::WrongLength),
            // A national trunk prefix that survived someone's `+`.
            ("+0600000200", InvalidMsisdn::TrunkPrefix),
        ] {
            assert_eq!(
                RefundTarget::mobile_money(input),
                Err(expected),
                "{input:?} must be refused as {expected:?}"
            );
        }
    }

    /// A refusal names the rule and can never name the number.
    ///
    /// Not "does not today" — [`InvalidMsisdn`]'s variants are unit variants,
    /// so there is structurally nothing for a number to be carried in. This
    /// case is what would fail if one ever grew a field, which is the moment
    /// `ProviderError`'s `context` — and every log line it reaches — would
    /// start carrying a third party's phone number.
    #[test]
    fn an_invalid_msisdn_never_names_the_number_it_refused() {
        for input in [
            "600000200",
            "+237600000f01",
            "+2376000002001234",
            "+0600000200",
        ] {
            let refused = RefundTarget::mobile_money(input).expect_err("refused");
            for rendered in [format!("{refused}"), format!("{refused:?}")] {
                assert!(
                    !rendered.contains(input),
                    "{input:?} reached a refusal's message: {rendered}"
                );
                assert!(
                    !rendered.contains("600000"),
                    "nor did any run of its digits: {rendered}"
                );
            }
        }
    }

    /// Compile-time probe for "does `T` implement this trait?".
    ///
    /// An inherent associated constant takes priority over a trait one, and
    /// an inherent `impl` whose bound is unsatisfied is not a candidate at
    /// all — so each constant below is `true` exactly when the corresponding
    /// `impl` exists. The alternative, a negative trait bound, is not stable
    /// Rust, and the alternative to *that* is a comment nobody checks.
    struct Probe<T>(std::marker::PhantomData<T>);

    trait ProbeFallback {
        const DISPLAY: bool = false;
        const SERIALIZE: bool = false;
        const DESERIALIZE: bool = false;
        const DEREF: bool = false;
        const AS_REF_STR: bool = false;
        const INTO_STRING: bool = false;
    }

    impl<T> ProbeFallback for Probe<T> {}

    impl<T: std::fmt::Display> Probe<T> {
        const DISPLAY: bool = true;
    }

    impl<T: Serialize> Probe<T> {
        const SERIALIZE: bool = true;
    }

    impl<T: serde::de::DeserializeOwned> Probe<T> {
        const DESERIALIZE: bool = true;
    }

    impl<T: std::ops::Deref> Probe<T> {
        const DEREF: bool = true;
    }

    impl<T: AsRef<str>> Probe<T> {
        const AS_REF_STR: bool = true;
    }

    impl<T: Into<String>> Probe<T> {
        const INTO_STRING: bool = true;
    }

    /// The redacting [`Debug`] is the **only** rendering impl on
    /// [`RefundTarget`], and every line here is a way the redaction gets
    /// undone by accident.
    ///
    /// * A `Display` would be printed by `tracing::info!(%destination)`, a
    ///   `{}` in a `format!`, and by `ApiError`'s own `Display` chain — none
    ///   of which the `Debug` impl above intercepts.
    /// * A `Serialize` would put the number one derive away from a webhook
    ///   payload and from a persisted column, while its retention is RFC-0003
    ///   open question 2 and **undecided**.
    /// * A `Deserialize` would make it re-enter from a stored blob, which is
    ///   the same question read backwards.
    /// * A `Deref`, an `AsRef<str>` or an `Into<String>` renders the number
    ///   without implementing any of the three above: `destination.to_string()`
    ///   resolves through an autoderef to `str`, and `format!("{}", &*d)` or
    ///   `format!("{}", d.as_ref())` needs no `Display` on this type at all.
    ///   Added 2026-09-15 on review of wave 1b, which measured the gap: with
    ///   `impl Deref for RefundTarget { type Target = str; }` added,
    ///   `destination.to_string()` printed `+237699887766` in full while this
    ///   case passed. Three traits is not a closed set — a `From<RefundTarget>`
    ///   for some other printable type would still slip past — but these are
    ///   the routes an ordinary convenience impl actually takes.
    ///
    /// The probe is self-checking: `String` is asserted to trip all six, so
    /// a constant that silently stopped detecting anything fails here rather
    /// than passing vacuously.
    ///
    /// Every assertion is a `const` block, which is what clippy's
    /// `assertions_on_constants` asks for and is also the stronger claim: an
    /// impl added to [`RefundTarget`] stops this crate's test build rather
    /// than failing at run time, so it cannot be reached by anything, in any
    /// order, before somebody notices. Measured on 2026-09-15 by adding
    /// `impl Display for RefundTarget`: `cargo test -p vpay-provider` fails
    /// to compile, naming the first block below.
    #[test]
    fn a_refund_destination_has_no_impl_but_the_redacting_debug() {
        const {
            assert!(
                Probe::<String>::DISPLAY
                    && Probe::<String>::SERIALIZE
                    && Probe::<String>::DESERIALIZE
                    && Probe::<String>::DEREF
                    && Probe::<String>::AS_REF_STR
                    && Probe::<String>::INTO_STRING,
                "the probe must detect impls that do exist, or it proves nothing below"
            );
        }

        const {
            assert!(
                !Probe::<RefundTarget>::DISPLAY,
                "a Display on RefundTarget prints the number through `%destination` and `{{}}`, \
                 which the redacting Debug cannot intercept"
            );
        }

        const {
            assert!(
                !Probe::<RefundTarget>::SERIALIZE,
                "a Serialize puts a payee's number one derive away from a webhook payload while \
                 RFC-0003 open question 2 (retention) is undecided"
            );
        }

        const {
            assert!(
                !Probe::<RefundTarget>::DESERIALIZE,
                "a Deserialize is the same question read backwards: it lets the number re-enter \
                 from wherever a Serialize had put it"
            );
        }

        const {
            assert!(
                !Probe::<RefundTarget>::DEREF,
                "a Deref renders the number without a Display on this type: `destination \
                 .to_string()` autoderefs to the target's, and the redacting Debug never sees it"
            );
        }

        const {
            assert!(
                !Probe::<RefundTarget>::AS_REF_STR,
                "an AsRef<str> puts the number in `format!(\"{{}}\", destination.as_ref())` and \
                 into every API that takes one, with no Display on this type"
            );
        }

        const {
            assert!(
                !Probe::<RefundTarget>::INTO_STRING,
                "an Into<String> hands the number to anything that takes one — a metric label, \
                 a header, a metadata value — as an ordinary conversion nobody reviews"
            );
        }
    }

    /// What a `parse_destination` refusal becomes if a handler forwards it,
    /// pinned so that the obligation on wave 3 is machine-checked rather
    /// than a paragraph.
    ///
    /// This asserts a **mismatch**, deliberately. `ProviderError::Malformed`
    /// is the right variant for a destination this adapter cannot act on —
    /// the port's error table reasons it out, and RFC-0003 open question 5
    /// left inventing a new variant to the first adapter that makes a real
    /// transfer — but every column `Classify` derives from it is written for
    /// a rail that answered gibberish, and `parse_destination` is the one
    /// method on this trait where no rail answered anything at all.
    ///
    /// So `POST /v1/refunds` must translate it into
    /// `ApiError::invalid_param("destination", …)`, exactly as the confirm
    /// path answers for `payment_method_data`. If it forwards it instead, a
    /// merchant's typo is a 502 telling them the rail is down and to retry.
    ///
    /// When that handler exists and does the translation, this case stays
    /// true — it describes the port, not the handler. If someone reclassifies
    /// `Malformed` it fails here, next to the reason anybody cared.
    #[test]
    fn a_malformed_destination_is_classified_as_a_rail_fault() {
        use vpay_core::{Category, Classify, Retry};

        let refused = ProviderError::malformed(
            "mtn_momo: a refund on this rail needs the payee's number".to_owned(),
        );

        assert_eq!(
            refused.category(),
            Category::Rail,
            "a caller's bad parameter is classified as the rail's fault"
        );
        assert_eq!(refused.category().http_status(), 502);
        assert_eq!(refused.retry(), Retry::AfterBackoff);
        assert_eq!(refused.code(), "provider_error");
        assert_eq!(
            refused.public_message(),
            Category::Rail.generic_message(),
            "the parameter name the adapter put in `context` never reaches the integrator"
        );
        assert!(
            !refused.public_message().contains("destination"),
            "and in particular the envelope does not name the parameter: {}",
            refused.public_message()
        );
    }

    /// A rail with nowhere to send a refund takes the port's default and says
    /// so permanently.
    ///
    /// `Unsupported` and not `NotImplemented`: there is nothing to build. An
    /// [`Origin`](RefundDestination::Origin) rail returns money to the
    /// instrument that paid, the core has already refused a request carrying
    /// a `destination` on the capability alone (ADR-0002), and this is what
    /// the adapter answers if that invariant is ever broken.
    ///
    /// The stub is deliberately as empty as the trait allows — it overrides
    /// nothing optional — because what is under test is the *default body*,
    /// which only an adapter that writes nothing can exercise.
    #[test]
    fn an_origin_rail_takes_the_default_and_answers_unsupported() {
        #[derive(Debug)]
        struct OriginRail;

        #[async_trait]
        impl ProviderAdapter for OriginRail {
            fn code(&self) -> &'static str {
                "origin_rail"
            }

            fn capabilities(&self) -> Capabilities {
                Capabilities {
                    flow: ProviderFlow::Push,
                    supports_refunds: true,
                    supports_partial_refunds: false,
                    delivers_callbacks: false,
                    requires_ip_allowlist: false,
                    supports_account_holder_lookup: false,
                    refund_destination: RefundDestination::Origin,
                    callback_url_mode: CallbackUrlMode::PerRequest,
                    submit_steps: SubmitSteps::One,
                    callback_check: CallbackCheck::None,
                    method_types: vpay_core::routing::MethodTypes::of(
                        &vpay_core::routing::MethodType::ALL,
                    ),
                }
            }

            async fn submit(
                &self,
                _charge: &ChargeRef,
                _config: &ProviderConfig,
            ) -> Result<Submitted, ProviderError> {
                Err(ProviderError::NotImplemented("origin_rail::submit"))
            }

            async fn query_status(
                &self,
                _charge: &ChargeRef,
                _config: &ProviderConfig,
            ) -> Result<ChargeStatus, ProviderError> {
                Err(ProviderError::NotImplemented("origin_rail::query_status"))
            }

            fn parse_callback(&self, _body: &[u8]) -> Result<CallbackRef, ProviderError> {
                Err(ProviderError::NotImplemented("origin_rail::parse_callback"))
            }
        }

        let mut raw = serde_json::Map::new();
        raw.insert(
            "msisdn".to_owned(),
            serde_json::Value::String("+237600000200".to_owned()),
        );

        for map in [serde_json::Map::new(), raw] {
            let refused = OriginRail.parse_destination(&map);
            assert!(
                matches!(refused, Err(ProviderError::Unsupported)),
                "an Origin rail has no destination to parse and says so permanently: {refused:?}"
            );
        }
    }

    /// `refund`'s default body: a rail with no refund API answers
    /// `Unsupported`, and never `NotImplemented`.
    ///
    /// # Why this is here rather than only in the conformance suite
    ///
    /// It used to be only there.
    /// `a_rail_without_the_refund_capability_answers_unsupported` ran this
    /// property against a *configured* rail, and it ran it on
    /// `orange_money`'s parameterisation, because Orange was the workspace's
    /// one rail declaring `supports_refunds: false`.
    ///
    /// On 2026-09-15 RFC-0003 § 5 flipped that flag: an Orange refund is an
    /// outbound transfer, so the rail can refund and it is vpay that has not
    /// built the call. Both rails this workspace carries now declare `true`,
    /// and that conformance case's `false` arm has no rail left to run on.
    /// The arm was kept — written as an assertion so a rail added or flipped
    /// tomorrow is checked rather than silently skipped — but a kept arm that
    /// executes on nothing asserts nothing, so the property moved here, to
    /// the crate that owns the default it is about.
    ///
    /// What this case does **not** recover, stated rather than glossed: the
    /// conformance version proved it through a real adapter against a real
    /// container. This proves the trait's default body. Those are the same
    /// sentence only while no shipping adapter overrides `refund` with
    /// something that answers `Unsupported` anyway, which no adapter does and
    /// none may — `verify-status` would see the missing token.
    ///
    /// The stub overrides nothing optional, for the same reason
    /// [`an_origin_rail_takes_the_default_and_answers_unsupported`]'s does:
    /// only an adapter that writes nothing can exercise a default body.
    #[tokio::test]
    async fn a_rail_with_no_refund_api_takes_the_default_and_answers_unsupported() {
        #[derive(Debug)]
        struct NoRefundApiRail;

        #[async_trait]
        impl ProviderAdapter for NoRefundApiRail {
            fn code(&self) -> &'static str {
                "no_refund_api_rail"
            }

            fn capabilities(&self) -> Capabilities {
                Capabilities {
                    flow: ProviderFlow::Push,
                    // The declaration under test: the rail has no refund
                    // product at all, which is a permanent fact about it.
                    supports_refunds: false,
                    supports_partial_refunds: false,
                    delivers_callbacks: false,
                    requires_ip_allowlist: false,
                    supports_account_holder_lookup: false,
                    refund_destination: RefundDestination::Origin,
                    callback_url_mode: CallbackUrlMode::PerRequest,
                    submit_steps: SubmitSteps::One,
                    callback_check: CallbackCheck::None,
                    method_types: vpay_core::routing::MethodTypes::of(
                        &vpay_core::routing::MethodType::ALL,
                    ),
                }
            }

            async fn submit(
                &self,
                _charge: &ChargeRef,
                _config: &ProviderConfig,
            ) -> Result<Submitted, ProviderError> {
                Err(ProviderError::NotImplemented("no_refund_api_rail::submit"))
            }

            async fn query_status(
                &self,
                _charge: &ChargeRef,
                _config: &ProviderConfig,
            ) -> Result<ChargeStatus, ProviderError> {
                Err(ProviderError::NotImplemented(
                    "no_refund_api_rail::query_status",
                ))
            }

            fn parse_callback(&self, _body: &[u8]) -> Result<CallbackRef, ProviderError> {
                Err(ProviderError::NotImplemented(
                    "no_refund_api_rail::parse_callback",
                ))
            }
        }

        let charge = ChargeRef {
            reference_id: Uuid::from_u128(0x5eed),
            method_type: None,
            amount: Money::new(5_000, vpay_core::Currency::Xaf).expect("non-negative"),
            payer_ref: None,
            ref_extra: BTreeMap::new(),
            return_url: None,
        };
        let config = ProviderConfig {
            base_url: "http://rail.example".to_owned(),
            callback_url: "http://vpay.example/cb".to_owned(),
            currency: vpay_core::Currency::Xaf,
            settings: BTreeMap::new(),
            credentials: BTreeMap::new(),
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
        };

        // `None`, because this rail declares `Origin`: the core would be
        // handing it a payee it was never told about otherwise.
        let outcome = NoRefundApiRail
            .refund(&charge, charge.amount, None, &config)
            .await;
        assert!(
            matches!(outcome, Err(ProviderError::Unsupported)),
            "a rail with no refund API says so permanently; a NotImplemented token here would \
             claim someone owes a call nobody can write: {outcome:?}"
        );

        // The same rail declares `PerRequest`, so it has no endpoint to keep,
        // and the port's default says so permanently too (RFC-0013 § 8).
        let registered = NoRefundApiRail
            .ensure_callback_endpoint(
                &EndpointCheck {
                    marker: "vpay:test:no_refund_api:default",
                    write: true,
                },
                &config,
            )
            .await;
        assert!(
            matches!(registered, Err(ProviderError::Unsupported)),
            "a per-request rail has nothing to register: {registered:?}"
        );

        // And it declares `SubmitSteps::One`, so it creates and prompts in
        // one call and has nothing to prepare (ADR-0032). Both values of
        // `prior`: the default answers neither differently.
        for prior in [PriorSubmits::None, PriorSubmits::Some] {
            let prepared = NoRefundApiRail.prepare(&charge, &config, prior).await;
            assert!(
                matches!(prepared, Err(ProviderError::Unsupported)),
                "a one-step rail has nothing to prepare: {prepared:?}"
            );
        }
    }
}

#[cfg(test)]
mod provider_config_debug_tests {
    use super::*;

    #[test]
    fn debug_output_never_contains_a_credential_value() {
        let mut credentials = BTreeMap::new();
        credentials.insert("api_key".to_owned(), "hunter2-secret-value".to_owned());
        let mut settings = BTreeMap::new();
        settings.insert("target_environment".to_owned(), "sandbox".to_owned());
        let config = ProviderConfig {
            base_url: "http://rail.example".to_owned(),
            callback_url: "http://vpay.example/cb".to_owned(),
            currency: vpay_core::Currency::Eur,
            settings,
            credentials,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
        };
        let rendered = format!("{config:?}");
        assert!(!rendered.contains("hunter2-secret-value"), "{rendered}");
        assert!(
            rendered.contains("api_key"),
            "keys stay visible: {rendered}"
        );
        assert!(rendered.contains("[redacted]"), "{rendered}");
        assert!(
            rendered.contains("sandbox"),
            "settings are not secrets: {rendered}"
        );
    }
}

#[cfg(test)]
mod debug_tests {
    //! The redaction impls' canaries: a payer's instrument, a rail's own
    //! words for a failure, and a URL's credential must never survive
    //! `{:?}`, and the structure an operator reads always must.

    use uuid::Uuid;

    use super::{ChargeRef, ChargeStatus, SafeUrl, Secret, Submitted};
    use vpay_core::{FailureCode, Money};

    const PAYER_REF: &str = "237600000789";
    const RAIL_WORDS: &str = "237600000789 has insufficient funds";
    const REDIRECT_URL: &str = "https://pay.orange.example/op?pay_token=secref01";
    const RETURN_URL: &str = "https://shop.example/done?ref=secref02";
    /// A redirect rail's `pay_token`, as an adapter captures it into
    /// `ref_extra` beside the URL that carries it.
    const PAY_TOKEN: &str = "paytokensecref03";

    fn charge_ref() -> ChargeRef {
        ChargeRef {
            reference_id: Uuid::new_v4(),
            method_type: None,
            amount: Money::new(5000, vpay_core::Currency::Xaf).expect("a valid money"),
            payer_ref: Some(PAYER_REF.to_owned()),
            ref_extra: [("pay_token".to_owned(), PAY_TOKEN.to_owned())]
                .into_iter()
                .collect(),
            return_url: Some(RETURN_URL.to_owned()),
        }
    }

    fn submitted() -> Submitted {
        Submitted {
            ref_extra: [("pay_token".to_owned(), PAY_TOKEN.to_owned())]
                .into_iter()
                .collect(),
            redirect_url: Some(REDIRECT_URL.to_owned()),
        }
    }

    fn failed_status() -> ChargeStatus {
        ChargeStatus::Failed {
            code: FailureCode::InsufficientFunds,
            raw: RAIL_WORDS.to_owned(),
        }
    }

    fn rejected() -> super::ProviderError {
        super::ProviderError::Rejected {
            context: None,
            code: FailureCode::InsufficientFunds,
            message: RAIL_WORDS.to_owned(),
        }
    }

    /// MTN's `basicuserinfo` URL carries the payer's MSISDN in its **path**,
    /// and a redirect rail's query can carry a payment token.
    const LOOKUP_URL: &str = "http://127.0.0.1:1/collection/v1_0/accountholder/msisdn/237600000789/basicuserinfo?pay_token=secref04";

    /// A real `reqwest::Error`: a request to a closed loopback port, so it
    /// carries the URL exactly as a live one does.
    async fn reqwest_failure() -> reqwest::Error {
        let error = super::http::client()
            .expect("the vendored-roots client builds")
            .get(LOOKUP_URL)
            .send()
            .await
            .expect_err("nothing listens on loopback port 1");
        assert!(
            error
                .url()
                .is_some_and(|url| url.as_str().contains(PAYER_REF)),
            "the fixture must carry the MSISDN in the error's URL, or the canary proves nothing"
        );
        error
    }

    async fn transport_failure() -> super::ProviderError {
        super::ProviderError::Transport {
            context: "mtn_momo: account holder lookup".to_owned(),
            source: Some(super::RailFailure::Http(reqwest_failure().await)),
        }
    }

    /// The body stage holds a `reqwest::Error` too (`HttpBodyError::Read`),
    /// reached through `RailFailure::Body` and also on its own.
    ///
    /// Same two directions; and the cap of a `TooLarge` stays visible, because
    /// "how big was the limit" is what an operator asks of it.
    #[tokio::test]
    async fn no_body_failure_prints_the_request_urls_path_or_query() {
        use super::http::HttpBodyError;

        let read = HttpBodyError::Read(reqwest_failure().await);
        let wrapped = super::ProviderError::Malformed {
            context: "mtn_momo: reading the response".to_owned(),
            source: Some(super::RailFailure::Body(HttpBodyError::Read(
                reqwest_failure().await,
            ))),
        };
        for printed in [format!("{read:?}"), format!("{wrapped:?}")] {
            for literal in [PAYER_REF, "secref04", "pay_token", "basicuserinfo"] {
                assert!(
                    !printed.contains(literal),
                    "leaked {literal:?} in {printed}"
                );
            }
            assert!(
                printed.contains("HttpBodyError::Read"),
                "no stage: {printed}"
            );
            assert!(
                printed.contains("http://127.0.0.1:1"),
                "no rail host in {printed}"
            );
        }
        assert!(format!("{wrapped:?}").contains("RailFailure::Body"));
        let too_large = format!("{:?}", HttpBodyError::TooLarge { max: 1_048_576 });
        assert!(too_large.contains("1048576"), "no cap in {too_large}");
    }

    /// **A transport failure's source never prints the request URL's path or
    /// query**, in both directions: the MSISDN and the token never appear, and
    /// the structure and the rail host always do.
    ///
    /// Restoring `#[derive(Debug)]` on `RailFailure` is the mutation this
    /// test exists to catch: `reqwest::Error`'s own `Debug` prints `url`.
    #[tokio::test]
    async fn no_transport_failure_prints_the_request_urls_path_or_query() {
        let error = transport_failure().await;
        for printed in [format!("{error:?}"), format!("{error:#?}")] {
            for literal in [PAYER_REF, "secref04", "pay_token", "basicuserinfo"] {
                assert!(
                    !printed.contains(literal),
                    "leaked {literal:?} in {printed}"
                );
            }
            assert!(
                printed.contains("ProviderError::Transport"),
                "no structure in {printed}"
            );
            assert!(
                printed.contains("RailFailure::Http"),
                "no stage in {printed}"
            );
            assert!(printed.contains("mtn_momo"), "no context in {printed}");
            assert!(
                printed.contains("http://127.0.0.1:1"),
                "no rail host in {printed}"
            );
            assert!(printed.contains("connect: true"), "no cause in {printed}");
        }
    }

    /// **The `Display` chain of a transport failure built the way every
    /// adapter builds one never prints the request URL's path or query** —
    /// the half of the leak the `Debug` test above could not reach, and the
    /// one `ApiError`'s `source_chain` log field, `jobs.last_error` and the
    /// worker's `job failed: …` line all render (issue #147, RFC-0002 PR 4).
    ///
    /// Two directions: the MSISDN, the token and the path never appear; the
    /// adapter's sentence, the rail's origin and reqwest's cause always do.
    /// Restoring `#[from]` on `RailFailure::Http` (so the URL is not
    /// redacted on the way in) is the mutation this catches.
    #[tokio::test]
    async fn no_transport_failures_display_chain_prints_the_request_urls_path_or_query() {
        let error = super::ProviderError::transport_from(
            "mtn_momo: the request to the rail failed",
            reqwest_failure().await,
        );
        let chain = vpay_core::error::display_with_chain(&error);
        for literal in [PAYER_REF, "secref04", "pay_token", "basicuserinfo"] {
            assert!(!chain.contains(literal), "leaked {literal:?} in {chain}");
        }
        assert!(chain.contains("mtn_momo"), "no context in {chain}");
        assert!(
            chain.contains("http://127.0.0.1:1/"),
            "no origin in {chain}"
        );
        assert!(
            chain.contains("error sending request"),
            "reqwest's own cause must stay on the chain: {chain}"
        );
    }

    /// **A decline's `Display` never carries the rail's words**, and the
    /// `FailureCode` — vpay's own vocabulary — always does. `Display` is
    /// what reaches a log line and `jobs.last_error`; the words belong to
    /// `failure_raw` (issue #147, RFC-0002 PR 4). Putting `{message}` back
    /// in the variant's `#[error]` is the mutation this catches.
    #[test]
    fn no_declines_display_prints_the_rails_words() {
        let error = rejected();
        for printed in [
            error.to_string(),
            vpay_core::error::display_with_chain(&error),
        ] {
            assert!(!printed.contains(RAIL_WORDS), "leaked in {printed}");
            assert!(
                printed.contains("insufficient_funds"),
                "no failure code in {printed}"
            );
        }

        // The adapter's own sentence, kept apart from the rail's words, is
        // what does reach `Display` — and the rail's words still do not.
        let with_context = super::ProviderError::Rejected {
            code: FailureCode::ProviderAccountBlocked,
            message: RAIL_WORDS.to_owned(),
            context: Some("mtn_momo: the rail refused our credentials (HTTP 403)".to_owned()),
        };
        let printed = with_context.to_string();
        assert!(!printed.contains(RAIL_WORDS), "leaked in {printed}");
        assert!(
            printed.contains("(HTTP 403)"),
            "no adapter context in {printed}"
        );
    }

    #[test]
    fn no_provider_error_prints_the_rails_words() {
        let printed = format!("{:?}", rejected());
        assert!(!printed.contains(RAIL_WORDS), "leaked in {printed}");
        assert!(
            printed.contains("InsufficientFunds"),
            "no code in {printed}"
        );
        assert!(
            printed.contains("ProviderError"),
            "no structure in {printed}"
        );
    }

    /// **No type in this module prints a payer's instrument, a rail's own
    /// words, a URL's credential or the rail token captured in `ref_extra`**,
    /// in both directions: the literals never appear, and the structure
    /// always does.
    #[test]
    fn no_provider_type_prints_a_payer_a_rails_words_or_a_urls_credential() {
        for printed in [
            format!("{:?}", charge_ref()),
            format!("{:?}", submitted()),
            format!("{:?}", failed_status()),
        ] {
            for literal in [PAYER_REF, RAIL_WORDS, "secref01", "secref02", PAY_TOKEN] {
                assert!(
                    !printed.contains(literal),
                    "leaked {literal:?} in {printed}"
                );
            }
            assert!(
                printed.contains("Charge") || printed.contains("Submitted"),
                "no structure in {printed}"
            );
        }
        // The failure code — vpay's own vocabulary — stays visible.
        assert!(format!("{:?}", failed_status()).contains("InsufficientFunds"));
        // The hosts stay visible so an operator knows which rail a URL was for.
        assert!(format!("{:?}", charge_ref()).contains("shop.example"));
        assert!(format!("{:?}", submitted()).contains("pay.orange.example"));
    }

    #[test]
    fn wrappers_are_available_to_callers() {
        // The privacy module is public API of vpay-core, re-exported for the
        // provider crate's own impls; this pins that the four types exist.
        let secret = format!("{:?}", Secret::new(&PAYER_REF));
        assert!(!secret.contains(PAYER_REF));
        let url = format!("{:?}", SafeUrl::new(REDIRECT_URL));
        assert!(!url.contains("secref01"));
    }

    #[test]
    fn resolve_account_config_refuses_unknown_account_without_fallback() {
        let cfg = crate::ProviderConfig {
            base_url: "https://sandbox.example".to_owned(),
            callback_url: "https://api.example/callback".to_owned(),
            currency: vpay_core::Currency::Xaf,
            settings: std::collections::BTreeMap::new(),
            credentials: std::collections::BTreeMap::new(),
            connect_timeout: crate::DEFAULT_CONNECT_TIMEOUT,
            request_timeout: crate::DEFAULT_REQUEST_TIMEOUT,
        };
        assert!(
            crate::resolve_account_config(
                "mtn_momo",
                vpay_core::DEFAULT_PROVIDER_ACCOUNT_ID,
                Some(&cfg)
            )
            .is_ok()
        );
        let err = crate::resolve_account_config("mtn_momo", "acct_retired_123", Some(&cfg))
            .expect_err("unknown account must be refused even when default config exists");
        assert!(matches!(err, crate::ProviderError::Config(_)));
        assert!(err.to_string().contains("acct_retired_123"));
    }
}

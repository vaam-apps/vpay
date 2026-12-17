//! Steps 1-3 of the boot sequence in `docs/flows/configuration.md`:
//!
//! 1. Load `application.yml`, overlay `application-{profile}.yml`.
//! 2. Resolve `${ENV}` placeholders. An unresolved one is fatal — never an
//!    empty string.
//! 3. Validate. A validation failure means [`Config::load`] returns `Err`;
//!    the caller must not serve traffic.
//!
//! # One rule is asked of step 1's text, not step 2's values
//!
//! `validate_secret`'s livemode rule is "a credential must be written as a
//! `${VAR}` placeholder, not as a literal". That is a question about what
//! the *file* says, and it stops being answerable the moment step 2 has run
//! — a resolved `${MTN_API_KEY}` and a literal `hunter2` are the same
//! string by then. Running it after resolution therefore did not enforce
//! the rule; it made **livemode unbootable**, because every correctly
//! written credential resolves to something that is not a placeholder.
//! (Measured: no livemode deployment could ever have started. The literal
//! fixture passed only because a literal is also not a placeholder.)
//!
//! So the pre-resolution text of every secret is captured before step 2 and
//! carried into step 3 (`RawSecrets`, private to this module). "Every
//! secret" is two lists, not one: `providers[].credentials` and — since
//! 2026-09-03 (Step 5) — `merchant_clients[].webhooks[].secrets`. The second
//! was the gap `docs/plans/2026-09-03-step5-webhooks.md`'s S3 names: a
//! livemode config carrying `secrets: [whsec_literal]` booted clean, and one
//! of those values is enough to forge a `payment_intent.succeeded` a
//! merchant's handler will act on.
//! The "an unresolved placeholder is fatal" rule stays exactly where it was,
//! in step 2, and the two rules now answer the two different questions they
//! were always meant to: *was it written as a reference*, and *did the
//! reference resolve*.
//!
//! Step 4 (reconciling into the database in one transaction) is out of
//! scope here — another pass owns persistence, and reconciliation lands
//! after that (`docs/status.md`).
//!
//! # Locating the profile overlay
//!
//! Given a base path `<dir>/<stem>.<ext>` (e.g. `config/application.yml`),
//! the profile overlay is looked up at `<dir>/<stem>-<profile>.<ext>` (e.g.
//! `config/application-sandbox.yml`) — same directory as the base file,
//! Spring Boot's own convention (ADR-0003). The overlay is optional: if it
//! does not exist, only the base file's values apply. If it exists but is
//! malformed, that is a hard error like any other load failure.
//!
//! # OAuth clients are modelled; merchant *payment routing* still is not
//!
//! ADR-0010 has since settled the OAuth client shape, so `merchant_clients`
//! and `dashboard` below are real, validated config — see
//! `crate::oauth` for the types and the module docs there for how they map
//! onto `authkestra_op::client::ClientRegistration`. That is a narrower
//! claim than "merchant onboarding is modelled": these are *authentication*
//! clients (who may call `/v1` or `/dash/v1`, and how), not the payment
//! routing concept the boot-guard table in `docs/flows/configuration.md`
//! means by "merchant". Concretely, this still leaves two boot-guard rules
//! from that table unimplemented, on purpose:
//!
//! - **"Every merchant's rail host appears in that rail's allowlist"** —
//!   there is no *payment-routing* `merchants` table to check against yet
//!   (`merchant_id` is a free `TEXT` column with no FK on
//!   `payment_intents` — see that migration's own comment); an OAuth
//!   `MerchantClient`'s `client_id` is not the same thing and has no rail
//!   host of its own to check.
//! - **"Every referenced provider exists and is enabled"** — nothing in
//!   this config shape references a provider from outside the `providers`
//!   list itself (no merchant-to-provider routing table exists), so there
//!   is no dangling reference to check for.
//!
//! Both gaps are real and are tracked here rather than papered over with an
//! invented merchant/routing shape. `docs/status.md` is the source of truth
//! for when they get built.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use figment::Figment;
use figment::providers::{Format, Yaml};
use garde::Validate;
use serde::{Deserialize, Serialize};
use vpay_core::Currency;
use vpay_provider::ProviderConfig;

use crate::console::{Dashboard, ServiceClient, validate_dashboard, validate_service_client};
use crate::oauth::{
    DashboardClient, MERCHANT_AUDIENCE, MerchantClient, jwks_has_at_least_one_key,
    validate_cose_keys,
};
use crate::{
    ConfigError, Deployment, GrantType, HostEntry, validate_host, validate_secret,
    validate_webhook_url,
};

/// One rail's connection details for this deployment.
///
/// Mirrors `providers` (`backends/migrations/0002_create-providers.sql`)
/// plus the host/credential material that table's own comment says is
/// reconciled from YAML, not stored there directly.
#[derive(Clone, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct ProviderHost {
    /// Stable rail code, e.g. `mtn_momo`. Matches `providers.code`.
    #[garde(length(min = 1, max = 64))]
    pub code: String,
    /// Whether this rail may be named in a `payment_method_types` on a new
    /// payment intent, and whether `providers.enabled` is `true` after boot
    /// step 4 reconciles this list into the database.
    ///
    /// Defaults to `true`, so an existing config keeps working and the
    /// *only* reason a rail is off is that someone wrote it down. The
    /// opposite default would mean a config that predates this field
    /// silently loses every rail — a deployment that boots, looks healthy,
    /// and refuses every charge.
    ///
    /// Turning a rail off here is deliberately **not** the same as deleting
    /// its block: the host and credentials stay loaded, so an operator can
    /// stop new charges from being routed to a rail without discarding the
    /// configuration needed to reconcile the charges already on it. A rail
    /// removed from the list entirely is disabled too (boot step 4 flips
    /// `enabled = false` for any code no longer present), but its
    /// configuration is then gone.
    ///
    /// No capability fields live here on purpose: `flow`,
    /// `supports_refunds` and the rest are properties of the *adapter*
    /// (`vpay_provider::Capabilities`), not of a deployment, and letting
    /// YAML state them would let a deployment claim a rail can do something
    /// its code cannot (ADR-0002).
    #[garde(skip)]
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[garde(dive)]
    pub host: HostEntry,
    /// Non-secret, adapter-defined settings (mirrors
    /// `vpay_provider::ProviderConfig::settings`).
    #[garde(skip)]
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    /// Where this rail is told to send its callback, if the derived default
    /// is wrong for this deployment.
    ///
    /// Absent — the normal case — means
    /// `{deployment.public_base_url}/provider/{code}/callback`
    /// (`docs/api/README.md`'s path), derived by
    /// [`ProviderHost::to_provider_config`]. Derivation is the default
    /// because a URL an operator retypes per rail is a URL an operator
    /// mistypes, and a mistyped one points a *live* rail at nothing while
    /// looking perfectly healthy at boot.
    ///
    /// It is overridable because the derived form assumes the rail can reach
    /// this deployment at its own public base URL, and a deployment whose
    /// callbacks arrive on a separate ingress has a callback host that is
    /// genuinely not `public_base_url`. MTN's host is also fixed per API
    /// user: its callback page says the `X-Callback-Url` must be on the domain
    /// registered when the API user was created, the `providerCallbackHost`
    /// (`docs/flows/adapter-mtn-momo.md`).
    ///
    /// _(This said the separate ingress was "an IP-allowlisted host — MTN
    /// requires one, `Capabilities::requires_ip_allowlist`" until 2026-10-22.
    /// No MTN page read says so. The callback page
    /// (<https://momodeveloper.mtn.com/api-documentation/callback>) names no
    /// allowlist, and MTN's best practices
    /// (<https://momoapi.mtn.com/content/html_widgets/j2w89.html>, read
    /// 2026-10-22) list IP whitelisting for Disbursements, Remittances,
    /// Collections Pre-Approval and Dynamic Journey Services, not for
    /// RequestToPay and not for a callback host. RFC-0013 § 11, item 5.)_
    ///
    /// Under `livemode` an override must be `https://` and must not look
    /// like a stub, exactly as a rail host must — see `Config::validate_all`.
    #[garde(skip)]
    #[serde(default)]
    pub callback_url: Option<String>,
    /// Whether vpay registers this rail's callback endpoint with the rail
    /// account (RFC-0013): `callbacks: { register: ensure | check | off }`.
    ///
    /// Absent — the normal case — means the rail's own default on a rail
    /// whose adapter declares `CallbackUrlMode::Registered`, which its
    /// adapter declares (`ProviderAdapter::default_callback_registration`):
    /// `ensure` unless the adapter says otherwise, and **`off` for
    /// `notchpay`** since 2026-10-23, when the maintainer chose "Default to
    /// `off` for Notch Pay" after an endpoint its sandbox created through the
    /// API delivered nothing. Nothing at all on a rail that
    /// declares `PerRequest`, whose URL travels on every submit. **Present on a `PerRequest` rail refuses to boot**
    /// (`ConfigError::CallbacksOnPerRequestRail`), because a setting that
    /// does nothing is one somebody believes in.
    ///
    /// Not a capability: whether a rail *can* be registered with is the
    /// adapter's (ADR-0002), whether this deployment's key may do it is the
    /// deployment's.
    #[garde(skip)]
    #[serde(default)]
    pub callbacks: Option<ProviderCallbacks>,
    /// The ISO-4217 code this rail transacts in, e.g. `XAF`.
    ///
    /// A property of the rail's *profile*, not of a charge: MTN's sandbox
    /// rejects XAF and accepts EUR only (`docs/flows/money.md`), which is a
    /// deployment fact and must never be a code branch (ADR-0003). Required
    /// rather than defaulted: a rail that submits amounts in the wrong
    /// currency is the single most expensive kind of config typo, and there
    /// is no value that is safe to guess.
    ///
    /// Checked against [`vpay_core::Currency::from_code`] by
    /// `Config::validate_all`; `garde` only pins the length, because the
    /// canonical set lives in `vpay-core` and duplicating it here is how the
    /// two drift.
    #[garde(length(min = 3, max = 3))]
    pub currency: String,
    /// Secret material (mirrors `vpay_provider::ProviderConfig::credentials`).
    /// Every value must be a `${VAR}` placeholder in a livemode deployment —
    /// enforced by [`validate_secret`] over every entry, driven by
    /// `deployment.livemode` (see `Config::validate_all`), not by `garde`:
    /// `garde` has no way to see a sibling field's value from a plain
    /// per-field rule without a custom context, and this rule already has
    /// its own tested implementation.
    ///
    /// `Debug` is hand-written below instead of derived — see that impl for
    /// why.
    #[garde(skip)]
    #[serde(default)]
    pub credentials: BTreeMap<String, String>,
    /// What a payer is told this rail is called, in the languages this
    /// deployment's checkout renders.
    ///
    /// **A presentation fact, not a capability**, which is why it lives here
    /// and `flow`/`supports_refunds`/the rest never will — see this
    /// struct's own header. A deployment cannot make `mtn_momo` push money
    /// through a claim in YAML, but it can absolutely be the one place that
    /// knows whether its payers read French, and nothing downstream of this
    /// struct has any other source for that.
    ///
    /// Absent — the common case — means the rail spec omits `display_name`
    /// entirely (`vpay_api::model::RailSpec`) rather than rendering `null`,
    /// so a client falls back to `label_key`, and past that to the raw
    /// code. This retires `vpay_api::v1::boot::display_name_for`'s
    /// mechanical `mtn_momo` -> `"Mtn Momo"` derivation *as a display
    /// source* — that function still runs, because `providers.display_name`
    /// (migration `0002`) is an operator-facing DB seed column with its own
    /// reconcile path, unrelated to what a payer's browser renders.
    #[garde(dive)]
    #[serde(default)]
    pub display_name: Option<RailDisplayName>,
}

/// [`ProviderHost::display_name`]'s two languages, both optional so a
/// deployment can supply French only, English only, or both — whichever the
/// operator actually has a translation for. Bounded and non-blank like
/// [`crate::oauth::MerchantClient::display_name`] (`DISPLAY_NAME_MAX_CHARS`),
/// for the same rendering reason: this string is painted into a payer
/// sheet, not stored for its own sake.
#[derive(Debug, Clone, Serialize, Deserialize, Validate, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub struct RailDisplayName {
    #[garde(skip)]
    #[serde(default)]
    pub en: Option<String>,
    #[garde(skip)]
    #[serde(default)]
    pub fr: Option<String>,
}

/// [`ProviderHost::callbacks`]: how vpay treats this rail's callback
/// endpoint at the provider, and its callbacks when they arrive.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ProviderCallbacks {
    /// See [`CallbackRegistration`]. `None` — the key absent, as in
    /// `callbacks: {}` — means what an absent block means: the rail's own
    /// default, which its adapter declares. `Some` always wins over it.
    #[serde(default)]
    pub register: Option<CallbackRegistration>,
    /// See [`CallbackVerification`]. Defaults to `on`.
    #[serde(default)]
    pub verify: CallbackVerification,
}

/// `providers[].callbacks.verify` (RFC-0014 § 6, built 2026-10-23).
///
/// **An acknowledgement, not a switch.** It does not turn a rail's check on
/// or off: a rail whose adapter declares `CallbackCheck::Signature` checks
/// every callback against `credentials.callback_signing_secret` whenever
/// one is configured, whatever this says. What `off` does is let a
/// **livemode** deployment boot on such a rail with no secret, the
/// operator's written statement that its callbacks go unverified;
/// `vpay_api::boot::boot_seeds` refuses that deployment otherwise
/// (`ConfigError::CallbackSigningSecretMissing`) and warns at every boot
/// that it says `off`.
///
/// Two contradictions refuse to boot in either mode, because a setting that
/// does nothing is one somebody believes in: `off` beside a configured
/// secret (`ConfigError::CallbackVerifyOffWithSecret`), and `off` on a rail
/// that checks no signature (`ConfigError::CallbackSigningSettingUnread`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CallbackVerification {
    /// The default: a rail that signs is expected to hold its secret.
    #[default]
    On,
    /// This deployment accepts that a signing rail's callbacks go unchecked.
    Off,
}

/// `providers[].callbacks.register` (RFC-0013 § 2).
///
/// No `Default`: an unset `register` is the rail's own default, which only
/// its adapter knows, so nothing here may pick one.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CallbackRegistration {
    /// List the account's endpoints, and create vpay's if it is missing.
    /// The default on most rails: the maintainer asked on 2026-10-22 that
    /// registration "be done automatically" (RFC-0013 open question 1). Not
    /// on `notchpay`, whose adapter declares `off` (2026-10-23).
    Ensure,
    /// List and report; never write. For a key allowed to read endpoints
    /// and not to create them.
    Check,
    /// Never ask the rail about endpoints. The operator registers it.
    Off,
}

/// `#[serde(default)]` for a `bool` yields `false`; [`ProviderHost::enabled`]
/// needs the other one. A named function rather than a literal because serde
/// only accepts a path here.
const fn default_true() -> bool {
    true
}

/// Redacts `credentials` (rail secrets: MTN subscription keys, Orange client
/// secrets, ...) while leaving every other field visible.
///
/// A derived `Debug` here would print every credential value in plaintext
/// the first time this type reaches a `{:?}`/`{:#?}` — a `tracing::debug!`
/// call, an `anyhow` error chain, a panic message — and for a payment
/// gateway that is a live-credential leak into whatever aggregates the
/// logs, not a hypothetical one. `code`, `host`, and `settings` stay on the
/// derive-equivalent path (printed via their own `Debug` impls) because an
/// operator reading a log line needs to know *which* rail and *which*
/// non-secret settings were loaded; only the credential *values* are the
/// hazard.
///
/// Credential *keys* are printed (e.g. `subscription_key`) with a fixed
/// `"[redacted]"` marker standing in for the value: knowing *which*
/// credentials loaded — did `api_key` come through at all — is the actual
/// debugging need after a boot failure; the value itself never is.
impl fmt::Debug for ProviderHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted_credentials: BTreeMap<&str, &str> = self
            .credentials
            .keys()
            .map(|key| (key.as_str(), "[redacted]"))
            .collect();
        f.debug_struct("ProviderHost")
            .field("code", &self.code)
            .field("enabled", &self.enabled)
            .field("host", &self.host)
            .field("callback_url", &self.callback_url)
            .field("callbacks", &self.callbacks)
            .field("currency", &self.currency)
            .field("settings", &self.settings)
            .field("credentials", &redacted_credentials)
            .finish()
    }
}

/// Decision record: [ADR-0012](../../../../docs/adr/0012-rail-configuration-requirements-in-config.md)
/// — this table is the one sanctioned provider-code match outside an adapter
/// crate, and it moves behind the port the day `required_settings()` exists.
/// The keys each rail's adapter cannot work without, checked at boot.
///
/// # Why a table keyed by provider code lives outside an adapter crate
///
/// ADR-0002 forbids branching on a provider *code* outside
/// `vpay-adapter-*`, and this is deliberately not that: nothing here selects
/// behaviour: it selects a *refusal to start*. The alternative — an adapter
/// declaring its own required keys through the port — is the better design
/// and is not built (the port has no `required_settings()` today), so this
/// table is the honest interim: one visible list, checked once, that fails a
/// deployment at boot instead of failing a payer's charge at 3am with
/// `ProviderError::Config`. Growing a rail means editing this list *and* an
/// adapter, which is the coupling to remove when the port grows the hook.
///
/// The contents mirror `docs/flows/adapter-mtn-momo.md` and
/// `docs/flows/adapter-orange-money.md`, which are the source of truth for
/// what each rail's API demands.
///
/// Orange's `merchant_key` sits under `credentials` rather than `settings`
/// (Step 3's decision 4): it is not a bearer secret, but it is per-merchant
/// material that already lives there in `config/application.yml`, and
/// `ProviderHost`'s `Debug` redacts `credentials` while printing `settings`
/// in full — so moving it would make it log-visible for no gain.
///
/// `notchpay` (RFC-0012 § 2, ADR-0031) is the first row that needs more than
/// presence: a channel from a closed list, one currency, and the livemode
/// rule on its two keys. Those are columns of this table rather than an `if`
/// on the code, so the table stays the one place a rail's boot rules live.
const REQUIRED_RAIL_KEYS: [RequiredRailKeys; 3] = [
    RequiredRailKeys {
        code: "mtn_momo",
        // `target_environment` is MTN's `X-Target-Environment` header
        // (`sandbox`, or the country product name in production) and
        // `api_user` is the UUID half of the Basic credential the token call
        // uses. Neither is secret; both are fatal to omit, because MTN
        // answers a missing target environment with a 500 whose body says
        // `NOT_ALLOWED_TARGET_ENVIRONMENT` — a failure that looks like the
        // rail is broken rather than like our YAML is.
        settings: &["target_environment", "api_user"],
        credentials: &["subscription_key", "api_key"],
        setting_values: &[],
        currencies: &[],
        test_marked_credentials: &[],
        livemode_acknowledgement: None,
    },
    RequiredRailKeys {
        code: "orange_money",
        settings: &[],
        credentials: &["merchant_key", "client_id", "client_secret"],
        setting_values: &[],
        currencies: &[],
        test_marked_credentials: &[],
        livemode_acknowledgement: None,
    },
    RequiredRailKeys {
        code: "notchpay",
        // `cm.mobile`, the only value the setting takes
        // (`vpay_adapter_notchpay::KNOWN_CHANNELS`): a charge routed by method
        // type is sent `cm.mtn` or `cm.orange` instead, per charge.
        // `description` is optional and not listed.
        settings: &["channel"],
        // Both keys, always. The private key is ADR-0031's condition 2: the
        // public key alone — the weaker shape Notch Pay's own documentation
        // describes for the read — never boots.
        credentials: &["public_key", "private_key"],
        setting_values: &[("channel", &["cm.mobile"])],
        // Notch Pay's XOF channels are other countries and another RFC.
        currencies: &["XAF"],
        // Notch Pay serves its sandbox and its production from one host, so
        // the livemode rule can only sit on the key (RFC-0012 § 2). Which
        // markers it reads is `TEST_KEY_MARKERS`'s. A live key's prefix is
        // not documented (§ 10 item 8).
        test_marked_credentials: &["public_key", "private_key"],
        // ADR-0031 condition 4, as the maintainer amended it on 2026-10-20:
        // in livemode the operator states, in the rail's own block, that
        // they accept what `public_key` exposes. A sandbox only warns.
        livemode_acknowledgement: Some(PublicKeyAcknowledgement {
            setting: "accept_public_key_exposure",
            credential: "public_key",
        }),
    },
];

/// One row of [`REQUIRED_RAIL_KEYS`].
struct RequiredRailKeys {
    code: &'static str,
    /// `settings` keys that must be present and non-blank.
    settings: &'static [&'static str],
    /// `credentials` keys that must be present and non-blank.
    credentials: &'static [&'static str],
    /// `settings` keys whose value must be one of a closed list.
    setting_values: &'static [(&'static str, &'static [&'static str])],
    /// The currencies the rail's adapter charges in; empty is any.
    currencies: &'static [&'static str],
    /// `credentials` keys whose value must contain one of
    /// [`TEST_KEY_MARKERS`] exactly when the deployment is not livemode.
    test_marked_credentials: &'static [&'static str],
    /// The `settings` key a livemode deployment must set to `"true"` before
    /// the rail boots, for a rail admitted under ADR-0031's public-key limb.
    livemode_acknowledgement: Option<PublicKeyAcknowledgement>,
}

/// [`RequiredRailKeys::livemode_acknowledgement`]: which setting
/// acknowledges which credential's exposure.
struct PublicKeyAcknowledgement {
    /// The `settings` key. `"true"` or `"false"` when present, in any mode.
    setting: &'static str,
    /// The `credentials` key whose exposure it accepts — named in the
    /// refusal, never its value.
    credential: &'static str,
}

/// What a rail test key carries, for the rows that list
/// `test_marked_credentials`: either marker makes a key a test key.
///
/// `test.` is what Notch Pay's sandbox keys were seen to carry on 2026-10-20:
/// on the maintainer's test-mode account both keys contain `test` followed by
/// `.` and neither contains `test_`
/// (`docs/status/verification/2026-10-20-notchpay-sandbox.md`). `test_` is
/// what Notch Pay's documentation says ("the `test_` prefix", `pk_test_…`),
/// and it stays: if some account's keys are shaped as documented, livemode
/// still refuses them. Reading `test_` alone refused every real sandbox key
/// outside livemode and admitted one in livemode.
const TEST_KEY_MARKERS: [&str; 2] = ["test.", "test_"];

impl ProviderHost {
    /// Projects this rail's YAML onto the [`ProviderConfig`] an adapter is
    /// handed at call time.
    ///
    /// This is the *only* place a `ProviderConfig` is built from
    /// configuration, so the callback-URL derivation, the currency parse and
    /// the timeout defaults cannot diverge between the server and the worker
    /// — two processes disagreeing about a rail's callback URL would be a
    /// defect with no symptom until a rail called the wrong host.
    ///
    /// `deployment` rather than a bare base URL: the derivation needs
    /// `public_base_url`, and passing the whole struct means a future rule
    /// that needs another deployment fact does not change this signature.
    ///
    /// The timeouts are [`vpay_provider::DEFAULT_CONNECT_TIMEOUT`] /
    /// [`vpay_provider::DEFAULT_REQUEST_TIMEOUT`] and are not configurable in
    /// YAML: no deployment has asked for a different budget, and a knob no
    /// one sets is a knob nobody has tested. The conformance suite overrides
    /// them by building a `ProviderConfig` directly, which is the one caller
    /// that genuinely needs a 100 ms deadline.
    ///
    /// # Errors
    ///
    /// [`ConfigError::UnknownCurrency`] if `currency` is not one
    /// [`vpay_core::Currency`] knows. `Config::validate_all` has already
    /// refused to boot on that, so reaching it here means a `ProviderHost`
    /// built in code rather than loaded from a file.
    pub fn to_provider_config(
        &self,
        deployment: &Deployment,
    ) -> Result<ProviderConfig, ConfigError> {
        Ok(ProviderConfig {
            base_url: self.host.url.clone(),
            callback_url: self.effective_callback_url(deployment),
            currency: Currency::from_code(&self.currency.to_ascii_uppercase())
                .map_err(|_| ConfigError::UnknownCurrency(self.currency.clone()))?,
            settings: self.settings.clone(),
            credentials: self.credentials.clone(),
            connect_timeout: vpay_provider::DEFAULT_CONNECT_TIMEOUT,
            request_timeout: vpay_provider::DEFAULT_REQUEST_TIMEOUT,
        })
    }

    /// The callback URL this rail will actually be given: the override if
    /// there is one, otherwise `docs/api/README.md`'s derived path.
    ///
    /// Separate from [`ProviderHost::to_provider_config`] so the livemode
    /// `https` rule can be checked against the *effective* value at boot —
    /// validating only an override would leave the derived form (the one
    /// almost every deployment uses) unchecked.
    #[must_use]
    pub fn effective_callback_url(&self, deployment: &Deployment) -> String {
        self.callback_url.clone().unwrap_or_else(|| {
            let base = deployment.public_base_url.trim_end_matches('/');
            format!("{base}/provider/{}/callback", self.code)
        })
    }
}

/// The deployment's policy for **outbound** webhook delivery — the top-level
/// `webhooks:` block.
///
/// Deliberately not part of [`MerchantClient::webhooks`], which is the list of
/// *destinations* one merchant registered. This is one answer for the whole
/// deployment, because the question it settles is about the network the worker
/// runs on and not about any merchant: may a delivery connect to an address on
/// it at all.
///
/// One field today. It is a struct rather than a bare `bool` on
/// [`Deployment`] so the next egress rule — an allowlist, a
/// per-endpoint override — has a home that does not move this one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct WebhookPolicy {
    /// Whether a webhook delivery may connect to a loopback, private,
    /// link-local, CGNAT, multicast or otherwise non-public address
    /// (`vpay_worker::ssrf`).
    ///
    /// `false` — the `#[serde(default)]`, and therefore what a deployment
    /// that has never heard of this key gets — means the worker resolves each
    /// endpoint's host, refuses every such address, and pins the connection to
    /// the addresses it vetted. That is the shape a livemode deployment must
    /// have: a merchant-supplied URL is POSTed to from *inside* the
    /// deployment's network, so without it `https://169.254.169.254/…` is a
    /// valid endpoint and the delivery is the request that reads the
    /// instance's credentials.
    ///
    /// `true` exists for one reason and it is not convenience: the compose
    /// stack's receiver (`wiremock-webhook`, `compose.e2e.yml`) and the
    /// integration suite's receiver container are private addresses, so a
    /// sandbox that refused them could not deliver a webhook at all. It is a
    /// *config file* selecting a value, never a code path (ADR-0003) — the
    /// same guard runs either way and the classification is identical; only
    /// the verdict on a private address changes.
    ///
    /// `deployment.livemode: true` with this `true` is refused at boot
    /// ([`ConfigError::PrivateWebhookTargetsInLivemode`]): the two together
    /// describe a production deployment that will POST a signed event body at
    /// its own metadata service if a merchant asks it to.
    #[garde(skip)]
    #[serde(default)]
    pub allow_private_targets: bool,
}

/// The `checkout:` block: where vpay's own hosted/embedded checkout page is
/// served from (Step 9, D3/D6).
///
/// Its own block rather than a field on [`Deployment`] because it describes a
/// **second deployable** — `frontends/apps/checkout`, a separate image and a
/// separate Ingress — and `deployment.public_base_url` is the API's own
/// origin, which a rail's callback URL is derived from. Conflating the two
/// would mean a deployment that serves checkout on its own host could not
/// say so without also moving every rail callback.
///
/// One field today, and a struct for [`WebhookPolicy`]'s reason: the next
/// checkout-wide setting has a home that does not move this one.
///
/// # Examples
///
/// Absent entirely is the fail-closed default — a deployment that has never
/// heard of this key serves no checkout page, and `POST
/// /v1/checkout/sessions` answers `checkout_not_configured` rather than
/// minting a `url` pointing at nothing:
///
/// ```
/// use vpay_config::CheckoutConfig;
///
/// let absent = CheckoutConfig::default();
/// assert_eq!(absent.public_base_url, None);
/// ```
///
/// ```
/// use vpay_config::CheckoutConfig;
///
/// let checkout: CheckoutConfig =
///     serde_yaml_ng::from_str("public_base_url: https://checkout.example\n")
///         .expect("the block a config file writes");
/// assert_eq!(
///     checkout.public_base_url.as_deref(),
///     Some("https://checkout.example")
/// );
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct CheckoutConfig {
    /// The origin (and optionally the path prefix) the checkout app is
    /// served from — what every payer link vpay mints is built on:
    /// `{public_base_url}/c/{cs_id}#{client_secret}` for hosted,
    /// `{public_base_url}/e/{cs_id}?key={pk}#{client_secret}` for embedded,
    /// and `{public_base_url}/c/{cs_id}/return?t={return_token}` for the
    /// return trip.
    ///
    /// `Option`, and `None` is a complete answer rather than a missing one:
    /// most deployments of this repository today serve no checkout page at
    /// all, and the honest behaviour for one of them is to refuse to create a
    /// session rather than to hand a merchant a `url` nothing serves.
    ///
    /// **A path prefix is allowed on purpose.** Whether production puts the
    /// checkout app on its own host (`https://checkout.example`) or under a
    /// path on the API host (`https://api.example/checkout`) is left to the
    /// maintainer by `docs/plans/2026-09-04-step9-hosted-checkout.md`'s
    /// "Decisions left to the maintainer", and the chart templates both. A
    /// query, a fragment or userinfo are refused —
    /// [`ConfigError::MalformedCheckoutBaseUrl`] — because vpay appends path
    /// segments to this value and there is no correct way to append a path to
    /// a URL that already has a query.
    ///
    /// Validated in `Config::validate_all`, not here, for
    /// [`MerchantClient::publishable_keys`]'s reason: the livemode rule
    /// cannot be seen from this struct alone.
    #[garde(skip)]
    #[serde(default)]
    pub public_base_url: Option<String>,

    /// Per-method icon overrides for the payer's native sheet, keyed by a
    /// **rail code** (`mtn_momo`) or a **method type** (`mtn_wallet`), valued
    /// by an absolute `https` URL of a PNG. A key with no entry here gets the
    /// default icon vpay serves itself (`GET /v1/browser/rail-icons/{name}`).
    ///
    /// Presentation only, like [`ProviderHost::display_name`]: it decides what
    /// a payer sees next to a method's name and nothing a charge does. The URL
    /// is handed to the payer's app verbatim, so it is bounded and must be
    /// `https` (`http` only off livemode); it is not fetched by vpay.
    #[garde(skip)]
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rail_icons: BTreeMap<String, String>,
}

/// One entry in the currency table
/// (`backends/migrations/0001_create-currencies.sql`).
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct CurrencyEntry {
    /// ISO-4217 alphabetic code, e.g. `XAF`.
    #[garde(length(min = 1))]
    pub code: String,
    /// Minor units per major unit, as a power of ten. Checked against
    /// [`vpay_core::Currency::exponent`] — the canonical table — by
    /// `Config::validate_all`, not just range-checked here: the exponent
    /// is a property of the currency itself, never a per-deployment choice.
    #[garde(range(min = 0, max = 4))]
    pub exponent: u32,
}

/// The whole loaded, validated configuration (ADR-0003).
///
/// `#[derive(Debug)]` is safe to keep here even though `providers` carries
/// [`ProviderHost::credentials`] (rail secrets): a derived `Debug` formats
/// each field by calling *that field's own* `Debug` impl, and
/// [`ProviderHost`] hand-writes one that redacts. There is no raw-memory
/// dump involved, so this composes correctly — proved in this module's
/// tests rather than just asserted here.
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct Config {
    #[garde(dive)]
    pub deployment: Deployment,
    #[garde(dive)]
    #[serde(default)]
    pub providers: Vec<ProviderHost>,
    #[garde(dive)]
    #[serde(default)]
    pub currencies: Vec<CurrencyEntry>,
    /// Statically registered merchant OAuth2 clients (ADR-0010). See
    /// `crate::oauth` for the shape and what boots refuse to start.
    #[garde(dive)]
    #[serde(default)]
    pub merchant_clients: Vec<MerchantClient>,
    /// How outbound webhook delivery may leave this deployment
    /// (`docs/flows/webhooks.md`). Absent means [`WebhookPolicy::default`] —
    /// private targets refused — so a document written before this key
    /// existed gets the safe answer rather than the permissive one.
    #[garde(dive)]
    #[serde(default)]
    pub webhooks: WebhookPolicy,
    /// Where vpay's own checkout page is served from
    /// (`docs/flows/browser-checkout.md`). Absent means this deployment
    /// serves none — see [`CheckoutConfig::public_base_url`].
    #[garde(dive)]
    #[serde(default)]
    pub checkout: CheckoutConfig,
    /// The one tenant the management console reads (VP-6a). `Option` because
    /// not every deployment serves the console: with none, `/dash/v1` and
    /// `/svc/v1` are not mounted and answer the honest `404`.
    #[garde(dive)]
    #[serde(default)]
    pub dashboard: Option<Dashboard>,
    /// The services that may call `/svc/v1`, each with the capabilities its
    /// keys carry (VP-6a). Empty means no service can pair a console key; the
    /// only way in is `vpay-server staff pair-key`, run by an operator.
    #[garde(dive)]
    #[serde(default)]
    pub service_clients: Vec<ServiceClient>,
    /// The dashboard's OAuth2 client (`docs/flows/dashboard-auth.md`): one of the
    /// two blocks of the `human_login` method (`auth.methods`, ADR-0037).
    /// `Option` because most deployments serve no staff sign-in; with the method
    /// permitted, the block present **and** [`Self::staff_auth`] present is what
    /// serves it, and either alone is refused at boot.
    #[garde(dive)]
    #[serde(default)]
    pub dashboard_client: Option<DashboardClient>,
    /// The two deployment secrets staff sign-in needs (ADR-0017): the other
    /// block of `human_login`. See [`StaffAuth`].
    #[garde(dive)]
    #[serde(default)]
    pub staff_auth: Option<StaffAuth>,
    /// How a payment-method type is routed to a rail (RFC-0008 as revised
    /// on 2026-10-23). Absent means every rail at
    /// [`vpay_core::routing::DEFAULT_WEIGHT`], so the rail code breaks every
    /// tie. See [`Routing`].
    #[garde(skip)]
    #[serde(default)]
    pub routing: Routing,
    /// Which ways of authenticating this deployment permits (ADR-0037).
    /// Absent permits all of them. See [`crate::auth`].
    #[garde(skip)]
    #[serde(default)]
    pub auth: crate::auth::AuthConfig,
    /// Privacy controls (ADR-0020).
    ///
    /// Provisional pending RFC-0002 D3 and D6. See PR #56/152.
    #[garde(dive)]
    #[serde(default)]
    pub privacy: PrivacyConfig,
}

/// `routing:`: the deployment's inputs to the router's score.
///
/// **Provisional**, as the score is: one input, a static weight. The
/// maintainer asked on 2026-10-23 for "a score of each payment solution for
/// each checkout", and RFC-0008's 2026-10-23 revision lists the components
/// that may follow (fee, health, latency). Each will add its own key here.
///
/// ```yaml
/// routing:
///   weights:
///     - rail: notchpay          # every type this rail serves
///       weight: 150
///     - rail: mtn_momo          # this type only, and it wins over the above
///       method_type: mtn_wallet
///       weight: 200
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Routing {
    /// Static weights, most specific first: a rail **and** a method type,
    /// else a rail, else [`vpay_core::routing::DEFAULT_WEIGHT`].
    #[serde(default)]
    pub weights: Vec<RoutingWeight>,
}

/// One `routing.weights[]` entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct RoutingWeight {
    /// A `providers[].code` this deployment configures.
    pub rail: String,
    /// A method type the rail's adapter serves (`mtn_wallet`,
    /// `orange_wallet`), or absent for every type it serves.
    #[serde(default)]
    pub method_type: Option<String>,
    /// From 0 to [`vpay_core::routing::MAX_WEIGHT`]. A higher weight wins;
    /// zero is still a candidate, last.
    pub weight: u32,
}

impl Routing {
    /// The weights as the router reads them.
    ///
    /// Call it on a [`Config`] that has passed [`Config::validate_all`],
    /// which refuses every entry this would have to guess about: an unknown
    /// or reserved method type is dropped here rather than routed.
    #[must_use]
    pub fn weights(&self) -> vpay_core::routing::Weights {
        self.weights.iter().fold(
            vpay_core::routing::Weights::none(),
            |weights, entry| match entry.method_type.as_deref() {
                None => weights.with(&entry.rail, None, entry.weight),
                Some(spelling) => match vpay_core::routing::MethodType::from_wire(spelling) {
                    Some(method_type) => weights.with(&entry.rail, Some(method_type), entry.weight),
                    None => weights,
                },
            },
        )
    }
}

/// `routing.weights`, checked against the providers this file configures.
///
/// Whether a rail's **adapter** serves the named type is a question about
/// linked code, so `vpay_api::boot::boot_seeds` asks it, where the YAML
/// meets the adapters; everything answerable from the file is answered here.
///
/// # Errors
///
/// [`ConfigError::UnknownRoutingRail`], [`ConfigError::UnknownMethodType`],
/// [`ConfigError::RoutingWeightTooLarge`] and
/// [`ConfigError::DuplicateRoutingWeight`].
fn validate_routing(routing: &Routing, providers: &[ProviderHost]) -> Result<(), ConfigError> {
    let mut seen = BTreeSet::new();
    for entry in &routing.weights {
        if !providers.iter().any(|provider| provider.code == entry.rail) {
            return Err(ConfigError::UnknownRoutingRail {
                rail: entry.rail.clone(),
            });
        }
        if let Some(spelling) = entry.method_type.as_deref()
            && vpay_core::routing::MethodType::from_wire(spelling).is_none()
        {
            return Err(ConfigError::UnknownMethodType {
                rail: entry.rail.clone(),
                method_type: spelling.to_owned(),
                reserved: vpay_core::routing::RESERVED_METHOD_TYPES.contains(&spelling),
            });
        }
        if entry.weight > vpay_core::routing::MAX_WEIGHT {
            return Err(ConfigError::RoutingWeightTooLarge {
                rail: entry.rail.clone(),
                weight: entry.weight,
            });
        }
        if !seen.insert((entry.rail.as_str(), entry.method_type.as_deref())) {
            return Err(ConfigError::DuplicateRoutingWeight {
                rail: entry.rail.clone(),
                method_type: entry.method_type.clone(),
            });
        }
    }
    Ok(())
}

/// The two deployment secrets staff sign-in needs
/// ([ADR-0017](../../../../docs/adr/0017-staff-authentication.md) decision 1).
///
/// The block's presence is, with [`DashboardClient`], what serves the
/// `human_login` method (`auth.methods`, ADR-0037): it is `Option` on
/// [`Config`] and absent means this deployment serves no password sign-in.
/// **Both secrets are required whenever it is written**, in every deployment
/// ([`ConfigError::StaffAuthSecretMissing`]); a login that cannot hash a
/// password or seal a TOTP seed is not a degraded login, it is none, and
/// refusing it at boot is the honest answer.
///
/// An unknown key is refused rather than ignored (`deny_unknown_fields`), so a
/// misspelt `sso:` is told so instead of leaving a deployment that believes it
/// has a single sign-on. `sso` is the one optional sub-block, and it is served
/// only with `human_login` (ADR-0037 decision 7): written while the method is
/// not permitted, the whole `staff_auth` block is refused
/// ([`ConfigError::AuthMethodDisabled`]).
///
/// Neither value is ever *used* by this crate. `vpay_api::staff_auth::StaffCredentials`
/// is what turns them into an argon2 secret input and an AES-256-GCM key, and
/// it is what refuses a key of the wrong length. Config's job is to carry
/// them and to refuse a deployment that wrote them as literals.
#[derive(Clone, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StaffAuth {
    /// argon2id's secret input, mixed into every staff password hash.
    ///
    /// **Losing this invalidates every `staff_members.password_hash` in the
    /// database.** It belongs in the same Secret as the RS256 signing key
    /// and has the same backup story; migration `0035` says so too, where an
    /// operator will look.
    ///
    /// No length rule here: any string is a usable argon2 secret, and a
    /// minimum would be a number this file invented. What is enforced is
    /// that a livemode deployment wrote it as a `${VAR}` rather than as a
    /// literal — the rule every other secret in this document already obeys.
    #[garde(skip)]
    #[serde(default)]
    pub password_pepper: Option<String>,

    /// The AES-256-GCM key `staff_members.totp_secret` is sealed under, base64url
    /// (unpadded) of exactly 32 bytes.
    ///
    /// Losing it invalidates every enrolled second factor. Deliberately a
    /// **different** value from [`Self::password_pepper`]: one is an argon2
    /// secret input and the other an AEAD key, and reusing one for both would
    /// mean rotating either forces rotating both.
    ///
    /// The length and the encoding are checked by
    /// `vpay_api::staff_auth::StaffCredentials::new` at boot rather than
    /// here, because that is where the constant that decides them lives —
    /// a second copy of "32" in this file is a second thing to keep in step.
    #[garde(skip)]
    #[serde(default)]
    pub totp_encryption_key: Option<String>,

    /// The addresses whose `X-Forwarded-For` this deployment believes
    /// (issue #79 item 1). Empty by default, which is the only safe default.
    ///
    /// Each entry is a literal address (`198.51.100.7`, `2001:db8::1`) or a
    /// CIDR block (`10.0.0.0/8`, `fd00::/8`). An Ingress controller's pod
    /// address is not stable, so a deployment that could only name literals
    /// would have to be re-configured on every reschedule — which is how an
    /// allow-list ends up as `0.0.0.0/0`.
    ///
    /// **Empty means the transport peer is the client address, always**, and
    /// that is what ADR-0017 shipped: `X-Forwarded-For` is caller-supplied on
    /// an unauthenticated route, and honouring it from an untrusted peer
    /// hands an attacker a fresh per-IP budget per request. Behind a proxy
    /// with this list empty the per-IP budget is the *deployment's*, which is
    /// a real cost and the reason this field exists.
    ///
    /// Parsed by `vpay_api::staff::client_address::TrustedProxies::parse` at
    /// boot rather than here, for [`Self::totp_encryption_key`]'s reason: the
    /// syntax is decided where the matching is. An entry that does not parse
    /// stops the staff login from mounting, loudly — see
    /// `vpay-server`'s `staff_login`.
    #[garde(skip)]
    #[serde(default)]
    pub trusted_proxies: Vec<String>,

    /// How many attempts each rate-limited action gets per window
    /// (issue #79 item 2). Absent means the documented defaults.
    #[garde(dive)]
    #[serde(default)]
    pub rate_limits: RateLimits,

    /// How long a `/dash/v1` access token lives, in seconds. Absent means
    /// [`StaffAuth::DEFAULT_ACCESS_TOKEN_TTL_SECONDS`] — the 900 the staff
    /// grant shipped with (issue #88 item 1).
    ///
    /// # Why this one is configurable and `/v1`'s is not
    ///
    /// `vpay_api::op::ACCESS_TOKEN_TTL_SECS` says in as many words that a TTL
    /// varying by YAML is "one more thing that can differ between the sandbox
    /// a merchant integrates against and the production they go live on".
    /// That argument is about a number **merchants** build against, and it is
    /// not weakened here: nothing outside this deployment ever sees a
    /// dashboard token. The one client is `frontends/apps/dashboard`, whose
    /// own server holds it, and the number is therefore an operational
    /// parameter rather than a published contract.
    ///
    /// What it buys is the thing the proactive re-mint could not otherwise
    /// have: an end-to-end run that actually **crosses** an expiry. At 900 s a
    /// browser test would have to sit for a quarter of an hour, so the
    /// behaviour that a staff member met fifteen minutes into every session
    /// was exercised by nothing (the exp28 review's finding F4). `compose.e2e.yml`
    /// sets a few seconds here and `dashboard.cy.ts` renders past it.
    ///
    /// # The bounds, and what each of them is
    ///
    /// **At least 10.** Below that the margin — 20 % of the TTL — is under two
    /// seconds, and every render would be a re-mint on any network at all.
    /// **At most 3600.** The floor is arithmetic; the ceiling is policy, and
    /// it is far below the real constraint: `vpay_api::op::keys::ROTATION_OVERLAP`
    /// is 24 hours, and a token must expire long before the key that signed
    /// it stops being published. One hour keeps a *revoked* session's already
    /// minted token — the residual ADR-0017's Consequences records — short.
    #[garde(range(min = 10, max = 3600))]
    #[serde(default = "StaffAuth::default_access_token_ttl_seconds")]
    pub access_token_ttl_seconds: u32,

    /// Single sign-on through an external OpenID Connect provider
    /// ([ADR-0030](../../../../docs/adr/0030-staff-sign-in-federates-to-an-oidc-provider.md)).
    ///
    /// **Present means active.** This is deployment configuration — which
    /// identity provider this deployment trusts — and not a feature flag:
    /// there is no `enabled` switch beside it, and a deployment that does not
    /// write the block gets no SSO routes that answer anything but "not
    /// configured". Password + TOTP sign-in is unaffected either way; it
    /// stays as the break-glass path.
    #[garde(dive)]
    #[serde(default)]
    pub sso: Option<StaffSso>,
}

/// The one OpenID Connect provider this deployment's staff may sign in
/// through ([ADR-0030](../../../../docs/adr/0030-staff-sign-in-federates-to-an-oidc-provider.md)).
///
/// # One issuer, per deployment, and the shape that reaches per-merchant
///
/// ADR-0019 § R3 left "per deployment or per merchant" open; ADR-0030 takes
/// it: per deployment. Everything in this block is therefore singular. The
/// `credentials` row already carries the issuer string, so a later move to
/// per-merchant issuers changes this block's cardinality and nothing in the
/// schema.
///
/// # Roles stay local
///
/// Nothing here — and no token claim — reads or writes `is_admin` or
/// `merchant_id` (ADR-0019 § R2). A member provisioned on first sign-in is a
/// non-admin bound to `dashboard_client.merchant_id`.
#[derive(Clone, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct StaffSso {
    /// The Issuer Identifier, written exactly as the provider publishes it —
    /// `https://auth.example/realms/staff` for Keycloak. Discovery
    /// (`<issuer>/.well-known/openid-configuration`) must answer an `issuer`
    /// equal to this **byte for byte**, and a token's `iss` must equal it the
    /// same way. No normalisation happens anywhere: a trailing slash is part
    /// of the identifier.
    #[garde(length(min = 1))]
    pub issuer: String,

    /// vpay's client identifier at the provider.
    #[garde(length(min = 1))]
    pub client_id: String,

    /// vpay's client secret at the provider (`client_secret_basic` at the
    /// token endpoint). A `${VAR}` reference in livemode, like every other
    /// secret in this document.
    #[garde(length(min = 1))]
    pub client_secret: String,

    /// **The dashboard's** callback — the URL the provider redirects the
    /// browser back to, e.g. `https://dashboard.example/api/auth/sso/callback`.
    /// Not a vpay URL: the dashboard app receives the `code` and hands it to
    /// vpay server-side. Must be registered at the provider as a valid
    /// redirect URI for `client_id`.
    #[garde(length(min = 1))]
    pub redirect_uri: String,

    /// Scopes requested. Must include `openid`. Defaults to
    /// `openid email profile`.
    #[garde(skip)]
    #[serde(default = "StaffSso::default_scopes")]
    pub scopes: Vec<String>,

    /// The provider group a person must be in to sign in at all, and to be
    /// provisioned on first sign-in. Required: an SSO block that admitted
    /// every account in a realm would make the realm's membership the
    /// staff list.
    #[garde(length(min = 1))]
    pub required_group: String,

    /// Which id_token claim carries the groups. A JSON array of strings, or
    /// one string. Defaults to `groups`.
    #[garde(length(min = 1))]
    #[serde(default = "StaffSso::default_groups_claim")]
    pub groups_claim: String,

    /// `acr` values that prove a second factor. An id_token is accepted only
    /// if its `acr` is in this list **or** its `amr` intersects
    /// [`Self::accepted_amr`]. May be empty if `accepted_amr` is not, and
    /// vice versa; both empty is a boot refusal (fail closed — ADR-0019 § R1).
    ///
    /// Provider-specific and not obvious: Keycloak's `acr` is a *level of
    /// authentication* (`"1"` after a password alone, `"0"` on an SSO-cookie
    /// re-entry), so listing its numbers proves nothing about a second factor
    /// unless the realm maps them deliberately. `accepted_amr` is usually the
    /// right one there (`["otp"]`).
    #[garde(skip)]
    #[serde(default)]
    pub accepted_acr: Vec<String>,

    /// `amr` values (RFC 8176) that prove a second factor, e.g. `["otp"]`.
    /// See [`Self::accepted_acr`].
    #[garde(skip)]
    #[serde(default)]
    pub accepted_amr: Vec<String>,
}

/// Redacts the client secret and prints everything else: the issuer, the
/// group and the MFA rule are exactly what an operator checks against the
/// provider's console from a startup log.
impl fmt::Debug for StaffSso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaffSso")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("client_secret", &"[redacted]")
            .field("redirect_uri", &self.redirect_uri)
            .field("scopes", &self.scopes)
            .field("required_group", &self.required_group)
            .field("groups_claim", &self.groups_claim)
            .field("accepted_acr", &self.accepted_acr)
            .field("accepted_amr", &self.accepted_amr)
            .finish()
    }
}

impl StaffSso {
    /// `openid email profile` — what a Keycloak realm's default client scopes
    /// offer, and the minimum that yields a display name and an address.
    fn default_scopes() -> Vec<String> {
        ["openid", "email", "profile"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// `groups`.
    fn default_groups_claim() -> String {
        "groups".to_owned()
    }
}

impl Default for StaffAuth {
    /// No secrets, no trusted proxies, the shipping limits and the shipping
    /// token TTL.
    ///
    /// Written out rather than derived, and that is the point: `#[derive]`
    /// would make [`Self::access_token_ttl_seconds`] **zero**, which
    /// `garde` refuses — so a deployment that never wrote the key would fail
    /// validation, and a test that built the struct with `..default()` would
    /// mint tokens that expired the instant they were signed.
    fn default() -> Self {
        Self {
            password_pepper: None,
            totp_encryption_key: None,
            trusted_proxies: Vec::new(),
            rate_limits: RateLimits::default(),
            access_token_ttl_seconds: Self::default_access_token_ttl_seconds(),
            sso: None,
        }
    }
}

/// One fixed-window budget: how many attempts, over how long.
///
/// A *policy per action* rather than one pair of numbers for the whole
/// deployment, because the two actions counted are not the same kind of
/// event. Signing in is something a person does from a login form having
/// possibly mistyped a generated one-time password; re-presenting a current
/// password is something a person does inside a session that has already
/// proved two factors, where a wrong answer is far more likely to be an
/// attacker holding a stolen cookie than a typo.
///
/// Configurable at all — rather than two constants — for one reason that is
/// worth stating plainly, because "make the security parameter tunable" is
/// usually a smell: the budget stopped being per-replica on 2026-09-10, and
/// a number that was chosen for a limiter three replicas multiplied by three
/// is not obviously the right number for a limiter that no longer does. A
/// deployment that measures its own traffic can now say so without a release,
/// and `docs/flows/dashboard-auth.md` carries the defaults and the argument
/// for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct RateLimitPolicy {
    /// Attempts admitted per window. The `n+1`th is refused with `429`.
    ///
    /// At least one: a policy of zero would refuse the first attempt, which
    /// is a deployment nobody can sign in to, spelled as a number rather than
    /// as a decision.
    #[garde(range(min = 1))]
    pub attempts: u32,
    /// How long one window lasts, in seconds.
    ///
    /// At least one. Fixed, not sliding: an attacker who straddles a window
    /// boundary gets twice `attempts` in one instant, which
    /// `vpay_api::staff::rate_limit`'s header states rather than hides.
    #[garde(range(min = 1))]
    pub window_seconds: u32,
}

/// The policy for each rate-limited action.
///
/// A closed struct and not a map keyed by an action name: a typo'd key in a
/// map is a policy that silently does not apply, and the failure is a limit
/// that is looser than the operator wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct RateLimits {
    /// Both legs of a sign-in — `POST /staff/login` and `POST /staff/totp` —
    /// on one shared budget per email and per address.
    ///
    /// One budget across the two legs is ADR-0017 decision 2 and it is not
    /// changed here: the second factor is six digits on a path with no
    /// argon2id, so a separate budget for it would be a second, independent
    /// allowance for the cheapest credential in the design to guess.
    #[garde(dive)]
    #[serde(default = "RateLimits::default_sign_in")]
    pub sign_in: RateLimitPolicy,

    /// The **current-password** check on `POST /staff/password`
    /// (issue #79 item 3).
    ///
    /// Its own budget because its own key is: a password change is counted
    /// per *session*, not per email or per address, because the caller has
    /// already presented a session token and that is the narrowest thing
    /// that identifies them. Tighter than [`Self::sign_in`] because there is
    /// no one-time password to mistype here — the person is typing a
    /// password they chose.
    #[garde(dive)]
    #[serde(default = "RateLimits::default_change_password")]
    pub change_password: RateLimitPolicy,
}

impl RateLimits {
    /// Ten attempts per five minutes.
    ///
    /// The numbers `vpay_api::staff::rate_limit` carried as constants until
    /// 2026-09-10, unchanged. Ten is high enough that a person who mistypes a
    /// generated one-time password twice and then fetches it from a terminal
    /// is not locked out of their own first login, and low enough that online
    /// guessing is not a strategy.
    ///
    /// Left at ten although the budget is now shared by every replica rather
    /// than held per replica — which makes it strictly stricter than what
    /// shipped — because lowering it is a *policy* change with a stated
    /// rationale behind the current value, and this change's subject is where
    /// the counter lives. `docs/status.md` records it as a maintainer
    /// decision rather than taking it in passing.
    fn default_sign_in() -> RateLimitPolicy {
        RateLimitPolicy {
            attempts: 10,
            window_seconds: 300,
        }
    }

    /// Five attempts per five minutes.
    ///
    /// Half of [`Self::default_sign_in`], for the reason
    /// [`Self::change_password`] gives: nothing here is a printed password
    /// somebody is copying by hand.
    fn default_change_password() -> RateLimitPolicy {
        RateLimitPolicy {
            attempts: 5,
            window_seconds: 300,
        }
    }
}

impl Default for RateLimits {
    fn default() -> Self {
        Self {
            sign_in: Self::default_sign_in(),
            change_password: Self::default_change_password(),
        }
    }
}

/// Privacy controls and account-holder lookup configuration (ADR-0020).
///
/// Provisional pending RFC-0002 D3 and D6. See PR #56/152.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Validate)]
#[serde(rename_all = "snake_case")]
pub struct PrivacyConfig {
    /// Deployment secret used to key HMAC-SHA256 digests of phone numbers for
    /// account-holder lookup audit logs (ADR-0020 §3, provisional pending RFC-0002 D3).
    #[garde(skip)]
    #[serde(default)]
    pub lookup_audit_salt: Option<String>,

    /// Account-holder lookup rate limit budget per credential.
    ///
    /// Provisional pending RFC-0002 D6. The budget must come from configuration
    /// with no code default.
    #[garde(dive)]
    #[serde(default)]
    pub lookup_rate_limit: Option<RateLimitPolicy>,
}

impl fmt::Debug for PrivacyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrivacyConfig")
            .field(
                "lookup_audit_salt",
                &self.lookup_audit_salt.as_deref().map(|_| "[redacted]"),
            )
            .field("lookup_rate_limit", &self.lookup_rate_limit)
            .finish()
    }
}

/// Prints presence for the two secrets and the values of everything else.
///
/// The secrets are redacted for the reason [`ProviderHost`]'s redaction does
/// not apply to them: a pepper has no structure and a key is 32 random bytes,
/// so there is no useful non-secret half to show. The proxy allow-list and
/// the limits are the opposite — they are exactly what an operator wants to
/// read back out of a startup log to check that the file they edited is the
/// file this process loaded.
impl fmt::Debug for StaffAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaffAuth")
            .field(
                "password_pepper",
                &self.password_pepper.as_deref().map(|_| "[redacted]"),
            )
            .field(
                "totp_encryption_key",
                &self.totp_encryption_key.as_deref().map(|_| "[redacted]"),
            )
            .field("trusted_proxies", &self.trusted_proxies)
            .field("rate_limits", &self.rate_limits)
            .field("access_token_ttl_seconds", &self.access_token_ttl_seconds)
            .field("sso", &self.sso)
            .finish()
    }
}

impl StaffAuth {
    /// The `/dash/v1` access-token TTL a deployment that says nothing gets.
    ///
    /// 900 seconds — the value `vpay_api::op::ACCESS_TOKEN_TTL_SECS` carried
    /// for both halves of the OP until 2026-09-10, unchanged, so that not
    /// writing the key is exactly what shipped.
    pub const DEFAULT_ACCESS_TOKEN_TTL_SECONDS: u32 = 900;

    /// [`Self::DEFAULT_ACCESS_TOKEN_TTL_SECONDS`], for `serde`.
    fn default_access_token_ttl_seconds() -> u32 {
        Self::DEFAULT_ACCESS_TOKEN_TTL_SECONDS
    }

    /// Both secrets, or `None` if either is missing.
    ///
    /// A pair rather than two accessors, because a deployment with one of
    /// them can do nothing: it can hash a password it cannot pair with a
    /// second factor, or seal a secret for an account whose password it
    /// cannot check. `vpay-server` uses this to decide whether the staff
    /// login mounts at all.
    #[must_use]
    pub fn both(&self) -> Option<(&str, &str)> {
        Some((
            self.password_pepper.as_deref()?,
            self.totp_encryption_key.as_deref()?,
        ))
    }
}

impl Config {
    /// Loads, resolves `${ENV}` placeholders against the real process
    /// environment, and validates — steps 1-3 of the boot sequence
    /// (`docs/flows/configuration.md`). `path` is `CommonArgs::config`,
    /// `profile` is `CommonArgs::profile`.
    ///
    /// # Errors
    /// See [`ConfigError`]. A validation failure here means the caller must
    /// exit non-zero without serving traffic (ADR-0003) — this function
    /// never returns a half-valid `Config`.
    /// # Examples
    ///
    /// There is no implicit default path (ADR-0003 wants an explicit file per
    /// deployment, and guessing one would be exactly the silent behaviour this
    /// repo forbids):
    ///
    /// ```
    /// use vpay_config::{Config, ConfigError};
    ///
    /// assert_eq!(
    ///     Config::load(None, "sandbox").expect_err("no path was given"),
    ///     ConfigError::MissingPath,
    /// );
    /// ```
    ///
    /// A typo'd path is reported as itself. Figment alone is lenient about a
    /// missing file — it yields an empty document — which would turn one wrong
    /// character into a pile of downstream validation errors naming fields the
    /// operator never wrote:
    ///
    /// ```
    /// use std::path::Path;
    ///
    /// use vpay_config::{Config, ConfigError};
    ///
    /// let typo = Path::new("config/aplication.yml");
    /// let error = Config::load(Some(typo), "sandbox").expect_err("no such file");
    /// assert!(
    ///     matches!(error, ConfigError::FileNotFound(ref named) if named.contains("aplication")),
    ///     "the refusal names the path that was actually tried: {error}",
    /// );
    /// ```
    pub fn load(path: Option<&Path>, profile: &str) -> Result<Self, ConfigError> {
        Self::load_with_env(path, profile, &|key: &str| std::env::var(key).ok())
    }

    /// As [`Config::load`], but `${ENV}` placeholders resolve through `env`
    /// instead of the real process environment.
    ///
    /// This is the injection point that makes the fatal-on-missing-var path
    /// testable without touching real process env: `std::env::set_var` is
    /// `unsafe` as of edition 2024, and this workspace forbids `unsafe`
    /// outright with no test carve-out (see `cli.rs`'s own note on the same
    /// constraint). A plain `&dyn Fn` also happens to be the better design
    /// regardless of testability — it makes the dependency on the
    /// environment explicit at the call site instead of implicit inside the
    /// function body.
    ///
    /// # Errors
    /// See [`ConfigError`].
    pub fn load_with_env(
        path: Option<&Path>,
        profile: &str,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, ConfigError> {
        let base_path = path.ok_or(ConfigError::MissingPath)?;
        if !base_path.is_file() {
            return Err(ConfigError::FileNotFound(base_path.display().to_string()));
        }

        let mut figment = Figment::new().merge(Yaml::file(base_path));
        if let Some(overlay_path) = profile_overlay_path(base_path, profile)
            && overlay_path.is_file()
        {
            figment = figment.merge(Yaml::file(&overlay_path));
        }

        let mut raw: figment::value::Value = figment
            .extract()
            .map_err(|e| ConfigError::Load(base_path.display().to_string(), e.to_string()))?;

        reject_near_misses(&raw)?;

        // Before step 2, because after it there is nothing left to ask —
        // see this module's header.
        let raw_secrets = RawSecrets::from_document(&raw);

        resolve_placeholders(&mut raw, env)?;

        // `figment::value::Value` and `serde_yaml_ng::Value` are different
        // crates' types with no direct conversion between them. Figment's
        // `Value` already implements `Serialize`
        // (`figment::value::ser::impl Serialize for Value`), so round-
        // tripping through YAML text reuses well-worn serde machinery
        // instead of hand-rolling a `serde::Deserializer` over Figment's
        // tree.
        let yaml_text =
            serde_yaml_ng::to_string(&raw).map_err(|e| ConfigError::Shape(e.to_string()))?;
        let config: Self =
            serde_yaml_ng::from_str(&yaml_text).map_err(|e| ConfigError::Shape(e.to_string()))?;

        config.validate_all(&raw_secrets)?;
        Ok(config)
    }

    /// Runs every validation rule: `garde`'s structural derive, then the
    /// existing tested guard rules (`validate_host`, `validate_secret`)
    /// over every provider, then the currency-table checks.
    fn validate_all(&self, raw_secrets: &RawSecrets) -> Result<(), ConfigError> {
        self.validate()
            .map_err(|report| ConfigError::Validation(report.to_string()))?;

        let livemode = self.deployment.livemode;

        // First of all: which surfaces this process even mounts (ADR-0022)
        // is a property of the whole deployment, checked before anything
        // that depends on *what* is being served. `enabled_surfaces` raises
        // its own `ConfigError` for an empty or unknown list; a valid
        // resolution is discarded here on purpose — this call exists only
        // to fail boot early, and the router build (`vpay_api::router`) is
        // where the resolved value is actually used.
        let surfaces = self.deployment.enabled_surfaces()?;

        // Right after, for the same reason: which ways of authenticating are
        // permitted (ADR-0037) decides which blocks may exist at all, so a
        // contradiction is named here, not as whichever per-merchant rule
        // would have tripped on the block first.
        let auth_methods = self.auth_methods()?;
        crate::auth::validate_auth_methods(self, &auth_methods, surfaces)?;
        let machine_tokens = auth_methods.permits(crate::auth::AuthMethod::MachineTokens);

        // Before any per-merchant rule, because it is not one: this is a
        // property of the whole deployment, and a file that carries it is
        // wrong however its merchants are written. Answering it first also
        // means the boot failure names the contradiction rather than
        // whichever endpoint happened to be validated first.
        if livemode && self.webhooks.allow_private_targets {
            return Err(ConfigError::PrivateWebhookTargetsInLivemode);
        }
        // Uniqueness is a property of the *list*, so it is checked over the
        // whole list before any single rail's rules run. Otherwise the first
        // entry's own defect (a missing key, a bad currency) would be
        // reported instead of the duplicate, and an operator would fix the
        // named problem and hit the real one on the next boot.
        let mut seen_providers = BTreeSet::new();
        for provider in &self.providers {
            if !seen_providers.insert(provider.code.as_str()) {
                return Err(ConfigError::DuplicateProviderCode(provider.code.clone()));
            }
        }
        for provider in &self.providers {
            // Both destinations first — where we call the rail, and where the
            // rail calls us — then what we authenticate with, then whether the
            // block is complete. The order is what an operator reads: an
            // unreachable or plaintext endpoint makes every later question
            // moot.
            validate_host(&provider.host, livemode)?;
            // The *effective* callback URL, not just an override: the derived
            // form is what almost every deployment uses, and a livemode
            // deployment whose `public_base_url` is `http://` would otherwise
            // hand a live rail an unencrypted callback host that nothing
            // checked. Reuses `validate_host` for the same reason
            // `console::validate_dashboard` does — a callback URL is
            // structurally the same kind of destination, and a leftover
            // `localhost`/`wiremock` one in production is exactly as
            // dangerous. The synthetic `label` only feeds the stub-marker
            // search and is stored nowhere.
            validate_host(
                &HostEntry {
                    url: provider.effective_callback_url(&self.deployment),
                    label: format!("{} callback", provider.code),
                },
                livemode,
            )?;
            for key in provider.credentials.keys() {
                // The value **as written**, never `provider.credentials[key]`
                // — that one has been through step 2. `as_written` answering
                // `None` fails closed for the same reason the rule exists.
                let as_written = raw_secrets.provider_credential_as_written(&provider.code, key);
                validate_secret(
                    &format!("{}.{key}", provider.code),
                    as_written.unwrap_or(""),
                    livemode,
                )?;
            }
            // The currency is checked here, not only when
            // `to_provider_config` runs, because that call happens per
            // request: an unknown code would otherwise be a 500 on a
            // merchant's confirm rather than a refusal to start.
            Currency::from_code(&provider.currency.to_ascii_uppercase())
                .map_err(|_| ConfigError::UnknownCurrency(provider.currency.clone()))?;
            validate_required_rail_keys(provider, livemode)?;
            validate_provider_display_name(provider)?;
        }
        // After the providers, because every entry names one.
        validate_routing(&self.routing, &self.providers)?;

        let mut seen_currencies = BTreeSet::new();
        for entry in &self.currencies {
            if !seen_currencies.insert(entry.code.as_str()) {
                return Err(ConfigError::DuplicateCurrencyCode(entry.code.clone()));
            }
            let canonical = Currency::from_code(&entry.code)
                .map_err(|_| ConfigError::UnknownCurrency(entry.code.clone()))?;
            if canonical.exponent() != entry.exponent {
                return Err(ConfigError::CurrencyExponentMismatch {
                    code: entry.code.clone(),
                    given: entry.exponent,
                    expected: canonical.exponent(),
                });
            }
        }

        // `client_id` is one namespace across every merchant and every service
        // (the kill switch, `disabled_clients`, is keyed by it) — checked
        // before either kind's own rules so a duplicate is reported as exactly
        // that, not as whichever per-kind rule happens to run first.
        let mut seen_client_ids = BTreeSet::new();
        for merchant in &self.merchant_clients {
            if !seen_client_ids.insert(merchant.client_id.as_str()) {
                return Err(ConfigError::DuplicateClientId(merchant.client_id.clone()));
            }
        }
        for service in &self.service_clients {
            if !seen_client_ids.insert(service.client_id.as_str()) {
                return Err(ConfigError::DuplicateClientId(service.client_id.clone()));
            }
        }
        if let Some(dashboard) = &self.dashboard_client
            && !seen_client_ids.insert(dashboard.client_id.as_str())
        {
            return Err(ConfigError::DuplicateClientId(dashboard.client_id.clone()));
        }

        // Tenancy, not identity: two credentials mapping to one
        // `merchant_id` would be two clients that can read and cancel each
        // other's payment intents, and `/v1` has no second check that would
        // notice (see `MerchantClient::merchant_id`). Checked over merchants
        // only — a service has no `merchant_id` and is not a tenant.
        let mut seen_merchant_ids = BTreeSet::new();
        for merchant in &self.merchant_clients {
            if !seen_merchant_ids.insert(merchant.merchant_id.as_str()) {
                return Err(ConfigError::DuplicateMerchantId(
                    merchant.merchant_id.clone(),
                ));
            }
        }

        // RFC-0009 § 6 (Phase A): a deployment serving two or more distinct
        // `merchant_id`s must declare `deployment.legal_entity`, and every
        // merchant must claim that same `legal_entity` so a second company
        // cannot share rail-level accounts before Phase B. A single-merchant
        // deployment keeps both fields optional, except an explicit mismatch
        // is still refused.
        if let Some(le) = &self.deployment.legal_entity {
            if le.id.trim().is_empty() {
                return Err(ConfigError::Validation(
                    "deployment.legal_entity.id must not be blank".to_owned(),
                ));
            }
            if le.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
                return Err(ConfigError::Validation(
                    "deployment.legal_entity.name must not be blank".to_owned(),
                ));
            }
        }
        for merchant in &self.merchant_clients {
            if merchant
                .legal_entity
                .as_deref()
                .is_some_and(|le| le.trim().is_empty())
            {
                return Err(ConfigError::Validation(format!(
                    "merchant_clients[{}].legal_entity must not be blank",
                    merchant.client_id
                )));
            }
        }
        let deployment_le = self
            .deployment
            .legal_entity
            .as_ref()
            .map(|le| le.id.as_str());
        if self.merchant_clients.len() >= 2 {
            let Some(expected_le) = deployment_le else {
                return Err(ConfigError::MerchantsWithoutLegalEntity {
                    merchant_ids: seen_merchant_ids.into_iter().map(str::to_owned).collect(),
                });
            };
            for merchant in &self.merchant_clients {
                if merchant.legal_entity.as_deref() != Some(expected_le) {
                    return Err(ConfigError::MerchantOfAnotherLegalEntity {
                        merchant_id: merchant.merchant_id.clone(),
                        merchant_legal_entity: merchant.legal_entity.clone(),
                        deployment_legal_entity: Some(expected_le.to_owned()),
                    });
                }
            }
        } else if let Some(merchant) = self.merchant_clients.first()
            && let Some(merchant_le) = merchant.legal_entity.as_deref()
            && deployment_le != Some(merchant_le)
        {
            return Err(ConfigError::MerchantOfAnotherLegalEntity {
                merchant_id: merchant.merchant_id.clone(),
                merchant_legal_entity: Some(merchant_le.to_owned()),
                deployment_legal_entity: deployment_le.map(str::to_owned),
            });
        }

        // Uniqueness across *every* merchant, before any single key's own
        // shape is checked, for the reason the provider-code walk above runs
        // in that order: otherwise the first duplicate's own malformation
        // would be reported instead of the collision, and an operator would
        // fix the named problem and hit the real one on the next boot.
        let mut seen_publishable_keys: BTreeMap<&str, &str> = BTreeMap::new();
        for merchant in &self.merchant_clients {
            for key in &merchant.publishable_keys {
                if let Some(first) =
                    seen_publishable_keys.insert(key.as_str(), merchant.client_id.as_str())
                {
                    return Err(ConfigError::DuplicatePublishableKey {
                        key: key.clone(),
                        first: first.to_owned(),
                        second: merchant.client_id.clone(),
                    });
                }
            }
        }

        // Uniqueness across every merchant, before any single origin's own
        // shape is checked, for the reason the publishable-key walk above
        // runs in that order.
        let mut seen_checkout_origins: BTreeMap<&str, &str> = BTreeMap::new();
        for merchant in &self.merchant_clients {
            for origin in &merchant.checkout_origins {
                if let Some(first) =
                    seen_checkout_origins.insert(origin.as_str(), merchant.client_id.as_str())
                {
                    return Err(ConfigError::DuplicateCheckoutOrigin {
                        origin: origin.clone(),
                        first: first.to_owned(),
                        second: merchant.client_id.clone(),
                    });
                }
            }
        }

        // The deployment's own checkout block, before the per-merchant rule
        // that depends on it: an operator whose base URL is malformed should
        // be told *that*, not that a merchant's origins have no page to
        // frame.
        if let Some(base_url) = self.checkout.public_base_url.as_deref() {
            validate_checkout_base_url(base_url, livemode)?;
        }
        validate_rail_icons(&self.checkout.rail_icons, livemode)?;

        for merchant in &self.merchant_clients {
            validate_merchant_client(merchant, machine_tokens)?;
            validate_publishable_keys(merchant, livemode)?;
            validate_display_name(merchant)?;
            validate_checkout_origins(merchant, livemode)?;
            validate_invoice_urls(merchant, livemode)?;
            if !merchant.checkout_origins.is_empty() && self.checkout.public_base_url.is_none() {
                return Err(ConfigError::CheckoutOriginsWithoutBaseUrl {
                    client_id: merchant.client_id.clone(),
                });
            }
            validate_webhook_endpoints(merchant, livemode, raw_secrets)?;
        }
        // After the per-merchant rules, because a duplicate cannot be
        // recognised until both sides parse; a whole-document rule like the
        // dashboard one below it. Spans merchants and services: one key in both
        // lists would be a merchant that is also vaam.
        for service in &self.service_clients {
            validate_service_client(service, self.dashboard.as_ref())?;
        }
        validate_cose_keys(
            self.merchant_clients
                .iter()
                .map(|merchant| (merchant.client_id.as_str(), merchant.cose_keys.as_slice()))
                .chain(
                    self.service_clients
                        .iter()
                        .map(|service| (service.client_id.as_str(), service.cose_keys.as_slice())),
                ),
        )?;
        if let Some(dashboard) = &self.dashboard {
            // A property of the *document*, not of the block: the set of
            // tenants is whatever `merchant_clients[].merchant_id` enumerates.
            validate_dashboard(dashboard, &self.merchant_clients)?;
        }
        // The `human_login` blocks (ADR-0037). `validate_auth_methods` already
        // proved they are both there, or both absent, and that the method is
        // permitted; what is left is what each one says.
        if let Some(client) = &self.dashboard_client {
            validate_dashboard_client(client, livemode)?;
            // Whole-document rules, for the reason the duplicate-`client_id`
            // check lives here: each compares the registration to a *different*
            // entry in the document.
            validate_dashboard_client_binding(client, &self.merchant_clients)?;
            validate_no_merchant_claims_the_dashboard_client(client, &self.merchant_clients)?;
            if let Some(dashboard) = &self.dashboard
                && dashboard.merchant_id != client.merchant_id
            {
                return Err(ConfigError::DashboardTenantMismatch {
                    dashboard: dashboard.merchant_id.clone(),
                    client: client.merchant_id.clone(),
                });
            }
        }
        if let Some(staff_auth) = &self.staff_auth {
            validate_staff_auth(staff_auth, livemode, raw_secrets)?;
            // After the secrets: an `sso` block is judged against a login that
            // can run, and `validate_auth_methods` has already proved that
            // `human_login` is permitted and that `dashboard_client` is here.
            if let Some(sso) = &staff_auth.sso {
                validate_staff_sso(sso, livemode, raw_secrets)?;
            }
        }
        if let Some(salt) = &self.privacy.lookup_audit_salt {
            if livemode && salt.trim().is_empty() {
                return Err(ConfigError::MissingPrivacyLookupAuditSalt);
            }
            validate_secret(
                "privacy.lookup_audit_salt",
                raw_secrets
                    .privacy_as_written("lookup_audit_salt")
                    .unwrap_or(""),
                livemode,
            )?;
            // A configured audit salt enables account-holder lookups, and a
            // lookup without a rate limit is the per-credential control being
            // silently absent (PR #396, stephane-segning P1). Fail closed at
            // boot rather than serve unlimited lookups under a config that
            // documented the control and left it out.
            if self.privacy.lookup_rate_limit.is_none() {
                return Err(ConfigError::MissingPrivacyLookupRateLimit);
            }
        } else if livemode && self.privacy.lookup_rate_limit.is_some() {
            return Err(ConfigError::MissingPrivacyLookupAuditSalt);
        }

        Ok(())
    }
}

/// The pre-resolution text of every secret in the document: each
/// `providers[].credentials` value, keyed by `(provider code, credential
/// key)`, and each `merchant_clients[].webhooks[].secrets` entry, keyed by
/// `(client id, endpoint id)` and held in configuration order.
///
/// # Why the webhook half is here and not checked at the value
///
/// It is the same question `providers[].credentials` asks — *was this
/// written as a `${VAR}` reference?* — and it stops being answerable the
/// moment step 2 has run, for exactly the same reason. Before Step 5 the
/// walk covered only `providers`, so a livemode config with
/// `secrets: [whsec_literal]` booted clean
/// (`docs/plans/2026-09-03-step5-webhooks.md`, S3).
///
/// # Why a side table and not a field on [`ProviderHost`]
///
/// `ProviderHost` is the *resolved* configuration — it is what a rail
/// adapter is eventually handed, and every consumer of it wants the value,
/// not the placeholder. Carrying both halves on it would put a second,
/// almost-identical map in front of every caller (and in `Debug`, where a
/// literal secret would then be printed by whichever of the two nobody
/// remembered to redact). This map exists for the length of one
/// [`Config::load_with_env`] call and is dropped when validation ends.
///
/// It is read from the *merged* document, so a credential supplied by a
/// profile overlay is the one checked — the overlay is what a livemode
/// deployment actually edits.
#[derive(Debug, Default)]
struct RawSecrets {
    /// `(providers[].code, credential key)` -> the value as written.
    provider_credentials: BTreeMap<(String, String), String>,
    /// `(merchant_clients[].client_id, webhooks[].id)` -> every `secrets:`
    /// entry as written, in configuration order.
    ///
    /// A `Vec` keyed by the endpoint rather than a map keyed by
    /// `(client, endpoint, index)`, because the rule is applied by walking
    /// the *resolved* endpoint's `secrets` with `enumerate()` and asking
    /// this table for the same position. Positional matching is what makes a
    /// resolved value traceable back to its own text at all: two secrets on
    /// one endpoint are two different strings with no key to tell them apart.
    webhook_secrets: BTreeMap<(String, String), Vec<String>>,
    /// `staff_auth.<field>` -> the value as written (ADR-0017). A flat map
    /// keyed by the field name, because unlike the two above there is exactly
    /// one `staff_auth` block in a document and its keys are a closed set.
    staff_auth: BTreeMap<String, String>,
    /// `privacy.<field>` -> the value as written (ADR-0020).
    privacy: BTreeMap<String, String>,
}

impl RawSecrets {
    /// Walks the merged, **unresolved** document for
    /// `providers[].credentials` and `merchant_clients[].webhooks[].secrets`.
    ///
    /// Every shape mismatch is skipped rather than reported: this runs
    /// before `serde` has had a chance to say the document is not a
    /// `Config` at all, so a malformed `providers` block must not produce a
    /// worse error message here than the shape error the caller is about to
    /// get anyway. A skipped entry is not a silently passed one — see
    /// [`Self::provider_credential_as_written`].
    fn from_document(document: &figment::value::Value) -> Self {
        Self {
            provider_credentials: Self::provider_credentials_from(document),
            webhook_secrets: Self::webhook_secrets_from(document),
            staff_auth: Self::staff_auth_from(document),
            privacy: Self::privacy_from(document),
        }
    }

    fn provider_credentials_from(
        document: &figment::value::Value,
    ) -> BTreeMap<(String, String), String> {
        use figment::value::Value;

        let mut out = BTreeMap::new();
        let Some(providers) = document.find_ref("providers").and_then(Value::as_array) else {
            return out;
        };
        for provider in providers {
            let Some(dict) = provider.as_dict() else {
                continue;
            };
            let Some(code) = dict.get("code").and_then(Value::as_str) else {
                continue;
            };
            let Some(credentials) = dict.get("credentials").and_then(Value::as_dict) else {
                continue;
            };
            for (key, value) in credentials {
                if let Some(text) = value.as_str() {
                    out.insert((code.to_owned(), key.clone()), text.to_owned());
                }
            }
        }
        out
    }

    /// The same walk for webhook secrets.
    ///
    /// A non-string entry (`secrets: [{}]`, `secrets: [7]`) is pushed as an
    /// empty string rather than skipped, so the *positions* still line up
    /// with the resolved list: dropping it would shift every later secret
    /// onto its neighbour's text and check the wrong value against the wrong
    /// rule. An empty string fails the livemode rule, which is the fail-closed
    /// answer for a value this walk could not read.
    fn webhook_secrets_from(
        document: &figment::value::Value,
    ) -> BTreeMap<(String, String), Vec<String>> {
        use figment::value::Value;

        let mut out = BTreeMap::new();
        let Some(clients) = document
            .find_ref("merchant_clients")
            .and_then(Value::as_array)
        else {
            return out;
        };
        for client in clients {
            let Some(dict) = client.as_dict() else {
                continue;
            };
            let Some(client_id) = dict.get("client_id").and_then(Value::as_str) else {
                continue;
            };
            let Some(endpoints) = dict.get("webhooks").and_then(Value::as_array) else {
                continue;
            };
            for endpoint in endpoints {
                let Some(endpoint) = endpoint.as_dict() else {
                    continue;
                };
                let Some(endpoint_id) = endpoint.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let Some(secrets) = endpoint.get("secrets").and_then(Value::as_array) else {
                    continue;
                };
                out.insert(
                    (client_id.to_owned(), endpoint_id.to_owned()),
                    secrets
                        .iter()
                        .map(|secret| secret.as_str().unwrap_or_default().to_owned())
                        .collect(),
                );
            }
        }
        out
    }

    /// A rail credential as the file wrote it, or `None` if this map never
    /// saw it.
    ///
    /// `None` is not "no rule applies": the caller passes it to
    /// `validate_secret` as an empty string, which fails the livemode rule.
    /// A credential this function cannot account for is one nobody can
    /// prove came from a `${VAR}`, and the whole point of the rule is that
    /// a livemode deployment does not start until that proof exists.
    fn provider_credential_as_written(&self, code: &str, key: &str) -> Option<&str> {
        self.provider_credentials
            .get(&(code.to_owned(), key.to_owned()))
            .map(String::as_str)
    }

    /// The same walk for the `staff_auth` block. A missing block, a block
    /// that is not a map, or a non-string value is simply absent from the
    /// map, which fails closed for
    /// [`Self::provider_credential_as_written`]'s reason.
    fn staff_auth_from(document: &figment::value::Value) -> BTreeMap<String, String> {
        use figment::value::Value;

        let mut out = BTreeMap::new();
        let Some(dict) = document.find_ref("staff_auth").and_then(Value::as_dict) else {
            return out;
        };
        for (key, value) in dict {
            if let Some(text) = value.as_str() {
                out.insert(key.clone(), text.to_owned());
            } else if let Some(nested) = value.as_dict() {
                // One level down, flattened as `<block>.<field>`: the
                // `sso` block's `client_secret` is a secret like the two
                // above and must be provable to have been written as a
                // `${VAR}` for the same reason.
                for (inner_key, inner) in nested {
                    if let Some(text) = inner.as_str() {
                        out.insert(format!("{key}.{inner_key}"), text.to_owned());
                    }
                }
            }
        }
        out
    }

    /// A staff-auth secret as the file wrote it. `None` fails closed for
    /// [`Self::provider_credential_as_written`]'s reason.
    fn staff_auth_as_written(&self, field: &str) -> Option<&str> {
        self.staff_auth.get(field).map(String::as_str)
    }

    /// One webhook secret as the file wrote it, by position. `None` fails
    /// closed for [`Self::provider_credential_as_written`]'s reason.
    fn webhook_secret_as_written(
        &self,
        client_id: &str,
        endpoint_id: &str,
        index: usize,
    ) -> Option<&str> {
        self.webhook_secrets
            .get(&(client_id.to_owned(), endpoint_id.to_owned()))?
            .get(index)
            .map(String::as_str)
    }

    /// A privacy secret as the file wrote it. `None` fails closed for
    /// [`Self::provider_credential_as_written`]'s reason.
    fn privacy_as_written(&self, field: &str) -> Option<&str> {
        self.privacy.get(field).map(String::as_str)
    }

    /// The same walk for the `privacy` block.
    fn privacy_from(document: &figment::value::Value) -> BTreeMap<String, String> {
        use figment::value::Value;

        let mut out = BTreeMap::new();
        let Some(dict) = document.find_ref("privacy").and_then(Value::as_dict) else {
            return out;
        };
        for (key, value) in dict {
            if let Some(text) = value.as_str() {
                out.insert(key.clone(), text.to_owned());
            }
        }
        out
    }
}

#[cfg(test)]
impl RawSecrets {
    /// The identity map, for a [`Config`] built in memory by a test rather
    /// than loaded from a file.
    ///
    /// Sound only because nothing resolved anything: a hand-built `Config`'s
    /// credential *is* its own text. A test that wants to exercise the
    /// resolution ordering has to go through [`Config::load_with_env`] and a
    /// fixture file — which is what
    /// `a_livemode_config_whose_placeholders_resolve_loads` does, and why
    /// this shortcut cannot be used to fake that proof.
    fn identity(config: &Config) -> Self {
        Self {
            staff_auth: config
                .staff_auth
                .iter()
                .flat_map(|staff_auth| {
                    [
                        ("password_pepper", staff_auth.password_pepper.as_deref()),
                        (
                            "totp_encryption_key",
                            staff_auth.totp_encryption_key.as_deref(),
                        ),
                        (
                            "sso.client_secret",
                            staff_auth
                                .sso
                                .as_ref()
                                .map(|sso| sso.client_secret.as_str()),
                        ),
                    ]
                })
                .filter_map(|(field, value)| Some((field.to_owned(), value?.to_owned())))
                .collect(),
            privacy: config
                .privacy
                .lookup_audit_salt
                .as_deref()
                .map(|salt| BTreeMap::from([("lookup_audit_salt".to_owned(), salt.to_owned())]))
                .unwrap_or_default(),
            provider_credentials: config
                .providers
                .iter()
                .flat_map(|provider| {
                    provider
                        .credentials
                        .iter()
                        .map(|(key, value)| ((provider.code.clone(), key.clone()), value.clone()))
                })
                .collect(),
            webhook_secrets: config
                .merchant_clients
                .iter()
                .flat_map(|client| {
                    client.webhooks.iter().map(|endpoint| {
                        (
                            (client.client_id.clone(), endpoint.id.clone()),
                            endpoint.secrets.clone(),
                        )
                    })
                })
                .collect(),
        }
    }
}

/// Refuses a rail whose YAML omits a key its adapter cannot work without —
/// see [`REQUIRED_RAIL_KEYS`] for the table and why it lives here.
///
/// A rail with no row in the table is not an error: a deployment may
/// configure a code this binary has no adapter for, and that is
/// [`ConfigError::ProviderWithoutAdapter`]'s job to report, from the binary
/// that knows what it links. Reporting it twice, differently, would make the
/// first message the one an operator reads and the wrong one.
///
/// An *empty* value counts as missing. A `${VAR}` that resolved to an empty
/// string cannot reach here (step 2 makes an unresolved placeholder fatal),
/// but a literal `api_key: ""` in a sandbox file can, and it fails on the
/// wire in a way that names neither the key nor the file.
fn validate_required_rail_keys(provider: &ProviderHost, livemode: bool) -> Result<(), ConfigError> {
    let Some(required) = REQUIRED_RAIL_KEYS
        .iter()
        .find(|entry| entry.code == provider.code)
    else {
        return Ok(());
    };

    for key in required.settings {
        if provider
            .settings
            .get(*key)
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err(ConfigError::MissingProviderSetting {
                code: provider.code.clone(),
                section: "settings",
                key: (*key).to_owned(),
            });
        }
    }
    for key in required.credentials {
        if provider
            .credentials
            .get(*key)
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err(ConfigError::MissingProviderSetting {
                code: provider.code.clone(),
                section: "credentials",
                key: (*key).to_owned(),
            });
        }
    }
    for (key, allowed) in required.setting_values {
        let value = provider.settings.get(*key).map(String::as_str);
        if !value.is_some_and(|value| allowed.contains(&value)) {
            return Err(ConfigError::ProviderSettingNotAllowed {
                code: provider.code.clone(),
                key: (*key).to_owned(),
                allowed: allowed.join(", "),
            });
        }
    }
    if !required.currencies.is_empty()
        && !required
            .currencies
            .iter()
            .any(|currency| currency.eq_ignore_ascii_case(&provider.currency))
    {
        return Err(ConfigError::ProviderCurrencyNotAllowed {
            code: provider.code.clone(),
            currency: provider.currency.clone(),
            allowed: required.currencies.join(", "),
        });
    }
    for key in required.test_marked_credentials {
        // Present by now: every row lists these under `credentials` too.
        let carries = provider
            .credentials
            .get(*key)
            .is_some_and(|value| TEST_KEY_MARKERS.iter().any(|marker| value.contains(marker)));
        if carries == livemode {
            return Err(ConfigError::RailKeyLivemodeMismatch {
                code: provider.code.clone(),
                key: (*key).to_owned(),
                marker: if carries { "carries" } else { "lacks" },
                livemode,
            });
        }
    }
    if let Some(acknowledgement) = &required.livemode_acknowledgement {
        let value = provider
            .settings
            .get(acknowledgement.setting)
            .map(|value| value.trim());
        if value.is_some_and(|value| value != "true" && value != "false") {
            return Err(ConfigError::ProviderSettingNotAllowed {
                code: provider.code.clone(),
                key: acknowledgement.setting.to_owned(),
                allowed: "true, false".to_owned(),
            });
        }
        // Outside livemode the boot warning is the whole of condition 4; the
        // setting is read and refused nothing.
        if livemode && value != Some("true") {
            return Err(ConfigError::PublicKeyExposureNotAcknowledged {
                code: provider.code.clone(),
                setting: acknowledgement.setting,
                credential: acknowledgement.credential,
            });
        }
    }
    Ok(())
}

/// ADR-0010's merchant-client rules: no client secret, ever; **a credential**
/// (`cose_keys` or `jwks`, [`ConfigError::MerchantNoCredential`]); and, for a
/// registration that has a `jwks` while `machine_tokens` is permitted, a
/// non-empty, non-degenerate JWK set (`private_key_jwt` with no key can never
/// authenticate), `client_credentials` as the only permitted grant, and
/// [`MERCHANT_AUDIENCE`] present in `allowed_audiences`, without which the
/// client's `/v1` tokens are unusable in a way nothing downstream can
/// diagnose (see [`ConfigError::MerchantMissingV1Audience`]). A registration
/// with `cose_keys` alone is exempt from all of those (ADR-0037).
///
/// The audience rule is checked last on purpose: it is the only one of the
/// four that is about what a *correctly shaped* registration would go on to
/// do at runtime, so a config that is malformed in a more basic way should
/// be reported as that instead.
fn validate_merchant_client(
    merchant: &MerchantClient,
    machine_tokens: bool,
) -> Result<(), ConfigError> {
    if merchant.client_secret.is_some() {
        return Err(ConfigError::ClientSecretPresent(merchant.client_id.clone()));
    }
    // A registration is a way to authenticate. With neither a signing key nor
    // a `jwks` there is none, whichever methods the deployment permits.
    // `jwks: {keys: []}` is *present* and stays `EmptyMerchantJwks` below.
    if merchant.jwks.is_none() && merchant.cose_keys.is_empty() {
        return Err(ConfigError::MerchantNoCredential(
            merchant.client_id.clone(),
        ));
    }
    // The OAuth half of a registration exists to mint and verify a bearer
    // token. Without `machine_tokens` it is refused if present
    // (`validate_auth_methods`) and not required here.
    if !machine_tokens {
        return Ok(());
    }
    // A merchant with `cose_keys` alone has no OAuth half and may omit all
    // three of `jwks`, `grant_types` and `allowed_audiences`: it cannot use a
    // token, which is the deployment's default offering and not its demand.
    // The three are required together, and only for a merchant that has a
    // `jwks` (ADR-0037).
    if merchant.jwks.is_none() {
        // ...and a half is not a half-door but dormant configuration, refused
        // for ADR-0037 decision 4's reason: a registration is the OAuth half
        // whole or not at all.
        let dormant = if !merchant.grant_types.is_empty() {
            Some("grant_types")
        } else if !merchant.allowed_audiences.is_empty() {
            Some("allowed_audiences")
        } else {
            None
        };
        if let Some(key) = dormant {
            return Err(ConfigError::MerchantOauthWithoutJwks {
                client_id: merchant.client_id.clone(),
                key,
            });
        }
        return Ok(());
    }
    if !jwks_has_at_least_one_key(&merchant.jwks) {
        return Err(ConfigError::EmptyMerchantJwks(merchant.client_id.clone()));
    }
    if merchant.grant_types.is_empty() {
        return Err(ConfigError::MerchantGrantTypesMissing {
            client_id: merchant.client_id.clone(),
        });
    }
    validate_grants(merchant)?;
    if !merchant
        .allowed_audiences
        .iter()
        .any(|audience| audience == MERCHANT_AUDIENCE)
    {
        return Err(ConfigError::MerchantMissingV1Audience {
            client_id: merchant.client_id.clone(),
        });
    }
    // The dashboard-audience rule used to be here, as a fifth check against
    // a constant. (It moved to `Config::validate_all` on 2026-09-07 for
    // ADR-0017's dashboard client id; ADR-0036 deleted that client, and the
    // check with it.)
    Ok(())
}

/// Whatever `grant_types` a registration does declare is
/// `[client_credentials]` and nothing else (ADR-0010), whether or not it has a
/// `jwks` to mint with.
fn validate_grants(merchant: &MerchantClient) -> Result<(), ConfigError> {
    for grant in &merchant.grant_types {
        if *grant != GrantType::ClientCredentials {
            return Err(ConfigError::DisallowedMerchantGrant {
                client_id: merchant.client_id.clone(),
                grant: *grant,
            });
        }
    }
    Ok(())
}

/// The two prefixes a publishable key may carry, paired with the
/// `deployment.livemode` each one belongs to.
///
/// A table rather than two `if`s so that the shape rule and the livemode rule
/// read the same value: a third prefix added here is refused by
/// [`validate_publishable_keys`] until this table names which deployment it
/// belongs to, rather than silently passing the shape check and failing the
/// livemode one for a reason nobody wrote down.
const PUBLISHABLE_KEY_PREFIXES: [(&str, bool); 2] = [("pk_test_", false), ("pk_live_", true)];

/// How many `[A-Za-z0-9]` characters must follow a publishable key's prefix.
///
/// Stripe's own keys sit comfortably inside this range, and so does anything
/// an operator would generate with `openssl rand -hex 16`. The floor is not a
/// security bound — the key authorises nothing on its own
/// ([`MerchantClient::publishable_keys`]) — it is a *typo* bound: `pk_test_x`
/// is a truncated paste, and refusing it at boot is cheaper than a merchant
/// discovering it as a uniform 404 on their checkout page.
const PUBLISHABLE_KEY_BODY_CHARS: std::ops::RangeInclusive<usize> = 16..=64;

/// One merchant's publishable keys (D1 of
/// `docs/plans/2026-09-03-step5c-stripejs.md`): each shaped
/// `pk_(test|live)_[A-Za-z0-9]{16,64}`, and each agreeing with
/// `deployment.livemode`.
///
/// Uniqueness is **not** here: it is a property of the whole
/// `merchant_clients` list and is checked in `Config::validate_all`, for the
/// same reason `client_id` uniqueness is.
///
/// # Why the shape is hand-checked rather than a regex
///
/// The pattern is a fixed prefix plus a bounded run of ASCII alphanumerics,
/// which is three lines of `char` predicates. Taking the `regex` crate as a
/// dependency of `vpay-config` — which has none today, and whose whole job is
/// to run once at boot — to express that would be a compile-time and
/// supply-chain cost for a pattern with no alternation, no backtracking and
/// no Unicode classes in it. The escape hatch matters too: this way the
/// message can name *which* half is wrong.
///
/// # Errors
///
/// [`ConfigError::MalformedPublishableKey`] for a key that is not shaped like
/// one, and [`ConfigError::PublishableKeyLivemodeMismatch`] for a well-shaped
/// key whose marker contradicts the deployment.
fn validate_publishable_keys(merchant: &MerchantClient, livemode: bool) -> Result<(), ConfigError> {
    for key in &merchant.publishable_keys {
        // Shape first, then the label: a value that is not a publishable key
        // at all has no marker to contradict anything, and reporting the
        // livemode rule for `pk_tset_…` would send an operator looking at
        // `deployment.livemode` instead of at their typo.
        let Some((_, key_is_live)) = PUBLISHABLE_KEY_PREFIXES
            .iter()
            .find_map(|(prefix, is_live)| key.strip_prefix(prefix).map(|body| (body, *is_live)))
            .filter(|(body, _)| {
                PUBLISHABLE_KEY_BODY_CHARS.contains(&body.chars().count())
                    && body.chars().all(|c| c.is_ascii_alphanumeric())
            })
        else {
            return Err(ConfigError::MalformedPublishableKey {
                client_id: merchant.client_id.clone(),
                key: key.clone(),
            });
        };
        if key_is_live != livemode {
            return Err(ConfigError::PublishableKeyLivemodeMismatch {
                client_id: merchant.client_id.clone(),
                key: key.clone(),
                livemode,
            });
        }
    }
    Ok(())
}

/// The ceiling on `checkout.public_base_url` and on each
/// `checkout_origins` entry, in characters.
///
/// The same 2048 every URL bound in this system uses (`charges.return_url`'s
/// `return_url_length`, migration 0019; `webhook_deliveries.url`, 0022). It
/// is not a database bound here — neither value is stored — but a
/// `public_base_url` longer than this produces payer links no browser will
/// follow, and discovering that as a blank page is worse than discovering it
/// at boot.
const CHECKOUT_URL_CHARS: std::ops::RangeInclusive<usize> = 1..=2048;

/// The two schemes a payer's browser may reach vpay's own page over.
///
/// A closed list rather than a denylist, exactly as
/// `vpay_api::v1::payment_intents`' `RETURN_URL_SCHEMES` is and for the same
/// reason: `javascript:` is the obvious hazard, `data:` and `vbscript:` are
/// the ones a denylist forgets, and the set that legitimately belongs here is
/// exactly two.
const CHECKOUT_SCHEMES: [&str; 2] = ["http", "https"];

/// How long a `merchant_clients[].display_name` may be, in characters.
///
/// A rendering bound, not a storage one: the value is painted into "Pay
/// {merchant}" in a heading on a phone-sized page (`frontends/apps/checkout`),
/// and something that wrapped to four lines would push the amount and the pay
/// button below the fold. 80 is generous for a business name and small enough
/// that no layout has to cope with a paragraph.
const DISPLAY_NAME_MAX_CHARS: usize = 80;

/// `checkout.public_base_url`: a bounded `http(s)` URL with a host, no
/// userinfo, no query and no fragment — and `https` under livemode.
///
/// # What is deliberately *not* refused
///
/// A path. `https://api.example/checkout` is one of the two production
/// topologies the plan leaves to the maintainer, so refusing a path here
/// would be this function taking a decision that was reserved. A trailing
/// slash is not refused either; the API strips it once when it builds a link,
/// so both spellings mint the same URL.
///
/// A stub marker (`localhost`, `wiremock`) is not refused either, unlike
/// [`validate_host`]: those markers describe a *rail* host, and this one is a
/// page a developer's own browser opens. The livemode https rule below is
/// what a livemode deployment actually needs from this value, and
/// `http://localhost:3001` is refused by it already.
///
/// # Errors
///
/// [`ConfigError::MalformedCheckoutBaseUrl`] for each shape rule, and
/// [`ConfigError::InsecureCheckoutBaseUrl`] for `http` under livemode.
fn validate_checkout_base_url(raw: &str, livemode: bool) -> Result<(), ConfigError> {
    let malformed = |reason: &'static str| ConfigError::MalformedCheckoutBaseUrl {
        url: raw.to_owned(),
        reason,
    };

    // Characters, not bytes: the bound is about what a browser will follow,
    // and counting bytes would refuse a legal URL with a non-ASCII host.
    if !CHECKOUT_URL_CHARS.contains(&raw.chars().count()) {
        return Err(malformed("it must be between 1 and 2048 characters"));
    }
    let parsed = url::Url::parse(raw).map_err(|error| {
        // `url::ParseError`'s own text ("relative URL without a base",
        // "empty host") names the defect more precisely than this crate
        // could restate it — but `reason` is `&'static str` by design, so
        // the precise text goes nowhere and this is the general answer.
        // The three specific shapes worth naming get their own reasons
        // below, where they are reachable.
        let _ = error;
        malformed("it is not a URL")
    })?;

    if !CHECKOUT_SCHEMES.contains(&parsed.scheme()) {
        return Err(malformed("its scheme must be http or https"));
    }
    // Not reachable through any string this function can be given: `url`
    // refuses `http://` and `https://` outright with `EmptyHost`, and every
    // other scheme was refused a line above. Kept as a total expression
    // rather than an assumption about a third-party parser's exhaustiveness
    // — the same posture `vpay_core::ids::push_base32`'s
    // `.unwrap_or(b'0')` takes — and *proved* unreachable by
    // `a_hostless_http_url_never_reaches_the_host_branch` rather than merely
    // asserted here.
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(malformed("it names no host"));
    }
    // Refused rather than stripped, exactly as a webhook URL's is
    // (`ConfigError::WebhookUrlHasCredentials`): this value is rendered into
    // a link vpay hands a merchant, printed by `Debug` and logged, so it must
    // never be a secret.
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(malformed("it carries embedded credentials"));
    }
    // vpay *appends* path segments to this value (`/c/{id}`, `/e/{id}`), and
    // there is no correct way to append a path to a URL that already has a
    // query or a fragment — the appended segments would land after the `?`
    // and the payer's link would address nothing.
    if parsed.query().is_some() {
        return Err(malformed("it must carry no query string"));
    }
    if parsed.fragment().is_some() {
        return Err(malformed(
            "it must carry no fragment; vpay puts the session credential there",
        ));
    }

    if livemode && parsed.scheme() != "https" {
        return Err(ConfigError::InsecureCheckoutBaseUrl {
            url: raw.to_owned(),
        });
    }
    Ok(())
}

/// `checkout.rail_icons`: each value is a bounded absolute URL (`https`; `http`
/// only off livemode) with a host and no embedded credentials, and each key is
/// a plain code (lowercase letters, digits, `_`), because the key is matched
/// against a rail code or a method type.
///
/// # Errors
///
/// [`ConfigError::MalformedRailIcon`] for each rule.
fn validate_rail_icons(
    icons: &BTreeMap<String, String>,
    livemode: bool,
) -> Result<(), ConfigError> {
    for (key, raw) in icons {
        let malformed = |reason: &'static str| ConfigError::MalformedRailIcon {
            key: key.clone(),
            reason,
        };
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(malformed(
                "the key must be a rail code or method type: lowercase letters, digits and `_`",
            ));
        }
        if !CHECKOUT_URL_CHARS.contains(&raw.chars().count()) {
            return Err(malformed("the URL must be between 1 and 2048 characters"));
        }
        let parsed = url::Url::parse(raw).map_err(|_| malformed("the URL must be absolute"))?;
        if parsed.host_str().is_none() {
            return Err(malformed("the URL must have a host"));
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(malformed("the URL must carry no credentials"));
        }
        match parsed.scheme() {
            "https" => {}
            "http" if !livemode => {}
            "http" => return Err(malformed("the URL must be https under livemode")),
            _ => return Err(malformed("the URL's scheme must be https")),
        }
    }
    Ok(())
}

/// The bounds on `display_name`: present means non-blank and at most
/// [`DISPLAY_NAME_MAX_CHARS`] characters (Step 9).
///
/// Characters, not bytes, because the limit is about what fits in a heading
/// and `Boutique Kribi — Épicerie` is 27 characters in any script. No
/// character-class rule: a merchant's name is theirs, in whatever language
/// their payers read, and the page escapes it as text (React) rather than
/// interpolating it into markup.
///
/// # Errors
///
/// [`ConfigError::MalformedDisplayName`] for each rule.
fn validate_display_name(merchant: &MerchantClient) -> Result<(), ConfigError> {
    let Some(display_name) = merchant.display_name.as_deref() else {
        return Ok(());
    };

    let malformed = |reason: &'static str| ConfigError::MalformedDisplayName {
        client_id: merchant.client_id.clone(),
        display_name: display_name.to_owned(),
        reason,
    };

    // Blank rather than empty: `display_name: " "` renders as a heading with
    // nothing in it, which is the same failure as `""` and is what an
    // operator gets from a YAML quoting mistake.
    if display_name.trim().is_empty() {
        return Err(malformed(
            "it must not be blank; omit the key entirely to fall back to the merchant id",
        ));
    }
    if display_name.chars().count() > DISPLAY_NAME_MAX_CHARS {
        return Err(malformed(
            "it must be at most 80 characters; it is painted into a heading on a phone-sized \
             page",
        ));
    }
    Ok(())
}

/// [`validate_display_name`]'s two rules — present means non-blank and at
/// most [`DISPLAY_NAME_MAX_CHARS`] characters — applied to each language of
/// a `providers[].display_name` independently, so a valid English name and a
/// blank French one is reported as the French field's mistake rather than
/// refusing the whole rail on an error that names the wrong language.
///
/// # Errors
///
/// [`ConfigError::MalformedProviderDisplayName`] for each rule, once per
/// offending language.
fn validate_provider_display_name(provider: &ProviderHost) -> Result<(), ConfigError> {
    let Some(names) = provider.display_name.as_ref() else {
        return Ok(());
    };

    for (language, value) in [("en", names.en.as_deref()), ("fr", names.fr.as_deref())] {
        let Some(display_name) = value else { continue };

        let malformed = |reason: &'static str| ConfigError::MalformedProviderDisplayName {
            code: provider.code.clone(),
            language,
            display_name: display_name.to_owned(),
            reason,
        };

        if display_name.trim().is_empty() {
            return Err(malformed(
                "it must not be blank; omit the key entirely to fall back to label_key",
            ));
        }
        if display_name.chars().count() > DISPLAY_NAME_MAX_CHARS {
            return Err(malformed(
                "it must be at most 80 characters; it is painted into a payer's rail picker",
            ));
        }
    }
    Ok(())
}

/// One merchant's `invoices.success_url` / `invoices.cancel_url` (issue #91,
/// D2): each a bounded `http(s)` URL with a host and no embedded
/// credentials, and `https` under livemode.
///
/// # Why this is not `validate_checkout_base_url`
///
/// That function refuses a query string and a fragment, because vpay
/// *appends* `/c/{id}` to its value and there is no correct way to append a
/// path to a URL that already has a `?`. Nothing is ever appended to these
/// two: they are final destinations the payer's browser is sent to
/// unmodified, so `https://shop.example/thanks?order=1234#receipt` is a
/// legitimate value and refusing it would be this function inventing a rule
/// the request path does not have.
///
/// # Why it is not `vpay_api`'s `checked_forward_url` either
///
/// It cannot be: `vpay-config` depends on no other vpay crate (see this
/// module's header on why it depends on neither `vpay-api` nor
/// `authkestra-op`). The two rules that *decide* whether a payer may be sent
/// somewhere — the scheme allow-list and the livemode `https` rule — are
/// spelled the same way in both, and
/// `every_invoice_url_shape_the_config_admits_is_admitted_by_the_request_path`
/// in `vpay_api::v1::checkout_sessions` is what holds them together: it feeds
/// this validator's admitted values through `checked_forward_url` and asserts
/// both accept. Duplication with a test across the seam, rather than a
/// dependency edge this crate has deliberately never had.
///
/// # Errors
///
/// [`ConfigError::MalformedInvoiceUrl`] for each shape rule, and
/// [`ConfigError::InsecureInvoiceUrl`] for `http` under livemode.
fn validate_invoice_urls(merchant: &MerchantClient, livemode: bool) -> Result<(), ConfigError> {
    for (param, raw) in [
        ("success_url", merchant.invoices.success_url.as_deref()),
        ("cancel_url", merchant.invoices.cancel_url.as_deref()),
    ] {
        let Some(raw) = raw else {
            continue;
        };

        let malformed = |reason: &'static str| ConfigError::MalformedInvoiceUrl {
            client_id: merchant.client_id.clone(),
            param,
            url: raw.to_owned(),
            reason,
        };

        // Blank rather than empty, and refused rather than treated as
        // absent: `success_url: ""` is what a YAML quoting mistake produces,
        // and an operator who wrote the key meant to write a URL. The API's
        // own `present` helper treats blank as absent on the *request*, where
        // it is a client templating an optional field; that argument does not
        // reach a file a human edited.
        if raw.trim().is_empty() {
            return Err(malformed(
                "it must not be blank; omit the key entirely to require it on every `pay` \
                 request",
            ));
        }
        // Characters, not bytes — `checked_forward_url`'s reason, and the
        // same 2048.
        if !CHECKOUT_URL_CHARS.contains(&raw.chars().count()) {
            return Err(malformed("it must be between 1 and 2048 characters"));
        }
        let parsed = url::Url::parse(raw).map_err(|_error| malformed("it is not a URL"))?;

        if !CHECKOUT_SCHEMES.contains(&parsed.scheme()) {
            return Err(malformed("its scheme must be http or https"));
        }
        // Unreachable for `validate_checkout_base_url`'s reason — see that
        // function's comment and the test it names.
        if parsed.host_str().is_none_or(str::is_empty) {
            return Err(malformed("it names no host"));
        }
        // Refused rather than stripped, exactly as a webhook URL's are: this
        // value is handed to a payer's browser and printed by `Debug`, so it
        // must never be a secret.
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(malformed("it carries embedded credentials"));
        }

        if livemode && parsed.scheme() != "https" {
            return Err(ConfigError::InsecureInvoiceUrl {
                client_id: merchant.client_id.clone(),
                param,
                url: raw.to_owned(),
            });
        }
    }
    Ok(())
}

/// One merchant's `checkout_origins` (D4): each a bounded `http(s)` **origin**
/// — scheme, host, optional port, and nothing else — and `https` under
/// livemode.
///
/// Uniqueness is **not** here: it is a property of the whole
/// `merchant_clients` list and is checked in `Config::validate_all`, for the
/// same reason `publishable_keys`' uniqueness is.
///
/// # Why "nothing else" is checked so literally
///
/// A CSP `host-source` is `scheme "://" host [":" port]`. A browser given
/// `https://shop.example/checkout` in `frame-ancestors` does not treat it as
/// `https://shop.example`; depending on the browser it either ignores that
/// one source or discards the directive. Both failures are silent and both
/// look, from the merchant's side, exactly like "vpay will not let me embed"
/// — so the trailing slash `url::Url::parse` helpfully adds is checked for
/// explicitly against the *raw* text rather than against the parse.
///
/// # Errors
///
/// [`ConfigError::MalformedCheckoutOrigin`] for each shape rule, and
/// [`ConfigError::InsecureCheckoutOrigin`] for `http` under livemode.
fn validate_checkout_origins(merchant: &MerchantClient, livemode: bool) -> Result<(), ConfigError> {
    for origin in &merchant.checkout_origins {
        let malformed = |reason: &'static str| ConfigError::MalformedCheckoutOrigin {
            client_id: merchant.client_id.clone(),
            origin: origin.clone(),
            reason,
        };

        if !CHECKOUT_URL_CHARS.contains(&origin.chars().count()) {
            return Err(malformed("it must be between 1 and 2048 characters"));
        }
        let parsed = url::Url::parse(origin).map_err(|_error| malformed("it is not a URL"))?;

        if !CHECKOUT_SCHEMES.contains(&parsed.scheme()) {
            return Err(malformed("its scheme must be http or https"));
        }
        // Unreachable for the same reason `validate_checkout_base_url`'s is
        // — see that function's comment and the test it names.
        if parsed.host_str().is_none_or(str::is_empty) {
            return Err(malformed("it names no host"));
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(malformed("an origin carries no credentials"));
        }
        if parsed.query().is_some() {
            return Err(malformed("an origin carries no query string"));
        }
        if parsed.fragment().is_some() {
            return Err(malformed("an origin carries no fragment"));
        }
        // Against the raw text, not the parse: `Url::parse` normalises
        // `https://shop.example` to a `path()` of `/`, so asking the parse
        // "is there a path?" answers yes for the one spelling that is
        // correct. What must be refused is a path the operator *wrote* —
        // which is exactly "something after the authority".
        //
        // `rsplit_once` on the scheme separator rather than counting
        // slashes: a host cannot contain `//`, so everything after the first
        // one is the authority plus whatever follows it.
        let after_scheme = origin
            .split_once("://")
            .map_or(origin.as_str(), |(_scheme, rest)| rest);
        if after_scheme.contains('/') {
            return Err(malformed(
                "an origin is scheme://host[:port] with no path, not even a trailing slash",
            ));
        }

        if livemode && parsed.scheme() != "https" {
            return Err(ConfigError::InsecureCheckoutOrigin {
                client_id: merchant.client_id.clone(),
                origin: origin.clone(),
            });
        }

        // Last, because every rule above says something more specific about a
        // value that is not an origin at all, and this one is about a value
        // that *is* one — spelled a way the thing that consumes it does not
        // recognise.
        //
        // `Origin::ascii_serialization` is what a browser's `URL.origin`
        // produces: lower-cased host, IDNA-encoded to ASCII, default port
        // elided. The checkout app filters its `frame-ancestors` list by
        // comparing against exactly that (`src/lib/origins.ts`), so an entry
        // that differs from it is an entry the browser never sees — and the
        // symptom is silence: the list loads, the route answers 200, and the
        // merchant's site simply cannot frame the page.
        //
        // Compared against the *raw text* rather than against the parse, for
        // the reason the path check above is: what has to be right is what
        // the operator wrote, because that is what is served.
        let canonical = parsed.origin().ascii_serialization();
        if origin != &canonical {
            return Err(ConfigError::NonCanonicalCheckoutOrigin {
                client_id: merchant.client_id.clone(),
                origin: origin.clone(),
                canonical,
            });
        }
    }
    Ok(())
}

/// One merchant's webhook endpoints (`docs/flows/webhooks.md`): a non-empty
/// `id`, unique within this merchant; a URL that names a host and survives
/// [`validate_webhook_url`]; one or two non-empty signing secrets, each
/// written as a `${VAR}` under livemode.
///
/// # Order, and why it is this one
///
/// Identity first (`id`, then uniqueness), because every later message names
/// the endpoint by its id and an endpoint with no usable id has nothing to be
/// named by. Then the destination, then the credential — the same order
/// `validate_all` walks a rail in, and for the same reason: an endpoint
/// nobody can reach makes the question of what it is signed with moot.
///
/// # The URL is parsed first, and the livemode rules are asked of the parse
///
/// A rail host goes through [`validate_host`], which is two substring tests
/// over a raw string. A webhook endpoint is a whole URL rather than an
/// origin, and those tests are wrong for one:
/// `starts_with("https://")` refuses `HTTPS://Hooks.Example/x`, and a
/// stub-marker search over the whole URL refuses a merchant's own
/// `https://hooks.example/mockups`. So the URL is parsed once and the two
/// livemode rules are asked of the parse, by [`validate_webhook_url`] —
/// scheme, and stub markers over the host alone. `validate_host` is left
/// exactly as it is for the rails; nothing here weakens it.
///
/// Parsing also answers what neither substring test can. A value that is not
/// a URL is [`ConfigError::WebhookUrlUnparseable`]; one carrying userinfo is
/// [`ConfigError::WebhookUrlHasCredentials`] (a webhook URL is stored on
/// every delivery row and printed by `EndpointRegistry`'s `Debug`, so it must
/// never be a secret); one naming no host is
/// [`ConfigError::WebhookUrlMissingHost`], **in both deployments** — see
/// that variant. The alternative to all of it is a boot that succeeds and a
/// delivery that fails once per attempt per event, recorded only as a
/// `webhook_deliveries` row walking the ladder to `exhausted`.
///
/// # The length bounds are migration 0022's, and they are not livemode rules
///
/// `endpoint_id` and `url` are written into `webhook_deliveries` by the
/// fan-out's per-event transaction, under `endpoint_id_length` and
/// `url_length` CHECKs. A value outside them is refused by Postgres *inside
/// that transaction* — hours after a healthy-looking boot, on an event that
/// then stays `fanout_state = 'pending'` forever while every pass re-raises
/// the same failure. Mirroring the CHECKs here moves that to the boot that
/// introduced it. Both bounds hold in sandbox exactly as in livemode,
/// because the constraint they mirror does.
///
/// # The literal-secret rule reads the file, not the value
///
/// `raw_secrets` carries the pre-resolution text (see [`RawSecrets`]); the
/// resolved `endpoint.secrets[position]` is deliberately never passed to
/// [`validate_secret`], because by then a correctly written `${VAR}` and a
/// literal are the same string. A position the table cannot account for
/// fails closed as `""`.
fn validate_webhook_endpoints(
    merchant: &MerchantClient,
    livemode: bool,
    raw_secrets: &RawSecrets,
) -> Result<(), ConfigError> {
    let mut seen_ids = BTreeSet::new();

    for (index, endpoint) in merchant.webhooks.iter().enumerate() {
        if endpoint.id.trim().is_empty() {
            return Err(ConfigError::WebhookEndpointMissingId {
                client_id: merchant.client_id.clone(),
                index,
            });
        }
        if !seen_ids.insert(endpoint.id.as_str()) {
            return Err(ConfigError::DuplicateWebhookEndpointId {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
            });
        }
        // Characters, not bytes: `char_length` is what the CHECK counts.
        let id_chars = endpoint.id.chars().count();
        if id_chars > *WEBHOOK_ENDPOINT_ID_CHARS.end() {
            return Err(ConfigError::WebhookEndpointIdTooLong {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
                length: id_chars,
                max: *WEBHOOK_ENDPOINT_ID_CHARS.end(),
            });
        }

        // Emptiness before length before parsing, so each answer is about the
        // defect an operator can act on: a lost value, an over-long one, and
        // a value that is not a URL are three different edits.
        if endpoint.url.trim().is_empty() {
            return Err(ConfigError::WebhookUrlMissing {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
            });
        }
        let url_chars = endpoint.url.chars().count();
        if url_chars > *WEBHOOK_URL_CHARS.end() {
            return Err(ConfigError::WebhookUrlTooLong {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
                length: url_chars,
                max: *WEBHOOK_URL_CHARS.end(),
            });
        }
        let parsed =
            url::Url::parse(&endpoint.url).map_err(|error| ConfigError::WebhookUrlUnparseable {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
                reason: error.to_string(),
            })?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(ConfigError::WebhookUrlHasCredentials {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
            });
        }
        // In **both** deployments, and before the livemode rules so a
        // `file:///…` is reported as the hostless URL it is rather than as
        // the `InsecureHost` the scheme rule would answer with a line later.
        //
        // Not a livemode rule, for the reason the length bounds are not: a
        // `file:///var/spool/webhooks` or a `mailto:ops@example` has nowhere
        // to POST to in a sandbox either, and letting it boot there means
        // the failure is discovered by a sandbox delivery walking the retry
        // ladder to `exhausted` instead of by the deploy that introduced it.
        if parsed.host().is_none() {
            return Err(ConfigError::WebhookUrlMissingHost {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
            });
        }

        // `validate_webhook_url`, not `validate_host`: the rail's version
        // tests `starts_with("https://")` (case-sensitive, and a scheme is
        // not) and searches the whole URL for stub markers (so a legitimate
        // `/mockups` path is refused). See its doc comment.
        validate_webhook_url(&parsed, &endpoint.url, livemode)?;

        if !WEBHOOK_SECRET_COUNT.contains(&endpoint.secrets.len()) {
            return Err(ConfigError::WebhookSecretCount {
                client_id: merchant.client_id.clone(),
                endpoint_id: endpoint.id.clone(),
                count: endpoint.secrets.len(),
            });
        }
        for (position, secret) in endpoint.secrets.iter().enumerate() {
            // Emptiness is asked of the *resolved* value, because that is
            // what would be handed to HMAC. A `${VAR}` that resolved to ""
            // cannot reach here (step 2 is fatal on an unset variable), but a
            // literal `""` in a sandbox file can — and it signs perfectly
            // well, with a secret anybody can also use.
            if secret.trim().is_empty() {
                return Err(ConfigError::EmptyWebhookSecret {
                    client_id: merchant.client_id.clone(),
                    endpoint_id: endpoint.id.clone(),
                    index: position,
                });
            }
            // The value **as written**, never `secret` — that one has been
            // through step 2.
            validate_secret(
                &format!(
                    "{}.webhooks.{}.secrets[{position}]",
                    merchant.client_id, endpoint.id
                ),
                raw_secrets
                    .webhook_secret_as_written(&merchant.client_id, &endpoint.id, position)
                    .unwrap_or(""),
                livemode,
            )?;
            // Strength is asked of the *resolved* value, and only that one
            // can answer it: `${MERCHANT_WEBHOOK_SECRET}` is nine characters
            // of placeholder whatever it holds. The pair is the point — the
            // rule above says the secret came from the environment, this one
            // says the environment holds something worth having.
            if livemode && secret.len() < MIN_LIVEMODE_WEBHOOK_SECRET_BYTES {
                return Err(ConfigError::WeakWebhookSecret {
                    client_id: merchant.client_id.clone(),
                    endpoint_id: endpoint.id.clone(),
                    index: position,
                    length: secret.len(),
                    min: MIN_LIVEMODE_WEBHOOK_SECRET_BYTES,
                });
            }
        }
    }

    Ok(())
}

/// How many signing secrets one endpoint may declare — see
/// [`ConfigError::WebhookSecretCount`] for why both ends are closed.
const WEBHOOK_SECRET_COUNT: std::ops::RangeInclusive<usize> = 1..=2;

/// `webhook_deliveries.endpoint_id`'s `endpoint_id_length` CHECK, in
/// characters (migration 0022).
///
/// Transcribed rather than derived: the database is the thing that actually
/// closes the bound, and `the_length_bounds_are_migration_0022s` reads both
/// this constant and the migration file so a divergence fails the build
/// instead of a fan-out transaction.
pub(crate) const WEBHOOK_ENDPOINT_ID_CHARS: std::ops::RangeInclusive<usize> = 1..=64;

/// `webhook_deliveries.url`'s `url_length` CHECK, in characters (migration
/// 0022). Pinned exactly as [`WEBHOOK_ENDPOINT_ID_CHARS`] is.
pub(crate) const WEBHOOK_URL_CHARS: std::ops::RangeInclusive<usize> = 1..=2048;

/// The shortest livemode webhook signing secret this deployment will boot
/// with, in bytes.
///
/// Thirty-two, which is HMAC-SHA256's own output length: RFC 2104 §3 puts
/// the floor for an HMAC key at the hash's output size, and beyond it a
/// longer key adds nothing. Below it an offline search over the recorded
/// `t.body` and its `v1=` digest gets cheap — and what that search recovers
/// is the ability to *forge* a `payment_intent.succeeded` a merchant's
/// handler will believe.
///
/// Bytes rather than characters, because bytes are what
/// `vpay_worker::signing::signature_header` feeds to HMAC. A 20-character
/// secret of emoji is 80 bytes of key material and passes; a 31-character
/// ASCII one does not.
pub(crate) const MIN_LIVEMODE_WEBHOOK_SECRET_BYTES: usize = 32;

/// The dashboard client's rules (`docs/flows/dashboard-auth.md`): no client
/// secret, ever; at least one redirect URI (unconditionally — a client that
/// can never redirect can never complete a login, sandbox or not); and,
/// under `livemode`, every redirect URI is `https://` and not stub-labelled.
///
/// The `livemode` half reuses [`validate_host`] rather than reimplementing
/// the same two checks: a redirect URI is, structurally, exactly the kind of
/// host `validate_host` already guards against — a livemode dashboard
/// redirecting to `http://` or to a leftover `localhost`/`wiremock`-looking
/// URL is exactly as dangerous as a stub payment rail reachable in
/// production, for the same reason (the code cannot tell a stub from a real
/// destination, so the boot guard has to). Each redirect URI is wrapped in a
/// throwaway [`HostEntry`] purely to reuse that tested function; the
/// synthetic `label` only feeds `validate_host`'s stub-marker text search; it is not
/// stored anywhere.
fn validate_dashboard_client(
    dashboard: &DashboardClient,
    livemode: bool,
) -> Result<(), ConfigError> {
    if dashboard.client_secret.is_some() {
        return Err(ConfigError::ClientSecretPresent(
            dashboard.client_id.clone(),
        ));
    }
    if dashboard.redirect_uris.is_empty() {
        return Err(ConfigError::DashboardMissingRedirectUri(
            dashboard.client_id.clone(),
        ));
    }
    for uri in &dashboard.redirect_uris {
        let synthetic_host = HostEntry {
            url: uri.clone(),
            label: format!("dashboard-redirect-uri:{}", dashboard.client_id),
        };
        validate_host(&synthetic_host, livemode)?;
    }
    Ok(())
}

/// The dashboard client names a tenant some merchant registration actually
/// registers.
///
/// Separate from [`validate_dashboard_client`] because it cannot be answered
/// from one registration: the set of tenants is whatever
/// `merchant_clients[].merchant_id` enumerates, and there is no `merchants`
/// table to ask instead (ADR-0003).
///
/// A linear scan rather than a set: the list is the deployment's merchants,
/// this runs once at boot, and a `BTreeSet` built here would exist for the
/// length of one comparison.
///
/// # Errors
///
/// [`ConfigError::DashboardUnknownMerchant`] — see that variant for why a
/// mistyped tenant must not be allowed to boot.
fn validate_dashboard_client_binding(
    dashboard: &DashboardClient,
    merchants: &[MerchantClient],
) -> Result<(), ConfigError> {
    if merchants
        .iter()
        .any(|merchant| merchant.merchant_id == dashboard.merchant_id)
    {
        return Ok(());
    }
    Err(ConfigError::DashboardUnknownMerchant {
        merchant_id: dashboard.merchant_id.clone(),
    })
}

/// The staff-sign-in secrets: present whenever the block is, and never written
/// as a literal in livemode.
///
/// Two rules, in that order, and the order matters for the same reason the
/// audience rule is checked after the shape rules: an operator whose pepper
/// is missing entirely should be told *that*, not that a value they did not
/// write is not a `${VAR}`.
///
/// # Why in every deployment now
///
/// Until VPA-3 these were required in livemode alone, because the block was
/// always there (it defaulted) and requiring a Secret of every sandbox would
/// have made each fixture and each local `compose.yml` refuse to start for a
/// feature it did not use. Writing `staff_auth` is the switch now, so a
/// sandbox that writes it wants the login, and a login that cannot hash a
/// password is refused rather than mounted half.
///
/// # Errors
///
/// [`ConfigError::StaffAuthSecretMissing`] when either is absent;
/// [`ConfigError::LiteralSecret`] when either was written as a literal rather
/// than a `${VAR}` reference in livemode: the same rule, and the same
/// function, every rail credential and webhook secret in this document
/// already obeys.
fn validate_staff_auth(
    staff_auth: &StaffAuth,
    livemode: bool,
    raw_secrets: &RawSecrets,
) -> Result<(), ConfigError> {
    for (field, value) in [
        ("password_pepper", staff_auth.password_pepper.as_deref()),
        (
            "totp_encryption_key",
            staff_auth.totp_encryption_key.as_deref(),
        ),
    ] {
        if value.is_none() {
            return Err(ConfigError::StaffAuthSecretMissing {
                field: field.to_owned(),
            });
        }
        // The value **as written**, never the resolved one — the ordering bug
        // `a_livemode_config_whose_placeholders_resolve_loads` exists to
        // catch, applied to a third kind of secret.
        validate_secret(
            &format!("staff_auth.{field}"),
            raw_secrets.staff_auth_as_written(field).unwrap_or(""),
            livemode,
        )?;
    }
    Ok(())
}

/// The `staff_auth.sso` block's rules
/// ([ADR-0030](../../../../docs/adr/0030-staff-sign-in-federates-to-an-oidc-provider.md)).
///
/// Ordered as an operator reads them: the shape of each value, then the one
/// policy rule that has no safe default. The contradictions with the rest of the
/// document are not asked here, because they cannot reach it: SSO needs a
/// dashboard client to land in and the staff secrets to seal a verifier with,
/// and `validate_auth_methods` (both blocks, or neither, and only with
/// `human_login`) and [`validate_staff_auth`] (both secrets) have already run.
///
/// # The second-factor rule has no default and is not livemode-only
///
/// An id_token is accepted only if it proves a second factor
/// (ADR-0019 § R1, taken for the `oidc` kind by ADR-0030). A block with both
/// `accepted_acr` and `accepted_amr` empty would accept nothing — or, worse, a
/// future edit would make it accept everything — so it is refused at boot in
/// every deployment rather than quietly meaning "no rule".
///
/// # Errors
///
/// [`ConfigError::StaffSsoMalformed`], [`ConfigError::StaffSsoNoSecondFactorRule`],
/// [`ConfigError::LiteralSecret`] (livemode, `client_secret` not a `${VAR}`),
/// and the livemode https / stub-host rules of
/// [`crate::validate_webhook_url`] for `issuer` and `redirect_uri`.
fn validate_staff_sso(
    sso: &StaffSso,
    livemode: bool,
    raw_secrets: &RawSecrets,
) -> Result<(), ConfigError> {
    let malformed = |field: &'static str, reason: &'static str| ConfigError::StaffSsoMalformed {
        field,
        reason,
    };

    // The issuer: an absolute URL, no userinfo, no query, no fragment (OpenID
    // Connect Discovery 1.0 §4.3 / RFC 8414 §2). NOT normalised: the value is
    // compared byte for byte against what discovery and every token claim.
    let issuer =
        url::Url::parse(&sso.issuer).map_err(|_| malformed("issuer", "it is not a URL"))?;
    if !matches!(issuer.scheme(), "http" | "https") {
        return Err(malformed("issuer", "its scheme must be http or https"));
    }
    if issuer.host_str().is_none_or(str::is_empty) {
        return Err(malformed("issuer", "it names no host"));
    }
    if !issuer.username().is_empty() || issuer.password().is_some() {
        return Err(malformed("issuer", "it carries embedded credentials"));
    }
    if issuer.query().is_some() || issuer.fragment().is_some() {
        return Err(malformed(
            "issuer",
            "it must carry no query and no fragment",
        ));
    }
    validate_webhook_url(&issuer, &sso.issuer, livemode)?;

    let redirect = url::Url::parse(&sso.redirect_uri)
        .map_err(|_| malformed("redirect_uri", "it is not a URL"))?;
    if !matches!(redirect.scheme(), "http" | "https") {
        return Err(malformed(
            "redirect_uri",
            "its scheme must be http or https",
        ));
    }
    if redirect.host_str().is_none_or(str::is_empty) {
        return Err(malformed("redirect_uri", "it names no host"));
    }
    if redirect.fragment().is_some() {
        return Err(malformed(
            "redirect_uri",
            "it must carry no fragment (RFC 6749 section 3.1.2)",
        ));
    }
    validate_webhook_url(&redirect, &sso.redirect_uri, livemode)?;

    if sso.client_id.trim() != sso.client_id || sso.client_id.contains(':') {
        return Err(malformed(
            "client_id",
            "it must carry no surrounding whitespace and no `:` (client_secret_basic joins it \
             to the secret with one)",
        ));
    }
    if sso.client_secret.trim().is_empty() {
        return Err(malformed("client_secret", "it is blank"));
    }
    // The value as written, never the resolved one — `validate_staff_auth`'s
    // rule, applied to a fourth secret.
    validate_secret(
        "staff_auth.sso.client_secret",
        raw_secrets
            .staff_auth_as_written("sso.client_secret")
            .unwrap_or(""),
        livemode,
    )?;

    if !sso.scopes.iter().any(|scope| scope == "openid") {
        return Err(malformed("scopes", "it must include `openid`"));
    }
    if sso
        .scopes
        .iter()
        .any(|scope| scope.is_empty() || scope.chars().any(char::is_whitespace))
    {
        return Err(malformed(
            "scopes",
            "each scope must be one non-empty token with no whitespace",
        ));
    }
    if sso.required_group.trim().is_empty() {
        return Err(malformed("required_group", "it is blank"));
    }
    if sso.groups_claim.trim().is_empty() {
        return Err(malformed("groups_claim", "it is blank"));
    }

    for (field, values) in [
        ("accepted_acr", &sso.accepted_acr),
        ("accepted_amr", &sso.accepted_amr),
    ] {
        if values.iter().any(|value| value.trim().is_empty()) {
            return Err(malformed(field, "an entry is blank"));
        }
    }
    if sso.accepted_acr.is_empty() && sso.accepted_amr.is_empty() {
        return Err(ConfigError::StaffSsoNoSecondFactorRule);
    }

    Ok(())
}

/// No merchant registration may name the dashboard client's id as an
/// audience it is allowed to request.
///
/// Whole-document scope, beside [`validate_dashboard_binding`], and for the
/// same reason: the value being compared against comes from a *different*
/// entry in the document. It used to be a constant checked per registration
/// inside [`validate_merchant_client`]; ADR-0017 decision 3 retired that
/// constant, and exp23's review had already recorded the move as the thing
/// that would have to happen.
///
/// # Errors
///
/// [`ConfigError::MerchantClaimsDashboardAudience`] — see that variant for
/// why refusing the *registration* matters when `/dash/v1` would refuse the
/// token anyway.
fn validate_no_merchant_claims_the_dashboard_client(
    dashboard: &DashboardClient,
    merchants: &[MerchantClient],
) -> Result<(), ConfigError> {
    for merchant in merchants {
        if merchant.allowed_audiences.contains(&dashboard.client_id) {
            return Err(ConfigError::MerchantClaimsDashboardAudience {
                client_id: merchant.client_id.clone(),
                audience: dashboard.client_id.clone(),
            });
        }
    }
    Ok(())
}

/// See the module docs' "Locating the profile overlay" section.
fn profile_overlay_path(base_path: &Path, profile: &str) -> Option<PathBuf> {
    let parent = base_path.parent().unwrap_or_else(|| Path::new(""));
    let stem = base_path.file_stem()?.to_str()?;
    let file_name = match base_path.extension().and_then(|e| e.to_str()) {
        Some(ext) => format!("{stem}-{profile}.{ext}"),
        None => format!("{stem}-{profile}"),
    };
    Some(parent.join(file_name))
}

/// Walks the merged document, replacing every `${VAR}` found in a string
/// leaf. Step 2 of the boot sequence — see the module docs.
fn resolve_placeholders(
    value: &mut figment::value::Value,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<(), ConfigError> {
    use figment::value::Value;

    match value {
        Value::String(_, s) => {
            *s = resolve_string(s, env)?;
        }
        Value::Array(_, items) => {
            for item in items.iter_mut() {
                resolve_placeholders(item, env)?;
            }
        }
        Value::Dict(_, dict) => {
            for v in dict.values_mut() {
                resolve_placeholders(v, env)?;
            }
        }
        Value::Char(..) | Value::Bool(..) | Value::Num(..) | Value::Empty(..) => {}
    }
    Ok(())
}

/// Replaces every `${VAR}` in `s` with what `env` returns for `VAR`. An
/// unresolved or malformed placeholder is a hard, named error — never an
/// empty string.
///
/// Deliberately index-free (no `s[a..b]`): `clippy::indexing_slicing` is a
/// warn-promoted-to-error lint here, and a byte-range slice on a `&str` can
/// panic on a non-`char`-boundary index anyway, which a "trusted config
/// file" input does not earn an exemption from.
fn resolve_string(s: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<String, ConfigError> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '$' || chars.peek() != Some(&'{') {
            out.push(c);
            continue;
        }
        chars.next(); // consume the '{'

        let mut var = String::new();
        let mut closed = false;
        for c2 in chars.by_ref() {
            if c2 == '}' {
                closed = true;
                break;
            }
            var.push(c2);
        }

        let well_formed =
            closed && !var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !well_formed {
            return Err(ConfigError::MalformedPlaceholder(s.to_owned()));
        }

        let resolved = env(&var).ok_or_else(|| ConfigError::UnresolvedPlaceholder(var.clone()))?;
        out.push_str(&resolved);
    }

    Ok(out)
}

/// Top-level keys that are near misses of a real one, and what the real one is.
/// Matched without regard to case, as is `auth` itself (only the exact lowercase
/// `auth` is the key).
///
/// `Config` ignores unknown top-level keys, and for `auth.methods` that is a
/// fail-open: a deployment that wrote `auth_methods: [keypair]` believes it
/// narrowed the list and permitted all four. Add a spelling here only when it
/// was or plausibly will be written by someone who meant the real key.
const NEAR_MISS_KEYS: [(&str, &str); 5] = [
    ("auth_methods", AUTH_KEY_MEANT),
    ("auth-methods", AUTH_KEY_MEANT),
    ("authentication", AUTH_KEY_MEANT),
    ("authmethods", AUTH_KEY_MEANT),
    // `auth:`'s own child, written with the parent forgotten.
    ("methods", AUTH_KEY_MEANT),
];

/// What every near miss of `auth` was meant to be.
const AUTH_KEY_MEANT: &str = "auth: {methods: [...]}";

/// Refuses a document that spells `auth` wrongly (see [`NEAR_MISS_KEYS`]).
///
/// `Config` does not set `deny_unknown_fields` (an overlay may carry keys a
/// later release reads), so a near miss of `auth` would otherwise be dropped
/// without a word, and the deployment would believe it narrowed
/// `auth.methods` while permitting all four.
fn reject_near_misses(raw: &figment::value::Value) -> Result<(), ConfigError> {
    let Some(document) = raw.as_dict() else {
        return Ok(());
    };
    // Case-insensitively: YAML keys are case-sensitive, so `Auth:` is a key
    // `Config` does not read and would drop, with the same fail-open. The exact
    // `auth` is the key and is the one spelling that passes.
    for written in document.keys() {
        let lowered = written.to_ascii_lowercase();
        let meant = if lowered == "auth" && written != "auth" {
            Some(AUTH_KEY_MEANT)
        } else {
            NEAR_MISS_KEYS
                .iter()
                .find(|(near, _)| *near == lowered)
                .map(|(_, meant)| *meant)
        };
        if let Some(meant) = meant {
            return Err(ConfigError::NearMissKey {
                key: written.clone(),
                meant,
            });
        }
    }
    // Below the top level `auth` is read nowhere, and only `deployment` denies
    // unknown fields, so one mis-indented under any other section is dropped
    // with the same fail-open. Names the first, in alphabetical key order:
    // figment's `Dict` is a `BTreeMap`, so the document's own order is gone.
    if let Some(path) = misplaced_auth_path(raw, "") {
        return Err(ConfigError::MisplacedAuthKey { path });
    }
    Ok(())
}

/// The path of the first key spelt `auth` (in any case) below the top level of
/// `value`, or `None`. `prefix` is the path of `value` itself, empty for the
/// document, so that the document's own `auth` (the one real key) is depth 1
/// and never matched; every mapping inside it, and every array item on the way
/// (`merchant_clients[0].auth`), is one level deeper.
///
/// The contents of `providers[*].settings` and `providers[*].credentials` are
/// not walked: they are free-form maps keyed by each adapter, so a future rail
/// may legitimately need a setting or a credential named `auth`. The map's own
/// key is still checked, and so is everything else under the provider
/// (`providers[0].auth` is refused).
fn misplaced_auth_path(value: &figment::value::Value, prefix: &str) -> Option<String> {
    use figment::value::Value;
    match value {
        Value::Dict(_, dict) => dict.iter().find_map(|(key, child)| {
            let path = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            if !prefix.is_empty() && key.eq_ignore_ascii_case("auth") {
                return Some(path);
            }
            if is_adapter_defined_map(prefix, key) {
                return None;
            }
            misplaced_auth_path(child, &path)
        }),
        Value::Array(_, items) => items
            .iter()
            .enumerate()
            .find_map(|(index, child)| misplaced_auth_path(child, &format!("{prefix}[{index}]"))),
        _ => None,
    }
}

/// Whether `key` under the mapping at `prefix` is one of the two free-form
/// maps an adapter defines the keys of: `providers[<n>].settings` and
/// `providers[<n>].credentials` (`ProviderHost`'s `BTreeMap<String, String>`
/// fields). The names are exact, as serde reads them.
fn is_adapter_defined_map(prefix: &str, key: &str) -> bool {
    matches!(key, "settings" | "credentials")
        && prefix
            .strip_prefix("providers[")
            .and_then(|rest| rest.strip_suffix(']'))
            .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::*;
    use crate::console::ServiceCapability;
    use crate::oauth::CoseKey;

    /// The example config shipped under `config/` at the repo root — see
    /// the module docs. Referenced from a test so it cannot rot.
    const EXAMPLE_BASE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../config/application.yml"
    );

    fn example_env(overrides: BTreeMap<String, String>) -> impl Fn(&str) -> Option<String> {
        let defaults: BTreeMap<&str, &str> = [
            ("MTN_SUBSCRIPTION_KEY", "sub-key-test"),
            ("MTN_API_KEY", "api-key-test"),
            ("MTN_API_USER", "11111111-2222-3333-4444-555555555555"),
            // The **Disbursements** trio (2026-09-15, RFC-0003 § 5). Present
            // here only so the example file resolves; no deployment holds
            // REAL ones (the e2e/demo stack's three are stubs aimed at a
            // `wiremock/wiremock` container) and none of the keys is in
            // `REQUIRED_RAIL_KEYS`, so an operator who leaves all three unset
            // still boots — `mtn_momo::refund` is the only call that needs
            // them and it answers `ProviderError::Config` naming the one that
            // is missing.
            (
                "MTN_DISBURSEMENT_SUBSCRIPTION_KEY",
                "disbursement-sub-key-test",
            ),
            ("MTN_DISBURSEMENT_API_KEY", "disbursement-api-key-test"),
            (
                "MTN_DISBURSEMENT_API_USER",
                "66666666-7777-8888-9999-000000000000",
            ),
            ("ORANGE_MERCHANT_KEY", "merchant-key-test"),
            ("ORANGE_CLIENT_ID", "client-id-test"),
            ("ORANGE_CLIENT_SECRET", "client-secret-test"),
            // `config/application.yml`'s example merchant has carried a
            // webhook endpoint since Step 5; without this, every test that
            // loads the example file fails at step 2 with
            // `UnresolvedPlaceholder` rather than exercising what it is for.
            //
            // Both are at least `MIN_LIVEMODE_WEBHOOK_SECRET_BYTES` long, and
            // that is load-bearing rather than cosmetic: the livemode
            // fixtures resolve through this same table, so a shorter default
            // would make `WeakWebhookSecret` the answer to every livemode
            // webhook case and each of them would pass for the wrong reason.
            (
                "MERCHANT_WEBHOOK_SECRET",
                "whsec-test-32-bytes-of-key-material",
            ),
            (
                "MERCHANT_WEBHOOK_SECRET_NEXT",
                "whsec-test-next-32-bytes-of-key-material",
            ),
        ]
        .into_iter()
        .collect();
        move |key: &str| {
            overrides
                .get(key)
                .cloned()
                .or_else(|| defaults.get(key).map(|v| (*v).to_owned()))
        }
    }

    #[test]
    fn a_valid_config_loads_and_produces_the_expected_typed_values() {
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
            .expect("example config should load");

        assert_eq!(config.deployment.name, "vpay");
        assert!(!config.deployment.livemode);
        assert_eq!(config.deployment.public_base_url, "http://localhost:8080");

        let mtn = config
            .providers
            .iter()
            .find(|p| p.code == "mtn_momo")
            .expect("mtn_momo provider present");
        assert_eq!(
            mtn.credentials.get("subscription_key").map(String::as_str),
            Some("sub-key-test")
        );

        let xaf = config
            .currencies
            .iter()
            .find(|c| c.code == "XAF")
            .expect("XAF currency present");
        assert_eq!(xaf.exponent, 0);

        let merchant = config
            .merchant_clients
            .iter()
            .find(|m| m.client_id == "acme-cameroon")
            .expect("acme-cameroon merchant client present");
        assert_eq!(merchant.grant_types, vec![GrantType::ClientCredentials]);
        // The tenant, not the credential: `/v1` filters every query by this
        // value, so a config whose merchant lost it would boot with no
        // tenancy boundary at all.
        assert_eq!(merchant.merchant_id, "acme-cameroon");
        assert!(
            jwks_has_at_least_one_key(&merchant.jwks),
            "example merchant jwks should be non-empty"
        );
        assert_eq!(merchant.client_secret, None);

        // The example serves no console (R4): `dashboard:` is something a
        // deployment adds, with its `service_clients:`, to turn one on.
        assert!(config.dashboard.is_none());
        assert!(config.service_clients.is_empty());
    }

    #[test]
    fn the_profile_overlay_actually_overrides_a_base_value() {
        let env = example_env(BTreeMap::new());

        let base_only =
            Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
                .expect("base-only load should succeed");
        assert_eq!(base_only.deployment.name, "vpay");

        let overlaid = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "sandbox", &env)
            .expect("sandbox overlay should load");
        assert_eq!(overlaid.deployment.name, "vpay-sandbox");
        // `deployment.name` differs in the overlay — the rest of the base
        // document must survive the merge untouched.
        assert_eq!(overlaid.deployment.public_base_url, "http://localhost:8080");
        assert_eq!(overlaid.providers.len(), base_only.providers.len());
    }

    #[test]
    fn an_unresolved_placeholder_is_a_hard_error_naming_the_variable() {
        let mut overrides = BTreeMap::new();
        // Everything resolves except MTN_API_KEY, which the env fn below
        // will refuse.
        overrides.insert("MTN_SUBSCRIPTION_KEY", "sub-key-test");
        overrides.insert("ORANGE_MERCHANT_KEY", "merchant-key-test");
        // Resolved on purpose: the merged document walks `merchant_clients`
        // before `providers` (figment's dicts are ordered), so leaving the
        // webhook secret unset would make *it* the variable this test names
        // and the assertion below would be about the wrong rule.
        overrides.insert(
            "MERCHANT_WEBHOOK_SECRET",
            "whsec-test-32-bytes-of-key-material",
        );
        let env = move |key: &str| overrides.get(key).map(|v| (*v).to_owned());

        let err = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "sandbox", &env)
            .expect_err("a missing env var must be fatal");
        assert_eq!(
            err,
            ConfigError::UnresolvedPlaceholder("MTN_API_KEY".to_owned())
        );
    }

    #[test]
    fn a_livemode_config_with_an_http_host_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/livemode-insecure-host.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("an http host under livemode must be rejected");
        assert!(matches!(err, ConfigError::InsecureHost(_)));
    }

    #[test]
    fn a_livemode_config_with_a_literal_secret_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/livemode-literal-secret.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a literal secret under livemode must be rejected");
        assert_eq!(
            err,
            ConfigError::LiteralSecret("mtn_momo.api_key".to_owned()),
            "the refusal names the credential, and it is the *credential* rule that fired \
             rather than any of the fixture's other livemode rules"
        );
    }

    /// The other side of the same rule, and the one that had never worked:
    /// a livemode deployment written exactly as the documentation says —
    /// every credential a `${VAR}` — with every variable set, **loads**.
    ///
    /// This is the regression test for a bug that made livemode unbootable.
    /// `validate_secret` asks whether a value is written as a placeholder,
    /// and it used to be asked *after* placeholders had been substituted, so
    /// a correctly written `${MTN_API_KEY}` was `api-key-test` by the time
    /// the rule ran and every livemode boot failed `LiteralSecret`. Both
    /// existing tests passed throughout: the literal fixture failed for the
    /// right reason by accident (a literal is also not a placeholder), and
    /// nothing else in the suite ever loaded a livemode file.
    ///
    /// Reverting the ordering fails exactly here, which is the point.
    #[test]
    fn a_livemode_config_whose_placeholders_resolve_loads() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/livemode-resolved-secret.yml"
        );
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect("a livemode config whose ${VAR}s all resolve must load");

        assert!(config.deployment.livemode);
        let mtn = config
            .providers
            .first()
            .expect("the fixture configures one rail");
        assert_eq!(
            mtn.credentials.get("api_key").map(String::as_str),
            Some("api-key-test"),
            "the loaded config carries the RESOLVED value — the raw text is only what the \
             literal-secret rule is asked about"
        );
    }

    /// The documented spelling — an unquoted YAML `true` under `settings` —
    /// is the one that satisfies ADR-0031 condition 4 in livemode, and the
    /// same file without it does not load.
    #[test]
    fn a_livemode_notchpay_block_written_as_the_docs_show_loads() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/livemode-notchpay-acknowledged.yml"
        );
        let env = example_env(BTreeMap::from([
            (
                "NOTCHPAY_PUBLIC_KEY".to_owned(),
                NOTCHPAY_LIVE_PUBLIC.to_owned(),
            ),
            (
                "NOTCHPAY_PRIVATE_KEY".to_owned(),
                NOTCHPAY_LIVE_PRIVATE.to_owned(),
            ),
        ]));
        let config = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect("an acknowledged livemode notchpay block must load");
        let notchpay = config.providers.first().expect("one rail");
        assert_eq!(
            notchpay
                .settings
                .get("accept_public_key_exposure")
                .map(String::as_str),
            Some("true")
        );

        let raw = std::fs::read_to_string(path).expect("read the fixture");
        let bare = raw.replace("      accept_public_key_exposure: true\n", "");
        assert_ne!(bare, raw, "the fixture carries the line this test removes");
        let dir = std::env::temp_dir().join(format!("vpay-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let bare_path = dir.join("livemode-notchpay-bare.yml");
        std::fs::write(&bare_path, bare).expect("write the bare copy");
        let refused = Config::load_with_env(Some(&bare_path), "does-not-exist", &env);
        let _ = std::fs::remove_file(&bare_path);
        assert_eq!(
            refused.err(),
            Some(ConfigError::PublicKeyExposureNotAcknowledged {
                code: "notchpay".to_owned(),
                setting: "accept_public_key_exposure",
                credential: "public_key",
            })
        );
    }

    // ------------------------------------------------- webhook endpoints ---

    /// The smallest `Config` that passes every rule: one merchant, no rails,
    /// no currencies, `livemode: false`.
    ///
    /// A struct literal rather than a file because the cases that use it vary
    /// **one field** and assert on the variant that names it — a fixture per
    /// variation would be a directory of files differing by one line, and the
    /// thing under test would be harder to see, not easier. The rules that
    /// need a real file to prove anything (that a YAML key reaches the
    /// struct at all) use [`load_fixture`] instead, and say so.
    fn valid_config() -> Config {
        Config {
            routing: Default::default(),
            auth: Default::default(),
            deployment: Deployment {
                name: "test".to_owned(),
                livemode: false,
                public_base_url: "https://api.vpay.test".to_owned(),
                surfaces: None,
                legal_entity: None,
            },
            providers: Vec::new(),
            currencies: Vec::new(),
            webhooks: WebhookPolicy::default(),
            merchant_clients: vec![MerchantClient {
                client_id: "acme-cameroon".to_owned(),
                merchant_id: "acme-cameroon-tenant".to_owned(),
                display_name: None,
                cose_keys: Vec::new(),
                jwks: Some(serde_json::json!({ "keys": [{ "kty": "RSA", "kid": "k1" }] })),
                grant_types: vec![crate::oauth::GrantType::ClientCredentials],
                scopes: vec!["payments:write".to_owned()],
                allowed_audiences: vec![MERCHANT_AUDIENCE.to_owned()],
                client_secret: None,
                webhooks: Vec::new(),
                invoices: crate::oauth::InvoiceDefaults::default(),
                publishable_keys: Vec::new(),
                checkout_origins: Vec::new(),
                legal_entity: None,
            }],
            checkout: CheckoutConfig::default(),
            dashboard: None,
            service_clients: Vec::new(),
            dashboard_client: None,
            staff_auth: None,
            privacy: PrivacyConfig::default(),
        }
    }

    /// Loads a fixture under `tests/fixtures/` with the shared example
    /// environment, and returns whatever `Config::load_with_env` answered.
    ///
    /// The fixture *name* rather than a full path so the cases below read as
    /// a table of rules; every one of them is a real file on disk, because a
    /// rule proved against a `Config` built in memory would not prove that
    /// the YAML shape reaches it (`webhooks:` is `#[serde(default)]`, so a
    /// field name typo is silently an empty list).
    fn load_fixture(name: &str) -> Result<Config, ConfigError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        Config::load_with_env(Some(&path), "does-not-exist", &example_env(BTreeMap::new()))
    }

    /// RFC 8032 §7.1 test vectors 1 and 2, as unpadded base64url — real
    /// Ed25519 public keys, so the tests below fail on the one property they
    /// name rather than on a made-up key.
    const COSE_KEY_A: &str = "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo";
    const COSE_KEY_B: &str = "PUAXw-hDiVqStwqnTRt-vJyYLM8uxJaMwM1V8Sr0Zgw";
    /// The RFC 9679 thumbprint of [`COSE_KEY_A`], lowercase hex: SHA-256 of
    /// `a3 01 01 20 06 21 58 20 ‖ x`, computed outside this workspace.
    const COSE_KEY_A_THUMBPRINT: &str =
        "866eefbd6718c8846cd7ddfe43fc74ab1daac4538ff8514ea2ec2d410a415743";
    /// 32 bytes, unpadded base64url, and not on the curve (y = 2).
    const COSE_KEY_NOT_A_POINT: &str = "AgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn cose_key(public_key: &str, label: Option<&str>) -> crate::oauth::CoseKey {
        crate::oauth::CoseKey {
            public_key: public_key.to_owned(),
            label: label.map(str::to_owned),
        }
    }

    fn with_cose_keys(keys: Vec<crate::oauth::CoseKey>) -> Config {
        let mut config = valid_config();
        config
            .merchant_clients
            .first_mut()
            .expect("the fixture registers one merchant")
            .cose_keys = keys;
        config
    }

    /// The key list is optional, because `jwks` still carries `/v1` until the
    /// OP is deleted: every config written before VP-2 has none and must boot.
    #[test]
    fn a_merchant_with_no_cose_keys_still_loads() {
        assert!(valid_config().validate_all(&RawSecrets::default()).is_ok());
        let config = Config::load_with_env(
            Some(Path::new(EXAMPLE_BASE)),
            "does-not-exist",
            &example_env(BTreeMap::new()),
        )
        .expect("example config should load");
        assert!(
            config
                .merchant_clients
                .iter()
                .all(|merchant| merchant.cose_keys.is_empty()),
            "config/application.yml registers a JWK and no COSE key: the example is a pre-VP-2 file on purpose"
        );
    }

    /// The YAML shape the doc comment promises: a list of `public_key` /
    /// optional `label` entries, several per merchant.
    #[test]
    fn cose_keys_deserialize_from_yaml_and_validate() {
        let yaml = format!(
            "\
deployment:
  name: vpay
  livemode: false
  public_base_url: http://localhost:8080

merchant_clients:
  - client_id: acme-cameroon
    merchant_id: acme-cameroon-tenant
    jwks:
      keys:
        - kty: RSA
          kid: k1
          n: placeholder
          e: AQAB
    grant_types: [client_credentials]
    allowed_audiences: [\"vpay:v1\"]
    cose_keys:
      - public_key: {COSE_KEY_A}
        label: ci-2026-10
      - public_key: {COSE_KEY_B}
"
        );
        let config: Config = serde_yaml_ng::from_str(&yaml).expect("the documented shape parses");
        let merchant = config.merchant_clients.first().expect("one merchant");
        assert_eq!(
            merchant.cose_keys,
            vec![
                cose_key(COSE_KEY_A, Some("ci-2026-10")),
                cose_key(COSE_KEY_B, None),
            ]
        );
        config
            .validate_all(&RawSecrets::default())
            .expect("two distinct Ed25519 keys are a valid registration");
        let registered = merchant.cose_verify_keys().expect("both keys read");
        assert_eq!(registered.len(), 2);
        assert_eq!(
            registered.first().and_then(|key| key.label.as_deref()),
            Some("ci-2026-10")
        );
        assert_ne!(
            registered.first().map(|key| key.key.thumbprint()),
            registered.get(1).map(|key| key.key.thumbprint()),
        );
    }

    // ------------------------------------------------------ auth.methods ---

    /// ADR-0037, one fixture per rule: each file is valid in every respect but
    /// the one it names, so the variant that comes back is the rule under test
    /// and not whichever other rule tripped first.
    #[test]
    fn every_auth_methods_rule_refuses_its_fixture_with_its_own_variant() {
        use crate::AuthMethod::{HmacWebhooks, HumanLogin, Keypair, MachineTokens};
        let disabled = |method, key: &str| ConfigError::AuthMethodDisabled {
            method,
            key: key.to_owned(),
        };
        for (fixture, expected) in [
            ("auth-methods-empty.yml", ConfigError::NoAuthMethods),
            // `methods:` with every item commented out is a null, which is
            // not the absent key and must not read as the all-four default.
            ("auth-methods-null.yml", ConfigError::NoAuthMethods),
            (
                "auth-methods-unknown.yml",
                ConfigError::UnknownAuthMethod("oauth".to_owned()),
            ),
            (
                "auth-methods-duplicate.yml",
                ConfigError::DuplicateAuthMethod(Keypair),
            ),
            (
                "auth-methods-human-login.yml",
                ConfigError::AuthMethodNotConfigured {
                    method: HumanLogin,
                    key: "staff_auth".to_owned(),
                },
            ),
            (
                "auth-methods-human-login-without-dashboard-client.yml",
                ConfigError::AuthMethodNotConfigured {
                    method: HumanLogin,
                    key: "dashboard_client".to_owned(),
                },
            ),
            // The default permits the method; one block alone is still half a
            // sign-in, and half a sign-in is refused, not silently not served.
            (
                "auth-methods-human-login-half-default.yml",
                ConfigError::AuthMethodNotConfigured {
                    method: HumanLogin,
                    key: "staff_auth".to_owned(),
                },
            ),
            (
                "auth-methods-human-login-staff-auth-only-default.yml",
                ConfigError::AuthMethodNotConfigured {
                    method: HumanLogin,
                    key: "dashboard_client".to_owned(),
                },
            ),
            (
                "auth-methods-staff-auth-without-human-login.yml",
                disabled(HumanLogin, "staff_auth"),
            ),
            (
                "auth-methods-dashboard-client-without-human-login.yml",
                disabled(HumanLogin, "dashboard_client"),
            ),
            // The SSO block rides in `staff_auth`, so the method being off takes
            // it with it and the refusal names the block to delete.
            (
                "auth-methods-staff-sso-without-human-login.yml",
                disabled(HumanLogin, "staff_auth"),
            ),
            ("auth-methods-no-way-in.yml", ConfigError::NoWayIn),
            (
                "auth-methods-mcp-without-tokens.yml",
                ConfigError::McpNeedsMachineTokens,
            ),
            (
                "auth-methods-tokens-not-configured.yml",
                ConfigError::AuthMethodNotConfigured {
                    method: MachineTokens,
                    key: "merchant_clients[].jwks".to_owned(),
                },
            ),
            (
                "auth-methods-jwks-without-tokens.yml",
                disabled(MachineTokens, "merchant_clients[acme-cameroon].jwks"),
            ),
            (
                "auth-methods-grant-types-without-tokens.yml",
                disabled(MachineTokens, "merchant_clients[acme-cameroon].grant_types"),
            ),
            (
                "auth-methods-audiences-without-tokens.yml",
                disabled(
                    MachineTokens,
                    "merchant_clients[acme-cameroon].allowed_audiences",
                ),
            ),
            (
                "auth-methods-cose-keys-without-keypair.yml",
                disabled(Keypair, "merchant_clients[acme-cameroon].cose_keys"),
            ),
            (
                "auth-methods-dashboard-without-keypair.yml",
                disabled(Keypair, "dashboard"),
            ),
            (
                "auth-methods-service-clients-without-keypair.yml",
                disabled(Keypair, "service_clients"),
            ),
            (
                "auth-methods-webhooks-without-hmac.yml",
                disabled(
                    HmacWebhooks,
                    "merchant_clients[acme-cameroon].webhooks[primary]",
                ),
            ),
        ] {
            let err = load_fixture(fixture).expect_err(fixture);
            assert_eq!(err, expected, "{fixture}");
            assert_eq!(
                vpay_core::Classify::category(&err).exit_code(),
                78,
                "{fixture}: a contradiction in auth.methods is a deploy to fix"
            );
        }
    }

    /// A merchant needs a credential, whichever methods are permitted; and under
    /// the default a merchant with `cose_keys` alone loads, with none of the
    /// OAuth half (`jwks`, `grant_types`, `allowed_audiences`) that a merchant
    /// minting tokens needs.
    #[test]
    fn a_merchant_needs_a_credential_and_cose_keys_alone_is_enough_under_the_default() {
        let config = load_fixture("auth-methods-default-cose-keys-only.yml")
            .expect("the default must not demand an OAuth half from a keypair merchant");
        let methods = config.auth_methods().expect("resolves");
        assert!(!methods.is_explicit(), "the fixture writes no auth key");
        assert!(methods.permits(crate::AuthMethod::MachineTokens));
        let merchant = config.merchant_clients.first().expect("one merchant");
        assert!(merchant.jwks.is_none() && merchant.grant_types.is_empty());

        for fixture in [
            "auth-methods-merchant-no-credential.yml",
            "auth-methods-keypair-only-merchant-no-credential.yml",
        ] {
            assert_eq!(
                load_fixture(fixture).err(),
                Some(ConfigError::MerchantNoCredential(
                    "acme-cameroon".to_owned()
                )),
                "{fixture}"
            );
        }
    }

    /// The OAuth half is required together and only for a merchant that has a
    /// `jwks`: a `jwks` with no `grant_types` is still refused under the default
    /// (`oauth-merchant-grant-types-missing.yml`); `grant_types` or
    /// `allowed_audiences` without a `jwks` is a dormant half and is refused
    /// (ADR-0037 decision 4); and a grant declared next to a `jwks` is held to
    /// the one permitted value.
    #[test]
    fn grant_types_without_a_jwks_are_still_only_client_credentials() {
        let mut config = valid_config();
        let merchant = config.merchant_clients.first_mut().expect("one merchant");
        merchant.cose_keys = vec![cose_key(COSE_KEY_A, Some("ci"))];
        assert!(
            config.validate_all(&RawSecrets::default()).is_ok(),
            "the fixture with its jwks is valid"
        );

        let merchant = config.merchant_clients.first_mut().expect("one merchant");
        merchant.grant_types = vec![crate::oauth::GrantType::AuthorizationCode];
        assert!(matches!(
            config.validate_all(&RawSecrets::default()),
            Err(ConfigError::DisallowedMerchantGrant { .. })
        ));

        // Without a `jwks` the same declarations are dormant, not a grant to check.
        let merchant = config.merchant_clients.first_mut().expect("one merchant");
        merchant.jwks = None;
        merchant.allowed_audiences.clear();
        merchant.grant_types = vec![crate::oauth::GrantType::ClientCredentials];
        assert_eq!(
            config.validate_all(&RawSecrets::default()).err(),
            Some(ConfigError::MerchantOauthWithoutJwks {
                client_id: "acme-cameroon".to_owned(),
                key: "grant_types",
            })
        );
    }

    /// A dormant OAuth half is refused: `grant_types` or `allowed_audiences`
    /// with no `jwks` while tokens are permitted configures a door nothing can
    /// open, which is how an operator comes to believe it is shut or open.
    #[test]
    fn an_oauth_half_without_a_jwks_is_refused() {
        for (fixture, key) in [
            ("auth-methods-grant-types-without-jwks.yml", "grant_types"),
            (
                "auth-methods-audiences-without-jwks.yml",
                "allowed_audiences",
            ),
        ] {
            let err = load_fixture(fixture).expect_err(fixture);
            assert_eq!(
                err,
                ConfigError::MerchantOauthWithoutJwks {
                    client_id: "acme-cameroon".to_owned(),
                    key,
                },
                "{fixture}"
            );
            assert_eq!(vpay_core::Classify::category(&err).exit_code(), 78);
        }
    }

    /// The dormant-OAuth-half rule and `AuthMethodDisabled` never compete for a
    /// file, and neither relies on the other running first: the merchant check
    /// is told whether `machine_tokens` is permitted and has no verdict when it
    /// is not. The fixture is read without validation so each rule is asked
    /// alone, then the whole load shows which variant the operator sees.
    #[test]
    fn the_dormant_oauth_half_rule_does_not_depend_on_the_method_rules_running_first() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/auth-methods-grant-types-without-tokens.yml");
        let text = std::fs::read_to_string(path).expect("fixture");
        let config: Config = serde_yaml_ng::from_str(&text).expect("a shape that parses");
        let merchant = config.merchant_clients.first().expect("one merchant");
        assert_eq!(
            merchant.jwks, None,
            "the fixture is the half without a jwks"
        );
        assert!(!merchant.grant_types.is_empty());

        assert_eq!(
            validate_merchant_client(merchant, false),
            Ok(()),
            "tokens off: no verdict from the merchant rule, whatever ran before it"
        );
        assert!(
            matches!(
                validate_merchant_client(merchant, true),
                Err(ConfigError::MerchantOauthWithoutJwks { .. })
            ),
            "tokens on: the same registration is the dormant half"
        );
        assert!(
            matches!(
                load_fixture("auth-methods-grant-types-without-tokens.yml"),
                Err(ConfigError::AuthMethodDisabled { .. })
            ),
            "the whole load names the method rule, not the dormant half"
        );
    }

    /// `Config` ignores unknown top-level keys, so `auth_methods:` or
    /// `authentication:` would be dropped and the deployment would permit all
    /// four while its operator believed it had narrowed them.
    #[test]
    fn a_near_miss_of_the_auth_key_is_refused_not_ignored() {
        for (fixture, key) in [
            ("near-miss-key-auth-methods.yml", "auth_methods"),
            ("near-miss-key-authentication.yml", "authentication"),
            ("near-miss-key-methods.yml", "methods"),
        ] {
            let err = load_fixture(fixture).expect_err(fixture);
            assert!(
                matches!(&err, ConfigError::NearMissKey { key: k, .. } if k == key),
                "{fixture}: {err:?}"
            );
            assert!(err.to_string().contains("auth: {methods:"), "{err}");
        }
    }

    /// YAML keys are case-sensitive, so `Auth:` is a key `Config` does not read
    /// and would drop: the same fail-open as `auth_methods:`. Every case
    /// variant of `auth`, and of each spelling in `NEAR_MISS_KEYS`, is refused;
    /// the exact `auth` is the key and stays valid.
    #[test]
    fn a_case_variant_of_the_auth_key_is_refused_not_ignored() {
        let err = load_fixture("near-miss-key-auth-capitalised.yml").expect_err("`Auth:`");
        assert!(
            matches!(&err, ConfigError::NearMissKey { key, .. } if key == "Auth"),
            "{err:?}"
        );
        assert!(err.to_string().contains("auth: {methods:"), "{err}");

        for key in [
            "AUTH",
            "aUTH",
            "Auth_Methods",
            "AUTH-METHODS",
            "Authentication",
            "AuthMethods",
            "Methods",
            "METHODS",
        ] {
            let raw: figment::value::Value = figment::Figment::from(
                figment::providers::Yaml::string(&format!("{key}:\n  methods: [keypair]\n")),
            )
            .extract()
            .expect("a document");
            assert!(
                matches!(
                    reject_near_misses(&raw),
                    Err(ConfigError::NearMissKey { key: ref k, .. }) if k == key
                ),
                "{key}"
            );
        }

        let exact: figment::value::Value = figment::Figment::from(
            figment::providers::Yaml::string("auth:\n  methods: [keypair]\n"),
        )
        .extract()
        .expect("a document");
        assert!(
            reject_near_misses(&exact).is_ok(),
            "the exact key is the key"
        );
    }

    /// `auth` is a top-level key. Under `deployment:` it would be dropped and
    /// the deployment would permit all four methods. The walk over the raw
    /// document names it before `deployment`'s `deny_unknown_fields` is asked;
    /// that attribute is exercised by the next test, with a key that is not
    /// `auth`.
    #[test]
    fn an_auth_block_under_deployment_is_refused_not_ignored() {
        let err = load_fixture("deployment-auth-nested.yml").expect_err("auth under deployment");
        assert_eq!(
            err,
            ConfigError::MisplacedAuthKey {
                path: "deployment.auth".to_owned()
            },
            "{err:?}"
        );
    }

    /// Any other key `Deployment` does not know (`surface:` for `surfaces:`) is
    /// a shape error from `deny_unknown_fields`, the second line of defence
    /// behind the `auth` walk: it is the only thing that catches it, since the
    /// walk looks for `auth` alone.
    #[test]
    fn a_stray_key_under_deployment_is_a_shape_error() {
        let err = load_fixture("deployment-unknown-key.yml").expect_err("deny_unknown_fields");
        assert!(
            matches!(&err, ConfigError::Shape(m) if m.contains("unknown field") && m.contains("surface")),
            "{err:?}"
        );
    }

    /// `Config` does not deny unknown fields below the top level (an overlay may
    /// carry a key a later release reads), so an `auth:` mis-indented under
    /// `checkout`, `webhooks[]`, `dashboard`, `providers[]` or
    /// `merchant_clients[]` would be dropped and the deployment would permit
    /// all four methods. Refused at any depth, arrays counting as a level, and
    /// the error names the path.
    #[test]
    fn a_misplaced_auth_key_is_refused_at_any_depth() {
        for (fixture, path) in [
            ("misplaced-auth-checkout.yml", "checkout.auth"),
            (
                "misplaced-auth-merchant-client.yml",
                "merchant_clients[0].auth",
            ),
        ] {
            let err = load_fixture(fixture).expect_err(fixture);
            assert_eq!(
                err,
                ConfigError::MisplacedAuthKey {
                    path: path.to_owned()
                },
                "{fixture}"
            );
            assert!(err.to_string().contains(path), "{err}");
            assert_eq!(vpay_core::Classify::category(&err).exit_code(), 78);
        }
    }

    /// The same walk over documents built in place: every section the review
    /// named, a case variant, a key two levels down and an array inside an
    /// array, each naming its own path; and what must keep loading past it.
    #[test]
    fn the_misplaced_auth_walk_names_the_path_and_spares_what_is_not_a_key() {
        let raw = |yaml: &str| -> figment::value::Value {
            figment::Figment::from(figment::providers::Yaml::string(yaml))
                .extract()
                .expect("a document")
        };
        for (yaml, path) in [
            ("webhooks:\n  - id: a\n    auth: {}\n", "webhooks[0].auth"),
            (
                "dashboard:\n  auth: {methods: [keypair]}\n",
                "dashboard.auth",
            ),
            (
                "providers:\n  - code: x\n  - code: y\n    auth: ~\n",
                "providers[1].auth",
            ),
            ("checkout:\n  AUTH: {}\n", "checkout.AUTH"),
            ("checkout:\n  Auth: ~\n", "checkout.Auth"),
            ("a:\n  b:\n    auth: 1\n", "a.b.auth"),
            ("a:\n  - - auth: 1\n", "a[0][0].auth"),
            ("auth:\n  auth: {}\n", "auth.auth"),
            // The free-form maps are skipped, nothing else under a provider is.
            (
                "providers:\n  - code: x\n    auth: {}\n",
                "providers[0].auth",
            ),
            (
                "providers:\n  - code: x\n    host:\n      auth: 1\n",
                "providers[0].host.auth",
            ),
            // Only a `providers` array's items hold such maps: a `settings` or
            // `credentials` anywhere else is not adapter-defined.
            (
                "checkout:\n  settings:\n    auth: 1\n",
                "checkout.settings.auth",
            ),
            (
                "webhooks:\n  - credentials:\n      auth: 1\n",
                "webhooks[0].credentials.auth",
            ),
        ] {
            assert_eq!(
                reject_near_misses(&raw(yaml)),
                Err(ConfigError::MisplacedAuthKey {
                    path: path.to_owned()
                }),
                "{yaml}"
            );
        }
        for yaml in [
            "auth:\n  methods: [keypair]\n",
            "checkout:\n  name: auth\n  authorization: x\n  oauth: {}\n",
            "merchant_clients:\n  - client_id: auth\n    labels: [auth]\n",
            "providers:\n  - code: x\n    credentials:\n      auth: ${X}\n",
            "providers:\n  - code: x\n    settings:\n      auth: v\n      Auth: v\n",
        ] {
            assert!(
                reject_near_misses(&raw(yaml)).is_ok(),
                "a value, a longer word, the exact top-level key or an adapter-defined map's entry is not a misplaced key: {yaml}"
            );
        }
    }

    /// `providers[*].settings` and `providers[*].credentials` are free-form maps
    /// whose keys each adapter defines, so a rail that needs a credential named
    /// `auth` must still load; the provider's own `auth` key is the same
    /// fail-open as anywhere else and stays refused.
    #[test]
    fn an_adapters_own_auth_setting_or_credential_is_not_a_misplaced_key() {
        let raw = |yaml: &str| -> figment::value::Value {
            figment::Figment::from(figment::providers::Yaml::string(yaml))
                .extract()
                .expect("a document")
        };
        for map in ["credentials", "settings"] {
            let yaml = format!("providers:\n  - code: x\n    {map}:\n      auth: ${{X}}\n");
            assert_eq!(
                reject_near_misses(&raw(&yaml)),
                Ok(()),
                "providers[0].{map}.auth"
            );
        }
        let both = "providers:\n  - code: x\n    settings: {auth: a}\n    credentials: {auth: b}\n    auth: {methods: [keypair]}\n";
        assert_eq!(
            reject_near_misses(&raw(both)),
            Err(ConfigError::MisplacedAuthKey {
                path: "providers[0].auth".to_owned()
            }),
            "the skip covers the two maps and nothing beside them"
        );
    }

    /// Every profile file tracked under `config/` still loads past the walk:
    /// none carries a legitimate nested `auth` key. The directory is globbed,
    /// so a profile file added later is checked without anyone remembering to
    /// list it; the floor on the count keeps a glob that matched nothing (a
    /// moved directory, a wrong extension) from passing for a clean answer.
    ///
    /// Only tracked files are read. The demo overlay under `.e2e/` is
    /// git-ignored and exists only after `cargo xtask gen-demo-keys`, so a test that
    /// read it would panic on a clean checkout, which is what CI has.
    #[test]
    fn no_shipped_configuration_carries_a_nested_auth_key() {
        let config_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config");
        let mut shipped: Vec<std::path::PathBuf> = std::fs::read_dir(&config_dir)
            .expect("the shipped config directory")
            .map(|entry| entry.expect("a directory entry").path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "yml"))
            .collect();
        shipped.sort();
        let names: Vec<_> = shipped
            .iter()
            .filter_map(|path| path.file_name()?.to_str())
            .collect();
        for expected in [
            "application.yml",
            "application-live.yml",
            "application-sandbox.yml",
            "application-notchpay-sandbox.yml",
        ] {
            assert!(
                names.contains(&expected),
                "the glob over config/*.yml missed {expected}: found {names:?}"
            );
        }
        for path in &shipped {
            let text = std::fs::read_to_string(path).expect("a readable file");
            let raw: figment::value::Value =
                figment::Figment::from(figment::providers::Yaml::string(&text))
                    .extract()
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(reject_near_misses(&raw), Ok(()), "{}", path.display());
        }
    }

    /// A misspelt key under `auth:` must not be dropped: a deployment that
    /// believes it set `methods` and did not would permit all four.
    #[test]
    fn a_misspelt_key_under_auth_is_a_shape_error() {
        let err = load_fixture("auth-methods-unknown-field.yml").expect_err("deny_unknown_fields");
        assert!(
            matches!(&err, ConfigError::Shape(m) if m.contains("method")),
            "{err:?}"
        );
    }

    /// The four shapes the key is for, each loading and resolving to exactly
    /// what it names.
    #[test]
    fn the_supported_auth_shapes_load_and_resolve_to_what_they_name() {
        use crate::AuthMethod::{HmacWebhooks, Keypair, MachineTokens};
        for (fixture, expected) in [
            ("auth-methods-keypair-only.yml", vec![Keypair]),
            ("auth-methods-tokens-only.yml", vec![MachineTokens]),
            (
                "auth-methods-keypair-and-hmac.yml",
                vec![Keypair, HmacWebhooks],
            ),
            (
                "auth-methods-both-ways-on-v1.yml",
                vec![Keypair, MachineTokens],
            ),
        ] {
            let config = load_fixture(fixture).unwrap_or_else(|e| panic!("{fixture}: {e}"));
            let methods = config.auth_methods().expect("validate_all resolved it");
            assert!(methods.is_explicit(), "{fixture}");
            assert_eq!(
                methods.permitted().collect::<Vec<_>>(),
                expected,
                "{fixture}"
            );
        }
    }

    /// Absent `auth.methods` is the all-four default, so every config written
    /// before the key keeps booting: the shipped example file carries a `jwks`,
    /// webhooks and `cose_keys` blocks, and none of them is refused.
    #[test]
    fn an_absent_auth_methods_permits_every_method_and_the_example_still_loads() {
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
            .expect("the shipped example loads under the default");
        let methods = config.auth_methods().expect("resolves");
        assert!(!methods.is_explicit());
        assert_eq!(methods.permitted().count(), 4);
        // Permitted is not served: the shipped file writes neither block of
        // `human_login`, so the default permits it and serves it nowhere.
        assert!(methods.permits(crate::AuthMethod::HumanLogin));
        assert!(!methods.human_login_served());
        assert!(
            !methods.served().any(|m| m == crate::AuthMethod::HumanLogin),
            "human_login is permitted by the default and its blocks are absent"
        );
    }

    /// R4: the console is optional. A file with no `dashboard:` loads, carries
    /// none, and the shipped base file is such a file — so a deployment that
    /// writes nothing serves no `/dash/v1` and no `/svc/v1`.
    #[test]
    fn a_config_with_no_dashboard_block_loads_with_the_console_off() {
        let env = example_env(BTreeMap::new());
        let base = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
            .expect("the shipped base file loads");
        assert!(
            base.dashboard.is_none(),
            "the base file must not enable the console"
        );
        assert!(base.service_clients.is_empty());

        // An ordinary file with no console.
        let bare = load_fixture("console-off.yml").expect("a file with no dashboard loads");
        assert!(bare.dashboard.is_none());
    }

    #[test]
    fn two_merchants_registering_one_cose_key_are_rejected() {
        let err = load_fixture("cose-key-duplicate.yml")
            .expect_err("one COSE key naming two merchants must be rejected");
        let ConfigError::DuplicateCoseKey {
            thumbprint,
            first,
            second,
        } = err
        else {
            panic!("expected DuplicateCoseKey, got {err:?}");
        };
        assert_eq!(first, "acme-cameroon");
        assert_eq!(second, "beta-douala");
        // The RFC 9679 thumbprint of RFC 8032's first public key, lowercase
        // hex — derived independently of this crate (SHA-256 over the
        // deterministic CBOR of {1: 1, -1: 6, -2: x}), so a change in how
        // vpay computes it fails here rather than silently re-keying every
        // log line that names a key.
        assert_eq!(thumbprint.len(), 64);
        assert!(
            thumbprint.chars().all(|c| c.is_ascii_hexdigit()),
            "{thumbprint}"
        );
        assert_eq!(thumbprint, COSE_KEY_A_THUMBPRINT);
    }

    /// The same defect inside one registration: one merchant, one key listed
    /// twice, once under a label.
    #[test]
    fn one_merchant_listing_a_cose_key_twice_is_rejected() {
        let config = with_cose_keys(vec![
            cose_key(COSE_KEY_A, None),
            cose_key(COSE_KEY_B, None),
            cose_key(COSE_KEY_A, Some("again")),
        ]);
        let err = config
            .validate_all(&RawSecrets::default())
            .expect_err("a key listed twice must be rejected");
        assert_eq!(
            err,
            ConfigError::DuplicateCoseKey {
                thumbprint: COSE_KEY_A_THUMBPRINT.to_owned(),
                first: "acme-cameroon".to_owned(),
                second: "acme-cameroon".to_owned(),
            }
        );
    }

    #[test]
    fn a_cose_key_that_is_not_an_ed25519_point_is_rejected() {
        let err = load_fixture("cose-key-not-a-point.yml")
            .expect_err("32 bytes off the curve must be rejected");
        assert_eq!(
            err,
            ConfigError::MalformedCoseKey {
                client_id: "acme-cameroon".to_owned(),
                // The second entry: the first is valid and must not be blamed.
                index: 1,
                reason: "public_key is 32 bytes but not a valid Ed25519 public key",
            }
        );
    }

    /// Every other way a `cose_keys` entry is wrong, against the same rule, in
    /// memory — one file per near-miss would be a dozen files saying one thing.
    #[test]
    fn every_malformed_cose_key_is_rejected_with_its_own_reason() {
        let padded = format!("{COSE_KEY_A}=");
        let standard_alphabet = COSE_KEY_A.replace('_', "/").replace('-', "+");
        // 42 and 44 characters of unpadded base64url are 31 and 33 bytes.
        let thirty_one = "A".repeat(42);
        let thirty_three = "A".repeat(44);
        let long_label = "x".repeat(65);
        let not_base64url = "not base64url, but 43 characters long..........";
        let hex = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";

        const NOT_BASE64URL: &str = "public_key must be unpadded base64url (RFC 4648 §5, characters A-Z a-z 0-9 - _ and no `=`)";
        const WRONG_LENGTH: &str =
            "public_key must decode to exactly 32 bytes (an Ed25519 public key)";
        let cases: Vec<(crate::oauth::CoseKey, &str)> = vec![
            (cose_key("", None), WRONG_LENGTH),
            (cose_key(&padded, None), NOT_BASE64URL),
            (cose_key(&standard_alphabet, None), NOT_BASE64URL),
            (cose_key(not_base64url, None), NOT_BASE64URL),
            // Hex is inside the base64url alphabet: 64 characters read as 48 bytes.
            (cose_key(hex, None), WRONG_LENGTH),
            (cose_key(&thirty_one, None), WRONG_LENGTH),
            (cose_key(&thirty_three, None), WRONG_LENGTH),
            (
                cose_key(COSE_KEY_NOT_A_POINT, None),
                "public_key is 32 bytes but not a valid Ed25519 public key",
            ),
            (
                cose_key(COSE_KEY_A, Some("  ")),
                "label must not be blank; omit the key entirely to leave it unnamed",
            ),
            (
                cose_key(COSE_KEY_A, Some(&long_label)),
                "label must be at most 64 characters",
            ),
        ];
        for (entry, reason) in cases {
            let err = with_cose_keys(vec![entry.clone()])
                .validate_all(&RawSecrets::default())
                .expect_err("a malformed entry must be rejected");
            assert_eq!(
                err,
                ConfigError::MalformedCoseKey {
                    client_id: "acme-cameroon".to_owned(),
                    index: 0,
                    reason,
                },
                "for {entry:?}"
            );
        }

        // And the two values at the label bound that must be accepted.
        let at_the_bound = "x".repeat(64);
        for label in [Some("a"), Some(at_the_bound.as_str()), None] {
            assert!(
                with_cose_keys(vec![cose_key(COSE_KEY_A, label)])
                    .validate_all(&RawSecrets::default())
                    .is_ok(),
                "label {label:?}"
            );
        }
    }

    /// The rules `validate_webhook_endpoints` enforces, one fixture each.
    ///
    /// Table-driven rather than eight functions because each case is one
    /// file and one expected variant, and a table makes a *missing* rule
    /// visible as a missing row. Each fixture's own header states what its
    /// only defect is — which is what stops a case from passing for the
    /// wrong reason.
    #[test]
    fn every_webhook_endpoint_rule_refuses_its_own_fixture() {
        let client = "acme-cameroon".to_owned();
        let endpoint = "primary".to_owned();

        let cases: Vec<(&str, ConfigError)> = vec![
            (
                "webhook-empty-endpoint-id.yml",
                ConfigError::WebhookEndpointMissingId {
                    client_id: client.clone(),
                    index: 0,
                },
            ),
            (
                "webhook-duplicate-endpoint-id.yml",
                ConfigError::DuplicateWebhookEndpointId {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                },
            ),
            (
                "webhook-no-secrets.yml",
                ConfigError::WebhookSecretCount {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                    count: 0,
                },
            ),
            (
                "webhook-three-secrets.yml",
                ConfigError::WebhookSecretCount {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                    count: 3,
                },
            ),
            (
                "webhook-empty-secret.yml",
                ConfigError::EmptyWebhookSecret {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                    index: 0,
                },
            ),
            (
                "webhook-livemode-insecure-url.yml",
                ConfigError::InsecureHost("http://hooks.acme.example/vpay".to_owned()),
            ),
            (
                "webhook-livemode-stub-url.yml",
                ConfigError::StubHostInLivemode(
                    "https://wiremock-webhook.internal/webhooks".to_owned(),
                ),
            ),
            (
                "webhook-livemode-literal-secret.yml",
                ConfigError::LiteralSecret("acme-cameroon.webhooks.primary.secrets[0]".to_owned()),
            ),
            // The four migration-0022 bounds, in both deployments — the
            // constraint they mirror is not a livemode policy, and a table
            // with only the sandbox half could not show that.
            (
                "webhook-endpoint-id-too-long.yml",
                ConfigError::WebhookEndpointIdTooLong {
                    client_id: client.clone(),
                    endpoint_id: "p".repeat(65),
                    length: 65,
                    max: 64,
                },
            ),
            (
                "webhook-livemode-endpoint-id-too-long.yml",
                ConfigError::WebhookEndpointIdTooLong {
                    client_id: client.clone(),
                    endpoint_id: "p".repeat(65),
                    length: 65,
                    max: 64,
                },
            ),
            (
                "webhook-empty-url.yml",
                ConfigError::WebhookUrlMissing {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                },
            ),
            (
                "webhook-url-too-long.yml",
                ConfigError::WebhookUrlTooLong {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                    length: 2049,
                    max: 2048,
                },
            ),
            (
                "webhook-livemode-url-too-long.yml",
                ConfigError::WebhookUrlTooLong {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                    length: 2049,
                    max: 2048,
                },
            ),
            // The three the URL parser answers and `validate_host`
            // structurally cannot.
            (
                "webhook-unparseable-url.yml",
                ConfigError::WebhookUrlUnparseable {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                    reason: "relative URL without a base".to_owned(),
                },
            ),
            (
                "webhook-livemode-bare-scheme-url.yml",
                ConfigError::WebhookUrlUnparseable {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                    reason: "empty host".to_owned(),
                },
            ),
            (
                "webhook-livemode-hostless-url.yml",
                ConfigError::WebhookUrlMissingHost {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                },
            ),
            // The same rule in sandbox: `mailto:x` has nowhere to POST to in
            // either deployment, so this is not livemode policy. Without this
            // row the rule could go back to being livemode-only and only the
            // row above would still pass.
            (
                "webhook-sandbox-hostless-url.yml",
                ConfigError::WebhookUrlMissingHost {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                },
            ),
            // A stub marker in the *host*, with a clean path — the half of
            // the stub rule that survives searching `host_str` alone rather
            // than the whole URL.
            (
                "webhook-livemode-stub-host-url.yml",
                ConfigError::StubHostInLivemode("https://mock.example/x".to_owned()),
            ),
            (
                "webhook-url-with-credentials.yml",
                ConfigError::WebhookUrlHasCredentials {
                    client_id: client.clone(),
                    endpoint_id: endpoint.clone(),
                },
            ),
        ];

        for (fixture, expected) in cases {
            let error = load_fixture(fixture)
                .err()
                .unwrap_or_else(|| panic!("{fixture} must be refused"));
            assert_eq!(
                error, expected,
                "{fixture} was refused for the wrong reason"
            );
        }
    }

    /// Two livemode URLs that must **load**, both of which the rail-host
    /// rules refused: an uppercase scheme, and a stub word in the path.
    ///
    /// This is the direction the refusal table cannot show. Every row there
    /// passes for a validator that refuses everything, and both of these are
    /// URLs a real merchant writes — `HTTPS://…` because a scheme is
    /// case-insensitive and something upstream normalised it, `/mockups`
    /// because it is a path on their own domain. `webhook-livemode-stub-
    /// host-url.yml` is the counterweight: narrowing the search to the host
    /// and deleting it are different, and only both tests together say so.
    #[test]
    fn a_livemode_endpoint_may_be_uppercase_and_may_have_a_stub_word_in_its_path() {
        let config = load_fixture("webhook-livemode-accepted-urls.yml")
            .expect("an uppercase scheme and a `/mockups` path are ordinary livemode endpoints");

        let urls: Vec<(&str, &str)> = config
            .merchant_clients
            .first()
            .expect("the fixture configures one merchant")
            .webhooks
            .iter()
            .map(|endpoint| (endpoint.id.as_str(), endpoint.url.as_str()))
            .collect();
        assert_eq!(
            urls,
            [
                // Carried through exactly as written: validation parses a
                // copy and never rewrites the value the deliverer will use.
                ("uppercase-scheme", "HTTPS://Hooks.Example/x"),
                ("stub-word-in-path", "https://hooks.example/mockups"),
            ]
        );
    }

    /// The other half of the literal-secret pair: a livemode endpoint whose
    /// `${VAR}`s all resolve must **load**.
    ///
    /// This is the case that catches the mistake the rail credentials
    /// already made once (`livemode-resolved-secret.yml`'s header): running
    /// the rule after step 2 would make every correctly written livemode
    /// deployment unbootable, and the literal fixture above would go on
    /// passing because a literal is also not a placeholder. Both directions,
    /// or neither proves anything.
    #[test]
    fn a_livemode_webhook_secret_written_as_a_placeholder_loads_and_carries_the_resolved_value() {
        let config = load_fixture("webhook-livemode-resolved-secret.yml")
            .expect("a livemode config whose webhook ${VAR}s all resolve must load");

        let endpoint = config
            .merchant_clients
            .first()
            .and_then(|client| client.webhooks.first())
            .expect("the fixture configures one endpoint");
        assert_eq!(endpoint.id, "primary");
        assert_eq!(
            endpoint.secrets,
            vec![
                "whsec-test-32-bytes-of-key-material".to_owned(),
                "whsec-test-next-32-bytes-of-key-material".to_owned()
            ],
            "the loaded config carries the RESOLVED secrets — the raw text is only what the \
             literal-secret rule is asked about"
        );
    }

    /// A livemode secret shorter than the floor is refused, and a
    /// 32-byte one boots.
    ///
    /// Both halves, and neither proves anything alone: a rule implemented as
    /// "refuse every livemode secret" would pass the first assertion, and one
    /// implemented as `Ok(())` would pass the second. The fixture is written
    /// correctly — a `${VAR}`, so `LiteralSecret` is satisfied — and only the
    /// *resolved* value differs between the two runs, which is the whole
    /// distinction this rule adds.
    #[test]
    fn a_livemode_webhook_secret_below_the_floor_is_refused() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/webhook-livemode-weak-secret.yml");

        let weak = example_env(BTreeMap::from([(
            "MERCHANT_WEBHOOK_SECRET".to_owned(),
            "a".to_owned(),
        )]));
        assert_eq!(
            Config::load_with_env(Some(&path), "does-not-exist", &weak)
                .expect_err("a one-byte livemode signing secret must be refused"),
            ConfigError::WeakWebhookSecret {
                client_id: "acme-cameroon".to_owned(),
                endpoint_id: "primary".to_owned(),
                index: 0,
                length: 1,
                min: MIN_LIVEMODE_WEBHOOK_SECRET_BYTES,
            }
        );

        // Exactly at the floor — the boundary, not a comfortable margin.
        let at_the_floor = "x".repeat(MIN_LIVEMODE_WEBHOOK_SECRET_BYTES);
        let strong = example_env(BTreeMap::from([(
            "MERCHANT_WEBHOOK_SECRET".to_owned(),
            at_the_floor.clone(),
        )]));
        let config = Config::load_with_env(Some(&path), "does-not-exist", &strong)
            .expect("a secret at the floor must boot");
        assert_eq!(
            config
                .merchant_clients
                .first()
                .and_then(|client| client.webhooks.first())
                .map(|endpoint| endpoint.secrets.clone()),
            Some(vec![at_the_floor]),
        );

        // And one byte under it does not, which is what makes the comparison
        // `<` rather than `<=`.
        let one_short = example_env(BTreeMap::from([(
            "MERCHANT_WEBHOOK_SECRET".to_owned(),
            "x".repeat(MIN_LIVEMODE_WEBHOOK_SECRET_BYTES - 1),
        )]));
        assert!(matches!(
            Config::load_with_env(Some(&path), "does-not-exist", &one_short),
            Err(ConfigError::WeakWebhookSecret { .. })
        ));
    }

    /// The floor is livemode's alone: a sandbox stack's throwaway secret is
    /// short and must keep booting.
    ///
    /// Without this case the rule could be tightened to every deployment and
    /// nothing here would say that `compose.e2e.yml`, `cargo xtask gen-demo-keys`
    /// and every developer's local stack had stopped starting.
    #[test]
    fn a_short_sandbox_webhook_secret_still_loads() {
        let config = load_fixture("webhook-empty-endpoint-id.yml");
        // That fixture is refused for its own reason; what matters is that
        // its one-word literal secret is not the reason.
        assert_eq!(
            config.expect_err("the fixture has its own defect"),
            ConfigError::WebhookEndpointMissingId {
                client_id: "acme-cameroon".to_owned(),
                index: 0,
            }
        );

        // And the real one: `sandbox-literal-secret.yml`'s deployment is
        // `livemode: false`, and `config/application.yml`'s example merchant
        // resolves a secret through the environment. Neither is asked for 32
        // bytes.
        let short = example_env(BTreeMap::from([(
            "MERCHANT_WEBHOOK_SECRET".to_owned(),
            "whsec-short".to_owned(),
        )]));
        Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &short)
            .expect("a sandbox deployment's throwaway webhook secret is not held to the floor");
    }

    /// A livemode deployment may not switch the SSRF verdict off.
    ///
    /// The fixture is loaded from disk rather than assembled in memory for
    /// [`load_fixture`]'s reason: `webhooks:` is `#[serde(default)]`, so a
    /// renamed key or a moved field would be an *absent* block and the
    /// deployment would boot with the safe value — this rule would then never
    /// fire, and a `Config` built by hand would never notice. The second half
    /// asserts the same file with `livemode: false` loads **and carries the
    /// flag**, which is what separates "the rule is livemode's" from "the key
    /// is being ignored".
    #[test]
    fn a_livemode_deployment_may_not_allow_private_webhook_targets() {
        assert_eq!(
            load_fixture("webhook-livemode-private-targets.yml")
                .expect_err("livemode + allow_private_targets must not boot"),
            ConfigError::PrivateWebhookTargetsInLivemode
        );

        let mut sandbox = valid_config();
        sandbox.webhooks.allow_private_targets = true;
        sandbox
            .validate_all(&RawSecrets::default())
            .expect("a sandbox deployment may deliver to its own private receiver");

        let mut live = valid_config();
        live.deployment.livemode = true;
        assert!(
            live.validate_all(&RawSecrets::default()).is_ok(),
            "livemode alone is not the defect; the pair is"
        );
    }

    /// The default is the safe one, and it survives a document that has never
    /// heard of the key.
    ///
    /// `config/application.yml` deliberately does **not** set
    /// `allow_private_targets` (the sandbox overlay does), so this reads the
    /// shipped example: a deployment that upgrades into a build carrying this
    /// guard gets it switched on, rather than inheriting the pre-guard
    /// behaviour because its file predates the key.
    #[test]
    fn a_document_with_no_webhooks_block_refuses_private_targets() {
        let config = Config::load_with_env(
            Some(Path::new(EXAMPLE_BASE)),
            "does-not-exist",
            &example_env(BTreeMap::new()),
        )
        .expect("the example config loads");
        assert!(
            !config.webhooks.allow_private_targets,
            "an absent `webhooks:` block must mean the guard refuses private targets"
        );
    }

    /// The sandbox overlay is the file the compose stack and CI actually
    /// load (`compose.e2e.yml` sets `VPAY_PROFILE: sandbox`), and its
    /// receiver — `wiremock-webhook`, a compose service — resolves to a
    /// private address. If this key ever leaves that overlay, every webhook
    /// in the e2e stack and in `sdks/stripe-compat` starts being refused
    /// `ssrf_blocked`, which is a failure a long way from its cause.
    #[test]
    fn the_sandbox_overlay_allows_its_own_private_receiver() {
        let config = Config::load_with_env(
            Some(Path::new(EXAMPLE_BASE)),
            "sandbox",
            &example_env(BTreeMap::new()),
        )
        .expect("the sandbox overlay loads");
        assert!(
            config.webhooks.allow_private_targets,
            "config/application-sandbox.yml must allow the compose receiver"
        );
        assert!(
            !config.deployment.livemode,
            "…and it may only do so because that overlay is not livemode"
        );
    }

    /// `config/application-notchpay-sandbox.yml` is what
    /// `docs/runbooks/notchpay-sandbox-test.md` boots for RFC-0012 step 5, and
    /// nothing else loads it. So this does: with keys shaped like Notch Pay's
    /// real sandbox keys (`test.`, measured 2026-10-20) it boots outside
    /// livemode, routes `notchpay` alone, at Notch Pay's one host.
    #[test]
    fn the_notchpay_sandbox_overlay_loads_with_real_shaped_test_keys() {
        let env = example_env(BTreeMap::from([
            (
                "NOTCHPAY_TEST_PUBLIC_KEY".to_owned(),
                "public-key-test.0005".to_owned(),
            ),
            (
                "NOTCHPAY_TEST_PRIVATE_KEY".to_owned(),
                "private-key-test.0006".to_owned(),
            ),
            (
                "NOTCHPAY_SANDBOX_MERCHANT_JWK_KID".to_owned(),
                "notchpay-sandbox-merchant-kid".to_owned(),
            ),
            (
                "NOTCHPAY_SANDBOX_MERCHANT_JWK_N".to_owned(),
                "placeholder-rsa-modulus".to_owned(),
            ),
            // A throwaway Ed25519 public key (from `cargo xtask
            // gen-envelope-key`; its seed was discarded): `cose_keys` must be
            // a real curve point, which a placeholder string is not.
            (
                "NOTCHPAY_SANDBOX_MERCHANT_COSE_KEY".to_owned(),
                "--wZufB1tlx1anIhfl_FRzdHGPehraNt7iWLaKIT5gU".to_owned(),
            ),
        ]));
        let config = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "notchpay-sandbox", &env)
            .expect("the notchpay-sandbox overlay loads");
        assert!(!config.deployment.livemode);
        let codes: Vec<&str> = config.providers.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, ["notchpay"]);
        assert_eq!(
            config.providers.first().map(|p| p.host.url.as_str()),
            Some("https://api.notchpay.co")
        );
        // The overlay turns the console on for its one merchant, and boot
        // (`validate_all`, run by the load above) already proved that tenant
        // registered: the base file serves no console, so this is the overlay's.
        assert_eq!(
            config.dashboard.as_ref().map(|d| d.merchant_id.as_str()),
            Some("notchpay-sandbox-merchant")
        );
    }

    /// The two length bounds are transcribed from migration 0022, and this
    /// reads the migration to prove it.
    ///
    /// The bounds exist to refuse at boot what the database would otherwise
    /// refuse inside a fan-out transaction, so a constant that drifted from
    /// the CHECK would put the refusal back exactly where it was — except now
    /// with a boot-time rule that looks like it covers the case. Reading the
    /// SQL is the only assertion that cannot drift with it.
    #[test]
    fn the_length_bounds_are_migration_0022s() {
        let sql = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../migrations/0022_create-webhook-deliveries.sql"),
        )
        .expect("migration 0022 is in the tree");

        assert!(
            sql.contains(&format!(
                "CONSTRAINT endpoint_id_length CHECK (char_length(endpoint_id) BETWEEN {} AND {})",
                WEBHOOK_ENDPOINT_ID_CHARS.start(),
                WEBHOOK_ENDPOINT_ID_CHARS.end()
            )),
            "WEBHOOK_ENDPOINT_ID_CHARS no longer matches migration 0022's endpoint_id_length"
        );
        assert!(
            sql.contains(&format!(
                "CONSTRAINT url_length CHECK (char_length(url) BETWEEN {} AND {})",
                WEBHOOK_URL_CHARS.start(),
                WEBHOOK_URL_CHARS.end()
            )),
            "WEBHOOK_URL_CHARS no longer matches migration 0022's url_length"
        );
    }

    /// A merchant with no `webhooks:` key at all is a complete, valid
    /// registration.
    ///
    /// Not a formality: an empty list is what `vpay_worker::webhooks`'s
    /// fan-out treats as "mark this event done with zero deliveries", so a
    /// rule that required at least one endpoint would make webhooks
    /// mandatory for every merchant vpay has.
    #[test]
    fn a_merchant_with_no_webhooks_configured_is_valid() {
        let config = load_fixture("oauth-duplicate-merchant-id.yml");
        // That fixture is refused for its *own* reason (a shared tenant),
        // never for the absent `webhooks:` key.
        assert_eq!(
            config.expect_err("the fixture has its own defect"),
            ConfigError::DuplicateMerchantId("shared-tenant".to_owned())
        );

        // And the example config, which does configure one, loads.
        let example = Config::load_with_env(
            Some(Path::new(EXAMPLE_BASE)),
            "does-not-exist",
            &example_env(BTreeMap::new()),
        )
        .expect("the example config loads");
        let acme = example
            .merchant_clients
            .iter()
            .find(|client| client.client_id == "acme-cameroon")
            .expect("the example merchant is registered");
        assert_eq!(
            acme.webhooks.len(),
            1,
            "config/application.yml's example merchant carries the compose receiver endpoint"
        );
        let endpoint = acme.webhooks.first().expect("one endpoint");
        assert_eq!(endpoint.id, "primary");
        assert_eq!(endpoint.url, "http://wiremock-webhook:8080/webhooks");
        assert_eq!(
            endpoint.secrets,
            vec!["whsec-test-32-bytes-of-key-material".to_owned()],
            "the placeholder in the file resolved through `example_env`"
        );
    }

    /// A literal is fine in a sandbox: the rule is about live money, and a
    /// developer's stub rail has a throwaway key.
    ///
    /// Without this case, "check the raw text" could be implemented as
    /// "refuse every literal" and every local stack would stop booting with
    /// nothing here to say so.
    #[test]
    fn a_sandbox_config_with_a_literal_secret_loads() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sandbox-literal-secret.yml"
        );
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect("a literal secret outside livemode must load");
        assert!(!config.deployment.livemode);
    }

    /// An unresolved placeholder stays fatal in livemode, and stays fatal as
    /// *itself*.
    ///
    /// The two rules are easy to collapse into one now that both are about
    /// `${VAR}`s, and collapsing them would be a real loss: "you wrote a
    /// literal" and "the variable is not set in this environment" send an
    /// operator to two different places, and only one of them is a file they
    /// can edit.
    #[test]
    fn a_livemode_placeholder_that_does_not_resolve_is_still_the_unresolved_error() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/livemode-resolved-secret.yml"
        );
        // Everything resolves except MTN_API_KEY.
        let env = |key: &str| match key {
            "MTN_API_KEY" => None,
            _ => Some("set".to_owned()),
        };
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("an unset variable must still be fatal");
        assert_eq!(
            err,
            ConfigError::UnresolvedPlaceholder("MTN_API_KEY".to_owned())
        );
    }

    #[test]
    fn a_currency_exponent_that_does_not_match_the_canonical_table_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/currency-exponent-mismatch.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a wrong exponent for a known currency must be rejected");
        assert_eq!(
            err,
            ConfigError::CurrencyExponentMismatch {
                code: "XAF".to_owned(),
                given: 2,
                expected: 0,
            }
        );
    }

    #[test]
    fn a_duplicate_provider_code_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/duplicate-provider-code.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a duplicate provider code must be rejected");
        assert_eq!(
            err,
            ConfigError::DuplicateProviderCode("mtn_momo".to_owned())
        );
    }

    #[test]
    fn a_rail_missing_a_required_setting_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/provider-missing-setting.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a rail missing a required setting must be rejected");
        assert_eq!(
            err,
            ConfigError::MissingProviderSetting {
                code: "mtn_momo".to_owned(),
                section: "settings",
                key: "api_user".to_owned(),
            }
        );
    }

    #[test]
    fn a_rail_missing_a_required_credential_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/provider-missing-credential.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a rail missing a required credential must be rejected");
        assert_eq!(
            err,
            ConfigError::MissingProviderSetting {
                code: "orange_money".to_owned(),
                section: "credentials",
                key: "client_secret".to_owned(),
            }
        );
    }

    /// The half a `contains_key` check would miss: an operator who wrote the
    /// key and left the value blank gets the same refusal as one who omitted
    /// it, rather than a 401 from the rail hours later.
    #[test]
    fn a_required_key_present_but_empty_is_treated_as_missing() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/provider-empty-credential.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("an empty required credential must be rejected");
        assert_eq!(
            err,
            ConfigError::MissingProviderSetting {
                code: "orange_money".to_owned(),
                section: "credentials",
                key: "client_secret".to_owned(),
            }
        );
    }

    /// A rail with no row in `REQUIRED_RAIL_KEYS` must load: which rails a
    /// *binary* implements is `ConfigError::ProviderWithoutAdapter`'s
    /// question, raised where the linked adapters are known, and answering it
    /// twice would mean an operator reads the less useful message.
    #[test]
    fn a_rail_this_crate_has_no_key_table_for_is_not_refused_here() {
        let host = ProviderHost {
            code: "some_future_rail".to_owned(),
            enabled: true,
            host: HostEntry {
                url: "https://rail.example".to_owned(),
                label: "future".to_owned(),
            },
            settings: BTreeMap::new(),
            callback_url: None,
            currency: "XAF".to_owned(),
            credentials: BTreeMap::new(),
            display_name: None,
            callbacks: None,
        };
        assert_eq!(validate_required_rail_keys(&host, false), Ok(()));
    }

    /// A `notchpay` block as a sandbox deployment writes it: both keys,
    /// carrying `test_`; `cm.mobile`; XAF. Fixture key names a secret scanner
    /// cannot mistake for a real provider's.
    fn notchpay(public_key: &str, private_key: &str) -> ProviderHost {
        ProviderHost {
            code: "notchpay".to_owned(),
            enabled: true,
            host: HostEntry {
                url: "https://api.notchpay.co".to_owned(),
                label: "notchpay".to_owned(),
            },
            settings: BTreeMap::from([("channel".to_owned(), "cm.mobile".to_owned())]),
            callback_url: None,
            currency: "XAF".to_owned(),
            credentials: BTreeMap::from([
                ("public_key".to_owned(), public_key.to_owned()),
                ("private_key".to_owned(), private_key.to_owned()),
            ]),
            display_name: None,
            callbacks: None,
        }
    }

    const NOTCHPAY_TEST_PUBLIC: &str = "public-key-test_0001";
    const NOTCHPAY_TEST_PRIVATE: &str = "private-key-test_0002";
    const NOTCHPAY_LIVE_PUBLIC: &str = "public-key-live-0003";
    const NOTCHPAY_LIVE_PRIVATE: &str = "private-key-live-0004";
    /// The shape Notch Pay's sandbox keys were seen to carry on 2026-10-20:
    /// `test` followed by `.`, and no `test_`. Not a real key.
    const NOTCHPAY_SANDBOX_SHAPED_PUBLIC: &str = "public-key-test.0005";
    const NOTCHPAY_SANDBOX_SHAPED_PRIVATE: &str = "private-key-test.0006";

    /// The defect the 2026-10-20 sandbox session found: the rule read `test_`
    /// only, so a genuine sandbox key (`test.`) was refused outside livemode
    /// and admitted in it. Both directions, for the measured shape.
    #[test]
    fn a_key_shaped_like_notch_pays_real_sandbox_keys_is_a_test_key() {
        let sandbox = notchpay(
            NOTCHPAY_SANDBOX_SHAPED_PUBLIC,
            NOTCHPAY_SANDBOX_SHAPED_PRIVATE,
        );
        assert_eq!(validate_required_rail_keys(&sandbox, false), Ok(()));
        assert_eq!(
            validate_required_rail_keys(&acknowledged(sandbox), true),
            Err(ConfigError::RailKeyLivemodeMismatch {
                code: "notchpay".to_owned(),
                key: "public_key".to_owned(),
                marker: "carries",
                livemode: true,
            })
        );
        assert_eq!(
            validate_required_rail_keys(
                &acknowledged(notchpay(
                    NOTCHPAY_LIVE_PUBLIC,
                    NOTCHPAY_SANDBOX_SHAPED_PRIVATE
                )),
                true
            ),
            Err(ConfigError::RailKeyLivemodeMismatch {
                code: "notchpay".to_owned(),
                key: "private_key".to_owned(),
                marker: "carries",
                livemode: true,
            })
        );
    }

    /// Either marker is a test key, so the documented shape and the measured
    /// one may sit side by side in a sandbox, and `test` with neither
    /// separator is not a marker at all.
    #[test]
    fn either_marker_makes_a_test_key_and_a_bare_test_does_not() {
        assert_eq!(
            validate_required_rail_keys(
                &notchpay(NOTCHPAY_SANDBOX_SHAPED_PUBLIC, NOTCHPAY_TEST_PRIVATE),
                false
            ),
            Ok(())
        );
        assert_eq!(
            validate_required_rail_keys(
                &notchpay("public-key-test0007", NOTCHPAY_TEST_PRIVATE),
                false
            ),
            Err(ConfigError::RailKeyLivemodeMismatch {
                code: "notchpay".to_owned(),
                key: "public_key".to_owned(),
                marker: "lacks",
                livemode: false,
            })
        );
    }

    #[test]
    fn a_sandbox_notchpay_block_with_test_keys_boots() {
        assert_eq!(
            validate_required_rail_keys(
                &notchpay(NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE),
                false
            ),
            Ok(())
        );
        assert_eq!(
            validate_required_rail_keys(
                &acknowledged(notchpay(NOTCHPAY_LIVE_PUBLIC, NOTCHPAY_LIVE_PRIVATE)),
                true
            ),
            Ok(())
        );
    }

    fn acknowledged(mut host: ProviderHost) -> ProviderHost {
        host.settings
            .insert("accept_public_key_exposure".to_owned(), "true".to_owned());
        host
    }

    /// ADR-0031 condition 4 as amended on 2026-10-20: livemode refuses a
    /// `notchpay` block that does not accept the public key's exposure, and
    /// `false` is not acceptance.
    #[test]
    fn a_livemode_notchpay_block_without_the_acknowledgement_is_refused() {
        let refused = Err(ConfigError::PublicKeyExposureNotAcknowledged {
            code: "notchpay".to_owned(),
            setting: "accept_public_key_exposure",
            credential: "public_key",
        });
        let bare = notchpay(NOTCHPAY_LIVE_PUBLIC, NOTCHPAY_LIVE_PRIVATE);
        assert_eq!(validate_required_rail_keys(&bare, true), refused);
        let mut declined = bare;
        declined
            .settings
            .insert("accept_public_key_exposure".to_owned(), "false".to_owned());
        assert_eq!(validate_required_rail_keys(&declined, true), refused);
    }

    #[test]
    fn the_acknowledgement_refusal_names_the_setting_and_the_key_never_a_value() {
        let error = validate_required_rail_keys(
            &notchpay(NOTCHPAY_LIVE_PUBLIC, NOTCHPAY_LIVE_PRIVATE),
            true,
        )
        .expect_err("livemode without the acknowledgement");
        for rendered in [error.to_string(), format!("{error:?}")] {
            for key in [NOTCHPAY_LIVE_PUBLIC, NOTCHPAY_LIVE_PRIVATE] {
                assert!(!rendered.contains(key), "{rendered}");
            }
            assert!(
                rendered.contains("accept_public_key_exposure"),
                "{rendered}"
            );
            assert!(rendered.contains("public_key"), "{rendered}");
        }
        let message = error.to_string();
        assert!(message.contains("ADR-0031"), "{message}");
        assert!(
            message.contains("https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/adapter-notchpay.md"),
            "{message}"
        );
    }

    /// A sandbox needs no acknowledgement: there, the boot warning is the
    /// whole of condition 4. Setting it is allowed and changes nothing.
    #[test]
    fn a_sandbox_notchpay_block_needs_no_acknowledgement() {
        let bare = notchpay(NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE);
        assert_eq!(validate_required_rail_keys(&bare, false), Ok(()));
        assert_eq!(
            validate_required_rail_keys(&acknowledged(bare), false),
            Ok(())
        );
    }

    /// Only `true` and `false`, in either mode: a `yes` that reads as
    /// acceptance to a person and as nothing to the check is refused rather
    /// than guessed at.
    #[test]
    fn the_acknowledgement_is_true_or_false_and_nothing_else() {
        for livemode in [false, true] {
            let (public_key, private_key) = if livemode {
                (NOTCHPAY_LIVE_PUBLIC, NOTCHPAY_LIVE_PRIVATE)
            } else {
                (NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE)
            };
            for value in ["yes", "1", "True ", ""] {
                let mut host = notchpay(public_key, private_key);
                host.settings
                    .insert("accept_public_key_exposure".to_owned(), value.to_owned());
                let refused = validate_required_rail_keys(&host, livemode);
                assert!(
                    matches!(
                        refused,
                        Err(ConfigError::ProviderSettingNotAllowed { .. }
                            | ConfigError::PublicKeyExposureNotAcknowledged { .. })
                    ),
                    "{value:?} under livemode {livemode}: {refused:?}"
                );
            }
        }
    }

    /// ADR-0031 condition 2: the public key alone never boots, and neither
    /// does the private key alone.
    #[test]
    fn notchpay_requires_both_keys() {
        for missing in ["public_key", "private_key"] {
            let mut host = notchpay(NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE);
            host.credentials.remove(missing);
            assert_eq!(
                validate_required_rail_keys(&host, false),
                Err(ConfigError::MissingProviderSetting {
                    code: "notchpay".to_owned(),
                    section: "credentials",
                    key: missing.to_owned(),
                })
            );
        }
    }

    /// RFC-0012 § 2. Each key on its own, in both directions: a test key in
    /// livemode, a live key in a sandbox.
    #[test]
    fn a_notchpay_key_must_agree_with_livemode() {
        let cases = [
            (
                NOTCHPAY_TEST_PUBLIC,
                NOTCHPAY_LIVE_PRIVATE,
                true,
                "public_key",
                "carries",
            ),
            (
                NOTCHPAY_LIVE_PUBLIC,
                NOTCHPAY_TEST_PRIVATE,
                true,
                "private_key",
                "carries",
            ),
            (
                NOTCHPAY_LIVE_PUBLIC,
                NOTCHPAY_TEST_PRIVATE,
                false,
                "public_key",
                "lacks",
            ),
            (
                NOTCHPAY_TEST_PUBLIC,
                NOTCHPAY_LIVE_PRIVATE,
                false,
                "private_key",
                "lacks",
            ),
        ];
        for (public_key, private_key, livemode, key, marker) in cases {
            assert_eq!(
                validate_required_rail_keys(&notchpay(public_key, private_key), livemode),
                Err(ConfigError::RailKeyLivemodeMismatch {
                    code: "notchpay".to_owned(),
                    key: key.to_owned(),
                    marker,
                    livemode,
                }),
                "{key} under livemode {livemode}"
            );
        }
    }

    #[test]
    fn a_notchpay_key_livemode_mismatch_never_prints_the_key() {
        let error = validate_required_rail_keys(
            &notchpay(NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE),
            true,
        )
        .expect_err("test keys in livemode");
        for rendered in [error.to_string(), format!("{error:?}")] {
            for key in [NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE] {
                assert!(!rendered.contains(key), "{rendered}");
            }
            assert!(rendered.contains("credentials.public_key") || rendered.contains("public_key"));
        }
    }

    /// `cm.mtn` and `cm.orange` wait for ADR-0029 D6: configured for a whole
    /// deployment, either would fail every payer on the other network.
    #[test]
    fn a_notchpay_channel_outside_the_adapters_list_is_refused() {
        for channel in ["cm.mtn", "cm.orange", "ci.orange", ""] {
            let mut host = notchpay(NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE);
            host.settings
                .insert("channel".to_owned(), channel.to_owned());
            let refused = validate_required_rail_keys(&host, false);
            assert!(
                matches!(
                    refused,
                    Err(ConfigError::ProviderSettingNotAllowed { .. }
                        | ConfigError::MissingProviderSetting { .. })
                ),
                "{channel:?}: {refused:?}"
            );
        }
    }

    #[test]
    fn notchpay_charges_in_xaf_only() {
        let mut host = notchpay(NOTCHPAY_TEST_PUBLIC, NOTCHPAY_TEST_PRIVATE);
        host.currency = "XOF".to_owned();
        assert_eq!(
            validate_required_rail_keys(&host, false),
            Err(ConfigError::ProviderCurrencyNotAllowed {
                code: "notchpay".to_owned(),
                currency: "XOF".to_owned(),
                allowed: "XAF".to_owned(),
            })
        );
    }

    /// The new columns are empty on the two older rows, so nothing about
    /// MTN's or Orange's boot moved — whatever their keys contain.
    #[test]
    fn the_older_rails_carry_no_livemode_key_rule() {
        for row in REQUIRED_RAIL_KEYS
            .iter()
            .filter(|row| row.code != "notchpay")
        {
            assert!(row.test_marked_credentials.is_empty(), "{}", row.code);
            assert!(row.setting_values.is_empty(), "{}", row.code);
            assert!(row.currencies.is_empty(), "{}", row.code);
            assert!(row.livemode_acknowledgement.is_none(), "{}", row.code);
        }
    }

    #[test]
    fn a_rail_currency_outside_the_canonical_table_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/provider-unknown-currency.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a currency vpay-core does not know must be rejected");
        assert_eq!(err, ConfigError::UnknownCurrency("USD".to_owned()));
    }

    #[test]
    fn a_livemode_callback_url_that_is_not_https_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/livemode-insecure-callback-url.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("an http callback URL under livemode must be rejected");
        assert_eq!(
            err,
            ConfigError::InsecureHost(
                "http://callbacks.vpay.example/provider/mtn_momo/callback".to_owned()
            )
        );
    }

    /// The rule applies to the *derived* callback too, which is the form
    /// almost every deployment uses: a livemode deployment whose
    /// `public_base_url` is plaintext would otherwise hand a live rail an
    /// `http://` callback that nothing had checked.
    #[test]
    fn a_livemode_deployment_cannot_derive_a_plaintext_callback_url() {
        let config = Config {
            routing: Default::default(),
            auth: Default::default(),
            deployment: Deployment {
                name: "prod".to_owned(),
                livemode: true,
                public_base_url: "http://api.vpay.example".to_owned(),
                surfaces: None,
                legal_entity: None,
            },
            providers: vec![ProviderHost {
                code: "mtn_momo".to_owned(),
                enabled: true,
                host: HostEntry {
                    url: "https://proxy.momoapi.mtn.com".to_owned(),
                    label: "mtn-cm-prod".to_owned(),
                },
                settings: BTreeMap::from([
                    ("target_environment".to_owned(), "mtncameroon".to_owned()),
                    ("api_user".to_owned(), "a-uuid".to_owned()),
                ]),
                callback_url: None,
                currency: "EUR".to_owned(),
                credentials: BTreeMap::from([
                    ("subscription_key".to_owned(), "${K}".to_owned()),
                    ("api_key".to_owned(), "${A}".to_owned()),
                ]),
                display_name: None,
                callbacks: None,
            }],
            currencies: Vec::new(),
            webhooks: WebhookPolicy::default(),
            merchant_clients: Vec::new(),
            checkout: CheckoutConfig::default(),
            dashboard: None,
            service_clients: Vec::new(),
            dashboard_client: None,
            staff_auth: None,
            privacy: PrivacyConfig::default(),
        };

        assert_eq!(
            config.validate_all(&RawSecrets::identity(&config)),
            Err(ConfigError::InsecureHost(
                "http://api.vpay.example/provider/mtn_momo/callback".to_owned()
            ))
        );
    }

    /// The projection every rail call is handed. Asserted on the example
    /// config rather than a hand-built struct so the derivation is proven
    /// against the file an operator actually edits.
    #[test]
    fn to_provider_config_projects_the_example_config_onto_the_port() {
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
            .expect("example config should load");
        let mtn = config
            .providers
            .iter()
            .find(|p| p.code == "mtn_momo")
            .expect("the example config configures mtn_momo");

        let projected = mtn
            .to_provider_config(&config.deployment)
            .expect("the example config's currency is canonical");

        assert_eq!(projected.base_url, "http://wiremock-mtn:8080");
        // Derived, not configured: `public_base_url` + docs/api/README.md's
        // path.
        assert_eq!(
            projected.callback_url,
            "http://localhost:8080/provider/mtn_momo/callback"
        );
        // EUR, from the rail's profile — MTN's sandbox rejects XAF.
        assert_eq!(projected.currency, Currency::Eur);
        assert_eq!(
            projected
                .settings
                .get("target_environment")
                .map(String::as_str),
            Some("sandbox")
        );
        // The `${MTN_API_KEY}` placeholder is resolved by the time an
        // adapter sees it, never handed on as a literal `${...}`.
        assert_eq!(
            projected.credentials.get("api_key").map(String::as_str),
            Some("api-key-test")
        );
        assert_eq!(
            projected.connect_timeout,
            vpay_provider::DEFAULT_CONNECT_TIMEOUT
        );
        assert_eq!(
            projected.request_timeout,
            vpay_provider::DEFAULT_REQUEST_TIMEOUT
        );
    }

    /// A trailing slash on `public_base_url` must not produce a doubled one
    /// in the callback path — a rail would POST to a URL the router does not
    /// match, and the only symptom would be callbacks that never arrive.
    #[test]
    fn a_derived_callback_url_survives_a_trailing_slash_and_an_override_wins() {
        let deployment = Deployment {
            name: "test".to_owned(),
            livemode: false,
            public_base_url: "https://api.vpay.test/".to_owned(),
            surfaces: None,
            legal_entity: None,
        };
        let mut host = ProviderHost {
            code: "orange_money".to_owned(),
            enabled: true,
            host: HostEntry {
                url: "https://rail.example/orange-money-webpay/dev".to_owned(),
                label: "orange".to_owned(),
            },
            settings: BTreeMap::new(),
            callback_url: None,
            currency: "xaf".to_owned(),
            credentials: BTreeMap::new(),
            display_name: None,
            callbacks: None,
        };

        assert_eq!(
            host.effective_callback_url(&deployment),
            "https://api.vpay.test/provider/orange_money/callback"
        );
        // Lower-case in YAML is accepted: the wire API is lower-case and an
        // operator copying a currency from a request body should not be
        // refused for it.
        assert_eq!(
            host.to_provider_config(&deployment)
                .expect("xaf is canonical once upper-cased")
                .currency,
            Currency::Xaf
        );

        host.callback_url = Some("https://callbacks.vpay.test/orange".to_owned());
        assert_eq!(
            host.effective_callback_url(&deployment),
            "https://callbacks.vpay.test/orange"
        );
    }

    /// The one error `to_provider_config` can return, reachable only for a
    /// `ProviderHost` built in code — a loaded one has already been refused
    /// at boot.
    #[test]
    fn to_provider_config_names_a_currency_it_cannot_parse() {
        let deployment = Deployment {
            name: "test".to_owned(),
            livemode: false,
            public_base_url: "https://api.vpay.test".to_owned(),
            surfaces: None,
            legal_entity: None,
        };
        let host = ProviderHost {
            code: "mtn_momo".to_owned(),
            enabled: true,
            host: HostEntry {
                url: "https://rail.example".to_owned(),
                label: "rail".to_owned(),
            },
            settings: BTreeMap::new(),
            callback_url: None,
            currency: "GBP".to_owned(),
            credentials: BTreeMap::new(),
            display_name: None,
            callbacks: None,
        };

        assert_eq!(
            host.to_provider_config(&deployment),
            Err(ConfigError::UnknownCurrency("GBP".to_owned()))
        );
    }

    #[test]
    fn a_malformed_yaml_file_produces_a_clean_typed_error_not_a_panic() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/malformed.yml");
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("malformed YAML must be a clean error");
        assert!(matches!(err, ConfigError::Load(_, _)));
    }

    #[test]
    fn a_missing_config_path_is_a_named_error_not_a_default() {
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(None, "sandbox", &env)
            .expect_err("no path must not silently fall back to a default");
        assert_eq!(err, ConfigError::MissingPath);
    }

    #[test]
    fn a_nonexistent_base_file_is_a_named_error() {
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(
            Some(Path::new("/definitely/does/not/exist/application.yml")),
            "sandbox",
            &env,
        )
        .expect_err("a missing base file must be a named error");
        assert!(matches!(err, ConfigError::FileNotFound(_)));
    }

    #[test]
    fn resolve_string_leaves_plain_text_untouched() {
        let env = |_: &str| None;
        assert_eq!(
            resolve_string("plain text", &env).as_deref(),
            Ok("plain text")
        );
    }

    #[test]
    fn resolve_string_substitutes_an_embedded_placeholder() {
        let env = |k: &str| (k == "HOST").then(|| "example.com".to_owned());
        assert_eq!(
            resolve_string("https://${HOST}/api", &env).as_deref(),
            Ok("https://example.com/api")
        );
    }

    #[test]
    fn resolve_string_rejects_an_unterminated_placeholder() {
        let env = |_: &str| None;
        assert_eq!(
            resolve_string("${UNCLOSED", &env),
            Err(ConfigError::MalformedPlaceholder("${UNCLOSED".to_owned()))
        );
    }

    /// A known-secret literal must never appear in `ProviderHost`'s `Debug`
    /// output. This is the test that would fail if someone re-derived
    /// `Debug` on `ProviderHost` — the exact regression this hand-written
    /// impl exists to prevent.
    #[test]
    fn provider_host_debug_output_never_contains_a_credential_value() {
        let host = ProviderHost {
            code: "mtn_momo".to_owned(),
            enabled: true,
            host: HostEntry {
                url: "https://proxy.momoapi.mtn.com".to_owned(),
                label: "mtn-cm-prod".to_owned(),
            },
            settings: BTreeMap::from([(
                "subscription_key_header".to_owned(),
                "Ocp-Apim-Subscription-Key".to_owned(),
            )]),
            callback_url: None,
            currency: "EUR".to_owned(),
            credentials: BTreeMap::from([(
                "api_key".to_owned(),
                "super-secret-live-mtn-key".to_owned(),
            )]),
            display_name: None,
            callbacks: None,
        };

        let formatted = format!("{host:?}");

        assert!(
            !formatted.contains("super-secret-live-mtn-key"),
            "credential value leaked into Debug output: {formatted}"
        );
    }

    /// The redaction must not swallow everything: an operator reading a log
    /// line still needs the rail code, host, non-secret settings, and which
    /// credential *keys* loaded (without their values) — otherwise the
    /// redacted `Debug` is useless and people will work around it.
    #[test]
    fn provider_host_debug_output_still_contains_the_non_secret_fields() {
        let host = ProviderHost {
            code: "mtn_momo".to_owned(),
            enabled: true,
            host: HostEntry {
                url: "https://proxy.momoapi.mtn.com".to_owned(),
                label: "mtn-cm-prod".to_owned(),
            },
            settings: BTreeMap::from([(
                "subscription_key_header".to_owned(),
                "Ocp-Apim-Subscription-Key".to_owned(),
            )]),
            callback_url: None,
            currency: "EUR".to_owned(),
            credentials: BTreeMap::from([(
                "api_key".to_owned(),
                "super-secret-live-mtn-key".to_owned(),
            )]),
            display_name: None,
            callbacks: None,
        };

        let formatted = format!("{host:?}");

        assert!(formatted.contains("mtn_momo"), "{formatted}");
        assert!(
            formatted.contains("https://proxy.momoapi.mtn.com"),
            "{formatted}"
        );
        assert!(formatted.contains("mtn-cm-prod"), "{formatted}");
        assert!(formatted.contains("subscription_key_header"), "{formatted}");
        assert!(
            formatted.contains("Ocp-Apim-Subscription-Key"),
            "{formatted}"
        );
        assert!(formatted.contains("api_key"), "{formatted}");
        assert!(formatted.contains("[redacted]"), "{formatted}");
    }

    /// Proves the composition argued in [`Config`]'s doc comment: a whole
    /// loaded [`Config`] (which keeps `#[derive(Debug)]`) still never leaks
    /// a nested provider's credential value, because the derive delegates
    /// to [`ProviderHost`]'s hand-written impl for each element of
    /// `providers`.
    #[test]
    fn a_whole_config_debug_output_never_contains_a_credential_value() {
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
            .expect("example config should load");

        let formatted = format!("{config:?}");

        // No assertion message interpolates `formatted`. The subject of this
        // test is a `Debug` string built from a `Config` whose credentials
        // were resolved from the environment, so precisely when one of these
        // assertions fails, `formatted` is the string holding the credential
        // value in cleartext — and a failed test writes its message to the
        // CI log (CodeQL rust/cleartext-logging). Each message names the
        // credential's path in `config/application.yml` instead; that is
        // enough to find the missing redaction, and costs nothing an
        // operator would have been allowed to read anyway.
        assert!(
            !formatted.contains("sub-key-test"),
            "Config Debug leaked providers[mtn_momo].credentials.subscription_key"
        );
        assert!(
            !formatted.contains("api-key-test"),
            "Config Debug leaked providers[mtn_momo].credentials.api_key"
        );
        assert!(
            !formatted.contains("merchant-key-test"),
            "Config Debug leaked providers[orange_money].credentials.merchant_key"
        );
        // Non-secret fields survive the trip through the whole `Config`.
        assert!(
            formatted.contains("vpay"),
            "Config Debug dropped deployment.name"
        );
        assert!(
            formatted.contains("mtn_momo"),
            "Config Debug dropped providers[mtn_momo].code"
        );
        assert!(
            formatted.contains("[redacted]"),
            "Config Debug dropped the [redacted] marker that stands in for a credential value"
        );
    }

    // --- OAuth client validation rules (ADR-0010, docs/flows/dashboard-auth.md) ---

    #[test]
    fn a_duplicate_client_id_across_merchant_and_service_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-duplicate-client-id.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a client_id shared by a merchant and a service must be rejected");
        assert_eq!(err, ConfigError::DuplicateClientId("shared-id".to_owned()));
    }

    /// Two credentials, one tenant. Everything else about both clients is
    /// valid — only the shared `merchant_id` is wrong — so this fires on the
    /// rule under test rather than on whichever check runs first.
    #[test]
    fn two_merchant_clients_sharing_a_merchant_id_are_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-duplicate-merchant-id.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("two clients naming the same tenant must be rejected");
        assert_eq!(
            err,
            ConfigError::DuplicateMerchantId("shared-tenant".to_owned())
        );
    }

    // --- checkout (Step 9, D4/D6) ---

    /// Every checkout rule, one fixture each — the same table shape
    /// `every_webhook_endpoint_rule_refuses_its_own_fixture` uses and for the
    /// same reason: a *missing* rule shows up as a missing row.
    ///
    /// Each fixture's own header states what its only defect is, which is
    /// what stops a case from passing because some earlier rule fired.
    #[test]
    fn every_checkout_rule_refuses_its_own_fixture() {
        let cases: Vec<(&str, ConfigError)> = vec![
            (
                "checkout-base-url-malformed.yml",
                ConfigError::MalformedCheckoutBaseUrl {
                    url: "https://checkout.example?tenant=acme".to_owned(),
                    reason: "it must carry no query string",
                },
            ),
            (
                "checkout-base-url-insecure.yml",
                ConfigError::InsecureCheckoutBaseUrl {
                    url: "http://checkout.example".to_owned(),
                },
            ),
            (
                "checkout-origin-malformed.yml",
                ConfigError::MalformedCheckoutOrigin {
                    client_id: "acme-cameroon".to_owned(),
                    origin: "https://shop.example/checkout".to_owned(),
                    reason: "an origin is scheme://host[:port] with no path, not even a \
                             trailing slash",
                },
            ),
            (
                "checkout-origin-insecure.yml",
                ConfigError::InsecureCheckoutOrigin {
                    client_id: "acme-cameroon".to_owned(),
                    origin: "http://localhost:3000".to_owned(),
                },
            ),
            (
                "checkout-origin-duplicate.yml",
                ConfigError::DuplicateCheckoutOrigin {
                    origin: "https://shop.example".to_owned(),
                    first: "acme-cameroon".to_owned(),
                    second: "beta-douala".to_owned(),
                },
            ),
            (
                "checkout-origins-without-base-url.yml",
                ConfigError::CheckoutOriginsWithoutBaseUrl {
                    client_id: "acme-cameroon".to_owned(),
                },
            ),
            (
                "checkout-origin-non-canonical.yml",
                ConfigError::NonCanonicalCheckoutOrigin {
                    client_id: "acme-cameroon".to_owned(),
                    origin: "https://Shop.example:443".to_owned(),
                    canonical: "https://shop.example".to_owned(),
                },
            ),
            (
                "merchant-display-name-too-long.yml",
                ConfigError::MalformedDisplayName {
                    client_id: "acme-cameroon".to_owned(),
                    display_name: "Acme Cameroun Societe Anonyme de Distribution Generale et \
                                   de Services Divers SARL"
                        .to_owned(),
                    reason: "it must be at most 80 characters; it is painted into a heading \
                             on a phone-sized page",
                },
            ),
        ];

        for (fixture, expected) in cases {
            let error = load_fixture(fixture)
                .map(|_| ())
                .expect_err(&format!("{fixture} must be refused"));
            assert_eq!(error, expected, "{fixture}");
        }
    }

    /// The `staff_auth` block's `Debug` prints neither secret, which are the
    /// pepper every staff password hash is made with and the key every TOTP seed
    /// is sealed under. Messages name the field, never the value: a failing
    /// assertion here would otherwise write the secret to the CI log.
    #[test]
    fn a_staff_auth_block_prints_neither_secret() {
        let staff_auth = StaffAuth {
            password_pepper: Some("canary-pepper-77d0".to_owned()),
            totp_encryption_key: Some("canary-key-31bb".to_owned()),
            trusted_proxies: vec!["10.0.0.0/8".to_owned()],
            ..StaffAuth::default()
        };
        let rendered = format!("{staff_auth:?}");
        assert!(
            !rendered.contains("canary-pepper-77d0"),
            "StaffAuth Debug leaked staff_auth.password_pepper"
        );
        assert!(
            !rendered.contains("canary-key-31bb"),
            "StaffAuth Debug leaked staff_auth.totp_encryption_key"
        );
        assert!(rendered.contains("[redacted]"));
        assert!(
            rendered.contains("10.0.0.0/8"),
            "the allow-list is configuration, not a secret, and stays visible"
        );
    }

    /// The two secrets of a `staff_auth` block, for the in-memory tests.
    fn fixture_staff_auth() -> StaffAuth {
        StaffAuth {
            password_pepper: Some("fixture-pepper".to_owned()),
            totp_encryption_key: Some("fixture-key".to_owned()),
            ..StaffAuth::default()
        }
    }

    /// `staff_auth.access_token_ttl_seconds` is refused outside `10..=3600`,
    /// and until the exp44 review nothing in this repository said so.
    ///
    /// # Why a bound needs a test and not only a doc comment
    ///
    /// Both ends are load-bearing, and neither is recoverable from the type.
    ///
    /// **The floor** is what stops the dashboard's re-mint margin collapsing.
    /// `frontends/apps/dashboard/src/server/gate.ts` replaces the `/dash/v1`
    /// token when a fifth of its life is left, so below ten seconds that
    /// margin is under two — and every render on any real network becomes an
    /// authorization-code leg. A credential operation per page view presents
    /// as latency rather than as an error, which is the class of defect a
    /// green suite is worst at catching.
    ///
    /// **The ceiling** is the only thing bounding how long a *signed-out*
    /// session's already-minted JWT stays cryptographically valid.
    /// [ADR-0017](../../../../docs/adr/0017-staff-authentication.md)'s
    /// Consequences records that as a residual and does not close it; this
    /// bound is what says how long "the rest of its TTL" may be, and it sits
    /// far below `vpay_api::op::keys::ROTATION_OVERLAP` so a token always dies
    /// before the key that signed it stops being published.
    ///
    /// Measured before this test existed: `#[garde(range(min = 10, max =
    /// 3600))]` replaced with `#[garde(skip)]`, `cargo nextest run -p
    /// vpay-config` **112 passed, 0 failed** — the branch that added the field
    /// claimed the bound in four places and asserted it in none.
    ///
    /// The accepted values are not decoration: a rule that refused
    /// *everything* would satisfy the two fixtures and be caught only at
    /// somebody's boot.
    #[test]
    fn the_dashboard_token_ttl_is_refused_outside_its_bounds() {
        for fixture in [
            "staff-auth-token-ttl-too-short.yml",
            "staff-auth-token-ttl-too-long.yml",
        ] {
            let error = load_fixture(fixture).map(|_| ()).expect_err(&format!(
                "{fixture} carries an access_token_ttl_seconds outside 10..=3600 and must be refused"
            ));
            let ConfigError::Validation(report) = &error else {
                panic!("{fixture} must fail garde's structural pass, not with {error:?}");
            };
            assert!(
                report.contains("access_token_ttl_seconds"),
                "the refusal has to name the field an operator must edit: {report}"
            );
        }

        // Both bounds are inclusive, and 900 is what a deployment that writes
        // nothing gets.
        for accepted in [10_u32, StaffAuth::DEFAULT_ACCESS_TOKEN_TTL_SECONDS, 3600] {
            let staff_auth = StaffAuth {
                access_token_ttl_seconds: accepted,
                ..StaffAuth::default()
            };
            assert!(
                staff_auth.validate().is_ok(),
                "{accepted} is inside the bound and must load"
            );
        }
        // Zero is the value a `#[derive(Default)]` would hand this field, and
        // it is refused — which is why `StaffAuth`'s `Default` is written out.
        for refused in [0_u32, 9, 3601, u32::MAX] {
            let staff_auth = StaffAuth {
                access_token_ttl_seconds: refused,
                ..StaffAuth::default()
            };
            assert!(
                staff_auth.validate().is_err(),
                "{refused} is outside the bound and must be refused"
            );
        }
        assert_eq!(
            StaffAuth::default().access_token_ttl_seconds,
            StaffAuth::DEFAULT_ACCESS_TOKEN_TTL_SECONDS,
            "a derived `Default` would make this zero, which the bound refuses"
        );
    }

    /// A block written without a TTL gets the shipping one, which is what "not
    /// writing the key is exactly what shipped" means: asserted through the
    /// **serde** default of a loaded file, not only the `Default` impl beside
    /// it.
    #[test]
    fn a_staff_auth_block_that_writes_no_ttl_gets_the_shipping_token_ttl() {
        let config = load_fixture("auth-methods-human-login-served.yml")
            .expect("a human_login deployment loads");
        let staff_auth = config.staff_auth.expect("the fixture writes staff_auth");
        assert_eq!(
            staff_auth.access_token_ttl_seconds,
            StaffAuth::DEFAULT_ACCESS_TOKEN_TTL_SECONDS
        );
    }

    #[test]
    fn a_dashboard_client_with_no_redirect_uris_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-dashboard-missing-redirect-uris.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("an empty redirect_uris must be rejected, even outside livemode");
        assert_eq!(
            err,
            ConfigError::DashboardMissingRedirectUri("vpay-dashboard".to_owned())
        );
    }

    /// A dashboard client bound to a tenant nothing registers must not boot.
    ///
    /// The decisive part is that the failure has no *runtime* symptom to
    /// find later: `/dash/v1` would filter every query by a `merchant_id` no
    /// row carries, so the payments list is empty and the detail read is a
    /// 404 — indistinguishable from a merchant who has taken no payments,
    /// which is precisely the state the list page is designed to render
    /// calmly. Deleting `validate_dashboard_client_binding`'s call makes this test
    /// fail and makes that deployment bootable.
    #[test]
    fn a_dashboard_client_bound_to_an_unregistered_merchant_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-dashboard-unknown-merchant.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a dashboard client naming an unregistered tenant must be rejected");
        assert_eq!(
            err,
            ConfigError::DashboardUnknownMerchant {
                merchant_id: "typo-tenant".to_owned(),
            }
        );
    }

    /// A merchant registration must not be able to name the dashboard
    /// client's own id as an audience it may request.
    ///
    /// This is the boot half of a two-part boundary and the cheaper half to
    /// read. `handle_client_credentials` mints a token for any *requested*
    /// audience `allowed_audiences` permits, so this one YAML line hands a
    /// merchant credential a token whose `aud` the `/dash/v1` resource
    /// validator accepts. Deleting the
    /// `validate_no_merchant_claims_the_dashboard_client` call makes this
    /// test fail and makes that registration loadable.
    ///
    /// **The fixture changed on 2026-09-07 and the change is the point.**
    /// The forbidden value used to be the constant `vpay:dash/v1`, checked
    /// per registration; ADR-0017 made it the dashboard client's own
    /// `client_id`, so the fixture now has to carry a `dashboard_client` for
    /// the rule to have anything to compare against — and the check had to
    /// move to whole-document scope to see both halves.
    #[test]
    fn a_merchant_client_that_lists_the_dashboard_client_id_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-merchant-claims-dashboard-audience.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a merchant listing the dashboard client id must be rejected");
        assert_eq!(
            err,
            ConfigError::MerchantClaimsDashboardAudience {
                client_id: "acme".to_owned(),
                audience: "vpay-dashboard".to_owned(),
            }
        );
    }

    /// A merchant may not claim the dashboard client's id **whatever it is**
    /// — the rule compares against the document, not against a constant.
    ///
    /// This is the assertion that would have been impossible before ADR-0017
    /// and is the one that matters now: a deployment that renames its
    /// dashboard client is still protected, because there is no constant left
    /// to fall out of step with the registration.
    #[test]
    fn the_dashboard_audience_rule_follows_the_registered_client_id() {
        let dashboard = |client_id: &str| DashboardClient {
            client_id: client_id.to_owned(),
            merchant_id: "merchant-one".to_owned(),
            scope: "dashboard:read".to_owned(),
            redirect_uris: vec!["http://localhost:3000/cb".to_owned()],
            client_secret: None,
        };
        let mut config = valid_config();
        let merchant = config
            .merchant_clients
            .first_mut()
            .expect("valid_config registers one merchant");
        merchant.merchant_id = "merchant-one".to_owned();
        merchant
            .allowed_audiences
            .push("renamed-dashboard".to_owned());
        let merchant_client_id = merchant.client_id.clone();
        config.dashboard_client = Some(dashboard("renamed-dashboard"));
        config.staff_auth = Some(fixture_staff_auth());
        assert_eq!(
            config.validate_all(&RawSecrets::identity(&config)),
            Err(ConfigError::MerchantClaimsDashboardAudience {
                client_id: merchant_client_id,
                audience: "renamed-dashboard".to_owned(),
            }),
            "the forbidden value is whatever the document registers, not a constant"
        );

        // The same merchant, against a dashboard registered under a different
        // id: legal, because `renamed-dashboard` is then nobody's audience.
        config.dashboard_client = Some(dashboard("some-other-dashboard"));
        assert!(
            config.validate_all(&RawSecrets::identity(&config)).is_ok(),
            "an audience no registered client owns is not the dashboard's"
        );
    }

    #[test]
    fn a_livemode_dashboard_redirect_uri_that_is_not_https_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-dashboard-livemode-insecure-redirect.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("an http:// redirect_uri under livemode must be rejected");
        assert_eq!(
            err,
            ConfigError::InsecureHost("http://dashboard.vpay.example/callback".to_owned())
        );
    }

    #[test]
    fn a_dashboard_client_secret_is_also_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-dashboard-client-secret-present.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a dashboard client_secret must be rejected too — it is a public client");
        assert_eq!(
            err,
            ConfigError::ClientSecretPresent("vpay-dashboard".to_owned())
        );
    }

    /// `human_login` is served when it is permitted and both blocks are
    /// present, and by nothing less, whether the list was written or defaulted.
    #[test]
    fn human_login_is_served_exactly_when_permitted_and_both_blocks_are_present() {
        for (fixture, explicit) in [
            ("auth-methods-human-login-served.yml", true),
            ("auth-methods-human-login-served-by-default.yml", false),
            ("auth-methods-human-login-served-with-console.yml", false),
        ] {
            let config = load_fixture(fixture).unwrap_or_else(|e| panic!("{fixture}: {e}"));
            let methods = config.auth_methods().expect("resolves");
            assert_eq!(methods.is_explicit(), explicit, "{fixture}");
            assert!(methods.human_login_served(), "{fixture}");
            assert!(
                methods.served().any(|m| m == crate::AuthMethod::HumanLogin),
                "{fixture}"
            );
        }

        // Permitted and absent: the default, with neither block. Loads, and is
        // not served.
        let config = load_fixture("auth-methods-default-cose-keys-only.yml").expect("loads");
        let methods = config.auth_methods().expect("resolves");
        assert!(methods.permits(crate::AuthMethod::HumanLogin));
        assert!(!methods.human_login_served());

        // And a list that does not name it never serves it, blocks or not: the
        // fixtures that put blocks beside such a list are refused above.
        let config = load_fixture("auth-methods-keypair-only.yml").expect("loads");
        assert!(
            !config
                .auth_methods()
                .expect("resolves")
                .human_login_served()
        );
    }

    /// `dashboard` and `dashboard_client` are two ways to the one `/dash/v1`
    /// tenant; naming two tenants is refused, naming the same one loads.
    #[test]
    fn the_console_and_the_sign_in_must_name_one_tenant() {
        assert_eq!(
            load_fixture("dashboard-tenant-mismatch.yml").err(),
            Some(ConfigError::DashboardTenantMismatch {
                dashboard: "beta-tenant".to_owned(),
                client: "acme-cameroon-tenant".to_owned(),
            })
        );
        load_fixture("auth-methods-human-login-served-with-console.yml")
            .expect("one tenant, named twice, loads");
    }

    /// The pepper and the TOTP key are required whenever the block is written,
    /// in a sandbox too, and the refusal names the field and never a value.
    #[test]
    fn a_staff_auth_block_without_both_secrets_is_refused_in_every_deployment() {
        assert_eq!(
            load_fixture("staff-auth-secret-missing.yml").err(),
            Some(ConfigError::StaffAuthSecretMissing {
                field: "totp_encryption_key".to_owned()
            })
        );
    }

    /// In livemode both secrets must be `${VAR}` references, not literals, the
    /// rule every other secret in this document obeys.
    #[test]
    fn a_livemode_staff_auth_secret_must_be_a_placeholder() {
        let mut config = valid_config();
        config.deployment.livemode = true;
        let mut staff_auth = fixture_staff_auth();
        staff_auth.totp_encryption_key = Some("${KEY}".to_owned());
        let mut raw = RawSecrets::identity(&config);
        config.staff_auth = Some(staff_auth);
        raw.staff_auth
            .insert("password_pepper".to_owned(), "a-literal".to_owned());
        raw.staff_auth
            .insert("totp_encryption_key".to_owned(), "${KEY}".to_owned());
        // Only the secret rule is under test: `validate_staff_auth` directly.
        let staff_auth = config.staff_auth.as_ref().expect("set above");
        assert_eq!(
            validate_staff_auth(staff_auth, true, &raw),
            Err(ConfigError::LiteralSecret(
                "staff_auth.password_pepper".to_owned()
            ))
        );
        raw.staff_auth
            .insert("password_pepper".to_owned(), "${PEPPER}".to_owned());
        assert_eq!(validate_staff_auth(staff_auth, true, &raw), Ok(()));
    }

    /// The same rule, asked **through the loader**: the pre-substitution text
    /// the rule needs is something `Config::load_with_env` supplies, and the
    /// test above injects it by hand, so it cannot notice the loader stop doing
    /// so (which is exactly how a livemode deployment became unbootable for rail
    /// credentials once; `livemode-resolved-secret.yml`'s header).
    ///
    /// Both halves, or neither proves anything: a livemode file written with
    /// `${VAR}` placeholders that resolve **loads** and carries the resolved
    /// values, and the same file with a literal pepper is `LiteralSecret` naming
    /// the pepper.
    #[test]
    fn a_livemode_staff_auth_written_as_placeholders_loads_and_carries_the_resolved_values() {
        let env = example_env(
            [
                ("STAFF_PASSWORD_PEPPER", "resolved-pepper-value"),
                (
                    "STAFF_TOTP_ENCRYPTION_KEY",
                    "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                ),
            ]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
        );
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/staff-auth-livemode-resolved-secret.yml");
        let config = Config::load_with_env(Some(&path), "does-not-exist", &env)
            .expect("a livemode staff_auth whose ${VAR}s all resolve must load");

        let staff_auth = config.staff_auth.as_ref().expect("the fixture writes it");
        assert_eq!(
            staff_auth.both(),
            Some((
                "resolved-pepper-value",
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
            )),
            "the loaded config carries the RESOLVED values; the raw text is only what the \
             literal-secret rule is asked about"
        );
    }

    /// See the test above: the refusal half of the pair.
    #[test]
    fn a_livemode_staff_auth_pepper_written_as_a_literal_is_rejected_by_the_loader() {
        let env = example_env(
            [(
                "STAFF_TOTP_ENCRYPTION_KEY",
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            )]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
        );
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/staff-auth-livemode-literal-secret.yml");
        assert_eq!(
            Config::load_with_env(Some(&path), "does-not-exist", &env).err(),
            Some(ConfigError::LiteralSecret(
                "staff_auth.password_pepper".to_owned()
            ))
        );
    }

    /// The shapes `validate_checkout_base_url` accepts and refuses, as a
    /// table over the function itself — the fixtures above prove one of these
    /// arrives through a YAML document; this proves the rest of the rule.
    ///
    /// The two rows worth reading twice: a **path prefix is accepted**,
    /// because whether production serves the checkout app on its own host or
    /// under a path on the API host is a decision the plan reserves for the
    /// maintainer and refusing one of them here would take it; and
    /// `http://localhost:3001` is accepted in sandbox, because that is where
    /// a developer's checkout app actually runs.
    #[test]
    fn a_checkout_base_url_may_carry_a_path_and_must_not_carry_a_query() {
        for accepted in [
            "https://checkout.example",
            "https://checkout.example/",
            // The other production topology the plan leaves open.
            "https://api.vpay.example/checkout",
            "https://checkout.example:8443",
            "HTTPS://Checkout.Example",
        ] {
            validate_checkout_base_url(accepted, true)
                .unwrap_or_else(|e| panic!("{accepted} must be accepted in livemode: {e}"));
        }
        // Sandbox: a developer's own machine.
        validate_checkout_base_url("http://localhost:3001", false)
            .expect("a developer's checkout app is plain HTTP");

        let refusals: [(&str, &str); 6] = [
            ("not-a-url", "it is not a URL"),
            ("ftp://checkout.example", "its scheme must be http or https"),
            // The scheme is checked before the host, so a `file:` URL is
            // reported as the scheme problem it is rather than as a missing
            // host — which is what an operator has to fix.
            ("file:///srv/checkout", "its scheme must be http or https"),
            (
                "https://user:pass@checkout.example",
                "it carries embedded credentials",
            ),
            (
                "https://checkout.example?tenant=acme",
                "it must carry no query string",
            ),
            (
                "https://checkout.example#frag",
                "it must carry no fragment; vpay puts the session credential there",
            ),
        ];
        for (raw, reason) in refusals {
            assert_eq!(
                validate_checkout_base_url(raw, false),
                Err(ConfigError::MalformedCheckoutBaseUrl {
                    url: raw.to_owned(),
                    reason,
                }),
                "{raw}"
            );
        }

        // The livemode rule is its own variant, not a `reason`, because the
        // fix is different: terminate TLS, or correct `livemode`.
        assert_eq!(
            validate_checkout_base_url("http://checkout.example", true),
            Err(ConfigError::InsecureCheckoutBaseUrl {
                url: "http://checkout.example".to_owned(),
            })
        );
    }

    /// The proof that both validators' "it names no host" branch is
    /// unreachable: `url::Url::parse` refuses every hostless `http(s)`
    /// spelling before either function can look at the parse.
    ///
    /// This is a **tripwire on a dependency**, not a test of vpay's own
    /// logic. If a future `url` release started accepting `http://` with an
    /// empty host, that branch would become live — and this test is what
    /// says so, instead of the branch quietly becoming the only thing
    /// standing between a config file and a payer link with no host in it.
    #[test]
    fn a_hostless_http_url_never_reaches_the_host_branch() {
        for raw in ["http://", "https://", "http://?x=1", "https://#f"] {
            assert!(
                url::Url::parse(raw).is_err(),
                "{raw} parsed; the `it names no host` branch is now reachable and its message                  is what an operator would see"
            );
        }
        // And a scheme that *can* have no host never gets that far, because
        // the scheme check runs first.
        assert_eq!(
            validate_checkout_base_url("file:///srv", false),
            Err(ConfigError::MalformedCheckoutBaseUrl {
                url: "file:///srv".to_owned(),
                reason: "its scheme must be http or https",
            })
        );
    }

    /// `checkout.rail_icons`: bounded absolute URLs under plain-code keys,
    /// `https` under livemode.
    #[test]
    fn rail_icons_are_bounded_absolute_urls_under_code_keys() {
        let one = |key: &str, url: &str| {
            let mut m = BTreeMap::new();
            m.insert(key.to_owned(), url.to_owned());
            m
        };
        validate_rail_icons(&one("mtn_wallet", "https://cdn.example/m.png"), true)
            .expect("an https icon under a method type is fine");
        validate_rail_icons(&one("mtn_momo", "http://localhost:9/m.png"), false)
            .expect("http is for development only");
        validate_rail_icons(&BTreeMap::new(), true).expect("none is the default");
        for (key, url, reason) in [
            (
                "MTN",
                "https://cdn.example/m.png",
                "the key must be a rail code or method type: lowercase letters, digits and `_`",
            ),
            ("mtn_momo", "/m.png", "the URL must be absolute"),
            (
                "mtn_momo",
                "https://user:pw@cdn.example/m.png",
                "the URL must carry no credentials",
            ),
            (
                "mtn_momo",
                "ftp://cdn.example/m.png",
                "the URL's scheme must be https",
            ),
            (
                "mtn_momo",
                "http://cdn.example/m.png",
                "the URL must be https under livemode",
            ),
        ] {
            assert_eq!(
                validate_rail_icons(&one(key, url), true),
                Err(ConfigError::MalformedRailIcon {
                    key: key.to_owned(),
                    reason,
                }),
                "{key} {url}"
            );
        }
    }

    /// The shapes `merchant_clients[].invoices` admits and refuses (issue
    /// #91, D2) — **and the list `vpay-api`'s own half of this seam reads**.
    ///
    /// The accepted set is deliberately wider than
    /// `validate_checkout_base_url`'s in exactly one respect, and the last two
    /// entries are it: a query string and a fragment are legal here because
    /// vpay appends nothing to these values. `every_invoice_url_shape_the_config_admits_is_admitted_by_the_request_path`
    /// in `vpay_api::v1::checkout_sessions` feeds the same four through
    /// `checked_forward_url`, which is what stops the two rule sets — one per
    /// crate, because `vpay-config` depends on no other vpay crate — from
    /// drifting into a configured URL admitted by rules a passed one is not.
    #[test]
    fn an_invoice_url_is_bounded_http_s_and_may_carry_a_query_or_a_fragment() {
        let with_urls = |success: Option<&str>, cancel: Option<&str>| {
            let mut client = valid_config().merchant_clients.remove(0);
            client.invoices = crate::oauth::InvoiceDefaults {
                success_url: success.map(str::to_owned),
                cancel_url: cancel.map(str::to_owned),
            };
            client
        };

        for raw in [
            "https://shop.example/thanks",
            "http://localhost:3000/thanks",
            "https://shop.example/thanks?order=1234",
            "https://shop.example/thanks#receipt",
        ] {
            assert_eq!(
                validate_invoice_urls(&with_urls(Some(raw), Some(raw)), false),
                Ok(()),
                "{raw} is a destination a payer may be sent to"
            );
        }

        // Absent is legal on both halves, and on either alone: a merchant may
        // configure one and pass the other, and there is nothing incoherent
        // about that. Boot refuses a *malformed* value, never a missing one.
        assert_eq!(validate_invoice_urls(&with_urls(None, None), true), Ok(()));
        assert_eq!(
            validate_invoice_urls(&with_urls(Some("https://s.example/ok"), None), true),
            Ok(())
        );

        // Blank is refused rather than treated as absent: it is what a YAML
        // quoting mistake produces, and an operator who wrote the key meant
        // to write a URL.
        assert!(matches!(
            validate_invoice_urls(&with_urls(Some("   "), None), false),
            Err(ConfigError::MalformedInvoiceUrl {
                param: "success_url",
                ..
            })
        ));
        assert!(matches!(
            validate_invoice_urls(&with_urls(None, Some("javascript:alert(1)")), false),
            Err(ConfigError::MalformedInvoiceUrl {
                param: "cancel_url",
                reason: "its scheme must be http or https",
                ..
            })
        ));
        assert!(matches!(
            validate_invoice_urls(
                &with_urls(Some("https://user:pw@shop.example/ok"), None),
                false
            ),
            Err(ConfigError::MalformedInvoiceUrl {
                reason: "it carries embedded credentials",
                ..
            })
        ));

        // The livemode rule is its own variant, not a `reason`, for
        // `InsecureCheckoutOrigin`'s reason: the fix is different.
        assert_eq!(
            validate_invoice_urls(&with_urls(None, Some("http://shop.example/cancel")), true),
            Err(ConfigError::InsecureInvoiceUrl {
                client_id: valid_config().merchant_clients.remove(0).client_id,
                param: "cancel_url",
                url: "http://shop.example/cancel".to_owned(),
            })
        );
    }

    /// What is and is not an origin.
    ///
    /// The trailing-slash row is the one that would otherwise slip through:
    /// `url::Url::parse` normalises `https://shop.example` to a `path()` of
    /// `/`, so a validator that asked the *parse* "is there a path?" would
    /// answer yes for the one spelling that is correct — and would then have
    /// to accept `https://shop.example/checkout` too. The check is against
    /// the raw text for exactly that reason.
    #[test]
    fn a_checkout_origin_is_scheme_host_and_port_and_nothing_else() {
        let accepted = ["https://shop.example", "https://shop.example:8443"];
        let merchant = |origins: &[&str]| {
            let mut client = valid_config().merchant_clients.remove(0);
            client.checkout_origins = origins.iter().map(|o| (*o).to_owned()).collect();
            client
        };

        validate_checkout_origins(&merchant(&accepted), true)
            .expect("https origins with an optional port are what a CSP source is");
        // http is the merchant's development host, and only outside livemode.
        validate_checkout_origins(&merchant(&["http://localhost:3000"]), false)
            .expect("a merchant's own dev server");
        assert_eq!(
            validate_checkout_origins(&merchant(&["http://localhost:3000"]), true),
            Err(ConfigError::InsecureCheckoutOrigin {
                client_id: "acme-cameroon".to_owned(),
                origin: "http://localhost:3000".to_owned(),
            })
        );

        let path_reason =
            "an origin is scheme://host[:port] with no path, not even a trailing slash";
        let refusals: [(&str, &str); 7] = [
            // The trailing slash: the row this test exists for.
            ("https://shop.example/", path_reason),
            ("https://shop.example/checkout", path_reason),
            // The query is checked before the path, so this reports the
            // query. Either answer is true; the rule is that it reports
            // exactly one and always the same one.
            (
                "https://shop.example/?x=1",
                "an origin carries no query string",
            ),
            ("shop.example", "it is not a URL"),
            ("ftp://shop.example", "its scheme must be http or https"),
            ("file:///srv", "its scheme must be http or https"),
            (
                "https://user:pass@shop.example",
                "an origin carries no credentials",
            ),
        ];
        for (raw, reason) in refusals {
            assert_eq!(
                validate_checkout_origins(&merchant(&[raw]), false),
                Err(ConfigError::MalformedCheckoutOrigin {
                    client_id: "acme-cameroon".to_owned(),
                    origin: raw.to_owned(),
                    reason,
                }),
                "{raw}"
            );
        }

        // The fail-closed default: no origins at all is a complete answer,
        // and it is what every registration without embedded checkout has.
        validate_checkout_origins(&merchant(&[]), true).expect("an empty list is valid");
    }

    /// An origin a human would call correct, spelled a way the *browser* does
    /// not — the case that fails silently.
    ///
    /// All three of these parse, name a host, carry no path, no query, no
    /// fragment and no credentials, and are `https`. Every rule above them
    /// passes. And the checkout app drops all three, because it filters its
    /// `frame-ancestors` list by comparing each entry against `URL.origin`
    /// (`frontends/apps/checkout/src/lib/origins.ts`) — the browser's
    /// canonical, ASCII, default-port-elided form. The merchant gets
    /// `frame-ancestors 'none'` and no diagnostic anywhere.
    ///
    /// The refusal names what to write instead, because "it is not
    /// canonical" is not something an operator can act on and
    /// `https://xn--shp-tna.example` is.
    #[test]
    fn a_checkout_origin_must_be_spelled_the_way_a_browser_spells_it() {
        let merchant = |origin: &str| {
            let mut client = valid_config().merchant_clients.remove(0);
            client.checkout_origins = vec![origin.to_owned()];
            client
        };

        let refusals = [
            // An upper-case host: legal DNS, and not what `URL.origin` says.
            ("https://Shop.example", "https://shop.example"),
            // The default port, written out.
            ("https://shop.example:443", "https://shop.example"),
            // A unicode host, which a browser compares IDNA-encoded.
            ("https://shöp.example", "https://xn--shp-tna.example"),
        ];
        for (raw, canonical) in refusals {
            assert_eq!(
                validate_checkout_origins(&merchant(raw), false),
                Err(ConfigError::NonCanonicalCheckoutOrigin {
                    client_id: "acme-cameroon".to_owned(),
                    origin: raw.to_owned(),
                    canonical: canonical.to_owned(),
                }),
                "{raw}"
            );
        }

        // The canonical spellings of the same three are accepted, so this
        // test cannot pass by refusing everything.
        for accepted in [
            "https://shop.example",
            "https://xn--shp-tna.example",
            "https://shop.example:8443",
        ] {
            validate_checkout_origins(&merchant(accepted), false)
                .unwrap_or_else(|error| panic!("{accepted} must be accepted: {error}"));
        }
    }

    /// `display_name` is what a payer is told they are paying, and its two
    /// rules are about a heading on a phone.
    ///
    /// Absent is legal and is the default — the browser reads fall back to
    /// the merchant id — so the accepted half of this test includes `None`,
    /// which is the shape most registrations have.
    #[test]
    fn a_display_name_is_present_and_non_blank_or_absent() {
        let merchant = |display_name: Option<&str>| {
            let mut client = valid_config().merchant_clients.remove(0);
            client.display_name = display_name.map(ToOwned::to_owned);
            client
        };

        validate_display_name(&merchant(None)).expect("absent is the default and is legal");
        validate_display_name(&merchant(Some("Boutique Kribi — Épicerie")))
            .expect("a merchant's own name, in their own script");
        validate_display_name(&merchant(Some(&"a".repeat(DISPLAY_NAME_MAX_CHARS))))
            .expect("exactly the bound is inside it");

        // Characters, not bytes: 80 accented characters are 80 characters.
        validate_display_name(&merchant(Some(&"é".repeat(DISPLAY_NAME_MAX_CHARS))))
            .expect("the bound counts characters, not bytes");

        for (raw, reason) in [
            (
                "",
                "it must not be blank; omit the key entirely to fall back to the merchant id",
            ),
            (
                "   ",
                "it must not be blank; omit the key entirely to fall back to the merchant id",
            ),
        ] {
            assert_eq!(
                validate_display_name(&merchant(Some(raw))),
                Err(ConfigError::MalformedDisplayName {
                    client_id: "acme-cameroon".to_owned(),
                    display_name: raw.to_owned(),
                    reason,
                }),
                "{raw:?}"
            );
        }

        let too_long = "a".repeat(DISPLAY_NAME_MAX_CHARS + 1);
        assert_eq!(
            validate_display_name(&merchant(Some(&too_long))),
            Err(ConfigError::MalformedDisplayName {
                client_id: "acme-cameroon".to_owned(),
                display_name: too_long,
                reason: "it must be at most 80 characters; it is painted into a heading on a \
                         phone-sized page",
            })
        );
    }

    /// A registration that lists the same origin twice is the same defect and
    /// the same refusal as two merchants sharing one.
    ///
    /// Written in memory rather than as a fixture for
    /// `one_merchant_listing_a_publishable_key_twice_is_rejected`'s reason: a
    /// repeated list item reads as a copy/paste slip in a file and as a
    /// deliberate case here.
    #[test]
    fn one_merchant_listing_a_checkout_origin_twice_is_rejected() {
        let mut config = valid_config();
        config.checkout.public_base_url = Some("https://checkout.example".to_owned());
        config
            .merchant_clients
            .first_mut()
            .expect("the fixture registers one merchant")
            .checkout_origins = vec![
            "https://shop.example".to_owned(),
            "https://shop.example".to_owned(),
        ];

        let error = config
            .validate_all(&RawSecrets::default())
            .expect_err("one registration listing an origin twice must be rejected");
        assert_eq!(
            error,
            ConfigError::DuplicateCheckoutOrigin {
                origin: "https://shop.example".to_owned(),
                first: "acme-cameroon".to_owned(),
                second: "acme-cameroon".to_owned(),
            }
        );
    }

    /// The two shapes a deployment without embedded checkout has, both legal:
    /// no `checkout:` block at all, and a base URL with no origins anywhere.
    ///
    /// The second is the *hosted-only* deployment — the common one — and it
    /// must boot. Only the reverse pairing (origins with no base URL) is
    /// refused, and `every_checkout_rule_refuses_its_own_fixture` covers it.
    #[test]
    fn a_deployment_may_serve_no_checkout_at_all_or_hosted_checkout_with_no_origins() {
        let mut config = valid_config();
        assert_eq!(
            config.checkout.public_base_url, None,
            "an absent `checkout:` block is the default, not an error"
        );
        config
            .validate_all(&RawSecrets::default())
            .expect("a deployment that serves no checkout page is valid");

        config.checkout.public_base_url = Some("https://checkout.example".to_owned());
        config
            .validate_all(&RawSecrets::default())
            .expect("hosted checkout with no embedding configured anywhere is valid");
    }

    /// ADR-0022, and the gap this test closes: `Deployment::enabled_surfaces`
    /// has its own unit tests in `lib.rs`, but nothing pinned that
    /// [`Config::validate_all`] actually **calls** it — deleting the
    /// `self.deployment.enabled_surfaces()?;` line left the whole Rust suite
    /// green (measured in review, 2026-09-16, 490/490 in `vpay-config` and
    /// `vpay-api`). Without this test the "exit 78 at boot" claim rests on a
    /// line no test reads.
    ///
    /// Both refusable shapes go through the real entry point, and both assert
    /// the exit code an operator's supervisor actually sees.
    #[test]
    fn validate_all_refuses_an_empty_or_unknown_deployment_surfaces() {
        let mut config = valid_config();

        config.deployment.surfaces = Some(Vec::new());
        let error = config
            .validate_all(&RawSecrets::default())
            .expect_err("validate_all must refuse an empty deployment.surfaces");
        assert_eq!(error, ConfigError::NoSurfacesConfigured);
        assert_eq!(
            vpay_core::Classify::category(&error).exit_code(),
            78,
            "a misconfigured deployment must exit 78 (\"fix the deploy\")"
        );

        config.deployment.surfaces = Some(vec!["businesss".to_owned()]);
        let error = config
            .validate_all(&RawSecrets::default())
            .expect_err("validate_all must refuse an unknown deployment.surfaces value");
        assert_eq!(error, ConfigError::UnknownSurface("businesss".to_owned()));
        assert_eq!(vpay_core::Classify::category(&error).exit_code(), 78);

        // ...and the two legal shapes still validate, so the rule above is a
        // rule and not a blanket refusal.
        config.deployment.surfaces = None;
        config
            .validate_all(&RawSecrets::default())
            .expect("an absent deployment.surfaces is what every pre-ADR-0022 config has");
        config.deployment.surfaces = Some(vec!["management".to_owned()]);
        config.validate_all(&RawSecrets::default()).expect(
            "a management-only process still registers merchant_clients, so the \
             dashboard-binding rule is unaffected by the surface split",
        );
    }

    // --- publishable keys (Step 5c D1) ---

    /// One key, two tenants. Every other rule passes, so this fires on the
    /// collision rather than on whichever check runs first.
    ///
    /// Decisive: deleting the uniqueness walk from `validate_all` makes this
    /// config boot, and `merchant_id_for_publishable_key` then answers with
    /// whichever merchant `BTreeMap::insert` saw last.
    #[test]
    fn two_merchant_clients_sharing_a_publishable_key_are_rejected() {
        let err = load_fixture("publishable-key-duplicate.yml")
            .expect_err("one publishable key naming two tenants must be rejected");
        assert_eq!(
            err,
            ConfigError::DuplicatePublishableKey {
                key: "pk_test_sharedbetweentwotenants".to_owned(),
                first: "acme-cameroon".to_owned(),
                second: "beta-douala".to_owned(),
            }
        );
    }

    /// A registration that lists the same key twice is the same defect and
    /// the same refusal — it is one merchant, but it is also a file whose
    /// author believes something that is not true about it.
    ///
    /// Written in memory rather than as a fixture because the shape under
    /// test is a repeated list item, which reads as a copy/paste slip in a
    /// file and as a deliberate case here.
    #[test]
    fn one_merchant_listing_a_publishable_key_twice_is_rejected() {
        let mut config = valid_config();
        config
            .merchant_clients
            .first_mut()
            .expect("the fixture registers one merchant")
            .publishable_keys = vec![
            "pk_test_listedtwicebyoneclient".to_owned(),
            "pk_test_listedtwicebyoneclient".to_owned(),
        ];

        let err = config
            .validate_all(&RawSecrets::default())
            .expect_err("a key listed twice must be rejected");
        assert_eq!(
            err,
            ConfigError::DuplicatePublishableKey {
                key: "pk_test_listedtwicebyoneclient".to_owned(),
                first: "acme-cameroon".to_owned(),
                second: "acme-cameroon".to_owned(),
            }
        );
    }

    /// The fixture's key is a truncated paste. The table below then walks
    /// every *other* way the shape can be wrong against the same rule, in
    /// memory, because one file per near-miss would be twelve files saying
    /// the same thing.
    #[test]
    fn a_malformed_publishable_key_is_rejected() {
        let err = load_fixture("publishable-key-malformed.yml")
            .expect_err("a publishable key with a nine-character body must be rejected");
        assert_eq!(
            err,
            ConfigError::MalformedPublishableKey {
                client_id: "acme-cameroon".to_owned(),
                key: "pk_test_short".to_owned(),
            }
        );
    }

    /// Every near-miss an operator actually produces, and the two values at
    /// the length bound that must be *accepted*.
    ///
    /// The bounds are written as literals rather than derived from
    /// `PUBLISHABLE_KEY_BODY_CHARS`, so widening the constant is a deliberate
    /// change to this test too.
    #[test]
    fn the_publishable_key_shape_admits_exactly_what_it_documents() {
        let sixteen = "a".repeat(16);
        let sixty_four = "b".repeat(64);
        for accepted in [
            format!("pk_test_{sixteen}"),
            format!("pk_test_{sixty_four}"),
        ] {
            let mut config = valid_config();
            config
                .merchant_clients
                .first_mut()
                .expect("one merchant")
                .publishable_keys = vec![accepted.clone()];
            config
                .validate_all(&RawSecrets::default())
                .unwrap_or_else(|e| panic!("{accepted} is inside the documented shape: {e}"));
        }

        for refused in [
            // A body one character short of the floor, and one past the
            // ceiling: the two inputs an off-by-one would let through.
            format!("pk_test_{}", "a".repeat(15)),
            format!("pk_test_{}", "b".repeat(65)),
            // No prefix at all, and the two prefixes a merchant confuses it
            // with — a secret key's, and Stripe's older restricted-key form.
            sixteen.clone(),
            format!("sk_test_{sixteen}"),
            format!("rk_test_{sixteen}"),
            // A transposed prefix, which is what a hand-typed key looks like.
            format!("pk_tset_{sixteen}"),
            // Uppercase prefix: the prefix is matched literally, and a key
            // that differed from the one on the merchant's page by case would
            // resolve to no tenant at request time anyway.
            format!("PK_TEST_{sixteen}"),
            // Characters outside `[A-Za-z0-9]` — the ones a base64 or a
            // hyphenated UUID would bring, and which would then have to
            // survive a query string unchanged.
            format!("pk_test_{}-{}", "a".repeat(8), "b".repeat(8)),
            format!("pk_test_{}+{}", "a".repeat(8), "b".repeat(8)),
            format!("pk_test_{}/{}", "a".repeat(8), "b".repeat(8)),
            // Empty, which is what a `publishable_keys: [""]` list item is.
            String::new(),
        ] {
            let mut config = valid_config();
            config
                .merchant_clients
                .first_mut()
                .expect("one merchant")
                .publishable_keys = vec![refused.clone()];
            let err = config
                .validate_all(&RawSecrets::default())
                .expect_err(&format!("{refused} is not a publishable key"));
            assert_eq!(
                err,
                ConfigError::MalformedPublishableKey {
                    client_id: "acme-cameroon".to_owned(),
                    key: refused.clone(),
                },
                "{refused}"
            );
        }
    }

    /// A `pk_live_` key under `livemode: false` — a merchant pasting what
    /// they believe is a production credential into a sandbox page, or the
    /// reverse, which is the one that takes real money.
    #[test]
    fn a_publishable_key_whose_marker_contradicts_livemode_is_rejected() {
        let err = load_fixture("publishable-key-livemode-mismatch.yml")
            .expect_err("a pk_live_ key under livemode: false must be rejected");
        assert_eq!(
            err,
            ConfigError::PublishableKeyLivemodeMismatch {
                key: "pk_live_wronglabelforasandbox".to_owned(),
                client_id: "acme-cameroon".to_owned(),
                livemode: false,
            }
        );
    }

    /// The other direction, which the fixture above cannot express: a
    /// `pk_test_` key served by a **livemode** deployment. Built in memory
    /// because a livemode fixture would have to satisfy every other livemode
    /// rule (https hosts, `${VAR}` secrets) to reach this one, and would then
    /// be a fixture about those rules.
    #[test]
    fn a_test_publishable_key_is_refused_by_a_livemode_deployment() {
        let mut config = valid_config();
        config.deployment.livemode = true;
        config
            .merchant_clients
            .first_mut()
            .expect("one merchant")
            .publishable_keys = vec!["pk_test_sandboxkeyinproduction".to_owned()];

        let err = config
            .validate_all(&RawSecrets::default())
            .expect_err("a pk_test_ key under livemode: true must be rejected");
        assert_eq!(
            err,
            ConfigError::PublishableKeyLivemodeMismatch {
                key: "pk_test_sandboxkeyinproduction".to_owned(),
                client_id: "acme-cameroon".to_owned(),
                livemode: true,
            }
        );
    }

    /// A merchant with no `publishable_keys:` key at all is a complete,
    /// valid registration — and the one most merchants should have.
    ///
    /// The empty list is the fail-closed default (D1): such a merchant has
    /// no browser surface, and every `/v1/browser` request naming a key this
    /// deployment does not know is the uniform 404. A rule that required one
    /// would make the payer-facing checkout mandatory for every merchant vpay
    /// has.
    #[test]
    fn a_merchant_with_no_publishable_keys_is_valid() {
        // A real file that omits the key entirely, refused for its *own*
        // reason and never for the absent list.
        assert_eq!(
            load_fixture("oauth-duplicate-merchant-id.yml")
                .expect_err("the fixture has its own defect"),
            ConfigError::DuplicateMerchantId("shared-tenant".to_owned())
        );

        let config = valid_config();
        assert!(
            config
                .merchant_clients
                .first()
                .expect("one merchant")
                .publishable_keys
                .is_empty()
        );
        config
            .validate_all(&RawSecrets::default())
            .expect("a merchant with no browser surface is a valid registration");
    }

    /// The other half: a spelled `publishable_keys:` actually reaches the
    /// struct.
    ///
    /// `#[serde(default)]` means a typo in the field name is *also* an empty
    /// list, so "no key was refused" proves nothing on its own — this reads
    /// the value back out of the example file every deployment starts from.
    #[test]
    fn the_example_config_registers_a_publishable_key() {
        let example = Config::load_with_env(
            Some(Path::new(EXAMPLE_BASE)),
            "does-not-exist",
            &example_env(BTreeMap::new()),
        )
        .expect("the example config loads");
        let acme = example
            .merchant_clients
            .iter()
            .find(|client| client.client_id == "acme-cameroon")
            .expect("the example merchant is registered");
        assert_eq!(
            acme.publishable_keys.len(),
            1,
            "config/application.yml's example merchant carries one browser key"
        );
        let key = acme.publishable_keys.first().expect("one key");
        assert!(
            key.starts_with("pk_test_"),
            "the example deployment is livemode: false, so its key must say so: {key}"
        );
    }

    /// The shipped example actually configures checkout, and both halves of
    /// it reach the loaded `Config`.
    ///
    /// The sibling of `the_example_config_registers_a_publishable_key`, and
    /// it exists for the same reason that one does: `checkout:` and
    /// `checkout_origins:` are both `#[serde(default)]`, so a field-name typo
    /// in `config/application.yml` would be silently an absent block and an
    /// empty list — a deployment that boots clean, looks healthy, and answers
    /// `checkout_not_configured` to every session a merchant creates.
    #[test]
    fn the_example_config_configures_checkout() {
        let example = Config::load_with_env(
            Some(Path::new(EXAMPLE_BASE)),
            "does-not-exist",
            &example_env(BTreeMap::new()),
        )
        .expect("the example config loads");

        let base_url = example
            .checkout
            .public_base_url
            .as_deref()
            .expect("config/application.yml sets checkout.public_base_url");
        assert!(
            base_url.starts_with("http://"),
            "the example deployment is livemode: false, so a plain-HTTP dev host is right:              {base_url}"
        );
        // Not the API's own origin: the two are different deployables, and a
        // sample that conflated them would teach the wrong topology.
        assert_ne!(base_url, example.deployment.public_base_url);

        let acme = example
            .merchant_clients
            .iter()
            .find(|client| client.client_id == "acme-cameroon")
            .expect("the example merchant is registered");
        assert_eq!(
            acme.checkout_origins.len(),
            1,
            "the example merchant carries one embedding origin"
        );
        let origin = acme.checkout_origins.first().expect("one origin");
        assert!(
            !origin.trim_start_matches("http://").contains('/'),
            "an origin carries no path, not even a trailing slash: {origin}"
        );
    }

    /// `merchant_id` is required, not defaulted from `client_id`: a config
    /// that omits it must fail to load rather than silently invent a tenant.
    ///
    /// Written against an in-memory document rather than a fixture file
    /// because the *absence* of a line is what is under test, and a fixture
    /// that merely forgot it would look like an oversight to the next reader.
    #[test]
    fn a_merchant_client_without_a_merchant_id_does_not_load() {
        let yaml = "\
deployment:
  name: vpay
  livemode: false
  public_base_url: http://localhost:8080

merchant_clients:
  - client_id: acme-cameroon
    jwks:
      keys:
        - kty: RSA
          kid: k1
          n: placeholder
          e: AQAB
    grant_types: [client_credentials]
    allowed_audiences: [\"vpay:v1\"]
";
        let err = serde_yaml_ng::from_str::<Config>(yaml)
            .expect_err("a merchant client with no merchant_id must not deserialize");
        assert!(
            err.to_string().contains("merchant_id"),
            "the error must name the missing field, got: {err}"
        );
    }

    /// A provider with no `enabled:` line is enabled. The opposite default
    /// would silently disable every rail in every config written before the
    /// field existed.
    #[test]
    fn a_provider_with_no_enabled_line_is_enabled() {
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
            .expect("example config should load");
        assert!(
            config.providers.iter().all(|p| p.enabled),
            "config/application.yml names no `enabled:`, so every rail must default to enabled"
        );
    }

    /// And an explicit `enabled: false` survives the load — otherwise the
    /// default above would be indistinguishable from ignoring the field.
    #[test]
    fn an_explicitly_disabled_provider_stays_disabled() {
        let yaml = "\
deployment:
  name: vpay
  livemode: false
  public_base_url: http://localhost:8080

providers:
  - code: mtn_momo
    enabled: false
    currency: EUR
    host:
      url: http://wiremock-mtn:8080
      label: mtn-sandbox-wiremock
";
        let config: Config =
            serde_yaml_ng::from_str(yaml).expect("an explicit `enabled: false` deserializes");
        assert_eq!(config.providers.first().map(|p| p.enabled), Some(false));
    }

    #[test]
    fn a_merchant_client_with_an_empty_jwks_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-merchant-empty-jwks.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("an empty JWK set must be rejected");
        assert_eq!(
            err,
            ConfigError::EmptyMerchantJwks("acme-cameroon".to_owned())
        );
    }

    #[test]
    fn a_merchant_client_with_no_grant_types_is_rejected_while_tokens_are_permitted() {
        assert_eq!(
            load_fixture("oauth-merchant-grant-types-missing.yml").err(),
            Some(ConfigError::MerchantGrantTypesMissing {
                client_id: "acme-cameroon".to_owned(),
            })
        );
    }

    #[test]
    fn a_merchant_client_declaring_a_disallowed_grant_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-merchant-disallowed-grant.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a merchant declaring authorization_code must be rejected");
        assert_eq!(
            err,
            ConfigError::DisallowedMerchantGrant {
                client_id: "acme-cameroon".to_owned(),
                grant: GrantType::AuthorizationCode,
            }
        );
    }

    /// The rule that keeps the three parties named on [`MERCHANT_AUDIENCE`]
    /// in agreement. The fixture's `allowed_audiences: [vpay]` is not a
    /// strawman — it is verbatim what `config/application.yml` shipped until
    /// this rule landed, and it would have booted happily.
    #[test]
    fn a_merchant_client_that_cannot_target_the_v1_audience_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-merchant-missing-v1-audience.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env).expect_err(
            "a merchant whose allowed_audiences omits the /v1 audience must be rejected",
        );
        assert_eq!(
            err,
            ConfigError::MerchantMissingV1Audience {
                client_id: "acme-cameroon".to_owned(),
            }
        );
    }

    /// The real `config/application.yml` must satisfy the rule above, and
    /// must satisfy it by carrying the *constant* — not a second copy of the
    /// same spelling that could drift from it.
    #[test]
    fn the_example_config_registers_its_merchant_for_the_v1_audience() {
        let env = example_env(BTreeMap::new());
        let config = Config::load_with_env(Some(Path::new(EXAMPLE_BASE)), "does-not-exist", &env)
            .expect("example config should load");

        let merchant = config
            .merchant_clients
            .first()
            .expect("the example config registers one merchant client");
        assert!(
            merchant
                .allowed_audiences
                .iter()
                .any(|audience| audience == MERCHANT_AUDIENCE),
            "{:?}",
            merchant.allowed_audiences
        );
    }

    #[test]
    fn a_client_secret_anywhere_in_the_config_is_rejected() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/oauth-merchant-client-secret-present.yml"
        );
        let env = example_env(BTreeMap::new());
        let err = Config::load_with_env(Some(Path::new(path)), "does-not-exist", &env)
            .expect_err("a merchant client_secret must be rejected, never silently ignored");
        assert_eq!(
            err,
            ConfigError::ClientSecretPresent("acme-cameroon".to_owned())
        );
    }

    // --- the management console: dashboard and service_clients (VP-6a) ---

    /// An in-memory config with one merchant, a dashboard bound to it and one
    /// service holding `console_pairing`. Each case below breaks **one** thing.
    fn console_config() -> Config {
        let mut config = valid_config();
        let tenant = config
            .merchant_clients
            .first()
            .expect("valid_config registers a merchant")
            .merchant_id
            .clone();
        config.dashboard = Some(Dashboard {
            merchant_id: tenant,
        });
        config.service_clients = vec![service("vaam", &[ServiceCapability::ConsolePairing], 7)];
        config
    }

    /// A service whose one key is the Ed25519 public key of `[seed; 32]`'s
    /// seed (a throwaway value derived in the test, never a stored one).
    fn service(client_id: &str, capabilities: &[ServiceCapability], seed: u8) -> ServiceClient {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let public = cratestack_cose::Ed25519Signer::from_seed(&[seed; 32])
            .verify_key()
            .ed25519_bytes()
            .expect("an Ed25519 key");
        ServiceClient {
            client_id: client_id.to_owned(),
            capabilities: capabilities.to_vec(),
            cose_keys: vec![CoseKey {
                public_key: URL_SAFE_NO_PAD.encode(public),
                label: None,
            }],
            client_secret: None,
        }
    }

    fn console_refusal(config: &Config) -> ConfigError {
        config
            .validate_all(&RawSecrets::identity(config))
            .expect_err("the config must be refused")
    }

    #[test]
    fn the_console_baseline_is_valid() {
        let config = console_config();
        config
            .validate_all(&RawSecrets::identity(&config))
            .expect("one tenant, one pairing service");
    }

    /// A dashboard bound to a tenant nothing registers must not boot.
    ///
    /// The decisive part is that the failure has no *runtime* symptom to
    /// find later: `/dash/v1` would filter every query by a `merchant_id` no
    /// row carries, so the payments list is empty and the detail read is a
    /// 404 — indistinguishable from a merchant who has taken no payments.
    /// Deleting `validate_dashboard`'s call makes this test fail and makes
    /// that deployment bootable.
    #[test]
    fn a_dashboard_bound_to_an_unregistered_merchant_is_rejected() {
        let mut config = console_config();
        config.dashboard = Some(Dashboard {
            merchant_id: "typo-tenant".to_owned(),
        });
        assert_eq!(
            console_refusal(&config),
            ConfigError::DashboardUnknownMerchant {
                merchant_id: "typo-tenant".to_owned(),
            }
        );
    }

    /// A service that may call nothing, or that nothing can sign as, is a
    /// registration somebody believes does something.
    #[test]
    fn a_service_with_no_capability_or_no_key_is_rejected() {
        let mut config = console_config();
        config
            .service_clients
            .first_mut()
            .expect("console_config registers a service")
            .capabilities
            .clear();
        assert_eq!(
            console_refusal(&config),
            ConfigError::ServiceClientWithoutCapability {
                client_id: "vaam".to_owned()
            }
        );

        let mut config = console_config();
        config
            .service_clients
            .first_mut()
            .expect("console_config registers a service")
            .cose_keys
            .clear();
        assert_eq!(
            console_refusal(&config),
            ConfigError::ServiceClientWithoutKey {
                client_id: "vaam".to_owned()
            }
        );
    }

    /// Pairing binds a person to `dashboard.merchant_id`; with no dashboard
    /// there is nothing to bind to, and the capability would be a standing
    /// permission over nothing.
    #[test]
    fn console_pairing_without_a_dashboard_is_rejected() {
        let mut config = console_config();
        config.dashboard = None;
        assert_eq!(
            console_refusal(&config),
            ConfigError::ConsolePairingWithoutDashboard {
                client_id: "vaam".to_owned()
            }
        );
    }

    /// `/svc/v1` must never be reachable with a merchant's key: one key in
    /// both registries would make a merchant vaam, so boot refuses it, whichever
    /// registry reads first.
    #[test]
    fn a_key_registered_to_a_merchant_and_a_service_is_rejected() {
        let mut config = console_config();
        let service_keys = config
            .service_clients
            .first()
            .expect("console_config registers a service")
            .cose_keys
            .clone();
        config
            .merchant_clients
            .first_mut()
            .expect("valid_config registers a merchant")
            .cose_keys = service_keys;
        assert!(
            matches!(
                console_refusal(&config),
                ConfigError::DuplicateCoseKey { ref first, ref second, .. }
                    if first == "acme-cameroon" && second == "vaam"
            ),
            "{:?}",
            console_refusal(&config)
        );
    }

    /// `client_id` is one namespace: the kill switch is keyed by it.
    #[test]
    fn a_service_cannot_reuse_a_merchants_client_id() {
        let mut config = console_config();
        let merchant_id = config
            .merchant_clients
            .first()
            .expect("valid_config registers a merchant")
            .client_id
            .clone();
        config
            .service_clients
            .first_mut()
            .expect("console_config registers a service")
            .client_id = merchant_id.clone();
        assert_eq!(
            console_refusal(&config),
            ConfigError::DuplicateClientId(merchant_id)
        );
    }

    #[test]
    fn a_service_client_secret_is_rejected_never_ignored() {
        let mut config = console_config();
        config
            .service_clients
            .first_mut()
            .expect("console_config registers a service")
            .client_secret = Some("nope".to_owned());
        assert_eq!(
            console_refusal(&config),
            ConfigError::ClientSecretPresent("vaam".to_owned())
        );
    }

    /// The two blocks load from YAML, and a capability that does not exist is
    /// a refused file, not a service that quietly may not do what it says.
    #[test]
    fn the_console_blocks_load_from_yaml_and_an_unknown_capability_does_not() {
        let good: Config = serde_yaml_ng::from_str(
            "deployment: {name: t, livemode: false, public_base_url: 'http://localhost:8080'}\n\
             dashboard: {merchant_id: acme}\n\
             service_clients:\n  - client_id: vaam\n    capabilities: [console_pairing]\n",
        )
        .expect("loads");
        assert_eq!(
            good.dashboard.as_ref().map(|d| d.merchant_id.as_str()),
            Some("acme")
        );
        assert!(
            good.service_clients
                .first()
                .expect("console_config registers a service")
                .holds(ServiceCapability::ConsolePairing)
        );

        let bad = serde_yaml_ng::from_str::<Config>(
            "deployment: {name: t, livemode: false, public_base_url: 'http://localhost:8080'}\n\
             service_clients:\n  - client_id: vaam\n    capabilities: [console_admin]\n",
        );
        assert!(bad.is_err());
    }

    // --- staff_auth.sso (ADR-0030, restored by VPA-4) ---

    /// A deployment that satisfies every `staff_auth.sso` rule, in memory:
    /// `valid_config()` plus a dashboard client, both staff secrets, and a
    /// block with an `amr` rule only. Each case below breaks **one** thing.
    fn sso_config() -> Config {
        let mut config = valid_config();
        config.dashboard_client = Some(DashboardClient {
            client_id: "vpay-dashboard".to_owned(),
            redirect_uris: vec!["http://localhost:3000/api/auth/callback".to_owned()],
            merchant_id: "acme-cameroon-tenant".to_owned(),
            scope: "dashboard:read".to_owned(),
            client_secret: None,
        });
        config.staff_auth = Some(StaffAuth {
            password_pepper: Some("pepper".to_owned()),
            totp_encryption_key: Some("key".to_owned()),
            sso: Some(StaffSso {
                issuer: "https://auth.example.test/realms/staff".to_owned(),
                client_id: "vpay-staff".to_owned(),
                client_secret: "secret".to_owned(),
                redirect_uri: "https://dashboard.example.test/api/auth/sso/callback".to_owned(),
                scopes: StaffSso::default_scopes(),
                required_group: "vpay-staff".to_owned(),
                groups_claim: StaffSso::default_groups_claim(),
                accepted_acr: Vec::new(),
                accepted_amr: vec!["otp".to_owned()],
            }),
            ..StaffAuth::default()
        });
        config
    }

    fn sso_refusal(config: &Config) -> ConfigError {
        config
            .validate_all(&RawSecrets::identity(config))
            .expect_err("the case breaks exactly one sso rule and must be refused")
    }

    fn sso_mut(config: &mut Config) -> &mut StaffSso {
        config
            .staff_auth
            .as_mut()
            .and_then(|staff_auth| staff_auth.sso.as_mut())
            .expect("sso_config() carries an sso block")
    }

    /// The baseline every refusal below is measured against: if this stops
    /// loading, the other cases would pass for the wrong reason.
    #[test]
    fn the_sso_baseline_is_valid() {
        let config = sso_config();
        config
            .validate_all(&RawSecrets::identity(&config))
            .expect("the baseline sso block satisfies every rule");
    }

    /// ADR-0019 § R1 for the `oidc` kind, fail closed: both lists empty is a
    /// boot refusal, in sandbox as much as in livemode — and either list alone
    /// is enough, because Keycloak's `acr` proves nothing about a second
    /// factor (measured) and an `amr`-only rule is the production shape.
    #[test]
    fn an_sso_block_with_no_second_factor_rule_is_refused_and_either_list_alone_is_enough() {
        let mut config = sso_config();
        sso_mut(&mut config).accepted_amr.clear();
        assert_eq!(
            sso_refusal(&config),
            ConfigError::StaffSsoNoSecondFactorRule
        );

        let mut acr_only = sso_config();
        {
            let sso = sso_mut(&mut acr_only);
            sso.accepted_amr.clear();
            sso.accepted_acr = vec!["mfa".to_owned()];
        }
        acr_only
            .validate_all(&RawSecrets::identity(&acr_only))
            .expect("an acr list with an empty amr list is a rule");

        let mut blank = sso_config();
        sso_mut(&mut blank).accepted_amr = vec!["  ".to_owned()];
        assert!(matches!(
            sso_refusal(&blank),
            ConfigError::StaffSsoMalformed {
                field: "accepted_amr",
                ..
            }
        ));
    }

    /// SSO rides on the `human_login` blocks, so it can have neither a missing
    /// `dashboard_client` nor a missing secret: the method-level rules
    /// (`validate_auth_methods`, `validate_staff_auth`) refuse those first and
    /// say what to add. VPA-3 had these as two SSO-specific variants; both
    /// became unreachable once the method owned the pairing, and are gone.
    #[test]
    fn sso_cannot_outlive_the_blocks_it_rides_on() {
        let mut no_dashboard = sso_config();
        no_dashboard.dashboard_client = None;
        assert_eq!(
            sso_refusal(&no_dashboard),
            ConfigError::AuthMethodNotConfigured {
                method: crate::AuthMethod::HumanLogin,
                key: "dashboard_client".to_owned(),
            }
        );

        let mut no_secrets = sso_config();
        no_secrets
            .staff_auth
            .as_mut()
            .expect("sso_config() carries staff_auth")
            .totp_encryption_key = None;
        assert_eq!(
            sso_refusal(&no_secrets),
            ConfigError::StaffAuthSecretMissing {
                field: "totp_encryption_key".to_owned()
            }
        );
    }

    /// Each shape rule refuses its own value, and names the field.
    #[test]
    fn every_sso_shape_rule_refuses_its_own_value() {
        type Break = fn(&mut StaffSso);
        let cases: [(&'static str, Break); 11] = [
            ("issuer", |sso| sso.issuer = "not a url".to_owned()),
            ("issuer", |sso| {
                sso.issuer = "ftp://auth.example.test".to_owned()
            }),
            ("issuer", |sso| {
                sso.issuer = "https://u:p@auth.example.test".to_owned()
            }),
            ("issuer", |sso| {
                sso.issuer = "https://auth.example.test/r?x=1".to_owned()
            }),
            ("issuer", |sso| {
                sso.issuer = "https://auth.example.test/r#frag".to_owned()
            }),
            ("redirect_uri", |sso| {
                sso.redirect_uri = "/relative".to_owned()
            }),
            ("redirect_uri", |sso| {
                sso.redirect_uri = "https://dashboard.example.test/cb#x".to_owned();
            }),
            ("client_id", |sso| sso.client_id = "has:colon".to_owned()),
            ("scopes", |sso| sso.scopes = vec!["email".to_owned()]),
            ("scopes", |sso| {
                sso.scopes = vec!["openid".to_owned(), "two words".to_owned()];
            }),
            ("required_group", |sso| sso.required_group = "  ".to_owned()),
        ];
        for (field, break_it) in cases {
            let mut config = sso_config();
            break_it(sso_mut(&mut config));
            match sso_refusal(&config) {
                ConfigError::StaffSsoMalformed { field: got, .. } => {
                    assert_eq!(got, field, "{config:?}");
                }
                other => panic!("expected StaffSsoMalformed for {field}, got {other:?}"),
            }
        }
    }

    /// Livemode: https only, no stub host, for both URLs.
    #[test]
    fn a_livemode_sso_block_needs_https_and_no_stub_host() {
        let mut http_issuer = sso_config();
        http_issuer.deployment.livemode = true;
        sso_mut(&mut http_issuer).issuer = "http://auth.example.test/realms/staff".to_owned();
        livemode_placeholders(&mut http_issuer);
        assert!(matches!(
            http_issuer.validate_all(&RawSecrets::identity(&http_issuer)),
            Err(ConfigError::InsecureHost(_))
        ));

        let mut stub = sso_config();
        stub.deployment.livemode = true;
        sso_mut(&mut stub).redirect_uri = "https://localhost/api/auth/sso/callback".to_owned();
        livemode_placeholders(&mut stub);
        assert!(matches!(
            stub.validate_all(&RawSecrets::identity(&stub)),
            Err(ConfigError::StubHostInLivemode(_))
        ));
    }

    /// Livemode wants every secret written as a placeholder; the cases that
    /// are about something else must not fail on that first.
    fn livemode_placeholders(config: &mut Config) {
        if let Some(dashboard) = config.dashboard_client.as_mut() {
            dashboard.redirect_uris = vec!["https://dashboard.example.test/cb".to_owned()];
        }
        if let Some(staff_auth) = config.staff_auth.as_mut() {
            staff_auth.password_pepper = Some("${PEPPER}".to_owned());
            staff_auth.totp_encryption_key = Some("${KEY}".to_owned());
        }
        sso_mut(config).client_secret = "${SECRET}".to_owned();
    }

    /// The block's secret is `Debug`-redacted.
    #[test]
    fn the_sso_client_secret_never_reaches_debug() {
        let mut config = sso_config();
        sso_mut(&mut config).client_secret = "canary-sso-secret-5e2d".to_owned();
        let printed = format!("{:?}", config.staff_auth);
        assert!(
            !printed.contains("canary-sso-secret-5e2d"),
            "the Debug output printed the SSO client secret"
        );
        assert!(
            printed.contains("vpay-staff"),
            "the client_id is public and stays visible"
        );
        assert!(printed.contains("[redacted]"));
    }

    /// The YAML shape reaches the struct, and what a deployment that writes
    /// only the keys without defaults gets.
    #[test]
    fn the_sso_block_loads_from_yaml_with_its_defaults() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/staff-sso-valid.yml");
        let env = example_env(BTreeMap::from([
            ("STAFF_PEPPER".to_owned(), "pepper".to_owned()),
            ("STAFF_TOTP_KEY".to_owned(), "key".to_owned()),
            (
                "STAFF_SSO_CLIENT_SECRET".to_owned(),
                "the-resolved-secret".to_owned(),
            ),
        ]));
        let config = Config::load_with_env(Some(&path), "does-not-exist", &env)
            .expect("the fixture satisfies every sso rule");
        assert!(
            config
                .auth_methods()
                .expect("resolves")
                .human_login_served(),
            "the default permits the method and both blocks are written"
        );
        let sso = config
            .staff_auth
            .and_then(|staff_auth| staff_auth.sso)
            .expect("the block reached the struct");

        assert_eq!(sso.issuer, "https://auth.example.test/realms/staff");
        assert_eq!(
            sso.client_secret, "the-resolved-secret",
            "resolved, like every placeholder"
        );
        assert_eq!(sso.scopes, ["openid", "email", "profile"]);
        assert_eq!(sso.groups_claim, "groups");
        assert!(sso.accepted_acr.is_empty());
        assert_eq!(sso.accepted_amr, ["otp"]);
    }

    /// A deployment that writes no `sso` block gets none: SSO is
    /// configuration, not a flag with a default.
    #[test]
    fn no_sso_block_means_no_sso() {
        assert!(StaffAuth::default().sso.is_none());
    }

    /// A misspelt key inside the block is refused, not dropped: `scopes` and
    /// `groups_claim` have defaults, so a typo of either would otherwise boot
    /// with the default and no word, the "looks configured, is not" state.
    #[test]
    fn a_misspelt_sso_key_is_refused_rather_than_defaulted() {
        let error = serde_yaml_ng::from_str::<StaffSso>(
            "issuer: https://auth.example.test\nclient_id: x\nclient_secret: y\n\
             redirect_uri: https://d.example.test/cb\nrequired_group: g\ngroup_claim: roles\n",
        )
        .map(|_| ())
        .expect_err("`group_claim` is not a key of the block");
        assert!(error.to_string().contains("group_claim"), "{error}");
    }

    /// The other half of the literal rule: a livemode block whose three secrets
    /// are all `${VAR}`s loads, and the struct carries what they resolved to.
    /// Without it a loader that could not see the nested `client_secret` as
    /// written would fail closed on every correct document, and no test would
    /// say so.
    #[test]
    fn a_livemode_sso_block_written_as_placeholders_loads_and_carries_the_resolved_secret() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/staff-sso-livemode-placeholders.yml");
        let env = example_env(BTreeMap::from([
            ("STAFF_PEPPER".to_owned(), "pepper".to_owned()),
            ("STAFF_TOTP_KEY".to_owned(), "key".to_owned()),
            (
                "STAFF_SSO_CLIENT_SECRET".to_owned(),
                "the-resolved-secret".to_owned(),
            ),
        ]));
        let config = Config::load_with_env(Some(&path), "does-not-exist", &env)
            .expect("a livemode sso block written as placeholders satisfies every rule");
        let sso = config
            .staff_auth
            .and_then(|staff_auth| staff_auth.sso)
            .expect("the block reached the struct");
        assert_eq!(sso.client_secret, "the-resolved-secret");
    }

    /// The literal-secret rule reaches the nested secret. The fixture is
    /// livemode with placeholders everywhere else, so this is the SSO rule.
    #[test]
    fn a_livemode_sso_client_secret_must_be_a_placeholder() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/staff-sso-livemode-literal-secret.yml");
        let env = example_env(BTreeMap::from([
            ("STAFF_PEPPER".to_owned(), "pepper".to_owned()),
            ("STAFF_TOTP_KEY".to_owned(), "key".to_owned()),
        ]));
        let error = Config::load_with_env(Some(&path), "does-not-exist", &env)
            .map(|_| ())
            .expect_err("a literal sso client_secret in livemode must be refused");
        assert_eq!(
            error,
            ConfigError::LiteralSecret("staff_auth.sso.client_secret".to_owned())
        );
    }

    /// `routing:` parses with every key optional, refuses a misspelt one,
    /// and resolves to the router's weights most specific first.
    #[test]
    fn a_routing_block_parses_strictly_and_resolves_its_weights() {
        let empty: Routing = serde_yaml_ng::from_str("{}").expect("an empty block deserialises");
        assert!(empty.weights.is_empty());
        assert_eq!(empty.weights(), vpay_core::routing::Weights::none());

        let block: Routing = serde_yaml_ng::from_str(
            "weights:\n  - rail: notchpay\n    weight: 150\n  - rail: notchpay\n    method_type: orange_wallet\n    weight: 20\n",
        )
        .expect("two weights");
        let weights = block.weights();
        assert_eq!(
            weights.weight_of("notchpay", vpay_core::routing::MethodType::MtnWallet),
            150
        );
        assert_eq!(
            weights.weight_of("notchpay", vpay_core::routing::MethodType::OrangeWallet),
            20
        );

        for misspelt in [
            "weight: []",
            "weights:\n  - rail: notchpay\n    wieght: 150\n",
            "weights:\n  - rail: notchpay\n    weight: -1\n",
        ] {
            assert!(
                serde_yaml_ng::from_str::<Routing>(misspelt).is_err(),
                "{misspelt}"
            );
        }
    }

    /// Every `routing.weights` refusal `Config::validate_all` can answer from
    /// the file alone, and the entries it boots. Mutation-checked: each
    /// refusal removed fails its own row.
    #[test]
    fn routing_weights_are_refused_for_every_mistake_the_file_can_show() {
        let providers = [notchpay("pk.test_x", "sk.test_x")];
        let entry = |rail: &str, method_type: Option<&str>, weight: u32| RoutingWeight {
            rail: rail.to_owned(),
            method_type: method_type.map(str::to_owned),
            weight,
        };
        let check =
            |weights: Vec<RoutingWeight>| validate_routing(&Routing { weights }, &providers);

        assert_eq!(
            check(vec![
                entry("notchpay", None, 150),
                entry("notchpay", Some("mtn_wallet"), 0)
            ]),
            Ok(())
        );
        assert_eq!(
            check(vec![entry("ntochpay", None, 150)]),
            Err(ConfigError::UnknownRoutingRail {
                rail: "ntochpay".to_owned()
            })
        );
        assert_eq!(
            check(vec![entry("notchpay", Some("mtn_momo"), 150)]),
            Err(ConfigError::UnknownMethodType {
                rail: "notchpay".to_owned(),
                method_type: "mtn_momo".to_owned(),
                reserved: false,
            }),
            "a rail code is not a method type"
        );
        let reserved = check(vec![entry("notchpay", Some("card"), 150)]).expect_err("reserved");
        assert!(reserved.to_string().contains("reserved"), "{reserved}");
        assert_eq!(
            check(vec![entry(
                "notchpay",
                None,
                vpay_core::routing::MAX_WEIGHT + 1
            )]),
            Err(ConfigError::RoutingWeightTooLarge {
                rail: "notchpay".to_owned(),
                weight: vpay_core::routing::MAX_WEIGHT + 1,
            })
        );
        let duplicate = check(vec![
            entry("notchpay", Some("orange_wallet"), 1),
            entry("notchpay", Some("orange_wallet"), 2),
        ])
        .expect_err("a duplicate");
        assert_eq!(
            duplicate,
            ConfigError::DuplicateRoutingWeight {
                rail: "notchpay".to_owned(),
                method_type: Some("orange_wallet".to_owned()),
            }
        );
        for error in [reserved, duplicate] {
            assert!(!error.to_string().contains("  "), "{error}");
        }
    }

    /// RFC-0013 § 2: `callbacks: {}` means what an absent block means — the
    /// rail's own default, so `register` is unset — and a misspelt key is
    /// refused rather than silently read as that default. Every spelling of
    /// `register` round-trips, and so does `verify` (RFC-0014), which
    /// defaults to `on` and sets nothing about registration.
    #[test]
    fn a_callbacks_block_leaves_register_unset_and_refuses_an_unknown_key() {
        let empty: ProviderCallbacks =
            serde_yaml_ng::from_str("{}").expect("an empty block deserialises");
        assert_eq!(
            empty.register, None,
            "`callbacks: {{}}` is the rail's own default, not `ensure`"
        );

        for (yaml, expected) in [
            ("register: ensure", CallbackRegistration::Ensure),
            ("register: check", CallbackRegistration::Check),
            ("register: off", CallbackRegistration::Off),
        ] {
            let block: ProviderCallbacks = serde_yaml_ng::from_str(yaml).expect(yaml);
            assert_eq!(block.register, Some(expected), "{yaml}");
        }

        assert_eq!(empty.verify, CallbackVerification::On);
        for (yaml, expected) in [
            ("verify: on", CallbackVerification::On),
            ("verify: off", CallbackVerification::Off),
        ] {
            let block: ProviderCallbacks = serde_yaml_ng::from_str(yaml).expect(yaml);
            assert_eq!(block.verify, expected, "{yaml}");
            assert_eq!(
                block.register, None,
                "{yaml}: `verify` alone leaves `register` unset"
            );
        }
        assert!(
            serde_yaml_ng::from_str::<ProviderCallbacks>("verify: sometimes").is_err(),
            "an unknown verification mode must not parse"
        );

        let misspelt = serde_yaml_ng::from_str::<ProviderCallbacks>("registr: off");
        assert!(
            misspelt.is_err(),
            "a misspelt key must not silently mean ensure"
        );
        let unknown = serde_yaml_ng::from_str::<ProviderCallbacks>("register: sometimes");
        assert!(unknown.is_err(), "an unknown mode must not parse");
    }

    #[test]
    fn lookup_audit_salt_never_reaches_debug() {
        let privacy = PrivacyConfig {
            lookup_audit_salt: Some("canary-lookup-salt-9f1a".to_owned()),
            lookup_rate_limit: Some(RateLimitPolicy {
                attempts: 10,
                window_seconds: 60,
            }),
        };
        let printed = format!("{privacy:?}");
        assert!(
            !printed.contains("canary-lookup-salt-9f1a"),
            "the Debug output printed the lookup audit salt"
        );
        assert!(printed.contains("[redacted]"));
    }

    #[test]
    fn a_livemode_deployment_refuses_a_literal_lookup_audit_salt() {
        let mut config = valid_config();
        config.deployment.livemode = true;
        config.privacy.lookup_audit_salt = Some("literal-salt".to_owned());
        let raw = RawSecrets::identity(&config);

        assert_eq!(
            config.validate_all(&raw),
            Err(ConfigError::LiteralSecret(
                "privacy.lookup_audit_salt".to_owned(),
            ))
        );

        config.privacy.lookup_audit_salt = Some("${VPAY_LOOKUP_AUDIT_SALT}".to_owned());
        config.privacy.lookup_rate_limit = Some(RateLimitPolicy {
            attempts: 10,
            window_seconds: 60,
        });
        let mut raw = RawSecrets::identity(&config);
        raw.privacy.insert(
            "lookup_audit_salt".to_owned(),
            "${VPAY_LOOKUP_AUDIT_SALT}".to_owned(),
        );
        assert_eq!(config.validate_all(&raw), Ok(()));
    }

    #[test]
    fn an_audit_salt_without_a_lookup_rate_limit_is_refused_at_boot() {
        let mut config = valid_config();
        config.privacy.lookup_audit_salt = Some("${VPAY_LOOKUP_AUDIT_SALT}".to_owned());
        config.privacy.lookup_rate_limit = None;
        let mut raw = RawSecrets::identity(&config);
        raw.privacy.insert(
            "lookup_audit_salt".to_owned(),
            "${VPAY_LOOKUP_AUDIT_SALT}".to_owned(),
        );

        assert_eq!(
            config.validate_all(&raw),
            Err(ConfigError::MissingPrivacyLookupRateLimit),
            "a salt that enables lookups must carry the per-credential limit the control \
             promises (PR #396, P1); a config that documents the limit and omits it must not \
             boot into unlimited lookups"
        );
    }

    #[test]
    fn an_audit_salt_with_a_lookup_rate_limit_boots() {
        let mut config = valid_config();
        config.privacy.lookup_audit_salt = Some("${VPAY_LOOKUP_AUDIT_SALT}".to_owned());
        config.privacy.lookup_rate_limit = Some(RateLimitPolicy {
            attempts: 10,
            window_seconds: 60,
        });
        let mut raw = RawSecrets::identity(&config);
        raw.privacy.insert(
            "lookup_audit_salt".to_owned(),
            "${VPAY_LOOKUP_AUDIT_SALT}".to_owned(),
        );
        assert_eq!(config.validate_all(&raw), Ok(()));
    }

    #[test]
    fn a_livemode_deployment_refuses_an_empty_lookup_audit_salt() {
        let mut config = valid_config();
        config.deployment.livemode = true;
        config.privacy.lookup_audit_salt = Some("".to_owned());
        let raw = RawSecrets::identity(&config);

        assert_eq!(
            config.validate_all(&raw),
            Err(ConfigError::MissingPrivacyLookupAuditSalt)
        );
    }

    #[test]
    fn two_merchants_without_deployment_legal_entity_are_rejected() {
        assert_eq!(
            load_fixture("legal-entity-missing-two-merchants.yml").err(),
            Some(ConfigError::MerchantsWithoutLegalEntity {
                merchant_ids: vec![
                    "acme-cameroon-tenant".to_owned(),
                    "beta-douala-tenant".to_owned(),
                ],
            })
        );
    }

    /// RFC-0009 § 6 rule 1, and the mutant it kills: a deployment with two or
    /// more merchants must declare `deployment.legal_entity` **even when every
    /// merchant claims the same one**. There is no fallback to a merchant's own
    /// `legal_entity`, so "take the first merchant's" cannot boot.
    #[test]
    fn two_merchants_claiming_one_company_without_deployment_legal_entity_are_rejected() {
        assert_eq!(
            load_fixture("legal-entity-two-merchants-one-company-without-deployment.yml").err(),
            Some(ConfigError::MerchantsWithoutLegalEntity {
                merchant_ids: vec!["events".to_owned(), "shop".to_owned()],
            })
        );
    }

    /// Rule 2 is an **exact** match — not case-insensitive, not a prefix. The
    /// mutants that would accept `ACME-SARL` or `acme` for `acme-sarl` are
    /// killed here.
    #[test]
    fn a_legal_entity_is_matched_exactly_not_case_insensitively_or_by_prefix() {
        for claimed in ["ACME-SARL", "acme"] {
            let mut config =
                load_fixture("legal-entity-two-projects-one-company.yml").expect("fixture boots");
            config
                .merchant_clients
                .get_mut(1)
                .expect("second merchant")
                .legal_entity = Some(claimed.to_owned());
            let raw = RawSecrets::identity(&config);

            assert_eq!(
                config.validate_all(&raw),
                Err(ConfigError::MerchantOfAnotherLegalEntity {
                    merchant_id: "events".to_owned(),
                    merchant_legal_entity: Some(claimed.to_owned()),
                    deployment_legal_entity: Some("acme-sarl".to_owned()),
                }),
                "{claimed:?} must not be accepted for acme-sarl"
            );
        }
    }

    /// A single merchant that names a `legal_entity` while `deployment`
    /// declares none is refused. That is **stricter** than RFC-0009 § 6 rule 3
    /// (which permits one merchant and no `deployment.legal_entity`) and is
    /// deliberate: a deployment may not collect money for an entity it has not
    /// declared. The refusal renders the absent deployment entity as `<none>`
    /// rather than claiming a mismatch against a value that does not exist.
    #[test]
    fn one_merchant_claiming_an_entity_without_a_deployment_entity_is_rejected() {
        let mut config = valid_config();
        let merchant = config.merchant_clients.first_mut().expect("one merchant");
        merchant.legal_entity = Some("acme-sarl".to_owned());
        let expected_merchant_id = merchant.merchant_id.clone();
        let raw = RawSecrets::identity(&config);

        assert_eq!(
            config.validate_all(&raw),
            Err(ConfigError::MerchantOfAnotherLegalEntity {
                merchant_id: expected_merchant_id,
                merchant_legal_entity: Some("acme-sarl".to_owned()),
                deployment_legal_entity: None,
            })
        );
    }

    #[test]
    fn merchant_of_another_legal_entity_is_rejected() {
        assert_eq!(
            load_fixture("legal-entity-merchant-mismatch.yml").err(),
            Some(ConfigError::MerchantOfAnotherLegalEntity {
                merchant_id: "beta-douala-tenant".to_owned(),
                merchant_legal_entity: Some("beta-sarl".to_owned()),
                deployment_legal_entity: Some("acme-sarl".to_owned()),
            })
        );
    }

    #[test]
    fn two_projects_of_one_legal_entity_boot() {
        let config = load_fixture("legal-entity-two-projects-one-company.yml")
            .expect("two projects of one legal entity boot");
        assert_eq!(
            config
                .deployment
                .legal_entity
                .as_ref()
                .map(|le| le.id.as_str()),
            Some("acme-sarl")
        );
        assert_eq!(config.merchant_clients.len(), 2);
    }

    #[test]
    fn two_merchants_with_deployment_legal_entity_but_missing_merchant_claim_is_rejected() {
        let mut config =
            load_fixture("legal-entity-two-projects-one-company.yml").expect("fixture boots");
        config
            .merchant_clients
            .get_mut(1)
            .expect("second merchant")
            .legal_entity = None;
        let raw = RawSecrets::identity(&config);

        assert_eq!(
            config.validate_all(&raw),
            Err(ConfigError::MerchantOfAnotherLegalEntity {
                merchant_id: "events".to_owned(),
                merchant_legal_entity: None,
                deployment_legal_entity: Some("acme-sarl".to_owned()),
            })
        );
    }

    #[test]
    fn one_merchant_with_mismatched_legal_entity_is_rejected() {
        let mut config = valid_config();
        config.deployment.legal_entity = Some(crate::LegalEntity {
            id: "acme-sarl".to_owned(),
            name: None,
        });
        let merchant = config.merchant_clients.first_mut().expect("one merchant");
        merchant.legal_entity = Some("beta-sarl".to_owned());
        let expected_merchant_id = merchant.merchant_id.clone();
        let raw = RawSecrets::identity(&config);

        assert_eq!(
            config.validate_all(&raw),
            Err(ConfigError::MerchantOfAnotherLegalEntity {
                merchant_id: expected_merchant_id,
                merchant_legal_entity: Some("beta-sarl".to_owned()),
                deployment_legal_entity: Some("acme-sarl".to_owned()),
            })
        );
    }

    #[test]
    fn one_merchant_without_legal_entity_boots_unchanged() {
        let config = valid_config();
        assert!(config.deployment.legal_entity.is_none());
        assert_eq!(config.merchant_clients.len(), 1);
        assert!(
            config
                .merchant_clients
                .first()
                .expect("one merchant")
                .legal_entity
                .is_none()
        );
        let raw = RawSecrets::identity(&config);
        assert_eq!(config.validate_all(&raw), Ok(()));
    }

    #[test]
    fn whitespace_only_legal_entity_values_are_refused() {
        let mut config = valid_config();
        config.deployment.legal_entity = Some(crate::LegalEntity {
            id: "   ".to_owned(),
            name: None,
        });
        let raw = RawSecrets::identity(&config);
        assert!(matches!(
            config.validate_all(&raw),
            Err(ConfigError::Validation(_))
        ));

        let mut config = valid_config();
        config.deployment.legal_entity = Some(crate::LegalEntity {
            id: "acme-sarl".to_owned(),
            name: Some("   ".to_owned()),
        });
        let raw = RawSecrets::identity(&config);
        assert!(matches!(
            config.validate_all(&raw),
            Err(ConfigError::Validation(_))
        ));

        let mut config = valid_config();
        config
            .merchant_clients
            .first_mut()
            .expect("one merchant")
            .legal_entity = Some("   ".to_owned());
        let raw = RawSecrets::identity(&config);
        assert!(matches!(
            config.validate_all(&raw),
            Err(ConfigError::Validation(_))
        ));
    }
}

//! YAML configuration: load, validate, then reconcile into the database.
//!
//! Administration is YAML in git. A profile selects a *config file*; it must
//! never select a *code path*. See `docs/adr/0003-yaml-configuration.md`.
//!
//! STATUS: boot-sequence steps 1-4 (`docs/flows/configuration.md`) are
//! implemented and tested — [`config::Config::load`] loads
//! `application.yml`, overlays `application-{profile}.yml`, resolves
//! `${ENV}` placeholders (fatal if unresolved), and validates; then each
//! binary joins `providers` against its own linked adapters and calls
//! `vpay_db::config_reconcile::reconcile` to make `currencies` and
//! `providers` match. Both long-running modes of `vpay-server` — serving the
//! API, and `worker` — do all of it at startup, before binding a listener.
//! They were two binaries, `vpay-server` and `vpay-worker-bin`, until issue
//! #77 on 2026-09-07; see `main.rs` and `worker.rs` in
//! `backends/apps/vpay-server` for the ordering and why, and
//! [`ConfigError::ProviderWithoutAdapter`] for the one check this crate
//! cannot make itself.

use serde::{Deserialize, Serialize};

pub mod auth;
pub mod cli;
pub mod config;
pub mod console;
pub mod oauth;
pub mod signal;
pub use auth::{AuthConfig, AuthMethod, AuthMethods};
pub use cli::{
    CallbacksCommand, CommonArgs, LogFormat, ServerArgs, ServerCommand, StaffCommand, WorkerArgs,
};
pub use config::{
    CallbackRegistration, CallbackVerification, CheckoutConfig, Config, CurrencyEntry,
    PrivacyConfig, ProviderCallbacks, ProviderHost, RailDisplayName, RateLimitPolicy, RateLimits,
    Routing, RoutingWeight, StaffAuth, StaffSso, WebhookPolicy,
};
pub use console::{Dashboard, ServiceCapability, ServiceClient};
pub use oauth::{
    COSE_KEY_LABEL_MAX_CHARS, CoseKey, DASHBOARD_MERCHANT_CLAIM, DashboardClient, GrantType,
    InvoiceDefaults, MERCHANT_AUDIENCE, MerchantClient, RegisteredCoseKey, WebhookEndpoint,
    read_cose_keys,
};
pub use signal::ShutdownSignals;

/// The `deployment:` block of a config file: who this deployment is, and
/// whether it is live.
///
/// # Examples
///
/// The YAML keys are the field names, which is what `rename_all` is here to
/// keep true when someone adds a field:
///
/// ```
/// use vpay_config::Deployment;
///
/// let deployment: Deployment = serde_yaml_ng::from_str(
///     "name: sandbox\nlivemode: false\npublic_base_url: https://sandbox.vpay.example\n",
/// )
/// .expect("the block a config file writes");
///
/// assert_eq!(deployment.name, "sandbox");
/// assert_eq!(deployment.public_base_url, "https://sandbox.vpay.example");
/// assert!(!deployment.livemode, "livemode gates no behaviour, but it is a label that must be right");
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, garde::Validate)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Deployment {
    #[garde(length(min = 1))]
    pub name: String,
    /// Tenancy label stamped on API objects. Gates no behaviour, ever.
    #[garde(skip)]
    pub livemode: bool,
    #[garde(length(min = 1))]
    pub public_base_url: String,
    /// Which HTTP surface(s) (ADR-0022) this process mounts.
    ///
    /// `None` — absent from the YAML — mounts **every** surface, which is
    /// what every existing deployment gets on upgrade: this field did not
    /// exist before, so no running config wrote it, and the fail-open
    /// reading is "serve what you always served." `Some(vec)` is explicit,
    /// never inferred (see [`Deployment::enabled_surfaces`] for why it
    /// cannot be derived from `merchant_clients`): an empty list is a boot
    /// error (a process configured to serve nothing is a misconfiguration),
    /// and an unknown entry is a boot error naming the bad value and the
    /// legal set. `#[garde(skip)]` because the real validation
    /// ([`Deployment::enabled_surfaces`]) needs to produce a specific
    /// [`ConfigError`], not a `garde::Report` string.
    #[serde(default)]
    #[garde(skip)]
    pub surfaces: Option<Vec<String>>,
    /// The legal entity this deployment collects revenue for (RFC-0009 § 6).
    ///
    /// Required when two or more distinct `merchant_id`s are configured so the
    /// operator declares in writing that all projects belong to one company.
    /// Optional for a single-merchant deployment.
    #[serde(default)]
    #[garde(dive)]
    pub legal_entity: Option<LegalEntity>,
}

/// The legal entity a deployment collects revenue for (RFC-0009 § 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, garde::Validate)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct LegalEntity {
    #[garde(length(min = 1))]
    pub id: String,
    #[serde(default)]
    #[garde(length(min = 1))]
    pub name: Option<String>,
}

/// The legal values of `deployment.surfaces` (ADR-0022).
pub const SURFACE_BUSINESS: &str = "business";
/// The legal values of `deployment.surfaces` (ADR-0022).
pub const SURFACE_MANAGEMENT: &str = "management";
/// The legal values of `deployment.surfaces`: the merchant MCP endpoint
/// (ADR-0033). **Never** part of an absent key's meaning; see
/// [`EnabledSurfaces::ALL`].
pub const SURFACE_MCP: &str = "mcp";

/// Which of the two HTTP surfaces (ADR-0022) a deployment mounts, resolved
/// from [`Deployment::surfaces`]. Both fields `true` is what an absent
/// `surfaces:` key resolves to, and is the only value every pre-ADR-0022
/// deployment can have had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnabledSurfaces {
    /// `/v1`, `/v1/browser`, `/provider`.
    pub business: bool,
    /// `/dash/v1` and the `staff` sign-in routes.
    pub management: bool,
    /// `/mcp/v1`, the merchant MCP endpoint (ADR-0033), and its RFC 9728
    /// metadata document.
    pub mcp: bool,
}

impl EnabledSurfaces {
    /// What an absent `deployment.surfaces` means: every surface that
    /// existed before the key did, so an upgrade of a deployment that never
    /// wrote it does not lose `/v1`.
    ///
    /// **Not `mcp`.** "Serve what you always served" cannot include a surface
    /// that did not exist, and a new internet-facing interface must be
    /// chosen, never gained by upgrading (ADR-0033 D2). The name says "all"
    /// and keeps it, because ADR-0022 and every caller name it so; this
    /// paragraph is the exception it carries.
    pub const ALL: Self = Self {
        business: true,
        management: true,
        mcp: false,
    };
}

impl Deployment {
    /// Resolves `deployment.surfaces` into which of the two surfaces this
    /// process mounts.
    ///
    /// # Errors
    /// [`ConfigError::NoSurfacesConfigured`] if the key is
    /// present and empty, and
    /// [`ConfigError::UnknownSurface`] if it names anything
    /// other than [`SURFACE_BUSINESS`], [`SURFACE_MANAGEMENT`] or
    /// [`SURFACE_MCP`].
    pub fn enabled_surfaces(&self) -> Result<EnabledSurfaces, ConfigError> {
        let Some(surfaces) = &self.surfaces else {
            return Ok(EnabledSurfaces::ALL);
        };
        if surfaces.is_empty() {
            return Err(ConfigError::NoSurfacesConfigured);
        }
        let mut enabled = EnabledSurfaces {
            business: false,
            management: false,
            mcp: false,
        };
        for surface in surfaces {
            match surface.as_str() {
                SURFACE_BUSINESS => enabled.business = true,
                SURFACE_MANAGEMENT => enabled.management = true,
                SURFACE_MCP => enabled.mcp = true,
                other => {
                    return Err(ConfigError::UnknownSurface(other.to_owned()));
                }
            }
        }
        Ok(enabled)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, garde::Validate)]
#[serde(rename_all = "snake_case")]
pub struct HostEntry {
    #[garde(length(min = 1))]
    pub url: String,
    #[garde(length(min = 1))]
    pub label: String,
}

/// Renders an optional configured id as its plain value, or `<none>` when it is
/// absent — so a refusal never prints `Some("beta-sarl")`.
fn or_none(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("<none>")
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("livemode requires https, got {0}")]
    InsecureHost(String),
    #[error("livemode must not reference a stub host: {0}")]
    StubHostInLivemode(String),
    #[error("livemode secrets must come from ${{ENV}} placeholders, not literals: {0}")]
    LiteralSecret(String),

    /// No `--config` / `VPAY_CONFIG` was given. There is no implicit
    /// default path — ADR-0003 wants an explicit file per deployment, and
    /// guessing one would be exactly the kind of silent behaviour this repo
    /// forbids.
    #[error("no config path given (pass --config or set VPAY_CONFIG)")]
    MissingPath,
    /// The base `--config` path does not exist. Figment itself is lenient
    /// about a missing file (it yields an empty document), which would turn
    /// a typo'd path into confusing downstream validation errors instead of
    /// a clear one — so this is checked explicitly before Figment ever runs.
    #[error("config file not found: {0}")]
    FileNotFound(String),
    /// The base or profile-overlay file exists but failed to load or parse.
    #[error("failed to load {0}: {1}")]
    Load(String, String),
    /// A `${` was opened but never closed, or the name inside it was not a
    /// plain identifier.
    #[error("malformed ${{...}} placeholder in: {0}")]
    MalformedPlaceholder(String),
    /// Step 2 of the boot sequence: an unresolved placeholder is fatal,
    /// never an empty string (`docs/flows/configuration.md`).
    #[error("unresolved ${{ENV}} placeholder: environment variable {0} is not set")]
    UnresolvedPlaceholder(String),
    /// The merged, placeholder-resolved document does not match `Config`'s
    /// shape (wrong type, missing required field, ...).
    #[error("config does not match the expected shape: {0}")]
    Shape(String),
    /// A `garde`-derived structural rule failed.
    #[error("config validation failed: {0}")]
    Validation(String),
    /// Mirrors the `providers` table's primary key
    /// (`backends/migrations/0002_create-providers.sql`).
    #[error("duplicate provider code: {0}")]
    DuplicateProviderCode(String),
    /// Mirrors the `currencies` table's primary key
    /// (`backends/migrations/0001_create-currencies.sql`).
    #[error("duplicate currency code: {0}")]
    DuplicateCurrencyCode(String),
    /// A `providers[]` entry names a rail this binary links no adapter for,
    /// so boot step 4 has no `vpay_provider::Capabilities` to seed the
    /// `providers` row from.
    ///
    /// **Not raised by `Config::validate_all`**, and it cannot be: which
    /// adapters exist is a property of the *binary*, not of the YAML, and
    /// `vpay-config` links none of them (ADR-0002 — the port is the only
    /// thing the core knows). Each binary raises it while joining its own
    /// `adapters()` against `config.providers`, which is why the message
    /// lists what that binary actually has.
    ///
    /// Fatal rather than skipped: a configured rail with no code behind it
    /// is a deployment that would accept `payment_method_types[]=<code>` on
    /// a payment intent and then fail to confirm it, and the operator who
    /// wrote that line believed it would work.
    #[error(
        "provider {code} is configured but this binary links no adapter for it (linked: {linked})"
    )]
    ProviderWithoutAdapter {
        /// The `providers[].code` from the YAML.
        code: String,
        /// The codes this binary does link, comma-separated, so the message
        /// is actionable without a second lookup.
        linked: String,
    },
    /// Not one of `vpay_core::Currency`'s variants. Raised for a
    /// `currencies[]` entry and for a `providers[].currency`.
    #[error("unknown currency code: {0}")]
    UnknownCurrency(String),
    /// A rail's YAML omits a `settings`/`credentials` key its adapter cannot
    /// work without — the table is `config::REQUIRED_RAIL_KEYS`, and that
    /// constant's own doc explains why a per-code table lives in this crate
    /// at all.
    ///
    /// Fatal at boot rather than at call time on purpose. The alternative is
    /// a `ProviderError::Config` raised while a merchant's `confirm` is in
    /// flight: the same defect, discovered by a payer, hours later, with the
    /// charge row already written. An operator who has just deployed a rail
    /// wants to hear about a missing `api_user` now.
    ///
    /// `section` is `"settings"` or `"credentials"` — a `&'static str` from
    /// the check itself rather than caller-supplied text, so the message
    /// cannot name a section that does not exist. The *value* never appears
    /// in the message: the key is what an operator needs, and a credential
    /// value in a boot error is a credential in a log aggregator.
    #[error("provider {code} is missing required {section} key `{key}`")]
    MissingProviderSetting {
        /// The `providers[].code` whose block is incomplete.
        code: String,
        /// `"settings"` or `"credentials"`.
        section: &'static str,
        /// The key that is absent or empty.
        key: String,
    },
    /// A rail setting holds a value its adapter cannot use. The table is
    /// `config::REQUIRED_RAIL_KEYS`' `setting_values`: a closed list per
    /// rail, for a setting whose wrong value would fail every charge rather
    /// than one (`notchpay`'s `channel`).
    ///
    /// A setting is not a secret (`ProviderHost`'s `Debug` prints settings in
    /// full), so the message names the allowed values; it does not quote the
    /// one written, which an operator can read in their own file.
    #[error("provider {code} settings.{key} must be one of: {allowed}")]
    ProviderSettingNotAllowed {
        /// The `providers[].code` whose setting is wrong.
        code: String,
        /// The setting's key.
        key: String,
        /// The values the adapter accepts, comma-separated.
        allowed: String,
    },
    /// A rail whose adapter charges in fixed currencies is configured with
    /// another one. Refused here rather than as a `ProviderError::Config` on
    /// a payer's confirm, on [`Self::MissingProviderSetting`]'s reasoning.
    #[error(
        "provider {code} is configured with currency {currency}; its adapter charges in {allowed} only"
    )]
    ProviderCurrencyNotAllowed {
        /// The `providers[].code`.
        code: String,
        /// The currency as written.
        currency: String,
        /// The currencies the adapter charges in, comma-separated.
        allowed: String,
    },
    /// A rail credential's test-key marker (`test.` or `test_`) contradicts
    /// `deployment.livemode`: a key containing either in a livemode
    /// deployment, or one with neither in a sandbox.
    ///
    /// [`Self::PublishableKeyLivemodeMismatch`]'s rule applied to a rail key,
    /// as RFC-0012 § 2 applies it to Notch Pay's. It has to sit on the key
    /// because the host cannot carry it: Notch Pay serves its sandbox and its
    /// production from the one host, so [`validate_host`]'s stub-marker rule
    /// cannot tell them apart. **Not an environment branch** (ADR-0003):
    /// nothing behaves differently because a key says `test.` or `test_`;
    /// boot only refuses a label that contradicts the deployment.
    ///
    /// **The key is never in the message**, unlike the publishable-key
    /// variant's: a rail credential is a secret, and only its name is
    /// printed.
    #[error(
        "provider {code} credentials.{key} {marker} a test-key marker (`test.` or `test_`) \
         under deployment.livemode: {livemode}; a key containing either belongs to a \
         sandbox deployment and a key with neither to a livemode one"
    )]
    RailKeyLivemodeMismatch {
        /// The `providers[].code`.
        code: String,
        /// The credential's key — never its value.
        key: String,
        /// `"carries"` or `"lacks"`, chosen by the check.
        marker: &'static str,
        /// What `deployment.livemode` says.
        livemode: bool,
    },
    /// A livemode deployment configures a rail admitted under ADR-0031's
    /// public-key limb without the acknowledgement its row names
    /// (`settings.accept_public_key_exposure: true` for `notchpay`).
    ///
    /// ADR-0031 condition 4, as amended on 2026-10-20: a sandbox only warns
    /// at boot, and livemode refuses to boot until the operator has stated,
    /// in the rail's own block, that they accept what the public key lets
    /// anyone holding it do. Setting it does not silence the warning.
    ///
    /// **The message names the setting and the credential, never a value.**
    #[error(
        "provider {code} is admitted under ADR-0031: credentials.{credential} is a key the \
         provider documents as public, and whoever holds it can act on the account; under \
         deployment.livemode: true, set settings.{setting}: true to accept that exposure \
         (https://github.com/vaam-apps/vpay/blob/1deb2873dfda4398b2438dd5498b6264681b7d34/docs/flows/\
         adapter-{code}.md, \"Production risks\")"
    )]
    PublicKeyExposureNotAcknowledged {
        /// The `providers[].code`.
        code: String,
        /// The `settings` key that acknowledges it.
        setting: &'static str,
        /// The exposed credential's key — never its value.
        credential: &'static str,
    },
    /// "Currency exponent matches the canonical table"
    /// (`docs/flows/configuration.md`'s boot-guard table) — the exponent is
    /// a property of the currency itself, never configurable per deployment
    /// (`vpay_core::Currency::exponent`).
    #[error("currency {code} exponent {given} does not match the canonical exponent {expected}")]
    CurrencyExponentMismatch {
        code: String,
        given: u32,
        expected: u32,
    },

    /// ADR-0010 / `docs/flows/dashboard-auth.md`: `client_id` is one
    /// namespace across every merchant and the dashboard combined, not
    /// per-kind — a merchant accidentally reusing the dashboard's id (or
    /// vice versa) is exactly the kind of typo this rule exists to catch
    /// before it reaches a real request.
    #[error("duplicate OAuth client_id: {0}")]
    DuplicateClientId(String),
    /// Two merchant clients claim the same tenant. `/v1` resolves a token's
    /// `client_id` to exactly one `merchant_id` and filters every query by
    /// it, so a shared tenant is two credentials with access to each other's
    /// payment intents — and nothing downstream of boot could tell that from
    /// the intended shape. See [`oauth::MerchantClient::merchant_id`].
    #[error("duplicate merchant_id: {0}")]
    DuplicateMerchantId(String),
    /// Two or more `merchant_clients` entries name distinct `merchant_id`s,
    /// but `deployment.legal_entity` is not configured (RFC-0009 § 6, boot rule 1).
    #[error(
        "deployment.legal_entity is required when two or more merchants are configured \
         (merchants: {merchant_ids:?}); the configuration has not declared whose money it collects"
    )]
    MerchantsWithoutLegalEntity {
        /// Distinct `merchant_id`s configured on this deployment.
        merchant_ids: Vec<String>,
    },
    /// A merchant's `legal_entity` is missing (when two or more merchants are
    /// configured) or does not match `deployment.legal_entity.id`
    /// (RFC-0009 § 6, boot rule 2).
    ///
    /// The single-merchant case this variant also covers is deliberately
    /// **stricter** than RFC-0009 § 6 rule 3: a lone merchant that names a
    /// `legal_entity` while `deployment` declares none is refused, not
    /// accepted, so a deployment can never collect money for an entity it has
    /// not declared. The message renders `deployment_legal_entity` as `<none>`
    /// in that case rather than claiming a mismatch against a value that does
    /// not exist.
    #[error(
        "merchant {merchant_id} has legal_entity {}, expected deployment.legal_entity {}: a \
         deployment collects money for one legal entity, and a merchant that is not it cannot \
         share the deployment's rail accounts until phase B gives it its own",
        or_none(merchant_legal_entity),
        or_none(deployment_legal_entity)
    )]
    MerchantOfAnotherLegalEntity {
        /// The `merchant_id` whose `legal_entity` is missing or mismatched.
        merchant_id: String,
        /// The `legal_entity` declared on the merchant, if any.
        merchant_legal_entity: Option<String>,
        /// The `deployment.legal_entity.id` configured on the deployment, if any.
        deployment_legal_entity: Option<String>,
    },
    /// ADR-0010: `private_key_jwt` with no key can never authenticate, so
    /// booting with an empty or missing JWK set is exactly as pointless as
    /// booting with none configured at all. See
    /// `oauth::jwks_has_at_least_one_key` for the exact shapes this
    /// rejects.
    #[error("merchant client {0} has an empty or missing JWK set")]
    EmptyMerchantJwks(String),
    /// A `merchant_clients[].cose_keys` entry that is not a usable Ed25519
    /// public key, or whose `label` breaks its rule (VP-2).
    ///
    /// Fatal at boot, not skipped with a warning: a key dropped silently is a
    /// merchant whose every signed request answers `401` with nothing in the
    /// server's log connecting the two, and a key that parsed wrongly could be
    /// someone else's. `index` is the entry's position in this client's list,
    /// counted from 0, because the value itself may be the malformed part and
    /// is not echoed (it is public, but a 400-character paste is no help in a
    /// boot log). See [`oauth::CoseKey::verify_key`] for the rules.
    #[error("merchant client {client_id} cose_keys[{index}]: {reason}")]
    MalformedCoseKey {
        /// The registration the entry belongs to.
        client_id: String,
        /// The entry's position, from 0.
        index: usize,
        /// Which rule it broke.
        reason: &'static str,
    },
    /// One Ed25519 key registered twice — by two merchants, or twice by one.
    ///
    /// Refused because the signed transport resolves a verified key's
    /// thumbprint to exactly one merchant: with a key shared, one signature
    /// would authenticate as either tenant, and nothing downstream could tell
    /// which was meant. The same reason [`Self::DuplicateMerchantId`] and
    /// [`Self::DuplicatePublishableKey`] exist for their identifiers. The
    /// thumbprint (RFC 9679, lowercase hex) is named rather than the key: it is
    /// what a verified request records and what a log line carries, and it is
    /// the same whichever way the value was spelled.
    #[error(
        "COSE key with thumbprint {thumbprint} is registered by both merchant client {first} \
         and merchant client {second}"
    )]
    DuplicateCoseKey {
        /// The key's RFC 9679 thumbprint, lowercase hex.
        thumbprint: String,
        /// The `client_id` that registered it first, in file order.
        first: String,
        /// The `client_id` that registered it again (the same one, if the
        /// duplicate is within a single list).
        second: String,
    },
    /// ADR-0010 drops the device-authorization grant and refresh tokens for
    /// `/v1` outright — a merchant client may declare `client_credentials`
    /// and nothing else.
    #[error(
        "merchant client {client_id} declares grant type {grant:?}, only client_credentials is allowed"
    )]
    DisallowedMerchantGrant {
        client_id: String,
        grant: oauth::GrantType,
    },
    /// ADR-0010: a merchant client whose `allowed_audiences` omits
    /// [`oauth::MERCHANT_AUDIENCE`] can never hold a usable `/v1` token, and
    /// neither of the two ways it fails names the cause:
    ///
    /// - The client requests `audience=vpay:v1` (what both SDKs send by
    ///   default): `authkestra_op`'s `handle_client_credentials` checks the
    ///   requested audience against `allowed_audiences` and answers
    ///   `invalid_target` — an error about a *request* for what is really a
    ///   server-side registration defect.
    /// - The client omits `audience` (the SDKs make it configurable): the
    ///   same handler falls back to `aud = client_id`, so the token endpoint
    ///   returns `200` and every subsequent `/v1` call is rejected by
    ///   the OP's audience check as a bare `401` with no
    ///   diagnostic — the worse of the two, because it looks like a
    ///   credential problem and is not.
    ///
    /// Refusing to boot is the only place this is cheap to see.
    ///
    /// A named field rather than a tuple variant only because the message
    /// interpolates [`oauth::MERCHANT_AUDIENCE`] itself — spelling the
    /// audience a second time in this string is exactly the drift the
    /// constant exists to prevent — and `thiserror` refuses to mix a
    /// positional format argument with a tuple variant's own `{0}`.
    #[error(
        "merchant client {client_id} does not list `{}` in allowed_audiences; \
         its /v1 tokens would be minted for the wrong audience (ADR-0010)",
        oauth::MERCHANT_AUDIENCE
    )]
    MerchantMissingV1Audience { client_id: String },
    /// `dashboard.merchant_id` (or, with `human_login` served,
    /// `dashboard_client.merchant_id`) names a tenant no `merchant_clients`
    /// entry registers.
    ///
    /// Fatal, and it is the whole reason [`console::Dashboard::merchant_id`] is
    /// checked rather than merely stored. A `/dash/v1` bound to an
    /// unregistered tenant is not a broken deployment that announces itself:
    /// every query filters by a `merchant_id` no row carries, so the payments
    /// list is *empty* and the detail read is a *404* — which is exactly what
    /// a real merchant with no payments looks like. An operator who mistyped a
    /// tenant would be told nothing at all, by a screen designed to say "no
    /// payments yet".
    ///
    /// Checked against the registered `merchant_clients[].merchant_id`
    /// values because that is the only enumeration of tenants that exists —
    /// ADR-0003 keeps merchants in YAML and there is no `merchants` table
    /// (migration `0003`'s comment).
    #[error(
        "dashboard is bound to merchant_id `{merchant_id}`, which no merchant_clients entry \
         registers; /dash/v1 would read a tenant that does not exist"
    )]
    DashboardUnknownMerchant {
        /// The `merchant_id` it named.
        merchant_id: String,
    },

    /// `dashboard` and `dashboard_client` both configured and naming different
    /// tenants (VPA-3).
    ///
    /// Fatal: `/dash/v1` reads exactly one tenant, and a console key and a staff
    /// session that each carried their own would be two answers to one
    /// question, decided by whichever credential a request happened to hold.
    #[error(
        "dashboard.merchant_id `{dashboard}` and dashboard_client.merchant_id `{client}` differ; \
         /dash/v1 reads one tenant, so name the same one in both"
    )]
    DashboardTenantMismatch {
        /// `dashboard.merchant_id`.
        dashboard: String,
        /// `dashboard_client.merchant_id`.
        client: String,
    },

    /// A `human_login` dashboard client declares no `redirect_uris`
    /// (`docs/flows/dashboard-auth.md`): authorization-code + PKCE needs
    /// somewhere to redirect back to; a client that can never redirect can
    /// never complete a login.
    #[error("dashboard client {0} declares no redirect_uris")]
    DashboardMissingRedirectUri(String),

    /// A **merchant** registration lists the dashboard client's own id in
    /// `allowed_audiences`.
    ///
    /// This is a privilege boundary, not tidiness. `handle_client_credentials`
    /// honours a *requested* audience whenever `allowed_audiences` permits
    /// it, so a merchant registration carrying that value lets that merchant
    /// post `audience=<dashboard client id>` to `/v1/oauth/token` and receive
    /// a token the `/dash/v1` bearer validator's audience check accepts. The
    /// two surfaces exist to be different credentials (ADR-0008: the dashboard
    /// never holds a merchant key), and one YAML line would have made them the
    /// same one.
    ///
    /// Checked at whole-document scope because the forbidden value is the
    /// dashboard client's own `client_id`, which one registration cannot know.
    /// `/dash/v1` refuses such a token a second time anyway (a
    /// `client_credentials` token carries no merchant claim) but a boundary that
    /// depends on one check is a boundary one edit removes.
    #[error(
        "merchant client {client_id} lists `{audience}` in allowed_audiences; that is the \
         dashboard client's own id, which is the audience of every /dash/v1 staff token, and a \
         merchant credential must never be able to mint one (ADR-0008, ADR-0017)"
    )]
    MerchantClaimsDashboardAudience {
        /// The merchant registration that claimed it.
        client_id: String,
        /// The value it claimed — the dashboard client's `client_id`. Never a
        /// secret: it is a public client identifier published in the
        /// deployment's own YAML.
        audience: String,
    },

    /// `staff_auth` is configured and one of its two secrets is not
    /// ([ADR-0017](../../../../docs/adr/0017-staff-authentication.md)).
    ///
    /// Fatal in every deployment. The `staff_auth` block is the whole switch for
    /// serving a password and TOTP sign-in (`auth.methods` permits
    /// `human_login`, ADR-0037), and a login that cannot hash a password or seal
    /// a TOTP seed is a door an operator believes exists. (Until VPA-3 this was
    /// fatal in livemode alone, because the block was always present; now that
    /// writing it is the switch, a sandbox has no reason to write it half.) The
    /// message names the field and never a value.
    #[error(
        "staff_auth.{field} is required: without it no staff member can sign in, and the \
         human_login method would be a door nobody can use (ADR-0017, ADR-0037)"
    )]
    StaffAuthSecretMissing {
        /// `password_pepper` or `totp_encryption_key`.
        field: String,
    },

    /// A `staff_auth.sso` value is unusable. `reason` is chosen by the check
    /// and never by anything a file contains; the value itself is never
    /// echoed, because one of the fields is a secret and the others do not
    /// need it to be found.
    #[error("staff_auth.sso.{field} is not usable: {reason}")]
    StaffSsoMalformed {
        /// Which field.
        field: &'static str,
        /// Which rule it broke.
        reason: &'static str,
    },

    /// `staff_auth.sso` lists neither an accepted `acr` nor an accepted `amr`
    /// (ADR-0019 § R1 for the `oidc` kind, taken by ADR-0030).
    ///
    /// Fail closed: an id_token is accepted only if it proves a second
    /// factor, and a block with no rule for what proves one cannot say. Either
    /// list may be empty as long as the other is not.
    #[error(
        "staff_auth.sso lists neither accepted_acr nor accepted_amr: an id_token is accepted \
         only if it proves a second factor, and this block names no way to tell (ADR-0030)"
    )]
    StaffSsoNoSecondFactorRule,

    /// A `service_clients` entry holds no capability.
    ///
    /// Fatal: a service that may call nothing is a registration somebody
    /// believes does something. The capability list is the whole of what a
    /// service key is worth (`/svc/v1` refuses a service key that lacks the
    /// capability a route needs), and it is deployment configuration only —
    /// no HTTP route can grant one (VP-6a).
    #[error(
        "service client {client_id} declares no capabilities; a service key that may call \
         nothing is refused rather than registered"
    )]
    ServiceClientWithoutCapability {
        /// The registration.
        client_id: String,
    },

    /// A `service_clients` entry holds no `cose_keys`: nothing could ever
    /// authenticate as it.
    #[error("service client {client_id} declares no cose_keys; nothing could sign as it")]
    ServiceClientWithoutKey {
        /// The registration.
        client_id: String,
    },

    /// A service client holds `console_pairing` and the deployment has no
    /// `dashboard`: pairing binds a person to `dashboard.merchant_id`, so
    /// without one there is no tenant to bind them to.
    #[error(
        "service client {client_id} holds `console_pairing` but no `dashboard` is configured: \
         a paired console key is bound to dashboard.merchant_id"
    )]
    ConsolePairingWithoutDashboard {
        /// The registration.
        client_id: String,
    },

    /// ADR-0010: vpay stores no client secret, in any form — a merchant
    /// authenticates only with a signature from a registered key. A config
    /// that carries a secret is refused outright rather than the secret being
    /// silently dropped as an unknown field.
    #[error("OAuth client {0} declares a client_secret; vpay stores none (see ADR-0010)")]
    ClientSecretPresent(String),

    /// `docs/flows/webhooks.md`: an endpoint's `id` is what every
    /// `webhook_deliveries` row stores (migration 0022) and what a runbook
    /// names, so an empty one is a delivery history nobody can attribute.
    ///
    /// The message names the client and the endpoint's *position*, because
    /// there is nothing else to name it by — its id is the missing value.
    #[error(
        "merchant client {client_id} declares a webhook endpoint at position {index} with an \
         empty `id`"
    )]
    WebhookEndpointMissingId {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// Zero-based position in `webhooks:`.
        index: usize,
    },
    /// Two of one merchant's endpoints share an `id`.
    ///
    /// Fatal rather than deduplicated: `webhook_deliveries` is unique on
    /// `(event_id, endpoint_id)`, so the second endpoint's insert is
    /// swallowed by the fan-out's `ON CONFLICT DO NOTHING` and *one* of the
    /// two URLs silently never receives anything — with which one depending
    /// on iteration order. Across two merchants the same id is legal and
    /// normal: the index is already merchant-scoped through `event_id`.
    #[error("merchant client {client_id} declares two webhook endpoints with id `{endpoint_id}`")]
    DuplicateWebhookEndpointId {
        /// The registration the duplicate is in.
        client_id: String,
        /// The id declared twice.
        endpoint_id: String,
    },
    /// An endpoint's `id` is longer than `webhook_deliveries.endpoint_id`'s
    /// `endpoint_id_length` CHECK will accept (migration 0022: 1–64
    /// characters).
    ///
    /// Refused at boot rather than left to Postgres, because of *where* the
    /// database would refuse it: the insert happens inside the fan-out's
    /// per-event transaction, long after the deployment came up healthy. The
    /// event then stays `fanout_state = 'pending'` forever and every pass
    /// re-raises the same failure — a merchant silently receives nothing,
    /// with nothing in the boot log to connect it to. The one place this is
    /// cheap to see is the boot that introduced it.
    ///
    /// The bound is characters, not bytes, because `char_length` is what the
    /// CHECK counts.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` has an id of \
         {length} characters; webhook_deliveries.endpoint_id accepts 1 to {max} \
         (migration 0022)"
    )]
    WebhookEndpointIdTooLong {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The over-long id, as written. Not a secret — it is the string
        /// every delivery row and every runbook query names.
        endpoint_id: String,
        /// Its length in characters.
        length: usize,
        /// The CHECK's ceiling, interpolated so this message and
        /// `config::WEBHOOK_ENDPOINT_ID_CHARS` cannot drift.
        max: usize,
    },
    /// An endpoint declares a blank `url`.
    ///
    /// A separate variant from [`Self::WebhookUrlTooLong`] because it is a
    /// different mistake with a different fix — a `url:` key whose value was
    /// lost, rather than one that is too long — and because a blank URL is
    /// otherwise invisible under `livemode: false`, where
    /// [`validate_host`] returns `Ok` without looking at the string at all.
    #[error("merchant client {client_id}'s webhook endpoint `{endpoint_id}` declares no url")]
    WebhookUrlMissing {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
    },
    /// An endpoint's `url` is longer than `webhook_deliveries.url`'s
    /// `url_length` CHECK will accept (migration 0022: 1–2048 characters).
    ///
    /// Refused at boot for exactly [`Self::WebhookEndpointIdTooLong`]'s
    /// reason. The URL is **not** interpolated: at over 2048 characters it
    /// would bury the rest of the boot log, and the endpoint id is what an
    /// operator needs to find the line to fix.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` has a url of \
         {length} characters; webhook_deliveries.url accepts 1 to {max} (migration 0022)"
    )]
    WebhookUrlTooLong {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
        /// The URL's length in characters.
        length: usize,
        /// The CHECK's ceiling, interpolated so this message and
        /// `config::WEBHOOK_URL_CHARS` cannot drift.
        max: usize,
    },
    /// An endpoint's `url` is not a URL.
    ///
    /// [`validate_webhook_url`] asks two questions of an already-parsed URL
    /// and cannot be asked anything about a string that is not one: under
    /// `livemode: false` it does not look at the URL at all, and a livemode
    /// `https://` with nothing after it satisfies its scheme test. Both
    /// would boot and then fail once, per attempt, per event, inside the
    /// delivery handler — where the only record is a `webhook_deliveries`
    /// row that walks the retry ladder to `exhausted`. So the parse itself
    /// is a boot rule, in both deployments.
    ///
    /// `reason` is [`url::ParseError`]'s own text (`empty host`, `relative
    /// URL without a base`, ...), which names the defect more precisely than
    /// this crate could restate it.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` declares a url that \
         is not a URL: {reason}"
    )]
    WebhookUrlUnparseable {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
        /// `url::ParseError`'s `Display`.
        reason: String,
    },
    /// An endpoint's `url` carries `user:password@` userinfo.
    ///
    /// Refused rather than stripped or passed through. `reqwest` turns
    /// userinfo into an `Authorization: Basic` header on every attempt, so
    /// the URL a delivery is aimed at would also be a credential store — one
    /// that is copied verbatim into `webhook_deliveries.url` on every row
    /// (migration 0022 denormalises it for forensics), read back by
    /// `GET /__admin/requests`-style tooling and printed by
    /// `EndpointRegistry`'s `Debug`, none of which redact it because none of
    /// them can know it is there. `vpay_worker::webhooks::Endpoint`'s
    /// hand-written `Debug` redacts `secrets` and deliberately keeps `url`
    /// visible, which is only safe if a URL is never a secret.
    ///
    /// Neither the username nor the password is named in the message, for
    /// [`Self::MissingProviderSetting`]'s reason.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` declares a url with \
         embedded credentials; a webhook URL is stored, logged and printed in full and must \
         never be a secret"
    )]
    WebhookUrlHasCredentials {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
    },
    /// An endpoint's `url` names no host, in **either** deployment.
    ///
    /// Reachable for a scheme that permits it — `file:///…`, `mailto:…` —
    /// which parses cleanly and has nowhere to POST to. Checked before
    /// [`validate_webhook_url`], so the message says *that* rather than the
    /// `InsecureHost` the scheme rule would answer with a moment later.
    ///
    /// **Not a livemode rule**, and it used to be — which meant a sandbox
    /// deployment could boot with `mailto:ops@example` as a webhook endpoint
    /// and discover it as a delivery walking the retry ladder to
    /// `exhausted`. A URL with no host is not a policy choice about live
    /// money; it is a value nothing can ever be delivered to, exactly like
    /// the migration-0022 length bounds a few lines above it.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` declares a url with \
         no host, which nothing can be delivered to"
    )]
    WebhookUrlMissingHost {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
    },
    /// A livemode signing secret is shorter than
    /// `config::MIN_LIVEMODE_WEBHOOK_SECRET_BYTES`.
    ///
    /// HMAC-SHA256 keys shorter than the hash's 32-byte output add no
    /// security over a 32-byte one and are what makes an offline guessing
    /// attack cheap — and whoever recovers this key can *forge* a
    /// `payment_intent.succeeded` that a merchant's handler will believe and
    /// ship goods against. The floor is on the **resolved** value, because
    /// that is what is handed to HMAC: [`Self::LiteralSecret`] already
    /// answers "was it written as a `${VAR}`?", and a `${VAR}` holding `a`
    /// satisfies that rule completely.
    ///
    /// Livemode only, for the reason `sandbox-literal-secret.yml` exists: a
    /// sandbox deployment's webhooks carry no money and its secrets are
    /// throwaway strings in a compose file. The non-blank rule
    /// ([`Self::EmptyWebhookSecret`]) still applies there.
    ///
    /// The *value* never appears, and neither does any prefix of it — only
    /// its length, which is the number an operator needs to fix it.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` declares a livemode \
         signing secret of {length} bytes at position {index}; at least {min} are required"
    )]
    WeakWebhookSecret {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
        /// Zero-based position within `secrets:`.
        index: usize,
        /// The resolved secret's length in bytes.
        length: usize,
        /// The floor, interpolated so this message and
        /// `config::MIN_LIVEMODE_WEBHOOK_SECRET_BYTES` cannot drift.
        min: usize,
    },
    /// An endpoint declares no signing secret, or more than two.
    ///
    /// Zero is refused because `vpay_worker::webhooks` will not send an
    /// unsigned webhook — a receiver may not act on one — so an endpoint
    /// with no secret is an endpoint that silently receives nothing. More
    /// than two is refused because every secret is another `v1=` on every
    /// delivery, and a third means a rotation nobody finished: the old
    /// secret is still live and still unrevoked.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` declares {count} signing \
         secrets; exactly one, or two during a rotation"
    )]
    WebhookSecretCount {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
        /// How many `secrets:` entries were found.
        count: usize,
    },
    /// A secret is present but blank.
    ///
    /// Separate from [`Self::WebhookSecretCount`] because it is a different
    /// mistake with a different fix: `secrets: [""]`, or a list item that
    /// lost its value, HMACs to a perfectly well-formed signature that
    /// anyone else can also produce. The *value* never appears in the
    /// message, for the same reason [`Self::MissingProviderSetting`]'s does
    /// not.
    #[error(
        "merchant client {client_id}'s webhook endpoint `{endpoint_id}` declares an empty signing \
         secret at position {index}"
    )]
    EmptyWebhookSecret {
        /// The registration the endpoint belongs to.
        client_id: String,
        /// The endpoint's `id`.
        endpoint_id: String,
        /// Zero-based position within `secrets:`.
        index: usize,
    },

    /// Two merchants — or one merchant twice — declare the same publishable
    /// key.
    ///
    /// Fatal rather than first-wins. `vpay_api::ResourceConfig` resolves a
    /// publishable key to exactly one `merchant_id` and the browser surface
    /// then requires the intent it was handed to belong to *that* tenant, so
    /// a shared key means one of the two merchants' payers silently get a
    /// uniform 404 on every confirm — with which merchant depending on
    /// iteration order. It is the same failure `DuplicateMerchantId` refuses
    /// for the same reason: a tenancy boundary with two answers is not a
    /// boundary.
    ///
    /// The key itself is named in the message. It is not secret (see
    /// [`oauth::MerchantClient::publishable_keys`]), and it is the string an
    /// operator has to search the file for.
    #[error(
        "duplicate publishable key `{key}` (declared by merchant clients {first} and {second})"
    )]
    DuplicatePublishableKey {
        /// The key declared twice.
        key: String,
        /// The `client_id` that declared it first.
        first: String,
        /// The `client_id` that declared it again — the same value when one
        /// registration lists it twice.
        second: String,
    },
    /// A publishable key is not shaped like one.
    ///
    /// The shape is `pk_test_…`/`pk_live_…` plus 16–64 characters of
    /// `[A-Za-z0-9]` — Stripe's own spelling, which is what makes a merchant
    /// able to tell at a glance which of the credentials on their page is
    /// which. Refused at boot rather than at request time because a malformed
    /// key is not something a payer can do anything about: it resolves to no
    /// merchant, so every browser call against it is a 404 that names nothing
    /// and no log line connects to the typo in the YAML.
    ///
    /// The rule is the *deployment's*, not a rail's or a merchant's, so there
    /// is no environment branch here — a `pk_test_` key is legal in a livemode
    /// deployment's file only in the sense that
    /// [`Self::PublishableKeyLivemodeMismatch`] refuses it a moment later,
    /// for a different and more specific reason.
    #[error(
        "merchant client {client_id} declares a malformed publishable key `{key}`; expected \
         `pk_test_` or `pk_live_` followed by 16 to 64 characters of [A-Za-z0-9]"
    )]
    MalformedPublishableKey {
        /// The registration the key belongs to.
        client_id: String,
        /// The key as written.
        key: String,
    },
    /// A publishable key's `test`/`live` marker contradicts
    /// `deployment.livemode`.
    ///
    /// **Not an environment branch** (ADR-0003): nothing in vpay behaves
    /// differently because a key says `live`. The marker is a *label a human
    /// reads*, and the whole value of the label is that it is never wrong —
    /// a `pk_test_` key served by a livemode deployment is a merchant
    /// pasting what they believe is a sandbox credential into a page that
    /// takes real money, and a `pk_live_` key in a sandbox is the same
    /// mistake pointing the other way. Both are visible only here; at
    /// runtime either one authenticates perfectly.
    ///
    /// Refusing to boot is the cheap moment to see it, and it is the same
    /// argument [`Self::MerchantMissingV1Audience`] makes.
    #[error(
        "merchant client {client_id} declares publishable key `{key}` under \
         deployment.livemode: {livemode}; a `pk_live_` key belongs to a livemode deployment and \
         a `pk_test_` key to a sandbox one"
    )]
    PublishableKeyLivemodeMismatch {
        /// The registration the key belongs to.
        client_id: String,
        /// The key as written.
        key: String,
        /// What `deployment.livemode` actually says, so the message names
        /// both halves of the contradiction.
        livemode: bool,
    },

    /// `checkout.public_base_url` is not a URL vpay can mint a payer link
    /// from.
    ///
    /// One variant with a `&'static str` reason rather than six, following
    /// [`Self::MissingProviderSetting`]'s `section`: the reason is chosen by
    /// the check itself and never by anything a file contains, so it cannot
    /// name a defect that does not exist, and the six shapes
    /// (`validate_checkout_base_url`) are all "this string cannot be the
    /// origin of a page".
    ///
    /// Refused at boot rather than when a session is created, because the
    /// failure would otherwise be a `500` on a merchant's `POST
    /// /v1/checkout/sessions` — an error about *their* request for what is a
    /// deployment defect — long after the deploy that introduced it.
    ///
    /// The URL is named because it is not a secret (userinfo, which would
    /// be, is one of the shapes this refuses outright) and it is the line an
    /// operator has to edit.
    #[error("checkout.public_base_url `{url}` is not usable: {reason}")]
    MalformedCheckoutBaseUrl {
        /// The value as written.
        url: String,
        /// Which of `validate_checkout_base_url`'s rules it broke.
        reason: &'static str,
    },
    /// A `checkout.rail_icons` entry that cannot be handed to a payer's app.
    /// The key is named, never the URL: it is the line to edit, and a
    /// reason says which rule the value broke.
    #[error("checkout.rail_icons.{key} is not usable: {reason}")]
    MalformedRailIcon {
        /// The rail code or method type the entry is for.
        key: String,
        /// Which of `validate_rail_icons`'s rules it broke.
        reason: &'static str,
    },
    /// `checkout.public_base_url` is `http://` under
    /// `deployment.livemode: true`.
    ///
    /// Its own variant rather than a [`Self::MalformedCheckoutBaseUrl`]
    /// reason, for [`Self::PublishableKeyLivemodeMismatch`]'s reason: this is
    /// deployment *policy*, not a shape defect, and the fix is different
    /// (terminate TLS in front of the checkout app, or correct `livemode`)
    /// from the fix for a malformed URL.
    ///
    /// It matters more here than for most hosts: every payer link vpay mints
    /// is `{public_base_url}/c/{cs_id}#{client_secret}`, so a plaintext base
    /// URL is a live payer credential sent in clear over the network on every
    /// checkout — the one thing a URL fragment's own protection cannot help
    /// with.
    #[error(
        "checkout.public_base_url `{url}` is not https under deployment.livemode: true; every \
         payer link vpay mints carries a session credential in its fragment"
    )]
    InsecureCheckoutBaseUrl {
        /// The value as written.
        url: String,
    },
    /// A `merchant_clients[].display_name` is not a name a payer can be
    /// shown.
    ///
    /// One variant with a `&'static str` reason rather than two, following
    /// [`Self::MalformedCheckoutBaseUrl`]: the reason is chosen by the check
    /// and never by anything a file contains.
    ///
    /// Refused at boot rather than truncated at render time. The value is
    /// painted into "Pay {merchant}" on a phone-sized page, so the failure it
    /// prevents is cosmetic rather than dangerous — but it is a *payer's*
    /// first impression of a merchant they are about to hand money to, and an
    /// operator who typed a paragraph into this field wants to hear about it
    /// on the deploy that introduced it rather than from a merchant's
    /// customer.
    ///
    /// The value is echoed because it is not a secret — it is rendered to
    /// every payer of this merchant by construction — and because it is the
    /// line an operator has to edit.
    #[error("merchant client {client_id} declares display_name `{display_name}`: {reason}")]
    MalformedDisplayName {
        /// The registration the name belongs to.
        client_id: String,
        /// The value as written.
        display_name: String,
        /// Which of `validate_display_name`'s rules it broke.
        reason: &'static str,
    },
    /// A `providers[].display_name.{en,fr}` is blank or too long — the same
    /// two rules [`Self::MalformedDisplayName`] enforces on a merchant's
    /// name, applied to a rail's, and its own variant rather than a shared
    /// one for the same reason `checkout_sessions`' two 404 nouns stay two
    /// constants: `client_id` there is a merchant's, `code` here is a rail's,
    /// and collapsing the two would make a future field rename on one
    /// silently rename the other's error too.
    #[error("provider {code} declares display_name.{language} `{display_name}`: {reason}")]
    MalformedProviderDisplayName {
        /// The rail the name belongs to.
        code: String,
        /// `"en"` or `"fr"` — which half of [`crate::config::RailDisplayName`]
        /// broke.
        language: &'static str,
        /// The value as written.
        display_name: String,
        /// Which of `validate_provider_display_name`'s rules it broke.
        reason: &'static str,
    },
    /// A `merchant_clients[].checkout_origins` entry is not an origin.
    ///
    /// An **origin** is a scheme, a host and optionally a port — nothing
    /// else. `frame-ancestors` (D4) matches origins, so a path, a query, a
    /// fragment or a trailing slash in this list is at best ignored by the
    /// browser and at worst turns the whole source-expression into one the
    /// browser drops, which fails *open* in the direction that matters:
    /// the merchant's site stops being able to frame the page, and the
    /// operator has no error to read.
    ///
    /// Refused at boot for [`Self::MalformedCheckoutBaseUrl`]'s reason, and
    /// one more: nothing at request time can tell a mistyped origin from a
    /// site that simply is not allowed, so the only symptom would be a payer
    /// seeing an empty iframe.
    #[error(
        "merchant client {client_id} declares checkout origin `{origin}`, which is not an \
         origin: {reason}"
    )]
    MalformedCheckoutOrigin {
        /// The registration the entry belongs to.
        client_id: String,
        /// The entry as written.
        origin: String,
        /// Which of `validate_checkout_origins`' rules it broke.
        reason: &'static str,
    },
    /// A `merchant_clients[].checkout_origins` entry is an origin, but not
    /// the *canonical spelling* of one.
    ///
    /// `https://Shop.example`, `https://shop.example:443` and
    /// `https://shöp.example` are all origins a human would call correct, and
    /// all three are silently dropped by the checkout app's own filter
    /// (`frontends/apps/checkout/src/lib/origins.ts`), which compares each
    /// entry against `URL.origin` — the browser's canonical, ASCII,
    /// default-port-elided form. The merchant then gets
    /// `frame-ancestors 'none'`, their site cannot frame the page, and there
    /// is no error anywhere: the list loaded, the route answered `200`, and
    /// one member of it quietly did not count.
    ///
    /// Its own variant rather than a [`Self::MalformedCheckoutOrigin`]
    /// reason, because the useful thing to say is not *which rule* but *what
    /// to write instead* — and that is a value, which a `&'static str` reason
    /// cannot carry. The fix is always the same edit: replace the entry with
    /// [`Self::NonCanonicalCheckoutOrigin::canonical`].
    ///
    /// Refused rather than normalised on load. Normalising would make the
    /// configuration file and the running policy two different documents, and
    /// the next person to read the YAML would see a spelling vpay is not
    /// using. `docs/reference/vpay-config.md` says the same about why nothing
    /// else here rewrites what an operator wrote.
    #[error(
        "merchant client {client_id} declares checkout origin `{origin}`, which is not the \
         canonical spelling a browser compares against; write `{canonical}` instead"
    )]
    NonCanonicalCheckoutOrigin {
        /// The registration the entry belongs to.
        client_id: String,
        /// The entry as written.
        origin: String,
        /// What `url::Origin::ascii_serialization` makes of it — the exact
        /// text the entry has to be replaced with.
        canonical: String,
    },
    /// A `checkout_origins` entry is `http://` under
    /// `deployment.livemode: true`.
    ///
    /// Separate from [`Self::MalformedCheckoutOrigin`] for
    /// [`Self::InsecureCheckoutBaseUrl`]'s reason. `http://localhost:3000` is
    /// exactly right for a merchant developing against a sandbox and exactly
    /// wrong for one taking real money: an embedded checkout framed by a
    /// plaintext page is a page an active network attacker can rewrite before
    /// the iframe is ever created.
    #[error(
        "merchant client {client_id} declares checkout origin `{origin}` under \
         deployment.livemode: true; a livemode origin must be https"
    )]
    InsecureCheckoutOrigin {
        /// The registration the entry belongs to.
        client_id: String,
        /// The entry as written.
        origin: String,
    },
    /// A `merchant_clients[].invoices.success_url` or `.cancel_url` is not a
    /// URL a payer's browser may be forwarded to (issue #91, D2).
    ///
    /// Refused at **boot** rather than at request time, which is the whole
    /// point of the key existing: the value's job is to save every `pay`
    /// request from repeating two constants, so a typo in it is a typo in
    /// every invoice this merchant ever raises. Caught at request time it
    /// would be a `400` on a route the merchant called correctly, blaming
    /// them for the operator's file.
    ///
    /// The shape rules are `validate_invoice_urls`', and they are the same
    /// rules `vpay_api::v1::checkout_sessions`' `checked_forward_url` applies
    /// to a URL sent on the request — scheme, length — plus the two a
    /// forwarding destination has no business carrying (embedded credentials,
    /// no host). A query string and a fragment are **allowed** here, unlike
    /// on [`Self::MalformedCheckoutBaseUrl`]: vpay appends nothing to this
    /// value, so `https://shop.example/thanks?order=1` is a legitimate
    /// destination.
    #[error(
        "merchant client {client_id} declares invoices.{param} `{url}`, which is not a URL a \
         payer may be forwarded to: {reason}"
    )]
    MalformedInvoiceUrl {
        /// The registration the value belongs to.
        client_id: String,
        /// `success_url` or `cancel_url` — which of the two is wrong.
        param: &'static str,
        /// The value as written.
        url: String,
        /// Which of `validate_invoice_urls`' rules it broke.
        reason: &'static str,
    },
    /// A `merchant_clients[].invoices` URL is `http://` under
    /// `deployment.livemode: true`.
    ///
    /// Separate from [`Self::MalformedInvoiceUrl`] for
    /// [`Self::InsecureCheckoutOrigin`]'s reason: `http://localhost:3000` is
    /// exactly right for a merchant developing against a sandbox and exactly
    /// wrong for one taking real money. The payer arrives at this URL
    /// carrying the outcome of a real payment, and a plaintext page is one an
    /// active network attacker rewrites before the payer reads it.
    #[error(
        "merchant client {client_id} declares invoices.{param} `{url}` under \
         deployment.livemode: true; a livemode forwarding URL must be https"
    )]
    InsecureInvoiceUrl {
        /// The registration the value belongs to.
        client_id: String,
        /// `success_url` or `cancel_url`.
        param: &'static str,
        /// The value as written.
        url: String,
    },
    /// Two merchants — or one merchant twice — declare the same checkout
    /// origin.
    ///
    /// Fatal rather than first-wins, and for a sharper reason than
    /// [`Self::DuplicatePublishableKey`]'s. An origin is what
    /// `frame-ancestors` is derived from, and the checkout app looks the list
    /// up **by publishable key**: two merchants sharing an origin means
    /// whichever of them a payer's key names decides whether the other's site
    /// may frame the page. That is a security answer with two values
    /// depending on iteration order.
    ///
    /// One merchant listing it twice is the same variant with `first ==
    /// second`, because it is the same mistake and the same fix: delete a
    /// line.
    #[error(
        "duplicate checkout origin `{origin}` (declared by merchant clients {first} and \
         {second})"
    )]
    DuplicateCheckoutOrigin {
        /// The origin declared twice.
        origin: String,
        /// The `client_id` that declared it first.
        first: String,
        /// The `client_id` that declared it again — the same value when one
        /// registration lists it twice.
        second: String,
    },
    /// A merchant declares `checkout_origins` but the deployment has no
    /// `checkout.public_base_url`.
    ///
    /// The list only means anything relative to a page: it is the set of
    /// sites allowed to *frame* `{checkout.public_base_url}/e/{cs_id}`. With
    /// no base URL there is no such page — `POST /v1/checkout/sessions`
    /// answers `checkout_not_configured` — so the origins describe permission
    /// to embed something that cannot exist.
    ///
    /// Fatal rather than ignored, because the two shapes are
    /// indistinguishable from outside and only one of them is intended: an
    /// operator who wrote the origins believes embedding works. The opposite
    /// pairing — a base URL with no origins anywhere — is **legal and
    /// normal**: it is a deployment that serves hosted checkout only, which
    /// needs no `frame-ancestors` beyond `'none'`.
    #[error(
        "merchant client {client_id} declares checkout_origins but the deployment sets no \
         checkout.public_base_url; there is no page for those origins to frame"
    )]
    CheckoutOriginsWithoutBaseUrl {
        /// The registration that declares them.
        client_id: String,
    },

    /// A configured provider's adapter declares `supports_partial_refunds`
    /// without `supports_refunds` — the one rule
    /// `vpay_provider::Capabilities::is_coherent` encodes, and the one
    /// migration 0002's `partial_refunds_imply_refunds` CHECK enforces on
    /// the `providers` table.
    ///
    /// **Not a rule about the YAML, despite living in this enum.** A
    /// capability set is a property of an adapter's *code* (ADR-0002):
    /// nothing an operator can write in `application.yml` makes a coherent
    /// rail incoherent, `Config::validate_all` does not run this check,
    /// and a provider that reaches it is a **linking** mistake — a binary
    /// that shipped with an adapter whose own capability table contradicts
    /// itself. The variant is in this enum rather than in `vpay-api` so that
    /// it inherits the one `Classify` impl below: what an operator needs to
    /// be told is "fix the deploy" (exit `78`), and the answer it replaced
    /// was the CHECK's exit `1`, which says "page someone" about a database
    /// that is working perfectly.
    ///
    /// The message names the constraint the way the migration, the
    /// database's own error text and `Capabilities::is_coherent`'s doc all
    /// name it, so one grep finds every layer with an opinion on it. Issue
    /// #61.
    #[error(
        "provider {code} declares incoherent capabilities: supports_partial_refunds without \
         supports_refunds, which breaks partial_refunds_imply_refunds (the rule \
         vpay_provider::Capabilities::is_coherent encodes, mirrored by the CHECK of that name \
         on the providers table)"
    )]
    IncoherentCapabilities {
        /// The `providers[].code` from the YAML — the entry to remove or the
        /// adapter to go and fix, which is the whole of what boot can say.
        code: String,
    },

    /// A configured provider's adapter declares
    /// `callback_url_mode: Registered` without `delivers_callbacks` — the
    /// rule `vpay_provider::Capabilities::callbacks_are_coherent` encodes
    /// (RFC-0013 § 8).
    ///
    /// A linking mistake, on [`Self::IncoherentCapabilities`]' exact terms,
    /// and a separate variant only because that one's message names the
    /// refund rule and its database CHECK: this rule has no column, because
    /// `callback_url_mode` is not persisted. What it prevents is a
    /// registration pass that would create an endpoint at a rail that never
    /// calls it.
    #[error(
        "provider {code} declares callback_url_mode: registered without delivers_callbacks; a \
         rail whose callback URL is registered with the account must be one that calls back \
         (the rule vpay_provider::Capabilities::callbacks_are_coherent encodes)"
    )]
    IncoherentCallbackMode {
        /// The `providers[].code` from the YAML.
        code: String,
    },

    /// `providers[].callbacks` is present on a rail whose adapter declares
    /// `CallbackUrlMode::PerRequest` (RFC-0013 § 2).
    ///
    /// Such a rail is told its callback URL on every submit
    /// (`X-Callback-Url`, `notif_url`) and the registration pass never asks
    /// it anything, so the block would do nothing — and a setting that does
    /// nothing is one somebody believes in. A **YAML** mistake, unlike
    /// [`Self::IncoherentCallbackMode`]: removing the block is the fix.
    #[error(
        "providers[{code}].callbacks is set, but {code} is told its callback URL on every \
         request and has no endpoint to register; remove the callbacks block"
    )]
    CallbacksOnPerRequestRail {
        /// The `providers[].code` from the YAML.
        code: String,
    },

    /// A configured provider's adapter declares a `callback_check` without
    /// `delivers_callbacks`: the rule
    /// `vpay_provider::Capabilities::callback_check_is_coherent` encodes
    /// (RFC-0014 § 2).
    ///
    /// A linking mistake on [`Self::IncoherentCallbackMode`]'s terms: a rail
    /// that never calls back has nothing to check, and a check declared on
    /// one would make boot ask for a secret nothing reads.
    #[error(
        "provider {code} declares a callback_check without delivers_callbacks; a rail whose \
         callbacks are checked must be one that calls back (the rule \
         vpay_provider::Capabilities::callback_check_is_coherent encodes)"
    )]
    IncoherentCallbackCheck {
        /// The `providers[].code` from the YAML.
        code: String,
    },

    /// A **livemode** deployment configures a rail whose adapter checks
    /// signatures (`CallbackCheck::Signature`), with no
    /// `credentials.callback_signing_secret` and without
    /// `callbacks.verify: off` (RFC-0014 § 6, built 2026-10-23).
    ///
    /// Booting it would accept every callback unverified on a rail that signs
    /// them, which is exactly what this check exists to stop: an anonymous
    /// POST pulling a live charge's poll forward. Test mode only warns. The
    /// message names the setting and the variable shape, never a value.
    #[error(
        "providers[{code}] signs its callbacks and this livemode deployment configures no \
         signing secret: set credentials.callback_signing_secret to a ${{VAR}} placeholder \
         holding the secret from the provider's dashboard, or state that this deployment \
         accepts unverified callbacks with callbacks: {{ verify: off }}"
    )]
    CallbackSigningSecretMissing {
        /// The `providers[].code` from the YAML.
        code: String,
    },

    /// A callback-signing setting on a rail whose adapter checks no
    /// signature: `credentials.callback_signing_secret` (or `_previous`), or
    /// `callbacks.verify: off` (RFC-0014 § 6).
    ///
    /// Nothing would read it, and a secret held for no reason is the thing
    /// RFC-0012 § 2 refused to hold; a setting that does nothing is one
    /// somebody believes in. A YAML mistake: remove the setting.
    #[error(
        "providers[{code}].{setting} is set, but {code}'s adapter checks no callback signature, \
         so nothing would read it; remove it"
    )]
    CallbackSigningSettingUnread {
        /// The `providers[].code` from the YAML.
        code: String,
        /// Which setting, by its path in the YAML: never its value.
        setting: &'static str,
    },

    /// `callbacks.verify: off` beside a configured signing secret
    /// (RFC-0014 § 6).
    ///
    /// The secret is checked whenever it is configured, so `off` would be an
    /// acknowledgement of something that does not happen. Refused rather
    /// than resolved either way, because both readings are somebody's
    /// mistake: remove `verify: off`, or the secret.
    #[error(
        "providers[{code}] configures credentials.callback_signing_secret and also says \
         callbacks: {{ verify: off }}; the secret is checked whenever it is set, so remove one \
         of the two"
    )]
    CallbackVerifyOffWithSecret {
        /// The `providers[].code` from the YAML.
        code: String,
    },

    /// `credentials.callback_signing_secret_previous` without a non-blank
    /// `credentials.callback_signing_secret`, on a rail whose adapter checks
    /// signatures (RFC-0014; added 2026-10-23 from its security review).
    ///
    /// A previous secret is the second key of a rotation. Alone, it is a
    /// rotation whose new key is missing (an unset or empty variable behind
    /// the current one, most often), and the deployment would go on accepting
    /// callbacks signed under a secret that is being retired, often because
    /// it leaked. Refused in both modes: set the current secret, or rename
    /// the previous one to it.
    #[error(
        "providers[{code}] configures credentials.callback_signing_secret_previous but no \
         credentials.callback_signing_secret (or a blank one); a previous secret is the old key \
         of a rotation, so set the current one too, or move the value to \
         credentials.callback_signing_secret"
    )]
    CallbackSigningPreviousWithoutCurrent {
        /// The `providers[].code` from the YAML.
        code: String,
    },

    /// A signing secret whose value begins or ends with whitespace, on a rail
    /// whose adapter checks signatures (RFC-0014; added 2026-10-23 from its
    /// security review).
    ///
    /// The HMAC key is the value's exact bytes, so `"hsk_…\n"` (a Secret
    /// created from a file that ends in a newline) is a different key from
    /// the provider's, and every genuine callback would be refused with
    /// nothing louder than a counter to say so. Refused rather than trimmed:
    /// the value is not this process's to rewrite, and whatever produced the
    /// newline will produce it again. A blank value is not this refusal: it
    /// is no secret at all. The message names the setting, never the value.
    #[error(
        "providers[{code}].{setting} begins or ends with whitespace (often a trailing newline \
         from the file the secret was created from); the signature is checked against the exact \
         value, so every genuine callback would be refused. Remove the whitespace from the \
         value"
    )]
    CallbackSigningSecretWhitespace {
        /// The `providers[].code` from the YAML.
        code: String,
        /// Which setting, by its path in the YAML: never its value.
        setting: &'static str,
    },

    /// `routing.weights[]` names a rail this file does not configure
    /// (RFC-0008, 2026-10-23 revision).
    ///
    /// Refused rather than ignored: a weight for a rail that is not there is
    /// usually a misspelt code, and the rail the operator meant would then
    /// be routed at the default weight without anyone knowing.
    #[error(
        "routing.weights names rail {rail}, which no providers[] entry configures; correct the \
         code or remove the entry"
    )]
    UnknownRoutingRail {
        /// The `rail` from the entry.
        rail: String,
    },

    /// `routing.weights[]` names a method type vpay does not know, or one
    /// ADR-0029 D12 reserves and nothing serves yet (`card`,
    /// `bank_transfer`).
    #[error(
        "routing.weights for rail {rail} names method type {method_type}, which {}; the method \
         types are mtn_wallet and orange_wallet",
        if *reserved { "is reserved and not built yet" } else { "vpay does not know" }
    )]
    UnknownMethodType {
        /// The `rail` from the entry.
        rail: String,
        /// The `method_type` as written.
        method_type: String,
        /// Whether it is one of `vpay_core::routing::RESERVED_METHOD_TYPES`.
        reserved: bool,
    },

    /// A `routing.weights[]` weight above `vpay_core::routing::MAX_WEIGHT`.
    #[error(
        "routing.weights for rail {rail} is {weight}; a weight is at most 1000 (and at least 0)"
    )]
    RoutingWeightTooLarge {
        /// The `rail` from the entry.
        rail: String,
        /// The weight as written.
        weight: u32,
    },

    /// Two `routing.weights[]` entries for the same rail and method type.
    /// Refused rather than last-wins: which of two weights an operator meant
    /// is not this file's to guess.
    #[error(
        "routing.weights has two entries for rail {rail}{}; keep one",
        method_type.as_deref().map(|t| format!(" and method type {t}")).unwrap_or_default()
    )]
    DuplicateRoutingWeight {
        /// The `rail` from the entries.
        rail: String,
        /// Their `method_type`, if they name one.
        method_type: Option<String>,
    },

    /// `routing.weights[]` names a method type the rail's **adapter** does not
    /// serve (`Capabilities::method_types`). Refused at boot, where the YAML
    /// meets the linked adapters (`vpay_api::boot::boot_seeds`): the weight
    /// could never apply, and an operator who wrote it believes it does.
    #[error(
        "routing.weights gives rail {rail} a weight for {method_type}, which {rail} does not \
         serve; remove the entry"
    )]
    RoutingWeightOnAnUnservedType {
        /// The `rail` from the entry.
        rail: String,
        /// The `method_type` from the entry.
        method_type: String,
    },

    /// An **enabled** rail whose adapter declares no payment-method type
    /// (`Capabilities::method_types_are_coherent`, ADR-0029 D6). A linking
    /// mistake on `IncoherentCapabilities`' terms: no payer choosing a
    /// network could ever be routed to the rail.
    #[error(
        "provider {code} is enabled, and its adapter serves no payment-method type \
         (Capabilities::method_types is empty), so no payer's choice can reach it"
    )]
    RailServesNoMethodType {
        /// The `providers[].code` from the YAML.
        code: String,
    },

    /// `webhooks.allow_private_targets: true` under
    /// `deployment.livemode: true`.
    ///
    /// **Not an environment branch** (ADR-0003), and the distinction is the
    /// same one [`Self::PublishableKeyLivemodeMismatch`] draws: the guard in
    /// `vpay_worker::ssrf` runs identically in both deployments and
    /// classifies every resolved address the same way. This flag changes one
    /// thing — the verdict on an address it classified as non-public — and
    /// that verdict is the whole of the protection.
    ///
    /// A livemode deployment that sets it is one where a merchant can name
    /// `https://169.254.169.254/latest/meta-data/…`, or the Postgres service,
    /// or any peer on the deployment's network, and have vpay POST a signed
    /// event body at it from the inside. The flag exists so the compose stack
    /// and the integration suite can deliver to their own private receivers
    /// (`compose.e2e.yml`'s `wiremock-webhook`); there is no deployment
    /// taking real money for which it is the right answer, so the two values
    /// together are refused rather than warned about.
    ///
    /// A unit variant: there is nothing to name. The two keys are fixed and
    /// the message spells both.
    #[error(
        "deployment.livemode is true and webhooks.allow_private_targets is true; a livemode \
         deployment must not deliver webhooks to loopback, private, link-local or CGNAT \
         addresses (see docs/flows/webhooks.md)"
    )]
    PrivateWebhookTargetsInLivemode,

    /// `deployment.surfaces` is present and an empty list (ADR-0022). A
    /// process configured to serve no surface is a misconfiguration, not a
    /// valid deployment — it would boot, bind a port, and answer 404 to
    /// every request forever, and nothing short of reading the config would
    /// tell an operator why. Absent is legal (see
    /// [`EnabledSurfaces::ALL`]); empty is not.
    #[error(
        "deployment.surfaces is present and empty; a process configured to serve no surface \
         is a misconfiguration, not a valid deployment. Set it to one or both of: {SURFACE_BUSINESS}, {SURFACE_MANAGEMENT}"
    )]
    NoSurfacesConfigured,

    /// `deployment.surfaces` names something other than [`SURFACE_BUSINESS`]
    /// or [`SURFACE_MANAGEMENT`] (ADR-0022). Named explicitly rather than
    /// folded into [`Self::Shape`]: an operator who mistyped `businesss` or
    /// copied a value from a different chart needs the legal set in the same
    /// message, not a generic deserialization failure.
    #[error(
        "deployment.surfaces contains an unknown value {0:?}; the legal set is: \
         {SURFACE_BUSINESS}, {SURFACE_MANAGEMENT}, {SURFACE_MCP}"
    )]
    UnknownSurface(String),

    /// A merchant registration with `machine_tokens` permitted declares no
    /// `grant_types`. It used to be a missing-field shape error; the field
    /// defaults to empty since ADR-0037 (a keypair-only registration has no
    /// OAuth half), so the rule is named here instead of lost.
    #[error(
        "merchant_clients[{client_id}] declares no grant_types; with machine_tokens permitted it \
         must declare [client_credentials]"
    )]
    MerchantGrantTypesMissing {
        /// The registration.
        client_id: String,
    },

    /// `auth.methods` is present and an empty list or a null (ADR-0037). A
    /// deployment that permits no way of authenticating is a misconfiguration;
    /// absent is legal and permits every method (see [`AuthConfig`]). A null
    /// is how `methods:` reads once every item under it is commented out, and
    /// is refused rather than read as absent: the operator was narrowing the
    /// list, and all four is the opposite of what they meant.
    #[error(
        "auth.methods is present and empty (or null: `methods:` with every item commented \
         out); a deployment that permits no way of authenticating is a misconfiguration. Name \
         one or more of: keypair, machine_tokens, hmac_webhooks, human_login (or delete the key to \
         permit every method)"
    )]
    NoAuthMethods,

    /// A top-level key that is a near miss of one vpay reads (`auth_methods`
    /// for `auth.methods`). `Config` ignores unknown top-level keys so that an
    /// overlay may carry one a later release reads, which would drop this one
    /// and leave the deployment permitting everything its operator tried to
    /// narrow (ADR-0037).
    #[error(
        "the configuration names `{key}`, which is not a key vpay reads; did you mean \
         `{meant}`? Fix or delete it in the base file and in every profile overlay"
    )]
    NearMissKey {
        /// The key, as written.
        key: String,
        /// What it was probably meant to be.
        meant: &'static str,
    },

    /// An `auth` key below the top level, at any depth and in any case
    /// (`checkout.auth`, `merchant_clients[0].auth`). `auth:` is read only at
    /// the top of the document; nothing below it is, and only `deployment`
    /// denies unknown fields, so an `auth:` mis-indented under any other
    /// section would be dropped and the deployment would permit every method
    /// its operator tried to narrow (ADR-0037). Arrays count as a level, and
    /// `path` names the key as written.
    #[error(
        "the configuration names `{path}`, but `auth:` is read only at the top level of the \
         document and this one would be dropped, leaving every authentication method \
         permitted. Move it to the top level (`auth: {{methods: [...]}}`) or delete it, in \
         the base file and in every profile overlay"
    )]
    MisplacedAuthKey {
        /// Where it sits, as `section.key` with `[n]` for an array item.
        path: String,
    },

    /// A merchant registration declares `grant_types` or `allowed_audiences`
    /// but no `jwks`, while `machine_tokens` is permitted. That is half of an
    /// OAuth client with nothing to authenticate it: it can mint nothing, and
    /// it reads as a door that is configured. Refused for the reason a block
    /// of a method that is off is (ADR-0037 decision 4): dormant configuration
    /// is how an operator comes to believe a door is open or shut. Add the
    /// `jwks` or delete the key.
    ///
    /// The merchant check is handed whether `machine_tokens` is permitted and
    /// returns without a verdict when it is not, so it does not depend on
    /// running after the method-level rules. With `machine_tokens` off the same
    /// keys are [`ConfigError::AuthMethodDisabled`], raised by those rules, so
    /// the two variants never compete for one file.
    #[error(
        "merchant_clients[{client_id}] declares `{key}` but no `jwks`; the OAuth half of a \
         registration is all three of `jwks`, `grant_types` and `allowed_audiences` or none. Add \
         the `jwks`, or delete `{key}` (a `cose_keys` registration needs none of them)"
    )]
    MerchantOauthWithoutJwks {
        /// The registration.
        client_id: String,
        /// The key declared without a `jwks`.
        key: &'static str,
    },

    /// A merchant registration with neither `cose_keys` nor `jwks`: no way to
    /// authenticate as it, so no request could ever be its own. Fatal, not a
    /// tenant that exists and answers `401` to everyone (ADR-0037).
    #[error(
        "merchant_clients[{0}] registers no credential; add `cose_keys` (a signing key) or, \
         with machine_tokens permitted, a `jwks`"
    )]
    MerchantNoCredential(String),

    /// `auth.methods` names something that is not a method.
    #[error(
        "auth.methods contains an unknown value {0:?}; the legal set is: keypair, \
         machine_tokens, hmac_webhooks, human_login"
    )]
    UnknownAuthMethod(String),

    /// `auth.methods` names one method twice. Refused rather than merged: a
    /// list that repeats itself was edited by someone who meant to change it.
    #[error("auth.methods names {0} more than once; each method is listed at most once")]
    DuplicateAuthMethod(AuthMethod),

    /// `auth.methods` permits neither `keypair` nor `machine_tokens`, so
    /// nothing could authenticate a caller of `/v1`. Refused rather than
    /// booted into a deployment that answers 401 to everyone.
    #[error(
        "auth.methods permits neither keypair nor machine_tokens; nothing could authenticate a \
         caller of /v1. Add one of them"
    )]
    NoWayIn,

    /// `deployment.surfaces` names `mcp` and `auth.methods` does not permit
    /// `machine_tokens`. The MCP endpoint is bearer-only (ADR-0033): it
    /// validates a token this deployment's OP minted, so without the method it
    /// would mount and refuse every call.
    #[error(
        "deployment.surfaces names mcp but auth.methods does not permit machine_tokens; the MCP \
         endpoint authenticates a bearer token and could never accept a call. Add machine_tokens \
         to auth.methods or remove mcp from deployment.surfaces"
    )]
    McpNeedsMachineTokens,

    /// `auth.methods` names a method explicitly and the block that makes it
    /// run is missing, e.g. `machine_tokens` with no `merchant_clients` entry
    /// carrying a `jwks`. An absent `auth.methods` never raises this: it
    /// permits a method and serves it only where its block is.
    #[error(
        "auth.methods names {method} but {key} is not configured; add it, or delete {method} \
         from auth.methods"
    )]
    AuthMethodNotConfigured {
        /// The method named.
        method: AuthMethod,
        /// The configuration it needs.
        key: String,
    },

    /// A block is present for a method `auth.methods` does not permit.
    /// Dormant configuration is refused so that a door an operator believes
    /// is shut cannot be one that is only unwatched.
    #[error(
        "{key} is configured but auth.methods does not permit {method}; delete {key}, or add \
         {method} to auth.methods"
    )]
    AuthMethodDisabled {
        /// The method that is not permitted.
        method: AuthMethod,
        /// The configuration that belongs to it.
        key: String,
    },

    /// In `livemode: true`, `privacy.lookup_audit_salt` must be configured and non-empty
    /// (`docs/flows/configuration.md`).
    #[error("livemode requires privacy.lookup_audit_salt to be configured and non-empty")]
    MissingPrivacyLookupAuditSalt,

    /// `privacy.lookup_audit_salt` is configured (lookups enabled) but
    /// `privacy.lookup_rate_limit` is not. A lookup with no per-credential
    /// budget is the control being silently absent (PR #396, P1): boot refuses
    /// so a deployment that documented the limit cannot serve unlimited
    /// lookups without it.
    #[error(
        "privacy.lookup_audit_salt is configured but privacy.lookup_rate_limit is not; \
         account-holder lookups must be rate limited per credential"
    )]
    MissingPrivacyLookupRateLimit,
}

impl vpay_core::Classify for ConfigError {
    fn category(&self) -> vpay_core::Category {
        // Every variant is something an operator fixes with a deploy: a
        // missing flag, a file that does not parse, a rule the YAML broke.
        // None is a caller's request and none heals on retry, so the whole
        // enum is one category and the defaults (500 / never / error / exit
        // 78) all apply. The variant still reaches the log in full via
        // `Display`; only the category is coarse.
        vpay_core::Category::Configuration
    }
}

/// Substrings that mark a host as a stub. A live deployment must refuse them.
///
/// This is the guardrail that makes "the code cannot tell a stub from a real
/// rail" safe to live with.
const STUB_MARKERS: [&str; 4] = ["wiremock", "stub", "mock", "localhost"];

/// # Errors
/// See [`ConfigError`].
pub fn validate_host(host: &HostEntry, livemode: bool) -> Result<(), ConfigError> {
    if !livemode {
        return Ok(());
    }
    if !host.url.starts_with("https://") {
        return Err(ConfigError::InsecureHost(host.url.clone()));
    }
    let hay = format!("{} {}", host.url, host.label).to_ascii_lowercase();
    if STUB_MARKERS.iter().any(|m| hay.contains(m)) {
        return Err(ConfigError::StubHostInLivemode(host.url.clone()));
    }
    Ok(())
}

/// [`validate_host`]'s two livemode rules, asked of a URL that has already
/// been **parsed** — the webhook endpoints' version.
///
/// # Why a sibling and not the same function
///
/// [`validate_host`] answers both questions with substring tests over a raw
/// `providers[].hosts[]` string, and a rail host entry — a bare origin — is
/// the only shape that can afford them. A webhook endpoint cannot, in two
/// ways that were both real defects:
///
/// * `starts_with("https://")` is case-sensitive and a URL scheme is not, so
///   `HTTPS://Hooks.Example/x` — an ordinary https URL — was refused as
///   [`ConfigError::InsecureHost`]. Here the scheme comes from
///   [`url::Url::scheme`], which is lowercase by construction.
/// * the stub-marker search ran over the **whole URL**, so a livemode
///   endpoint whose path is `/mockups` — a legitimate path on a merchant's
///   own domain — was refused as a stub host. The markers describe a *host*
///   (`wiremock`, `localhost`), so this searches [`url::Url::host_str`] and
///   nothing else. Not the label either: an endpoint's label is synthesised
///   from the client and endpoint ids, so searching it would refuse an
///   endpoint an operator happened to name `mock`.
///
/// The rail path keeps [`validate_host`] unchanged and unweakened. This one
/// is *stricter* on the scheme (`https`, not "starts with `https://`") and
/// narrower only about where a marker may appear.
///
/// Livemode-only, exactly as [`validate_host`] is. The rules that hold in
/// both deployments — a host is present, no userinfo, migration 0022's
/// length bounds — live in `config::validate_webhook_endpoints`, because
/// they are not livemode policy.
///
/// # Errors
///
/// [`ConfigError::InsecureHost`] for any scheme but `https`, and
/// [`ConfigError::StubHostInLivemode`] for a host carrying a stub marker.
/// Both carry `raw`, the URL as the operator wrote it, so the message names
/// the line to edit rather than `url`'s normalisation of it.
pub fn validate_webhook_url(
    parsed: &url::Url,
    raw: &str,
    livemode: bool,
) -> Result<(), ConfigError> {
    if !livemode {
        return Ok(());
    }
    if parsed.scheme() != "https" {
        return Err(ConfigError::InsecureHost(raw.to_owned()));
    }
    // Lowercased rather than trusted to be: `host_str` normalises a domain,
    // but an IPv6 literal or a percent-encoded host reaches here as written.
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    if STUB_MARKERS.iter().any(|marker| host.contains(marker)) {
        return Err(ConfigError::StubHostInLivemode(raw.to_owned()));
    }
    Ok(())
}

/// # Errors
/// [`ConfigError::LiteralSecret`] if a live deployment carries an inline secret.
pub fn validate_secret(key: &str, raw: &str, livemode: bool) -> Result<(), ConfigError> {
    if livemode && !(raw.starts_with("${") && raw.ends_with('}')) {
        return Err(ConfigError::LiteralSecret(key.to_owned()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(url: &str, label: &str) -> HostEntry {
        HostEntry {
            url: url.into(),
            label: label.into(),
        }
    }

    #[test]
    fn a_stub_host_cannot_reach_a_live_deployment() {
        let h = host("http://wiremock.internal:8080", "wiremock-ci");
        assert!(matches!(
            validate_host(&h, true),
            Err(ConfigError::InsecureHost(_) | ConfigError::StubHostInLivemode(_))
        ));
    }

    #[test]
    fn a_stub_host_over_https_is_still_refused_in_livemode() {
        let h = host("https://mock.internal", "ci");
        assert_eq!(
            validate_host(&h, true),
            Err(ConfigError::StubHostInLivemode(
                "https://mock.internal".into()
            ))
        );
    }

    #[test]
    fn sandbox_may_use_stub_hosts_freely() {
        let h = host("http://wiremock.internal:8080", "wiremock-ci");
        assert!(validate_host(&h, false).is_ok());
    }

    #[test]
    fn real_production_hosts_pass() {
        let h = host("https://proxy.momoapi.mtn.com", "mtn-cm-prod");
        assert!(validate_host(&h, true).is_ok());
    }

    #[test]
    fn literal_secrets_are_refused_in_livemode() {
        assert!(validate_secret("api-key", "hunter2", true).is_err());
        assert!(validate_secret("api-key", "${MTN_API_KEY}", true).is_ok());
        assert!(validate_secret("api-key", "hunter2", false).is_ok());
    }

    /// The two rules `validate_webhook_url` answers differently from
    /// [`validate_host`], as a table — each row is a URL `validate_host`
    /// gets wrong, or one both agree on and which is here so a rewrite
    /// cannot quietly stop refusing it.
    ///
    /// `config::every_webhook_endpoint_rule_refuses_its_own_fixture` and
    /// `a_livemode_endpoint_may_be_uppercase_and_may_have_a_stub_word_in_its_path`
    /// prove the same four cases arrive here through a YAML document.
    #[test]
    fn a_webhook_urls_scheme_is_case_insensitive_and_only_its_host_is_searched() {
        let cases: [(&str, Result<(), ConfigError>); 6] = [
            // The scheme is compared as a scheme, not as a prefix.
            ("HTTPS://Hooks.Example/x", Ok(())),
            ("https://hooks.example/vpay", Ok(())),
            // A stub word in the *path* is a merchant's own URL.
            ("https://hooks.example/mockups", Ok(())),
            // …and one in the host is the leftover this rule exists for.
            (
                "https://mock.example/x",
                Err(ConfigError::StubHostInLivemode(
                    "https://mock.example/x".to_owned(),
                )),
            ),
            (
                "https://localhost:9000/hooks",
                Err(ConfigError::StubHostInLivemode(
                    "https://localhost:9000/hooks".to_owned(),
                )),
            ),
            (
                "http://hooks.example/x",
                Err(ConfigError::InsecureHost(
                    "http://hooks.example/x".to_owned(),
                )),
            ),
        ];

        for (raw, expected) in cases {
            let parsed = url::Url::parse(raw).expect("every case is a parseable URL");
            assert_eq!(
                validate_webhook_url(&parsed, raw, true),
                expected,
                "{raw} was judged wrongly in livemode"
            );
            // Sandbox has neither rule: both are livemode policy, and a
            // developer's stack is `http://wiremock-webhook:8080`.
            assert_eq!(validate_webhook_url(&parsed, raw, false), Ok(()), "{raw}");
        }
    }

    fn deployment_with_surfaces(surfaces: Option<Vec<&str>>) -> Deployment {
        Deployment {
            name: "test".to_owned(),
            livemode: false,
            public_base_url: "https://api.vpay.test".to_owned(),
            surfaces: surfaces.map(|list| list.into_iter().map(str::to_owned).collect()),
            legal_entity: None,
        }
    }

    /// Absent `deployment.surfaces` is the backward-compatibility case
    /// (ADR-0022): every deployment that upgrades without ever writing the
    /// key gets every surface, unchanged.
    #[test]
    fn absent_surfaces_means_every_surface() {
        let resolved = deployment_with_surfaces(None)
            .enabled_surfaces()
            .expect("absent is always legal");
        assert_eq!(resolved, EnabledSurfaces::ALL);
    }

    #[test]
    fn one_named_surface_enables_only_that_one() {
        let business_only = deployment_with_surfaces(Some(vec!["business"]))
            .enabled_surfaces()
            .expect("a legal single value");
        assert!(business_only.business);
        assert!(!business_only.management);

        let management_only = deployment_with_surfaces(Some(vec!["management"]))
            .enabled_surfaces()
            .expect("a legal single value");
        assert!(!management_only.business);
        assert!(management_only.management);
    }

    /// ADR-0033 D2: the MCP endpoint is opt-in only. An absent key, and the
    /// two pre-existing values named explicitly, never mount it; naming it
    /// alone mounts it and nothing else, which is what an MCP-only pod is.
    #[test]
    fn mcp_is_mounted_only_when_named() {
        const { assert!(!EnabledSurfaces::ALL.mcp) };
        assert!(
            !deployment_with_surfaces(None)
                .enabled_surfaces()
                .expect("absent is legal")
                .mcp
        );
        assert!(
            !deployment_with_surfaces(Some(vec!["business", "management"]))
                .enabled_surfaces()
                .expect("legal")
                .mcp
        );
        let mcp_only = deployment_with_surfaces(Some(vec!["mcp"]))
            .enabled_surfaces()
            .expect("a legal single value");
        assert_eq!(
            mcp_only,
            EnabledSurfaces {
                business: false,
                management: false,
                mcp: true,
            }
        );
    }

    #[test]
    fn both_named_explicitly_is_the_same_as_absent() {
        let resolved = deployment_with_surfaces(Some(vec!["business", "management"]))
            .enabled_surfaces()
            .expect("both named explicitly is legal");
        assert_eq!(resolved, EnabledSurfaces::ALL);
    }

    /// A present, empty `deployment.surfaces` is a boot error (exit 78 via
    /// [`vpay_core::Classify`]) — a process configured to serve nothing is a
    /// misconfiguration, not a valid deployment. `vpay-api`'s own
    /// `empty_surfaces_is_refused_before_a_router_is_ever_built` cites this
    /// test by name; keep them in sync if either changes.
    #[test]
    fn deployment_surfaces_empty_is_a_boot_error() {
        let err = deployment_with_surfaces(Some(Vec::new()))
            .enabled_surfaces()
            .expect_err("an empty list must be refused");
        assert_eq!(err, ConfigError::NoSurfacesConfigured);
        assert!(
            err.to_string().contains("deployment.surfaces"),
            "the message must name the key: {err}"
        );
        assert_eq!(
            vpay_core::Classify::category(&err).exit_code(),
            78,
            "a misconfigured deployment must exit 78 (\"fix the deploy\")"
        );
    }

    /// An unknown `deployment.surfaces` entry is refused, and the message
    /// names both the bad value and the legal set — an operator who mistyped
    /// `businesss` should not have to go read the source to find the right
    /// spelling.
    #[test]
    fn deployment_surfaces_unknown_value_is_a_boot_error() {
        let err = deployment_with_surfaces(Some(vec!["businesss"]))
            .enabled_surfaces()
            .expect_err("an unknown value must be refused");
        assert_eq!(err, ConfigError::UnknownSurface("businesss".to_owned()));
        let message = err.to_string();
        assert!(message.contains("businesss"), "{message}");
        assert!(message.contains(SURFACE_BUSINESS), "{message}");
        assert!(message.contains(SURFACE_MANAGEMENT), "{message}");
        assert_eq!(vpay_core::Classify::category(&err).exit_code(), 78);
    }
}

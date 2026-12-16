//! The merchant `/v1` resource surface — everything behind the bearer-token
//! boundary [`crate::router`] mounts.
//!
//! Three things live here rather than in a handler file, because all three
//! are properties of the *surface* and not of any one resource:
//!
//! 1. [`V1_ROUTES`], the single list of what is mounted, which
//!    `routes` (private, below) folds into the actual [`Router`]. The
//!    table is not
//!    documentation of the router — it *is* the router's source, so a route
//!    cannot exist without appearing in it, and a test that walks it (e.g.
//!    `every_registered_v1_path_answers_401_without_a_token` in
//!    `backends/tests/integration/tests/payment_intents.rs`) is walking the
//!    real surface rather than a hand-maintained copy of it.
//! 2. [`ResourceConfig`], the slice of the YAML deployment configuration a
//!    request path needs: which tenant a token's `client_id` acts for,
//!    which currencies and rails this deployment admits, and the per-rail
//!    material an adapter is handed. Resolved once at boot and shared by
//!    `Arc`, because re-reading YAML per request would make a config file
//!    edit take effect at an unpredictable moment.
//! 3. [`MerchantScope`], the resolved tenant the authentication middleware
//!    puts on every `/v1` request (D3) and every handler filters by.
//!
//! # Why the tenant is resolved before a handler runs
//!
//! `merchant_id` is the whole tenancy boundary: there is no `merchants`
//! table and therefore no foreign key that would catch a query missing its
//! filter (`backends/migrations/0003_create-payment-intents.sql`). Resolving
//! it in one place — the middleware — and handing handlers a
//! [`MerchantScope`] they cannot construct themselves means a handler that
//! forgot to scope a query does not compile, rather than reading another
//! merchant's rows.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use axum::Router;
use axum::extract::FromRequestParts;
use axum::http::Method;
use axum::http::request::Parts;
use axum::routing::{MethodRouter, get, post};
use vpay_config::Config;
use vpay_provider::ProviderConfig;

use crate::error::ApiError;

/// The `account_holder` resource (issue #47): `GET /v1/account_holders`.
///
/// Its own module for [`payment_intents`]'s reason — one resource, one file
/// — and, more than the others, because the privacy rules that apply to a
/// lookup of a third party by phone number apply *only* here and belong
/// beside the code they constrain rather than in a shared file. Its header
/// is the short version; `docs/flows/account-holder-lookup.md` is the long
/// one.
pub mod account_holders;
/// Boot step 4's derivation — the seeds both binaries hand
/// `vpay_db::config_reconcile::reconcile`. Not a request path, and here
/// rather than in either `main.rs` because both binaries need the identical
/// answer; see the module's own doc comment.
pub mod boot;
/// The Checkout Session resource (Step 9). Its own module for
/// [`payment_intents`]'s reason: one resource, one file, and the routes
/// below name it.
pub mod checkout_sessions;
/// [`V1_ROUTES`] held to `vpay_wire::V1_CONTRACTS`, in both directions: the
/// table a signed request binds (VP-2).
pub mod contracts;
/// The Customer resource (S4a): `/v1/customers`, five routes.
///
/// Its own module for [`payment_intents`]'s reason — one resource, one file
/// — and, more than the others, because the privacy rules that apply to a
/// table whose whole content is a payer's personal data apply *only* here and
/// belong beside the code they constrain. Its header is the short version;
/// `docs/flows/customers.md` is the long one.
pub mod customers;
pub mod events;
/// The lines of a draft invoice (S4b): `/v1/invoice_items`, four routes over
/// two paths. Its own file rather than four more handlers in [`invoices`],
/// because the guard that freezes a line once its invoice is issued belongs
/// beside the code it constrains.
pub mod invoice_items;
/// The Invoice resource (S4b): `/v1/invoices`, nine routes over five paths.
///
/// `docs/flows/invoices.md` is the long one.
pub mod invoices;
/// Cursor paging, shared by [`events`] and [`payment_intents`].
///
/// `pub(crate)` unlike its two neighbours: every item in it is an
/// implementation detail of a handler, and there is no `ListPage` a caller
/// outside this crate could usefully build (the repositories take
/// `vpay_db::ListPage` directly). Keeping it crate-private is also what lets
/// its module docs link to the private functions they are about.
// `pub` since Step 7, and only so its rules can carry compiled doctests: a
// doctest links the library as an external crate, so a `pub(crate)` helper
// cannot be called from one. Nothing here reaches a database or a rail.
pub mod paging;
/// Generic, adapter-declared validation of `payment_method_data[<type>][…]`
/// at confirm — `pub(crate)` because it is `payment_intents`'s own
/// implementation detail and no other module calls it.
pub(crate) mod payer_fields;
pub mod payment_intents;
/// The Refund resource — five methods over three paths: the read issue #45
/// shipped first, and the create, update, list and cancel RFC-0003 § 2 added
/// on 2026-09-16.
///
/// Its own module for [`payment_intents`]'s reason: one resource, one file,
/// and the routes below name it. Its header is where the rails' state is
/// written down, and it is the first thing to read before believing a `201`
/// from the create means money moved.
pub mod refunds;
/// Which URL a redirect rail is told to send the payer back to.
///
/// `pub(crate)` for the same reason [`paging`] is not: nothing outside this
/// crate can usefully ask the question, and the trait in it exists so the
/// confirm path never learns what a checkout session is.
pub(crate) mod return_trip;

/// The scope a token must carry to *change* anything under `/v1`.
///
/// This constant is the vocabulary's only definition. It is the string an
/// operator writes in a merchant registration's `scopes:`
/// (`config/application.yml`, `vpay_config::oauth::MerchantClient::scopes`),
/// the string `envelope::scope` checks a signed request against (and, until
/// VP-4, the string the OP puts in a token's `scope` claim) — places that fail
/// *silently* if they disagree: a registration granting a scope nothing checks
/// authorises everything, and a check for a scope nothing grants refuses
/// everything. There is no schema tying them together, so a shared constant
/// is what ties them.
pub const SCOPE_PAYMENTS_WRITE: &str = "payments:write";

/// The scope a token must carry to *read* under `/v1`.
///
/// Separate from [`SCOPE_PAYMENTS_WRITE`] so a merchant can issue a
/// credential to something that must observe payments without being able to
/// take them — a reconciliation job, a support tool. Write implies read (see
/// [`required_scopes`]): a credential that may create a payment intent can
/// obviously see the one it created, and requiring both strings on every
/// registration would be a trap with no security value.
pub const SCOPE_PAYMENTS_READ: &str = "payments:read";

/// The scope a token or signed request must carry to lookup account holders under `/v1`
/// (issue #56, ADR-0020 §5).
pub const SCOPE_ACCOUNT_HOLDERS_READ: &str = "account_holders:read";

/// Which scopes satisfy a request by its method: *any one* of the returned
/// scopes is enough.
///
/// The rule is per-method rather than per-route because it has to be decided
/// in the authentication middleware, which runs before axum matches a route
/// — and that is the right place for it anyway: "may this credential write?"
/// is a property of the credential and the verb, not of which resource is
/// being written.
///
/// Anything that is not a read method requires write, including methods no
/// route answers. That is deliberate fail-closed ordering: an unmatched
/// method reaches this function before it reaches the router's `405`, and
/// the answer to "may an unknown verb through on a read scope?" is no.
#[must_use]
pub fn required_scopes(method: &Method) -> &'static [&'static str] {
    match *method {
        // `HEAD` is here because axum answers it from the same `get(..)`
        // handler; refusing it on a read scope would refuse a request the
        // router is about to serve as a read.
        Method::GET | Method::HEAD => &[SCOPE_PAYMENTS_READ, SCOPE_PAYMENTS_WRITE],
        _ => &[SCOPE_PAYMENTS_WRITE],
    }
}

/// The path [`crate::router`] mounts this surface at.
pub const V1_NEST: &str = "/v1";

/// The default scope policy for `/v1` payment routes (ADR-0020 §5).
///
/// Preserves the existing behaviour of [`required_scopes`]: `GET` and `HEAD`
/// require `payments:read` or `payments:write`; all other verbs require `payments:write`.
#[must_use]
pub fn default_payment_scopes(method: &Method) -> &'static [&'static str] {
    required_scopes(method)
}

/// The scope policy for `/v1/account_holders` (ADR-0020 §5).
///
/// Requires `account_holders:read` for GET (issue #56).
#[must_use]
pub fn account_holders_read_scope(_method: &Method) -> &'static [&'static str] {
    &[SCOPE_ACCOUNT_HOLDERS_READ]
}

/// The scopes a request needs for a matched route template and method, or `None`.
///
/// `matched` can be axum's matched template with or without the [`V1_NEST`] prefix
/// (e.g. `"/v1/payment_intents/{id}"` or `"/payment_intents/{id}"`).
#[must_use]
pub fn required_scopes_for(matched: &str, method: &Method) -> Option<&'static [&'static str]> {
    let template = matched.strip_prefix(V1_NEST).unwrap_or(matched);
    // Axum serves HEAD from the same handler as GET (`MethodRouter::get`), so
    // a HEAD must be held to the *route's* GET policy, not fall back to the
    // method-based default. Without this, a HEAD to `/v1/account_holders` was
    // matched against the route's `methods: ["GET"]`, found nothing, and fell
    // through to `required_scopes(HEAD)` = `payments:read`/`payments:write` —
    // so a payments-only credential could trigger the rail lookup without
    // `account_holders:read`, and an account-holders-only one was refused (PR
    // #396, P2).
    let effective = if *method == Method::HEAD {
        Method::GET
    } else {
        method.clone()
    };
    V1_ROUTES
        .iter()
        .find(|route| route.path == template && route.methods.contains(&effective.as_str()))
        .map(|route| (route.scopes)(&effective))
}

/// One mounted `/v1` route: the path axum matches, the methods it answers,
/// and the `MethodRouter` that serves them.
///
/// `methods` is carried alongside the router rather than derived from it
/// because axum 0.8 exposes no way to enumerate a built `Router`'s paths or
/// a `MethodRouter`'s methods. Keeping both halves in one entry is what
/// stops them drifting: a route added to `mount` without its method listed
/// is a route the boundary test would exercise with the wrong verb, which
/// is visible, rather than a route the test never sees at all.
#[derive(Debug)]
pub struct V1Route {
    /// The axum path pattern, e.g. `/payment_intents/{id}`, relative to the
    /// `/v1` nest.
    pub path: &'static str,
    /// Every HTTP method this path answers, upper-case.
    pub methods: &'static [&'static str],
    /// Scopes policy for this route (ADR-0020 §5).
    pub scopes: fn(&Method) -> &'static [&'static str],
    /// Builds the handlers. A function pointer rather than a value because
    /// `MethodRouter` is not `const`-constructible.
    pub(crate) mount: fn() -> MethodRouter<crate::AppState>,
}

/// Every route mounted under `/v1`, and the only place they are listed.
///
/// Deliberately **not** including `/v1/balance`: an SDK can call it and vpay
/// has no ledger read path, so it answers the honest 404 from the nest's
/// fallback rather than a route that would have to invent a body. See
/// `docs/status.md`.
///
/// `/v1/refunds` **was** on that list for its `POST` until 2026-09-16, when
/// RFC-0003 § 2 mounted the create, the update, the list and the cancel
/// beside the read issue #45 shipped on 2026-09-05. The resource with a read
/// and no create is gone; what the new entries do *not* claim is on the
/// entries themselves and in [`refunds`]' module header, and the short
/// version is that no rail has ever returned money and nothing settles a
/// `pending` refund.
///
/// `/v1/events` **was** on that list until 2026-09-03 and is now served
/// (Step 5): the same renderer the webhook deliverer signs is what it
/// returns, because a merchant who missed a webhook is told to re-read the
/// event here, and two renderers would let the fallback answer a different
/// question from the one the webhook asked. `?type=` is documented in
/// `docs/api/README.md` and deliberately **not** implemented — see
/// [`events`]'s module docs.
pub const V1_ROUTES: &[V1Route] = &[
    V1Route {
        path: "/payment_intents",
        methods: &["POST", "GET"],
        scopes: default_payment_scopes,
        mount: || post(payment_intents::create).get(payment_intents::list),
    },
    V1Route {
        path: "/payment_intents/{id}",
        methods: &["GET"],
        scopes: default_payment_scopes,
        mount: || get(payment_intents::retrieve),
    },
    V1Route {
        path: "/payment_intents/{id}/confirm",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(payment_intents::confirm),
    },
    V1Route {
        path: "/payment_intents/{id}/cancel",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(payment_intents::cancel),
    },
    V1Route {
        path: "/events",
        methods: &["GET"],
        scopes: default_payment_scopes,
        mount: || get(events::list),
    },
    // Plural, like every other collection here, although it addresses one
    // holder: the resource is `account_holder` and the *collection* is what
    // is being searched — there is no `/{id}`, because a mobile-money number
    // is not an id vpay mints and nothing is stored to address later. A
    // `GET` on the collection with the search terms in the query string is
    // the shape Stripe uses for its own lookup-style reads.
    V1Route {
        path: "/account_holders",
        methods: &["GET"],
        scopes: account_holders_read_scope,
        mount: || get(account_holders::retrieve),
    },
    V1Route {
        path: "/events/{id}",
        methods: &["GET"],
        scopes: default_payment_scopes,
        mount: || get(events::retrieve),
    },
    // `/checkout/sessions`, not `/checkout_sessions`: Stripe's own path for
    // this object, and the one both merchant SDKs and every existing
    // integration guide spell. The object's `object` field is
    // `checkout.session` for the same reason.
    V1Route {
        path: "/checkout/sessions",
        methods: &["POST", "GET"],
        scopes: default_payment_scopes,
        mount: || post(checkout_sessions::create).get(checkout_sessions::list),
    },
    V1Route {
        path: "/checkout/sessions/{id}",
        methods: &["GET"],
        scopes: default_payment_scopes,
        mount: || get(checkout_sessions::retrieve),
    },
    // A POST, not a DELETE: expiring a session is a *transition* that
    // returns the object, exactly as `cancel` is for a payment intent, and
    // nothing is removed. Stripe spells it the same way.
    V1Route {
        path: "/checkout/sessions/{id}/expire",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(checkout_sessions::expire),
    },
    // All four, since 2026-09-16 (RFC-0003 § 2, Wave 3). This entry was
    // `GET /refunds/{id}` alone from 2026-09-05, because creating a refund
    // needed the handler RFC-0003 § 3 describes and nothing routed to
    // `vpay_db::Refunds::create` — the read is what issue #45 decided was
    // part of the contract, and it was the whole of what was mounted.
    //
    // **What being mounted does and does not claim.** These routes write a
    // refund, reserve its amount, refuse an over-refund, emit the first
    // `charge.refunded` this repository has ever emitted, and instruct the
    // rail. They do not mean a payer has ever received money:
    // `mtn_momo::refund` is WireMock-proven and rail-unproven, and no REAL
    // MTN Disbursements credential exists in this project — the e2e/demo
    // stack's is a stub aimed at WireMock; `orange_money::refund`
    // is a declared `NotImplemented` token, and nothing settles a `pending`
    // refund because the port has no refund status read (RFC-0003 open
    // question 8). `docs/status.md` carries all three, and
    // [`refunds`]' module header is the long version.
    V1Route {
        path: "/refunds",
        methods: &["POST", "GET"],
        scopes: default_payment_scopes,
        mount: || post(refunds::create).get(refunds::list),
    },
    // `POST` is the update — Stripe's spelling, and `metadata` is the only
    // field it takes. There is no `PATCH` beside it, unlike `/v1/invoices/{id}`:
    // a refund's amount, reason and destination are fixed at creation, so
    // "partial update" describes the only update there is and mounting a
    // second verb would suggest otherwise.
    V1Route {
        path: "/refunds/{id}",
        methods: &["GET", "POST"],
        scopes: default_payment_scopes,
        mount: || get(refunds::retrieve).post(refunds::update),
    },
    // A `POST`, not a `DELETE`: cancelling a refund is a *transition* that
    // returns the object and removes nothing, exactly as `cancel` is for a
    // payment intent and `expire` for a checkout session. It is legal only
    // while the refund is `pending`, and it is the database's `WHERE` clause
    // that enforces that, not a check beside it.
    V1Route {
        path: "/refunds/{id}/cancel",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(refunds::cancel),
    },
    V1Route {
        path: "/customers",
        methods: &["POST", "GET"],
        scopes: default_payment_scopes,
        mount: || post(customers::create).get(customers::list),
    },
    // Three methods on one path, which no other resource here has. `POST` is
    // the update (Stripe's spelling — there is no `PUT` and no `PATCH` in
    // that API, so a merchant's existing client sends a `POST`), and `DELETE`
    // is the erasure: a customer is personal data, and the only honest answer
    // to "remove this" is to remove it. Since migration `0041` that is a hard
    // delete for a customer nothing references and an anonymisation in place
    // for one an intent, a session or an invoice does — the payment record is
    // never detached from its payer, but the payer is still gone from it
    // (`v1::customers`' header). `required_scopes` reads the method, so
    // `DELETE` needs `payments:write` like every other change.
    V1Route {
        path: "/customers/{id}",
        methods: &["GET", "POST", "DELETE"],
        scopes: default_payment_scopes,
        mount: || {
            get(customers::retrieve)
                .post(customers::update)
                .delete(customers::delete)
        },
    },
    V1Route {
        path: "/invoices",
        methods: &["POST", "GET"],
        scopes: default_payment_scopes,
        mount: || post(invoices::create).get(invoices::list),
    },
    // FOUR methods on one path, which no other resource here has, and the
    // fourth is the reason to read this comment. `POST` is Stripe's update
    // (there is no `PUT` and no `PATCH` in that API, so a merchant's existing
    // client — and the real `stripe` package the compat suite drives — sends
    // a `POST`), and `PATCH` is mounted *beside* it on the same handler
    // because a partial update is what the verb means and mounting only one
    // would make somebody guess. They cannot answer differently: it is one
    // function.
    //
    // `DELETE` is draft-only and removes the invoice and its lines. An issued
    // invoice is voided instead — `required_scopes` reads the method, so both
    // writes need `payments:write` like every other change.
    V1Route {
        path: "/invoices/{id}",
        methods: &["GET", "POST", "PATCH", "DELETE"],
        scopes: default_payment_scopes,
        mount: || {
            get(invoices::retrieve)
                .post(invoices::update)
                .patch(invoices::update)
                .delete(invoices::delete)
        },
    },
    // Three `POST`s and not a `PATCH` with a `status`, deliberately: each is
    // a *transition* with its own preconditions, its own event and its own
    // refusal, and a `status=void` field would make "which transitions
    // exist" a thing a merchant discovers by trying. Stripe spells all three
    // the same way, and `expire` on a checkout session is this repository's
    // own precedent.
    V1Route {
        path: "/invoices/{id}/finalize",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(invoices::finalize),
    },
    V1Route {
        path: "/invoices/{id}/void",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(invoices::void),
    },
    V1Route {
        path: "/invoices/{id}/mark_uncollectible",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(invoices::mark_uncollectible),
    },
    // `pay` mints a payment intent for what is left and answers the invoice
    // with a `hosted_invoice_url`. Stripe's `pay` charges a stored payment
    // method outright; vpay has no stored payment methods on this market, so
    // it hands back a page instead — see the handler.
    V1Route {
        path: "/invoices/{id}/pay",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(invoices::pay),
    },
    V1Route {
        path: "/invoice_items",
        methods: &["POST"],
        scopes: default_payment_scopes,
        mount: || post(invoice_items::create),
    },
    // No collection `GET`. An invoice's lines are read from the invoice
    // (`invoice.lines`, expanded on every render), and a merchant-wide list
    // of every line ever written is a query nobody asked for over a table
    // whose rows only mean anything beside their parent. Stated here rather
    // than left as an omission; `docs/flows/invoices.md` records it.
    V1Route {
        path: "/invoice_items/{id}",
        methods: &["GET", "POST", "PATCH", "DELETE"],
        scopes: default_payment_scopes,
        mount: || {
            get(invoice_items::retrieve)
                .post(invoice_items::update)
                .patch(invoice_items::update)
                .delete(invoice_items::delete)
        },
    },
];

/// The `/v1` resource router, built by folding [`V1_ROUTES`].
///
/// Returns a `Router` that still needs state and the authentication layer —
/// [`crate::router`] adds both, so this function cannot accidentally be
/// mounted unauthenticated.
pub(crate) fn routes() -> Router<crate::AppState> {
    V1_ROUTES
        .iter()
        .fold(Router::new(), |router, route| {
            router.route(route.path, (route.mount)())
        })
        // Inside the nest, so an unmatched `/v1/...` path is this crate's
        // envelope rather than axum's empty 404 body.
        .fallback(crate::not_found)
}

/// The tenant a request acts for, resolved from the key that signed it by
/// `envelope::scope` and read from request extensions here.
///
/// Constructed only inside this crate, by the four `for_*` constructors below:
/// the field is `pub(crate)` and the extractor below is the only public way to
/// obtain one, so a handler cannot invent a tenant to query by. That is the point —
/// see this module's docs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerchantScope {
    pub(crate) merchant_id: String,
}

impl MerchantScope {
    /// The value every `/v1` query filters by.
    #[must_use]
    pub fn merchant_id(&self) -> &str {
        &self.merchant_id
    }

    /// The **one** other way a scope comes into existence: minted by
    /// [`crate::browser::PayerScope::as_merchant_scope`] once a publishable
    /// key and a payment intent's own `client_secret` have both been verified
    /// (Step 5c).
    ///
    /// `pub(crate)` and named for its caller rather than a general `new`,
    /// because the type's whole value is that a handler cannot invent one.
    /// A constructor called `new` would be an invitation; this one cannot be
    /// reached from outside the crate at all, and inside it there is exactly
    /// one call site, which the name points at.
    ///
    /// What it means is unchanged: "queries may be filtered by this tenant".
    /// It carries no OAuth scope claim and never did — `/v1`'s scope check
    /// happens in `crate::envelope::scope` (and, before VP-3, in a bearer-token
    /// middleware), before a `MerchantScope` exists, and the browser surface needs none because it mounts two
    /// routes and both address one already-authorised intent.
    pub(crate) fn for_payer(merchant_id: String) -> Self {
        Self { merchant_id }
    }

    /// The **third** way a scope comes into existence: minted by
    /// `crate::envelope::console::dash_scope` from
    /// [`DashboardBinding::merchant_id`] (or the merchant an administrator
    /// named), once a request has verified under a live console key whose
    /// member belongs to the dashboard's merchant.
    ///
    /// Named for its caller like [`Self::for_payer`], and `pub(crate)` for
    /// the same reason. The distinction worth stating: the merchant path
    /// *resolves* a tenant from the key that signed, and this one does
    /// not — the tenant comes from configuration, and nothing in a request
    /// can change it for a person who is not an administrator. That is what makes `/dash/v1` a surface bound to one
    /// merchant rather than a surface a staff credential can point anywhere.
    pub(crate) fn for_dashboard(merchant_id: String) -> Self {
        Self { merchant_id }
    }

    /// The **fourth** way a scope comes into existence, and the only one that
    /// serves `/v1` itself: minted by `crate::envelope::scope` from the
    /// merchant that holds the key a signed request verified under.
    ///
    /// The tenant is *resolved from* something the request proved — possession
    /// of a registered Ed25519 key — as the bearer-token path resolved it from
    /// the token's `client_id`, and unlike [`Self::for_dashboard`] and
    /// [`Self::for_payer`] it is not fixed by configuration or by a
    /// credential for one row. `pub(crate)` and named for its caller for the
    /// reasons the other two give.
    pub(crate) fn for_signed(merchant_id: String) -> Self {
        Self { merchant_id }
    }

    /// The **sixth** way, and the second that serves `/v1`: minted by
    /// `crate::envelope::scope` from a validated bearer token, when
    /// `auth.methods` permits `machine_tokens` (ADR-0037).
    ///
    /// The tenant is resolved from the token's `client_id` through
    /// [`ResourceConfig::merchant_id_for`], as the pre-VP-3 bearer middleware
    /// did, and `pub(crate)` and named for its caller for the reasons the
    /// others give.
    pub(crate) fn for_token(merchant_id: String) -> Self {
        Self { merchant_id }
    }

    /// The **fifth** way, minted by [`crate::mcp::MerchantOps`] for a merchant MCP tool call
    /// (ADR-0033), from the merchant `vpay-db`'s procedure body read off the
    /// authenticated context, which [`crate::mcp::MerchantMcpAuth`] built
    /// from a validated token through the same
    /// [`ResourceConfig::merchant_id_for`] `/v1` uses.
    pub(crate) fn for_mcp(merchant_id: String) -> Self {
        Self { merchant_id }
    }
}

impl<S> FromRequestParts<S> for MerchantScope
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    /// Fails closed with [`ApiError::Internal`] (500, paged) rather than
    /// falling back to any other tenant, for the same reason the
    /// old bearer-token extractor did: reaching a
    /// handler with no scope on the request means the middleware is not
    /// mounted, and the safe answer to "which merchant's rows may I read"
    /// is none of them.
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<MerchantScope>()
            .cloned()
            .ok_or_else(|| {
                ApiError::Internal(
                    "a /v1 handler ran with no MerchantScope on the request: the merchant \
                 authentication middleware is not mounted in front of this route"
                        .to_owned(),
                )
            })
    }
}

/// One rail's deployment-specific material, as an adapter needs it.
///
/// Split out of [`ResourceConfig`] so the per-request work is a map lookup
/// and one `clone` of an already-projected value, rather than re-deriving a
/// callback URL and re-parsing a currency for every rail on every request.
#[derive(Debug, Clone)]
pub struct RailConfig {
    /// `providers.code`.
    code: String,
    /// Whether new intents may name this rail — [`vpay_config::ProviderHost::enabled`].
    enabled: bool,
    /// Projected once at boot by
    /// [`vpay_config::ProviderHost::to_provider_config`] — see
    /// [`RailConfig::provider_config`] for why the projection lives there and
    /// not here.
    provider_config: ProviderConfig,
    /// `providers[].display_name`, verbatim — see
    /// [`vpay_config::ProviderHost::display_name`] for why this is a
    /// presentation fact rather than a capability and lives in configuration
    /// at all. Read only by the payer-facing rail spec
    /// (`crate::model::RailSpec`); nothing merchant-facing renders it.
    display_name: Option<vpay_config::RailDisplayName>,
}

impl RailConfig {
    /// This rail's code.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    /// `providers[].display_name`, or `None` when the deployment configured
    /// none — see [`vpay_config::ProviderHost::display_name`].
    #[must_use]
    pub fn display_name(&self) -> Option<&vpay_config::RailDisplayName> {
        self.display_name.as_ref()
    }

    /// The currency this rail settles in, from `providers[].currency`.
    ///
    /// Exposed separately from [`RailConfig::provider_config`] because the
    /// one caller that needs it — the confirm path's charge-vs-rail check —
    /// needs to *compare* it, and cloning a whole `ProviderConfig`
    /// (credentials included) per request to read one field would put rail
    /// secrets on the stack of a validation function for no reason.
    #[must_use]
    pub fn currency(&self) -> vpay_core::Currency {
        self.provider_config.currency
    }

    /// Resolves the [`ProviderConfig`] for an existing charge's
    /// `provider_account_id` (RFC-0009 § 3).
    ///
    /// # Errors
    /// [`vpay_provider::ProviderError::Config`] if `provider_account_id` is
    /// not configured on this rail, never falling back.
    pub fn provider_config_for_account(
        &self,
        provider_account_id: &str,
    ) -> Result<&ProviderConfig, vpay_provider::ProviderError> {
        vpay_provider::resolve_account_config(
            &self.code,
            provider_account_id,
            Some(&self.provider_config),
        )
    }

    /// The [`ProviderConfig`] handed to `ProviderAdapter::submit`.
    ///
    /// # What changed in Step 3, and what it means
    ///
    /// This used to take the *charge's* currency (Step 2's D2: the charge
    /// carries the intent's currency verbatim). It no longer does: the
    /// currency an adapter is told to transact in is now
    /// `providers[].currency` from the YAML, because it is a property of the
    /// rail's *profile* — MTN's sandbox rejects XAF and accepts EUR only
    /// (`docs/flows/money.md`), which is a deployment fact and must never be
    /// a code branch (ADR-0003).
    ///
    /// The charge is unaffected: `charges.currency_code` is still the
    /// intent's own, and `Money` still carries it, so
    /// `Money::to_provider_string` still renders with the *charge's*
    /// exponent.
    ///
    /// **The two are now reconciled at confirm, not left to the rail.**
    /// `vpay_api::v1::payment_intents`' `currencies_agree` refuses a confirm
    /// whose intent currency is not this one, with a `400` naming
    /// `payment_method_data[type]`, before any charge row is written. The
    /// alternative — submitting a XAF amount under a EUR profile because
    /// "amounts against a EUR profile are notional" (`docs/flows/money.md`)
    /// — is a payer charged the wrong unit by a rail that simply believes
    /// the number. Refusing at *boot* was the other candidate and is
    /// deliberately not done: a deployment may legitimately offer several
    /// rails in several currencies, and which pair is illegal is a property
    /// of the request, not of the file.
    ///
    /// Built at boot rather than per call because the projection can fail
    /// (an unknown currency) and a request path is the wrong place to
    /// discover a configuration defect.
    #[must_use]
    pub fn provider_config(&self) -> ProviderConfig {
        self.provider_config.clone()
    }

    /// The same [`ProviderConfig`], borrowed.
    ///
    /// For the one caller that only reads it and is reachable without
    /// authentication: `crate::provider_callback`, checking a rail's
    /// callback. Cloning there would copy every rail credential (Notch Pay's
    /// private key and Hash Key among them) onto the stack of any anonymous
    /// POST that names a known charge, on [`RailConfig::currency`]'s
    /// argument. _(Added 2026-10-23 from RFC-0014's security review; the
    /// route called [`RailConfig::provider_config`] until then.)_
    #[must_use]
    pub fn provider_config_ref(&self) -> &ProviderConfig {
        &self.provider_config
    }
}

/// One merchant webhook endpoint, projected out of
/// `vpay_config::oauth::WebhookEndpoint` at boot.
///
/// # Why this type exists at all, rather than re-exporting the config type
///
/// [`ResourceConfig`] is a *projection*: what is in it is exactly what a
/// request path — and, since Step 5, the worker's binary — is allowed to
/// depend on. Carrying the YAML type would carry whatever else that type
/// grows next, and the whole point of the projection is that a handler which
/// could see `merchant_clients` could see a JWK set.
///
/// # Why the worker does not get `vpay_worker::webhooks::Endpoint` from here
///
/// It cannot: `vpay-worker` depends on `vpay-api` (it renders the delivered
/// body through [`crate::model::EventObject`]), so an edge back would be a
/// cycle. The worker **binary** — which links both — converts these into
/// `vpay_worker::webhooks::Endpoint` and calls `EndpointRegistry::from_pairs`
/// on the result of [`ResourceConfig::webhook_endpoints`]. That is the one
/// place the two shapes meet, and it is a binary, where linking everything is
/// the job.
#[derive(Clone, PartialEq, Eq)]
pub struct WebhookEndpointConfig {
    id: String,
    url: String,
    secrets: Vec<String>,
}

/// Redacts [`WebhookEndpointConfig::secrets`] down to a count.
///
/// [`ResourceConfig`] derives `Debug` and lives in the server's `AppState`
/// for the whole life of the process, so anything it holds is one `{:?}`
/// away from a log. A webhook secret in a log is a forged webhook: whoever
/// holds it can sign a `payment_intent.succeeded` the merchant's handler
/// will believe. Mirrors `vpay_config::oauth::WebhookEndpoint`'s own impl —
/// see that one for why the count, the id and the URL stay visible.
impl fmt::Debug for WebhookEndpointConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookEndpointConfig")
            .field("id", &self.id)
            .field("url", &self.url)
            .field(
                "secrets",
                &format_args!("[{} redacted]", self.secrets.len()),
            )
            .finish()
    }
}

impl WebhookEndpointConfig {
    /// The operator-authored id, stored verbatim on every
    /// `webhook_deliveries` row (migration 0022).
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Where the signed event body is POSTed. Validated at **boot** by
    /// `vpay_config`'s `validate_host`, never at delivery time.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The signing secrets, in configuration order — one `v1=` each.
    #[must_use]
    pub fn secrets(&self) -> &[String] {
        &self.secrets
    }
}

/// The parts of the validated YAML configuration a `/v1` request needs.
///
/// Built once at boot from a [`Config`] and shared by `Arc`. It is a
/// *projection*, not a copy of the whole `Config`: a handler that could see
/// `merchant_clients` could see a JWK set, and a handler that could see
/// `deployment` could branch on the deployment name — which ADR-0003
/// forbids outright. What is here is exactly what a request path is allowed
/// to depend on.
#[derive(Debug, Clone)]
pub struct ResourceConfig {
    livemode: bool,
    /// `deployment.public_base_url` without a trailing slash: the origin the
    /// default rail icons are served from (`crate::rail_icons`).
    api_public_base_url: String,
    /// `checkout.rail_icons`: an operator's own icon URL per rail code or
    /// method type.
    rail_icons: BTreeMap<String, String>,
    merchant_id_by_client_id: BTreeMap<String, String>,
    /// The scopes each registration's YAML grants, keyed on `client_id` like
    /// [`Self::merchant_id_by_client_id`]. A bearer token's own `scope` claim is
    /// what the OP stamped at issue time; this is what the registration grants
    /// now, and [`Self::token_holds`] holds a token to both.
    scopes_by_client_id: BTreeMap<String, Vec<String>>,
    currency_codes: BTreeSet<String>,
    rails: BTreeMap<String, RailConfig>,
    /// Keyed on `events.merchant_id`, **not** on `client_id` like
    /// [`Self::merchant_id_by_client_id`]: the fan-out key is the event's
    /// merchant, one merchant may hold several credentials, and a map keyed
    /// the other way would fan out to the endpoints of whichever client
    /// happened to be looked up (`docs/plans/2026-09-03-step5-webhooks.md`,
    /// S5). Two clients naming one tenant is refused at boot today
    /// (`ConfigError::DuplicateMerchantId`), so the merge below cannot
    /// currently lose an endpoint — it is written to merge anyway, because
    /// the day that rule is relaxed the failure would be silent.
    endpoints_by_merchant_id: BTreeMap<String, Vec<WebhookEndpointConfig>>,
    /// Which tenant a `pk_test_…`/`pk_live_…` names — the first step of
    /// [`crate::browser::authenticate`] (Step 5c D1).
    ///
    /// Keyed on the **tenant** like [`Self::endpoints_by_merchant_id`] and
    /// unlike [`Self::merchant_id_by_client_id`], but for a different reason:
    /// there is no credential in the picture at all on the browser surface.
    /// A publishable key names who the intent must belong to, and the
    /// intent's own `client_secret` is what authorises the request.
    ///
    /// `Config::validate_all` refuses a key claimed by two merchants
    /// (`ConfigError::DuplicatePublishableKey`), so this map cannot silently
    /// lose one — it is built with a plain `collect` rather than a merge for
    /// exactly that reason, and the day the rule is relaxed the collision
    /// would have to be decided here rather than discovered.
    merchant_id_by_publishable_key: BTreeMap<String, String>,
    /// `routing.weights`, resolved for the router (RFC-0008 as revised on
    /// 2026-10-23). See [`ResourceConfig::route`].
    routing_weights: vpay_core::routing::Weights,
    /// The same registrations read the other way: which keys a **tenant**
    /// has, in configuration order.
    ///
    /// A second map rather than a scan of the first, because the question is
    /// asked on the create path of every checkout session and the answer's
    /// *order* is load-bearing — "the tenant's first configured key" is the
    /// default a session pins, and a `BTreeMap` iteration would make that
    /// alphabetical rather than what the operator wrote.
    ///
    /// Merged rather than `collect`ed, for `endpoints_by_merchant_id`'s
    /// reason: two clients naming one tenant is refused at boot today, and
    /// the day that relaxes, silently keeping one registration's keys would
    /// make a session pin a key its merchant's page never renders.
    publishable_keys_by_merchant_id: BTreeMap<String, Vec<String>>,
    /// `checkout.public_base_url`, with any trailing slash already removed —
    /// see [`ResourceConfig::checkout_public_base_url`].
    ///
    /// `None` is a complete answer and the common one: a deployment that
    /// serves no checkout page. `POST /v1/checkout/sessions` refuses rather
    /// than minting a `url` pointing at nothing.
    checkout_public_base_url: Option<String>,
    /// Which origins may frame this tenant's embedded checkout page (D4).
    ///
    /// Keyed on the **tenant**, like [`Self::endpoints_by_merchant_id`] and
    /// [`Self::merchant_id_by_publishable_key`]'s *value*, because the
    /// question `GET /v1/browser/checkout/origins?key=…` asks is "which
    /// origins belong to the tenant this key names". Built with a merge
    /// rather than a `collect` for `endpoints_by_merchant_id`'s reason: two
    /// clients naming one tenant is refused at boot today, and the day that
    /// relaxes, silently keeping one registration's origins and dropping the
    /// other's would be a security answer decided by iteration order.
    checkout_origins_by_merchant_id: BTreeMap<String, Vec<String>>,
    /// What a payer is told they are paying, keyed on the **tenant** for
    /// [`Self::checkout_origins_by_merchant_id`]'s reason: the question is
    /// asked by the two browser session reads, which have resolved a tenant
    /// from a publishable key and hold no credential at all.
    ///
    /// Only merchants that configured one appear. The reads fall back to the
    /// `merchant_id` itself, so this is `Option`-shaped by absence rather
    /// than by a `None` value — a registration with `display_name: ""` does
    /// not boot (`ConfigError::MalformedDisplayName`).
    ///
    /// First-wins on the merge, unlike the two maps above it, because there
    /// is nothing to combine: two registrations naming one tenant with two
    /// different names is a contradiction rather than a union, and the day
    /// `DuplicateMerchantId` relaxes it has to be decided in configuration
    /// rather than by iteration order. It cannot happen today.
    display_name_by_merchant_id: BTreeMap<String, String>,
    /// The one tenant this deployment serves `/dash/v1` for, if it configured
    /// a `dashboard:` block.
    ///
    /// `None` is a complete answer and the common one — a deployment that
    /// runs no dashboard — and [`crate::router`] reads it as such: the
    /// `/dash/v1` nest is **not mounted at all** in that case, so every
    /// path under it answers the honest 404 rather than a 401 promising a
    /// credential would help.
    ///
    /// A single value, not a map keyed by `client_id` like
    /// [`Self::merchant_id_by_client_id`], because `vpay_config::Dashboard` is a
    /// single value: the console is bound to one tenant, and a map would model a
    /// question — "which of several dashboards is this?" — the configuration
    /// cannot ask.
    dashboard: Option<DashboardBinding>,
    /// Whether a `dashboard:` block is configured: the console (paired keys,
    /// `/svc/v1`). Distinct from [`Self::dashboard`], which is also present for
    /// a deployment that serves `human_login` alone.
    console_configured: bool,
    /// The dashboard OAuth client, present exactly when `human_login` is
    /// served (ADR-0037): the audience and the scope of the staff access token.
    staff: Option<StaffBinding>,
    /// Which ways of authenticating this deployment permits (ADR-0037):
    /// `auth.methods`, resolved. The router reads it to decide whether
    /// `/v1/oauth/token` is mounted and what the discovery document says; the
    /// `/v1` envelope's mode is decided from the same `Config` by
    /// [`crate::envelope::V1Envelope::new`].
    auth_methods: vpay_config::AuthMethods,
    /// This tenant's default `success_url`/`cancel_url` for
    /// `POST /v1/invoices/{id}/pay` (issue #91, D2).
    ///
    /// Keyed on the **tenant**, like [`Self::display_name_by_merchant_id`]
    /// and for the same reason: the question is asked by a route that has
    /// already resolved a merchant, and one merchant may hold several
    /// credentials.
    ///
    /// First-wins on the merge, exactly as `display_name_by_merchant_id` is
    /// and unlike the two list-valued maps: two registrations naming one
    /// tenant with two different "thank you" pages is a contradiction rather
    /// than a union, and the day `DuplicateMerchantId` relaxes it has to be
    /// decided in configuration rather than by iteration order. It cannot
    /// happen today.
    ///
    /// Only merchants that configured at least one of the two appear, so the
    /// common case — a merchant that never pays an invoice through vpay — is
    /// an absence rather than a pair of `None`s.
    invoice_urls_by_merchant_id: BTreeMap<String, InvoiceUrlDefaults>,
    /// Privacy controls (ADR-0020, provisional pending RFC-0002 D3/D6).
    privacy: vpay_config::PrivacyConfig,
}

/// One tenant's default forwarding URLs for `POST /v1/invoices/{id}/pay`,
/// projected out of `vpay_config::oauth::InvoiceDefaults` at boot.
///
/// Its own type rather than a `(Option<String>, Option<String>)`, for
/// [`DashboardBinding`]'s reason: a bare pair at a call site is two values
/// whose order nothing checks, and these two are the answer to "where does
/// this payer go when it works" and "…when it does not" — swapping them sends
/// a paying customer to the cancelled page.
///
/// A projection and not the config type, for [`WebhookEndpointConfig`]'s
/// reason: what is in [`ResourceConfig`] is exactly what a request path is
/// allowed to depend on, and carrying the YAML type would carry whatever else
/// it grows next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceUrlDefaults {
    /// Where a payer goes after a successful invoice payment, when the `pay`
    /// request carries no `success_url` of its own. Validated at **boot**
    /// (`vpay_config`'s `validate_invoice_urls`), and again by the route's
    /// own `checked_forward_url` — see
    /// [`ResourceConfig::invoice_url_defaults`] for why both.
    pub success_url: Option<String>,
    /// Where a payer goes when they abandon it. See [`Self::success_url`].
    pub cancel_url: Option<String>,
}

/// The `dashboard:` block, projected: which tenant the console reads.
///
/// Its own type rather than a bare `String` on [`ResourceConfig`], so a call
/// site cannot pass a `merchant_id` where a client id is meant, and so the day
/// the block grows a second field it is one edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardBinding {
    /// The one tenant `/dash/v1` reads. Boot refuses a value no merchant
    /// registers (`vpay_config::ConfigError::DashboardUnknownMerchant`).
    pub merchant_id: String,
}

/// The `dashboard_client` block, projected, for a deployment that serves
/// `human_login`: which audience and which scope a `/dash/v1` staff access token
/// must carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaffBinding {
    /// The registered client id, which is the audience of every token the
    /// staff authorization-code grant mints (ADR-0017 decision 3).
    pub client_id: String,
    /// The registration's single scope.
    pub scope: String,
}

impl ResourceConfig {
    /// The operator's own icon URL for a rail code or method type, if they set
    /// one (`checkout.rail_icons`).
    #[must_use]
    pub fn rail_icon_override(&self, code: &str) -> Option<&str> {
        self.rail_icons.get(code).map(String::as_str)
    }

    /// The API's public origin, no trailing slash.
    #[must_use]
    pub fn api_public_base_url(&self) -> &str {
        &self.api_public_base_url
    }

    /// Projects a loaded, validated [`Config`].
    ///
    /// Takes `&Config` rather than the pieces so that a field added to the
    /// projection is one edit, and so both binaries build it identically —
    /// a server and a worker disagreeing about which currencies exist would
    /// be a defect with no visible symptom until a charge failed.
    ///
    /// # Errors
    ///
    /// Whatever [`vpay_config::ProviderHost::to_provider_config`] returns —
    /// today, a `providers[].currency` outside
    /// [`vpay_core::Currency`]. `Config::load` has already refused to boot on
    /// that, so this is unreachable for a `Config` that came from a file;
    /// it is `Result` rather than a silent skip because a rail dropped from
    /// this map would make every charge on it answer "unknown rail", which
    /// looks like a merchant's typo rather than our configuration defect.
    pub fn from_config(config: &Config) -> Result<Self, vpay_config::ConfigError> {
        let merchant_id_by_client_id = config
            .merchant_clients
            .iter()
            .map(|client| (client.client_id.clone(), client.merchant_id.clone()))
            .collect();
        let scopes_by_client_id = config
            .merchant_clients
            .iter()
            .map(|client| (client.client_id.clone(), client.scopes.clone()))
            .collect();
        let currency_codes = config
            .currencies
            .iter()
            .map(|entry| entry.code.to_ascii_uppercase())
            .collect();
        // The callback-URL derivation and the currency parse live in
        // `vpay-config`, on the side that owns the YAML shape, so the server
        // and the worker cannot derive a rail's callback URL differently —
        // and so this crate never learns what a config file looks like.
        let rails = config
            .providers
            .iter()
            .map(|provider| {
                let rail = RailConfig {
                    code: provider.code.clone(),
                    enabled: provider.enabled,
                    provider_config: provider.to_provider_config(&config.deployment)?,
                    display_name: provider.display_name.clone(),
                };
                Ok((provider.code.clone(), rail))
            })
            .collect::<Result<BTreeMap<_, _>, vpay_config::ConfigError>>()?;

        let mut endpoints_by_merchant_id: BTreeMap<String, Vec<WebhookEndpointConfig>> =
            BTreeMap::new();
        for client in &config.merchant_clients {
            endpoints_by_merchant_id
                .entry(client.merchant_id.clone())
                .or_default()
                .extend(
                    client
                        .webhooks
                        .iter()
                        .map(|endpoint| WebhookEndpointConfig {
                            id: endpoint.id.clone(),
                            url: endpoint.url.clone(),
                            secrets: endpoint.secrets.clone(),
                        }),
                );
        }

        let merchant_id_by_publishable_key = config
            .merchant_clients
            .iter()
            .flat_map(|client| {
                client
                    .publishable_keys
                    .iter()
                    .map(|key| (key.clone(), client.merchant_id.clone()))
            })
            .collect();

        let mut checkout_origins_by_merchant_id: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut publishable_keys_by_merchant_id: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut display_name_by_merchant_id: BTreeMap<String, String> = BTreeMap::new();
        let mut invoice_urls_by_merchant_id: BTreeMap<String, InvoiceUrlDefaults> = BTreeMap::new();
        for client in &config.merchant_clients {
            // Only when the registration configured at least one, so an
            // absent entry means "this merchant set none" rather than "this
            // merchant set two `None`s" — the distinction
            // `invoice_url_defaults` answers `None` for either way, and the
            // one that keeps the map the size of what an operator wrote.
            if client.invoices.success_url.is_some() || client.invoices.cancel_url.is_some() {
                invoice_urls_by_merchant_id
                    .entry(client.merchant_id.clone())
                    .or_insert_with(|| InvoiceUrlDefaults {
                        success_url: client.invoices.success_url.clone(),
                        cancel_url: client.invoices.cancel_url.clone(),
                    });
            }
            if let Some(display_name) = client.display_name.as_deref() {
                display_name_by_merchant_id
                    .entry(client.merchant_id.clone())
                    .or_insert_with(|| display_name.to_owned());
            }
            checkout_origins_by_merchant_id
                .entry(client.merchant_id.clone())
                .or_default()
                .extend(client.checkout_origins.iter().cloned());
            publishable_keys_by_merchant_id
                .entry(client.merchant_id.clone())
                .or_default()
                .extend(client.publishable_keys.iter().cloned());
        }

        let auth_methods = config.auth_methods()?;
        let human_login = auth_methods.human_login_served();
        Ok(Self {
            livemode: config.deployment.livemode,
            api_public_base_url: config
                .deployment
                .public_base_url
                .trim_end_matches('/')
                .to_owned(),
            rail_icons: config.checkout.rail_icons.clone(),
            merchant_id_by_client_id,
            scopes_by_client_id,
            currency_codes,
            rails,
            endpoints_by_merchant_id,
            merchant_id_by_publishable_key,
            publishable_keys_by_merchant_id,
            // Normalised **once**, at boot, rather than at every link vpay
            // mints: `https://checkout.example/` and
            // `https://checkout.example` are the same origin and an operator
            // may write either, but `format!("{base}/c/{id}")` over the first
            // produces `//c/…`, which is a protocol-relative URL — a
            // different host entirely. Doing it here means there is one
            // answer rather than one per call site.
            //
            // Only the trailing slash: a path prefix is legal (see
            // `CheckoutConfig::public_base_url`) and must survive.
            checkout_public_base_url: config
                .checkout
                .public_base_url
                .as_deref()
                .map(|base| base.trim_end_matches('/').to_owned()),
            checkout_origins_by_merchant_id,
            display_name_by_merchant_id,
            // Cloned rather than referenced for the reason every other field
            // here is: `ResourceConfig` outlives the `Config` it was
            // projected from, and the projection is what `AppState` holds.
            //
            // The tenant is `dashboard.merchant_id`; on a deployment that
            // serves `human_login` and configured no `dashboard:` it is the
            // dashboard client's, which `validate_all` proved equal whenever
            // both are written.
            dashboard: config
                .dashboard
                .as_ref()
                .map(|dashboard| dashboard.merchant_id.clone())
                .or_else(|| {
                    human_login
                        .then_some(config.dashboard_client.as_ref())
                        .flatten()
                        .map(|client| client.merchant_id.clone())
                })
                .map(|merchant_id| DashboardBinding { merchant_id }),
            console_configured: config.dashboard.is_some(),
            staff: human_login
                .then_some(config.dashboard_client.as_ref())
                .flatten()
                .map(|client| StaffBinding {
                    client_id: client.client_id.clone(),
                    scope: client.scope.clone(),
                }),
            invoice_urls_by_merchant_id,
            routing_weights: config.routing.weights(),
            auth_methods,
            privacy: config.privacy.clone(),
        })
    }

    /// The ways of authenticating this deployment permits (`auth.methods`).
    #[must_use]
    pub fn auth_methods(&self) -> &vpay_config::AuthMethods {
        &self.auth_methods
    }

    /// Ranks this deployment's rails for one payment of `method_type` in
    /// `currency_code`, and picks one (ADR-0029 D7, D10; RFC-0008 as revised
    /// on 2026-10-23).
    ///
    /// Every **configured** rail is a candidate the router considers, so the
    /// decision row says why each one was or was not used: an unlinked rail
    /// serves nothing (boot refuses one anyway), a disabled one is
    /// `not_enabled`. What a rail serves is its adapter's declaration
    /// (`Capabilities::method_types`), never a code comparison here.
    ///
    /// The one call both payer paths make, render (the checkout's rail list)
    /// and confirm, so the two cannot rank differently on the same inputs.
    #[must_use]
    pub fn route(
        &self,
        adapters: &BTreeMap<String, Box<dyn vpay_provider::ProviderAdapter>>,
        method_type: vpay_core::routing::MethodType,
        currency_code: &str,
        pin: Option<&str>,
    ) -> vpay_core::routing::Decision {
        let candidates: Vec<vpay_core::routing::Candidate<'_>> = self
            .rails
            .values()
            .map(|rail| vpay_core::routing::Candidate {
                rail: rail.code(),
                serves: adapters
                    .get(rail.code())
                    .map(|adapter| adapter.capabilities().method_types)
                    .unwrap_or_default(),
                enabled: rail.enabled,
                settles_currency: rail.currency().code() == currency_code,
            })
            .collect();
        vpay_core::routing::route(method_type, &candidates, &self.routing_weights, pin)
    }

    /// `deployment.livemode`, stamped on every object this deployment
    /// returns. A label, never a branch (ADR-0003).
    #[must_use]
    pub fn livemode(&self) -> bool {
        self.livemode
    }

    /// The tenant a token's `client_id` acts for, or `None` if this
    /// deployment has no registration for it.
    ///
    /// `None` is reachable in one real situation: a token minted before a
    /// config change that removed the client, presented inside its
    /// remaining TTL. The middleware answers 403 for it — the credential is
    /// genuine, and there is no longer a tenant it may act on.
    #[must_use]
    pub fn merchant_id_for(&self, client_id: &str) -> Option<&str> {
        self.merchant_id_by_client_id
            .get(client_id)
            .map(String::as_str)
    }

    /// Whether a bearer token may exercise `scope`: its own `scope` claim
    /// **and** the registration's current YAML `scopes` both hold it.
    ///
    /// The signed path reads the registration's scopes live
    /// (`MerchantKeyResolver::merchant_for_thumbprint`), so a scope removed from
    /// the YAML and applied by a restart takes effect on the next request. A
    /// token minted before the restart still carries the scope it was issued
    /// with, and trusting that claim alone would keep the scope alive for the
    /// token's remaining lifetime; the intersection makes the two doors agree.
    /// A client with no registration holds nothing.
    #[must_use]
    pub fn token_holds(&self, claims: &crate::resource_auth::ResourceClaims, scope: &str) -> bool {
        claims.has_scope(scope)
            && self
                .scopes_by_client_id
                .get(&claims.subject)
                .is_some_and(|granted| granted.iter().any(|held| held == scope))
    }

    /// The scopes granted to a client_id by current YAML configuration.
    #[must_use]
    pub fn scopes_for_client(&self, client_id: &str) -> Option<&[String]> {
        self.scopes_by_client_id.get(client_id).map(Vec::as_slice)
    }

    /// The salt used to HMAC-SHA256 account-holder lookup phone numbers in audit logs.
    #[must_use]
    pub fn lookup_audit_salt(&self) -> Option<&str> {
        self.privacy.lookup_audit_salt.as_deref()
    }

    /// The rate limit policy for account-holder lookups.
    #[must_use]
    pub fn lookup_rate_limit(&self) -> Option<vpay_config::RateLimitPolicy> {
        self.privacy.lookup_rate_limit
    }

    /// This tenant's configured default forwarding URLs for
    /// `POST /v1/invoices/{id}/pay`, or `None` if it configured neither
    /// (issue #91, D2).
    ///
    /// # It is a default and never a ceiling
    ///
    /// `pay` resolves request-then-this, so a request that carries its own
    /// `success_url` wins. That is what makes the key safe to add to an
    /// existing deployment: no request that worked before behaves
    /// differently after.
    ///
    /// # Why the value is validated twice
    ///
    /// `vpay_config`'s `validate_invoice_urls` refuses a malformed value at
    /// **boot**, so an operator's typo is a deployment that will not start
    /// rather than a `400` blaming the merchant. The route then puts whatever
    /// it resolved — configured or passed — through
    /// `checkout_sessions::checked_forward_url` anyway, so there is exactly
    /// one rule deciding whether a payer may be sent somewhere and it is the
    /// same one on both paths. Trusting the boot check and skipping the
    /// second is how a configured URL ends up admitted by rules a passed one
    /// is not.
    #[must_use]
    pub fn invoice_url_defaults(&self, merchant_id: &str) -> Option<&InvoiceUrlDefaults> {
        self.invoice_urls_by_merchant_id.get(merchant_id)
    }

    /// The `/dash/v1` binding, or `None` if this deployment configured no
    /// dashboard.
    ///
    /// Read in exactly two places, and both of them fail closed on `None`:
    /// [`crate::router`] does not mount the nests, and the console scope step
    /// (`envelope::console::dash_scope`) refuses every request that somehow
    /// reaches it anyway. The second is not redundant with the first — a
    /// router assembled by a test, or by a future binary, is not obliged to
    /// consult the first.
    #[must_use]
    pub fn dashboard(&self) -> Option<&DashboardBinding> {
        self.dashboard.as_ref()
    }

    /// Whether this deployment configured a `dashboard:` block, i.e. serves the
    /// console's paired keys and `/svc/v1`. `/dash/v1` can be mounted without
    /// it, for a deployment that serves `human_login` alone
    /// ([`Self::staff_binding`]).
    #[must_use]
    pub fn console_configured(&self) -> bool {
        self.console_configured
    }

    /// The dashboard OAuth client's audience and scope, or `None` when
    /// `human_login` is not served. `Some` is the one condition under which the
    /// `/dash/v1` scope step accepts a bearer token.
    #[must_use]
    pub fn staff_binding(&self) -> Option<&StaffBinding> {
        self.staff.as_ref()
    }

    /// Whether `merchant_id` is one this deployment's `merchant_clients`
    /// registers — the one validation an admin's `/dash/v1` `?merchant_id=`
    /// override needs ([ADR-0018](../../../../docs/adr/0018-cross-tenant-admin-reads.md)).
    ///
    /// Reused from [`Self::merchant_id_by_client_id`] rather than a second
    /// map built at the same time: every `merchant_clients` entry is already
    /// a value in it, so a merchant with no registered client could not read
    /// `/v1` either and naming it here would be a distinction with no
    /// registration behind it. Answering `false` for an unknown tenant turns
    /// an operator's typo into a `400` naming the parameter, rather than the
    /// silently empty page a real-but-wrong tenant already gives — the same
    /// "an unknown value is not an empty answer" rule this crate's `status`
    /// filter already follows.
    #[must_use]
    pub fn is_known_merchant(&self, merchant_id: &str) -> bool {
        self.merchant_id_by_client_id
            .values()
            .any(|known| known == merchant_id)
    }

    /// The tenant a publishable key names, or `None` if this deployment has
    /// no registration carrying it.
    ///
    /// **`None` is the common case and is not an error.** Most deployments
    /// register no publishable keys at all, and a payer's browser is an
    /// unauthenticated caller that can send anything — so this answering
    /// `None` is what a mistyped key, a retired key, or a key from another
    /// deployment all look like, and [`crate::browser::authenticate`] turns
    /// every one of them into the same 404 as a wrong `client_secret`.
    ///
    /// Deliberately **not** a `merchant_id_for` overload: the two resolve
    /// different things (a credential vs. a browser-side tenant label) from
    /// different namespaces, and one function taking either would be one
    /// `client_id` typo away from letting a merchant's own id act as a
    /// publishable key.
    #[must_use]
    pub fn merchant_id_for_publishable_key(&self, key: &str) -> Option<&str> {
        self.merchant_id_by_publishable_key
            .get(key)
            .map(String::as_str)
    }

    /// Whether `code` (upper-case ISO 4217) is one this deployment admits.
    ///
    /// Two gates, not one: [`vpay_core::Currency`] says the *system* knows
    /// the code, this says the *deployment* configured it. A deployment that lists
    /// only XAF must not accept an EUR intent it has no rail configured to
    /// charge.
    #[must_use]
    pub fn admits_currency(&self, code: &str) -> bool {
        self.currency_codes.contains(code)
    }

    /// The rail configured under `code`, whether or not it is enabled.
    #[must_use]
    pub fn rail(&self, code: &str) -> Option<&RailConfig> {
        self.rails.get(code)
    }

    /// The rail configured under `code`, if it is enabled for new charges.
    #[must_use]
    pub fn enabled_rail(&self, code: &str) -> Option<&RailConfig> {
        self.rails.get(code).filter(|rail| rail.enabled)
    }

    /// The codes of every **enabled** rail that settles `currency_code`, in
    /// code order.
    ///
    /// The one caller is `POST /v1/invoices/{id}/pay`: an invoice mints its
    /// payment intent without the merchant naming any rails, so vpay names
    /// the deployment's own — the payer follows a link out of an e-mail and
    /// has no merchant process deciding which rail to offer them.
    ///
    /// It filters on the rail's own `providers[].currency`, the same field
    /// the confirm path reconciles against the intent's
    /// (`vpay_api::v1::payment_intents`' `currencies_agree`): offering a rail
    /// that settles another currency would render a button every tap of
    /// which is a `400`. The result is empty when the deployment configured
    /// no enabled rail in this currency, and the caller refuses rather than
    /// minting an intent with no rail — an intent with an empty
    /// `payment_method_types` is one the checkout page renders as its
    /// `no_supported_rail` refusal, which is the bug this exists to close.
    ///
    /// Code order (a `BTreeMap`'s key order) rather than the YAML's provider
    /// order: `rails` has already lost the operator's order by the time a
    /// request reads it, and a deterministic order is what a test can pin.
    #[must_use]
    pub fn enabled_rails_for_currency(&self, currency_code: &str) -> Vec<String> {
        self.rails
            .values()
            .filter(|rail| rail.enabled && rail.currency().code() == currency_code)
            .map(|rail| rail.code.clone())
            .collect()
    }

    /// This merchant's webhook endpoints, or an empty slice.
    ///
    /// An empty slice is a *complete* answer and not a missing entry: a
    /// merchant who has configured none still has their events fanned out
    /// (to nothing) and marked `done`, because the alternative is a backlog
    /// index that grows forever (`vpay_worker::webhooks::handle_fan_out`).
    #[must_use]
    pub fn endpoints_for(&self, merchant_id: &str) -> &[WebhookEndpointConfig] {
        self.endpoints_by_merchant_id
            .get(merchant_id)
            .map_or(&[], Vec::as_slice)
    }

    /// This tenant's publishable keys, in configuration order, or an empty
    /// slice.
    ///
    /// The **inverse** of [`Self::merchant_id_for_publishable_key`], and both
    /// exist because the two surfaces ask opposite questions. A payer's
    /// browser presents a key and vpay resolves the tenant; a merchant
    /// creating a checkout session already *is* the tenant and vpay has to
    /// choose — or check — the key every payer link will carry.
    ///
    /// Order is the operator's, not `BTreeMap`'s: `first()` is the default a
    /// session pins when a merchant names none, and "the first key in the
    /// registration" is a rule an operator can read off their own YAML.
    ///
    /// An empty slice means this tenant has no browser surface at all, which
    /// is the fail-closed default. `POST /v1/checkout/sessions` refuses for
    /// them rather than minting a link whose `?key=` names nothing — see
    /// `crate::v1::checkout_sessions`.
    #[must_use]
    pub fn publishable_keys_for(&self, merchant_id: &str) -> &[String] {
        self.publishable_keys_by_merchant_id
            .get(merchant_id)
            .map_or(&[], Vec::as_slice)
    }

    /// Where this deployment's checkout app is served from, with no trailing
    /// slash, or `None` if it serves none.
    ///
    /// **`None` is not an error and not a stub.** Most deployments of this
    /// repository serve no checkout page; `POST /v1/checkout/sessions`
    /// answers `checkout_not_configured` for them rather than minting a `url`
    /// that resolves to nothing, which is the honest behaviour AGENTS.md's
    /// second rule asks for.
    ///
    /// The trailing slash is stripped in [`ResourceConfig::from_config`], so
    /// a caller may always append `/c/{id}` — see that function.
    #[must_use]
    pub fn checkout_public_base_url(&self) -> Option<&str> {
        self.checkout_public_base_url.as_deref()
    }

    /// The origins allowed to frame this tenant's embedded checkout page, or
    /// an empty slice.
    ///
    /// An empty slice is a *complete* answer and the fail-closed one: it
    /// means no site may embed, and the checkout app turns it into
    /// `frame-ancestors 'none'`. It is deliberately indistinguishable from
    /// "no such tenant", because
    /// `GET /v1/browser/checkout/origins?key=…` is unauthenticated and an
    /// answer that told an unknown key apart from a configured-but-empty one
    /// would let anyone enumerate which merchants a deployment serves — the
    /// same property `browser::authenticate`'s uniform 404 exists for.
    #[must_use]
    pub fn checkout_origins_for(&self, merchant_id: &str) -> &[String] {
        self.checkout_origins_by_merchant_id
            .get(merchant_id)
            .map_or(&[], Vec::as_slice)
    }

    /// What a payer is told they are paying: this tenant's configured
    /// `merchant_clients[].display_name`, or `None` when it has none.
    ///
    /// # Why `None` and not a fallback
    ///
    /// A payer is being asked to hand over money on the strength of
    /// recognising who they are paying, and every other identifier this
    /// system holds for a merchant — the tenant id, the `client_id` — is an
    /// internal one. Rendering one of those as a name would be the
    /// fabrication AGENTS.md's second rule forbids; rendering nothing is
    /// honest, and the checkout page paints a neutral heading for it
    /// (`frontends/apps/checkout/src/lib/machine.rs`'s `merchantOf`, Step 9
    /// lane 3b). The fix for a nameless merchant is configuration, and
    /// `config/application.yml` says so beside the field.
    ///
    /// Borrowed, so the two reads that call it copy once into the response
    /// they are building and never for the lookup.
    #[must_use]
    pub fn merchant_display_name(&self, merchant_id: &str) -> Option<&str> {
        self.display_name_by_merchant_id
            .get(merchant_id)
            .map(String::as_str)
    }

    /// Every merchant's endpoints, as `(merchant_id, endpoints)` pairs —
    /// what the **worker binary** feeds `EndpointRegistry::from_pairs`.
    ///
    /// Pairs rather than the map itself because that is the shape
    /// `vpay_worker::webhooks::EndpointRegistry::from_pairs` takes, and
    /// because it is the shape that stays correct if a merchant ever ends up
    /// described by two entries. This crate cannot build the registry itself
    /// — see [`WebhookEndpointConfig`] for the dependency direction that
    /// forbids it.
    pub fn webhook_endpoints(&self) -> impl Iterator<Item = (&str, &[WebhookEndpointConfig])> + '_ {
        self.endpoints_by_merchant_id
            .iter()
            .map(|(merchant_id, endpoints)| (merchant_id.as_str(), endpoints.as_slice()))
    }
}

#[cfg(test)]
mod tests {
    use vpay_config::{CurrencyEntry, Deployment, HostEntry, ProviderHost};

    use super::*;

    /// The projection fixture, shared with `checkout_sessions`' own tests so
    /// they exercise a `ResourceConfig` built the same way this module's do —
    /// a second hand-built fixture would be a second chance for the two to
    /// disagree about what a registration looks like.
    pub(crate) fn config() -> Config {
        Config {
            deployment: Deployment {
                name: "test".to_owned(),
                livemode: false,
                public_base_url: "https://api.vpay.test/".to_owned(),
                surfaces: None,
                legal_entity: None,
            },
            providers: vec![
                ProviderHost {
                    code: "mtn_momo".to_owned(),
                    enabled: true,
                    host: HostEntry {
                        url: "https://mtn.example".to_owned(),
                        label: "mtn".to_owned(),
                    },
                    settings: BTreeMap::from([("k".to_owned(), "v".to_owned())]),
                    callback_url: None,
                    currency: "XAF".to_owned(),
                    credentials: BTreeMap::from([("api_key".to_owned(), "secret".to_owned())]),
                    display_name: None,
                    callbacks: None,
                },
                ProviderHost {
                    code: "orange_money".to_owned(),
                    enabled: false,
                    host: HostEntry {
                        url: "https://orange.example".to_owned(),
                        label: "orange".to_owned(),
                    },
                    settings: BTreeMap::new(),
                    callback_url: None,
                    currency: "XAF".to_owned(),
                    credentials: BTreeMap::new(),
                    display_name: None,
                    callbacks: None,
                },
            ],
            currencies: vec![CurrencyEntry {
                code: "XAF".to_owned(),
                exponent: 0,
            }],
            merchant_clients: vec![crate::test_fixtures::merchant(
                "acme-cameroon",
                &["payments:write"],
            )],
            webhooks: vpay_config::WebhookPolicy::default(),
            checkout: vpay_config::CheckoutConfig::default(),
            dashboard: None,
            dashboard_client: None,
            staff_auth: None,
            service_clients: Vec::new(),
            routing: Default::default(),
            auth: Default::default(),
            privacy: vpay_config::PrivacyConfig::default(),
        }
    }

    /// A token is held to its own `scope` claim **and** the registration's
    /// current YAML `scopes`: removing a scope from the YAML takes it away from
    /// every token, an extra claim on a token adds nothing, and a client with
    /// no registration holds nothing.
    #[test]
    fn a_token_holds_only_what_its_claim_and_the_registrations_yaml_both_name() {
        use crate::resource_auth::ResourceClaims;
        let mut config = config();
        config.merchant_clients = vec![crate::test_fixtures::merchant(
            "acme-cameroon",
            &[SCOPE_PAYMENTS_READ],
        )];
        let resource_config = ResourceConfig::from_config(&config).expect("projects");
        let claims = |sub: &str, scopes: &[&str]| ResourceClaims {
            subject: sub.to_owned(),
            scope: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
            merchant: None,
        };

        let both = claims(
            "acme-cameroon",
            &[SCOPE_PAYMENTS_READ, SCOPE_PAYMENTS_WRITE],
        );
        assert!(resource_config.token_holds(&both, SCOPE_PAYMENTS_READ));
        assert!(
            !resource_config.token_holds(&both, SCOPE_PAYMENTS_WRITE),
            "the token claims write; the YAML no longer grants it"
        );
        let write_only = claims("acme-cameroon", &[SCOPE_PAYMENTS_WRITE]);
        assert!(!resource_config.token_holds(&write_only, SCOPE_PAYMENTS_READ));
        assert!(!resource_config.token_holds(&write_only, SCOPE_PAYMENTS_WRITE));
        let stranger = claims("someone-else", &[SCOPE_PAYMENTS_READ]);
        assert!(!resource_config.token_holds(&stranger, SCOPE_PAYMENTS_READ));
    }

    /// Every method the surface can be reached with, and what it costs.
    ///
    /// The two that matter: a read scope must not authorise a `POST` (a
    /// reconciliation credential must not be able to take a payment), and a
    /// method no route answers must not fall through on a read scope — the
    /// middleware sees it before the router's `405` does.
    #[test]
    fn only_a_write_scope_authorises_a_method_that_is_not_a_read() {
        for method in [Method::GET, Method::HEAD] {
            assert_eq!(
                required_scopes(&method),
                [SCOPE_PAYMENTS_READ, SCOPE_PAYMENTS_WRITE],
                "{method} is a read"
            );
        }
        for method in [
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ] {
            assert_eq!(
                required_scopes(&method),
                [SCOPE_PAYMENTS_WRITE],
                "{method} must need the write scope"
            );
        }
    }

    /// The scope strings are a wire contract shared with every merchant's
    /// YAML registration and with the `scope` claim the OP mints, so they
    /// are pinned as literals here: a rename that only touched the constants
    /// would compile, pass every other test, and silently refuse every token
    /// already registered against the old spelling.
    #[test]
    fn the_scope_names_are_the_ones_registrations_are_written_against() {
        assert_eq!(SCOPE_PAYMENTS_WRITE, "payments:write");
        assert_eq!(SCOPE_PAYMENTS_READ, "payments:read");
    }

    #[test]
    fn a_clients_tenant_comes_from_config_not_from_the_client_id() {
        let resource_config = ResourceConfig::from_config(&config())
            .expect("the fixture's rails project onto the port");
        assert_eq!(
            resource_config.merchant_id_for("acme-cameroon"),
            Some("acme-cameroon-tenant"),
            "the tenant is the configured merchant_id, never the client_id"
        );
        assert_eq!(resource_config.merchant_id_for("someone-else"), None);
    }

    #[test]
    fn a_disabled_rail_is_configured_but_not_offered() {
        let resource_config = ResourceConfig::from_config(&config())
            .expect("the fixture's rails project onto the port");
        assert!(resource_config.rail("orange_money").is_some());
        assert!(
            resource_config.enabled_rail("orange_money").is_none(),
            "a disabled rail must not be selectable for a new charge"
        );
        assert!(resource_config.enabled_rail("mtn_momo").is_some());
    }

    /// What a rail call is handed: the derived callback URL (with the
    /// config's trailing slash not surviving into it), the rail's *own*
    /// currency from the YAML rather than a charge's, and the credentials
    /// verbatim.
    ///
    /// The derivation itself is `vpay-config`'s and is tested there; this
    /// asserts that the projection reaches a request path intact, which is
    /// the part that would break if `ResourceConfig` ever grew a second
    /// copy of the rule.
    #[test]
    fn the_callback_url_is_derived_from_the_public_base_url() {
        let resource_config = ResourceConfig::from_config(&config())
            .expect("the fixture's rails project onto the port");
        let rail = resource_config.rail("mtn_momo").expect("mtn is configured");
        let provider_config = rail.provider_config();
        assert_eq!(
            provider_config.callback_url,
            "https://api.vpay.test/provider/mtn_momo/callback"
        );
        assert_eq!(provider_config.base_url, "https://mtn.example");
        assert_eq!(provider_config.currency, vpay_core::Currency::Xaf);
        assert_eq!(
            provider_config
                .credentials
                .get("api_key")
                .map(String::as_str),
            Some("secret")
        );
    }

    /// The endpoint table is keyed on the **tenant**, not the credential.
    ///
    /// This is `docs/plans/2026-09-03-step5-webhooks.md`'s S5 in one
    /// assertion: `events.merchant_id` is the fan-out key, and a table keyed
    /// on `client_id` — which is what the projection beside it uses — would
    /// look up the endpoints of whichever credential happened to be asked
    /// about. The fixture's client id and merchant id deliberately differ,
    /// so a projection that confused the two fails here rather than
    /// delivering a merchant's events to nobody.
    #[test]
    fn webhook_endpoints_are_keyed_on_the_tenant_and_not_on_the_credential() {
        let mut config = config();
        let client = config
            .merchant_clients
            .first_mut()
            .expect("the fixture registers one merchant");
        client.webhooks = vec![vpay_config::WebhookEndpoint {
            id: "primary".to_owned(),
            url: "https://hooks.acme.example/vpay".to_owned(),
            secrets: vec!["whsec-never-log-me".to_owned()],
        }];

        let resource_config = ResourceConfig::from_config(&config)
            .expect("the fixture's rails project onto the port");

        let endpoints = resource_config.endpoints_for("acme-cameroon-tenant");
        assert_eq!(endpoints.len(), 1, "the tenant has one endpoint");
        let endpoint = endpoints.first().expect("one endpoint");
        assert_eq!(endpoint.id(), "primary");
        assert_eq!(endpoint.url(), "https://hooks.acme.example/vpay");
        assert_eq!(endpoint.secrets(), ["whsec-never-log-me".to_owned()]);

        // The credential's own id is not a tenant and resolves to nothing.
        assert!(resource_config.endpoints_for("acme-cameroon").is_empty());
        // A merchant nobody registered gets an empty slice, not a panic and
        // not a `None` a caller could mistake for "not configured yet".
        assert!(resource_config.endpoints_for("someone-else").is_empty());

        // The pairs the worker binary feeds `EndpointRegistry::from_pairs`.
        let pairs: Vec<&str> = resource_config
            .webhook_endpoints()
            .map(|(merchant_id, _)| merchant_id)
            .collect();
        assert_eq!(pairs, ["acme-cameroon-tenant"]);
    }

    /// `ResourceConfig` lives in the server's `AppState` for the life of the
    /// process, so anything it holds is one `{:?}` away from a log — and a
    /// webhook secret in a log is a forged webhook.
    ///
    /// The endpoint id and URL stay visible on purpose: they are already in
    /// the delivery rows and in the merchant's own configuration, and an
    /// operator asking "why did this merchant get no webhook?" needs to see
    /// what was actually loaded.
    #[test]
    fn a_resource_configs_debug_output_never_contains_a_webhook_secret() {
        let mut config = config();
        config
            .merchant_clients
            .first_mut()
            .expect("the fixture registers one merchant")
            .webhooks = vec![vpay_config::WebhookEndpoint {
            id: "primary".to_owned(),
            url: "https://hooks.acme.example/vpay".to_owned(),
            secrets: vec!["whsec-never-log-me".to_owned()],
        }];

        let formatted = format!(
            "{:?}",
            ResourceConfig::from_config(&config).expect("the fixture projects onto the port")
        );

        assert!(!formatted.contains("whsec-never-log-me"), "{formatted}");
        assert!(formatted.contains("[1 redacted]"), "{formatted}");
        assert!(formatted.contains("hooks.acme.example"), "{formatted}");
    }

    /// The browser surface's first step: a publishable key resolves to a
    /// tenant, and to nothing else.
    ///
    /// The fixture's `client_id`, `merchant_id` and publishable key are three
    /// different strings on purpose. A projection that keyed this map on the
    /// credential — which is what the map beside it does — would pass every
    /// other test in this file and would then authenticate a payer against
    /// whichever merchant happened to share a name with their key.
    #[test]
    fn a_publishable_key_resolves_to_a_tenant_and_a_client_id_does_not() {
        let mut config = config();
        config
            .merchant_clients
            .first_mut()
            .expect("the fixture registers one merchant")
            .publishable_keys = vec!["pk_test_acmecameroonsandbox01".to_owned()];

        let resource_config = ResourceConfig::from_config(&config)
            .expect("the fixture's rails project onto the port");

        assert_eq!(
            resource_config.merchant_id_for_publishable_key("pk_test_acmecameroonsandbox01"),
            Some("acme-cameroon-tenant")
        );
        // The credential's own id is not a publishable key, and neither is
        // the tenant: the browser namespace is separate from both.
        assert_eq!(
            resource_config.merchant_id_for_publishable_key("acme-cameroon"),
            None
        );
        assert_eq!(
            resource_config.merchant_id_for_publishable_key("acme-cameroon-tenant"),
            None
        );
        // And a key nobody registered — a payer can send anything.
        assert_eq!(
            resource_config.merchant_id_for_publishable_key("pk_test_neverregisteredanywhere"),
            None
        );
    }

    /// The fail-closed default: a deployment that registered no publishable
    /// keys resolves nothing, so its `/v1/browser` surface answers 404 to
    /// every request rather than falling back to a tenant.
    #[test]
    fn a_deployment_with_no_publishable_keys_resolves_nothing() {
        let resource_config = ResourceConfig::from_config(&config())
            .expect("the fixture's rails project onto the port");
        assert_eq!(
            resource_config.merchant_id_for_publishable_key("pk_test_anythingatall000000"),
            None
        );
    }

    #[test]
    fn a_currency_the_deployment_did_not_configure_is_not_admitted() {
        let resource_config = ResourceConfig::from_config(&config())
            .expect("the fixture's rails project onto the port");
        assert!(resource_config.admits_currency("XAF"));
        // A currency `vpay_core::Currency` knows, that this deployment did
        // not list. Both gates have to pass — see `admits_currency`.
        assert!(!resource_config.admits_currency("EUR"));
    }

    /// The Refund resource's whole mounted surface, pinned as a literal.
    ///
    /// **Five methods over three paths since 2026-09-16** (RFC-0003 § 2). It
    /// said "one method, and it is a read" from issue #45 until Wave 3, and
    /// the reason it did is worth keeping: a create with no handler behind it
    /// would have been a route in this table that takes no money back. That
    /// handler exists now, and the rails' own state is unchanged and is
    /// stated where a reader will actually meet it — in `v1::refunds`' module
    /// header, on the [`V1_ROUTES`] entries themselves, and in
    /// `docs/status.md` — rather than here, where it would be a claim about
    /// rails in a test about routing.
    ///
    /// Decisive in both directions. Delete any entry and this fails naming it
    /// — deleting `/refunds/{id}` is the same mutation that turns
    /// `backends/tests/integration/tests/refunds.rs` from a `resource_missing`
    /// `404` into an `unknown_route` one, a difference no status code alone
    /// would show. Add a method (a `DELETE` on a refund, a `PATCH` beside the
    /// update) and it fails too, which is the direction that matters now that
    /// the resource writes: every route here is walked by
    /// `every_registered_v1_path_answers_401_without_a_token`, and a route
    /// that is not in this constant does not exist (issue #159).
    #[test]
    fn the_refund_resource_is_mounted_for_exactly_five_methods() {
        let refund_routes: Vec<(&str, &[&str])> = V1_ROUTES
            .iter()
            .filter(|route| route.path.starts_with("/refunds"))
            .map(|route| (route.path, route.methods))
            .collect();

        assert_eq!(
            refund_routes,
            vec![
                ("/refunds", &["POST", "GET"][..]),
                ("/refunds/{id}", &["GET", "POST"][..]),
                ("/refunds/{id}/cancel", &["POST"][..]),
            ],
            "the four routes RFC-0003 § 2 documents, plus the read issue #45 shipped first"
        );
    }

    /// Every mounted `/v1` route has a declared scope policy (56-8, ADR-0020 §5).
    ///
    /// Authorisation is route-declared rather than method-inferred: every entry
    /// in `V1_ROUTES` must declare which scopes it requires for each method it answers,
    /// and `required_scopes_for` must resolve both the relative route template and
    /// the `/v1`-prefixed template to that policy.
    #[test]
    fn every_mounted_v1_route_has_a_declared_scope_policy() {
        assert!(!V1_ROUTES.is_empty(), "V1_ROUTES must not be empty");
        for route in V1_ROUTES {
            assert!(
                !route.methods.is_empty(),
                "route {} must answer at least one method",
                route.path
            );
            for method_str in route.methods {
                let method = Method::from_bytes(method_str.as_bytes()).expect("valid HTTP method");
                let scopes = (route.scopes)(&method);
                assert!(
                    !scopes.is_empty(),
                    "route {} {} has an empty declared scope policy",
                    route.path,
                    method
                );
                assert_eq!(
                    required_scopes_for(route.path, &method),
                    Some(scopes),
                    "required_scopes_for relative path mismatch for {} {}",
                    route.path,
                    method
                );
                let nested = format!("{V1_NEST}{}", route.path);
                assert_eq!(
                    required_scopes_for(&nested, &method),
                    Some(scopes),
                    "required_scopes_for nested path mismatch for {nested} {method}"
                );
            }
        }
    }

    /// A `HEAD` to `/v1/account_holders` is held to the route's `GET` policy,
    /// not the method-based default (PR #396, P2).
    ///
    /// Axum serves `HEAD` from the same handler as `GET`, so a payments-only
    /// credential must not be able to trigger the rail lookup via `HEAD` while
    /// an account-holders-only one is refused — the scope middleware must
    /// demand `account_holders:read` either way.
    #[test]
    fn a_head_to_account_holders_uses_the_get_scope_policy() {
        let head = Method::HEAD;
        assert_eq!(
            required_scopes_for("/account_holders", &head),
            Some(&[SCOPE_ACCOUNT_HOLDERS_READ][..]),
            "HEAD /v1/account_holders must require account_holders:read, exactly as GET does"
        );
        assert_eq!(
            required_scopes_for("/v1/account_holders", &head),
            Some(&[SCOPE_ACCOUNT_HOLDERS_READ][..]),
            "the /v1-prefixed template must resolve the same way"
        );
    }
}

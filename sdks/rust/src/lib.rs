//! Merchant SDK for vpay's `/v1` API.
//!
//! Implements the wire contract in `docs/flows/merchant-auth.md`: every request
//! is a COSE_Sign1 message under the merchant's Ed25519 key and every answer is
//! one under vpay's pinned response key (the signed transport, VP-3/VP-5; there
//! are no access tokens), carrying the same Stripe-shaped form-encoded requests
//! and JSON answers the SDK always spoke, plus outbound-webhook verification.
//!
//! **Part of the resource half has a server to talk to; part does not.**
//! [`BalanceResource`] has no route and reaches the honest 404.
//! `backends/tests/integration/tests/signed_transport.rs` and the `customers`
//! suite drive this crate against the real server; see `docs/status.md` and
//! this crate's own `README.md` "Status" section for exactly what is, and is
//! not, proven by this crate's tests.
//!
//! # Quick start
//!
//! ```no_run
//! use vpay_sdk::{Client, Credentials, RequestOptions, ServerKeys};
//! use vpay_sdk::payment_intents::{CreatePaymentIntentParams, PaymentMethodType};
//!
//! # async fn run() -> Result<(), vpay_sdk::Error> {
//! // The merchant's Ed25519 seed (32 bytes, unpadded base64url) and the two
//! // response keys vpay's operator published.
//! let credentials = Credentials::ed25519_seed_base64url("merchant_a", "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc")?;
//! let server_keys = ServerKeys::from_base64url(
//!     "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE",
//!     "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI",
//! )?;
//! let client = Client::builder("https://api.vpay.example")
//!     .credentials(credentials)
//!     .server_keys(server_keys)
//!     .build()?;
//!
//! let intent = client
//!     .payment_intents()
//!     .create(
//!         CreatePaymentIntentParams {
//!             amount: 5000,
//!             currency: "xaf".to_string(),
//!             payment_method_types: vec![PaymentMethodType::MtnMomo],
//!             ..Default::default()
//!         },
//!         RequestOptions::new(),
//!     )
//!     .await?;
//! println!("{}", intent.id);
//! # Ok(())
//! # }
//! ```

// Every public item carries a doc comment, and this is what keeps that true:
// a merchant reads this crate's rustdoc as the API reference (there is no
// other one), so an undocumented `pub` item is a hole in the only
// documentation that exists. `AGENTS.md` requires it; without this attribute
// nothing checks it.
#![deny(missing_docs)]

mod client;
#[doc(hidden)]
pub mod contracts;
mod credentials;
mod error;
mod form;
mod model;
mod resources;
mod validate;
pub mod webhooks;

pub use client::{Client, ClientBuilder, MAX_RESPONSE_BYTES};
pub use credentials::{Credentials, ServerKeys};
pub use error::{ConfigError, Error, WebhookError};
pub use model::{
    AccountHolder, Address, Balance, BalanceEntry, CheckoutPaymentStatus, CheckoutSession,
    CheckoutSessionStatus, CheckoutUiMode, Customer, DeletedCustomer, DeletedInvoice,
    DeletedInvoiceItem, Event, EventData, IntentStatus, Invoice, InvoiceLine, InvoiceStatus,
    InvoiceStatusTransitions, KnownEventType, LastPaymentError, List, NextAction, OutOfBandMethod,
    OutOfBandPayment, PaymentIntent, PaymentMethodDetails, PaymentMethodType, RedirectToUrl,
    Refund, RefundStatus,
};
pub use resources::{
    AccountHoldersResource, AddressParams, BalanceResource, CheckoutResource,
    CheckoutSessionsResource, ConfirmPaymentIntentParams, CreateCheckoutSessionParams,
    CreateCustomerParams, CreateInvoiceItemParams, CreateInvoiceParams, CreatePaymentIntentParams,
    CreateRefundParams, CustomersResource, EventsResource, InvoiceItemsResource, InvoicesResource,
    ListCheckoutSessionsParams, ListCustomersParams, ListEventsParams, ListInvoicesParams,
    ListPaymentIntentsParams, ListRefundsParams, OutOfBandParams, PayInvoiceParams,
    PaymentIntentsResource, RefundDestination, RefundsResource, RequestOptions,
    RetrieveAccountHolderParams, UpdateCustomerParams, UpdateInvoiceItemParams,
    UpdateInvoiceParams, UpdateRefundParams,
};

/// See [`payment_intents`]. The account-holder lookup (issue #47): a
/// stateless read of a rail, and the one resource on this surface that
/// returns a **third party's** name — `docs/flows/account-holder-lookup.md`
/// is the policy around it.
pub mod account_holders {
    pub use crate::model::{AccountHolder, PaymentMethodType};
    pub use crate::resources::{AccountHoldersResource, RetrieveAccountHolderParams};
}

/// Re-exports the `payment_intents` params/resource types under a
/// module-shaped path, matching how a merchant is likely to `use` them
/// alongside `client.payment_intents()` — the flat re-export list above is
/// what actually defines the public API; this module only offers a second,
/// more conventional import path onto the same items.
pub mod payment_intents {
    pub use crate::model::PaymentMethodType;
    pub use crate::resources::{
        ConfirmPaymentIntentParams, CreatePaymentIntentParams, ListPaymentIntentsParams,
        PaymentIntentsResource,
    };
}

/// See [`payment_intents`].
pub mod checkout {
    pub use crate::model::{
        CheckoutPaymentStatus, CheckoutSession, CheckoutSessionStatus, CheckoutUiMode,
    };
    pub use crate::resources::{
        CheckoutResource, CheckoutSessionsResource, CreateCheckoutSessionParams,
        ListCheckoutSessionsParams,
    };
}

/// See [`payment_intents`]. The Customer resource (S4a) — the merchant-owned
/// record of a payer, and the one object on this surface that is *personal
/// data*: `docs/flows/customers.md` is the policy around it.
pub mod customers {
    pub use crate::model::{Address, Customer, DeletedCustomer};
    pub use crate::resources::{
        AddressParams, CreateCustomerParams, CustomersResource, ListCustomersParams,
        UpdateCustomerParams,
    };
}

/// See [`payment_intents`]. The Invoice resource and its lines (S4b) — a
/// merchant's bill to one customer, and the one resource on this surface with
/// a state machine of its own: `docs/flows/invoices.md` is the whole of it.
pub mod invoices {
    pub use crate::model::{
        DeletedInvoice, DeletedInvoiceItem, Invoice, InvoiceLine, InvoiceStatus,
        InvoiceStatusTransitions, OutOfBandMethod, OutOfBandPayment,
    };
    pub use crate::resources::{
        CreateInvoiceItemParams, CreateInvoiceParams, InvoiceItemsResource, InvoicesResource,
        ListInvoicesParams, OutOfBandParams, PayInvoiceParams, UpdateInvoiceItemParams,
        UpdateInvoiceParams,
    };
}

/// See [`payment_intents`].
pub mod refunds {
    pub use crate::model::PaymentMethodType;
    pub use crate::resources::{
        CreateRefundParams, ListRefundsParams, RefundDestination, RefundsResource,
        UpdateRefundParams,
    };
}

/// See [`payment_intents`].
pub mod events {
    pub use crate::model::KnownEventType;
    pub use crate::resources::{EventsResource, ListEventsParams};
}

/// Compiles the `rust` blocks in this crate's `README.md` as doctests.
///
/// Not decoration: the README carries the usage example a merchant copies,
/// and nothing else in the build ever compiled it — the example survived a
/// change to `ConfirmPaymentIntentParams` that made it uncompilable, and no
/// gate noticed. `#[cfg(doctest)]` keeps the item out of every real build.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

/// The same, for the pages under `docs/` that carry the `rust` blocks.
#[cfg(doctest)]
mod docs_doctests {
    #[doc = include_str!("../docs/usage.md")]
    struct Usage;
    #[doc = include_str!("../docs/confirm.md")]
    struct Confirm;
    #[doc = include_str!("../docs/calls.md")]
    struct Calls;
    #[doc = include_str!("../docs/checkout.md")]
    struct Checkout;
    #[doc = include_str!("../docs/audience.md")]
    struct Audience;
    #[doc = include_str!("../docs/webhooks.md")]
    struct Webhooks;
}

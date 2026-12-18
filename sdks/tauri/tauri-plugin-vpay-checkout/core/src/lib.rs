//! `vpay-checkout-core`: the host-independent core of vpay's native
//! mobile-money checkout sheet. See [`flow`] for the state machine, [`config`]
//! for the `/.well-known/vpay-checkout` rules and [`transport`] for the seams a
//! host supplies. No logging anywhere: a phone number and a client secret never
//! leave a value this crate controls except in the request that needs them.

pub mod api;
pub mod bank;
pub mod card;
pub mod config;
pub mod fields;
pub mod flow;
pub mod i18n;
pub mod model;
pub mod money;
pub mod msisdn;
pub mod phone;
pub mod rails;
pub mod transport;
pub mod wire;
#[cfg(feature = "wire-types")]
pub mod wire_export;
pub mod wizard;

pub use flow::{Input, Options, Outcome, View, run};

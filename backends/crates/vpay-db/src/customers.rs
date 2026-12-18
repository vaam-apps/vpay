//! The `customers` repository (`backends/migrations/0034_create-customers.sql`)
//! — the reads and writes behind `/v1/customers` and behind the twelve-month
//! retention sweep.
//!
//! It keeps [`crate::checkout_sessions`]' three rules unchanged — every
//! merchant-facing query is merchant-scoped **in SQL**, state changes are
//! compare-and-swap, and the one unscoped query is named for its caller — and
//! adds the one this table has and no other does:
//!
//! * **a customer is erased, never flagged.** There is no `deleted_at` and no
//!   `@@soft_delete`. `docs/flows/customers.md` says why in full: a row that
//!   says "this person asked to be forgotten" is still the record of that
//!   person.
//!
//!   Since migration `0041` the erasure has two shapes, and neither is a soft
//!   delete. A customer nothing references is **hard-deleted** and the row is
//!   gone. A customer an intent, a session or an invoice references cannot be
//!   — the foreign keys are `NO ACTION`, deliberately, so a payment is never
//!   detached from the payer it was taken from — and is **anonymised**
//!   instead: the row stays, `anonymized_at` is stamped, and every identifier
//!   column on it becomes [`REDACTED`]. The difference from a soft delete is
//!   the whole point and the database enforces it, in
//!   `anonymized_customers_carry_the_marker`: a flagged row still holds the
//!   person, and this one holds nothing of theirs.
//!
//!   The erasure is spelled per column type, because migration `0041`'s two
//!   coordinate columns cannot hold a marker: the nine text identifiers
//!   become [`REDACTED`] and `address_latitude_microdeg` /
//!   `address_longitude_microdeg` become `NULL`. There is no integer that is
//!   not a possible place, so for those two the erasure is the absence.
//!
//!   [`erase_in_tx`] also rewrites every copy of those identifiers vpay keeps
//!   *outside* this table — stored `customer.*` event bodies, `payer_ref` and
//!   the rail's own `failure_raw` prose on the customer's charges and their
//!   refunds, and any stored `POST /v1/customers` response — in the same
//!   transaction, because "vpay erased this payer" may not be true of one
//!   table and false of five.
//!
//! # The split between CrateStack and hand-written SQL, and what decides it
//!
//! Two of the seven methods below run through `schemas/vpay.cstack`'s
//! `model Customer` ([`Customers::touch_last_used`] and the hard-delete half
//! of [`erase_in_tx`]); five are hand-written `sqlx`. The line is drawn by one
//! column — `metadata JSONB NOT NULL` — for the two costs `model Customer`'s
//! GAP note measures, and by one query shape (the `seq` cursor's correlated
//! subquery).
//! `docs/reference/vpay-db.md` §"`customers`" carries the argument; the
//! per-method docs below name which side each one is on and why.

use std::fmt;

// `AssertSqlSafe`: sqlx 0.9 accepts a statement only as `&'static str` or
// through this wrapper (sqlx#3723). Every `format!` below interpolates crate
// constants and nothing else — never a caller's value — which is the audit the
// wrapper's name demands, written down in `docs/reference/vpay-db.md` § dynamic
// SQL strings and sqlx 0.9 and enforced by `crate::sql_audit`.
use sqlx::AssertSqlSafe;
use time::OffsetDateTime;

use crate::error::{DbError, classify_write};
use crate::persistence::{classify_cratestack, system_context};

/// The `.cstack` model the two CrateStack calls below name, for
/// [`crate::persistence::classify_cratestack`]'s `model` slot.
const MODEL: &str = "Customer";

/// Every column of `customers`, in one place so the statements below cannot
/// drift on the shape they decode into [`CustomerRow`].
const COLUMNS: &str = "id, seq, merchant_id, livemode, name, email, phone, \
                       address_line1, address_line2, address_city, address_state, \
                       address_postal_code, address_country, \
                       address_latitude_microdeg, address_longitude_microdeg, metadata, \
                       last_used_at, anonymized_at, created_at, updated_at";

/// What every identifier column of an anonymised customer holds.
///
/// One constant, three writers — the `UPDATE` in [`erase_in_tx`], the
/// `events.data` rewrite beside it, and [`CustomerRow::redacted`], which is
/// what the `customer.deleted` body is rendered from. They have to agree
/// exactly: the body a merchant receives claims to describe the row, and a
/// marker spelled two ways would make that claim false in a way no test that
/// looked at one of them could see.
///
/// It is also spelled in migration `0041`, in
/// `anonymized_customers_carry_the_marker` — deliberately, because that is
/// what turns "the erasure wrote every column" from a promise into something
/// Postgres refuses to let be untrue. `an_anonymised_customer_carries_the_marker_in_every_identifier_column`
/// in `postgres_smoke.rs` writes *this* constant into a real row, so changing
/// it here without changing the migration fails rather than drifts.
///
/// Square brackets rather than a bare word so it can never be mistaken for a
/// value a payer supplied: `redacted` is a plausible surname and a plausible
/// city, and `[redacted]` is not a plausible anything.
pub const REDACTED: &str = "[redacted]";

/// The `type` of the event a swept deletion emits.
///
/// One of the three `customer.*` labels `type_is_a_documented_event` allows
/// — this one from migration `0034`, the other two from `0039` —
/// spelled here rather than passed in by the caller for
/// [`crate::checkout_sessions`]' reason: the event type is a property of
/// *which transition this is*, and a caller free to choose it could report a
/// deleted customer as an updated one. The `data` — the wire object, which
/// only `vpay-api` knows how to shape — is the caller's.
///
/// It is Stripe's own spelling, which is `docs/flows/webhooks.md`'s standing
/// rule, and it is the **only** way a merchant can learn about a hard delete:
/// a `GET` afterwards is byte-identical to a `GET` for an id that never
/// existed, so polling cannot tell them apart.
const EVENT_CUSTOMER_DELETED: &str = "customer.deleted";

/// A customer's postal address — Stripe's six formal components **and** the
/// GPS point (migration `0041`,
/// [issue #67](https://github.com/vaam-apps/vpay/issues/67)).
///
/// # An address here is both halves, and that is a product decision
///
/// The maintainer, 2026-09-11: *"address in our system means both formal as
/// well as GPS"*. Formal addressing is unreliable across the markets vpay
/// serves and a coordinate is how a place is actually found, so this is one
/// struct with eight fields rather than an address and a separate location.
/// It is a deliberate divergence from Stripe, whose `address` has no
/// coordinate at all — `docs/flows/customers.md` says so in the merchant's
/// own words, and both SDKs' types repeat it.
///
/// # Why a struct here when the table has eight columns
///
/// [`CustomerRow`] is otherwise one-to-one with `customers`, and this is the
/// one place it is not. The reason is that the columns are never meaningful
/// apart: the wire object nests them under one `address` key, an update
/// replaces the whole address rather than merging components, and the erasure
/// writes all of them or none. Eight loose fields on the row would let a
/// caller do any of those things by halves, and every one of them is a bug
/// that compiles.
///
/// Every formal component is `Option<String>`, and an all-`None` value is the
/// same thing as "this customer has no address" — see [`Self::is_empty`],
/// which is what decides whether the object renders `address: null` or an
/// object.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct CustomerAddress {
    /// Street address, line 1.
    pub line1: Option<String>,
    /// Street address, line 2 — apartment, suite, PO box.
    pub line2: Option<String>,
    /// City, district, suburb, town or village.
    pub city: Option<String>,
    /// State, county, province or region.
    pub state: Option<String>,
    /// ZIP or postal code.
    pub postal_code: Option<String>,
    /// ISO 3166-1 alpha-2, upper case — `vpay_api::v1::customers` validates
    /// the shape on the way in and migration `0041`'s
    /// `address_country_is_iso_3166_1_alpha_2` is the backstop.
    pub country: Option<String>,
    /// Latitude in **microdegrees** — millionths of a degree, so 4.061°N is
    /// `4_061_000`.
    ///
    /// # `i64` and never a float, and the unit is in the name
    ///
    /// Two measurements in this repository decide it, neither of them a
    /// preference. CrateStack's `Value::from_plain_json` routes every JSON
    /// number through `Number::as_i64()` and demotes anything else to `f64`
    /// (`docs/reference/vpay-db.md`), so a decimal degree is a value this
    /// stack cannot carry without rounding it. And the money layer's own
    /// precedent is integer minor units with the scale named
    /// (`docs/flows/money.md`); a coordinate is the same kind of quantity —
    /// an exact count of a fixed unit, not a measurement for each layer to
    /// re-round. ADR-0007 denies float arithmetic workspace-wide, which is
    /// the same argument with a lint on it.
    ///
    /// A microdegree is about 0.11 m of latitude, two orders of magnitude
    /// finer than consumer GPS, so the unit costs no precision anybody can
    /// observe.
    ///
    /// # Both or neither
    ///
    /// `None` unless [`Self::longitude_microdeg`] is also `Some` — half a
    /// coordinate is a line right round the planet. The rule is the
    /// database's (`address_coordinates_are_both_or_neither`) and the API's
    /// `400`; this struct cannot express it in the type system, and
    /// [`Self::coordinate_is_paired`] is what a writer checks.
    pub latitude_microdeg: Option<i64>,
    /// Longitude in **microdegrees**. See [`Self::latitude_microdeg`] for the
    /// unit, the reason it is an integer, and the pair rule.
    pub longitude_microdeg: Option<i64>,
}

/// `[N chars redacted]`, or `None` — so "which identifiers does this customer
/// have?" is still answerable from a log line, and "is one of them over its
/// length bound?" with it.
///
/// Shared by every hand-written `Debug` in this module rather than nested
/// inside one of them: [`CustomerRow`], [`NewCustomer`] and [`CustomerPatch`]
/// carry the same three identifiers, and three copies of this would be three
/// chances for one of them to print a value.
fn redacted_identifier(value: Option<&String>) -> String {
    value.map_or_else(
        || "None".to_owned(),
        |value| format!("[{} chars redacted]", value.chars().count()),
    )
}

/// `{N key(s)}`, or `absent` — the merchant's metadata is counted, never
/// printed.
///
/// The count is [`CustomerRow`]'s own judgement, kept: a merchant may put
/// anything in a metadata key as well as in a value, and
/// `metadata[home_4_061_000]=` is a payer's coordinate that nothing in this
/// module could recognise as one. `absent` is the extra state the two
/// write-path types need and the row does not, since a patch that does not
/// mention `metadata` and one that sends an empty map are different requests.
fn redacted_metadata(value: Option<&serde_json::Value>) -> String {
    value.map_or_else(
        || "absent".to_owned(),
        |value| {
            format!(
                "{{{} key(s)}}",
                value.as_object().map_or(0, serde_json::Map::len)
            )
        },
    )
}

/// Redacts every component, printing a count rather than a value.
///
/// A street and a GPS point are *where somebody can be found*, which makes
/// them at least as identifying as the name beside them rather than less —
/// and `{:?}` on the types holding this one appears in `tracing` fields, in
/// `anyhow` chains and in every failing assertion's output. A coordinate in a
/// `tracing` field is a payer's home in vpay's logs for the life of the log
/// retention. `vpay_api::model::AddressObject` makes the same judgement one
/// layer up, on the wire object rendered from this one.
///
/// The coordinate pair counts as **one** component rather than two, because
/// `address_coordinates_are_both_or_neither` makes the pair the value:
/// reporting two would claim a customer with a point and a city has three
/// components of an address rather than two, which is not a thing an operator
/// can act on.
///
/// This is now the **only** place the count is computed. [`CustomerRow`]
/// spelled out its own copy over `self.address.*` until 2026-09-12 — a second
/// definition of "an address component" that nothing kept in step with this
/// one, and one that protected the row alone: this type carried a *derived*
/// `Debug` until the same day, so [`NewCustomer`], [`CustomerPatch`] and
/// anything else holding a `CustomerAddress` printed the payer's street and
/// GPS point in full.
impl fmt::Debug for CustomerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let components = [
            self.line1.is_some(),
            self.line2.is_some(),
            self.city.is_some(),
            self.state.is_some(),
            self.postal_code.is_some(),
            self.country.is_some(),
            self.latitude_microdeg.is_some() || self.longitude_microdeg.is_some(),
        ]
        .into_iter()
        .filter(|present| *present)
        .count();

        f.debug_struct("CustomerAddress")
            .field(
                "redacted",
                &format_args!("{{{components} component(s) redacted}}"),
            )
            .finish()
    }
}

impl CustomerAddress {
    /// Whether this customer has no address at all.
    ///
    /// The wire object renders `address: null` for an empty address and an
    /// eight-key object otherwise, so this is the function that decides which —
    /// and it is `Option`-free on purpose: "an address whose every component
    /// is absent" and "no address" are the same fact about the payer, and an
    /// `Option<CustomerAddress>` on the row would have made them two.
    ///
    /// ```
    /// use vpay_db::CustomerAddress;
    ///
    /// assert!(CustomerAddress::default().is_empty());
    /// assert!(!CustomerAddress {
    ///     city: Some("Douala".to_owned()),
    ///     ..CustomerAddress::default()
    /// }
    /// .is_empty());
    ///
    /// // A point with no formal address is an address: in this market it is
    /// // often the only half a payer can give.
    /// assert!(!CustomerAddress {
    ///     latitude_microdeg: Some(4_061_000),
    ///     longitude_microdeg: Some(9_786_000),
    ///     ..CustomerAddress::default()
    /// }
    /// .is_empty());
    /// ```
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.line1.is_none()
            && self.line2.is_none()
            && self.city.is_none()
            && self.state.is_none()
            && self.postal_code.is_none()
            && self.country.is_none()
            // The coordinate counts. A customer whose whole address is a
            // point — no street, no city — has an address, and leaving these
            // two out of the test would render `address: null` over a stored
            // pair and make the wire object disagree with the row.
            && self.latitude_microdeg.is_none()
            && self.longitude_microdeg.is_none()
    }

    /// Whether the coordinate is whole: both halves present, or both absent.
    ///
    /// Half a coordinate is a line right round the planet, so it is not a
    /// value this crate will store. The rule is enforced in three places and
    /// this is the innermost of them: `vpay_api::v1::customers` refuses it
    /// with a `400` naming `address`, migration `0041`'s
    /// `address_coordinates_are_both_or_neither` refuses it as a `23514`, and
    /// this is what a writer with no API in front of it can ask.
    ///
    /// It is **not** called by [`insert_in_tx`] or [`update_in_tx`]. That is
    /// deliberate rather than an omission: a `Result` from those two for a
    /// shape the API already refuses would be a second error path nothing
    /// exercises, and the CHECK is the backstop that cannot be bypassed. This
    /// exists so the refusal can be *asked for* — by a test, or by a future
    /// batch writer that has no boundary above it.
    ///
    /// ```
    /// use vpay_db::CustomerAddress;
    ///
    /// assert!(CustomerAddress::default().coordinate_is_paired());
    /// assert!(!CustomerAddress {
    ///     latitude_microdeg: Some(4_061_000),
    ///     ..CustomerAddress::default()
    /// }
    /// .coordinate_is_paired());
    /// ```
    #[must_use]
    pub const fn coordinate_is_paired(&self) -> bool {
        self.latitude_microdeg.is_some() == self.longitude_microdeg.is_some()
    }

    /// The address of a customer that has been anonymised: the six formal
    /// components replaced by [`REDACTED`], the coordinate dropped.
    ///
    /// **All six, including the ones the payer never filled in**, which is
    /// migration `0041`'s rule and not this function's convenience: which
    /// components a record carried is itself information about the person, so
    /// an erasure that left the absent ones `NULL` would publish the shape of
    /// the record it claims to have erased.
    ///
    /// # The coordinate goes to `None`, and it is the one field that does
    ///
    /// [`Self::latitude_microdeg`] and [`Self::longitude_microdeg`] are
    /// `i64`, and there is no integer that is not a possible place: a marker
    /// value would be a coordinate, somewhere. So for those two the erasure
    /// *is* the absence, which is what migration `0041`'s
    /// `anonymized_customers_carry_the_marker` requires of them — the nine
    /// text columns equal the marker and these two are NULL, per column type.
    ///
    /// The argument that makes the text columns carry a value rather than
    /// `NULL` — "which fields did this payer fill in?" is information about
    /// them — is not lost here: `anonymized_at` is non-NULL on exactly the
    /// rows this projection describes, so "was there a payer here?" is still
    /// answerable without the coordinate being one.
    fn redacted() -> Self {
        let marker = || Some(REDACTED.to_owned());
        Self {
            line1: marker(),
            line2: marker(),
            city: marker(),
            state: marker(),
            postal_code: marker(),
            country: marker(),
            latitude_microdeg: None,
            longitude_microdeg: None,
        }
    }
}

/// One `customers` row, exactly as stored.
///
/// Not the wire object: `vpay-api` owns that shape (`created` as unix
/// seconds, `last_used_at` omitted entirely). This struct is deliberately
/// one-to-one with the table so a change to either is a compile error rather
/// than a silently dropped column.
///
/// `Debug` is **hand-written** below rather than derived, because
/// [`Self::name`], [`Self::email`], [`Self::phone`] and [`Self::address`] are
/// a payer's personal data — see that impl.
///
/// `FromRow` is hand-written too, since 2026-09-10, and for a reason that is
/// not style: [`Self::address`] is one struct over eight columns, and
/// `#[derive(sqlx::FromRow)]` has no way to say so — there is no field-prefix
/// attribute in sqlx 0.9, and `#[sqlx(flatten)]` looks for `line1`, not
/// `address_line1`. The impl below names every column exactly once, which is
/// the property the derive was here for.
#[derive(Clone, PartialEq)]
pub struct CustomerRow {
    /// Public `cus_…` id, supplied by the caller before the insert.
    pub id: String,
    /// Pagination order. Database-generated, never written by this crate,
    /// and never exposed on the wire.
    pub seq: i64,
    /// The owning merchant. Every merchant-facing query here filters on it.
    pub merchant_id: String,
    /// Live or test money, copied from the deployment at creation.
    pub livemode: bool,
    /// The payer's name, or `None`. At least one of this,
    /// [`Self::email`] and [`Self::phone`] is present — migration `0034`'s
    /// `at_least_one_identifier`.
    pub name: Option<String>,
    /// The payer's email, or `None`.
    pub email: Option<String>,
    /// The payer's canonical MSISDN (`2376XXXXXXXX`, no `+`), or `None`.
    ///
    /// Present by default and with no opt-in anywhere: the maintainer's
    /// decision of 2026-09-05, recorded in `docs/flows/customers.md`.
    pub phone: Option<String>,
    /// The payer's postal address **and** GPS point, decoded from the eight
    /// `address_*` columns (migration `0041`). All-`None` means the customer
    /// has no address — see [`CustomerAddress::is_empty`].
    pub address: CustomerAddress,
    /// The merchant's own key/value pairs, as stored. The
    /// `metadata_is_object` CHECK guarantees this is a JSON object.
    pub metadata: serde_json::Value,
    /// When this customer was last created, updated, or named by an intent
    /// or a session — the retention sweep's whole input.
    ///
    /// **Never rendered on the wire.** `vpay_api::model::CustomerObject`
    /// carries no field for it, and
    /// `every_documented_key_is_present_including_the_null_ones` is the
    /// tripwire that keeps it that way: it is an internal retention clock,
    /// and putting it on the object would invite a merchant to build on a
    /// value vpay moves for its own reasons.
    pub last_used_at: OffsetDateTime,
    /// When this payer's identifiers were erased, or `None` for a live
    /// customer (migration `0041`).
    ///
    /// `Some` is a promise the database keeps rather than one this struct
    /// makes: `anonymized_customers_carry_the_marker` refuses a row whose
    /// `anonymized_at` is set and whose identifier columns are anything other
    /// than [`REDACTED`]. It is **not** a soft-delete flag — there is no
    /// predicate anywhere that hides such a row, and `GET
    /// /v1/customers/{id}` answers it with `deleted: true` rather than a
    /// `404`, which is the whole point: a merchant's stored `cus_…` keeps
    /// resolving to something.
    pub anonymized_at: Option<OffsetDateTime>,
    /// When the customer was created, as supplied to [`NewCustomer`].
    pub created_at: OffsetDateTime,
    /// When the row last changed. Maintained by the writers here, not by a
    /// trigger.
    pub updated_at: OffsetDateTime,
}

/// Decodes every column of `customers`, nesting the eight `address_*` ones
/// into [`CustomerAddress`].
///
/// Hand-written rather than derived only because of that nesting — see
/// [`CustomerRow`]'s own doc. Each column is named once, so a column added to
/// [`COLUMNS`] and not here fails to compile rather than being silently
/// dropped, which is the property the derive provided.
impl sqlx::FromRow<'_, sqlx::postgres::PgRow> for CustomerRow {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, sqlx::Error> {
        use sqlx::Row as _;

        Ok(Self {
            id: row.try_get("id")?,
            seq: row.try_get("seq")?,
            merchant_id: row.try_get("merchant_id")?,
            livemode: row.try_get("livemode")?,
            name: row.try_get("name")?,
            email: row.try_get("email")?,
            phone: row.try_get("phone")?,
            address: CustomerAddress {
                line1: row.try_get("address_line1")?,
                line2: row.try_get("address_line2")?,
                city: row.try_get("address_city")?,
                state: row.try_get("address_state")?,
                postal_code: row.try_get("address_postal_code")?,
                country: row.try_get("address_country")?,
                latitude_microdeg: row.try_get("address_latitude_microdeg")?,
                longitude_microdeg: row.try_get("address_longitude_microdeg")?,
            },
            metadata: row.try_get("metadata")?,
            last_used_at: row.try_get("last_used_at")?,
            anonymized_at: row.try_get("anonymized_at")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }
}

impl CustomerRow {
    /// This row as it will stand once it is erased: every identifier
    /// [`REDACTED`], `anonymized_at` set.
    ///
    /// # Why the caller renders the event body from this rather than from the
    /// row the `UPDATE` returns
    ///
    /// `customer.deleted` carries the **redacted** object, and it has to be
    /// built before the write for the branch where there is nothing left to
    /// read afterwards: a customer with no payment history is hard-deleted,
    /// so the row the event describes does not exist by the time the event is
    /// written. One projection serves both branches, which is what keeps the
    /// two bodies identical in shape — a merchant cannot tell from the
    /// webhook which branch ran, and there is no reason they should.
    ///
    /// `metadata`, `created_at`, `livemode` and the ids are untouched:
    /// `metadata` is the **merchant's** own data, not the payer's, and the
    /// rest describes the record rather than the person.
    #[must_use]
    pub fn redacted(&self, at: OffsetDateTime) -> Self {
        let marker = || Some(REDACTED.to_owned());
        Self {
            name: marker(),
            email: marker(),
            phone: marker(),
            address: CustomerAddress::redacted(),
            anonymized_at: Some(at),
            ..self.clone()
        }
    }
}

/// Redacts the three identifier columns, leaving everything an operator
/// debugging this table actually needs.
///
/// A customer row is the one row in this crate whose *whole content* is
/// personal data a merchant collected from a payer. `CheckoutSessionRow`
/// redacts two credentials and prints the rest because the rest is the
/// merchant's own configuration; here the rest is somebody's name, email and
/// phone number, and `{:?}` on this struct appears in `tracing` fields, in
/// `anyhow` chains and in every failing assertion's output.
///
/// The lengths are printed rather than the values because they are what an
/// operator debugging `at_least_one_identifier` or `name_length` needs: which
/// of the three is present, and whether one of them is over its bound. That
/// is the question this impl exists for, and answering it needs no personal
/// data at all.
impl fmt::Debug for CustomerRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CustomerRow")
            .field("id", &self.id)
            .field("seq", &self.seq)
            .field("merchant_id", &self.merchant_id)
            .field("livemode", &self.livemode)
            .field(
                "name",
                &format_args!("{}", redacted_identifier(self.name.as_ref())),
            )
            .field(
                "email",
                &format_args!("{}", redacted_identifier(self.email.as_ref())),
            )
            .field(
                "phone",
                &format_args!("{}", redacted_identifier(self.phone.as_ref())),
            )
            // Delegated to `CustomerAddress`'s own `Debug`, which prints
            // the component count and never a value, and which says why the
            // coordinate pair counts as one. The count was spelled out here
            // until 2026-09-12 — a second definition of "an address
            // component", and one that protected this struct alone while the
            // type it reached into still derived `Debug`.
            .field("address", &self.address)
            // The keys, not the values: a merchant's metadata is theirs and
            // may hold anything, but "which keys are on this customer" is
            // what an operator needs and is the merchant's own vocabulary.
            .field(
                "metadata",
                &format_args!(
                    "{{{} key(s)}}",
                    self.metadata.as_object().map_or(0, serde_json::Map::len)
                ),
            )
            .field("last_used_at", &self.last_used_at)
            // Printed in full: it is an instant vpay wrote, not anything of
            // the payer's, and "has this customer been erased?" is the first
            // question an operator looking at one of these rows has.
            .field("anonymized_at", &self.anonymized_at)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

/// The columns a caller supplies when creating a customer: [`CustomerRow`]
/// minus `seq` and `updated_at`.
///
/// `last_used_at` is **not** a field, unlike `created_at`, and that is
/// deliberate rather than an omission: a customer's clock starts when it is
/// created, always, and a parameter would be a way to create one that is
/// already twelve months idle and therefore deletable by the next sweep.
/// `customers::insert_in_tx` sets it to `created_at` — named without a
/// link because it is `pub(crate)`, and rustdoc refuses a public link to a
/// private item ([`crate::settlement`]'s convention).
#[derive(Clone, PartialEq)]
pub struct NewCustomer {
    /// Public `cus_…` id, generated by `vpay_core::ids::customer_id` before
    /// the insert — never by the database, so a crash mid-insert still
    /// leaves a name to reconcile by.
    pub id: String,
    /// The owning merchant, from the authenticated client's mapping.
    pub merchant_id: String,
    /// From `config.deployment.livemode`; never inferred per request.
    pub livemode: bool,
    /// At least one of this, [`Self::email`] and [`Self::phone`] must be
    /// `Some` — the API refuses the all-absent request with a `400` naming
    /// all three parameters, and `at_least_one_identifier` is the backstop.
    pub name: Option<String>,
    /// See [`Self::name`].
    pub email: Option<String>,
    /// The canonical MSISDN, already canonicalised by the API. See
    /// [`Self::name`].
    pub phone: Option<String>,
    /// The payer's postal address **and** GPS point, or
    /// [`CustomerAddress::default`] for none (migration `0041`).
    ///
    /// Not one of the identifiers [`Self::name`] describes: an address alone
    /// does not name anybody — not even a coordinate does, which names a
    /// place and not a person — so `at_least_one_identifier` ignores the
    /// whole of it and a create carrying only an address is refused exactly
    /// as one carrying nothing is.
    pub address: CustomerAddress,
    /// A JSON **object**; `metadata_is_object` refuses anything else.
    pub metadata: serde_json::Value,
    /// Creation instant, supplied by the caller — and also this customer's
    /// initial `last_used_at`. See the struct doc.
    pub created_at: OffsetDateTime,
}

/// Redacts the payer's identifiers and address, for [`CustomerRow`]'s reason
/// and one more.
///
/// This is the *same* personal data as the row, on its way **in**: the value
/// a merchant just sent, held in the frame that runs the insert. Every error
/// path around that insert — a CHECK violation, a pool timeout, a
/// serialisation failure — is an `anyhow` chain or a `tracing` event that can
/// carry the inputs, and a payer's position is the field on this struct where
/// that costs the most.
///
/// `id`, `merchant_id`, `livemode` and `created_at` print in full: they are
/// vpay's own rather than the payer's, and they are what an operator
/// correlating a failed insert with a request actually needs.
impl fmt::Debug for NewCustomer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewCustomer")
            .field("id", &self.id)
            .field("merchant_id", &self.merchant_id)
            .field("livemode", &self.livemode)
            .field(
                "name",
                &format_args!("{}", redacted_identifier(self.name.as_ref())),
            )
            .field(
                "email",
                &format_args!("{}", redacted_identifier(self.email.as_ref())),
            )
            .field(
                "phone",
                &format_args!("{}", redacted_identifier(self.phone.as_ref())),
            )
            .field("address", &self.address)
            .field(
                "metadata",
                &format_args!("{}", redacted_metadata(Some(&self.metadata))),
            )
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// The fields `POST /v1/customers/{id}` may change, in the wire's own
/// three-state shape.
///
/// # Why every field is an `Option<Option<…>>` and not an `Option<…>`
///
/// Stripe's update semantics have three answers per field and a merchant
/// depends on all three: *leave it alone* (the key is absent), *set it to
/// this* (`name=Ada`), and **clear it** (`name=`, the empty string). Only a
/// double option can carry them — `Option<String>` collapses "absent" and
/// "clear" into `None`, and a customer's email would then be unclearable
/// through the API that documents how to clear it.
///
/// This is the same shape `cratestack-macros` generates for a nullable
/// column on an `Update{Model}Input`
/// (`model/struct_only/field_definition.rs:74-84`), arrived at
/// independently and for the same reason. It is spelled by hand here because
/// this struct also carries `metadata`, which that input cannot
/// (`model Customer`'s GAP note).
///
/// `metadata` has only two states rather than three, and that is the wire
/// contract rather than an inconsistency: Stripe's `metadata` is merged
/// key-wise and cleared by sending `metadata[key]=` per key, so "absent"
/// means leave it and a present map is the new map. `vpay_api::v1::customers`
/// does the merge and hands the result down whole.
#[derive(Clone, PartialEq, Default)]
pub struct CustomerPatch {
    /// `None` = the request did not mention `name`. `Some(None)` = clear it.
    /// `Some(Some(v))` = set it to `v`.
    pub name: Option<Option<String>>,
    /// See [`Self::name`].
    pub email: Option<Option<String>>,
    /// See [`Self::name`].
    pub phone: Option<Option<String>>,
    /// The address, **replaced whole** rather than merged component-wise.
    ///
    /// `None` = the request did not mention `address`. `Some(address)` = this
    /// is the address now, and every component the request did not name is
    /// cleared; `Some(CustomerAddress::default())` is therefore how
    /// `address=` clears it.
    ///
    /// # Why replacement and not the three-state merge the scalars get
    ///
    /// An address is one fact, not eight. A merchant correcting a payer's
    /// street who left `city` out of the request meant "this is the address",
    /// and a component-wise merge would silently keep the old city beside the
    /// new street — an address that was never anybody's, assembled by vpay
    /// out of two. The failure mode of replacement is visible on the next
    /// read; the failure mode of merging is a plausible wrong address.
    ///
    /// It also makes the two states enough. Merging would need the third
    /// (`address[city]=` clearing one component while leaving the rest),
    /// which is exactly the shape that produces the half-updated address
    /// above. `docs/flows/customers.md` records this as a decision.
    pub address: Option<CustomerAddress>,
    /// `None` = the request did not mention `metadata`; `Some(map)` = the
    /// merged map to store. See the struct doc for why this one has two
    /// states and the others three.
    pub metadata: Option<serde_json::Value>,
}

/// Redacts the payer's identifiers and address, for [`NewCustomer`]'s reason,
/// while keeping the one thing this type exists to express.
///
/// The three-state shape *is* the operator's question here — did the request
/// leave `phone` alone, clear it, or set it? — and all three answers are
/// printable without the value: `absent`, `cleared`, or a character count. A
/// derived `Debug` answered exactly the same question and wrote the payer's
/// new name, email, phone, street and GPS point beside it.
impl fmt::Debug for CustomerPatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        /// `absent` / `cleared` / `[N chars redacted]` — the three states of
        /// [`CustomerPatch`], with no value in any of them.
        fn patched(value: Option<&Option<String>>) -> String {
            match value {
                None => "absent".to_owned(),
                Some(None) => "cleared".to_owned(),
                Some(Some(value)) => format!("[{} chars redacted]", value.chars().count()),
            }
        }

        f.debug_struct("CustomerPatch")
            .field("name", &format_args!("{}", patched(self.name.as_ref())))
            .field("email", &format_args!("{}", patched(self.email.as_ref())))
            .field("phone", &format_args!("{}", patched(self.phone.as_ref())))
            // `None` is "the request did not mention an address" and `Some`
            // is "this is the address now"; the inner value is a
            // `CustomerAddress`, whose own `Debug` prints the count. So the
            // two states survive here too, and `address=` — the clear — is
            // `Some(CustomerAddress { redacted: {0 component(s) redacted} })`.
            .field("address", &self.address)
            .field(
                "metadata",
                &format_args!("{}", redacted_metadata(self.metadata.as_ref())),
            )
            .finish()
    }
}

impl CustomerPatch {
    /// Whether this patch would change nothing at all.
    ///
    /// The API uses it to answer a bodiless `POST /v1/customers/{id}` with
    /// the object unchanged rather than with an `UPDATE` that writes only
    /// `updated_at` — Stripe's own behaviour, and the one that keeps a
    /// merchant's no-op retry from moving a timestamp they are diffing on.
    ///
    /// ```
    /// use vpay_db::CustomerPatch;
    ///
    /// assert!(CustomerPatch::default().is_empty());
    ///
    /// // Clearing a field is a change, even though the value is `None`:
    /// // that is the whole reason the fields are double options.
    /// let clear_email = CustomerPatch {
    ///     email: Some(None),
    ///     ..CustomerPatch::default()
    /// };
    /// assert!(!clear_email.is_empty());
    /// ```
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.email.is_none()
            && self.phone.is_none()
            && self.address.is_none()
            && self.metadata.is_none()
    }
}

/// One page request for [`Customers::list_page`].
///
/// The same shape and the same cursor rule as [`crate::ListPage`] — cursors
/// are public `cus_…` ids, never `seq` values. A type of its own rather than
/// a reuse of `ListPage` for [`crate::SessionListPage`]'s reason: `ListPage`
/// is the payment-intent list's contract, and this resource may grow a filter
/// that one would then silently ignore.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CustomerListPage {
    /// How many rows the caller wants. `vpay-api` applies the product limits
    /// (default 10, ceiling 100); this layer only refuses a non-positive
    /// limit, which Postgres would reject outright.
    pub limit: i64,
    /// Return customers strictly *older* than this id.
    pub starting_after: Option<String>,
    /// Return customers strictly *newer* than this id — scans ascending and
    /// is reversed in Rust, so `data` is newest-first either way.
    pub ending_before: Option<String>,
}

/// Inserts a customer **inside the caller's transaction**, returning the row
/// the database actually stored — `seq` and `updated_at` included, so a
/// caller never has to re-read to render its response.
///
/// # Why there is no pooled variant, since 2026-09-10 (issue #66)
///
/// `POST /v1/customers` emits `customer.created`, and that event has to
/// commit with the row or not at all — the rule every other outbox write in
/// this crate follows ([`crate::settlement`],
/// [`crate::CheckoutSessions::expire_due`], [`Customers::erase_idle`],
/// [`crate::payment_intents::cancel_in_tx`]). `Customers::create` used to be
/// one statement on the pool; deleting it rather than leaving it beside this
/// one makes "create a customer and tell nobody" inexpressible instead of
/// merely discouraged.
///
/// # Why this is one hand-written statement and not `create(..)`
///
/// `metadata` is `JSONB NOT NULL` with no `DEFAULT` and is not declared on
/// `model Customer`, so `CreateCustomerInput` has no field for it and the
/// generated `INSERT` would omit the column entirely — a `23502`, by
/// construction, which is exactly what migration `0034` left the `DEFAULT`
/// off to guarantee.
/// [`a_generated_customer_insert_cannot_carry_metadata`](self) pins the
/// rendered statement so an upstream change that made it expressible is
/// noticed rather than discovered.
///
/// # Errors
///
/// [`DbError::UniqueViolation`] naming the primary key if `id` is already
/// taken — which cannot happen for a freshly minted `cus_…`.
/// [`DbError::Query`] for anything else, including `at_least_one_identifier`,
/// `name_length`, `email_length`, `phone_is_a_canonical_msisdn`,
/// `address_latitude_microdeg_range`, `address_longitude_microdeg_range`,
/// `address_coordinates_are_both_or_neither` and `metadata_is_object`, every
/// one of which the API refuses first with a `400` naming the parameter — so
/// reaching one here is a vpay bug rather than a merchant's mistake.
pub(crate) async fn insert_in_tx(
    tx: &mut sqlx::PgConnection,
    new: &NewCustomer,
) -> Result<CustomerRow, DbError> {
    // `last_used_at` is `$8` twice over: it is `created_at`, always. See
    // `NewCustomer`'s own doc for why it is not a parameter.
    // `anonymized_at` is not in the column list at all, and that is the
    // point rather than an omission: a customer is created live, always, and
    // a parameter for it would be a way to insert a row that claims a payer
    // was erased before they ever existed.
    let sql = format!(
        "INSERT INTO customers (id, merchant_id, livemode, name, email, phone, \
         address_line1, address_line2, address_city, address_state, \
         address_postal_code, address_country, \
         address_latitude_microdeg, address_longitude_microdeg, metadata, \
         last_used_at, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $16) \
         RETURNING {COLUMNS}"
    );

    sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
        .bind(&new.id)
        .bind(&new.merchant_id)
        .bind(new.livemode)
        .bind(new.name.as_deref())
        .bind(new.email.as_deref())
        .bind(new.phone.as_deref())
        .bind(new.address.line1.as_deref())
        .bind(new.address.line2.as_deref())
        .bind(new.address.city.as_deref())
        .bind(new.address.state.as_deref())
        .bind(new.address.postal_code.as_deref())
        .bind(new.address.country.as_deref())
        .bind(new.address.latitude_microdeg)
        .bind(new.address.longitude_microdeg)
        .bind(&new.metadata)
        .bind(new.created_at)
        .fetch_one(&mut *tx)
        .await
        .map_err(classify_write)
}

/// Reads one customer *for this merchant* and holds its row lock until the
/// caller's transaction ends — `SELECT … FOR UPDATE`.
///
/// # What the lock is for, and what it is not for
///
/// `POST /v1/customers/{id}` **merges** `metadata` key-wise (Stripe's
/// contract), so the new value is a function of the stored one and the write
/// is a read-modify-write. Until 2026-09-10 that read ran on the pool and the
/// window was real and documented: two concurrent updates each adding one key
/// could lose one of them, and the `customer.updated` event a merchant
/// received would describe a state the database no longer held. Taking the
/// row lock on the read is what closes it — the second transaction blocks
/// here, re-reads the *committed* merge, and merges onto that.
///
/// It is **not** a substitute for the tenancy filter, which is still in this
/// statement: a foreign `cus_…` answers `None`, the same as a missing one,
/// and this crate never compares two merchant ids in Rust.
///
/// It is also not a lock a *reader* takes. `Customers::get_for_merchant` is
/// unchanged and lock-free; only the path that is about to write on the
/// strength of what it read takes one, which is what keeps
/// `GET /v1/customers/{id}` off the update's critical section.
///
/// # Errors
///
/// [`DbError::Query`] if the read fails.
pub(crate) async fn lock_for_update(
    tx: &mut sqlx::PgConnection,
    merchant_id: &str,
    id: &str,
) -> Result<Option<CustomerRow>, DbError> {
    let sql =
        format!("SELECT {COLUMNS} FROM customers WHERE merchant_id = $1 AND id = $2 FOR UPDATE");

    sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
        .bind(merchant_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(DbError::Query)
}

/// Applies a patch **inside the caller's transaction** and returns the row as
/// it now stands, or `None` if this merchant has no such customer.
///
/// # Why the merchant filter is in the statement and not a preceding read
///
/// A read-then-write would let a handler compare tenants in Rust, which is
/// the mistake this module exists to make inexpressible. The `UPDATE`
/// carries `WHERE merchant_id = $1 AND id = $2`, so a foreign customer
/// updates zero rows and `None` is the same answer a missing id gives. That
/// stays true even though the caller has already read the row through
/// [`lock_for_update`]: the guard belongs in the write.
///
/// `last_used_at` moves with the write: an update *is* a use (migration
/// `0034`'s definition), so a merchant who edits a customer every month never
/// has it swept.
///
/// An empty patch is refused **by the caller**, not here:
/// [`CustomerPatch::is_empty`] exists so `vpay-api` can answer a bodiless
/// `POST` with the object unchanged — and, since 2026-09-10, with **no**
/// `customer.updated`, because nothing changed. Reaching this method with one
/// would write `updated_at` and `last_used_at` and nothing else, which is
/// harmless and is not what the wire contract says happens.
///
/// # Why there is no pooled variant
///
/// [`insert_in_tx`]'s reason: the event commits with the write or not at all.
///
/// # Errors
///
/// [`DbError::Query`], including the same five CHECKs [`insert_in_tx`] lists.
pub(crate) async fn update_in_tx(
    tx: &mut sqlx::PgConnection,
    merchant_id: &str,
    id: &str,
    patch: &CustomerPatch,
    now: OffsetDateTime,
) -> Result<Option<CustomerRow>, DbError> {
    // Every column is assigned unconditionally and each assignment is
    // gated by its own `$n::BOOLEAN` "was this field mentioned?" flag,
    // rather than building a `SET` list from the fields that are present.
    //
    // That is the difference between one static statement and one whose
    // shape depends on the request. A built list would mean sixteen
    // possible statements, sixteen bind orders, and a `format!` whose
    // output is a function of caller input — which is exactly what
    // `AssertSqlSafe` and `crate::sql_audit` exist to stop this crate
    // doing. Here the `format!` interpolates two crate constants and
    // nothing else, and the three-state semantics live entirely in the
    // binds: flag false = leave it, flag true + NULL = clear it, flag
    // true + value = set it.
    // The address is **one** flag over eight columns, which is the statement
    // saying what `CustomerPatch::address` says: an address is replaced
    // whole, so a request that named `address[line1]` and not `address[city]`
    // clears the city. Eight flags would be eight components a caller could
    // move independently, and the shape this crate would then have to defend
    // is "half of the payer's old address and half of their new one".
    //
    // The coordinate is under the SAME flag as the six formal components and
    // not one of its own, which is the whole of the maintainer's decision of
    // 2026-09-11 expressed as a statement: an address here is the formal
    // address AND the point, so a request that gives a new street without a
    // coordinate has said the old coordinate is not this place's. A separate
    // flag would keep a payer's previous GPS point attached to somebody
    // else's street, which is the one wrong answer a merchant would never
    // see.
    let sql = format!(
        "UPDATE customers SET \
            name = CASE WHEN $3::BOOLEAN THEN $4::TEXT ELSE name END, \
            email = CASE WHEN $5::BOOLEAN THEN $6::TEXT ELSE email END, \
            phone = CASE WHEN $7::BOOLEAN THEN $8::TEXT ELSE phone END, \
            address_line1 = CASE WHEN $9::BOOLEAN THEN $10::TEXT ELSE address_line1 END, \
            address_line2 = CASE WHEN $9::BOOLEAN THEN $11::TEXT ELSE address_line2 END, \
            address_city = CASE WHEN $9::BOOLEAN THEN $12::TEXT ELSE address_city END, \
            address_state = CASE WHEN $9::BOOLEAN THEN $13::TEXT ELSE address_state END, \
            address_postal_code = \
                CASE WHEN $9::BOOLEAN THEN $14::TEXT ELSE address_postal_code END, \
            address_country = CASE WHEN $9::BOOLEAN THEN $15::TEXT ELSE address_country END, \
            address_latitude_microdeg = \
                CASE WHEN $9::BOOLEAN THEN $16::BIGINT ELSE address_latitude_microdeg END, \
            address_longitude_microdeg = \
                CASE WHEN $9::BOOLEAN THEN $17::BIGINT ELSE address_longitude_microdeg END, \
            metadata = CASE WHEN $18::BOOLEAN THEN $19::JSONB ELSE metadata END, \
            last_used_at = GREATEST(last_used_at, $20), \
            updated_at = $20 \
         WHERE merchant_id = $1 AND id = $2 \
         RETURNING {COLUMNS}"
    );

    let address = patch.address.clone().unwrap_or_default();

    sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
        .bind(merchant_id)
        .bind(id)
        .bind(patch.name.is_some())
        .bind(patch.name.clone().flatten())
        .bind(patch.email.is_some())
        .bind(patch.email.clone().flatten())
        .bind(patch.phone.is_some())
        .bind(patch.phone.clone().flatten())
        .bind(patch.address.is_some())
        .bind(address.line1)
        .bind(address.line2)
        .bind(address.city)
        .bind(address.state)
        .bind(address.postal_code)
        .bind(address.country)
        .bind(address.latitude_microdeg)
        .bind(address.longitude_microdeg)
        .bind(patch.metadata.is_some())
        .bind(patch.metadata.clone())
        .bind(now)
        .fetch_optional(&mut *tx)
        .await
        .map_err(classify_write)
}

/// Which of the two shapes an erasure took.
///
/// Returned rather than inferred by the caller, because the two are
/// observably different afterwards and a caller that guessed would be
/// guessing about personal data: after [`Self::HardDeleted`] a `GET` is a
/// `404`, and after [`Self::Anonymized`] it is a `200` carrying an object
/// whose every identifier is [`REDACTED`]. `vpay-api` does not currently
/// branch on it — both answer the same `{deleted: true}` — and it is returned
/// anyway so that the worker's log line can say which happened, which is the
/// only place the distinction is visible to an operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerErasure {
    /// The customer had no payment history and the row is gone.
    HardDeleted,
    /// An intent, a session or an invoice references the customer, so the row
    /// stays and every identifier on it is now [`REDACTED`].
    Anonymized,
}

/// The per-key rule that turns a stored `customer.*` event body — or a stored
/// `POST /v1/customers` response — into the redacted one.
///
/// # Why a stored event body is redacted at all
///
/// `events.data` is a snapshot of the whole rendered object (migration
/// `0018`) and nothing prunes `events`. So every `customer.created` and
/// `customer.updated` vpay has ever written holds the payer's name, email,
/// phone and address, forever, on the far side of a "deletion" that erased
/// the customer row. That was the largest surviving copy of a payer's
/// identifiers after a delete, and no code named it — issue #68 is written
/// about intents and sessions, which never carried one.
///
/// The merchant *received* those identifiers when the event was delivered and
/// holds their own copy; that is theirs and vpay cannot reach it. What vpay
/// can do is stop being a second store of it, and the retention promise to
/// the payer is what decides between the two.
///
/// # Why it names the keys instead of walking for "anything string-shaped"
///
/// `metadata` is the merchant's own data and stays — a redaction that
/// rewrote it would destroy a merchant's records to protect a payer whose
/// details are not in it. `id`, `object`, `created`, `livemode` and `deleted`
/// describe the record, not the person. So the set is closed and spelled, and
/// a tenth identifier added to `CustomerObject` without being added here is
/// what `an_erasure_leaves_no_payer_identifier_in_any_column_of_any_table`
/// is for: it scans every text and JSONB column in `information_schema`
/// rather than the ones this constant happens to name.
///
/// Every key is rewritten unconditionally, `null` included, for
/// [`CustomerAddress::redacted`]'s reason: "which fields did this payer fill
/// in?" is information about them.
///
/// `$2` is [`REDACTED`] and `$3` the redacted address — **eight** keys, not
/// six: the six formal components as the marker and the two coordinate keys
/// as JSON `null`. A stored `customer.*` body holds the whole rendered object
/// (migration `0018`), so a payer's GPS point sits inside
/// `data.object.address` of every `customer.created` and `customer.updated`
/// vpay has ever written, and nothing prunes `events`. Replacing the
/// `address` key whole rather than walking into it is what makes that
/// unmissable: there is no path by which a nested key survives, because the
/// nested object is not read.
///
/// Both are bound by the caller from the same constants the row itself is
/// written with.
const REDACT_CUSTOMER_KEY: &str = "CASE \
     WHEN field.key IN ('name', 'email', 'phone') THEN to_jsonb($2::TEXT) \
     WHEN field.key = 'address' THEN $3::JSONB \
     ELSE field.value END";

/// The payment intents an erasure of customer `$1` reaches: the one
/// definition the three per-payment redactions in [`redact_stored_copies`]
/// share (the `charges`, `refunds` and `payment_intents` statements).
///
/// # Two ways in, since 2026-09-23
///
/// An intent that **names** the customer, `payment_intents.customer_id = $1`.
/// That was the only way in until 2026-09-23.
///
/// The second way is an intent that names **nobody**, where a checkout session
/// names the customer. A session created with `customer=` on a customer-less
/// intent stored the customer on the session row and never on the intent.
/// Erasing that customer therefore left the payer's MSISDN in
/// `charges.payer_ref` for any payment collected through that session, along
/// with the rail's prose about them and the intent's decline text. vpay#253
/// stops new rows taking that shape by writing the session's customer onto the
/// intent. It backfills nothing, so **historical rows keep it**. The
/// maintainer decided on 2026-09-23 that erasure must also reach payments
/// through `checkout_sessions.customer_id`. The decision and its consequences
/// are in `docs/adr/0027-erasure-reaches-through-checkout-sessions.md`.
///
/// # The guard is `p.customer_id IS NULL`
///
/// Only the session branch has this guard. Together with the first branch, a
/// session can lead the erasure only to an intent whose own customer is
/// **NULL or `$1`**. An intent that names a different customer `Y` belongs to
/// `Y`. Its charge carries `Y`'s MSISDN, and erasing `X` must never redact
/// `Y`'s data, however many sessions on that intent once named `X`. That
/// shape is reachable. Before vpay#253, an intent with no customer could have
/// an expired session naming `X`. Since vpay#253, a later session naming `Y`
/// writes `Y` onto that intent. So the guard protects a real case, and
/// `an_erasure_through_a_session_never_reaches_an_intent_that_names_another_customer`
/// is the test.
///
/// A guard in a sub-select is evaluated against the statement's snapshot.
/// It is not re-checked when the statement waits on a row that a session
/// create is concurrently giving to `Y`. So the `payment_intents` statement
/// repeats it on the row it writes (see that statement's comment), and
/// `an_erasure_and_a_session_create_naming_another_customer_leave_that_customers_intent_alone`
/// is that test.
///
/// # A `UNION ALL`, not an `OR EXISTS`
///
/// Both branches start from one of migration `0034`'s partial indexes,
/// `payment_intents_customer_idx` and `checkout_sessions_customer_idx`. The
/// session branch then reaches the intent by primary key. An
/// `OR EXISTS (…)` in one `WHERE` would put a sub-select under a
/// disjunction. Postgres cannot pull that up into a join, so it would check
/// every customer-less intent in the table on every erasure, three times.
/// A duplicate row, when two sessions on one intent both name `$1`, does no
/// harm under `IN`.
///
/// It binds `$1` and nothing else, so each statement that interpolates it
/// keeps its own parameters from `$2` on.
const PAYERS_INTENTS: &str = "SELECT id FROM payment_intents WHERE customer_id = $1 \
     UNION ALL \
     SELECT p.id FROM checkout_sessions s \
     JOIN payment_intents p ON p.id = s.payment_intent_id \
     WHERE s.customer_id = $1 AND p.customer_id IS NULL";

/// Erases one customer that the caller has already read **under this
/// transaction's row lock**, and writes the `customer.deleted` that tells its
/// merchant so.
///
/// # The branch, and why the database decides it rather than the caller
///
/// `payment_intents.customer_id`, `checkout_sessions.customer_id` (migration
/// `0034`) and `invoices.customer_id` (`0036`) are `NO ACTION` foreign keys.
/// A customer any of them references cannot be deleted — that is the property
/// that keeps a payment attached to the payer it was taken from, and it is
/// not being given up. What changes (migration `0041`) is what vpay does
/// instead of refusing: the row stays and every identifier on it becomes
/// [`REDACTED`], so the payment record survives with **no payer on it**.
///
/// A customer with no history is still hard-deleted, through the generated
/// `delete_many` (see `hard_delete` below, named without a link because it
/// is private), so `model Customer`'s `@@allow("delete", …)` stays a
/// permission something exercises.
///
/// The `SELECT NOT (…)` that decides between them runs inside this
/// transaction and under the caller's lock on the customer row — but that
/// lock does **not** stop a concurrent `POST /v1/payment_intents` inserting a
/// reference, because the insert only takes a *share* lock on the customer.
/// So the branch can be wrong by one race, in exactly one direction, and the
/// database catches it: if history appears between the `SELECT` and the
/// `DELETE`, the delete raises `23503` and the whole transaction rolls back,
/// leaving the customer live and the merchant a `409`-free retry that will
/// take the other branch. The opposite race cannot happen — history is never
/// removed.
///
/// # What else is written, and why each one is here rather than in a sweep
///
/// **Thirteen more statements**, all in this transaction. That makes fifteen
/// in all, with the branch's `SELECT` and the row's one write (the
/// anonymising `UPDATE` or the generated `DELETE`). Counted by reading the
/// code on 2026-09-23. _(This said "six more" from 2026-09-11, which was
/// right until #211 (2026-09-19). #211 added the statements that are now
/// items 7 and 8, but added them to neither this list nor the count. #251
/// (2026-09-23) added item 9, which is five statements, to the list but not
/// to the count. So the real figure was eight from 2026-09-19 and has been
/// thirteen since 2026-09-23.)_
///
/// 1. the `customer.deleted` event, whose body is the **redacted** object;
/// 2. every stored `customer.*` event body for this object — see
///    [`REDACT_CUSTOMER_KEY`] — **including the one step 1 just wrote**, so
///    the invariant is "no `events` row holds this payer's identifiers" and
///    not "no `events` row except the newest one";
/// 3. `idempotency_keys.response_body` for any stored `POST /v1/customers`
///    response naming this customer — the exact JSON that was answered, kept
///    for 24 hours to replay. A replay after an erasure now answers the
///    redacted object, which is the same thing a fresh `GET` answers;
/// 4. `charges.payer_ref` for every charge on the intents this customer
///    reaches ([`PAYERS_INTENTS`]), replaced by the marker, with
///    `payer_ref_masked` cleared and the rail's verbatim `failure_raw` prose
///    replaced too. `payer_ref` is the payer's MSISDN as the rail was given
///    it. A customer reaches it only through an intent, which is why nothing
///    that looked at `customers` alone ever found it. `failure_raw` is
///    unbounded text a rail wrote *about* this payer, and it may quote their
///    number back;
/// 5. `refunds.failure_raw` for the refunds of those charges, for step 4's
///    reason and reached the same way;
/// 6. `webhook_deliveries.payload_sha256`, cleared on the deliveries of this
///    customer's `customer.*` events that can still be attempted. This one
///    protects a *delivery* rather than the payer: step 2 changes the bytes a
///    pending delivery would re-render, and the digest guard would
///    dead-letter it. See [`redact_stored_copies`];
/// 7. `payment_intents.last_payment_error_code` and `_message`, NULLed
///    together on the same intents as step 4 (#211, 2026-09-19);
/// 8. `webhook_deliveries.response_excerpt` of every delivery of those
///    `customer.*` events, the terminal ones included (#211, 2026-09-19);
/// 9. since migration `0049` (2026-09-23), the out-of-band payment
///    reference on this customer's invoices and every copy of it. That is
///    five statements: the `manual_payments` row, the stored `invoice.*`
///    bodies, their live deliveries' digests, their excerpts, and the stored
///    invoice responses. See [`redact_out_of_band_references`].
///
/// Steps 4, 5 and 7 are the only ones that reach a payment, and all three
/// reach it through [`PAYERS_INTENTS`]. Since 2026-09-23 that includes a
/// customer-less intent that one of this customer's checkout sessions names
/// (ADR-0027).
///
/// A sweep over these afterwards would be a window in which "vpay erased this
/// payer" is true of one table and false of five, on a promise a payer was
/// given. One transaction makes that window not exist.
///
/// # `event_data` is the caller's
///
/// [`Customers::idle_since`]'s reason, unchanged: the body is the *rendered*
/// wire object and only `vpay-api` knows that shape. It is rendered from
/// [`CustomerRow::redacted`] before this is called, which is also what makes
/// one projection serve the branch where the row no longer exists to read.
///
/// # Errors
///
/// [`DbError::UniqueViolation`] on `events_pkey` for a replayed `event_id`.
/// [`DbError::Persistence`] wrapping [`crate::PersistenceError::Denied`] if
/// `model Customer` lost its `@@allow("delete", …)` — the one refusal that is
/// otherwise silent, spelled here because a hard delete that matched no row
/// while this transaction holds the row's lock cannot be anything else.
/// [`DbError::Query`] for any statement that fails, including the `23503`
/// above; the transaction is rolled back either way, so a failed erasure
/// leaves a live customer rather than a half-erased one.
pub(crate) async fn erase_in_tx(
    cs: &crate::schema::cratestack_schema::Cratestack,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &CustomerRow,
    now: OffsetDateTime,
    event_id: &str,
    event_data: &serde_json::Value,
) -> Result<CustomerErasure, DbError> {
    // The variable is `sql`, and shadowed per statement below, because
    // `crate::sql_audit` requires it: the injection waiver must wrap a
    // variable of exactly that name, so the interpolation audit and the
    // waiver are looking at the same string. (This comment cannot spell the
    // wrapper's name — the scanner matches the literal text and would read
    // its own quotation as a site.)
    let sql = format!("SELECT NOT ({UNREFERENCED}) FROM customers WHERE id = $1");
    let has_history: bool = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(&row.id)
        .fetch_one(&mut **tx)
        .await
        .map_err(DbError::Query)?;

    let erasure = if has_history {
        anonymize(tx, row, now).await?;
        CustomerErasure::Anonymized
    } else {
        hard_delete(cs, tx, row).await?;
        CustomerErasure::HardDeleted
    };

    // The event first, so the redaction below covers it too — see this
    // function's own doc, point 2.
    crate::events::insert_in_tx(
        &mut *tx,
        &crate::NewEvent {
            id: event_id.to_owned(),
            merchant_id: row.merchant_id.clone(),
            livemode: row.livemode,
            event_type: EVENT_CUSTOMER_DELETED.to_owned(),
            object_id: row.id.clone(),
            data: event_data.clone(),
        },
    )
    .await?;

    redact_stored_copies(tx, &row.id, &row.merchant_id).await?;
    Ok(erasure)
}

/// Replaces every text identifier column with [`REDACTED`], NULLs the
/// coordinate, and stamps `anonymized_at`.
///
/// One statement assigning all eleven columns from **two** literals — the
/// marker and a NULL — which is the shape migration `0041`'s
/// `anonymized_customers_carry_the_marker` is written to police: a `SET` list
/// that missed a column produces a row the database refuses outright rather
/// than a row that says a payer was erased while holding one of their
/// details.
///
/// # Why the coordinate is NULLed and not marked
///
/// It is `BIGINT`, and there is no integer that is not a possible place, so a
/// marker value would be a coordinate — somewhere real, attached to a row
/// that claims the payer is gone. [`CustomerAddress::redacted`] carries the
/// same argument for the projection the event body is rendered from, and the
/// CHECK requires exactly this pair of behaviours per column type, so the
/// three cannot drift apart without the erasure failing outright.
///
/// The two columns are NULLed **unconditionally**, including for a customer
/// that never had a coordinate. Assigning only where one existed would be a
/// `SET` list whose shape depends on the row, which is the read-then-write
/// this crate does not do — and the CHECK cannot tell the two apart anyway.
///
/// `anonymized_at IS NULL` is in the `WHERE` even though the caller checked
/// it under the row lock, for [`update_in_tx`]'s reason: a guard belongs in
/// the write. `last_used_at` is deliberately not moved — an erasure is not a
/// use, and moving it would reset the retention clock of a record there is
/// nothing left to retain.
async fn anonymize(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &CustomerRow,
    now: OffsetDateTime,
) -> Result<(), DbError> {
    let sql = format!(
        "UPDATE customers SET \
            name = $2, email = $2, phone = $2, \
            address_line1 = $2, address_line2 = $2, address_city = $2, \
            address_state = $2, address_postal_code = $2, address_country = $2, \
            address_latitude_microdeg = NULL, address_longitude_microdeg = NULL, \
            anonymized_at = $3, updated_at = $3 \
         WHERE id = $1 AND merchant_id = $4 AND anonymized_at IS NULL \
         RETURNING {COLUMNS}"
    );

    sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
        .bind(&row.id)
        .bind(REDACTED)
        .bind(now)
        .bind(&row.merchant_id)
        .fetch_one(&mut **tx)
        .await
        .map(|_| ())
        .map_err(classify_write)
}

/// Removes a customer nothing references, through the generated
/// `delete_many`.
///
/// Through CrateStack rather than as a hand-written `DELETE` so that
/// `a_customer_delete_is_a_delete_and_not_a_soft_delete` goes on pinning the
/// statement that actually reaches Postgres: adding `@@soft_delete` to
/// `model Customer` is a one-line schema edit that compiles, passes
/// `check-schema`, and would turn every hard delete into a flag on a row that
/// keeps the payer's name, email and phone.
///
/// A summary of zero is impossible here — the caller holds this row's lock
/// and has just read it — with one exception, and it is the exception the
/// model's own comment calls the most dangerous line in the file: a lost
/// `@@allow("delete", …)` compiles its refusal into the statement's `WHERE`
/// and matches nothing, silently. That is why this returns an error rather
/// than `Ok(())` on zero.
async fn hard_delete(
    cs: &crate::schema::cratestack_schema::Cratestack,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &CustomerRow,
) -> Result<(), DbError> {
    let summary = cs
        .customer()
        .delete_many()
        .where_(crate::schema::cratestack_schema::customer::id().eq(row.id.clone()))
        .where_(
            crate::schema::cratestack_schema::customer::merchant_id().eq(row.merchant_id.clone()),
        )
        .run_in_tx(&mut *tx, &system_context())
        .await
        .map_err(|error| DbError::from(classify_cratestack(MODEL, "delete", error)))?;

    // `.value`, because `run_in_tx` wraps the ordinary return in a
    // `RunInTxOutcome` carrying the audit events it persisted inside this
    // transaction (cratestack#534). `model Customer` is not `@@audit`-enabled,
    // so the vector is empty and there is nothing to fan out; the wrapper is
    // still what a caller who owns the transaction is handed.
    let summary = summary.value;
    if summary.ok == 1 {
        return Ok(());
    }
    Err(DbError::from(crate::PersistenceError::Denied {
        model: MODEL,
        action: "delete",
        detail: format!(
            "delete_many matched {} row(s) for a customer this transaction holds the lock on; \
             the only way that happens is a lost @@allow(\"delete\", …) on model Customer, \
             whose policy is compiled into the statement's own WHERE",
            summary.ok
        ),
    }))
}

/// Rewrites every copy of this payer's identifiers vpay keeps outside
/// `customers`.
///
/// Seven statements here and five more in [`redact_out_of_band_references`]
/// (migration `0049`'s payment reference and its copies, since 2026-09-23),
/// and the set is closed by measurement rather than by intuition: `an_erasure_leaves_no_payer_identifier_in_any_column_of_any_table`
/// scans every `text`, `varchar` and `jsonb` column `information_schema`
/// knows about, so a store added later fails that test rather than waiting
/// to be noticed here.
///
/// # The rail's own words are a copy too, and they were missed on 2026-09-10
///
/// `charges.failure_raw` and `refunds.failure_raw` hold **the rail's
/// message, verbatim** — `"{code}: {message}"` from MTN's `Reason` and
/// Orange's `raw_reason` — kept so an unmapped decline survives for whoever
/// fixes the mapping table (`docs/flows/failures.md`). Neither is an
/// identifier column and that is exactly why the first pass's enumeration of
/// "the copies that survived a deletion, in full" did not list them: they are
/// unbounded text a mobile-money rail wrote about this payer, and a rail that
/// answers `PAYER_NOT_FOUND: subscriber 2376… is not registered` has put the
/// payer's MSISDN in vpay's database in a column nothing redacts.
///
/// They are replaced by the marker rather than parsed for numbers, because a
/// redaction that had to recognise every spelling a rail might use is a
/// redaction that fails silently on the first one it has not seen. The
/// `failure_code` beside each survives, so *why* the payment failed is still
/// answerable after the payer is gone; only the rail's prose goes. `NULL`
/// stays `NULL` — a charge that never failed must not grow a failure, and
/// `refunds.failure_paired` would refuse the row if it did.
///
/// `refunds.reason` is deliberately left alone: it is the **merchant's** free
/// text about their own refund ("duplicate", "requested\_by\_customer"), the
/// same kind of thing `metadata` is, and the same argument keeps it.
///
/// # `provider_requests` and `webhook_deliveries`
///
/// `provider_requests` deliberately has no redaction: migration `0016` stores
/// no request or response body, only a status code, an attempt number and an
/// operator-facing `error_kind`. `webhook_deliveries` keeps
/// `payload_sha256` and not the payload — but it does get a statement, and
/// for the opposite reason to a leak: see the fourth one below.
/// The `address` a redacted `customer.*` body carries — the value
/// [`REDACT_CUSTOMER_KEY`]'s `$3` is bound to.
///
/// # It has to be key-for-key what the wire object renders
///
/// A stored body this rewrites is read back by a merchant as
/// `vpay_api::model::AddressObject`, on a replayed `POST /v1/customers` or in
/// a redelivered webhook. A key here that the object does not have — or one
/// the object has and this does not — is a shape a merchant's handler meets
/// on a redelivery and nowhere else, which is the worst place to meet one.
/// `the_redacted_address_body_is_the_shape_the_wire_renders` pins the key set
/// and the per-type value; the object's own half is
/// `an_erased_payers_coordinates_are_null_and_not_a_marker` in `vpay-api`.
///
/// # Why the coordinate is `null` and the six are the marker
///
/// [`CustomerAddress::redacted`]'s reason, one layer out: the coordinate is
/// an integer on the wire, so the marker is not a value it can take — and a
/// JSON string in a field both SDKs decode as an integer would fail the
/// decode rather than read as redacted.
///
/// A function rather than a `const`, because `serde_json::json!` is not
/// const-evaluable; it is called once per erasure, which is not a path where
/// building a nine-node `Value` is worth avoiding.
fn redacted_address_json() -> serde_json::Value {
    serde_json::json!({
        "line1": REDACTED,
        "line2": REDACTED,
        "city": REDACTED,
        "state": REDACTED,
        "postal_code": REDACTED,
        "country": REDACTED,
        "latitude_microdeg": serde_json::Value::Null,
        "longitude_microdeg": serde_json::Value::Null,
    })
}

async fn redact_stored_copies(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    customer_id: &str,
    merchant_id: &str,
) -> Result<(), DbError> {
    let address = redacted_address_json();

    // `COALESCE(…, events.data)` and not a bare subquery: `jsonb_object_agg`
    // over an empty object is NULL, and `events.data` is NOT NULL. A
    // `customer.*` body is never empty, so the fallback is unreachable — and
    // an unreachable fallback that keeps the row is the direction to fail in
    // when the alternative is a violated NOT NULL aborting the erasure.
    let sql = format!(
        "UPDATE events SET data = COALESCE( \
             (SELECT jsonb_object_agg(field.key, {REDACT_CUSTOMER_KEY}) \
              FROM jsonb_each(events.data) AS field(key, value)), \
             events.data) \
         WHERE object_id = $1 AND type LIKE 'customer.%'"
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(customer_id)
        .bind(REDACTED)
        .bind(&address)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    // The stored `POST /v1/customers` responses. Its own function because
    // `crate::idempotency` runs the same statement on the other side of the
    // race — see [`redact_stored_responses_in_tx`]. `None`: the erasure means
    // every copy this merchant has, which is the half `store` does not.
    redact_stored_responses_in_tx(tx, customer_id, merchant_id, None).await?;

    // `charges.payer_ref` is the payer's MSISDN as the rail was given it and
    // `payer_ref_masked` the display form of the same number. The marker
    // rather than NULL for the first, so a charge whose payer vpay *did* know
    // stays distinguishable from a redirect-rail charge where it never did;
    // NULL for the second, because a mask is a rendering of a value that no
    // longer exists and `[redacted]` is already the value.
    //
    // Reached through the intents, which is the only path from a customer to
    // a charge. That is why this column survived every earlier reading of
    // "what does a customer deletion leave behind?". Since 2026-09-23 "the
    // intents" means [`PAYERS_INTENTS`], so it includes a customer-less
    // intent that one of this customer's checkout sessions names (ADR-0027).
    let sql = format!(
        "UPDATE charges SET payer_ref = $2, payer_ref_masked = NULL, \
             failure_raw = CASE WHEN failure_raw IS NULL THEN NULL ELSE $2 END \
         WHERE payment_intent_id IN ({PAYERS_INTENTS})"
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(customer_id)
        .bind(REDACTED)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    // The refund's half of the same column. Reached through the charges,
    // which are reached through the intents. `failure_code` is untouched, so
    // `refunds.failure_paired` — "a code with no raw text is a half-written
    // failure" — still holds either way round.
    let sql = format!(
        "UPDATE refunds SET \
             failure_raw = CASE WHEN failure_raw IS NULL THEN NULL ELSE $2 END \
         WHERE charge_id IN \
               (SELECT id FROM charges WHERE payment_intent_id IN ({PAYERS_INTENTS}))"
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(customer_id)
        .bind(REDACTED)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    // NOT a leak, and the only statement here that is not about one: the
    // erasure has just changed the bytes `vpay_worker::webhooks::event_bytes`
    // renders for every `customer.*` event of this object, and
    // `webhook_deliveries.payload_sha256` is the digest the FIRST signed
    // attempt recorded so that a later attempt cannot send different bytes.
    // A delivery mid-ladder when the erasure lands would therefore re-render
    // to a different body, fail `refuse_a_re_rendered_body`, and be
    // DEAD-LETTERED with "a renderer changed under a live delivery" — an
    // operator sent hunting a deploy that never happened, and a merchant who
    // never learns the payer was erased.
    //
    // Clearing the digest on the deliveries that can still be attempted is
    // what makes the next attempt re-sign the redacted body instead. It
    // narrows that guard in exactly one place: the one change of bytes vpay
    // makes on purpose, in the transaction that makes it. `succeeded` and
    // `exhausted` are terminal and are left alone — nothing will re-render
    // them, and the digest of what a merchant was actually sent is forensics.
    let deliveries = "UPDATE webhook_deliveries SET payload_sha256 = NULL \
         WHERE state IN ('pending', 'failed') \
           AND event_id IN \
               (SELECT id FROM events WHERE object_id = $1 AND type LIKE 'customer.%')";
    sqlx::query(deliveries)
        .bind(customer_id)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    // `payment_intents.last_payment_error_message` is the intent's own decline
    // text, reached through [`PAYERS_INTENTS`], the same path the charges
    // above use. It does not hold the rail's raw words today — every writer
    // stores the vpay-authored `public_message()` (the rail's prose lives in
    // `charges.failure_raw`, already redacted above), so NULLing this is
    // defense-in-depth rather than the closing of a live leak. It is redacted
    // because the inventory *classifies* it `rail_failure_text`,
    // `control: redact`, `retention: customer`, and a closed-vocabulary
    // message can stop being closed without a schema change.
    //
    // It has to be NULLed **together with** `last_payment_error_code`: the
    // `lpe_paired` CHECK (migration `0014`) forces the pair both-NULL or
    // both-set, and the code column's closed-vocabulary CHECK (migration
    // `0037`) rejects a text marker like `[redacted]`. NULL is legal for both,
    // so the redaction is an absence, exactly as it is for the coordinate.
    //
    // `customer_id IS NULL OR customer_id = $1` repeats `PAYERS_INTENTS`'
    // guard on the row being **written**, and that is not redundant.
    // Suppose this statement waits on an intent's row lock. Under `READ
    // COMMITTED`, Postgres then re-checks the `WHERE` against the row as the
    // other transaction committed it, but only the target row's own columns.
    // The sub-select's copy of `payment_intents` is not re-read. The one
    // write that can change an intent's customer while an erasure runs is a
    // session create writing `Y` onto a customer-less intent (ADR-0025).
    // That intent is reached here through an old session naming the erased
    // customer, and the create commits while this statement waits on it.
    // Without this predicate the erasure would then rewrite an intent that
    // now names `Y`. `an_erasure_and_a_session_create_naming_another_customer_leave_that_customers_intent_alone`
    // is the test. The `charges` and `refunds` statements above need no
    // equivalent: an intent's customer can only change while the intent has
    // no charge, and so no refund either.
    //
    // This statement may wait on an intent a session create is writing, and
    // that cannot deadlock. The create takes `FOR SHARE` on its customer
    // before it touches the intent (`CheckoutSessions::create`, ADR-0027 D4).
    // So a create naming this customer is already queued behind this
    // erasure's `FOR UPDATE`, and a create naming anyone else never waits on
    // anything this transaction holds.
    let sql = format!(
        "UPDATE payment_intents SET \
             last_payment_error_code = NULL, last_payment_error_message = NULL \
         WHERE (customer_id IS NULL OR customer_id = $1) \
           AND id IN ({PAYERS_INTENTS})"
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(customer_id)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    // `webhook_deliveries.response_excerpt` is the merchant endpoint's
    // response to a delivery, truncated to 512 chars but otherwise un-parsed
    // (`vpay_worker::webhooks::ack_excerpt`) — a receiver that echoes the
    // payload it was sent has put the payer's number in it, so the inventory
    // classifies it `rail_failure_text`, `control: redact`. Unlike
    // `payload_sha256` above — forensics of the bytes vpay *sent*, which is
    // why the terminal rows keep it — this is a copy of what the merchant
    // *said*, so it is redacted for **every** delivery of this payer's
    // `customer.*` events, the terminal ones included, mirroring how
    // `events.data` itself is redacted for every stored body. The marker
    // replaces a value and a `NULL` stays `NULL`, the same shape the
    // `charges.failure_raw` redaction above uses.
    let response_excerpts = "UPDATE webhook_deliveries SET \
             response_excerpt = CASE WHEN response_excerpt IS NULL THEN NULL ELSE $2 END \
         WHERE event_id IN \
               (SELECT id FROM events WHERE object_id = $1 AND type LIKE 'customer.%')";
    sqlx::query(response_excerpts)
        .bind(customer_id)
        .bind(REDACTED)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    redact_out_of_band_references(tx, customer_id, merchant_id).await
}

/// The out-of-band payment reference (migration `0049`, RFC-0004 § 6), and
/// every copy of it — the three places a merchant's `out_of_band[reference]`
/// lands, plus the two delivery columns the rewrite has to keep honest.
///
/// # Why a merchant's free text is redacted here and `invoices.description` is not
///
/// A reference exists to identify **how the payer paid**: a cheque carries
/// the drawer's name and account number, and a bank transfer's reference
/// routinely carries the payer's name. That is data about the payer rather
/// than the merchant's note about their own bill, so the inventory classifies
/// it `payment_reference`, `subject: payer`, `control: redact` — where
/// `invoices.description` and `refunds.reason` are `merchant_note`,
/// `control: none`, and are left alone for the reason
/// [`redact_stored_copies`] gives for `refunds.reason`.
///
/// The marker replaces a value and a `NULL` stays `NULL`, the shape the
/// `failure_raw` redactions use; `reference_length` admits the marker.
///
/// # The five statements
///
/// 1. `manual_payments.reference` for this customer's invoices;
/// 2. `events.data`'s `out_of_band_payment.reference` in every stored
///    `invoice.*` body of those invoices — `invoice.paid` carries it, and a
///    stored event is kept for ever;
/// 3. `webhook_deliveries.payload_sha256`, cleared on the live deliveries of
///    those events, for statement 4 of [`redact_stored_copies`]' reason:
///    statement 2 just changed the bytes a pending attempt would re-render;
/// 4. `webhook_deliveries.response_excerpt` of those deliveries, the terminal
///    ones included — [`redact_stored_copies`]' sixth statement's reason, on
///    the `invoice.*` events that now carry payer detail;
/// 5. the stored `POST /v1/invoices/{id}/pay` and `POST /v1/invoices/{id}`
///    responses, through [`redact_stored_invoice_responses_in_tx`], which
///    `crate::idempotency`'s `store` also runs on the other side of the
///    issue-#111 race.
///
/// Statements 2–4 match only bodies whose `out_of_band_payment.reference` is
/// a JSON **string**, so an invoice paid without a reference — or through a
/// rail — is not touched, and a delivery's digest is cleared only where the
/// body it signed actually changed.
///
/// All plain `&'static str`: nothing is interpolated, so none of them is an
/// `AssertSqlSafe` site.
async fn redact_out_of_band_references(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    customer_id: &str,
    merchant_id: &str,
) -> Result<(), DbError> {
    let manual_payments = "UPDATE manual_payments SET reference = $2 \
         WHERE reference IS NOT NULL \
           AND invoice_id IN (SELECT id FROM invoices WHERE customer_id = $1)";
    sqlx::query(manual_payments)
        .bind(customer_id)
        .bind(REDACTED)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    let events = "UPDATE events SET data = jsonb_set(data, \
             '{out_of_band_payment,reference}', to_jsonb($2::TEXT)) \
         WHERE type LIKE 'invoice.%' \
           AND object_id IN (SELECT id FROM invoices WHERE customer_id = $1) \
           AND jsonb_typeof(data #> '{out_of_band_payment,reference}') = 'string'";
    sqlx::query(events)
        .bind(customer_id)
        .bind(REDACTED)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    let digests = "UPDATE webhook_deliveries SET payload_sha256 = NULL \
         WHERE state IN ('pending', 'failed') \
           AND event_id IN \
               (SELECT id FROM events \
                WHERE type LIKE 'invoice.%' \
                  AND object_id IN (SELECT id FROM invoices WHERE customer_id = $1) \
                  AND jsonb_typeof(data #> '{out_of_band_payment,reference}') = 'string')";
    sqlx::query(digests)
        .bind(customer_id)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    let excerpts = "UPDATE webhook_deliveries SET \
             response_excerpt = CASE WHEN response_excerpt IS NULL THEN NULL ELSE $2 END \
         WHERE event_id IN \
               (SELECT id FROM events \
                WHERE type LIKE 'invoice.%' \
                  AND object_id IN (SELECT id FROM invoices WHERE customer_id = $1) \
                  AND jsonb_typeof(data #> '{out_of_band_payment,reference}') = 'string')";
    sqlx::query(excerpts)
        .bind(customer_id)
        .bind(REDACTED)
        .execute(&mut **tx)
        .await
        .map_err(classify_write)?;

    redact_stored_invoice_responses_in_tx(tx, customer_id, merchant_id, None).await
}

/// Rewrites stored invoice responses whose `out_of_band_payment.reference`
/// belongs to one of `customer_id`'s invoices — every one of this merchant's,
/// or exactly one key's.
///
/// [`redact_stored_responses_in_tx`]'s shape and reason, for the other body
/// that can carry payer detail since migration `0049`: an invoice paid out of
/// band renders its reference, and `POST /v1/invoices/{id}/pay` and a
/// bodiless `POST /v1/invoices/{id}` on it store that body for 24 hours to
/// replay. Two callers — the erasure (`only_key = None`) and
/// `crate::idempotency`'s `store` for a
/// [`crate::ResponseSubject::OutOfBandInvoice`] body that lost the race to an
/// erasure (`Some(key)`) — and one statement, so the two sides of the race
/// cannot disagree about what a redacted body is.
///
/// # Errors
///
/// [`DbError::Query`] if the statement fails.
pub(crate) async fn redact_stored_invoice_responses_in_tx(
    tx: &mut sqlx::PgConnection,
    customer_id: &str,
    merchant_id: &str,
    only_key: Option<&str>,
) -> Result<(), DbError> {
    let responses = "UPDATE idempotency_keys SET response_body = jsonb_set(response_body, \
             '{out_of_band_payment,reference}', to_jsonb($2::TEXT)) \
         WHERE merchant_id = $3 \
           AND ($4::TEXT IS NULL OR idempotency_key = $4) \
           AND response_body->>'object' = 'invoice' \
           AND response_body->>'id' IN (SELECT id FROM invoices WHERE customer_id = $1) \
           AND jsonb_typeof(response_body #> '{out_of_band_payment,reference}') = 'string'";
    sqlx::query(responses)
        .bind(customer_id)
        .bind(REDACTED)
        .bind(merchant_id)
        .bind(only_key)
        .execute(&mut *tx)
        .await
        .map_err(classify_write)?;

    Ok(())
}

/// Rewrites stored `POST /v1/customers` responses that render `customer_id`
/// into the redacted object — every one of this merchant's, or exactly one.
///
/// The response is kept for 24 hours so a retried request answers what the
/// original did, which means the exact JSON that was answered — the payer
/// included — sits in `idempotency_keys.response_body` for a day. Matched on
/// the body's own `object`/`id` rather than on the request path, because the
/// path is stored as text and the body is the thing that actually holds the
/// identifiers. Merchant-scoped as well, because the primary key is
/// `(merchant_id, idempotency_key)` and this crate never reaches across a
/// tenant even when the id it holds could only belong to one.
///
/// # Why this is a function with two callers and not a line of
/// [`redact_stored_copies`]
///
/// The erasure can only redact rows that exist when it runs, and a
/// `POST /v1/customers/{id}` stores its response **after** its own
/// transaction commits (`vpay_api::v1::payment_intents::PostRequest::finish`).
/// An update that commits, is overtaken by an erasure and only then stores
/// its response therefore wrote the pre-erasure object into a table this
/// statement had already been through — issue #111, and it was re-readable
/// by replaying that request's `Idempotency-Key` until `expires_at`.
///
/// So `crate::idempotency`'s `store` calls this too, under the payer's row
/// lock, when the response it is asked to store is a customer's and that
/// customer has since been erased. One statement, two callers, one definition
/// of what a redacted stored body is: a second spelling of this rule is how
/// the two sides of that race end up disagreeing about which keys are a
/// payer's.
///
/// # `only_key`, and why the two callers do not want the same rows
///
/// The erasure passes `None` and means every copy: it is sweeping a table it
/// has never looked at before, and the rows are whatever 24 hours of this
/// merchant's traffic left behind.
///
/// `store` passes `Some(its own key)`, and that is the whole of what it has
/// to fix. Every row that existed before it ran was either swept by the
/// erasure — which holds `FOR UPDATE` on the payer's row while it does so —
/// or belongs to another `store` that answers for itself under the same
/// share lock. The only row this one can have re-introduced the payer into is
/// the row it just wrote.
///
/// Passing `None` from `store` would be correct and three things worse. It
/// would scan every key this merchant has used in 24 hours on **every**
/// customer-route store where the payer is gone — which includes the `404`
/// any caller can ask for by naming a `cus_…` that does not exist, so the
/// cost of one request would grow with the number of requests before it. It
/// would take a row lock on every match, so two stores for the same erased
/// payer could each hold the row the other is scanning towards and deadlock.
/// And it would be a wider claim than the one this function's callers make in
/// their own doc comments, which say the store redacts *the body it just
/// stored*.
///
/// # Errors
///
/// [`DbError`] as [`classify_write`] maps it, for a statement that fails.
pub(crate) async fn redact_stored_responses_in_tx(
    tx: &mut sqlx::PgConnection,
    customer_id: &str,
    merchant_id: &str,
    only_key: Option<&str>,
) -> Result<(), DbError> {
    // `$5::TEXT IS NULL OR …` rather than two statements: a second spelling
    // of this rewrite is a second place for the two sides of the race to
    // disagree about which keys are a payer's, and `crate::sql_audit` counts
    // the sites for that reason. A bound `$5` is a constant when the plan is
    // built, so the disjunct folds away and the equality is an index qual on
    // the primary key; a generic plan that cannot fold it still locks only
    // the rows that match, which is the property the deadlock argument above
    // needs.
    let sql = format!(
        "UPDATE idempotency_keys SET response_body = COALESCE( \
             (SELECT jsonb_object_agg(field.key, {REDACT_CUSTOMER_KEY}) \
              FROM jsonb_each(idempotency_keys.response_body) AS field(key, value)), \
             response_body) \
         WHERE merchant_id = $4 \
           AND ($5::TEXT IS NULL OR idempotency_key = $5) \
           AND response_body->>'object' = 'customer' \
           AND response_body->>'id' = $1"
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(customer_id)
        .bind(REDACTED)
        .bind(redacted_address_json())
        .bind(merchant_id)
        .bind(only_key)
        .execute(&mut *tx)
        .await
        .map_err(classify_write)?;

    Ok(())
}

/// Answers "has this payer been erased?", and takes the share lock that makes
/// the answer hold until the caller's transaction ends.
///
/// **`FOR SHARE`, not a plain read.** The question is being asked in order to
/// write, so an answer that can go stale between the read and the write is no
/// answer at all: an erasure committing in that gap is exactly the race issue
/// #111 is about, one statement later. A share lock is compatible with other
/// readers and with a second response being stored, and it conflicts with the
/// `SELECT … FOR UPDATE` every erasure takes first ([`lock_for_update`], and
/// the sweep's [`Customers::erase_idle`]) — so the two serialise in whichever
/// order they arrive, and neither can slip between the other's read and its
/// write.
///
/// # No row is `true`
///
/// A customer that has been **hard-deleted** leaves nothing behind, so
/// absence has to read as erased rather than as live — the opposite default
/// would leave the whole hard-delete branch of the erasure open. The other
/// ways to reach `None` are another merchant's id and one that never existed,
/// and for both of those the caller's body cannot be that customer's rendered
/// object anyway: the redaction this answer gates is matched on the body's own
/// `id`, so a `true` that redacts nothing is what they get.
///
/// # Errors
///
/// [`DbError::Query`] if the read fails, including a lock wait that is
/// cancelled.
pub(crate) async fn erased_under_share_lock(
    tx: &mut sqlx::PgConnection,
    merchant_id: &str,
    id: &str,
) -> Result<bool, DbError> {
    let erased: Option<bool> = sqlx::query_scalar(
        "SELECT anonymized_at IS NOT NULL FROM customers \
         WHERE merchant_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(merchant_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::Query)?;

    Ok(erased.unwrap_or(true))
}

#[async_trait::async_trait]
pub trait Customers: Send + Sync {
    /// Reads one customer *for this merchant*. `None` means "no such
    /// customer for you", which covers both a missing id and another
    /// merchant's id — see the module comment for why those two must be
    /// indistinguishable.
    ///
    /// Hand-written for `insert_in_tx`'s reason inverted (named without a
    /// link: it is `pub(crate)`): the row has
    /// to carry `metadata`, and the generated model struct has no field for
    /// it, so a CrateStack read could not render the wire object at all.
    ///
    /// # Errors
    ///
    /// [`DbError::Query`] if the read fails.
    async fn get_for_merchant(
        &self,
        merchant_id: &str,
        id: &str,
    ) -> Result<Option<CustomerRow>, DbError>;

    /// One page of this merchant's customers, newest first, plus whether more
    /// exist beyond it.
    ///
    /// Ordering, cursors and `has_more` work exactly as
    /// [`crate::PaymentIntents::list_page`]'s do — read that one for the
    /// direction-of-travel argument and for why an unknown cursor yields an
    /// empty page rather than the newest rows.
    ///
    /// # Why this stays raw SQL
    ///
    /// The cursor is `seq < (SELECT seq FROM customers WHERE id = $2 AND
    /// merchant_id = $1)` — a *correlated subquery*, which
    /// `cratestack::Filter` has no constructor for (`find_many`'s builder
    /// takes `where_`/`where_expr`/`where_any` over column comparisons only,
    /// `query/read/find_many.rs`). The two-statement alternative — resolve
    /// the cursor id to a `seq`, then filter on the literal — is a different
    /// query with a race in it: between the two reads the cursor row can be
    /// deleted, and this table's rows *are* deleted, by both
    /// `DELETE /v1/customers/{id}` and the retention sweep. The one-statement
    /// form degrades to an empty page there; the two-statement form would
    /// either error or silently page from the newest row.
    ///
    /// # Errors
    ///
    /// [`DbError::Query`] if the read fails.
    async fn list_page(
        &self,
        merchant_id: &str,
        page: &CustomerListPage,
    ) -> Result<(Vec<CustomerRow>, bool), DbError>;

    /// Records that something used this customer, moving `last_used_at`
    /// forward to `now`.
    ///
    /// # This is the write the retention sweep reads
    ///
    /// "Used" is defined by migration `0034`'s column comment and means:
    /// created, updated, or named by a payment intent, a checkout session or
    /// an invoice (migration `0036` added the third).
    /// Every one of those call sites ends here, and a call site that is
    /// missing does not fail — it makes a live customer *look* idle, and the
    /// sweep deletes it twelve months later with nothing in any log saying
    /// anything unusual happened. That is why
    /// `a_customer_used_by_a_recent_intent_survives_the_sweep` exercises the
    /// confirm path rather than calling this method directly.
    ///
    /// # Monotonic, so a use can never move the clock backwards
    ///
    /// `now` is the *calling process's* instant and two vpay processes do not
    /// share a clock, so a plain assignment would let a server whose clock is
    /// a second behind rewind a customer's retention clock — and the sweep's
    /// horizon is twelve months, so a rewind is not a rounding error, it is
    /// the difference between a customer surviving a pass and not. This is
    /// also the reason migration `0034` carries no
    /// `CHECK (last_used_at >= created_at)`; see that migration.
    ///
    /// **The guard is the `WHERE`, not a `GREATEST`, and the distinction is
    /// worth stating here rather than only in the implementation.** This doc
    /// claimed `SET last_used_at = GREATEST(last_used_at, $2)` until
    /// 2026-09-07 and no such statement is ever rendered:
    /// `UpdateCustomerInput` renders a plain assignment and `cratestack`
    /// 0.11.1 has no way to express `GREATEST` in a `SET`. The monotonicity
    /// is enforced by `where_(last_used_at.lt(now))` instead — a stamp that
    /// would move the clock backwards matches zero rows. Observably the same,
    /// with one difference a caller can see: this returns `Ok(false)` for a
    /// backwards stamp, where a `GREATEST` assignment would return
    /// `Ok(true)`. That is why `Ok(false)` has three normal meanings below
    /// and not two. `a_retention_stamp_never_moves_a_customers_clock_backwards`
    /// proves the behaviour against a real Postgres; no unit test can, because
    /// `UpdateManySet::preview_sql` renders the predicate as the literal
    /// `<filters> AND <update_policy>`.
    ///
    /// # Unscoped, and named for it
    ///
    /// Deliberately no `merchant_id`. Its callers hold a customer id they
    /// have *already* resolved through [`Customers::get_for_merchant`] or
    /// through a foreign key on a row they own, so re-filtering by a tenant
    /// derived from that same id would be an authorisation check against
    /// itself — [`crate::CheckoutSessions::find_open_by_intent`]'s argument,
    /// unchanged.
    ///
    /// `Ok(false)` means no row moved, which is normal: the id may name a
    /// customer another request deleted between the resolve and this call.
    /// It is never an error, because a payment must not fail because a
    /// retention clock could not be stamped.
    ///
    /// # Errors
    ///
    /// [`DbError::Persistence`] wrapping a
    /// [`crate::PersistenceError::Denied`] if `model Customer` loses its
    /// `@@allow("update", …)`. **That refusal is silent**: `update_many`
    /// compiles the policy into the statement's own `WHERE`, so the arm's
    /// loss shows up as `Ok(false)` and not as this error — see the model's
    /// own comment, and `every_action_this_module_calls_has_an_allow_arm`.
    async fn touch_last_used(&self, id: &str, now: OffsetDateTime) -> Result<bool, DbError>;

    /// Every live customer idle since before `horizon`, oldest first, at most
    /// `limit` of them — the retention sweep's backlog query.
    ///
    /// The **read** half of the sweep, split from the delete for
    /// [`crate::CheckoutSessions::due_for_expiry`]'s reason: the
    /// `customer.deleted` event's `data` is the *rendered* wire object, which
    /// only `vpay-api` knows how to shape, so the caller has to hold the row
    /// before the write that describes it.
    ///
    /// # Not tenant-scoped, because its caller is a sweep
    ///
    /// It selects a *time*, not a tenant — exactly as `due_for_expiry` does.
    ///
    /// # It no longer carries the `NOT EXISTS` guard, and that is the change
    ///
    /// This query excluded every customer an intent, a session or an invoice
    /// referenced, because the delete that followed it could not have removed
    /// one: the foreign keys are `NO ACTION`. Offering one would have minted
    /// an `evt_…` for a deletion Postgres was about to refuse.
    ///
    /// Since migration `0041` a referenced customer *is* erasable — it is
    /// anonymised rather than deleted — so excluding it here would have
    /// exempted from the twelve-month retention promise exactly the customers
    /// the promise is about: the ones vpay has taken money from. The
    /// `NOT EXISTS` triple survives as [`UNREFERENCED`], where
    /// `erase_in_tx` uses it to choose between the two shapes; this query
    /// no longer needs it, and `the_sweep_guard_names_every_table_that_can_reference_a_customer`
    /// still pins the set of tables at three.
    ///
    /// What it does exclude is `anonymized_at IS NOT NULL`. Without that
    /// clause an anonymised customer stays idle for ever and the sweep offers
    /// it again on the next pass, and the one after — an hourly
    /// `customer.deleted` about a payer already erased, for the life of the
    /// deployment.
    ///
    /// # Why this stays raw SQL
    ///
    /// The `IS NULL` filter alone would go through `find_many`, but this
    /// query returns a [`CustomerRow`] and that struct carries `metadata`,
    /// which `model Customer` does not declare and must not (see the model's
    /// GAP note). A generated read could not build the row at all.
    ///
    /// # Errors
    ///
    /// [`DbError::Query`] if the read fails.
    async fn idle_since(
        &self,
        horizon: OffsetDateTime,
        limit: i64,
    ) -> Result<Vec<CustomerRow>, DbError>;

    /// Erases one idle customer — hard-deleting it if nothing references it
    /// and anonymising it if something does — **and** appends the
    /// `customer.deleted` event that tells its merchant so, in one
    /// transaction. `Ok(None)` means it was no longer eligible.
    ///
    /// The other half of [`Customers::idle_since`], and the same argument
    /// [`crate::CheckoutSessions::expire_due`] makes for being one function
    /// rather than two calls: a crash between the erasure and the event would
    /// erase a merchant's customer with nobody ever told, and there is no
    /// sweep over "customers erased without an event" and no way to build one
    /// for the branch where the row is gone. One transaction makes that
    /// window not exist.
    ///
    /// # The guard is the statement, and it is re-evaluated here
    ///
    /// `last_used_at < horizon` and `anonymized_at IS NULL`, re-checked
    /// inside this transaction under `SELECT … FOR UPDATE` rather than
    /// trusted from [`Customers::idle_since`]. A merchant can use the
    /// customer between the read and the write, and a customer a payment was
    /// just taken from must not be erased on the strength of a read taken
    /// before it. `Ok(None)` is the **normal** answer for that, for a
    /// concurrent sweep, and for a merchant who deleted it by hand — and no
    /// event is written on that path, which is what makes a second sweep
    /// produce no second `customer.deleted`.
    ///
    /// The `NOT EXISTS` triple is **not** part of the guard any more: since
    /// migration `0041` a referenced customer is anonymised rather than
    /// skipped, so it decides the shape of the erasure instead of whether one
    /// happens. See [`Customers::idle_since`].
    ///
    /// # `horizon` is the caller's
    ///
    /// For [`crate::CheckoutSessions::expire_due`]'s reason: twelve months is
    /// a **product** rule the worker owns
    /// (`vpay_worker::handlers::CUSTOMER_IDLE_AFTER`), and both sides of the
    /// comparison belonging to one layer is what keeps it one rule. It also
    /// means a test can sweep a horizon in the future instead of rewriting a
    /// stored timestamp.
    ///
    /// # `event_data` is rendered from a row this method has not read yet
    ///
    /// The caller renders it from the page [`Customers::idle_since`] handed
    /// it, redacted through [`CustomerRow::redacted`] — which is what lets
    /// one projection serve both branches, including the one where the row is
    /// gone by the time the event is written. Everything in a redacted object
    /// except `metadata` is immutable, so the only value that can be stale is
    /// a merchant's `metadata` changed between the two reads; that was true
    /// of the delete this replaces and is not made worse here.
    ///
    /// # Errors
    ///
    /// [`DbError::UniqueViolation`] on `events_pkey` if `event_id` has
    /// already been emitted, and everything `erase_in_tx` lists — named
    /// without a link because it is `pub(crate)`. **The transaction is rolled
    /// back on any of them, so the customer survives whole and the next sweep
    /// retries it.**
    async fn erase_idle(
        &self,
        id: &str,
        horizon: OffsetDateTime,
        now: OffsetDateTime,
        event_id: &str,
        event_data: &serde_json::Value,
    ) -> Result<Option<CustomerErasure>, DbError>;
}

/// `time::OffsetDateTime` (vpay's convention for every TIMESTAMPTZ this crate
/// binds) as the `chrono::DateTime<Utc>` CrateStack's generated inputs and
/// filters take.
///
/// The **second** place this crate crosses the chrono/time boundary, and the
/// first in this direction: `client_assertion::chrono_to_offset_date_time`
/// converts the other way for `authkestra-op`, and its comment carries the
/// argument that the two types model the same instant so the conversion is a
/// reinterpretation rather than an approximation.
///
/// # Why the fallback can never be taken, and why it is `MAX_UTC` anyway
///
/// `chrono::DateTime::<Utc>::from_timestamp` answers `None` only outside
/// chrono's own range, which is roughly ±262,000 years from the epoch.
/// `time::OffsetDateTime` (default features, as this workspace builds it)
/// spans years −9999..=9999 — four orders of magnitude narrower — so **no
/// value of the argument type can reach the `unwrap_or`**.
/// [`the_chrono_conversion_is_total_over_every_instant_time_can_hold`](self)
/// proves that at both extremes of the domain rather than asserting it here.
///
/// ADR-0007 denies `expect` in production code, so an unreachable branch
/// still has to answer something, and *which* answer is not arbitrary. Both
/// callers of this function are [`Customers::touch_last_used`]'s, and
/// `MAX_UTC` in either slot means "this customer is freshly used": the filter
/// `last_used_at < MAX` matches, and the assignment writes an instant no
/// horizon is ever after. So the unreachable branch fails in the direction
/// that **keeps** a merchant's personal-data record rather than the one that
/// deletes it. `UNIX_EPOCH` — the obvious other choice — would do the
/// opposite: it would stamp a live customer as maximally idle and hand it to
/// the next sweep.
fn to_chrono(at: OffsetDateTime) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::<chrono::Utc>::from_timestamp(at.unix_timestamp(), at.nanosecond())
        .unwrap_or(chrono::DateTime::<chrono::Utc>::MAX_UTC)
}

/// The `NOT EXISTS` triple that decides which shape an erasure takes, read by
/// [`erase_in_tx`] and by nothing else since migration `0041`.
///
/// **It stopped being a guard and became a branch, and the difference is the
/// whole of issue #68.** Until 2026-09-10 this was in
/// [`Customers::idle_since`]'s `WHERE` as well, so a customer any of the
/// three tables referenced was skipped by the retention sweep and refused by
/// `DELETE /v1/customers/{id}` — which exempted from the twelve-month
/// promise exactly the payers the promise is about, the ones vpay had taken
/// money from. It now selects between hard-deleting the row and anonymising
/// it; every customer is erasable either way.
///
/// A `const` rather than a function taking the outer query's alias, and that
/// is a constraint from `crate::sql_audit` rather than a preference: every
/// `{…}` a statement interpolates has to resolve to a `const …: &str` in this
/// crate, so a computed fragment — however fixed its inputs — fails the audit
/// by construction. Both call sites spell the table `customers`, so there was
/// no alias to parameterise anyway; the first draft took one, and the gate is
/// what pointed out that it did not need to.
///
/// **Invoices joined this list on 2026-09-07** (migration `0036`), and they
/// are the reason to re-read this constant rather than skim it. This comment
/// said "invoices are the third object that would belong here and do not
/// exist" while that was true; the clause below is what makes it stop being
/// a comment.
///
/// Without the third `NOT EXISTS`, nothing breaks *loudly*, and what breaks
/// changed with the meaning of the constant. It used to be a wasted `evt_…`
/// once an hour for a customer Postgres would refuse to delete. It is now
/// worse: [`erase_in_tx`] would take the **hard-delete** branch for an
/// invoiced customer, `invoices.customer_id`'s `NO ACTION` foreign key would
/// raise `23503`, and the whole erasure — event, redactions and all — would
/// roll back. The payer would not be erased, and the merchant would be told
/// nothing. `an_invoiced_customer_is_anonymised_rather_than_deleted` is the
/// test, and it is what a missing clause fails on.
const UNREFERENCED: &str = "NOT EXISTS (SELECT 1 FROM payment_intents WHERE customer_id = customers.id) \
     AND NOT EXISTS (SELECT 1 FROM checkout_sessions WHERE customer_id = customers.id) \
     AND NOT EXISTS (SELECT 1 FROM invoices WHERE customer_id = customers.id)";

#[async_trait::async_trait]
impl Customers for crate::repository::PgRepositories {
    async fn get_for_merchant(
        &self,
        merchant_id: &str,
        id: &str,
    ) -> Result<Option<CustomerRow>, DbError> {
        let sql = format!("SELECT {COLUMNS} FROM customers WHERE merchant_id = $1 AND id = $2");

        sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
            .bind(merchant_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(DbError::Query)
    }

    async fn list_page(
        &self,
        merchant_id: &str,
        page: &CustomerListPage,
    ) -> Result<(Vec<CustomerRow>, bool), DbError> {
        let limit = page.limit.max(1);
        let backwards = page.ending_before.is_some();
        let direction = if backwards { "ASC" } else { "DESC" };

        // The cursor subqueries are merchant-scoped exactly as
        // `payment_intents::list_page`'s are, so a cursor from another tenant
        // resolves to NULL rather than to a position in their range.
        let sql = format!(
            "SELECT {COLUMNS} FROM customers \
             WHERE merchant_id = $1 \
               AND ($2::TEXT IS NULL \
                    OR seq < (SELECT seq FROM customers \
                              WHERE id = $2 AND merchant_id = $1)) \
               AND ($3::TEXT IS NULL \
                    OR seq > (SELECT seq FROM customers \
                              WHERE id = $3 AND merchant_id = $1)) \
             ORDER BY seq {direction} \
             LIMIT $4"
        );

        // One more than asked for, so `has_more` is a fact about the database
        // rather than a guess — `payment_intents::list_page`'s device.
        let mut rows = sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
            .bind(merchant_id)
            .bind(page.starting_after.as_deref())
            .bind(page.ending_before.as_deref())
            .bind(limit.saturating_add(1))
            .fetch_all(&self.pool)
            .await
            .map_err(DbError::Query)?;

        let has_more = i64::try_from(rows.len()).unwrap_or(i64::MAX) > limit;
        rows.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        // `ending_before` scanned ascending to find the rows *nearest* the
        // cursor; the page itself is newest-first either way.
        if backwards {
            rows.reverse();
        }

        Ok((rows, has_more))
    }

    async fn touch_last_used(&self, id: &str, now: OffsetDateTime) -> Result<bool, DbError> {
        // THROUGH CRATESTACK. `update_many` and not `update(pk)`, for
        // `webhook_deliveries::mark_fanned_out_in_tx`'s reason: `update` by
        // primary key has nowhere to put a guard, and this one needs
        // `GREATEST` semantics that the generated `SET` cannot express...
        //
        // — which it cannot, and that is worth being exact about rather than
        // glossing. `UpdateCustomerInput` renders `last_used_at = $n`, a
        // plain assignment. The `GREATEST` this method's doc promises is
        // therefore enforced by the *filter* instead: `last_used_at < now`
        // means a stamp that would move the clock backwards matches zero rows
        // and is a no-op, which is the same observable behaviour and is the
        // only form the generated statement can take. `Ok(false)` then covers
        // one more normal case — "already stamped at or after this instant" —
        // and the doc's "no row moved is normal" is why that is safe.
        let cs = &self.cs;
        let summary = cs
            .customer()
            .update_many()
            .where_(crate::schema::cratestack_schema::customer::id().eq(id.to_owned()))
            .where_(crate::schema::cratestack_schema::customer::last_used_at().lt(to_chrono(now)))
            .set(crate::schema::cratestack_schema::UpdateCustomerInput {
                last_used_at: Some(to_chrono(now)),
                ..crate::schema::cratestack_schema::UpdateCustomerInput::default()
            })
            .run(&system_context())
            .await
            .map_err(|error| DbError::from(classify_cratestack(MODEL, "update", error)))?;

        // `BatchSummary::ok` is `updated.len()` from the statement's own
        // `RETURNING` (`update_many_exec.rs:126-131`), so it is the number
        // `rows_affected()` would have given. `id` is the primary key, so
        // this is 0 or 1 and never more.
        Ok(summary.ok == 1)
    }

    async fn idle_since(
        &self,
        horizon: OffsetDateTime,
        limit: i64,
    ) -> Result<Vec<CustomerRow>, DbError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM customers \
             WHERE last_used_at < $1 AND anonymized_at IS NULL \
             ORDER BY last_used_at ASC \
             LIMIT $2"
        );

        sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
            .bind(horizon)
            .bind(limit.max(1))
            .fetch_all(&self.pool)
            .await
            .map_err(DbError::Query)
    }

    async fn erase_idle(
        &self,
        id: &str,
        horizon: OffsetDateTime,
        now: OffsetDateTime,
        event_id: &str,
        event_data: &serde_json::Value,
    ) -> Result<Option<CustomerErasure>, DbError> {
        let mut tx = self.pool.begin().await.map_err(DbError::Query)?;

        // `FOR UPDATE`, and the whole row rather than a `RETURNING` off the
        // write, because the branch `erase_in_tx` takes needs the row's
        // merchant and livemode *before* either write — and on the
        // hard-delete branch there is nothing left to return them from.
        // Re-evaluating the guard here rather than trusting `idle_since`'s
        // page is what makes a customer used between the two survive.
        let sql = format!(
            "SELECT {COLUMNS} FROM customers \
             WHERE id = $1 AND last_used_at < $2 AND anonymized_at IS NULL \
             FOR UPDATE"
        );

        let Some(row) = sqlx::query_as::<_, CustomerRow>(AssertSqlSafe(sql))
            .bind(id)
            .bind(horizon)
            .fetch_optional(&mut *tx)
            .await
            .map_err(DbError::Query)?
        else {
            // No longer eligible. The transaction is dropped, which rolls it
            // back; nothing was written, and no event describes an erasure
            // that did not happen.
            return Ok(None);
        };

        let erasure = erase_in_tx(&self.cs, &mut tx, &row, now, event_id, event_data).await?;

        tx.commit().await.map_err(DbError::Query)?;
        Ok(Some(erasure))
    }
}

#[cfg(test)]
mod tests {
    //! No database. Everything here is either a render of a statement
    //! (`preview_sql` does no I/O) or a question about the **compiled**
    //! `ModelDescriptor`, which is `schemas/vpay.cstack` as rustc saw it.
    //!
    //! `backends/crates/vpay-db/tests/repositories.rs` is where a real
    //! Postgres proves the behaviour these assertions only imply, and
    //! `backends/tests/integration/tests/postgres_smoke.rs` is where
    //! migration `0034`'s constraints are proved to fire.

    use sqlx::postgres::PgPoolOptions;

    use super::{
        CustomerAddress, CustomerPatch, CustomerRow, NewCustomer, UNREFERENCED, to_chrono,
    };

    /// A pool that has never opened a connection, and cannot: the port is
    /// unroutable. `connect_lazy` does no I/O, and neither does
    /// `preview_sql`. [`crate::disabled_clients`]' device.
    fn lazy_cratestack() -> crate::schema::cratestack_schema::Cratestack {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1:1/unused")
            .expect("a lazy pool parses its URL and connects to nothing");
        crate::schema::cratestack_schema::Cratestack::builder(pool).build()
    }

    /// The generated create input has **no `metadata` field**, which is what
    /// keeps [`super::insert_in_tx`] a hand-written statement.
    ///
    /// This is the tripwire migration `0034` left the column's `DEFAULT` off
    /// to arm. Two things would move it, and each should:
    ///
    /// * declaring `metadata Json` on `model Customer` — the rendered
    ///   statement would name the column, this fails, and whoever did it has
    ///   to re-read the model's GAP note about
    ///   `Value::from_plain_json`'s number demotion before deleting this
    ///   test;
    /// * an upstream CrateStack that learned to carry an undeclared column,
    ///   which is not a thing 0.11.1 does and would be worth knowing about.
    ///
    /// It asserts the *absence* of a column from a rendered `INSERT`, which
    /// is a weaker signal than asserting a presence — so the second half
    /// asserts the statement is the one this test thinks it is looking at,
    /// and would fail loudly if `preview_sql` ever rendered something else
    /// entirely.
    #[tokio::test]
    async fn a_generated_customer_insert_cannot_carry_metadata() {
        let cs = lazy_cratestack();
        let input = crate::schema::cratestack_schema::CreateCustomerInput {
            id: "cus_0123456789abcdefghjkmnpq".to_owned(),
            merchant_id: "acme-cameroon-tenant".to_owned(),
            livemode: false,
            name: None,
            email: None,
            phone: Some("237600000200".to_owned()),
            // The eight address columns and `anonymized_at` joined the model
            // in migration 0041 and are therefore fields of this input.
            // Spelled out rather than defaulted, because
            // `CreateCustomerInput` has no `Default` and — more to the point
            // — a struct literal is what makes a column added to the model
            // without being thought about here a compile error. That is not
            // hypothetical: the two coordinate columns were added on
            // 2026-09-11 and this literal is where the compiler said so.
            address_line1: None,
            address_line2: None,
            address_city: None,
            address_state: None,
            address_postal_code: None,
            address_country: None,
            address_latitude_microdeg: None,
            address_longitude_microdeg: None,
            anonymized_at: None,
            last_used_at: super::to_chrono(time::OffsetDateTime::UNIX_EPOCH),
        };

        let sql = cs.customer().create(input).preview_sql();

        // The `RETURNING` clause names every column of the model, `seq` and
        // the two timestamps included, so the assertions below have to be
        // about the **insert column list** alone. Splitting on `RETURNING`
        // rather than substring-searching the whole statement is what makes
        // this test say what it means; the first version of it did not, and
        // failed on its own `RETURNING`.
        let (written, returned) = sql
            .split_once(" RETURNING ")
            .expect("the generated insert returns the model projection");

        assert!(
            written.starts_with("INSERT INTO customers ("),
            "this test is no longer looking at a customers insert: {sql}"
        );
        assert!(
            !written.contains("metadata"),
            "`metadata` became expressible through the generated input. Before moving \
             `customers::insert_in_tx` onto it, re-read `model Customer`'s GAP note: \
             `Value::from_plain_json` demotes any JSON number outside i64 to f64, and this \
             column is merchant-authored and is echoed back verbatim. Statement: {sql}"
        );
        assert!(
            !written.contains("seq"),
            "`seq` is GENERATED ALWAYS; an insert that named it would be refused outright. \
             `@default(dbgenerated())` on `model Customer` is what keeps it out: {sql}"
        );
        // `created_at`/`updated_at` carry `@default(now())`, so the generated
        // input drops them and the column defaults fire — the same property
        // `disabled_clients`' upsert test pins, and the reason those two
        // columns keep their `DEFAULT now()` while no other column has one.
        assert!(
            !written.contains("created_at") && !written.contains("updated_at"),
            "`created_at`/`updated_at` must be left to their column defaults: {sql}"
        );
        // And the split really did separate the two halves — otherwise every
        // assertion above would be vacuously true on an empty string.
        assert!(
            returned.contains("seq") && returned.contains("created_at"),
            "the RETURNING projection is not the model's: {sql}"
        );
        assert!(
            !returned.contains("metadata"),
            "an undeclared column cannot be in the model projection; if it is, the model \
             now declares `metadata` and the whole GAP note is stale: {sql}"
        );
    }

    /// `touch_last_used` assigns `last_used_at` and **no other column**.
    ///
    /// This is what stops a retention stamp from being a covert full update.
    /// `UpdateCustomerInput::default()` leaves every other field `None`, and
    /// `update_sql_value` emits nothing for a `None`
    /// (`cratestack-macros/src/shared/sql.rs:37-44`). If that ever changed —
    /// an upstream that rendered every field, a `Default` that stopped being
    /// all-`None` — a stamp on the **confirm path** would start writing NULL
    /// over a merchant's payer name, and nothing else in this repository
    /// would notice: the stamp's return value is a row count that would be
    /// exactly as correct as before.
    ///
    /// # What this test cannot see, and where that is proved instead
    ///
    /// `UpdateManySet::preview_sql` renders the predicate as the literal
    /// string `<filters> AND <update_policy>`
    /// (`cratestack-sqlx/src/query/write/update_many.rs:79-89`), so **no
    /// assertion here can say anything about the `id` filter or the
    /// `last_used_at <` filter**. The first version of this test asserted
    /// `sql.contains("last_used_at <")` and failed for that reason; a
    /// `contains("merchant_id")` would have *passed* against the `RETURNING`
    /// projection, which is worse. Both filters are proved by behaviour in
    /// `vpay-db/tests/repositories.rs`
    /// (`a_retention_stamp_never_moves_a_customers_clock_backwards`).
    #[tokio::test]
    async fn the_retention_stamp_moves_one_column_and_never_backwards() {
        let cs = lazy_cratestack();

        let sql = cs
            .customer()
            .update_many()
            .where_(
                crate::schema::cratestack_schema::customer::id()
                    .eq("cus_0123456789abcdefghjkmnpq".to_owned()),
            )
            .where_(
                crate::schema::cratestack_schema::customer::last_used_at()
                    .lt(super::to_chrono(time::OffsetDateTime::UNIX_EPOCH)),
            )
            .set(crate::schema::cratestack_schema::UpdateCustomerInput {
                last_used_at: Some(super::to_chrono(time::OffsetDateTime::UNIX_EPOCH)),
                ..crate::schema::cratestack_schema::UpdateCustomerInput::default()
            })
            .preview_sql();

        assert!(
            sql.starts_with("UPDATE customers SET last_used_at = $1"),
            "a retention stamp must assign `last_used_at` and nothing else: {sql}"
        );
        for column in ["name", "email", "phone", "merchant_id", "livemode"] {
            // `concat`, not `format!`, deliberately. `crate::sql_audit`
            // finds statement-building `format!`s by looking for the word
            // `sql` within forty characters *before* the macro, and every
            // line in this loop has `sql` in it — so a `format!` here is
            // read as a statement and the audit fails on `{column}`,
            // reporting a SQL-injection risk in an assertion that touches no
            // database. Measured twice: moving the `format!` out of the
            // `contains(..)` argument was not enough, because the previous
            // line's `{sql}` is still inside the lookback window.
            let assignment = [column, " = "].concat();
            assert!(
                !sql.contains(&assignment),
                "the retention stamp assigns `{column}`; a stamp on the confirm path would \
                 overwrite a merchant's payer data: {sql}"
            );
        }
        assert!(
            sql.contains("<filters> AND <update_policy>"),
            "the preview no longer elides the predicate, so this test's own doc about what \
             it cannot see is stale — and an assertion about the filters may now be \
             possible here: {sql}"
        );
    }

    /// `DELETE /v1/customers/{id}` really deletes: the statement is a
    /// `DELETE`, not a soft-delete `UPDATE`.
    ///
    /// `DeleteMany::preview_sql` branches on
    /// `descriptor.soft_delete_column` and renders
    /// `UPDATE customers SET <col> = NOW()` when the model carries
    /// `@@soft_delete` (`cratestack-sqlx/src/query/write/delete_many.rs:53-64`).
    /// So this assertion is a pin on the **absence** of that block attribute
    /// from `model Customer`, expressed as the thing that actually reaches
    /// Postgres.
    ///
    /// It matters more here than the phrasing suggests. Adding `@@soft_delete`
    /// is a one-line schema edit that changes no Rust, compiles, passes
    /// `check-schema`, and turns every erasure of a payer's personal data into
    /// a flag on a row that keeps it — while `DELETE /v1/customers/{id}` goes
    /// on answering `{deleted: true}` and `GET` goes on answering 404,
    /// because the policy clause hides the flagged row. A merchant would be
    /// told the data was erased, a payer would have been told the same, and
    /// the name, email and phone number would still be there.
    ///
    /// # What this test cannot see
    ///
    /// The `WHERE` is rendered as `<filters> AND <delete_policy>`, exactly as
    /// [`the_retention_stamp_moves_one_column_and_never_backwards`](self)
    /// records for updates, so **the tenant filter is not observable here**.
    /// A `contains("merchant_id")` would pass against the `RETURNING`
    /// projection whether or not the filter existed, which is a test that
    /// asserts nothing. It is proved by behaviour in
    /// `vpay-db/tests/repositories.rs`
    /// (`a_customers_erasure_is_scoped_to_its_merchant`).
    #[tokio::test]
    async fn a_customer_delete_is_a_delete_and_not_a_soft_delete() {
        let cs = lazy_cratestack();

        let sql = cs
            .customer()
            .delete_many()
            .where_(
                crate::schema::cratestack_schema::customer::id()
                    .eq("cus_0123456789abcdefghjkmnpq".to_owned()),
            )
            .where_(
                crate::schema::cratestack_schema::customer::merchant_id()
                    .eq("acme-cameroon-tenant".to_owned()),
            )
            .preview_sql();

        assert!(
            sql.starts_with("DELETE FROM customers WHERE "),
            "`model Customer` grew `@@soft_delete`. A customer is personal data and vpay \
             promises a hard delete on /v1 and in docs/flows/customers.md; a flagged row is \
             still the record of the person who asked to be forgotten. Statement: {sql}"
        );
        assert!(
            !sql.contains("SET "),
            "a delete that assigns anything is a soft delete wearing a DELETE's name: {sql}"
        );
    }

    /// Every action this module calls on `Customer` has an `@@allow` arm,
    /// asserted against the **compiled descriptor**, with no database.
    ///
    /// [`crate::disabled_clients`]' measurement is what this exists for and
    /// it applies here with more force, because *both* of this model's arms
    /// are silent at runtime: `update_many` and `delete_many` compile their
    /// policy into the statement's own `WHERE`
    /// (`push_action_policy_query` renders the literal `FALSE` for an empty
    /// slot), so a deleted arm raises nothing at all. It matches zero rows,
    /// returns `Ok`, and the two consequences are:
    ///
    /// * `update` — every customer's `last_used_at` freezes at creation and
    ///   the retention sweep deletes live customers twelve months later;
    /// * `delete` — `DELETE /v1/customers/{id}` answers `{deleted: true}`
    ///   while the row stays, telling a merchant personal data was erased
    ///   when it was not.
    ///
    /// Neither is visible to `cargo build`, to `cargo xtask clippy`, to
    /// `check-schema` or to any of the ten `verify` gates. This test is what
    /// makes them visible in milliseconds instead of in a container.
    ///
    /// It also asserts the *absence* of the three arms this model
    /// deliberately does not grant, which is the direction a wildcard would
    /// have hidden: `@@allow("all", …)` would grant `create` and `read`, and
    /// nothing in this crate calls either, so the model would be carrying a
    /// permission no test could measure.
    #[test]
    fn every_action_this_module_calls_has_an_allow_arm() {
        use crate::schema::cratestack_schema::models::CUSTOMER_MODEL as model;

        assert!(
            !model.update_allow_policies.is_empty(),
            "`@@allow(\"update\", auth().isSystem())` is missing from `model Customer`: \
             `touch_last_used` would match zero rows and return Ok(false) forever, every \
             customer's retention clock would freeze at creation, and `sweep_idle_customers` \
             would delete live customers twelve months later with nothing in any log \
             saying so"
        );
        assert!(
            !model.delete_allow_policies.is_empty(),
            "`@@allow(\"delete\", auth().isSystem())` is missing from `model Customer`: \
             `delete_many` compiles its policy into the WHERE, so `DELETE /v1/customers/{{id}}` \
             would answer `{{deleted: true}}` while the row stayed — vpay telling a merchant \
             personal data was erased when it was not"
        );

        assert!(
            model.create_allow_policies.is_empty()
                && model.read_allow_policies.is_empty()
                && model.detail_allow_policies.is_empty(),
            "`model Customer` grew a `create` or `read` arm. Nothing in this crate creates or \
             reads a customer through CrateStack — `create`, `get_for_merchant` and \
             `list_page` are hand-written because they carry `metadata` — so an arm here is a \
             permission nothing can measure. Grant it in the commit that moves the query"
        );

        for (slot, denies) in [
            ("read", model.read_deny_policies),
            ("detail", model.detail_deny_policies),
            ("create", model.create_deny_policies),
            ("update", model.update_deny_policies),
            ("delete", model.delete_deny_policies),
        ] {
            assert!(
                denies.is_empty(),
                "`model Customer` grew a `@@deny(\"{slot}\", …)`; it overrides every \
                 `@@allow` for that action and no call site in this crate expects one"
            );
        }
    }

    /// The erasure's branch names **every** referencing table, and correlates
    /// to the alias its caller uses.
    ///
    /// One constant rather than a copy per call site, and since migration
    /// `0041` there is only one call site — `super::erase_in_tx`, which reads
    /// it to choose between hard-deleting a customer and anonymising one.
    /// What a missing table costs changed with that: it used to be a wasted
    /// `evt_…` per hour, and it is now a **failed erasure**. The branch would
    /// choose the hard delete, the `NO ACTION` foreign key would raise
    /// `23503`, and the whole transaction — event and redactions included —
    /// would roll back, leaving the payer un-erased and the merchant told
    /// nothing.
    ///
    /// **This is the assertion that caught the invoice omission.** It said
    /// "two referencing tables today. A third — invoices, when they exist —
    /// belongs here" until 2026-09-07, and migration `0036` is when that
    /// stopped being a forecast. The set is closed at three now, and the
    /// count is what a fourth referencing table has to walk past.
    #[test]
    fn the_sweep_guard_names_every_table_that_can_reference_a_customer() {
        assert!(UNREFERENCED.contains("FROM payment_intents WHERE customer_id = customers.id"));
        assert!(UNREFERENCED.contains("FROM checkout_sessions WHERE customer_id = customers.id"));
        assert!(UNREFERENCED.contains("FROM invoices WHERE customer_id = customers.id"));
        assert_eq!(
            UNREFERENCED.matches("NOT EXISTS").count(),
            3,
            "three referencing tables since migration 0036. A fourth belongs here and in that \
             migration's foreign keys, in the same change: {UNREFERENCED}"
        );
    }

    /// The redaction rewrites every identifier key of a stored `customer.*`
    /// body and **no other key**.
    ///
    /// A statement-text assertion and not a behaviour one, deliberately: the
    /// behaviour is proved against a real Postgres by
    /// `an_erasure_leaves_no_payer_identifier_in_any_column_of_any_table`,
    /// and what *this* pins is the pair of properties that test cannot
    /// distinguish. A rewrite that also flattened `metadata` would still
    /// leave no payer identifier anywhere and would have destroyed a
    /// merchant's own records to get there; a rewrite that dropped `id` would
    /// leave an event nothing can be correlated to. Both are silent.
    #[test]
    fn the_event_redaction_names_the_identifiers_and_spares_the_merchants_data() {
        for identifier in ["'name'", "'email'", "'phone'", "'address'"] {
            assert!(
                super::REDACT_CUSTOMER_KEY.contains(identifier),
                "{identifier} is a payer identifier on the customer object and is not \
                 rewritten by the stored-event redaction: {}",
                super::REDACT_CUSTOMER_KEY
            );
        }
        for merchants_own in ["metadata", "created", "livemode", "object"] {
            assert!(
                !super::REDACT_CUSTOMER_KEY.contains(merchants_own),
                "`{merchants_own}` is the merchant's own data or the record's own shape, and \
                 rewriting it would destroy a merchant's records to keep a promise made to \
                 somebody else: {}",
                super::REDACT_CUSTOMER_KEY
            );
        }
        assert!(
            super::REDACT_CUSTOMER_KEY.contains("ELSE field.value END"),
            "without the ELSE arm every key not named above is dropped from the stored body \
             — `id` included: {}",
            super::REDACT_CUSTOMER_KEY
        );
    }

    /// The redacted address a stored `customer.*` body is rewritten to is the
    /// shape the wire renders — eight keys, the marker in six, `null` in two.
    ///
    /// # Why a key-set assertion and not only a value one
    ///
    /// `an_erasure_leaves_no_payer_identifier_in_any_column_of_any_table`
    /// proves nothing of the payer survives, and it would go on passing if
    /// this rewrite reduced `address` to `{}` or dropped it to `null`: an
    /// absent key holds no identifier either. What that would break is a
    /// merchant's handler on a REDELIVERY — the one place a stored body is
    /// read back — meeting an address of a shape the API never answers with.
    /// This is the assertion that says the two agree.
    ///
    /// # The per-type rule, which is the part that is easy to make uniform
    ///
    /// Six components carry the marker and the two coordinate keys carry
    /// JSON `null`. Making all eight uniform is the tempting edit and it is
    /// wrong in both directions: a marker in the coordinate is a string in a
    /// field both SDKs decode as an integer (a decode failure, not a
    /// redaction), and `null` in the six would publish which components this
    /// payer filled in, which migration `0041`'s own argument says is
    /// information about them.
    #[test]
    fn the_redacted_address_body_is_the_shape_the_wire_renders() {
        let address = super::redacted_address_json();
        let object = address.as_object().expect("the address is a JSON object");

        assert_eq!(
            object.len(),
            8,
            "the redacted address must have the same keys the wire object does — six formal \
             components and the coordinate — or a redelivered body is a shape the API never \
             answers with: {address}"
        );

        for marked in ["line1", "line2", "city", "state", "postal_code", "country"] {
            assert_eq!(
                object.get(marked).and_then(serde_json::Value::as_str),
                Some(super::REDACTED),
                "`{marked}` must carry the marker, including for a payer who never filled it \
                 in: which components a record had is itself information about the person"
            );
        }

        for nulled in ["latitude_microdeg", "longitude_microdeg"] {
            assert_eq!(
                object.get(nulled),
                Some(&serde_json::Value::Null),
                "`{nulled}` must be JSON null and NOT the marker: it is an integer on the \
                 wire, so a string there fails a merchant's decode rather than reading as \
                 redacted — and there is no integer that is not a possible place"
            );
        }
    }

    /// [`super::CustomerRow::redacted`] — the projection the
    /// `customer.deleted` body is built from — marks the six formal
    /// components and **drops** the coordinate.
    ///
    /// The row projection and the stored-body rewrite above are two different
    /// pieces of code that must agree, because one describes the hard-delete
    /// branch (where no row survives to re-read) and the other rewrites what
    /// earlier events said. They are asserted against each other here, in
    /// milliseconds, rather than only by the container case that erases a
    /// customer and scans every column.
    ///
    /// The mutation: make `CustomerAddress::redacted` uniform by dropping the
    /// two `None`s, and the payer's real point stays on the object vpay signs
    /// and stores in `events` for ever — while every text-literal scan goes
    /// on passing, because a coordinate is not a literal anybody wrote.
    #[test]
    fn an_erasure_projects_the_coordinate_to_absent_and_the_rest_to_the_marker() {
        let row = super::CustomerRow {
            id: "cus_0123456789abcdefghjkmnpq".to_owned(),
            seq: 1,
            merchant_id: "acme-cameroon-tenant".to_owned(),
            livemode: false,
            name: Some("Ada Ngo".to_owned()),
            email: None,
            phone: Some("237600000200".to_owned()),
            address: super::CustomerAddress {
                line1: Some("12 Rue Njo-Njo".to_owned()),
                latitude_microdeg: Some(4_061_000),
                longitude_microdeg: Some(9_786_000),
                ..super::CustomerAddress::default()
            },
            metadata: serde_json::json!({ "order_id": "1234" }),
            last_used_at: time::OffsetDateTime::UNIX_EPOCH,
            anonymized_at: None,
            created_at: time::OffsetDateTime::UNIX_EPOCH,
            updated_at: time::OffsetDateTime::UNIX_EPOCH,
        };

        let erased = row.redacted(time::OffsetDateTime::UNIX_EPOCH);

        assert_eq!(
            erased.address.latitude_microdeg, None,
            "the payer's position must not survive into the body vpay signs and stores for \
             ever: it cannot carry the marker, so the erasure is the absence"
        );
        assert_eq!(erased.address.longitude_microdeg, None);
        assert_eq!(erased.address.line1.as_deref(), Some(super::REDACTED));
        assert_eq!(
            erased.address.city.as_deref(),
            Some(super::REDACTED),
            "a component this payer never filled in is marked too"
        );
        assert!(
            !erased.address.is_empty(),
            "an erased address is still an address — rendering `address: null` here would \
             make an erased customer and one that never had an address indistinguishable"
        );
        assert_eq!(
            erased.metadata,
            serde_json::json!({ "order_id": "1234" }),
            "`metadata` is the merchant's own data and is not the payer's to erase"
        );

        // The projection and the stored-body rewrite describe the same
        // address. Compared through the wire's own key names, which is the
        // only vocabulary the two have in common.
        let body = super::redacted_address_json();
        assert_eq!(
            body.get("latitude_microdeg"),
            Some(&serde_json::Value::Null),
            "the rewrite of an earlier `customer.created` body and the projection of the \
             row must agree about the coordinate, or an erasure leaves two different \
             accounts of the same address"
        );
        assert_eq!(
            body.get("line1").and_then(serde_json::Value::as_str),
            erased.address.line1.as_deref()
        );
    }

    /// The marker is what migration `0041`'s CHECK spells, character for
    /// character.
    ///
    /// The two are a pair: the migration refuses an `anonymized_at` row whose
    /// identifiers are anything but this literal, so changing it here alone
    /// turns every erasure into a `23514` — at runtime, on the one path that
    /// must not fail. This reads the migration off disk rather than restating
    /// it, so the failure arrives at `cargo nextest` instead.
    #[test]
    fn the_redaction_marker_is_the_one_the_migration_enforces() {
        let migration =
            include_str!("../../../migrations/0041_customers-address-and-anonymisation.sql");
        // `concat`, not `format!`, and for `the_retention_stamp_moves_one_column_and_never_backwards`'s
        // reason one line up rather than one line back: `crate::sql_audit`
        // reads a `format!` as statement-building when the word `sql` appears
        // in the forty characters before it, and the migration's own
        // *filename* ends in `.sql`. The audit then reports a positional
        // capture in a test that touches no database.
        let quoted = ["'", super::REDACTED, "'"].concat();
        assert!(
            migration.contains(&quoted),
            "`vpay_db::customers::REDACTED` is {quoted}, which \
             anonymized_customers_carry_the_marker does not name. Every erasure would be a \
             23514 — a CHECK violation on the one write a payer was promised"
        );
        assert_eq!(
            migration.matches(&quoted).count(),
            // Nine, once per identifier column of
            // `anonymized_customers_carry_the_marker` — the migration's prose
            // spells the marker without quotes, so this counts the CHECK and
            // only the CHECK. The count rather than a `contains` so that a
            // column *dropped* from it fails here rather than quietly
            // stopping being checked.
            9,
            "the marker CHECK must name all nine identifier columns"
        );
    }

    /// [`super::to_chrono`]'s `unwrap_or` is unreachable, proved at both
    /// extremes of its domain rather than argued in a comment.
    ///
    /// This is the assertion that lets the fallback exist at all under
    /// ADR-0007's denial of `expect`. If a future `time` gained the
    /// `large-dates` feature — which widens `OffsetDateTime` to ±999,999
    /// years, past chrono's ±262,000 — the first two assertions go red and
    /// the conversion has to become fallible rather than silently start
    /// clamping a retention clock.
    #[test]
    fn the_chrono_conversion_is_total_over_every_instant_time_can_hold() {
        // `time::Date`'s own bounds, which are `OffsetDateTime`'s: years
        // -9999..=9999 without the `large-dates` feature. Built rather than
        // read off a constant because `OffsetDateTime` publishes none.
        let extreme = |year, month, day, time| {
            time::Date::from_calendar_date(year, month, day)
                .expect("a year inside time::Date's own range")
                .with_time(time)
                .assume_utc()
        };
        for (label, instant) in [
            (
                "MIN",
                extreme(-9999, time::Month::January, 1, time::Time::MIDNIGHT),
            ),
            (
                "MAX",
                extreme(9999, time::Month::December, 31, time::Time::MIDNIGHT),
            ),
            ("epoch", time::OffsetDateTime::UNIX_EPOCH),
        ] {
            assert!(
                chrono::DateTime::<chrono::Utc>::from_timestamp(
                    instant.unix_timestamp(),
                    instant.nanosecond()
                )
                .is_some(),
                "`to_chrono`'s unreachable fallback became reachable at {label}: every \
                 retention stamp would clamp to MAX_UTC and no customer would ever be swept"
            );
        }

        // And the ordinary case is exact, not merely representable: the
        // filter and the assignment are compared against a stored
        // TIMESTAMPTZ, so a conversion that lost the sub-second component
        // would make a stamp and its own read-back disagree.
        let at = time::OffsetDateTime::from_unix_timestamp(1_757_000_000)
            .expect("a fixed, in-range instant")
            .replace_nanosecond(123_456_789)
            .expect("an in-range nanosecond");
        let converted = to_chrono(at);
        assert_eq!(converted.timestamp(), at.unix_timestamp());
        assert_eq!(converted.timestamp_subsec_nanos(), at.nanosecond());
    }

    /// An empty patch is the one a bodiless `POST /v1/customers/{id}`
    /// produces, and the API answers it with the object unchanged rather
    /// than with a write.
    #[test]
    fn a_patch_that_mentions_nothing_is_empty_and_one_that_clears_is_not() {
        assert!(CustomerPatch::default().is_empty());

        // The three-state distinction, in the direction that is easy to lose:
        // `Some(None)` is "clear this", which is a change.
        assert!(
            !CustomerPatch {
                phone: Some(None),
                ..CustomerPatch::default()
            }
            .is_empty(),
            "clearing a payer's phone number is a change; collapsing it into `is_empty` \
             would make `phone=` a silent no-op and leave personal data a merchant asked to \
             be removed"
        );
        assert!(
            !CustomerPatch {
                metadata: Some(serde_json::json!({})),
                ..CustomerPatch::default()
            }
            .is_empty()
        );
    }

    /// The payer this module's `Debug` cases are about: Ada, in Douala.
    const NAME: &str = "Ada Ngo Bikai";
    /// See [`NAME`].
    const EMAIL: &str = "ada@example.cm";
    /// See [`NAME`]. Canonical, as the column stores it.
    const PHONE: &str = "237600000200";
    /// See [`NAME`].
    const LINE1: &str = "Rue Njo-Njo, Bonapriso";
    /// See [`NAME`].
    const CITY: &str = "Douala";
    /// 4.061°N in microdegrees — the point every coordinate case in this
    /// repository uses.
    const LATITUDE: i64 = 4_061_000;
    /// 9.786°E in microdegrees. See [`LATITUDE`].
    const LONGITUDE: i64 = 9_786_000;

    /// Four components: a street, a city, a country and **the pair**, which
    /// is one.
    fn fixture_address() -> CustomerAddress {
        CustomerAddress {
            line1: Some(LINE1.to_owned()),
            line2: None,
            city: Some(CITY.to_owned()),
            state: None,
            postal_code: None,
            country: Some("CM".to_owned()),
            latitude_microdeg: Some(LATITUDE),
            longitude_microdeg: Some(LONGITUDE),
        }
    }

    /// Every personal literal the fixture carries, as it would appear inside
    /// a formatted string — the coordinate included, as its digits.
    fn payer_literals() -> Vec<String> {
        vec![
            NAME.to_owned(),
            EMAIL.to_owned(),
            PHONE.to_owned(),
            LINE1.to_owned(),
            CITY.to_owned(),
            LATITUDE.to_string(),
            LONGITUDE.to_string(),
        ]
    }

    /// **No type in this module prints a payer's identifiers, street or GPS
    /// point** — on the way out, and since 2026-09-12 on the way in.
    ///
    /// [`CustomerRow`] has had a hand-written `Debug` since 2026-09-10 and
    /// nothing asserted its output. [`CustomerAddress`], [`NewCustomer`] and
    /// [`CustomerPatch`] **derived** one until 2026-09-12 and printed the
    /// payer's name, email, phone, street and coordinate in full. The write
    /// path is where that costs the most: `insert_in_tx` and `update_in_tx`
    /// hold these values in the frame that runs the statement, so every CHECK
    /// violation, pool timeout and serialisation failure around them is an
    /// `anyhow` chain or a `tracing` event able to carry the inputs.
    ///
    /// The coordinate is the field this test exists for. The other literals
    /// are how a payer is named and reached; the pair is where they are, and
    /// a log line holding it keeps it for the life of the log retention —
    /// outside `customers`, outside the erasure, and outside everything
    /// `an_erasure_leaves_no_payer_identifier_in_any_column_of_any_table`
    /// scans.
    ///
    /// **Both directions of the regression are covered, by two mechanisms.**
    /// Restoring `#[derive(Debug)]` on any of the four is `E0119`, a `cargo
    /// check` failure rather than a test to keep green. Weakening an impl to
    /// print a value is what this fails on — and the assertions are negative
    /// *and* positive, because a `Debug` that printed nothing at all would
    /// pass every substring search and tell an operator nothing.
    #[test]
    fn no_customer_type_ever_prints_a_payers_identifiers_street_or_gps_point() {
        let at = time::OffsetDateTime::UNIX_EPOCH;
        let metadata = serde_json::json!({ "shelf": "row-4" });

        let row = CustomerRow {
            id: "cus_fixture".to_owned(),
            seq: 1,
            merchant_id: "mer_fixture".to_owned(),
            livemode: false,
            name: Some(NAME.to_owned()),
            email: Some(EMAIL.to_owned()),
            phone: Some(PHONE.to_owned()),
            address: fixture_address(),
            metadata: metadata.clone(),
            last_used_at: at,
            anonymized_at: None,
            created_at: at,
            updated_at: at,
        };
        let new = NewCustomer {
            id: "cus_fixture".to_owned(),
            merchant_id: "mer_fixture".to_owned(),
            livemode: false,
            name: Some(NAME.to_owned()),
            email: Some(EMAIL.to_owned()),
            phone: Some(PHONE.to_owned()),
            address: fixture_address(),
            metadata: metadata.clone(),
            created_at: at,
        };
        // All three states of the patch at once, which is what makes the
        // positive assertions at the end possible: `name` set, `email`
        // cleared, `phone` not mentioned.
        let patch = CustomerPatch {
            name: Some(Some(NAME.to_owned())),
            email: Some(None),
            phone: None,
            address: Some(fixture_address()),
            metadata: Some(metadata),
        };

        let address_debug = format!("{:?}", fixture_address());
        let row_debug = format!("{row:?}");
        let new_debug = format!("{new:?}");
        let patch_debug = format!("{patch:?}");

        for (label, formatted) in [
            ("CustomerAddress", &address_debug),
            ("CustomerRow", &row_debug),
            ("NewCustomer", &new_debug),
            ("CustomerPatch", &patch_debug),
        ] {
            for literal in payer_literals() {
                assert!(
                    !formatted.contains(&literal),
                    "`{label}`'s Debug wrote one of the payer's own values into a log \
                     line: `{literal}` is in {formatted}"
                );
            }

            // An address is present and has four components — a street, a
            // city, a country and the pair, which counts as ONE. Without
            // this, an impl printing nothing would pass every assertion
            // above, and so would one reporting the coordinate as two
            // components and quietly telling an operator this payer supplied
            // five pieces of an address.
            assert!(
                formatted.contains("{4 component(s) redacted}"),
                "`{label}` has to say an address is present and how much of one, without \
                 saying what it is: {formatted}"
            );
        }

        // The three identifiers stay *distinguishable*, which is the whole
        // reason these impls print a count rather than nothing: the question
        // an operator brings to `at_least_one_identifier` or a `*_length`
        // CHECK is which of the three is present and whether one is over its
        // bound, and no personal data answers it.
        for (label, formatted) in [("CustomerRow", &row_debug), ("NewCustomer", &new_debug)] {
            assert!(
                formatted.contains(&format!("[{} chars redacted]", PHONE.chars().count())),
                "`{label}` must still answer `which identifiers does this customer have, \
                 and is one of them over its bound?`: {formatted}"
            );
        }

        // And a patch keeps its three states, which are the operator's whole
        // question on an update. `cleared` is the one that is easy to lose:
        // it is `Some(None)`, and a `Debug` that collapsed it into `absent`
        // would say a request left a payer's email alone when it asked for
        // it to be removed.
        assert!(
            patch_debug.contains("email: cleared"),
            "a patch's three states need no value to be told apart: {patch_debug}"
        );
        assert!(patch_debug.contains("phone: absent"), "{patch_debug}");
        assert!(
            patch_debug.contains(&format!("[{} chars redacted]", NAME.chars().count())),
            "{patch_debug}"
        );
    }
}

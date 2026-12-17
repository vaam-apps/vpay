//! The slices of vpay's browser-surface answers the sheet reads. Lenient on
//! purpose: a key the server adds must not break a payment, and a key this
//! core does not need is not declared.

use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct LastPaymentError {
    pub code: String,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct NextAction {
    #[serde(rename = "type", default)]
    pub kind: String,
    /// Set when `kind` is `redirect_to_url`: the rail's page and where it ends.
    #[serde(default)]
    pub redirect_to_url: Option<RedirectToUrl>,
}

#[derive(Clone, Deserialize)]
pub struct RedirectToUrl {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub return_url: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Intent {
    pub id: String,
    #[serde(default)]
    pub amount: i64,
    #[serde(default)]
    pub currency: String,
    pub status: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub next_action: Option<NextAction>,
    #[serde(default)]
    pub last_payment_error: Option<LastPaymentError>,
    #[serde(default)]
    pub client_secret: Option<String>,
}

impl std::fmt::Debug for Intent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Intent")
            .field("id", &self.id)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct DisplayName {
    #[serde(default)]
    pub en: Option<String>,
    #[serde(default)]
    pub fr: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Field {
    #[serde(rename = "type", default)]
    pub kind: String,
    /// The key under `payment_method_data[<rail>]` this value is sent as.
    #[serde(default)]
    pub name: String,
    /// The i18n key of the field's label, e.g. `msisdn.label`.
    #[serde(default)]
    pub label_key: Option<String>,
    #[serde(default = "yes")]
    pub required: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize)]
pub struct Rail {
    pub code: String,
    #[serde(default)]
    pub flow: String,
    #[serde(default)]
    pub display_name: Option<DisplayName>,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// An absolute https URL of the method's PNG icon, served by vpay.
    #[serde(default)]
    pub icon_url: Option<String>,
    /// ISO region codes of the countries the rail takes, when the session
    /// says. Absent, the sheet offers every country it knows (`phone.rs`).
    #[serde(default)]
    pub countries: Vec<String>,
    /// The operator's USSD fallback for a payer who gets no prompt (for
    /// example a code to dial), only when vpay sends one. The sheet never
    /// invents one: no field, no "No prompt?" row.
    #[serde(default)]
    pub ussd: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Merchant {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, Deserialize)]
pub struct Session {
    pub id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub livemode: bool,
    pub payment_intent: Intent,
    #[serde(default)]
    pub merchant: Option<Merchant>,
    #[serde(default)]
    pub rails: Option<Vec<Rail>>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// `{ "error": { "code", "message" } }`.
#[derive(Deserialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

#[derive(Deserialize)]
pub struct ErrorBody {
    #[serde(default)]
    pub code: Option<String>,
}

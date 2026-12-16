//! The three calls the sheet makes, all on vpay's unauthenticated browser
//! surface: a publishable key plus a client secret, never a merchant
//! credential. See `backends/crates/vpay-api/src/browser/`.
//!
//! - `GET  /v1/browser/checkout/sessions/{cs}?key&client_secret`
//! - `GET  /v1/browser/payment_intents/{pi}?key&client_secret`
//! - `POST /v1/browser/payment_intents/{pi}/confirm` (form)

use crate::model::{ErrorEnvelope, Intent, Session};
use crate::transport::{HttpResponse, MAX_BODY_BYTES, Transport};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// No response at all.
    Network,
    /// The uniform 404 of the browser surface: unknown key, wrong secret, unknown id.
    NotFound,
    /// `409 charge_declined`: the rail refused the confirm itself. An answer,
    /// not a failure to get one; the intent carries the reason.
    Declined,
    /// Any other refusal (`code` is the server's own closed code, if it sent one).
    Rejected(Option<String>),
    /// A 2xx the core could not read.
    Unexpected,
}

pub(crate) fn encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The part of a client secret before `_secret_`: the object's own id.
pub fn secret_id(secret: &str) -> Option<&str> {
    let at = secret.find("_secret_")?;
    (at > 0 && secret.len() > at + "_secret_".len()).then(|| &secret[..at])
}

pub struct Api<'a, T: Transport> {
    pub transport: &'a T,
    pub base_url: &'a str,
    pub key: &'a str,
}

impl<T: Transport> Api<'_, T> {
    fn classify(response: HttpResponse) -> Result<Vec<u8>, ApiError> {
        if (200..300).contains(&response.status) {
            return Ok(response.body);
        }
        if response.status == 404 {
            return Err(ApiError::NotFound);
        }
        let code = serde_json::from_slice::<ErrorEnvelope>(&response.body)
            .ok()
            .and_then(|e| e.error.code);
        if response.status == 409 && code.as_deref() == Some("charge_declined") {
            return Err(ApiError::Declined);
        }
        Err(ApiError::Rejected(code))
    }

    pub async fn read_session(&self, session_secret: &str) -> Result<Session, ApiError> {
        let id = secret_id(session_secret).ok_or(ApiError::NotFound)?;
        let url = format!(
            "{}/v1/browser/checkout/sessions/{}?key={}&client_secret={}",
            self.base_url,
            encode(id),
            encode(self.key),
            encode(session_secret)
        );
        let body = Self::classify(
            self.transport
                .get(&url, MAX_BODY_BYTES)
                .await
                .map_err(|_| ApiError::Network)?,
        )?;
        let session: Session = serde_json::from_slice(&body).map_err(|_| ApiError::Unexpected)?;
        Ok(session)
    }

    pub async fn read_intent(&self, intent_secret: &str) -> Result<Intent, ApiError> {
        let id = secret_id(intent_secret).ok_or(ApiError::NotFound)?;
        let url = format!(
            "{}/v1/browser/payment_intents/{}?key={}&client_secret={}",
            self.base_url,
            encode(id),
            encode(self.key),
            encode(intent_secret)
        );
        let body = Self::classify(
            self.transport
                .get(&url, MAX_BODY_BYTES)
                .await
                .map_err(|_| ApiError::Network)?,
        )?;
        serde_json::from_slice(&body).map_err(|_| ApiError::Unexpected)
    }

    /// Confirms the intent with any rail: each `(name, value)` is sent as
    /// `payment_method_data[<rail>][<name>]`. `confirm` is the phone-only shorthand.
    pub async fn confirm_fields(
        &self,
        intent_secret: &str,
        rail: &str,
        fields: &[(String, String)],
    ) -> Result<Intent, ApiError> {
        let id = secret_id(intent_secret).ok_or(ApiError::NotFound)?;
        let url = format!(
            "{}/v1/browser/payment_intents/{}/confirm",
            self.base_url,
            encode(id)
        );
        // Literal brackets, encoded segments: vpay's form decoder reads a bare
        // `[` as nesting and a `%5B` as part of a name.
        let rail = encode(rail);
        let mut body = format!(
            "key={}&client_secret={}&payment_method_data[type]={rail}",
            encode(self.key),
            encode(intent_secret),
        );
        for (name, value) in fields {
            body.push_str(&format!(
                "&payment_method_data[{rail}][{}]={}",
                encode(name),
                encode(value)
            ));
        }
        let body = Self::classify(
            self.transport
                .post_form(&url, body)
                .await
                .map_err(|_| ApiError::Network)?,
        )?;
        serde_json::from_slice(&body).map_err(|_| ApiError::Unexpected)
    }

    /// Confirms the intent with a mobile-money rail. `msisdn` is the canonical
    /// `2376XXXXXXXX`; `rail` is the rail code the session offered.
    pub async fn confirm(
        &self,
        intent_secret: &str,
        rail: &str,
        msisdn: &str,
    ) -> Result<Intent, ApiError> {
        let id = secret_id(intent_secret).ok_or(ApiError::NotFound)?;
        let url = format!(
            "{}/v1/browser/payment_intents/{}/confirm",
            self.base_url,
            encode(id)
        );
        // The structural brackets go out literal: vpay's form decoder reads a
        // bare `[` as nesting and a `%5B` as part of a name, so a fully encoded
        // key reaches it as one flat parameter and the confirm is a 400
        // "needs `payment_method_data[type]`". Only the segments are encoded.
        let rail = encode(rail);
        let body = format!(
            "key={}&client_secret={}&payment_method_data[type]={rail}&payment_method_data[{rail}][msisdn]={}",
            encode(self.key),
            encode(intent_secret),
            encode(msisdn)
        );
        let body = Self::classify(
            self.transport
                .post_form(&url, body)
                .await
                .map_err(|_| ApiError::Network)?,
        )?;
        serde_json::from_slice(&body).map_err(|_| ApiError::Unexpected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_keeps_unreserved_and_escapes_the_rest() {
        assert_eq!(encode("pi_1_secret_a-b.c~"), "pi_1_secret_a-b.c~");
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }

    #[test]
    fn secret_id_is_the_prefix_before_the_marker() {
        assert_eq!(secret_id("cs_abc_secret_xyz"), Some("cs_abc"));
        assert_eq!(secret_id("cs_abc"), None);
        assert_eq!(secret_id("_secret_x"), None);
        assert_eq!(secret_id("cs_abc_secret_"), None);
    }
}

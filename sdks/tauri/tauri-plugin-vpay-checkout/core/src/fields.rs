//! One form field per page: what each kind of field accepts, how its value is
//! made canonical for the confirm call, and how it is masked for the review
//! page. Every rule lives here, in Rust; a host draws the keyboard its `kind`
//! names and nothing more.
//!
//! The session's own `fields` are the source: today vpay's adapters declare
//! `phone` only. The other kinds are what a card rail will ask for, so the
//! sheet can render it without a new release.

use crate::msisdn;

/// The kinds of field a page can ask for. The wire name is `as_wire`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Phone,
    Text,
    Email,
    CardNumber,
    Expiry,
    Cvc,
}

/// Why a value was refused. The flow turns it into the field's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Required,
    Format,
}

impl FieldKind {
    /// Reads the session's `type`. A kind this core does not know is plain
    /// text: the payer can still type it, and the server has the last word.
    pub fn parse(wire: &str) -> Self {
        match wire {
            "phone" => Self::Phone,
            "email" => Self::Email,
            "card_number" | "card" => Self::CardNumber,
            "expiry" | "card_expiry" => Self::Expiry,
            "cvc" | "cvv" => Self::Cvc,
            _ => Self::Text,
        }
    }

    /// The name a host switches its keyboard on.
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Text => "text",
            Self::Email => "email",
            Self::CardNumber => "card_number",
            Self::Expiry => "expiry",
            Self::Cvc => "cvc",
        }
    }

    /// The i18n key of the format error.
    pub fn invalid_key(self) -> &'static str {
        match self {
            Self::Phone => "msisdn.invalid",
            Self::Text => "field.required",
            Self::Email => "email.invalid",
            Self::CardNumber => "card_number.invalid",
            Self::Expiry => "expiry.invalid",
            Self::Cvc => "cvc.invalid",
        }
    }

    /// Whether the value must never be written to the device, shown after the
    /// payment or kept in a view longer than its page.
    pub fn is_secret(self) -> bool {
        matches!(self, Self::CardNumber | Self::Expiry | Self::Cvc)
    }
}

fn digits(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_digit).collect()
}

fn luhn(number: &str) -> bool {
    let mut sum = 0;
    for (i, c) in number.chars().rev().enumerate() {
        let Some(mut d) = c.to_digit(10) else {
            return false;
        };
        if i % 2 == 1 {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
    }
    sum % 10 == 0
}

/// `(year, month)` of a unix time, proleptic Gregorian, UTC.
pub fn year_month(unix: i64) -> (i64, i64) {
    let z = unix.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month)
}

/// The canonical value to send, or why the payer's text is refused. Never
/// echoes the input. `now` is the unix time, for the expiry check.
pub fn validate(kind: FieldKind, raw: &str, required: bool, now: i64) -> Result<String, Invalid> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return if required {
            Err(Invalid::Required)
        } else {
            Ok(String::new())
        };
    }
    match kind {
        FieldKind::Phone => msisdn::normalize(trimmed).ok_or(Invalid::Format),
        FieldKind::Text => Ok(trimmed.to_owned()),
        FieldKind::Email => {
            let ok = trimmed.len() <= 254
                && !trimmed.contains(char::is_whitespace)
                && trimmed.split_once('@').is_some_and(|(local, host)| {
                    !local.is_empty()
                        && !host.contains('@')
                        && host.contains('.')
                        && !host.starts_with('.')
                        && !host.ends_with('.')
                });
            if ok {
                Ok(trimmed.to_owned())
            } else {
                Err(Invalid::Format)
            }
        }
        FieldKind::CardNumber => {
            let only_separators = trimmed
                .chars()
                .all(|c| c.is_ascii_digit() || c == ' ' || c == '-');
            let n = digits(trimmed);
            if only_separators && (12..=19).contains(&n.len()) && luhn(&n) {
                Ok(n)
            } else {
                Err(Invalid::Format)
            }
        }
        FieldKind::Expiry => {
            let only_shape = trimmed
                .chars()
                .all(|c| c.is_ascii_digit() || c == '/' || c == ' ' || c == '-');
            let n = digits(trimmed);
            let (month, year) = match n.len() {
                4 => (&n[..2], &n[2..]),
                6 => (&n[..2], &n[4..]),
                _ => return Err(Invalid::Format),
            };
            let (Ok(month), Ok(yy)) = (month.parse::<i64>(), year.parse::<i64>()) else {
                return Err(Invalid::Format);
            };
            let (now_year, now_month) = year_month(now);
            let full = 2000 + yy;
            let expired = (full, month) < (now_year, now_month);
            if only_shape && (1..=12).contains(&month) && !expired && full <= now_year + 20 {
                Ok(format!("{month:02}/{yy:02}"))
            } else {
                Err(Invalid::Format)
            }
        }
        FieldKind::Cvc => {
            let n = digits(trimmed);
            if trimmed.chars().all(|c| c.is_ascii_digit()) && (3..=4).contains(&n.len()) {
                Ok(n)
            } else {
                Err(Invalid::Format)
            }
        }
    }
}

/// How the canonical value reads on the review page. A phone keeps its first
/// and last digits; a card keeps its last four; a card's expiry and security
/// code are hidden.
pub fn mask(kind: FieldKind, canonical: &str) -> String {
    match kind {
        FieldKind::Phone => {
            let shown = msisdn::display(canonical);
            let parts: Vec<&str> = shown.split(' ').collect();
            if parts.len() < 4 {
                return shown;
            }
            let last = parts.len() - 1;
            parts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    if i <= 2 || i == last {
                        (*p).to_owned()
                    } else {
                        "••".to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
        FieldKind::CardNumber => {
            let n = digits(canonical);
            let tail = &n[n.len().saturating_sub(4)..];
            format!("•••• {tail}")
        }
        FieldKind::Expiry | FieldKind::Cvc => "•••".to_owned(),
        FieldKind::Text | FieldKind::Email => canonical.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-16T00:00:00Z.
    const NOW: i64 = 1_797_379_200;

    #[test]
    fn year_and_month_come_from_the_unix_time() {
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(NOW), (2026, 12));
        assert_eq!(year_month(1_709_251_199), (2024, 2));
    }

    #[test]
    fn a_phone_is_the_canonical_cameroon_number() {
        assert_eq!(
            validate(FieldKind::Phone, "6 71 23 45 67", true, NOW).as_deref(),
            Ok("237671234567")
        );
        assert_eq!(
            validate(FieldKind::Phone, "571234567", true, NOW),
            Err(Invalid::Format)
        );
        assert_eq!(
            validate(FieldKind::Phone, "  ", true, NOW),
            Err(Invalid::Required)
        );
    }

    #[test]
    fn an_optional_field_may_stay_empty() {
        assert_eq!(validate(FieldKind::Text, "", false, NOW).as_deref(), Ok(""));
        assert_eq!(
            validate(FieldKind::Text, "", true, NOW),
            Err(Invalid::Required)
        );
    }

    #[test]
    fn a_card_number_needs_the_right_length_and_the_luhn_check() {
        assert_eq!(
            validate(FieldKind::CardNumber, "4242 4242-4242 4242", true, NOW).as_deref(),
            Ok("4242424242424242")
        );
        for bad in [
            "4242 4242 4242 4241",
            "1234",
            "4242x4242x4242x4242",
            "42424242424242424242",
        ] {
            assert_eq!(
                validate(FieldKind::CardNumber, bad, true, NOW),
                Err(Invalid::Format),
                "{bad}"
            );
        }
    }

    #[test]
    fn an_expiry_is_a_real_month_that_is_not_past() {
        assert_eq!(
            validate(FieldKind::Expiry, "12/26", true, NOW).as_deref(),
            Ok("12/26")
        );
        assert_eq!(
            validate(FieldKind::Expiry, "0829", true, NOW).as_deref(),
            Ok("08/29")
        );
        assert_eq!(
            validate(FieldKind::Expiry, "08/2029", true, NOW).as_deref(),
            Ok("08/29")
        );
        for bad in ["11/26", "13/30", "00/30", "1/3", "08/99", "ab/cd"] {
            assert_eq!(
                validate(FieldKind::Expiry, bad, true, NOW),
                Err(Invalid::Format),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_security_code_is_three_or_four_digits() {
        assert_eq!(
            validate(FieldKind::Cvc, "123", true, NOW).as_deref(),
            Ok("123")
        );
        assert_eq!(
            validate(FieldKind::Cvc, "1234", true, NOW).as_deref(),
            Ok("1234")
        );
        for bad in ["12", "12345", "12a", "1 2 3"] {
            assert_eq!(
                validate(FieldKind::Cvc, bad, true, NOW),
                Err(Invalid::Format),
                "{bad}"
            );
        }
    }

    #[test]
    fn an_email_has_a_local_part_and_a_dotted_host() {
        assert!(validate(FieldKind::Email, "a@b.cm", true, NOW).is_ok());
        for bad in ["a@b", "@b.cm", "a b@c.cm", "a@@b.cm", "a@.cm"] {
            assert_eq!(
                validate(FieldKind::Email, bad, true, NOW),
                Err(Invalid::Format),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_wire_names_round_trip_and_unknown_kinds_are_text() {
        for k in [
            FieldKind::Phone,
            FieldKind::Text,
            FieldKind::Email,
            FieldKind::CardNumber,
            FieldKind::Expiry,
            FieldKind::Cvc,
        ] {
            assert_eq!(FieldKind::parse(k.as_wire()), k);
        }
        assert_eq!(FieldKind::parse("birthday"), FieldKind::Text);
        assert!(FieldKind::CardNumber.is_secret() && !FieldKind::Phone.is_secret());
    }

    #[test]
    fn masks_keep_only_what_the_payer_needs_to_recognise() {
        assert_eq!(mask(FieldKind::Phone, "237671234567"), "+237 6 71 •• •• 67");
        assert_eq!(mask(FieldKind::CardNumber, "4242424242424242"), "•••• 4242");
        assert_eq!(mask(FieldKind::Cvc, "123"), "•••");
        assert_eq!(mask(FieldKind::Email, "a@b.cm"), "a@b.cm");
    }
}

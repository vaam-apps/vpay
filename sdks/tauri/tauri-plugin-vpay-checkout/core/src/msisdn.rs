//! Cameroon MSISDN normalisation: the rules of vpay's checkout page
//! (`frontends/apps/checkout/src/lib/msisdn.ts`) and of the merchant API's
//! `canonical_msisdn`, ported rather than reinvented. Nine digits starting
//! with `6`, with or without `237`, answered as `2376XXXXXXXX`.
//!
//! vpay has no rule that maps a prefix to an operator (the payer picks the
//! rail), so this module does not invent one.

const COUNTRY: &str = "237";
const NATIONAL_DIGITS: usize = 9;

fn is_separator(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '-' | '.' | '(' | ')' | '\u{a0}' | '\u{202f}'
    )
}

/// The canonical `2376XXXXXXXX`, or `None` when the input is not a Cameroon
/// mobile number. Never echoes the input.
pub fn normalize(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let mut digits = String::new();
    for (i, c) in trimmed.chars().enumerate() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if c == '+' && i == 0 || is_separator(c) {
            // A leading `+` and the separators a keypad inserts are dropped.
        } else {
            return None;
        }
    }
    let national = if digits.len() == NATIONAL_DIGITS {
        digits.as_str()
    } else if digits.len() == COUNTRY.len() + NATIONAL_DIGITS && digits.starts_with(COUNTRY) {
        &digits[COUNTRY.len()..]
    } else {
        return None;
    };
    if !national.starts_with('6') {
        return None;
    }
    Some(format!("{COUNTRY}{national}"))
}

/// `+237 6 71 23 45 67`, for display only.
pub fn display(canonical: &str) -> String {
    if canonical.len() != COUNTRY.len() + NATIONAL_DIGITS || !canonical.is_ascii() {
        return canonical.to_owned();
    }
    let national = &canonical[COUNTRY.len()..];
    let mut out = format!("+{COUNTRY} {}", &national[..1]);
    let mut at = 1;
    while at < national.len() {
        out.push(' ');
        out.push_str(&national[at..at + 2]);
        at += 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_three_shapes_a_payer_types() {
        for raw in [
            "+237 6 71 23 45 67",
            "237671234567",
            "671234567",
            "(671) 23-45.67",
        ] {
            assert_eq!(normalize(raw).as_deref(), Some("237671234567"), "{raw}");
        }
    }

    #[test]
    fn refuses_what_is_not_a_cameroon_mobile_number() {
        for raw in [
            "",
            "571234567",
            "67123456",
            "2376712345678",
            "+237+671234567",
            "6712x4567",
            "+33671234567",
        ] {
            assert_eq!(normalize(raw), None, "{raw}");
        }
    }

    #[test]
    fn display_groups_the_way_a_cameroonian_reads_it() {
        assert_eq!(display("237671234567"), "+237 6 71 23 45 67");
        assert_eq!(display("short"), "short");
    }
}

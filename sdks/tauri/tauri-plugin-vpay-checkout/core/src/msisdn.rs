//! Cameroon MSISDN normalisation: the rules of vpay's checkout page
//! (`frontends/apps/checkout/src/lib/msisdn.ts`) and of the merchant API's
//! `canonical_msisdn`, ported rather than reinvented. Nine digits starting
//! with `6`, with or without `237`, answered as `2376XXXXXXXX`.
//!
//! vpay has no rule that maps a prefix to an operator (the payer picks the
//! rail), so this module does not invent one.

use crate::phone::{self, CAMEROON, COUNTRIES};

/// The canonical `2376XXXXXXXX`, or `None` when the input is not a Cameroon
/// mobile number. Never echoes the input. The per-country rules are in
/// [`phone`]; this is the one country vpay charges today.
pub fn normalize(input: &str) -> Option<String> {
    phone::normalize(&CAMEROON, input)
}

/// `+237 6 71 23 45 67`, for display only. A value that is not a canonical
/// number of a known country is answered as it came.
pub fn display(canonical: &str) -> String {
    phone::display(COUNTRIES, canonical).unwrap_or_else(|| canonical.to_owned())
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

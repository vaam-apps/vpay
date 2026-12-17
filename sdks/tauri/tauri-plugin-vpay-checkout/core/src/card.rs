//! Card numbers: which brand a number belongs to, how that brand groups its
//! digits, how long its number and security code are. Computed here, in Rust,
//! so the views only draw the brand mark and the grouped digits they are given.

use serde::Serialize;

#[derive(specta::Type, Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Brand {
    Visa,
    Mastercard,
    Amex,
}

impl Brand {
    pub fn label(self) -> &'static str {
        match self {
            Self::Visa => "Visa",
            Self::Mastercard => "Mastercard",
            Self::Amex => "American Express",
        }
    }

    /// The mark drawn at the end of the field.
    pub fn mark(self) -> &'static str {
        match self {
            Self::Visa => "VISA",
            Self::Mastercard => "MC",
            Self::Amex => "AMEX",
        }
    }

    /// How the number is grouped: Visa and Mastercard 4-4-4-4, Amex 4-6-5.
    pub fn groups(self) -> &'static [usize] {
        match self {
            Self::Amex => &[4, 6, 5],
            Self::Visa | Self::Mastercard => &[4, 4, 4, 4],
        }
    }

    /// The security code's length: four on an Amex, three otherwise.
    pub fn code_len(self) -> usize {
        if self == Self::Amex { 4 } else { 3 }
    }
}

/// The brand of the digits typed so far, once they say. `None` while they do
/// not (or for a brand this core does not group).
pub fn detect(digits: &str) -> Option<Brand> {
    let n2: u32 = digits.get(..2)?.parse().ok()?;
    let n4: u32 = digits.get(..4).and_then(|s| s.parse().ok()).unwrap_or(0);
    if digits.starts_with('4') {
        Some(Brand::Visa)
    } else if n2 == 34 || n2 == 37 {
        Some(Brand::Amex)
    } else if (51..=55).contains(&n2) || (2221..=2720).contains(&n4) {
        Some(Brand::Mastercard)
    } else {
        None
    }
}

/// The widest a number can be: the brand's, else the longest any card has.
pub fn max_digits(brand: Option<Brand>) -> usize {
    brand.map_or(19, |b| b.groups().iter().sum())
}

/// `4242 4242 4242 4242`, grouped by the brand as far as the digits go; an
/// unknown brand groups in fours.
pub fn format(digits: &str, brand: Option<Brand>) -> String {
    const FOURS: &[usize] = &[4, 4, 4, 4, 4];
    let groups = brand.map_or(FOURS, Brand::groups);
    let mut out = String::new();
    let mut at = 0;
    for size in groups {
        if at >= digits.len() {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        let end = (at + size).min(digits.len());
        out.push_str(&digits[at..end]);
        at = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_brand_comes_from_the_first_digits() {
        assert_eq!(detect("4"), None, "one digit says nothing yet");
        assert_eq!(detect("42"), Some(Brand::Visa));
        assert_eq!(detect("5100"), Some(Brand::Mastercard));
        assert_eq!(detect("2221"), Some(Brand::Mastercard));
        assert_eq!(detect("2720"), Some(Brand::Mastercard));
        assert_eq!(detect("2721"), None);
        assert_eq!(detect("3714"), Some(Brand::Amex));
        assert_eq!(detect("3400"), Some(Brand::Amex));
        assert_eq!(detect("9999"), None);
    }

    #[test]
    fn digits_are_grouped_by_the_brand() {
        assert_eq!(
            format("4242424242424242", Some(Brand::Visa)),
            "4242 4242 4242 4242"
        );
        assert_eq!(
            format("5555555555554444", Some(Brand::Mastercard)),
            "5555 5555 5555 4444"
        );
        assert_eq!(
            format("378282246310005", Some(Brand::Amex)),
            "3782 822463 10005"
        );
        assert_eq!(format("37828224", Some(Brand::Amex)), "3782 8224");
        assert_eq!(format("1234567", None), "1234 567");
    }

    #[test]
    fn the_brand_sets_the_widths() {
        assert_eq!(max_digits(Some(Brand::Amex)), 15);
        assert_eq!(max_digits(Some(Brand::Visa)), 16);
        assert_eq!(max_digits(None), 19);
        assert_eq!(Brand::Amex.code_len(), 4);
        assert_eq!(Brand::Visa.code_len(), 3);
    }
}

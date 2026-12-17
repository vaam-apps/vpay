//! Phone numbers by country: the table the country button, the country page and
//! the "formatted as typed" field read, and the rules that make a typed number
//! canonical. Everything is data: adding a country is adding one [`Country`] to
//! [`COUNTRIES`] (and, for a deployment that does not want every country in the
//! table, listing its regions in the rail's `countries`).
//!
//! Only Cameroon is in the table today, because it is the only country vpay's
//! MSISDN rule can charge (`msisdn.rs`). A country is never listed "to be
//! ready": the country page shows what the rail takes, and when that is one
//! country the page is not offered at all.

use serde::Serialize;

/// How a flag's colours are laid out. Drawn by the views, never an emoji, so a
/// phone without a flag font still shows the same flag.
#[derive(specta::Type, Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// Vertical bands, left to right.
    Columns,
    /// Horizontal bands, top to bottom.
    Rows,
    /// Bands across the diagonal, top-left to bottom-right.
    Diagonal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flag {
    pub layout: Layout,
    /// `#rrggbb`, one per band.
    pub colors: &'static [&'static str],
    /// Each band's share of the flag.
    pub weights: &'static [u8],
    /// A star in the middle (Cameroon's).
    pub star: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Country {
    /// ISO 3166-1 alpha-2.
    pub region: &'static str,
    /// The calling code, digits only.
    pub dial: &'static str,
    pub name_en: &'static str,
    pub name_fr: &'static str,
    /// How the national number is grouped, left to right. The sum is its length.
    pub groups: &'static [usize],
    /// A mobile number starts with one of these.
    pub mobile_prefixes: &'static [&'static str],
    /// National digits of a made-up number, grouped as the placeholder.
    pub example: &'static str,
    pub flag: Flag,
}

pub const CAMEROON: Country = Country {
    region: "CM",
    dial: "237",
    name_en: "Cameroon",
    name_fr: "Cameroun",
    groups: &[1, 2, 2, 2, 2],
    mobile_prefixes: &["6"],
    example: "671234567",
    flag: Flag {
        layout: Layout::Columns,
        colors: &["#007a5e", "#ce1126", "#fcd116"],
        weights: &[1, 1, 1],
        star: true,
    },
};

/// The countries this build knows. Every one needs its own MSISDN rule on the
/// server, so this is the list vpay can charge, not a list of the world.
pub static COUNTRIES: &[Country] = &[CAMEROON];

impl Country {
    /// The national number's length.
    pub fn national_len(&self) -> usize {
        self.groups.iter().sum()
    }

    pub fn name(&self, french: bool) -> &'static str {
        if french { self.name_fr } else { self.name_en }
    }

    /// `+237`.
    pub fn dial_text(&self) -> String {
        format!("+{}", self.dial)
    }
}

pub fn find<'a>(registry: &'a [Country], region: &str) -> Option<&'a Country> {
    registry
        .iter()
        .find(|c| c.region.eq_ignore_ascii_case(region))
}

fn digits_of(raw: &str) -> String {
    raw.chars().filter(char::is_ascii_digit).collect()
}

/// The national digits of what the payer typed or pasted: a leading `+` or the
/// country's own calling code in front of a full number is dropped, anything
/// that is not a digit is ignored, and the rest is cut at the national length.
pub fn national_digits(country: &Country, raw: &str) -> String {
    let all = digits_of(raw);
    let plus = raw.trim_start().starts_with('+');
    let strip = (plus && all.starts_with(country.dial))
        || (all.len() > country.national_len() && all.starts_with(country.dial));
    let rest = if strip {
        &all[country.dial.len()..]
    } else {
        &all[..]
    };
    rest.chars().take(country.national_len()).collect()
}

/// `6 70 12 34 00`: the digits so far, grouped as the country reads them. A
/// partial number is grouped as far as it goes, so the field looks right at
/// every keystroke.
pub fn format_national(country: &Country, national: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for size in country.groups {
        if at >= national.len() {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        let end = (at + size).min(national.len());
        out.push_str(&national[at..end]);
        at = end;
    }
    out
}

/// Whether these national digits are a whole mobile number of the country.
pub fn is_mobile(country: &Country, national: &str) -> bool {
    national.len() == country.national_len()
        && country
            .mobile_prefixes
            .iter()
            .any(|p| national.starts_with(p))
}

/// `237670123400`, or `None` when the text is not a mobile number of `country`.
/// A text with a different `+` code is refused, never reinterpreted.
pub fn normalize(country: &Country, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let ok_chars = trimmed.char_indices().all(|(i, c)| {
        c.is_ascii_digit()
            || (c == '+' && i == 0)
            || matches!(
                c,
                ' ' | '\t' | '-' | '.' | '(' | ')' | '\u{a0}' | '\u{202f}'
            )
    });
    if !ok_chars {
        return None;
    }
    let all = digits_of(trimmed);
    if trimmed.starts_with('+') && !all.starts_with(country.dial) {
        return None;
    }
    let national = national_digits(country, trimmed);
    // A number longer than the country's is not silently cut.
    let given = if all.starts_with(country.dial)
        && (trimmed.starts_with('+') || all.len() > country.national_len())
    {
        all.len() - country.dial.len()
    } else {
        all.len()
    };
    (given == country.national_len() && is_mobile(country, &national))
        .then(|| format!("{}{national}", country.dial))
}

/// The country and national digits of a canonical number, by its calling code.
pub fn split<'a>(registry: &'a [Country], canonical: &'a str) -> Option<(&'a Country, &'a str)> {
    registry
        .iter()
        .find(|c| {
            canonical.starts_with(c.dial) && canonical.len() == c.dial.len() + c.national_len()
        })
        .map(|c| (c, &canonical[c.dial.len()..]))
}

/// `+237 6 70 12 34 00`.
pub fn display(registry: &[Country], canonical: &str) -> Option<String> {
    let (country, national) = split(registry, canonical)?;
    Some(format!(
        "{} {}",
        country.dial_text(),
        format_national(country, national)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second country, to prove the table is data. Not a country vpay charges.
    const DEMO: Country = Country {
        region: "ZZ",
        dial: "999",
        name_en: "Demoland",
        name_fr: "Démoland",
        groups: &[3, 3, 4],
        mobile_prefixes: &["8", "9"],
        example: "8031234567",
        flag: Flag {
            layout: Layout::Rows,
            colors: &["#000000", "#ffffff"],
            weights: &[1, 1],
            star: false,
        },
    };

    #[test]
    fn a_number_is_grouped_as_it_is_typed_by_its_countrys_own_grouping() {
        let steps = [
            ("6", "6"),
            ("67", "6 7"),
            ("670", "6 70"),
            ("67012", "6 70 12"),
            ("670123400", "6 70 12 34 00"),
        ];
        for (typed, shown) in steps {
            assert_eq!(format_national(&CAMEROON, typed), shown, "{typed}");
        }
        assert_eq!(format_national(&DEMO, "8031234567"), "803 123 4567");
        assert_eq!(format_national(&DEMO, "80312"), "803 12");
    }

    #[test]
    fn the_country_code_and_the_plus_are_dropped_and_extra_digits_are_cut() {
        assert_eq!(
            national_digits(&CAMEROON, "+237 6 70 12 34 00"),
            "670123400"
        );
        assert_eq!(national_digits(&CAMEROON, "237670123400"), "670123400");
        assert_eq!(national_digits(&CAMEROON, "6 70-12.34 00"), "670123400");
        assert_eq!(national_digits(&CAMEROON, "6701234001234"), "670123400");
        assert_eq!(national_digits(&CAMEROON, "23"), "23");
    }

    #[test]
    fn only_a_whole_mobile_number_of_the_country_is_canonical() {
        for raw in [
            "+237 6 70 12 34 00",
            "237670123400",
            "670123400",
            "(670) 12-34.00",
        ] {
            assert_eq!(
                normalize(&CAMEROON, raw).as_deref(),
                Some("237670123400"),
                "{raw}"
            );
        }
        for raw in [
            "",
            "570123400",
            "67012340",
            "6701234001",
            "+33670123400",
            "6x0123400",
        ] {
            assert_eq!(normalize(&CAMEROON, raw), None, "{raw}");
        }
        assert_eq!(
            normalize(&DEMO, "803 123 4567").as_deref(),
            Some("9998031234567")
        );
        assert_eq!(normalize(&DEMO, "703 123 4567"), None);
    }

    #[test]
    fn a_canonical_number_is_read_back_by_its_calling_code() {
        let registry = [CAMEROON, DEMO];
        assert_eq!(
            display(&registry, "237670123400").as_deref(),
            Some("+237 6 70 12 34 00")
        );
        assert_eq!(
            display(&registry, "9998031234567").as_deref(),
            Some("+999 803 123 4567")
        );
        assert_eq!(display(&registry, "12345"), None);
        assert_eq!(find(&registry, "zz").map(|c| c.dial), Some("999"));
    }

    #[test]
    fn the_table_holds_only_what_vpay_can_charge() {
        let regions: Vec<_> = COUNTRIES.iter().map(|c| c.region).collect();
        assert_eq!(regions, ["CM"]);
    }
}

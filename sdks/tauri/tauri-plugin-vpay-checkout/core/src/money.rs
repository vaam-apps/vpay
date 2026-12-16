//! Amount display. Money is integer minor units (repository rule 5); this only
//! renders them. Mirrors the Flutter sheet's `money.dart` / `money_format.dart`.

const ZERO_DECIMAL: [&str; 6] = ["XAF", "XOF", "JPY", "KRW", "CLP", "VND"];

fn exponent(currency: &str) -> usize {
    if ZERO_DECIMAL.contains(&currency.to_ascii_uppercase().as_str()) {
        0
    } else {
        2
    }
}

fn group(whole: &str, sep: &str) -> String {
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// `XAF 12 000` in English, `12 000 XAF` in French. Thousands are grouped with
/// a no-break space in both, so an amount never wraps in the middle.
pub fn format_amount(minor: i64, currency: &str, french: bool) -> String {
    let code = currency.to_ascii_uppercase();
    let exp = exponent(&code);
    let negative = minor < 0;
    let digits = minor.unsigned_abs().to_string();
    let (whole, fraction) = if exp == 0 {
        (digits, String::new())
    } else {
        let padded = format!("{digits:0>width$}", width = exp + 1);
        let split = padded.len() - exp;
        (padded[..split].to_owned(), padded[split..].to_owned())
    };
    let (sep, dec) = if french {
        ("\u{a0}", ",")
    } else {
        ("\u{a0}", ".")
    };
    let mut number = group(&whole, sep);
    if !fraction.is_empty() {
        number.push_str(dec);
        number.push_str(&fraction);
    }
    if negative {
        number.insert(0, '-');
    }
    if french {
        format!("{number} {code}")
    } else {
        format!("{code} {number}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xaf_has_no_decimals() {
        assert_eq!(format_amount(12000, "xaf", false), "XAF 12\u{a0}000");
        assert_eq!(format_amount(12000, "XAF", true), "12\u{a0}000 XAF");
    }

    #[test]
    fn two_decimal_currencies_keep_their_fraction() {
        assert_eq!(format_amount(123456, "eur", false), "EUR 1\u{a0}234.56");
        assert_eq!(format_amount(5, "eur", true), "0,05 EUR");
    }
}

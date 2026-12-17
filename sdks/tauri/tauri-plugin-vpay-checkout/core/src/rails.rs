//! Which of a session's rails the native sheet can take, mirroring the Flutter
//! SDK's `rails.dart`. A push rail whose fields are all phone numbers is
//! supported, whatever it asks for: each of its fields gets a page of its own
//! (`fields.rs`). A redirect rail finishes on the rail's own web page; the
//! native mobile sheet has no web page, so it is reported unsupported, never
//! opened.

use crate::model::Rail;

#[derive(specta::Type, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Unsupported {
    /// Not allowed by `allowed_methods`.
    NotAllowed,
    /// A redirect rail (it needs a browser) or a flow this core does not know.
    NeedsBrowser,
    /// Reserved: no field kind is unrenderable any more (an unknown kind is
    /// drawn as text). Kept so the serialised vocabulary does not shrink.
    UnrenderableField,
}

#[derive(Debug, Default)]
pub struct Choices {
    pub supported: Vec<Rail>,
    pub unsupported: Vec<(Rail, Unsupported)>,
}

pub fn choices(rails: &[Rail], allowed: Option<&[String]>) -> Choices {
    let mut out = Choices::default();
    for rail in rails {
        if allowed.is_some_and(|a| !a.contains(&rail.code)) {
            out.unsupported
                .push((rail.clone(), Unsupported::NotAllowed));
        } else if rail.flow != "push" {
            out.unsupported
                .push((rail.clone(), Unsupported::NeedsBrowser));
        } else {
            out.supported.push(rail.clone());
        }
    }
    out
}

/// The two mobile-money brands the sheet draws a tile for. A server names one
/// either by its rail code (`mtn_momo`, `orange_money`) or by its payment-method
/// type (`mtn_wallet`, `orange_wallet`), which is what a session lists when the
/// payer chooses the operator. Any other code has no brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brand {
    Mtn,
    Orange,
}

impl Brand {
    pub fn of(code: &str) -> Option<Self> {
        match code {
            "mtn_momo" | "mtn_wallet" => Some(Self::Mtn),
            "orange_money" | "orange_wallet" => Some(Self::Orange),
            _ => None,
        }
    }

    /// The rail code the sheet's words (`rail.*` in `i18n.rs`) are keyed by.
    pub const fn words_code(self) -> &'static str {
        match self {
            Self::Mtn => "mtn_momo",
            Self::Orange => "orange_money",
        }
    }

    /// The tile of the approved design: text, background, foreground.
    pub const fn tile(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Mtn => ("MTN", "#ffcb05", "#111111"),
            Self::Orange => ("orange", "#ff7900", "#111111"),
        }
    }
}

/// The code a rail's words are looked up by: its brand's, else its own.
pub fn words_code(code: &str) -> &str {
    match Brand::of(code) {
        Some(brand) => brand.words_code(),
        None => code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_brands_are_known_by_rail_code_and_by_method_type() {
        assert_eq!(Brand::of("mtn_momo"), Some(Brand::Mtn));
        assert_eq!(Brand::of("mtn_wallet"), Some(Brand::Mtn));
        assert_eq!(Brand::of("orange_money"), Some(Brand::Orange));
        assert_eq!(Brand::of("orange_wallet"), Some(Brand::Orange));
    }

    #[test]
    fn any_other_code_has_no_brand() {
        for code in ["card", "notchpay", "mtn", "orange", "mtn_wallet2", ""] {
            assert_eq!(Brand::of(code), None, "{code}");
        }
        assert_eq!(words_code("notchpay"), "notchpay");
        assert_eq!(words_code("orange_wallet"), "orange_money");
    }

    #[test]
    fn a_brand_tile_is_dark_text_on_the_operators_colour() {
        assert_eq!(Brand::Mtn.tile(), ("MTN", "#ffcb05", "#111111"));
        assert_eq!(Brand::Orange.tile(), ("orange", "#ff7900", "#111111"));
    }
}

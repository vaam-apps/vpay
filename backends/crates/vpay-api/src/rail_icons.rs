//! The icons a payer's native sheet draws beside each payment method.
//!
//! vpay serves four default PNGs of its own making (a coloured rounded square
//! with an operator's initials, a card glyph, a generic phone glyph) from a
//! public, cacheable route, `GET /v1/browser/rail-icons/{name}.png`, and says
//! where they are in each rail's `icon_url`. An operator replaces any of them
//! by key (`checkout.rail_icons`, a rail code or a method type), in which case
//! `icon_url` is the operator's own URL and vpay serves nothing for it.
//!
//! These are not operators' logos and must not become them: copying a
//! third-party mark into this repository is not ours to do, and the operator
//! who holds the right to a logo can configure it.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::v1::ResourceConfig;

/// The route's path under `/v1/browser`, with the file name appended.
pub const ICON_PATH: &str = "/v1/browser/rail-icons";

const MTN: &[u8] = include_bytes!("../assets/rail-icons/mtn.png");
const ORANGE: &[u8] = include_bytes!("../assets/rail-icons/orange.png");
const CARD: &[u8] = include_bytes!("../assets/rail-icons/card.png");
const GENERIC: &[u8] = include_bytes!("../assets/rail-icons/generic.png");

/// Which default icon a rail code or method type gets: by what the code names,
/// never by a table of providers (ADR-0002), and `generic` for anything else.
#[must_use]
pub fn default_name(code: &str) -> &'static str {
    let code = code.to_ascii_lowercase();
    if code.contains("mtn") {
        "mtn"
    } else if code.contains("orange") {
        "orange"
    } else if ["card", "visa", "master", "stripe"]
        .iter()
        .any(|word| code.contains(word))
    {
        "card"
    } else {
        "generic"
    }
}

/// The bytes of a default icon, by the name [`default_name`] answers.
#[must_use]
pub fn png(name: &str) -> Option<&'static [u8]> {
    match name {
        "mtn" => Some(MTN),
        "orange" => Some(ORANGE),
        "card" => Some(CARD),
        "generic" => Some(GENERIC),
        _ => None,
    }
}

/// The `icon_url` of a rail code or method type: the operator's override if
/// there is one, else vpay's own default under the deployment's public origin.
#[must_use]
pub fn icon_url(config: &ResourceConfig, code: &str) -> String {
    config.rail_icon_override(code).map_or_else(
        || {
            format!(
                "{}{ICON_PATH}/{}.png",
                config.api_public_base_url(),
                default_name(code)
            )
        },
        str::to_owned,
    )
}

/// `GET /v1/browser/rail-icons/{name}`: a default icon, public and cacheable.
///
/// No credential, no tenant and nothing read from the database: the answer is
/// four constants, so it is safe to cache for a day anywhere in front.
pub(crate) async fn serve(axum::extract::Path(file): axum::extract::Path<String>) -> Response {
    let name = file.strip_suffix(".png").unwrap_or(&file);
    match png(name) {
        Some(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, HeaderValue::from_static("image/png")),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=86400, immutable"),
                ),
                (
                    header::HeaderName::from_static("x-content-type-options"),
                    HeaderValue::from_static("nosniff"),
                ),
            ],
            bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_names_its_default_icon_and_unknown_ones_get_the_generic() {
        assert_eq!(default_name("mtn_momo"), "mtn");
        assert_eq!(default_name("mtn_wallet"), "mtn");
        assert_eq!(default_name("orange_money"), "orange");
        assert_eq!(default_name("orange_wallet"), "orange");
        assert_eq!(default_name("card"), "card");
        assert_eq!(default_name("notchpay"), "generic");
    }

    #[test]
    fn every_default_is_a_png() {
        for name in ["mtn", "orange", "card", "generic"] {
            let bytes = png(name).expect("a default icon");
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "{name}");
            assert!(bytes.len() < 16 * 1024, "{name} is small enough to cache");
        }
        assert!(png("nope").is_none());
    }

    #[tokio::test]
    async fn the_route_serves_a_cacheable_png_and_404s_the_rest() {
        let ok = serve(axum::extract::Path("mtn.png".to_owned())).await;
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(ok.headers()[header::CONTENT_TYPE], "image/png");
        assert!(
            ok.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap_or_default()
                .contains("max-age=86400")
        );
        let missing = serve(axum::extract::Path("../secret".to_owned())).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }
}

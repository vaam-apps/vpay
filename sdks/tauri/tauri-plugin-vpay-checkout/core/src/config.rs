//! The deployment's public checkout config, `GET {checkout}/.well-known/vpay-checkout`
//! (`frontends/apps/checkout/src/config/public-document.ts`), parsed, cached and
//! narrowed exactly as the Flutter SDK does
//! (`sdks/flutter/vpay_checkout_flutter/lib/src/config/checkout_page_config.dart`).
//!
//! The document changes how a checkout *looks*, never whether a payment can
//! happen: nothing payment-critical is in it, so every failure here falls back
//! to [`PageConfig::default`] and the payment goes on.
//!
//! Fields and what honours them:
//! - `branding.display_name`: the heading when the session names no merchant.
//! - `branding.logo_url`: drawn above the heading (fetched here, bounded, PNG or JPEG only).
//! - `branding.primary_color`: the sheet's accent (`#RRGGBB`; anything else is ignored).
//! - `branding.support_contact`: shown on the sheet and on a failure.
//! - `checkout.allowed_methods`: an operator floor; the call's own list can narrow it, never widen it.
//! - `checkout.features.page_memory`: offers "remember this number on this device".
//! - `presentation.mobile` (`native` | `in_app`, default `native`): whether the
//!   Android and iOS hosts draw the native sheet or open the in-app browser sheet.
//!   The deployment decides (a Helm value), not the calling app.
//! - `presentation.web` (`popup` | `new_tab`, default `popup`): read by the web host.
//! - `checkout.public_base_url`: not used. The document is fetched from the
//!   checkout origin already, and trusting a second origin named inside it
//!   would let a poisoned document redirect later reads.

use crate::transport::{Clock, Store, Transport};
use serde_json::Value;

const CACHE_KEY: &str = "vpay_checkout_core.page_config.v1";
/// How long a fetched document is trusted, as in the Flutter SDK.
pub const TTL_SECS: i64 = 24 * 60 * 60;
const MAX_DOCUMENT_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Branding {
    pub display_name: Option<String>,
    pub logo_url: Option<String>,
    /// `#rrggbb`, lower-case.
    pub primary_color: Option<String>,
    pub support_contact: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MobilePresentation {
    #[default]
    Native,
    InApp,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WebPresentation {
    #[default]
    Popup,
    NewTab,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageConfig {
    pub mobile: MobilePresentation,
    pub web: WebPresentation,
    pub branding: Branding,
    pub allowed_methods: Option<Vec<String>>,
    pub page_memory: bool,
}

fn non_empty(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `#RRGGBB` or `RRGGBB`, six hex digits, else `None`.
pub fn parse_color(value: &str) -> Option<String> {
    let hex = value.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", hex.to_ascii_lowercase()))
    } else {
        None
    }
}

impl PageConfig {
    /// A document that is not a version-1 `checkout_page_config` yields the defaults.
    pub fn from_json(doc: &Value) -> Self {
        if doc.get("object").and_then(Value::as_str) != Some("checkout_page_config")
            || doc.get("version").and_then(Value::as_i64) != Some(1)
        {
            return Self::default();
        }
        let b = doc.get("branding");
        let c = doc.get("checkout");
        let allowed = c
            .and_then(|c| c.get("allowed_methods"))
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .map(|i| i.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            });
        let p = doc.get("presentation");
        // An unknown value keeps the safe default rather than failing the payment.
        let mobile = match p.and_then(|p| p.get("mobile")).and_then(Value::as_str) {
            Some("in_app") => MobilePresentation::InApp,
            _ => MobilePresentation::Native,
        };
        let web = match p.and_then(|p| p.get("web")).and_then(Value::as_str) {
            Some("new_tab") => WebPresentation::NewTab,
            _ => WebPresentation::Popup,
        };
        Self {
            mobile,
            web,
            branding: Branding {
                display_name: non_empty(b.and_then(|b| b.get("display_name"))),
                logo_url: non_empty(b.and_then(|b| b.get("logo_url"))),
                primary_color: non_empty(b.and_then(|b| b.get("primary_color")))
                    .and_then(|s| parse_color(&s)),
                support_contact: non_empty(b.and_then(|b| b.get("support_contact"))),
            },
            allowed_methods: allowed,
            page_memory: c
                .and_then(|c| c.get("features"))
                .and_then(|f| f.get("page_memory"))
                .and_then(Value::as_bool)
                == Some(true),
        }
    }
}

/// The operator's floor and the caller's list: the caller may narrow, never widen.
pub fn narrow_allowed_methods(
    explicit: Option<&[String]>,
    floor: Option<&[String]>,
) -> Option<Vec<String>> {
    match (explicit, floor) {
        (e, None) => e.map(<[String]>::to_vec),
        (None, Some(f)) => Some(f.to_vec()),
        (Some(e), Some(f)) => Some(e.iter().filter(|m| f.contains(m)).cloned().collect()),
    }
}

/// `{base}/.well-known/vpay-checkout`, `None` for a base that is not an absolute http(s) URL.
pub fn well_known_url(checkout_base: &str) -> Option<String> {
    let base = checkout_base.trim().trim_end_matches('/');
    if base.starts_with("https://") || base.starts_with("http://") {
        Some(format!("{base}/.well-known/vpay-checkout"))
    } else {
        None
    }
}

fn read_cache(store: &dyn Store, now: i64) -> Option<PageConfig> {
    let envelope: Value = serde_json::from_str(&store.get(CACHE_KEY)?).ok()?;
    let fetched = envelope.get("fetched_at")?.as_i64()?;
    // A clock that went backwards makes the copy untrustworthy too.
    if now - fetched > TTL_SECS || fetched > now + 60 {
        return None;
    }
    Some(PageConfig::from_json(envelope.get("document")?))
}

/// The config to render with: a fresh cached copy, else one fetch, else the defaults.
/// Never errors, never blocks a payment on a failure.
pub async fn resolve<T: Transport, C: Clock>(
    transport: &T,
    clock: &C,
    store: &dyn Store,
    checkout_base: Option<&str>,
) -> PageConfig {
    if let Some(cached) = read_cache(store, clock.now_unix()) {
        return cached;
    }
    let Some(url) = checkout_base.and_then(well_known_url) else {
        return PageConfig::default();
    };
    let Ok(response) = transport.get(&url, MAX_DOCUMENT_BYTES).await else {
        return PageConfig::default();
    };
    if response.status != 200 {
        return PageConfig::default();
    }
    let Ok(doc) = serde_json::from_slice::<Value>(&response.body) else {
        return PageConfig::default();
    };
    if doc.get("object").and_then(Value::as_str) != Some("checkout_page_config") {
        return PageConfig::default();
    }
    let envelope = serde_json::json!({ "fetched_at": clock.now_unix(), "document": doc });
    store.put(CACHE_KEY, &envelope.to_string());
    PageConfig::from_json(&doc)
}

/// Fetches the logo as PNG or JPEG bytes, or `None`. Sniffed, not trusted by
/// content type; SVG is refused because renderers disagree on what it may run.
pub async fn fetch_logo<T: Transport>(
    transport: &T,
    url: &str,
    allow_insecure: bool,
) -> Option<Vec<u8>> {
    let ok = url.starts_with("https://") || (allow_insecure && url.starts_with("http://"));
    if !ok {
        return None;
    }
    let response = transport.get(url, 128 * 1024).await.ok()?;
    let png = response.body.starts_with(&[0x89, b'P', b'N', b'G']);
    let jpeg = response.body.starts_with(&[0xFF, 0xD8, 0xFF]);
    (response.status == 200 && (png || jpeg)).then_some(response.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_full_document_is_read() {
        let doc = json!({"object":"checkout_page_config","version":1,
            "branding":{"display_name":"Acme","logo_url":"https://x/l.png","primary_color":"#A1B2C3","support_contact":"help@acme"},
            "checkout":{"public_base_url":"https://c","allowed_methods":["mtn_momo"],"features":{"page_memory":true}}});
        let c = PageConfig::from_json(&doc);
        assert_eq!(c.branding.display_name.as_deref(), Some("Acme"));
        assert_eq!(c.branding.primary_color.as_deref(), Some("#a1b2c3"));
        assert_eq!(c.allowed_methods, Some(vec!["mtn_momo".to_owned()]));
        assert!(c.page_memory);
    }

    #[test]
    fn presentation_defaults_to_native_and_popup_and_ignores_unknown_values() {
        let d = PageConfig::from_json(&json!({"object":"checkout_page_config","version":1}));
        assert_eq!(
            (d.mobile, d.web),
            (MobilePresentation::Native, WebPresentation::Popup)
        );
        let c = PageConfig::from_json(&json!({"object":"checkout_page_config","version":1,
            "presentation":{"mobile":"in_app","web":"new_tab"}}));
        assert_eq!(
            (c.mobile, c.web),
            (MobilePresentation::InApp, WebPresentation::NewTab)
        );
        let u = PageConfig::from_json(&json!({"object":"checkout_page_config","version":1,
            "presentation":{"mobile":"webview","web":3}}));
        assert_eq!(
            (u.mobile, u.web),
            (MobilePresentation::Native, WebPresentation::Popup)
        );
    }

    #[test]
    fn a_wrong_version_or_object_is_the_defaults() {
        assert_eq!(
            PageConfig::from_json(&json!({"object":"checkout_page_config","version":2})),
            PageConfig::default()
        );
        assert_eq!(
            PageConfig::from_json(&json!({"object":"other","version":1})),
            PageConfig::default()
        );
        assert_eq!(PageConfig::from_json(&json!("x")), PageConfig::default());
    }

    #[test]
    fn a_bad_colour_and_a_mixed_list_are_ignored_not_fatal() {
        let doc = json!({"object":"checkout_page_config","version":1,
            "branding":{"primary_color":"red"},"checkout":{"allowed_methods":["a",1]}});
        let c = PageConfig::from_json(&doc);
        assert_eq!(c.branding.primary_color, None);
        assert_eq!(c.allowed_methods, None);
    }

    #[test]
    fn the_caller_can_narrow_the_floor_but_never_widen_it() {
        let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            narrow_allowed_methods(
                Some(&s(&["mtn_momo", "orange_money"])),
                Some(&s(&["mtn_momo"]))
            ),
            Some(s(&["mtn_momo"]))
        );
        assert_eq!(
            narrow_allowed_methods(None, Some(&s(&["mtn_momo"]))),
            Some(s(&["mtn_momo"]))
        );
        assert_eq!(
            narrow_allowed_methods(Some(&s(&["x"])), None),
            Some(s(&["x"]))
        );
        assert_eq!(narrow_allowed_methods(None, None), None);
    }

    #[test]
    fn the_well_known_url_needs_an_absolute_base() {
        assert_eq!(
            well_known_url("https://c.example/").as_deref(),
            Some("https://c.example/.well-known/vpay-checkout")
        );
        assert_eq!(well_known_url("c.example"), None);
    }
}

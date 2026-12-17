//! The wire types the plugin shares with its guest-JS package and its Kotlin and
//! Swift hosts, and not already part of the sheet's screen model (`flow.rs`,
//! `wizard.rs`): the `show` window types and the native sheet's request.
//!
//! They live in the core, not in the plugin crate, so the generator that writes
//! the Kotlin, Swift and TypeScript copies (`examples/wire_types.rs`) builds
//! without `tauri`. The plugin re-exports them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One stop URL, already normalised by guest-JS the way the Flutter
/// controller's `StopUrlSpec` is: scheme, host, port and path only.
///
/// Query and fragment are ignored when matching (D2), so they are not carried
/// across this seam at all — there is nothing here for a host to compare
/// against them by mistake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutStopUrl {
    /// URL scheme, lowercased by guest-JS (`"https"` in practice; a merchant
    /// may configure an app scheme, and the host must not assume otherwise).
    pub scheme: String,
    /// Host, lowercased by guest-JS. Compared verbatim — no suffix matching,
    /// no wildcard.
    pub host: String,
    /// Port, with the scheme's default already substituted by guest-JS (443
    /// for `https`, 80 for `http`), so a host never has to know what a
    /// default port is.
    pub port: u16,
    /// Path, compared verbatim. Query and fragment are not part of the match.
    pub path: String,
}

/// How the checkout window is presented. Defaults to `Sheet`, so a
/// caller that never heard of this option keeps the behaviour it always had.
///
/// Honoured on **Android and iOS only**. On desktop the payer's default
/// browser opens and on the web a popup does; both ignore this field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum CheckoutPresentation {
    /// A bottom sheet: a partial Custom Tab on Android (needs a browser that
    /// supports partial Custom Tabs; Chrome does, others may open full
    /// height) and a `.pageSheet` with a large detent on iOS.
    #[default]
    Sheet,
    /// A normal full-screen browser window: a plain Custom Tab on Android
    /// and a `.fullScreen` `SFSafariViewController` on iOS.
    FullScreen,
}

/// Which of the two signals guest-JS's poll can be triggered by actually
/// happened.
///
/// Never a `succeeded`/`canceled`/`failed` member: the whole point of D1 is
/// that this seam **cannot** say that, and only the poll of
/// `/v1/browser/payment_intents/{id}` can.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum CheckoutWindowOutcome {
    /// The payer closed the browser sheet — Done, back press, swipe-away —
    /// with no matching deep link having arrived.
    ///
    /// Since the browser cutover (D5, revised 2026-09-16) this is the
    /// **ordinary** end of a *successful* payment too, not only of a
    /// cancellation, which is exactly why D4 polls before answering.
    Dismissed,
    /// An **incoming deep link** (Android App Link, iOS Universal Link)
    /// matched one of `ShowCheckoutRequest::stop_urls` on
    /// scheme+host+port+path, query and fragment ignored (D2).
    ///
    /// **Unverified end to end on every platform**, for the same reason the
    /// Flutter plugin's is: a verified App Link / Universal Link needs an
    /// HTTPS origin serving `assetlinks.json` / `apple-app-site-association`
    /// for the merchant's own `success_url` host, and this repository serves
    /// neither. Every host therefore reports `Dismissed` in practice
    /// today; D1 and D4 make that correctness-complete.
    StopUrlReached,
}

/// The one event a host reports per `show` — exactly once, never twice, never
/// none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutWindowEvent {
    /// Which signal occurred.
    pub outcome: CheckoutWindowOutcome,
    /// The full deep-link URL, present only for
    /// `StopUrlReached`.
    ///
    /// **Diagnostics only.** Guest-JS reads nothing off it (D1); it exists so
    /// that a merchant debugging a stop-URL configuration can see what
    /// actually arrived.
    pub reached_url: Option<String>,
}

/// What a native checkout takes: from JavaScript through `native_start`
/// (camel-cased), or from the app's own Rust through `start_native`.
#[derive(Clone, Default, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NativeCheckout {
    /// The vpay API origin.
    pub base_url: String,
    /// The merchant's publishable key (the session URL's `?key=`).
    pub publishable_key: String,
    /// The session's hosted URL. It is never opened: only its origin and its
    /// fragment (the session secret) are read.
    pub session_url: String,
    /// Overrides the origin taken from `session_url`.
    #[serde(default)]
    pub checkout_base_url: Option<String>,
    /// Demo stacks only: accept an `http` base URL.
    #[serde(default)]
    pub allow_insecure: bool,
    #[serde(default)]
    pub locale: Option<String>,
    /// Per-key wording overrides.
    #[serde(default)]
    pub strings: BTreeMap<String, String>,
    /// The caller's own narrowing of the payment methods.
    #[serde(default)]
    pub allowed_methods: Option<Vec<String>>,
    /// The host's own line on the Paid page, in place of "You paid ... to ...".
    #[serde(default)]
    pub paid_message: Option<String>,
    #[serde(default)]
    pub presentation: CheckoutPresentation,
    /// The sheet's colours. Absent, the deployment's `branding.primary_color`
    /// is used, then a default.
    #[serde(default)]
    pub theme: Option<SheetTheme>,
}

/// The app's look, handed to the native sheet (Compose Material 3 Expressive
/// on Android, SwiftUI on iOS).
#[derive(Clone, Debug, Default, Deserialize, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SheetTheme {
    /// The seed colour as `#RRGGBB`.
    #[serde(default)]
    pub primary: Option<String>,
    /// Force dark or light. Absent, the system's setting decides.
    #[serde(default)]
    pub dark: Option<bool>,
}

impl std::fmt::Debug for NativeCheckout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NativeCheckout { .. }")
    }
}

/// The roots of the TypeScript file: every type that crosses the Rust boundary.
/// A type another one names (`Chrome`, `ListRow`, ...) is registered by
/// resolving its parent, so only the roots are listed.
pub fn types() -> specta::Types {
    native_types()
        // What the page sends `native_start`, and how it ends.
        .register::<NativeCheckout>()
        .register::<crate::flow::Outcome>()
}

/// The roots of the Swift file: what the iOS sheet reads or writes. The sheet
/// never sees `NativeCheckout` or `Outcome`: the plugin's Rust half takes the
/// first from the page and hands the page the second.
pub fn native_types() -> specta::Types {
    sheet_types()
        .register::<SheetTheme>()
        .register::<CheckoutStopUrl>()
        .register::<CheckoutPresentation>()
        .register::<CheckoutWindowOutcome>()
        .register::<CheckoutWindowEvent>()
}

/// The roots of the Kotlin file: the screens the core draws and the taps it
/// takes. The Android plugin's own `show` types stay hand-written, because
/// they are Jackson `@InvokeArg` classes and Intent extras (`NATIVE.md`).
pub fn sheet_types() -> specta::Types {
    specta::Types::default()
        .register::<crate::flow::View>()
        .register::<crate::wizard::Input>()
}

//! The native mobile-money sheet's host glue.
//!
//! All logic lives in `vpay-checkout-core`. This file does three things only:
//! it hands the core a transport, a clock and a store; it forwards every
//! [`View`](vpay_checkout_core::View) to the JS channel and to the native
//! sheet; and it forwards the sheet's and JS's taps back as
//! [`Input`](vpay_checkout_core::Input).
//!
//! Android and iOS only. Desktop answers `native_unavailable`: desktop checks
//! out through the system browser and a loopback return, never a sheet.

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures_channel::mpsc::UnboundedSender;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Runtime};
use vpay_checkout_core::Input;

use crate::models::CheckoutPresentation;
use crate::{Error, Result};

/// The one in-flight native checkout's input sender.
#[derive(Default)]
pub struct NativeState(Mutex<Option<UnboundedSender<Input>>>);

/// What a native checkout takes: from JavaScript through `native_start`
/// (camel-cased), or from the app's own Rust through [`start_native`].
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(mobile), allow(dead_code))]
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
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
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

/// What `presentSheet` receives. `on_input` serialises to `__CHANNEL__:<id>`,
/// which `app.tauri.plugin.Channel` / `Tauri.Channel` parse.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(mobile), allow(dead_code))]
pub(crate) struct PresentSheet {
    pub presentation: CheckoutPresentation,
    pub theme: Option<SheetTheme>,
    /// Demo stacks only: a method icon may be fetched over `http`.
    pub allow_insecure: bool,
    pub on_input: Channel<serde_json::Value>,
}

/// `plugin:vpay-checkout|native_start`: runs one native checkout and resolves
/// with its typed outcome (`succeeded`, `failed`, `canceled`, `dismissed`,
/// `timedOut`, `unavailable`, or `useInApp` when the deployment's config
/// selects the in-app browser sheet). Every view is also sent on `on_view`.
#[tauri::command]
pub(crate) async fn native_start<R: Runtime>(
    app: AppHandle<R>,
    request: NativeCheckout,
    on_view: Channel<serde_json::Value>,
) -> Result<serde_json::Value> {
    let outcome = start_native(&app, request, move |view| {
        if let Ok(value) = serde_json::to_value(view) {
            let _ = on_view.send(value);
        }
    })
    .await?;
    serde_json::to_value(outcome).map_err(|_| Error::NativeFailed)
}

/// Runs one native checkout from the app's own Rust, the way `native_start`
/// does from JavaScript, and resolves with its outcome. `on_view` sees every
/// view the sheet draws. One checkout at a time: a second answers
/// [`Error::AlreadyOpen`]. Desktop answers [`Error::NativeUnavailable`].
///
/// [`Outcome::UseInApp`](vpay_checkout_core::Outcome::UseInApp) means the
/// deployment's config chose the in-app browser sheet: show `session_url`
/// with [`VpayCheckout::show`](crate::VpayCheckout::show) instead.
pub async fn start_native<R, F>(
    app: &AppHandle<R>,
    checkout: NativeCheckout,
    on_view: F,
) -> Result<vpay_checkout_core::Outcome>
where
    R: Runtime,
    F: FnMut(&vpay_checkout_core::View) + Send,
{
    #[cfg(mobile)]
    {
        mobile_run(app.clone(), checkout, on_view).await
    }
    #[cfg(not(mobile))]
    {
        let _ = (app, checkout, on_view);
        Err(Error::NativeUnavailable)
    }
}

/// `plugin:vpay-checkout|native_input`: a tap from JavaScript (for a host that
/// draws its own controls). The native sheet forwards its taps itself.
#[tauri::command]
pub(crate) async fn native_input<R: Runtime>(
    app: AppHandle<R>,
    input: serde_json::Value,
) -> Result<()> {
    use tauri::Manager;
    let input: Input = serde_json::from_value(input).map_err(|_| Error::NativeFailed)?;
    let state = app.state::<NativeState>();
    let guard = state.0.lock().map_err(|_| Error::NativeFailed)?;
    if let Some(tx) = guard.as_ref() {
        let _ = tx.unbounded_send(input);
    }
    Ok(())
}

#[cfg(mobile)]
async fn mobile_run<R, F>(
    app: AppHandle<R>,
    request: NativeCheckout,
    mut on_view: F,
) -> Result<vpay_checkout_core::Outcome>
where
    R: Runtime,
    F: FnMut(&vpay_checkout_core::View) + Send,
{
    use futures_channel::mpsc::unbounded;
    use tauri::Manager;
    use tauri::ipc::InvokeResponseBody;
    use vpay_checkout_core::transport::{ReqwestTransport, SystemJitter, TokioClock};
    use vpay_checkout_core::{Options, run};

    use crate::VpayCheckoutExt;

    let (tx, rx) = unbounded::<Input>();
    {
        let state = app.state::<NativeState>();
        let mut slot = state.0.lock().map_err(|_| Error::NativeFailed)?;
        if slot.is_some() {
            return Err(Error::AlreadyOpen);
        }
        *slot = Some(tx.clone());
    }

    let from_sheet = tx.clone();
    let on_input: Channel<serde_json::Value> = Channel::new(move |body| {
        if let InvokeResponseBody::Json(text) = body
            && let Ok(input) = serde_json::from_str::<Input>(&text)
        {
            let _ = from_sheet.unbounded_send(input);
        }
        Ok(())
    });

    let mut options = Options::new(
        &request.base_url,
        &request.publishable_key,
        &request.session_url,
    );
    options.checkout_base_url = request.checkout_base_url;
    options.allow_insecure = request.allow_insecure;
    options.locale = request.locale;
    options.strings = request.strings;
    options.allowed_methods = request.allowed_methods;
    options.paid_message = request.paid_message;

    let result = async {
        let transport = ReqwestTransport::new().map_err(|_| Error::NativeFailed)?;
        let store = FileStore::new(&app);
        let host = app.vpay_checkout();
        let presentation = request.presentation;
        let theme = request.theme;
        let allow_insecure = request.allow_insecure;
        let mut presented = false;
        let outcome = run(
            options,
            &transport,
            &TokioClock,
            &store,
            &SystemJitter::default(),
            rx,
            |view| {
                on_view(&view);
                let Ok(value) = serde_json::to_value(&view) else {
                    return;
                };
                if !presented {
                    presented = host
                        .present_sheet(PresentSheet {
                            presentation,
                            theme: theme.clone(),
                            allow_insecure,
                            on_input: on_input.clone(),
                        })
                        .is_ok();
                }
                if presented {
                    let _ = host.render_sheet(&value);
                }
            },
        )
        .await;
        Ok(outcome)
    }
    .await;

    if let Ok(mut slot) = app.state::<NativeState>().0.lock() {
        *slot = None;
    }
    result
}

/// A [`Store`](vpay_checkout_core::transport::Store) of small files in the
/// app's own data directory. Holds the config cache and, only if the payer
/// ticked the box, a remembered number: so nothing here is ever logged, and a
/// failed write only costs a refetch.
#[cfg(mobile)]
struct FileStore {
    dir: Option<std::path::PathBuf>,
}

#[cfg(mobile)]
impl FileStore {
    fn new<R: Runtime>(app: &AppHandle<R>) -> Self {
        use tauri::Manager;
        Self {
            dir: app.path().app_data_dir().ok(),
        }
    }

    fn path(&self, key: &str) -> Option<std::path::PathBuf> {
        let name: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.as_ref().map(|d| d.join(format!("{name}.json")))
    }
}

#[cfg(mobile)]
impl vpay_checkout_core::transport::Store for FileStore {
    fn get(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.path(key)?).ok()
    }
    fn put(&self, key: &str, value: &str) -> bool {
        let Some(path) = self.path(key) else {
            return false;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, value).is_ok()
    }
    fn remove(&self, key: &str) {
        if let Some(path) = self.path(key) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NativeCheckout;
    use crate::CheckoutPresentation;

    /// The JavaScript half sends this shape to `native_start`; the Rust entry
    /// point takes the same struct, so the two cannot drift.
    #[test]
    fn a_native_checkout_reads_the_shape_javascript_sends() {
        let checkout: NativeCheckout = serde_json::from_value(serde_json::json!({
            "baseUrl": "https://pay.example",
            "publishableKey": "pk_test_x",
            "sessionUrl": "https://checkout.example/c/cs_1?key=pk_test_x#cs_1_secret_y",
            "allowedMethods": ["mtn_momo"],
            "paidMessage": "1 000 credits are now in your wallet.",
            "presentation": "fullScreen",
            "theme": { "primary": "#1F6FEB", "dark": true }
        }))
        .expect("the camel-cased shape");
        assert_eq!(checkout.base_url, "https://pay.example");
        assert_eq!(checkout.publishable_key, "pk_test_x");
        assert_eq!(checkout.allowed_methods, Some(vec!["mtn_momo".to_owned()]));
        assert_eq!(
            checkout.paid_message.as_deref(),
            Some("1 000 credits are now in your wallet.")
        );
        assert_eq!(checkout.presentation, CheckoutPresentation::FullScreen);
        let theme = checkout.theme.expect("the theme");
        assert_eq!(theme.primary.as_deref(), Some("#1F6FEB"));
        assert_eq!(theme.dark, Some(true));
        assert!(checkout.checkout_base_url.is_none() && !checkout.allow_insecure);
    }

    #[test]
    fn a_native_checkout_never_prints_its_session() {
        let checkout = NativeCheckout {
            session_url: "https://checkout.example/c/cs_1#cs_1_secret_y".to_owned(),
            ..NativeCheckout::default()
        };
        let printed = format!("{checkout:?}");
        assert!(!printed.contains("secret"), "{printed}");
    }

    /// The app's own Rust reaches the native sheet from the crate root.
    #[test]
    fn the_native_sheet_is_reachable_from_rust() {
        let _start = crate::start_native::<tauri::Wry, fn(&crate::NativeView)>;
    }
}

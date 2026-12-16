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

/// What `native_start` takes. Camel-cased: it is read from JavaScript.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(mobile), allow(dead_code))]
pub(crate) struct NativeStartRequest {
    base_url: String,
    publishable_key: String,
    session_url: String,
    #[serde(default)]
    checkout_base_url: Option<String>,
    #[serde(default)]
    allow_insecure: bool,
    #[serde(default)]
    locale: Option<String>,
    #[serde(default)]
    strings: BTreeMap<String, String>,
    #[serde(default)]
    allowed_methods: Option<Vec<String>>,
    #[serde(default)]
    presentation: CheckoutPresentation,
}

impl std::fmt::Debug for NativeStartRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NativeStartRequest { .. }")
    }
}

/// What `presentSheet` receives. `on_input` serialises to `__CHANNEL__:<id>`,
/// which `app.tauri.plugin.Channel` / `Tauri.Channel` parse.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(mobile), allow(dead_code))]
pub(crate) struct PresentSheet {
    pub presentation: CheckoutPresentation,
    pub on_input: Channel<serde_json::Value>,
}

/// `plugin:vpay-checkout|native_start`: runs one native checkout and resolves
/// with its typed outcome (`succeeded`, `failed`, `canceled`, `dismissed`,
/// `timedOut`, `unavailable`, or `useInApp` when the deployment's config
/// selects the in-app browser sheet). Every view is also sent on `on_view`.
#[tauri::command]
pub(crate) async fn native_start<R: Runtime>(
    app: AppHandle<R>,
    request: NativeStartRequest,
    on_view: Channel<serde_json::Value>,
) -> Result<serde_json::Value> {
    #[cfg(mobile)]
    {
        mobile_run(app, request, on_view).await
    }
    #[cfg(not(mobile))]
    {
        let _ = (app, request, on_view);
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
async fn mobile_run<R: Runtime>(
    app: AppHandle<R>,
    request: NativeStartRequest,
    on_view: Channel<serde_json::Value>,
) -> Result<serde_json::Value> {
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

    let result = async {
        let transport = ReqwestTransport::new().map_err(|_| Error::NativeFailed)?;
        let store = FileStore::new(&app);
        let host = app.vpay_checkout();
        let presentation = request.presentation;
        let mut presented = false;
        let outcome = run(
            options,
            &transport,
            &TokioClock,
            &store,
            &SystemJitter::default(),
            rx,
            |view| {
                let Ok(value) = serde_json::to_value(&view) else {
                    return;
                };
                let _ = on_view.send(value.clone());
                if !presented {
                    presented = host
                        .present_sheet(PresentSheet {
                            presentation,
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
        serde_json::to_value(outcome).map_err(|_| Error::NativeFailed)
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

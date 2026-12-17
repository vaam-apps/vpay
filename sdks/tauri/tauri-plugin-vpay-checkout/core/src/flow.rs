//! The native checkout state machine. It is the plugin's **only network loop**:
//! reads happen only while a sheet is open and the payer is waiting, with
//! jittered spacing and a hard budget, and stop the moment the payer closes.
//! (The host app forbids timers that use the network; nothing here runs at
//! start-up, in the background or after the sheet is gone.)
//!
//! Hosts draw [`View`]s and forward [`Input`]s. They validate nothing, call no
//! API and own no wording.

use std::collections::BTreeMap;
use std::time::Duration;

use base64::Engine as _;
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt as _;
use futures_util::future::{Either, select};
use serde::Serialize;

use crate::api::{Api, ApiError, secret_id};
use crate::bank::{BankGate, BankLocation};
use crate::config::{self, PageConfig};
use crate::i18n::{Locale, Words};
use crate::model::{Intent, Session};
use crate::money::format_amount;
use crate::phone::{self, Country};
use crate::rails;
use crate::transport::{Clock, Jitter, Store, Transport};

const REMEMBER_KEY: &str = "vpay_checkout_core.remembered_msisdn.v1";
/// A remembered number is forgotten after this long, as in the Flutter SDK.
pub const REMEMBER_TTL_SECS: i64 = 90 * 24 * 60 * 60;
const MAX_PROVIDER_REASON: usize = 300;

#[derive(Clone)]
pub struct Options {
    /// The vpay API origin.
    pub base_url: String,
    pub publishable_key: String,
    /// The session's hosted URL. It is **never opened**: only its origin (where
    /// `/.well-known/vpay-checkout` lives) and its fragment (the session secret)
    /// are read.
    pub session_url: String,
    /// Overrides the origin taken from `session_url`.
    pub checkout_base_url: Option<String>,
    /// Demo stacks only: accept an `http` base URL.
    pub allow_insecure: bool,
    pub locale: Option<String>,
    /// Per-key wording overrides (see `i18n.rs` for the keys).
    pub strings: BTreeMap<String, String>,
    /// The caller's own narrowing of the payment methods.
    pub allowed_methods: Option<Vec<String>>,
    /// The countries a phone number can be from (`phone::COUNTRIES`: the
    /// ones vpay can charge). A build that charges more extends the table.
    pub countries: &'static [Country],
    /// The host's own line on the Paid page, in place of the default.
    pub paid_message: Option<String>,
    pub poll_interval: Duration,
    pub poll_budget: Duration,
}

impl Options {
    pub fn new(base_url: &str, publishable_key: &str, session_url: &str) -> Self {
        Self {
            base_url: base_url.trim().trim_end_matches('/').to_owned(),
            publishable_key: publishable_key.to_owned(),
            session_url: session_url.to_owned(),
            checkout_base_url: None,
            allow_insecure: false,
            locale: None,
            strings: BTreeMap::new(),
            allowed_methods: None,
            countries: phone::COUNTRIES,
            paid_message: None,
            poll_interval: Duration::from_secs(2),
            poll_budget: Duration::from_secs(180),
        }
    }
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

pub use crate::wizard::Input;
use crate::wizard::{
    Chrome, CountryRow, FieldView, ListRow, MethodView, PaySummary, Step, TileView, Trailing,
    UnsupportedMethodView, Wizard, WizardSetup,
};

/// A button under a page: what it says and the input it sends.
#[derive(specta::Type, Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionView {
    pub label: String,
    /// `done`, `tryAgain` or `otherMethod`: the input the host sends (`done`
    /// closes the sheet).
    pub action: &'static str,
}

/// "Stop waiting?": a dialog over the waiting page.
#[derive(specta::Type, Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopDialog {
    pub title: String,
    pub body: String,
    pub stop_label: String,
    pub keep_label: String,
}

/// What the host draws. The kind names the page: `loading`, `chooseMethod`,
/// `field` (one per field of the chosen method), `country`, `review`,
/// `confirming`, `waiting`, `bankCheck` and `done`.
#[derive(specta::Type, Debug, Clone, Serialize)]
// `Screen` on the wire files: a generated `View` would shadow SwiftUI's.
#[serde(tag = "kind", rename_all = "camelCase", rename = "Screen")]
// One page is built per tap and handed straight to the host: boxing the large
// ones would only move the fields back out of a struct the exporters cannot
// flatten (a boxed newtype variant is an intersection, which Swift cannot
// express).
#[allow(clippy::large_enum_variant)]
pub enum View {
    #[serde(rename_all = "camelCase")]
    Loading { text: String },
    #[serde(rename_all = "camelCase")]
    ChooseMethod {
        chrome: Chrome,
        title: String,
        methods: Vec<MethodView>,
        unsupported: Vec<UnsupportedMethodView>,
        none_text: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Field {
        chrome: Chrome,
        /// A previous page exists.
        back: bool,
        method: MethodView,
        /// 1-based.
        #[specta(type = u32)]
        index: usize,
        #[specta(type = u32)]
        total: usize,
        title: String,
        /// "Step 1 of 3. The digits on the front."
        support: String,
        field: FieldView,
        next_label: String,
    },
    #[serde(rename_all = "camelCase")]
    Country {
        chrome: Chrome,
        title: String,
        support: String,
        search_label: String,
        query: String,
        countries: Vec<CountryRow>,
        none_text: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Review {
        chrome: Chrome,
        back: bool,
        title: String,
        rows: Vec<ListRow>,
        problem: Option<String>,
        pay_label: String,
    },
    #[serde(rename_all = "camelCase")]
    Confirming {
        text: String,
        chrome: Option<Chrome>,
    },
    #[serde(rename_all = "camelCase")]
    Waiting {
        chrome: Chrome,
        title: String,
        support: String,
        /// "Time left", and the operator's fallback when vpay gave one.
        rows: Vec<ListRow>,
        cancel_label: String,
        stop: Option<StopDialog>,
        #[specta(type = u32)]
        seconds_left: u64,
    },
    /// The bank's own page, for a card that asks the bank to confirm it. The host
    /// embeds the page in the slot, inside the sheet; [`crate::bank`] says which
    /// navigations it may make.
    #[serde(rename_all = "camelCase")]
    BankCheck {
        chrome: Chrome,
        title: String,
        support: String,
        /// Drawn in the slot until the page has loaded.
        page_label: String,
        /// "Reload the page": the bar's button.
        reload_label: String,
        /// The line under the page: what it cannot do.
        note: String,
        cancel_label: String,
        /// Where the page opens.
        challenge_url: String,
        /// Where it ends. Reaching it closes the page.
        return_url: String,
        /// Demo stacks only: the page may be `http`.
        allow_insecure: bool,
        /// Where the page is now; the bar's host and path.
        location: Option<BankLocation>,
    },
    #[serde(rename_all = "camelCase")]
    Done {
        /// `succeeded`, `failed`, `canceled`, `timedOut`, `dismissed` or `unavailable`.
        status: &'static str,
        /// The order strip. Absent when the payment was never read.
        chrome: Option<Chrome>,
        title: String,
        body: String,
        /// "Paid with", "Reference", "Tried with"...
        rows: Vec<ListRow>,
        provider_said_label: Option<String>,
        provider_reason: Option<String>,
        support_text: Option<String>,
        accent: Option<String>,
        primary: ActionView,
        secondary: Option<ActionView>,
        /// The payer left before any request went to their phone: nothing to tell
        /// them, so the host closes at once instead of drawing a result page.
        auto_close: bool,
        /// The core has said its last word: Close and Done close the sheet. Not so
        /// on a payment that was not paid: the payer may try again.
        is_final: bool,
    },
}

/// Where a payer who closes the sheet was.
#[derive(specta::Type, Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DismissStage {
    /// Before Pay: no request went to their phone, nothing can be charged.
    BeforePay,
    /// After Pay: they stopped waiting; the request is on their phone and may
    /// still be approved.
    Waiting,
}

/// How a checkout ended. A UI fact: a merchant fulfils from the signed webhook.
#[derive(specta::Type, Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Outcome {
    #[serde(rename_all = "camelCase")]
    Succeeded {
        session_id: String,
        payment_intent_id: String,
    },
    /// The rail failed the payment. `code` is vpay's closed failure vocabulary;
    /// `provider_message` is the operator's own words, labelled as such on screen.
    #[serde(rename_all = "camelCase")]
    Failed {
        session_id: String,
        payment_intent_id: String,
        code: String,
        provider_message: Option<String>,
    },
    /// The intent itself reached `canceled`.
    #[serde(rename_all = "camelCase")]
    Canceled {
        session_id: String,
        payment_intent_id: String,
    },
    /// The payer closed the sheet. `stage` says where they were: `beforePay`
    /// (nothing was sent: the host cancels its order) or `waiting` (they
    /// stopped waiting for the approval, which may still come). `confirm_sent`
    /// is the same fact as a flag, kept for hosts written before `stage`.
    #[serde(rename_all = "camelCase")]
    Dismissed {
        session_id: String,
        payment_intent_id: String,
        confirm_sent: bool,
        stage: DismissStage,
    },
    /// The read budget ran out with the payment unsettled.
    #[serde(rename_all = "camelCase")]
    TimedOut {
        session_id: String,
        payment_intent_id: String,
    },
    /// The deployment's config selects the in-app browser sheet
    /// (`presentation.mobile = "in_app"`): the host must run that path instead.
    /// Nothing was shown and no session was read.
    UseInApp,
    /// The sheet could not run. `code` is one of the `error.*` keys.
    #[serde(rename_all = "camelCase")]
    Unavailable { code: String },
}

struct Ctx<'a, T: Transport> {
    api: Api<'a, T>,
    words: Words,
    accent: Option<String>,
    support: Option<String>,
    /// The order strip, once the session is read.
    chrome: Option<Chrome>,
    amount_text: String,
    ussd_amount: String,
    paid_message: Option<String>,
}

fn origin_of(url: &str) -> Option<String> {
    let rest_at = url.find("://")? + 3;
    let end = url[rest_at..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| rest_at + i);
    (end > rest_at).then(|| url[..end].to_owned())
}

fn session_secret_of(url: &str) -> Option<&str> {
    let secret = url.split_once('#')?.1;
    (secret.starts_with("cs_") && secret_id(secret).is_some()).then_some(secret)
}

/// The provider's reason, one line, control characters gone, bounded.
fn provider_reason(message: Option<&str>) -> Option<String> {
    let cleaned: String = message?
        .chars()
        .map(|c| {
            if c.is_control() || c == '\u{2028}' || c == '\u{2029}' {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.chars().count() <= MAX_PROVIDER_REASON {
        return Some(cleaned);
    }
    let mut cut: String = cleaned.chars().take(MAX_PROVIDER_REASON - 1).collect();
    cut.push('…');
    Some(cut)
}

fn settled(session_id: &str, intent: &Intent) -> Option<Outcome> {
    let s = session_id.to_owned();
    let p = intent.id.clone();
    match intent.status.as_str() {
        "succeeded" => Some(Outcome::Succeeded {
            session_id: s,
            payment_intent_id: p,
        }),
        "canceled" => Some(Outcome::Canceled {
            session_id: s,
            payment_intent_id: p,
        }),
        "requires_payment_method" => intent.last_payment_error.as_ref().map(|e| Outcome::Failed {
            session_id: s,
            payment_intent_id: p,
            code: e.code.clone(),
            provider_message: provider_reason(e.message.as_deref()),
        }),
        _ => None,
    }
}

fn error_key(error: &ApiError) -> &'static str {
    match error {
        ApiError::Network => "error.network",
        ApiError::NotFound => "error.session_not_found",
        ApiError::Rejected(Some(code)) => rejected_key(code),
        _ => "error.unexpected",
    }
}

/// The wording for a refusal's closed `error.code` (`docs/flows/errors.md`).
/// The server's own `message` is never shown, and neither is the code: only
/// a sentence this core owns.
fn rejected_key(code: &str) -> &'static str {
    match code {
        "invalid_request" => "error.rejected",
        "invalid_state" | "checkout_session_complete" => "error.already_started",
        "checkout_session_expired" => "error.expired",
        "rate_limit" => "error.rate_limited",
        "provider_unavailable" => "error.provider_unavailable",
        "service_unavailable" => "error.service_unavailable",
        _ => "error.unexpected",
    }
}

/// Reads one remembered record: `{msisdn, rail_code, remembered_at}`.
fn recall(store: &dyn Store, rail: &str, now: i64) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(&store.get(REMEMBER_KEY)?).ok()?;
    let at = v.get("remembered_at")?.as_i64()?;
    (v.get("rail_code")?.as_str()? == rail && now - at <= REMEMBER_TTL_SECS && at <= now + 60)
        .then(|| v.get("msisdn")?.as_str().map(str::to_owned))
        .flatten()
}

fn has_record(store: &dyn Store) -> bool {
    store.get(REMEMBER_KEY).is_some()
}

/// `m:ss`.
fn clock_text(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// A short reference for the receipt: the intent's id without its prefix.
fn reference_of(intent_id: &str) -> String {
    let tail = intent_id.split_once('_').map_or(intent_id, |(_, t)| t);
    tail.chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect::<String>()
        .to_uppercase()
}

fn chrome_of(
    words: &Words,
    merchant: Option<&str>,
    item: Option<String>,
    amount: &str,
    accent: Option<String>,
    logo_base64: Option<String>,
) -> Chrome {
    let name = match merchant {
        Some(m) => m.to_owned(),
        None => words.text("title.pay_to_unnamed", &[]),
    };
    Chrome {
        initial: name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default(),
        merchant: name,
        item,
        amount_text: amount.to_owned(),
        accent,
        logo_base64,
        back_label: words.text("back", &[]),
        close_label: words.text("close", &[]),
    }
}

impl<T: Transport> Ctx<'_, T> {
    fn waiting_view(&self, summary: Option<&PaySummary>, secs: u64, stopping: bool) -> View {
        let w = &self.words;
        let support = match summary.and_then(|s| s.phone.as_ref().map(|p| (s, p))) {
            Some((s, phone)) => w.text(
                "state.waiting_support",
                &[
                    ("wallet", &s.wallet),
                    ("operator", &s.operator),
                    ("phone", phone),
                ],
            ),
            None => w.text("state.waiting_body", &[("amount", &self.amount_text)]),
        };
        let mut rows = vec![ListRow {
            tile: Some(TileView::glyph("clock")),
            label: w.text("wait.time_left", &[]),
            value: clock_text(secs),
            trailing: Trailing::None,
        }];
        if let Some(code) = summary.and_then(|s| s.ussd.as_deref()) {
            rows.push(ListRow {
                tile: Some(TileView::glyph("help")),
                label: w.text("wait.no_prompt", &[]),
                value: w.text(
                    "wait.ussd",
                    &[("code", code), ("amount", &self.ussd_amount)],
                ),
                trailing: Trailing::None,
            });
        }
        View::Waiting {
            chrome: self.chrome.clone().unwrap_or_else(|| {
                chrome_of(w, None, None, &self.amount_text, self.accent.clone(), None)
            }),
            title: w.text("state.waiting_title", &[]),
            support,
            rows,
            cancel_label: w.text("wait.cancel", &[]),
            stop: stopping.then(|| StopDialog {
                title: w.text("stop.title", &[]),
                body: w.text("stop.body", &[]),
                stop_label: w.text("stop.stop", &[]),
                keep_label: w.text("stop.keep", &[]),
            }),
            seconds_left: secs,
        }
    }
}

impl View {
    /// The bank's page, for a card the bank asks to confirm. See [`View::BankCheck`].
    pub fn bank_check(
        words: &Words,
        chrome: Chrome,
        gate: &BankGate,
        return_url: &str,
        allow_insecure: bool,
        location: Option<BankLocation>,
    ) -> View {
        View::BankCheck {
            chrome,
            title: words.text("bank.title", &[]),
            support: words.text("bank.support", &[]),
            page_label: words.text("bank.page", &[]),
            reload_label: words.text("bank.reload", &[]),
            note: words.text("bank.note", &[]),
            cancel_label: words.text("wait.cancel", &[]),
            challenge_url: gate.challenge_url().to_owned(),
            return_url: return_url.to_owned(),
            allow_insecure,
            location,
        }
    }
}

/// How the bank's page ended.
enum BankEnd {
    /// It reached the return URL: the payment's outcome is read next.
    Returned,
    /// The payer closed the sheet or cancelled.
    Left,
}

/// The bank's page: draws it, follows where it goes for the bar, and ends when it
/// reaches the return URL or the payer leaves. Reads nothing from the network.
async fn bank_step<T: Transport, E: FnMut(View)>(
    emit: &mut E,
    inputs: &mut UnboundedReceiver<Input>,
    ctx: &Ctx<'_, T>,
    gate: BankGate,
    return_url: &str,
    allow_insecure: bool,
) -> BankEnd {
    let chrome = ctx.chrome.clone().unwrap_or_else(|| {
        chrome_of(
            &ctx.words,
            None,
            None,
            &ctx.amount_text,
            ctx.accent.clone(),
            None,
        )
    });
    let draw = |location: Option<BankLocation>| {
        View::bank_check(
            &ctx.words,
            chrome.clone(),
            &gate,
            return_url,
            allow_insecure,
            location,
        )
    };
    emit(draw(BankLocation::of(gate.challenge_url())));
    loop {
        match inputs.next().await {
            None | Some(Input::Close | Input::Cancel | Input::Back) => return BankEnd::Left,
            Some(Input::BankReturned) => return BankEnd::Returned,
            Some(Input::BankPage { url }) => {
                if gate.reaches_return(&url) {
                    return BankEnd::Returned;
                }
                if let Some(at) = BankLocation::of(&url) {
                    emit(draw(Some(at)));
                }
            }
            Some(_) => {}
        }
    }
}

/// What the payer chose on a payment that was not paid.
enum Retry {
    Again,
    Stop,
}

/// The "Not paid" page, then the payer's choice: try again, another method, or
/// leave. The core stays open for as long as they decide.
async fn not_paid<T: Transport, E: FnMut(View)>(
    emit: &mut E,
    inputs: &mut UnboundedReceiver<Input>,
    ctx: &Ctx<'_, T>,
    wizard: &mut Wizard,
    end: &Outcome,
    summary: Option<&PaySummary>,
) -> Retry {
    emit(done_view(
        ctx,
        end,
        summary,
        Some(wizard.has_other_method()),
    ));
    loop {
        match inputs.next().await {
            Some(Input::TryAgain) => {
                wizard.retry();
                return Retry::Again;
            }
            Some(Input::OtherMethod) if wizard.has_other_method() => {
                wizard.other_method();
                return Retry::Again;
            }
            Some(Input::Close | Input::Cancel | Input::Back) | None => return Retry::Stop,
            Some(_) => {}
        }
    }
}

/// Runs one checkout to its end. `emit` receives every [`View`]; `inputs`
/// delivers the payer's taps. Never panics, never logs, never returns an error:
/// every end is an [`Outcome`].
pub async fn run<T, C, S, J, E>(
    opts: Options,
    transport: &T,
    clock: &C,
    store: &S,
    jitter: &J,
    mut inputs: UnboundedReceiver<Input>,
    mut emit: E,
) -> Outcome
where
    T: Transport,
    C: Clock,
    S: Store,
    J: Jitter,
    E: FnMut(View),
{
    let words = Words::new(Locale::parse(opts.locale.as_deref()), opts.strings.clone());
    let unavailable = |emit: &mut E, words: &Words, code: &str| {
        emit(View::Done {
            status: "unavailable",
            chrome: None,
            title: words.text("error.title", &[]),
            body: words.text(code, &[]),
            rows: Vec::new(),
            provider_said_label: None,
            provider_reason: None,
            support_text: None,
            accent: None,
            primary: ActionView {
                label: words.text("close", &[]),
                action: "done",
            },
            secondary: None,
            auto_close: false,
            is_final: true,
        });
        Outcome::Unavailable {
            code: code.to_owned(),
        }
    };

    if !(opts.base_url.starts_with("https://")
        || (opts.allow_insecure && opts.base_url.starts_with("http://")))
    {
        return unavailable(&mut emit, &words, "error.insecure");
    }
    let Some(session_secret) = session_secret_of(&opts.session_url) else {
        return unavailable(&mut emit, &words, "error.missing_secret");
    };
    let checkout_base = opts
        .checkout_base_url
        .clone()
        .or_else(|| origin_of(&opts.session_url));
    let page: PageConfig = config::resolve(transport, clock, store, checkout_base.as_deref()).await;
    if page.mobile == config::MobilePresentation::InApp {
        return Outcome::UseInApp;
    }
    emit(View::Loading {
        text: words.text("state.loading", &[]),
    });

    let api = Api {
        transport,
        base_url: &opts.base_url,
        key: &opts.publishable_key,
    };
    let session: Session = match api.read_session(session_secret).await {
        Ok(s) => s,
        Err(e) => return unavailable(&mut emit, &words, error_key(&e)),
    };
    let sid = session.id.clone();
    let mut intent = session.payment_intent.clone();
    let Some(intent_secret) = intent.client_secret.clone() else {
        return unavailable(&mut emit, &words, "error.unexpected");
    };

    if session.status == "expired" {
        return unavailable(&mut emit, &words, "error.expired");
    }
    let merchant = session
        .merchant
        .as_ref()
        .and_then(|m| m.name.clone())
        .filter(|n| !n.is_empty())
        .or_else(|| page.branding.display_name.clone());
    let amount_text = format_amount(intent.amount, &intent.currency, words.locale().french);
    let logo = match page.branding.logo_url.as_deref() {
        Some(url) => config::fetch_logo(transport, url, opts.allow_insecure).await,
        None => None,
    };
    let chrome = chrome_of(
        &words,
        merchant.as_deref(),
        intent.description.clone().filter(|d| !d.is_empty()),
        &amount_text,
        page.branding.primary_color.clone(),
        logo.map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
    );
    let ctx = Ctx {
        api,
        accent: page.branding.primary_color.clone(),
        support: page.branding.support_contact.clone(),
        chrome: Some(chrome.clone()),
        ussd_amount: amount_text.clone(),
        paid_message: opts.paid_message.clone().filter(|m| !m.trim().is_empty()),
        amount_text: amount_text.clone(),
        words,
    };

    // A reload on a payment that already moved resumes where it is.
    if let Some(end) = settled(&sid, &intent) {
        return finish(&mut emit, &ctx, &end, None);
    }
    if intent
        .next_action
        .as_ref()
        .is_some_and(|a| a.kind == "redirect_to_url")
    {
        return unavailable(&mut emit, &ctx.words, "error.redirect_unsupported");
    }
    // The payment was already sent (a reload on a processing intent): wait, no form.
    let mut resumed = intent.status == "processing";

    let allowed = config::narrow_allowed_methods(
        opts.allowed_methods.as_deref(),
        page.allowed_methods.as_deref(),
    );
    let choices = rails::choices(session.rails.as_deref().unwrap_or(&[]), allowed.as_deref());

    let mut wizard: Option<Wizard> = (!resumed).then(|| {
        let remembered = if page.page_memory {
            choices
                .supported
                .iter()
                .filter_map(|r| Some((r.code.clone(), recall(store, &r.code, clock.now_unix())?)))
                .collect()
        } else {
            BTreeMap::new()
        };
        Wizard::new(WizardSetup {
            words: ctx.words.clone(),
            amount_text: amount_text.clone(),
            chrome: chrome.clone(),
            memory: page.page_memory,
            has_record: has_record(store),
            remembered,
            registry: opts.countries,
            supported: &choices.supported,
            unsupported: &choices.unsupported,
        })
    });
    let mut summary: Option<PaySummary> = None;

    'attempt: loop {
        if !std::mem::take(&mut resumed)
            && let Some(wizard) = wizard.as_mut()
        {
            let mut redraw = true;
            loop {
                if redraw {
                    emit(wizard.view(clock.now_unix()));
                }
                redraw = true;

                let step = match inputs.next().await {
                    None => Step::Leave,
                    Some(input) => wizard.handle(input, clock.now_unix()),
                };
                match step {
                    Step::Show => {}
                    Step::Quiet => redraw = false,
                    Step::Leave => {
                        let end = Outcome::Dismissed {
                            session_id: sid,
                            payment_intent_id: intent.id,
                            confirm_sent: false,
                            stage: DismissStage::BeforePay,
                        };
                        return finish(&mut emit, &ctx, &end, None);
                    }
                    Step::Pay(payment) => {
                        emit(View::Confirming {
                            text: ctx.words.text("state.confirming", &[]),
                            chrome: ctx.chrome.clone(),
                        });
                        match ctx
                            .api
                            .confirm_fields(&intent_secret, &payment.rail, &payment.fields)
                            .await
                        {
                            Ok(updated) => {
                                // Written or cleared only after the server took the number.
                                if page.page_memory
                                    && let Some(canonical) = payment.phone.as_deref()
                                {
                                    if payment.remember {
                                        let record = serde_json::json!({
                                            "msisdn": canonical, "rail_code": payment.rail, "remembered_at": clock.now_unix()
                                        });
                                        store.put(REMEMBER_KEY, &record.to_string());
                                    } else {
                                        store.remove(REMEMBER_KEY);
                                    }
                                }
                                if let Some(redirect) = updated
                                    .next_action
                                    .as_ref()
                                    .filter(|a| a.kind == "redirect_to_url")
                                {
                                    // The bank asks to confirm the card: its page opens
                                    // inside the sheet. Any other redirect has no page here.
                                    let gate = redirect.redirect_to_url.as_ref().and_then(|r| {
                                        BankGate::new(
                                            &r.url,
                                            r.return_url.as_deref()?,
                                            opts.allow_insecure,
                                        )
                                    });
                                    let (Some(gate), Some(back)) = (
                                        gate,
                                        redirect
                                            .redirect_to_url
                                            .as_ref()
                                            .and_then(|r| r.return_url.clone()),
                                    ) else {
                                        return unavailable(
                                            &mut emit,
                                            &ctx.words,
                                            "error.redirect_unsupported",
                                        );
                                    };
                                    if let BankEnd::Left = bank_step(
                                        &mut emit,
                                        &mut inputs,
                                        &ctx,
                                        gate,
                                        &back,
                                        opts.allow_insecure,
                                    )
                                    .await
                                    {
                                        let end = Outcome::Dismissed {
                                            session_id: sid,
                                            payment_intent_id: updated.id,
                                            confirm_sent: true,
                                            stage: DismissStage::Waiting,
                                        };
                                        return finish(
                                            &mut emit,
                                            &ctx,
                                            &end,
                                            Some(&payment.summary),
                                        );
                                    }
                                }
                                summary = Some(payment.summary);
                                intent = updated;
                                break;
                            }
                            Err(ApiError::Declined) => {
                                // The server already failed the charge; the intent says why.
                                let reread = ctx.api.read_intent(&intent_secret).await;
                                let end = match reread.ok().and_then(|r| settled(&sid, &r)) {
                                    Some(end) => end,
                                    None => Outcome::Failed {
                                        session_id: sid.clone(),
                                        payment_intent_id: intent.id.clone(),
                                        code: "unknown".to_owned(),
                                        provider_message: None,
                                    },
                                };
                                if !matches!(end, Outcome::Failed { .. }) {
                                    return finish(&mut emit, &ctx, &end, Some(&payment.summary));
                                }
                                match not_paid(
                                    &mut emit,
                                    &mut inputs,
                                    &ctx,
                                    wizard,
                                    &end,
                                    Some(&payment.summary),
                                )
                                .await
                                {
                                    Retry::Again => {
                                        redraw = true;
                                        continue;
                                    }
                                    Retry::Stop => return end,
                                }
                            }
                            Err(other) => {
                                wizard.fail_on_review(ctx.words.text(error_key(&other), &[]));
                            }
                        }
                    }
                }
            }
        }

        // Waiting: the plugin's only network loop.
        if let Some(end) = settled(&sid, &intent) {
            return finish(&mut emit, &ctx, &end, summary.as_ref());
        }
        let started = clock.now_unix();
        let budget = opts.poll_budget.as_secs();
        let seconds_left =
            |clock: &C| budget.saturating_sub((clock.now_unix() - started).max(0) as u64);
        let mut stopping = false;
        emit(ctx.waiting_view(summary.as_ref(), seconds_left(clock), stopping));
        let mut elapsed = Duration::ZERO;
        loop {
            match ctx.api.read_intent(&intent_secret).await {
                Ok(fresh) => {
                    if let Some(end) = settled(&sid, &fresh) {
                        if matches!(end, Outcome::Failed { .. })
                            && let Some(wizard) = wizard.as_mut()
                        {
                            match not_paid(
                                &mut emit,
                                &mut inputs,
                                &ctx,
                                wizard,
                                &end,
                                summary.as_ref(),
                            )
                            .await
                            {
                                Retry::Again => continue 'attempt,
                                Retry::Stop => return end,
                            }
                        }
                        return finish(&mut emit, &ctx, &end, summary.as_ref());
                    }
                    intent = fresh;
                }
                Err(ApiError::NotFound) => {
                    return unavailable(&mut emit, &ctx.words, "error.session_not_found");
                }
                // The payment is in flight and this read learnt nothing: keep waiting.
                Err(_) => {}
            }
            let remaining = opts.poll_budget.saturating_sub(elapsed);
            if remaining.is_zero() {
                let end = Outcome::TimedOut {
                    session_id: sid,
                    payment_intent_id: intent.id,
                };
                return finish(&mut emit, &ctx, &end, summary.as_ref());
            }
            let factor = 0.75 + jitter.next().clamp(0.0, 1.0) * 0.5;
            let delay = opts.poll_interval.mul_f64(factor).min(remaining);
            let mut sleep = Box::pin(clock.sleep(delay));
            // One wait between two reads. A tick, a question or its answer
            // redraws the page and goes on waiting: nothing here reads the network.
            loop {
                match select(inputs.next(), sleep.as_mut()).await {
                    Either::Left((None | Some(Input::Close | Input::StopWaiting), _)) => {
                        let end = Outcome::Dismissed {
                            session_id: sid,
                            payment_intent_id: intent.id,
                            confirm_sent: true,
                            stage: DismissStage::Waiting,
                        };
                        return finish(&mut emit, &ctx, &end, summary.as_ref());
                    }
                    Either::Left((Some(Input::Cancel | Input::Back), _)) => {
                        stopping = true;
                        emit(ctx.waiting_view(summary.as_ref(), seconds_left(clock), stopping));
                    }
                    Either::Left((Some(Input::KeepWaiting), _)) => {
                        stopping = false;
                        emit(ctx.waiting_view(summary.as_ref(), seconds_left(clock), stopping));
                    }
                    Either::Left((Some(Input::Tick), _)) => {
                        emit(ctx.waiting_view(summary.as_ref(), seconds_left(clock), stopping));
                    }
                    Either::Left((Some(_), _)) => {}
                    Either::Right(_) => {
                        elapsed += delay;
                        break;
                    }
                }
            }
        }
    }
}

/// The result page of `end`. `retry` is `Some` on a payment that was not paid
/// and may be tried again: whether another method exists to choose.
fn done_view<T: Transport>(
    ctx: &Ctx<'_, T>,
    end: &Outcome,
    summary: Option<&PaySummary>,
    retry: Option<bool>,
) -> View {
    let w = &ctx.words;
    let (status, title, body, said) = match end {
        Outcome::Succeeded { .. } => (
            "succeeded",
            w.text("outcome.succeeded_title", &[]),
            match (
                &ctx.paid_message,
                ctx.chrome.as_ref().map(|c| c.merchant.as_str()),
            ) {
                (Some(own), _) => own.clone(),
                (None, Some(m)) if !m.is_empty() => w.text(
                    "outcome.succeeded_body",
                    &[("merchant", m), ("amount", &ctx.amount_text)],
                ),
                _ => w.text(
                    "outcome.succeeded_body_unnamed",
                    &[("amount", &ctx.amount_text)],
                ),
            },
            None,
        ),
        Outcome::Failed {
            code,
            provider_message,
            ..
        } => {
            // Money is short on a number or on a card: name the one that was tried.
            let noun = match summary {
                Some(s) if s.phone.is_some() => ".number",
                Some(s) if s.detail.is_some() => ".card",
                _ => "",
            };
            let key = format!("failure.{code}");
            let mut body = w
                .find(&format!("{key}{noun}"), &[])
                .unwrap_or_else(|| w.text(&key, &[]));
            if body == key {
                body = w.text("failure.unknown", &[]);
            }
            (
                "failed",
                w.text("outcome.failed_title", &[]),
                format!("{body} {}", w.text("outcome.failed_note", &[])),
                provider_message.clone(),
            )
        }
        Outcome::Canceled { .. } => (
            "canceled",
            w.text("outcome.canceled_title", &[]),
            w.text("outcome.canceled_body", &[]),
            None,
        ),
        Outcome::TimedOut { .. } => (
            "timedOut",
            w.text("outcome.timed_out_title", &[]),
            w.text("outcome.timed_out_body", &[]),
            None,
        ),
        Outcome::Dismissed { confirm_sent, .. } => (
            "dismissed",
            w.text("outcome.canceled_title", &[]),
            if *confirm_sent {
                w.text("state.waiting_closing", &[])
            } else {
                w.text("outcome.canceled_body", &[])
            },
            None,
        ),
        Outcome::UseInApp => ("unavailable", String::new(), String::new(), None),
        Outcome::Unavailable { code } => (
            "unavailable",
            w.text("error.title", &[]),
            w.text(code, &[]),
            None,
        ),
    };
    let mut rows = Vec::new();
    match end {
        Outcome::Succeeded {
            payment_intent_id, ..
        } => {
            if let Some(s) = summary {
                rows.push(ListRow {
                    tile: Some(s.tile.clone()),
                    label: w.text("done.paid_with", &[]),
                    value: s.method_label.clone(),
                    trailing: Trailing::None,
                });
            }
            rows.push(ListRow {
                tile: Some(TileView::glyph("receipt")),
                label: w.text("done.reference", &[]),
                value: reference_of(payment_intent_id),
                trailing: Trailing::None,
            });
        }
        Outcome::Failed { .. } => {
            if let Some(s) = summary {
                rows.push(ListRow {
                    tile: Some(s.tile.clone()),
                    label: w.text("done.tried_with", &[]),
                    value: s.method_label.clone(),
                    trailing: Trailing::None,
                });
                if let Some((label, value)) = &s.detail {
                    rows.push(ListRow {
                        tile: Some(TileView::glyph(if s.phone.is_some() {
                            "phone"
                        } else {
                            "card"
                        })),
                        label: label.clone(),
                        value: value.clone(),
                        trailing: Trailing::None,
                    });
                }
            }
        }
        _ => {}
    }
    let (primary, secondary) = match (status, retry) {
        ("failed", Some(other)) => (
            ActionView {
                label: w.text("done.try_again", &[]),
                action: "tryAgain",
            },
            other.then(|| ActionView {
                label: w.text("done.other_method", &[]),
                action: "otherMethod",
            }),
        ),
        ("succeeded", _) => (
            ActionView {
                label: w.text("done", &[]),
                action: "done",
            },
            None,
        ),
        _ => (
            ActionView {
                label: w.text("close", &[]),
                action: "done",
            },
            None,
        ),
    };
    View::Done {
        status,
        chrome: ctx.chrome.clone(),
        title,
        body,
        rows,
        provider_said_label: said.is_some().then(|| w.text("outcome.provider_said", &[])),
        provider_reason: said,
        support_text: (status == "failed" || status == "timedOut")
            .then(|| {
                ctx.support
                    .as_deref()
                    .map(|c| w.text("support", &[("contact", c)]))
            })
            .flatten(),
        accent: ctx.accent.clone(),
        primary,
        secondary,
        auto_close: matches!(
            end,
            Outcome::Dismissed {
                confirm_sent: false,
                ..
            }
        ),
        is_final: retry.is_none(),
    }
}

/// Emits the closing view for `end` and hands `end` back.
fn finish<T: Transport, E: FnMut(View)>(
    emit: &mut E,
    ctx: &Ctx<'_, T>,
    end: &Outcome,
    summary: Option<&PaySummary>,
) -> Outcome {
    if !matches!(end, Outcome::UseInApp) {
        emit(done_view(ctx, end, summary, None));
    }
    end.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_and_secret_come_from_the_session_url() {
        let url = "https://pay.example/c/cs_1?key=pk#cs_1_secret_abc";
        assert_eq!(origin_of(url).as_deref(), Some("https://pay.example"));
        assert_eq!(session_secret_of(url), Some("cs_1_secret_abc"));
        assert_eq!(session_secret_of("https://pay.example/c/cs_1"), None);
        assert_eq!(session_secret_of("https://x/#nope"), None);
    }

    #[test]
    fn a_provider_reason_is_one_clean_bounded_line() {
        assert_eq!(
            provider_reason(Some("  a\n\tb\u{7} ")).as_deref(),
            Some("a b")
        );
        assert_eq!(provider_reason(Some("   ")), None);
        let long = "x".repeat(500);
        assert_eq!(
            provider_reason(Some(&long)).map(|s| s.chars().count()),
            Some(300)
        );
    }
}

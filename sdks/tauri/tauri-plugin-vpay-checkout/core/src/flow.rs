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
use futures_util::future::{Either, select};
use futures_util::{StreamExt as _, pin_mut};
use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError, secret_id};
use crate::config::{self, PageConfig};
use crate::i18n::{Locale, Words};
use crate::model::{Intent, Session};
use crate::money::format_amount;
use crate::msisdn;
use crate::rails::{self, Unsupported};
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

/// What the payer did.
#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Input {
    /// A rail chip was tapped.
    Select { rail: String },
    /// Pay was tapped. `phone` is raw; the core validates it.
    Submit {
        rail: String,
        phone: String,
        #[serde(default)]
        remember: bool,
    },
    /// Close, Back or swipe.
    Close,
}

/// Names the tap, never the number the payer typed.
impl std::fmt::Debug for Input {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Select { rail } => f.debug_struct("Select").field("rail", rail).finish(),
            Self::Submit { rail, .. } => f
                .debug_struct("Submit")
                .field("rail", rail)
                .finish_non_exhaustive(),
            Self::Close => f.write_str("Close"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RailView {
    pub code: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsupportedRailView {
    pub code: String,
    pub label: String,
    pub reason: Unsupported,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RememberView {
    pub label: String,
    pub warning: String,
    pub checked: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadyView {
    pub title: String,
    pub amount_text: String,
    pub description: Option<String>,
    pub test_mode_text: Option<String>,
    pub support_text: Option<String>,
    /// `#rrggbb` from the deployment's `primary_color`.
    pub accent: Option<String>,
    /// PNG or JPEG bytes of the deployment's logo, base64.
    pub logo_base64: Option<String>,
    pub legend: String,
    pub rails: Vec<RailView>,
    pub unsupported: Vec<UnsupportedRailView>,
    pub none_text: Option<String>,
    pub selected_rail: Option<String>,
    pub phone_label: String,
    pub phone_prefix: String,
    pub phone_hint: String,
    /// A remembered number, only when `page_memory` is on and the rail matches.
    pub phone: Option<String>,
    pub remember: Option<RememberView>,
    pub pay_label: String,
    pub close_label: String,
    /// A message for the field or the form, from the last attempt.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoneView {
    /// `succeeded`, `failed`, `canceled`, `timedOut`, `dismissed` or `unavailable`.
    pub status: &'static str,
    pub title: String,
    pub body: String,
    pub provider_said_label: Option<String>,
    pub provider_reason: Option<String>,
    pub support_text: Option<String>,
    pub accent: Option<String>,
    pub done_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum View {
    #[serde(rename_all = "camelCase")]
    Loading {
        text: String,
    },
    Ready(Box<ReadyView>),
    #[serde(rename_all = "camelCase")]
    Confirming {
        text: String,
    },
    #[serde(rename_all = "camelCase")]
    Waiting {
        title: String,
        body: String,
        closing_note: String,
        close_label: String,
        accent: Option<String>,
    },
    Done(Box<DoneView>),
}

/// How a checkout ended. A UI fact: a merchant fulfils from the signed webhook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
    /// The payer closed the sheet. `confirm_sent` says whether a request had
    /// already gone to their phone, in which case the payment may still settle.
    #[serde(rename_all = "camelCase")]
    Dismissed {
        session_id: String,
        payment_intent_id: String,
        confirm_sent: bool,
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
        emit(View::Done(Box::new(DoneView {
            status: "unavailable",
            title: words.text("error.title", &[]),
            body: words.text(code, &[]),
            provider_said_label: None,
            provider_reason: None,
            support_text: None,
            accent: None,
            done_label: words.text("close", &[]),
        })));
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
    let ctx = Ctx {
        api,
        words,
        accent: page.branding.primary_color.clone(),
        support: page.branding.support_contact.clone(),
    };
    let sid = session.id.clone();
    let mut intent = session.payment_intent.clone();
    let Some(intent_secret) = intent.client_secret.clone() else {
        return unavailable(&mut emit, &ctx.words, "error.unexpected");
    };

    if session.status == "expired" {
        return unavailable(&mut emit, &ctx.words, "error.expired");
    }
    let merchant = session
        .merchant
        .as_ref()
        .and_then(|m| m.name.clone())
        .filter(|n| !n.is_empty())
        .or_else(|| page.branding.display_name.clone());
    let amount_text = format_amount(intent.amount, &intent.currency, ctx.words.locale().french);

    // A reload on a payment that already moved resumes where it is.
    if let Some(end) = settled(&sid, &intent) {
        return finish(&mut emit, &ctx, &end, merchant.as_deref(), &amount_text);
    }
    if intent
        .next_action
        .as_ref()
        .is_some_and(|a| a.kind == "redirect_to_url")
    {
        return unavailable(&mut emit, &ctx.words, "error.redirect_unsupported");
    }
    let mut confirm_sent = intent.status == "processing";

    let allowed = config::narrow_allowed_methods(
        opts.allowed_methods.as_deref(),
        page.allowed_methods.as_deref(),
    );
    let choices = rails::choices(session.rails.as_deref().unwrap_or(&[]), allowed.as_deref());

    if !confirm_sent {
        let logo = match page.branding.logo_url.as_deref() {
            Some(url) => config::fetch_logo(transport, url, opts.allow_insecure).await,
            None => None,
        };
        let logo_base64 = logo.map(|b| base64::engine::general_purpose::STANDARD.encode(b));
        let rail_views: Vec<RailView> = choices
            .supported
            .iter()
            .map(|r| RailView {
                code: r.code.clone(),
                label: ctx
                    .words
                    .rail_label(&r.code, r.display_name.as_ref().map(|d| (&d.en, &d.fr))),
            })
            .collect();
        let unsupported: Vec<UnsupportedRailView> = choices
            .unsupported
            .iter()
            .map(|(r, why)| {
                let label = ctx
                    .words
                    .rail_label(&r.code, r.display_name.as_ref().map(|d| (&d.en, &d.fr)));
                let text = ctx.words.text("rail.unsupported", &[("rail", &label)]);
                UnsupportedRailView {
                    code: r.code.clone(),
                    label,
                    reason: *why,
                    text,
                }
            })
            .collect();
        let mut selected = (rail_views.len() == 1).then(|| rail_views[0].code.clone());
        let title = match merchant.as_deref() {
            Some(m) => ctx.words.text("title.pay_to", &[("merchant", m)]),
            None => ctx.words.text("title.pay_to_unnamed", &[]),
        };
        let support_text = ctx
            .support
            .as_deref()
            .map(|c| ctx.words.text("support", &[("contact", c)]));
        let mut problem: Option<String> = None;
        let mut remember_checked = page.page_memory && has_record(store);

        loop {
            let phone = selected
                .as_deref()
                .filter(|_| page.page_memory)
                .and_then(|r| recall(store, r, clock.now_unix()))
                .map(|m| msisdn::display(&m));
            emit(View::Ready(Box::new(ReadyView {
                title: title.clone(),
                amount_text: amount_text.clone(),
                description: intent.description.clone().filter(|d| !d.is_empty()),
                test_mode_text: (!session.livemode).then(|| ctx.words.text("testmode", &[])),
                support_text: support_text.clone(),
                accent: ctx.accent.clone(),
                logo_base64: logo_base64.clone(),
                legend: ctx.words.text("rail.legend", &[]),
                rails: rail_views.clone(),
                unsupported: unsupported.clone(),
                none_text: rail_views
                    .is_empty()
                    .then(|| ctx.words.text("rail.none", &[])),
                selected_rail: selected.clone(),
                phone_label: ctx.words.text("msisdn.label", &[]),
                phone_prefix: ctx.words.text("msisdn.prefix", &[]),
                phone_hint: ctx.words.text("msisdn.hint", &[]),
                phone,
                remember: page.page_memory.then(|| RememberView {
                    label: ctx.words.text("memory.remember", &[]),
                    warning: ctx.words.text("memory.warning", &[]),
                    checked: remember_checked,
                }),
                pay_label: ctx.words.text("pay", &[("amount", &amount_text)]),
                close_label: ctx.words.text("close", &[]),
                problem: problem.take(),
            })));

            match inputs.next().await {
                None | Some(Input::Close) => {
                    let end = Outcome::Dismissed {
                        session_id: sid,
                        payment_intent_id: intent.id,
                        confirm_sent: false,
                    };
                    return finish(&mut emit, &ctx, &end, merchant.as_deref(), &amount_text);
                }
                Some(Input::Select { rail }) => {
                    if rail_views.iter().any(|r| r.code == rail) {
                        selected = Some(rail);
                    }
                }
                Some(Input::Submit {
                    rail,
                    phone,
                    remember,
                }) => {
                    remember_checked = remember;
                    if !rail_views.iter().any(|r| r.code == rail) {
                        problem = Some(ctx.words.text("rail.none", &[]));
                        continue;
                    }
                    selected = Some(rail.clone());
                    let Some(canonical) = msisdn::normalize(&phone) else {
                        problem = Some(ctx.words.text("msisdn.invalid", &[]));
                        continue;
                    };
                    emit(View::Confirming {
                        text: ctx.words.text("state.confirming", &[]),
                    });
                    match ctx.api.confirm(&intent_secret, &rail, &canonical).await {
                        Ok(updated) => {
                            // Written or cleared only after the server took the number.
                            if page.page_memory {
                                if remember {
                                    let record = serde_json::json!({
                                        "msisdn": canonical, "rail_code": rail, "remembered_at": clock.now_unix()
                                    });
                                    store.put(REMEMBER_KEY, &record.to_string());
                                } else {
                                    store.remove(REMEMBER_KEY);
                                }
                            }
                            if updated
                                .next_action
                                .as_ref()
                                .is_some_and(|a| a.kind == "redirect_to_url")
                            {
                                return unavailable(
                                    &mut emit,
                                    &ctx.words,
                                    "error.redirect_unsupported",
                                );
                            }
                            confirm_sent = true;
                            intent = updated;
                            break;
                        }
                        Err(ApiError::Declined) => {
                            // The server already failed the charge; the intent says why.
                            if let Ok(reread) = ctx.api.read_intent(&intent_secret).await
                                && let Some(end) = settled(&sid, &reread)
                            {
                                return finish(
                                    &mut emit,
                                    &ctx,
                                    &end,
                                    merchant.as_deref(),
                                    &amount_text,
                                );
                            }
                            let end = Outcome::Failed {
                                session_id: sid,
                                payment_intent_id: intent.id,
                                code: "unknown".to_owned(),
                                provider_message: None,
                            };
                            return finish(
                                &mut emit,
                                &ctx,
                                &end,
                                merchant.as_deref(),
                                &amount_text,
                            );
                        }
                        Err(other) => {
                            problem = Some(ctx.words.text(error_key(&other), &[]));
                        }
                    }
                }
            }
        }
    }

    // Waiting: the plugin's only network loop.
    if let Some(end) = settled(&sid, &intent) {
        return finish(&mut emit, &ctx, &end, merchant.as_deref(), &amount_text);
    }
    emit(View::Waiting {
        title: ctx.words.text("state.waiting_title", &[]),
        body: ctx
            .words
            .text("state.waiting_body", &[("amount", &amount_text)]),
        closing_note: ctx.words.text("state.waiting_closing", &[]),
        close_label: ctx.words.text("close", &[]),
        accent: ctx.accent.clone(),
    });
    let mut elapsed = Duration::ZERO;
    loop {
        match ctx.api.read_intent(&intent_secret).await {
            Ok(fresh) => {
                if let Some(end) = settled(&sid, &fresh) {
                    return finish(&mut emit, &ctx, &end, merchant.as_deref(), &amount_text);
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
            return finish(&mut emit, &ctx, &end, merchant.as_deref(), &amount_text);
        }
        let factor = 0.75 + jitter.next().clamp(0.0, 1.0) * 0.5;
        let delay = opts.poll_interval.mul_f64(factor).min(remaining);
        let sleep = clock.sleep(delay);
        let input = inputs.next();
        pin_mut!(sleep, input);
        match select(input, sleep).await {
            Either::Left((None | Some(Input::Close), _)) => {
                let end = Outcome::Dismissed {
                    session_id: sid,
                    payment_intent_id: intent.id,
                    confirm_sent,
                };
                return finish(&mut emit, &ctx, &end, merchant.as_deref(), &amount_text);
            }
            Either::Left((Some(_), _)) => {}
            Either::Right(_) => elapsed += delay,
        }
    }
}

/// Emits the closing view for `end` and hands `end` back.
fn finish<T: Transport, E: FnMut(View)>(
    emit: &mut E,
    ctx: &Ctx<'_, T>,
    end: &Outcome,
    merchant: Option<&str>,
    amount: &str,
) -> Outcome {
    let w = &ctx.words;
    let (status, title, body, said) = match end {
        Outcome::Succeeded { .. } => (
            "succeeded",
            w.text("outcome.succeeded_title", &[]),
            match merchant {
                Some(m) => w.text(
                    "outcome.succeeded_body",
                    &[("merchant", m), ("amount", amount)],
                ),
                None => w.text("outcome.succeeded_body_unnamed", &[("amount", amount)]),
            },
            None,
        ),
        Outcome::Failed {
            code,
            provider_message,
            ..
        } => {
            let key = format!("failure.{code}");
            let mut body = w.text(&key, &[]);
            if body == key {
                body = w.text("failure.unknown", &[]);
            }
            (
                "failed",
                w.text("outcome.failed_title", &[]),
                body,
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
        Outcome::UseInApp => return end.clone(),
        Outcome::Unavailable { code } => (
            "unavailable",
            w.text("error.title", &[]),
            w.text(code, &[]),
            None,
        ),
    };
    emit(View::Done(Box::new(DoneView {
        status,
        title,
        body,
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
        done_label: w.text("done", &[]),
    })));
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

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The checkout driven against a fake vpay: scripted responses, a clock that
//! never really sleeps, and the payer's taps pushed through a channel.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_executor::block_on;
use vpay_checkout_core::transport::{
    Clock, HttpResponse, Jitter, MemoryStore, Store, Transport, TransportError,
};
use vpay_checkout_core::{Input, Options, Outcome, View, run};

const SESSION_URL: &str = "https://pay.example/c/cs_1?key=pk#cs_1_secret_s3cret";
const PI_SECRET: &str = "pi_1_secret_pi3cret";

type Reply = Result<(u16, String), TransportError>;

#[derive(Default)]
struct FakeVpay {
    polls: Mutex<VecDeque<Reply>>,
    session: Mutex<String>,
    config: Mutex<Option<String>>,
    confirm: Mutex<Option<Reply>>,
    log: Mutex<Vec<(String, String, String)>>,
}

impl FakeVpay {
    fn requests(&self) -> Vec<(String, String, String)> {
        self.log.lock().unwrap().clone()
    }
}

fn ok(body: String) -> Reply {
    Ok((200, body))
}

impl Transport for FakeVpay {
    async fn get(&self, url: &str, _max: usize) -> Result<HttpResponse, TransportError> {
        self.log
            .lock()
            .unwrap()
            .push(("GET".into(), url.into(), String::new()));
        let reply: Reply = if url.contains("/.well-known/vpay-checkout") {
            match self.config.lock().unwrap().clone() {
                Some(c) => ok(c),
                None => Ok((404, String::new())),
            }
        } else if url.contains("/v1/browser/checkout/sessions/") {
            ok(self.session.lock().unwrap().clone())
        } else if url.contains("/v1/browser/payment_intents/pi_1") {
            let mut polls = self.polls.lock().unwrap();
            if polls.len() > 1 {
                polls.pop_front().unwrap()
            } else {
                polls.front().cloned().unwrap()
            }
        } else {
            Ok((404, String::new()))
        };
        reply.map(|(status, body)| HttpResponse {
            status,
            body: body.into_bytes(),
        })
    }

    async fn post_form(&self, url: &str, body: String) -> Result<HttpResponse, TransportError> {
        self.log
            .lock()
            .unwrap()
            .push(("POST".into(), url.into(), body));
        self.confirm
            .lock()
            .unwrap()
            .clone()
            .unwrap()
            .map(|(status, body)| HttpResponse {
                status,
                body: body.into_bytes(),
            })
    }
}

struct FakeClock(Mutex<Vec<Duration>>);
impl Clock for FakeClock {
    fn now_unix(&self) -> i64 {
        1_800_000_000
    }
    async fn sleep(&self, d: Duration) {
        self.0.lock().unwrap().push(d);
    }
}

struct Half;
impl Jitter for Half {
    fn next(&self) -> f64 {
        0.5
    }
}

fn intent(status: &str, error: Option<(&str, &str)>) -> String {
    let err = match error {
        Some((c, m)) => format!(r#"{{"code":"{c}","message":"{m}"}}"#),
        None => "null".into(),
    };
    format!(
        r#"{{"id":"pi_1","object":"payment_intent","amount":12000,"currency":"xaf","status":"{status}",
        "description":"Two coffees","next_action":null,"last_payment_error":{err},"client_secret":"{PI_SECRET}"}}"#
    )
}

fn session(rails: &str, intent_json: &str) -> String {
    format!(
        r#"{{"id":"cs_1","object":"checkout.session","status":"open","livemode":false,
        "merchant":{{"name":"Acme"}},"rails":{rails},"payment_intent":{intent_json}}}"#
    )
}

const MTN: &str = r#"{"code":"mtn_momo","flow":"push","label_key":"rail.mtn_momo","icon_url":"https://api.example/icons/mtn.png","fields":[{"name":"msisdn","type":"phone"}]}"#;
const ORANGE_PUSH: &str = r#"{"code":"orange_money","flow":"push","label_key":"rail.orange_money","fields":[{"name":"msisdn","type":"phone"}]}"#;
const CARD: &str = r#"{"code":"card","flow":"push","label_key":"rail.card","fields":[{"name":"number","type":"card_number"},{"name":"expiry","type":"expiry"},{"name":"cvc","type":"cvc"}]}"#;
const ORANGE: &str =
    r#"{"code":"orange_money","flow":"redirect","label_key":"rail.orange_money","fields":[]}"#;

fn fake(rails: &str) -> FakeVpay {
    let f = FakeVpay::default();
    *f.session.lock().unwrap() = session(rails, &intent("requires_payment_method", None));
    f.polls
        .lock()
        .unwrap()
        .push_back(ok(intent("processing", None)));
    f
}

struct Run {
    outcome: Outcome,
    views: Vec<serde_json::Value>,
    store: MemoryStore,
}

fn drive(vpay: &FakeVpay, taps: Vec<Input>, tweak: impl FnOnce(&mut Options)) -> Run {
    let (tx, rx): (UnboundedSender<Input>, _) = unbounded();
    for t in taps {
        tx.unbounded_send(t).unwrap();
    }
    // The sender stays alive for the whole run, like a real host's: a wait ends
    // by a terminal state, the budget, or an explicit `Close`.
    let _held = tx;
    let mut opts = Options::new("https://api.example", "pk_test_1", SESSION_URL);
    tweak(&mut opts);
    let clock = FakeClock(Mutex::new(vec![]));
    let store = MemoryStore::default();
    let mut views = vec![];
    let outcome = block_on(run(opts, vpay, &clock, &store, &Half, rx, |v: View| {
        views.push(serde_json::to_value(&v).unwrap())
    }));
    Run {
        outcome,
        views,
        store,
    }
}

/// The taps of a payer on the only method: type the number, Next, Pay.
fn pay_with(phone: &str) -> Vec<Input> {
    vec![
        Input::SetField {
            value: phone.into(),
        },
        Input::Next,
        Input::Pay,
    ]
}

fn then(mut taps: Vec<Input>, more: Vec<Input>) -> Vec<Input> {
    taps.extend(more);
    taps
}

fn kinds(r: &Run) -> Vec<String> {
    r.views
        .iter()
        .map(|v| v["kind"].as_str().unwrap().to_owned())
        .collect()
}

fn dismissed(confirm_sent: bool) -> Outcome {
    Outcome::Dismissed {
        session_id: "cs_1".into(),
        payment_intent_id: "pi_1".into(),
        confirm_sent,
    }
}

#[test]
fn a_payment_that_settles_succeeds_and_confirms_with_the_canonical_number() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent("processing", None)));
        p.push_back(ok(intent("succeeded", None)));
    }
    let r = drive(&v, pay_with("+237 6 71 23 45 67"), |_| {});
    assert_eq!(
        r.outcome,
        Outcome::Succeeded {
            session_id: "cs_1".into(),
            payment_intent_id: "pi_1".into()
        }
    );
    assert_eq!(
        kinds(&r),
        [
            "loading",
            "field",
            "review",
            "confirming",
            "waiting",
            "done"
        ]
    );
    let post = v
        .requests()
        .into_iter()
        .find(|(m, ..)| m == "POST")
        .unwrap();
    assert!(post.1.ends_with("/v1/browser/payment_intents/pi_1/confirm"));
    // vpay's form decoder reads a bare `[` as structure and a `%5B` as part of
    // a name (docs/flows/errors.md; `vpay_api::form`), so the structural
    // brackets must go out literal. Percent-encoded, vpay answers 400
    // `payment_method_data[type]` missing: found against a real server.
    assert!(post.2.contains("&payment_method_data[type]=mtn_momo"));
    assert!(
        post.2
            .contains("&payment_method_data[mtn_momo][msisdn]=237671234567")
    );
    assert!(!post.2.contains("%5B"), "no structural bracket is encoded");
    assert!(post.2.contains(&format!("client_secret={PI_SECRET}")));
}

#[test]
fn an_invalid_number_never_reaches_the_api() {
    let v = fake(&format!("[{MTN}]"));
    let r = drive(
        &v,
        vec![
            Input::SetField {
                value: "12345".into(),
            },
            Input::Next,
            Input::Pay,
            Input::Close,
        ],
        |_| {},
    );
    assert!(!v.requests().iter().any(|(m, ..)| m == "POST"));
    assert_eq!(kinds(&r), ["loading", "field", "field", "field", "done"]);
    let refused = &r.views[2];
    assert!(
        refused["field"]["error"]
            .as_str()
            .unwrap()
            .contains("Cameroon mobile number")
    );
    assert_eq!(r.outcome, dismissed(false));
}

#[test]
fn a_payer_who_has_several_methods_chooses_one_then_fills_its_pages() {
    let v = fake(&format!("[{MTN},{ORANGE_PUSH}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(
        &v,
        then(
            vec![Input::SelectMethod {
                code: "orange_money".into(),
            }],
            then(pay_with("671234567"), vec![Input::Close]),
        ),
        |_| {},
    );
    assert_eq!(
        kinds(&r),
        [
            "loading",
            "chooseMethod",
            "field",
            "review",
            "confirming",
            "waiting",
            "done"
        ]
    );
    let choose = &r.views[1];
    assert_eq!(choose["methods"].as_array().unwrap().len(), 2);
    assert_eq!(
        choose["methods"][0]["iconUrl"],
        "https://api.example/icons/mtn.png"
    );
    assert_eq!(choose["methods"][0]["kind"], "mobile_money");
    let post = v
        .requests()
        .into_iter()
        .find(|(m, ..)| m == "POST")
        .unwrap();
    assert!(post.2.contains("payment_method_data[type]=orange_money"));
    assert!(
        post.2
            .contains("payment_method_data[orange_money][msisdn]=237671234567")
    );
    assert_eq!(r.outcome, dismissed(true));
}

#[test]
fn backing_out_of_the_first_page_of_the_only_method_closes_without_a_request() {
    let v = fake(&format!("[{MTN}]"));
    let r = drive(&v, vec![Input::Back], |_| {});
    assert_eq!(r.outcome, dismissed(false));
    assert_eq!(
        r.views.last().unwrap()["autoClose"],
        true,
        "no result page to draw"
    );
    assert!(!v.requests().iter().any(|(m, ..)| m == "POST"));
}

#[test]
fn a_card_rail_is_paged_one_field_at_a_time_and_confirmed_with_all_of_them() {
    let v = fake(&format!("[{CARD}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let taps = vec![
        Input::SetField {
            value: "4242 4242 4242 4242".into(),
        },
        Input::Next,
        Input::SetField {
            value: "12/30".into(),
        },
        Input::Next,
        Input::SetField {
            value: "123".into(),
        },
        Input::Next,
        Input::Pay,
        Input::Close,
    ];
    let r = drive(&v, taps, |_| {});
    assert_eq!(
        kinds(&r),
        [
            "loading",
            "field",
            "field",
            "field",
            "review",
            "confirming",
            "waiting",
            "done"
        ]
    );
    assert_eq!(r.views[3]["field"]["kind"], "cvc");
    assert!(r.views[4]["lines"].to_string().contains("•••• 4242"));
    let post = v
        .requests()
        .into_iter()
        .find(|(m, ..)| m == "POST")
        .unwrap();
    for part in [
        "payment_method_data[type]=card",
        "payment_method_data[card][number]=4242424242424242",
        "payment_method_data[card][expiry]=12%2F30",
        "payment_method_data[card][cvc]=123",
    ] {
        assert!(post.2.contains(part), "{part} in {}", post.2);
    }
    let everything = serde_json::to_string(&r.views).unwrap();
    assert!(!everything.contains("4242424242424242") && !everything.contains("4242 4242"));
    assert!(
        r.store
            .get("vpay_checkout_core.remembered_msisdn.v1")
            .is_none()
    );
}

#[test]
fn a_confirm_that_cannot_be_reached_brings_the_payer_back_to_the_review() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(Err(TransportError));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    assert_eq!(
        kinds(&r),
        ["loading", "field", "review", "confirming", "review", "done"]
    );
    assert!(
        r.views[4]["problem"]
            .as_str()
            .unwrap()
            .contains("could not be reached")
    );
    assert_eq!(r.outcome, dismissed(false));
}

#[test]
fn the_operators_reason_is_carried_when_the_payment_fails() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    v.polls.lock().unwrap().clear();
    v.polls.lock().unwrap().push_back(ok(intent(
        "requires_payment_method",
        Some(("insufficient_funds", "Not\\nenough   funds")),
    )));
    let r = drive(&v, pay_with("671234567"), |_| {});
    assert_eq!(
        r.outcome,
        Outcome::Failed {
            session_id: "cs_1".into(),
            payment_intent_id: "pi_1".into(),
            code: "insufficient_funds".into(),
            provider_message: Some("Not enough funds".into())
        }
    );
    let done = r.views.last().unwrap();
    assert_eq!(done["status"], "failed");
    assert_eq!(done["providerReason"], "Not enough funds");
}

#[test]
fn a_declined_confirm_is_read_back_as_the_failure_it_is() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(Ok((
        409,
        r#"{"error":{"code":"charge_declined","message":"x"}}"#.into(),
    )));
    v.polls.lock().unwrap().clear();
    v.polls.lock().unwrap().push_back(ok(intent(
        "requires_payment_method",
        Some(("invalid_payer", "wrong network")),
    )));
    let r = drive(&v, pay_with("671234567"), |_| {});
    assert!(matches!(r.outcome, Outcome::Failed { ref code, .. } if code == "invalid_payer"));
}

/// The `problem` line of the last `ready` view.
fn last_problem(r: &Run) -> Option<String> {
    r.views
        .iter()
        .rev()
        .find(|v| v["kind"] == "review")
        .and_then(|v| v["problem"].as_str().map(str::to_owned))
}

fn refused_with(status: u16, code: &str) -> Run {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(Ok((
        status,
        format!(
            r#"{{"error":{{"code":"{code}","message":"internal detail pi_1_secret_pi3cret https://rail.example/x","param":"payment_method_data[type]"}}}}"#
        ),
    )));
    drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {})
}

#[test]
fn a_refused_confirm_says_why_in_words_the_core_owns() {
    for (status, code, wording) in [
        (400, "invalid_request", "The payment was refused"),
        (409, "invalid_state", "already started or completed"),
        (429, "rate_limit", "Too many attempts"),
        (502, "provider_unavailable", "provider is unavailable"),
        (503, "service_unavailable", "temporarily unavailable"),
        (410, "checkout_session_expired", "has expired"),
        (500, "internal_error", "Something went wrong on our side."),
        (
            418,
            "a_code_nobody_knows",
            "Something went wrong on our side.",
        ),
    ] {
        let r = refused_with(status, code);
        let problem = last_problem(&r).unwrap_or_default();
        assert!(problem.contains(wording), "{code}: {problem}");
        // Never the server's own message, a secret or a URL.
        assert!(!problem.contains("secret") && !problem.contains("https://"));
    }
}

#[test]
fn a_refusal_with_no_code_is_the_generic_wording() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(Ok((502, "<html>bad gateway</html>".into())));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    let problem = last_problem(&r).unwrap_or_default();
    assert!(problem.contains("Something went wrong on our side."));
}

#[test]
fn closing_while_waiting_stops_the_reads_and_says_a_request_was_sent() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    assert_eq!(r.outcome, dismissed(true));
    assert_eq!(
        r.views.last().unwrap()["autoClose"],
        false,
        "the payer is told the request is already on their phone"
    );
    let reads = v
        .requests()
        .iter()
        .filter(|(m, u, _)| m == "GET" && u.contains("payment_intents"))
        .count();
    assert_eq!(
        reads, 1,
        "one read before the first wait, none after the close"
    );
}

#[test]
fn the_wait_is_bounded_and_ends_timed_out() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    // Keep the channel open so only the budget can end the wait.
    let (tx, rx) = unbounded::<Input>();
    for tap in pay_with("671234567") {
        tx.unbounded_send(tap).unwrap();
    }
    let mut opts = Options::new("https://api.example", "pk_test_1", SESSION_URL);
    opts.poll_interval = Duration::from_secs(2);
    opts.poll_budget = Duration::from_secs(10);
    let clock = FakeClock(Mutex::new(vec![]));
    let outcome = block_on(run(
        opts,
        &v,
        &clock,
        &MemoryStore::default(),
        &Half,
        rx,
        |_| {},
    ));
    drop(tx);
    assert_eq!(
        outcome,
        Outcome::TimedOut {
            session_id: "cs_1".into(),
            payment_intent_id: "pi_1".into()
        }
    );
    let slept: Duration = clock.0.lock().unwrap().iter().sum();
    assert_eq!(slept, Duration::from_secs(10));
}

#[test]
fn a_redirect_rail_is_never_opened_and_is_reported_unsupported() {
    let v = fake(&format!("[{ORANGE}]"));
    let r = drive(&v, vec![Input::Close], |_| {});
    let ready = r
        .views
        .iter()
        .find(|v| v["kind"] == "chooseMethod")
        .unwrap();
    assert_eq!(ready["methods"].as_array().unwrap().len(), 0);
    assert_eq!(ready["unsupported"][0]["reason"], "needsBrowser");
    assert!(ready["noneText"].is_string());
    assert!(!v.requests().iter().any(|(m, ..)| m == "POST"));
}

#[test]
fn the_deployments_config_shapes_the_sheet_and_the_operator_floor_wins() {
    let v = fake(&format!(
        "[{MTN},{{\"code\":\"notchpay\",\"flow\":\"push\",\"fields\":[{{\"type\":\"phone\"}}]}}]"
    ));
    *v.config.lock().unwrap() = Some(
        r##"{"object":"checkout_page_config","version":1,
        "branding":{"display_name":"Acme Pay","primary_color":"#112233","support_contact":"help@acme.example"},
        "checkout":{"allowed_methods":["mtn_momo"],"features":{"page_memory":true}}}"##
            .into(),
    );
    let r = drive(&v, vec![Input::Close], |o| {
        o.allowed_methods = Some(vec!["mtn_momo".into(), "notchpay".into()])
    });
    let ready = r.views.iter().find(|v| v["kind"] == "field").unwrap();
    assert_eq!(ready["accent"], "#112233");
    assert_eq!(ready["supportText"], "Support: help@acme.example");
    assert_eq!(
        ready["method"]["code"], "mtn_momo",
        "the caller cannot widen the operator's floor: one method left, so no choice page"
    );
    assert!(
        ready["remember"].is_object(),
        "page_memory offers the remember box"
    );
    assert!(
        v.requests()
            .iter()
            .any(|(_, u, _)| u == "https://pay.example/.well-known/vpay-checkout")
    );
    assert!(r.store.get("vpay_checkout_core.page_config.v1").is_some());
}

#[test]
fn the_deployment_can_select_the_in_app_browser_sheet_and_nothing_is_read() {
    let v = fake(&format!("[{MTN}]"));
    *v.config.lock().unwrap() = Some(
        r#"{"object":"checkout_page_config","version":1,"presentation":{"mobile":"in_app"}}"#
            .into(),
    );
    let r = drive(&v, vec![], |_| {});
    assert_eq!(r.outcome, Outcome::UseInApp);
    assert!(r.views.is_empty());
    assert!(!v.requests().iter().any(|(_, u, _)| u.contains("/v1/")));
}

#[test]
fn a_missing_config_never_blocks_the_payment() {
    let v = fake(&format!("[{MTN}]"));
    let r = drive(&v, vec![Input::Close], |_| {});
    let ready = r.views.iter().find(|v| v["kind"] == "field").unwrap();
    assert!(ready["accent"].is_null());
    assert!(ready["remember"].is_null());
}

#[test]
fn a_number_is_remembered_only_after_the_server_took_it_and_only_when_asked() {
    let v = fake(&format!("[{MTN}]"));
    *v.config.lock().unwrap() =
        Some(r#"{"object":"checkout_page_config","version":1,"checkout":{"features":{"page_memory":true}}}"#.into());
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(
        &v,
        then(
            vec![Input::SetRemember { remember: true }],
            then(pay_with("671234567"), vec![Input::Close]),
        ),
        |_| {},
    );
    assert!(
        r.store
            .get("vpay_checkout_core.remembered_msisdn.v1")
            .unwrap()
            .contains("237671234567")
    );
}

#[test]
fn an_http_base_url_is_refused_unless_the_demo_opt_in_is_set() {
    let v = fake(&format!("[{MTN}]"));
    let r = drive(&v, vec![], |o| o.base_url = "http://api.example".into());
    assert_eq!(
        r.outcome,
        Outcome::Unavailable {
            code: "error.insecure".into()
        }
    );
    assert!(v.requests().is_empty());
}

#[test]
fn a_session_url_without_a_secret_is_refused_before_any_request() {
    let v = fake(&format!("[{MTN}]"));
    let r = drive(&v, vec![], |o| {
        o.session_url = "https://pay.example/c/cs_1".into()
    });
    assert_eq!(
        r.outcome,
        Outcome::Unavailable {
            code: "error.missing_secret".into()
        }
    );
    assert!(v.requests().is_empty());
}

#[test]
fn nothing_the_core_emits_or_returns_contains_the_phone_number_or_a_secret() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    let everything = format!(
        "{:?}{}",
        r.outcome,
        serde_json::to_string(&r.views).unwrap()
    );
    let sensitive = [
        "671234567",
        "237671234567",
        "s3cret",
        "pi3cret",
        "pk_test_1",
    ];
    for (index, secret) in sensitive.iter().enumerate() {
        assert!(
            !everything.contains(*secret),
            "sensitive value #{index} leaked"
        );
    }
}

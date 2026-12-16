// The fake vpay, the clock and the driver every integration test shares: `include!`d by
// each test file so the harness is written once.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_executor::block_on;
use vpay_checkout_core::flow::DismissStage;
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
        stage: if confirm_sent {
            DismissStage::Waiting
        } else {
            DismissStage::BeforePay
        },
    }
}

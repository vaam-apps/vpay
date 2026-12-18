#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]
//! Every page of the approved design, as the JSON the core emits for it: the
//! fixtures the Kotlin screenshot tests draw (`android/src/test`) and the Swift
//! snapshot tests will. The files in `tests/screens/` are committed and this
//! test fails when the core's output no longer matches them; regenerate with
//!
//! ```text
//! VPAY_WRITE_SCREENS=1 cargo test --test screens
//! pnpm exec prettier --write core/tests/screens
//! ```
//!
//! The merchant, the item and the amounts are made up ("Demo Shop"). The six
//! countries of the country page are a test table: vpay charges Cameroon only.

include!("common/harness.rs");

use vpay_checkout_core::i18n::{Locale, Words};
use vpay_checkout_core::phone::{CAMEROON, Country, Flag, Layout};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/screens");

const fn demo(
    region: &'static str,
    dial: &'static str,
    en: &'static str,
    fr: &'static str,
    flag: Flag,
) -> Country {
    Country {
        region,
        dial,
        name_en: en,
        name_fr: fr,
        groups: &[2, 2, 2, 2],
        mobile_prefixes: &["0", "6", "7", "8"],
        example: "06123456",
        flag,
    }
}

static SIX: [Country; 6] = [
    CAMEROON,
    demo(
        "CI",
        "225",
        "Côte d’Ivoire",
        "Côte d’Ivoire",
        Flag {
            layout: Layout::Columns,
            colors: &["#f77f00", "#ffffff", "#009e60"],
            weights: &[1, 1, 1],
            star: false,
        },
    ),
    demo(
        "CG",
        "242",
        "Congo",
        "Congo",
        Flag {
            layout: Layout::Diagonal,
            colors: &["#009543", "#fbde4a", "#dc241f"],
            weights: &[42, 16, 42],
            star: false,
        },
    ),
    demo(
        "GA",
        "241",
        "Gabon",
        "Gabon",
        Flag {
            layout: Layout::Rows,
            colors: &["#009e60", "#fcd116", "#3a75c4"],
            weights: &[1, 1, 1],
            star: false,
        },
    ),
    demo(
        "NG",
        "234",
        "Nigeria",
        "Nigéria",
        Flag {
            layout: Layout::Columns,
            colors: &["#008751", "#ffffff", "#008751"],
            weights: &[1, 1, 1],
            star: false,
        },
    ),
    demo(
        "TD",
        "235",
        "Chad",
        "Tchad",
        Flag {
            layout: Layout::Columns,
            colors: &["#002664", "#fecb00", "#c60c30"],
            weights: &[1, 1, 1],
            star: false,
        },
    ),
];

const MTN_USSD: &str = r#"{"code":"mtn_momo","flow":"push","label_key":"rail.mtn_momo","fields":[{"name":"msisdn","type":"phone"}],"ussd":"*126#"}"#;

/// What a session of an older server lists: the payment-method types, no `icon_url` anywhere.
const MTN_WALLET: &str = r#"{"code":"mtn_wallet","flow":"push","label_key":"rail.mtn_wallet","fields":[{"name":"msisdn","type":"phone"}]}"#;
const ORANGE_WALLET: &str = r#"{"code":"orange_wallet","flow":"push","label_key":"rail.orange_wallet","fields":[{"name":"msisdn","type":"phone"}]}"#;
const OTHER_RAIL: &str = r#"{"code":"demo_pay","flow":"push","display_name":{"en":"Demo Pay"},"fields":[{"name":"msisdn","type":"phone"}]}"#;

fn intent_json(status: &str, error: Option<(&str, &str)>) -> String {
    let err = match error {
        Some((c, m)) => format!(r#"{{"code":"{c}","message":"{m}"}}"#),
        None => "null".into(),
    };
    format!(
        r#"{{"id":"pi_ctdazjes","object":"payment_intent","amount":1000,"currency":"xaf","status":"{status}",
        "description":"1 000 credits","next_action":null,"last_payment_error":{err},"client_secret":"{PI_SECRET}"}}"#
    )
}

fn shop(rails: &str) -> FakeVpay {
    let f = FakeVpay::default();
    *f.session.lock().unwrap() = format!(
        r#"{{"id":"cs_1","object":"checkout.session","status":"open","livemode":true,
        "merchant":{{"name":"Demo Shop"}},"rails":{rails},"payment_intent":{}}}"#,
        intent_json("requires_payment_method", None)
    );
    *f.confirm.lock().unwrap() = Some(ok(intent_json("processing", None)));
    f.polls
        .lock()
        .unwrap()
        .push_back(ok(intent_json("processing", None)));
    f
}

/// Runs the taps and returns every view. `memory` turns the deployment's
/// `page_memory` on with a remembered number, as the review mockup shows.
fn views(
    vpay: &FakeVpay,
    taps: Vec<Input>,
    memory: bool,
    registry: Option<&'static [Country]>,
    french: bool,
) -> Vec<serde_json::Value> {
    views_with(vpay, taps, memory, registry, french, None)
}

fn views_with(
    vpay: &FakeVpay,
    taps: Vec<Input>,
    memory: bool,
    registry: Option<&'static [Country]>,
    french: bool,
    paid_message: Option<&str>,
) -> Vec<serde_json::Value> {
    if memory {
        *vpay.config.lock().unwrap() = Some(
            r#"{"object":"checkout_page_config","version":1,"checkout":{"features":{"page_memory":true}}}"#
                .into(),
        );
    }
    let (tx, rx): (UnboundedSender<Input>, _) = unbounded();
    for t in taps {
        tx.unbounded_send(t).unwrap();
    }
    let _held = tx;
    let mut opts = Options::new("https://api.example", "pk_test_1", SESSION_URL);
    opts.poll_budget = Duration::from_secs(161);
    opts.paid_message = paid_message.map(str::to_owned);
    if let Some(r) = registry {
        opts.countries = r;
    }
    if french {
        opts.locale = Some("fr".into());
    }
    let clock = FakeClock(Mutex::new(vec![]));
    let store = MemoryStore::default();
    if memory {
        store.put(
            "vpay_checkout_core.remembered_msisdn.v1",
            r#"{"msisdn":"237670123400","rail_code":"mtn_momo","remembered_at":1799999000}"#,
        );
    }
    let mut out = vec![];
    block_on(run(opts, vpay, &clock, &store, &Half, rx, |v: View| {
        out.push(serde_json::to_value(&v).unwrap())
    }));
    out
}

fn type_in(text: &str) -> Vec<Input> {
    vec![Input::SetField { value: text.into() }]
}

fn pick(code: &str) -> Input {
    Input::SelectMethod { code: code.into() }
}

fn last_of(views: &[serde_json::Value], kind: &str) -> serde_json::Value {
    views
        .iter()
        .rev()
        .find(|v| v["kind"] == kind)
        .unwrap_or_else(|| panic!("no {kind} view"))
        .clone()
}

fn card_walk(number: &str, expiry: &str, code: &str) -> Vec<Input> {
    let mut taps = vec![pick("card")];
    taps.extend(type_in(number));
    taps.push(Input::Next);
    taps.extend(type_in(expiry));
    taps.push(Input::Next);
    taps.extend(type_in(code));
    taps
}

#[test]
fn every_page_of_the_approved_design() {
    let rails = format!("[{MTN_USSD},{ORANGE_PUSH},{CARD}]");
    let mut shots: Vec<(&str, serde_json::Value)> = Vec::new();

    // Main, Number, Country: the mobile-money rail, with six countries on offer.
    let v = shop(&rails);
    let taps = [
        vec![pick("mtn_momo")],
        type_in("670123400"),
        vec![Input::OpenCountries, Input::Close],
    ]
    .concat();
    let all = views(&v, taps, false, Some(&SIX), false);
    shots.push((
        "Main",
        all.iter()
            .find(|v| v["kind"] == "chooseMethod")
            .unwrap()
            .clone(),
    ));
    let number = all
        .iter()
        .rev()
        .find(|v| v["kind"] == "field")
        .unwrap()
        .clone();
    shots.push(("Number", number));
    shots.push(("Country", last_of(&all, "country")));

    // Number with the one country vpay charges: the button opens nothing.
    let v = shop(&rails);
    let all = views(
        &v,
        [
            vec![pick("mtn_momo")],
            type_in("670123400"),
            vec![Input::Close],
        ]
        .concat(),
        false,
        None,
        false,
    );
    shots.push(("NumberOneCountry", last_of(&all, "field")));

    // Review, Approve, Stop waiting, Paid.
    let v = shop(&rails);
    v.polls.lock().unwrap().clear();
    v.polls
        .lock()
        .unwrap()
        .push_back(ok(intent_json("processing", None)));
    let to_review = [
        vec![pick("mtn_momo")],
        type_in("670123400"),
        vec![Input::Next],
    ]
    .concat();
    let all = views(
        &v,
        [
            to_review.clone(),
            vec![Input::Pay, Input::Cancel, Input::Close],
        ]
        .concat(),
        true,
        None,
        false,
    );
    shots.push(("Review", last_of(&all, "review")));
    let waits: Vec<_> = all.iter().filter(|v| v["kind"] == "waiting").collect();
    shots.push(("Approve", waits[0].clone()));
    shots.push(("StopWaiting", waits[1].clone()));

    let v = shop(&rails);
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent_json("succeeded", None)));
    }
    let all = views(
        &v,
        [to_review.clone(), vec![Input::Pay]].concat(),
        true,
        None,
        false,
    );
    shots.push(("Paid", last_of(&all, "done")));

    // The host's own line on the Paid page.
    let v = shop(&rails);
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent_json("succeeded", None)));
    }
    let all = views_with(
        &v,
        [to_review.clone(), vec![Input::Pay]].concat(),
        true,
        None,
        false,
        Some("1 000 credits are now in your wallet."),
    );
    shots.push(("PaidHostMessage", last_of(&all, "done")));

    let v = shop(&rails);
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent_json(
            "requires_payment_method",
            Some(("insufficient_funds", "")),
        )));
    }
    let all = views(
        &v,
        [to_review.clone(), vec![Input::Pay, Input::Close]].concat(),
        true,
        None,
        false,
    );
    shots.push(("NotPaid", last_of(&all, "done")));

    // The card pages, Visa.
    let v = shop(&rails);
    let all = views(
        &v,
        [
            card_walk("4242424242424242", "0828", "123"),
            vec![Input::Next, Input::Close],
        ]
        .concat(),
        false,
        None,
        false,
    );
    let fields: Vec<_> = all.iter().filter(|v| v["kind"] == "field").collect();
    let on = |kind: &str| {
        let found = fields.iter().rev().find(|v| v["field"]["kind"] == kind);
        (**found.unwrap()).clone()
    };
    shots.push(("CardNumber", on("card_number")));
    shots.push(("CardExpiry", on("expiry")));
    shots.push(("CardCode", on("cvc")));
    shots.push(("CardReview", last_of(&all, "review")));

    // Amex: 4-6-5 and four code cells.
    let v = shop(&rails);
    let all = views(
        &v,
        [
            card_walk("378282246310005", "0828", "123"),
            vec![Input::Close],
        ]
        .concat(),
        false,
        None,
        false,
    );
    let fields: Vec<_> = all.iter().filter(|v| v["kind"] == "field").collect();
    let on = |kind: &str| {
        let found = fields.iter().rev().find(|v| v["field"]["kind"] == kind);
        (**found.unwrap()).clone()
    };
    shots.push(("CardNumberAmex", on("card_number")));
    shots.push(("CardCodeAmex", on("cvc")));

    // The bank's page, as the flow draws it for a card the bank asks to confirm.
    let words = Words::new(Locale::parse(None), Default::default());
    let chrome = vpay_checkout_core::wizard::Chrome {
        merchant: "Demo Shop".into(),
        initial: "D".into(),
        item: Some("1 000 credits".into()),
        amount_text: "XAF 1\u{a0}000".into(),
        accent: None,
        logo_base64: None,
        back_label: "Back".into(),
        close_label: "Close".into(),
    };
    let gate = vpay_checkout_core::bank::BankGate::new(
        "https://acs.examplebank.test/3ds/challenge?id=1",
        "https://pay.example/return",
        false,
    )
    .unwrap();
    let at = vpay_checkout_core::bank::BankLocation::of(gate.challenge_url());
    shots.push((
        "BankCheck",
        serde_json::to_value(View::bank_check(
            &words,
            chrome,
            &gate,
            "https://pay.example/return",
            false,
            at,
        ))
        .unwrap(),
    ));

    // French, to prove the words come from the core.
    let v = shop(&rails);
    let all = views(&v, vec![Input::Close], false, None, true);
    shots.push(("MainFr", last_of(&all, "chooseMethod")));

    // The method list of a server that sends no icons: the brand tiles come from the core.
    let v = shop(&format!(
        "[{MTN_WALLET},{ORANGE_WALLET},{OTHER_RAIL},{CARD}]"
    ));
    let all = views(&v, vec![Input::Close], false, None, false);
    shots.push(("MainNoIcons", last_of(&all, "chooseMethod")));

    let write = std::env::var_os("VPAY_WRITE_SCREENS").is_some();
    if write {
        std::fs::create_dir_all(DIR).unwrap();
    }
    for (name, value) in &shots {
        let path = format!("{DIR}/{name}.json");
        if write {
            // No raw no-break space in a file (the JSON linter refuses it):
            // `\u00a0` is the same string. Run `pnpm exec prettier --write` on
            // the files after, as the repository's format check wants.
            let text = serde_json::to_string_pretty(value)
                .unwrap()
                .replace('\u{a0}', "\\u00a0")
                .replace('\u{202f}', "\\u202f")
                + "\n";
            std::fs::write(&path, text).unwrap();
        } else {
            // Compared as values, so the files may be formatted by Prettier.
            let committed = std::fs::read_to_string(&path).unwrap_or_else(|_| {
                panic!("{path} is missing: VPAY_WRITE_SCREENS=1 cargo test --test screens")
            });
            let committed: serde_json::Value = serde_json::from_str(&committed).unwrap();
            assert_eq!(
                &committed, value,
                "{name}: regenerate with VPAY_WRITE_SCREENS=1"
            );
        }
    }
    assert_eq!(shots.len(), 19);
}

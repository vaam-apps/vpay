#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The checkout driven against a fake vpay: scripted responses, a clock that
//! never really sleeps, and the payer's taps pushed through a channel.

include!("common/harness.rs");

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
    assert_eq!(
        kinds(&r),
        ["loading", "field", "field", "field", "field", "done"]
    );
    let refused = &r.views[3];
    assert!(
        refused["field"]["error"]
            .as_str()
            .unwrap()
            .contains("mobile number from Cameroon")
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
            "field",
            "field",
            "field",
            "review",
            "confirming",
            "waiting",
            "done"
        ]
    );
    assert!(r.views.iter().any(|v| v["field"]["kind"] == "cvc"));
    let review = r.views.iter().find(|v| v["kind"] == "review").unwrap();
    assert!(review["rows"].to_string().contains("Visa ···· 4242"));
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
    // The number is in the view of its own page while it is typed, grouped; it
    // is in no other view, and the security code is in none.
    for v in &r.views {
        let text = serde_json::to_string(v).unwrap();
        let on_its_page = v["field"]["kind"] == "card_number";
        assert!(on_its_page || !text.contains("4242 4242"), "{text}");
        assert!(
            !text.contains("4242424242424242") && !text.contains("123\""),
            "{text}"
        );
    }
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
        [
            "loading",
            "field",
            "field",
            "review",
            "confirming",
            "review",
            "done"
        ]
    );
    assert!(
        r.views[5]["problem"]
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
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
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
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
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
    assert_eq!(ready["chrome"]["accent"], "#112233");
    assert_eq!(
        ready["method"]["code"], "mtn_momo",
        "the caller cannot widen the operator's floor: one method left, so no choice page"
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

/// The reads of the payment intent so far.
fn intent_reads(v: &FakeVpay) -> usize {
    v.requests()
        .iter()
        .filter(|(m, u, _)| m == "GET" && u.contains("/payment_intents/"))
        .count()
}

fn waiting_views(r: &Run) -> Vec<&serde_json::Value> {
    r.views.iter().filter(|v| v["kind"] == "waiting").collect()
}

#[test]
fn closing_before_pay_and_stopping_after_it_are_told_apart() {
    let v = fake(&format!("[{MTN}]"));
    let before = drive(&v, vec![Input::Cancel], |_| {});
    assert_eq!(before.outcome, dismissed(false));
    let json = serde_json::to_value(&before.outcome).unwrap();
    assert_eq!(json["kind"], "dismissed");
    assert_eq!(json["stage"], "beforePay");
    assert_eq!(json["confirmSent"], false);
    assert_eq!(before.views.last().unwrap()["autoClose"], true);

    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let after = drive(
        &v,
        then(
            pay_with("671234567"),
            vec![Input::Cancel, Input::StopWaiting],
        ),
        |_| {},
    );
    assert_eq!(after.outcome, dismissed(true));
    let json = serde_json::to_value(&after.outcome).unwrap();
    assert_eq!(json["stage"], "waiting");
    assert_eq!(json["confirmSent"], true);
}

#[test]
fn closing_while_waiting_asks_first_and_keep_waiting_goes_on() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let taps = then(
        pay_with("671234567"),
        vec![
            Input::Cancel,
            Input::KeepWaiting,
            Input::Back,
            Input::StopWaiting,
        ],
    );
    let r = drive(&v, taps, |_| {});
    let waits = waiting_views(&r);
    assert_eq!(
        waits.len(),
        4,
        "the page, the question, the answer, the question"
    );
    assert!(waits[0]["stop"].is_null());
    assert_eq!(waits[1]["stop"]["title"], "Stop waiting?");
    assert_eq!(waits[1]["stop"]["stopLabel"], "Stop waiting");
    assert_eq!(waits[1]["stop"]["keepLabel"], "Keep waiting");
    assert!(
        waits[2]["stop"].is_null(),
        "Keep waiting closes the question"
    );
    assert!(waits[3]["stop"].is_object(), "the back gesture asks too");
    assert_eq!(r.outcome, dismissed(true));
}

#[test]
fn the_host_closing_the_sheet_is_not_asked() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    assert_eq!(r.outcome, dismissed(true));
    assert!(waiting_views(&r).iter().all(|w| w["stop"].is_null()));
}

#[test]
fn a_tick_redraws_the_time_left_and_reads_nothing() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let quiet = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    let base = intent_reads(&v);
    let _ = quiet;
    let v2 = fake(&format!("[{MTN}]"));
    *v2.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let ticks = vec![Input::Tick; 5];
    let r = drive(
        &v2,
        then(then(pay_with("671234567"), ticks), vec![Input::Close]),
        |_| {},
    );
    assert_eq!(waiting_views(&r).len(), 6, "one page and five ticks");
    assert_eq!(intent_reads(&v2), base, "a tick is local: no extra read");
}

#[test]
fn the_waiting_page_names_the_number_the_time_left_and_no_made_up_code() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |o| {
        o.poll_budget = Duration::from_secs(161)
    });
    let w = waiting_views(&r)[0];
    assert_eq!(w["title"], "Approve on your phone");
    assert_eq!(
        w["support"],
        "Enter your MoMo PIN in the prompt MTN sends to +237 6 71 23 45 67."
    );
    assert_eq!(w["rows"][0]["label"], "Time left");
    assert_eq!(w["rows"][0]["value"], "2:41");
    assert_eq!(
        w["rows"].as_array().unwrap().len(),
        1,
        "vpay sent no fallback code"
    );
    assert_eq!(w["cancelLabel"], "Cancel payment");
}

#[test]
fn a_fallback_code_vpay_sends_gets_its_row() {
    let with_code = MTN.replace(r#""flow":"push""#, r#""flow":"push","ussd":"*126#""#);
    let v = fake(&format!("[{with_code}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    let w = waiting_views(&r)[0];
    assert_eq!(w["rows"][1]["label"], "No prompt?");
    assert_eq!(
        w["rows"][1]["value"],
        "Dial *126# and approve XAF 12\u{a0}000"
    );
}

#[test]
fn a_payment_that_was_not_paid_can_be_tried_again_and_then_succeeds() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent(
            "requires_payment_method",
            Some(("insufficient_funds", "no")),
        )));
        p.push_back(ok(intent("succeeded", None)));
    }
    let r = drive(
        &v,
        then(pay_with("671234567"), vec![Input::TryAgain, Input::Pay]),
        |_| {},
    );
    assert_eq!(
        r.outcome,
        Outcome::Succeeded {
            session_id: "cs_1".into(),
            payment_intent_id: "pi_1".into()
        }
    );
    let not_paid = r
        .views
        .iter()
        .find(|v| v["kind"] == "done" && v["status"] == "failed")
        .unwrap();
    assert_eq!(not_paid["title"], "Not paid");
    assert_eq!(
        not_paid["body"],
        "There was not enough money on this number. Nothing was charged."
    );
    assert_eq!(not_paid["rows"][0]["label"], "Tried with");
    assert_eq!(not_paid["rows"][1]["label"], "From the number");
    assert_eq!(not_paid["rows"][1]["value"], "+237 6 71 23 45 67");
    assert_eq!(not_paid["primary"]["label"], "Try again");
    assert_eq!(not_paid["primary"]["action"], "tryAgain");
    assert!(
        not_paid["secondary"].is_null(),
        "one method: nothing else to use"
    );
    assert_eq!(not_paid["isFinal"], false);
    let posts = v.requests().iter().filter(|(m, ..)| m == "POST").count();
    assert_eq!(posts, 2, "the second attempt is a second confirm");
    let paid = r.views.last().unwrap();
    assert_eq!(paid["title"], "Paid");
    assert_eq!(paid["rows"][0]["label"], "Paid with");
    assert_eq!(paid["rows"][1]["label"], "Reference");
    assert_eq!(paid["rows"][1]["value"], "1");
    assert_eq!(paid["isFinal"], true);
}

#[test]
fn not_paid_offers_another_method_when_there_is_one() {
    let v = fake(&format!("[{MTN},{ORANGE_PUSH}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    v.polls.lock().unwrap().clear();
    v.polls.lock().unwrap().push_back(ok(intent(
        "requires_payment_method",
        Some(("payer_declined", "no")),
    )));
    let taps = then(
        vec![Input::SelectMethod {
            code: "mtn_momo".into(),
        }],
        then(
            pay_with("671234567"),
            vec![Input::OtherMethod, Input::Close],
        ),
    );
    let r = drive(&v, taps, |_| {});
    let not_paid = r.views.iter().find(|v| v["status"] == "failed").unwrap();
    assert_eq!(not_paid["secondary"]["label"], "Use another method");
    assert_eq!(not_paid["secondary"]["action"], "otherMethod");
    let after = r
        .views
        .iter()
        .rposition(|v| v["status"] == "failed")
        .unwrap();
    assert_eq!(r.views[after + 1]["kind"], "chooseMethod");
    // The payer then left the choice page: nothing is pending, nothing was charged.
    assert_eq!(r.outcome, dismissed(false));
}

#[test]
fn a_build_that_charges_more_countries_gets_a_country_page() {
    use vpay_checkout_core::phone::{CAMEROON, Country, Flag, Layout};
    const DEMO: Country = Country {
        region: "ZZ",
        dial: "999",
        name_en: "Demoland",
        name_fr: "Démoland",
        groups: &[3, 3, 3],
        mobile_prefixes: &["8"],
        example: "803123456",
        flag: Flag {
            layout: Layout::Rows,
            colors: &["#000000", "#ffffff"],
            weights: &[1, 1],
            star: false,
        },
    };
    static BOTH: [Country; 2] = [CAMEROON, DEMO];
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let taps = vec![
        Input::OpenCountries,
        Input::PickCountry {
            region: "ZZ".into(),
        },
        Input::SetField {
            value: "803 123 456".into(),
        },
        Input::Next,
        Input::Pay,
        Input::Close,
    ];
    let r = drive(&v, taps, |o| o.countries = &BOTH);
    assert!(r.views.iter().any(|v| v["kind"] == "country"));
    let post = v
        .requests()
        .into_iter()
        .find(|(m, ..)| m == "POST")
        .unwrap();
    assert!(
        post.2.contains("msisdn%5D=999803123456") || post.2.contains("msisdn]=999803123456"),
        "{}",
        post.2
    );
}

#[test]
fn no_view_carries_a_test_mode_notice_a_fee_or_a_vpay_credit() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    let r = drive(&v, then(pay_with("671234567"), vec![Input::Close]), |_| {});
    let all = serde_json::to_string(&r.views).unwrap().to_lowercase();
    for banned in ["test mode", "testmode", "\"fee", "payments by", "last used"] {
        assert!(!all.contains(banned), "{banned}");
    }
}

fn paid_run(rails: &str, taps: Vec<Input>, paid_message: Option<&str>) -> Run {
    let v = fake(rails);
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent("succeeded", None)));
    }
    drive(&v, taps, |o| {
        o.paid_message = paid_message.map(str::to_owned)
    })
}

#[test]
fn the_paid_page_says_what_was_paid_to_whom_unless_the_host_has_its_own_line() {
    let r = paid_run(&format!("[{MTN}]"), pay_with("671234567"), None);
    assert_eq!(
        r.views.last().unwrap()["body"],
        "You paid XAF 12\u{a0}000 to Acme."
    );
    let r = paid_run(
        &format!("[{MTN}]"),
        pay_with("671234567"),
        Some("1 000 credits are now in your wallet."),
    );
    assert_eq!(
        r.views.last().unwrap()["body"],
        "1 000 credits are now in your wallet."
    );
    let blank = paid_run(&format!("[{MTN}]"), pay_with("671234567"), Some("  "));
    assert_eq!(
        blank.views.last().unwrap()["body"],
        "You paid XAF 12\u{a0}000 to Acme.",
        "a blank host line is no line"
    );
}

#[test]
fn the_paid_page_is_french_in_french() {
    let v = fake(&format!("[{MTN}]"));
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    v.polls.lock().unwrap().clear();
    v.polls
        .lock()
        .unwrap()
        .push_back(ok(intent("succeeded", None)));
    let r = drive(&v, pay_with("671234567"), |o| o.locale = Some("fr".into()));
    assert_eq!(
        r.views.last().unwrap()["body"],
        "Vous avez payé 12\u{a0}000 XAF à Acme."
    );
}

fn failed_body(rails: &str, taps: Vec<Input>, code: &str) -> String {
    let v = fake(rails);
    *v.confirm.lock().unwrap() = Some(ok(intent("processing", None)));
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent("requires_payment_method", Some((code, "")))));
    }
    let r = drive(&v, then(taps, vec![Input::Close]), |_| {});
    r.views.iter().find(|v| v["status"] == "failed").unwrap()["body"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn not_enough_money_names_the_number_or_the_card() {
    let phone = failed_body(
        &format!("[{MTN}]"),
        pay_with("671234567"),
        "insufficient_funds",
    );
    assert_eq!(
        phone,
        "There was not enough money on this number. Nothing was charged."
    );
    let card_taps = vec![
        Input::SetField {
            value: "4242424242424242".into(),
        },
        Input::Next,
        Input::SetField {
            value: "1230".into(),
        },
        Input::Next,
        Input::SetField {
            value: "123".into(),
        },
        Input::Next,
        Input::Pay,
    ];
    let card = failed_body(
        &format!("[{CARD}]"),
        card_taps.clone(),
        "insufficient_funds",
    );
    assert_eq!(
        card,
        "There was not enough money on this card. Nothing was charged."
    );
    let other = failed_body(&format!("[{CARD}]"), card_taps, "payer_declined");
    assert_eq!(other, "You declined the payment. Nothing was charged.");
}

fn redirect_intent(url: &str, back: Option<&str>) -> String {
    let back = back.map_or("null".to_owned(), |b| format!("\"{b}\""));
    intent("requires_action", None).replace(
        r#""next_action":null"#,
        &format!(
            r#""next_action":{{"type":"redirect_to_url","redirect_to_url":{{"url":"{url}","return_url":{back}}}}}"#
        ),
    )
}

fn card_taps(then: Vec<Input>) -> Vec<Input> {
    let mut taps = vec![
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
    ];
    taps.extend(then);
    taps
}

const BANK: &str = "https://acs.bank.example/3ds/start?id=1";
const BACK: &str = "https://pay.example/return";

#[test]
fn a_card_the_bank_checks_opens_the_bank_page_and_reads_the_outcome_when_it_returns() {
    let v = fake(&format!("[{CARD}]"));
    *v.confirm.lock().unwrap() = Some(ok(redirect_intent(BANK, Some(BACK))));
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent("succeeded", None)));
    }
    let r = drive(
        &v,
        card_taps(vec![
            Input::BankPage {
                url: "https://acs.bank.example/3ds/otp?s=secret".into(),
            },
            Input::BankPage {
                url: format!("{BACK}?t=1"),
            },
        ]),
        |_| {},
    );
    assert_eq!(
        r.outcome,
        Outcome::Succeeded {
            session_id: "cs_1".into(),
            payment_intent_id: "pi_1".into()
        }
    );
    let banks: Vec<_> = r
        .views
        .iter()
        .filter(|v| v["kind"] == "bankCheck")
        .collect();
    assert_eq!(banks.len(), 2, "the page, then the bar's move");
    assert_eq!(banks[0]["challengeUrl"], BANK);
    assert_eq!(banks[0]["returnUrl"], BACK);
    assert_eq!(banks[0]["location"]["host"], "acs.bank.example");
    assert_eq!(banks[1]["location"]["path"], "/3ds/otp");
    // Nothing of the query reaches a view's bar.
    assert!(!banks[1]["location"].to_string().contains("secret"));
    let k = kinds(&r);
    let at = k.iter().position(|k| k == "bankCheck").unwrap();
    assert_eq!(k[at - 1], "confirming");
    assert_eq!(k.last().unwrap(), "done");
    // The payment is read only after the page ended, never while it was open.
    assert_eq!(intent_reads(&v), 1);
}

#[test]
fn the_host_saying_the_page_returned_reads_the_outcome() {
    let v = fake(&format!("[{CARD}]"));
    *v.confirm.lock().unwrap() = Some(ok(redirect_intent(BANK, Some(BACK))));
    {
        let mut p = v.polls.lock().unwrap();
        p.clear();
        p.push_back(ok(intent(
            "requires_payment_method",
            Some(("card_declined", "no")),
        )));
    }
    let r = drive(
        &v,
        card_taps(vec![Input::BankReturned, Input::Close]),
        |_| {},
    );
    assert!(kinds(&r).contains(&"bankCheck".to_owned()));
    assert!(matches!(r.outcome, Outcome::Failed { .. }));
}

#[test]
fn cancelling_on_the_bank_page_leaves_and_says_a_request_was_sent() {
    let v = fake(&format!("[{CARD}]"));
    *v.confirm.lock().unwrap() = Some(ok(redirect_intent(BANK, Some(BACK))));
    let r = drive(&v, card_taps(vec![Input::Cancel]), |_| {});
    assert_eq!(r.outcome, dismissed(true));
    assert_eq!(
        intent_reads(&v),
        0,
        "nothing is read while the page is open"
    );
}

#[test]
fn a_redirect_the_sheet_cannot_hold_is_still_unavailable() {
    for (url, back) in [
        ("http://acs.bank.example/3ds", Some(BACK)),
        ("javascript:alert(1)", Some(BACK)),
        (BANK, None),
        (BANK, Some("intent://x")),
    ] {
        let v = fake(&format!("[{CARD}]"));
        *v.confirm.lock().unwrap() = Some(ok(redirect_intent(url, back)));
        let r = drive(&v, card_taps(vec![Input::Close]), |_| {});
        assert!(!kinds(&r).contains(&"bankCheck".to_owned()), "{url}");
        assert!(matches!(r.outcome, Outcome::Unavailable { .. }), "{url}");
    }
}

//! `cargo xtask mtn-sandbox <setup|pay|status|reset>`: a manual test of MTN MoMo's sandbox
//! Collections API, to capture the callback MTN sends to `X-Callback-Url`. Not part of vpay; run it
//! by hand. The subscription key, API key and access token are never printed and never written to
//! `evidence/`; the API key and token are cached in `.state/credentials.json` (owner-only).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};

use super::sh::{Cmd, R, TempDir, hex, jv, random_bytes, read, rm_rf, say, write, write_private};

const BASE_URL: &str = "https://sandbox.momodeveloper.mtn.com";
const POLL_INTERVAL_S: u64 = 5;
const POLL_TIMEOUT_S: u64 = 120;
const PAYER_MSISDN: &str = "46733123454";

const USAGE: &str = "Usage:
  cargo xtask mtn-sandbox setup               create an API user and API key, mint a token
  cargo xtask mtn-sandbox pay N [ANSWER]      request-to-pay number N, then poll its status
  cargo xtask mtn-sandbox status N            read payment N's status once more
  cargo xtask mtn-sandbox reset               delete the cached credentials in .state/

Environment: MTN_SUBSCRIPTION_KEY, INSPECTOR_HOST (setup), INSPECTOR_URL (pay)";

/// A UTC timestamp like `2026-12-17T10:00:00Z`.
pub fn utc_iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn now_utc() -> String {
    utc_iso(now_secs())
}

fn now_local() -> String {
    Cmd::new("date")
        .arg("+%Y-%m-%d %H:%M:%S %z")
        .output()
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|_| now_utc())
}

/// A random version-4 UUID.
pub fn uuid_v4() -> R<String> {
    let h = hex(&random_bytes(16)?);
    let variant = (u8::from_str_radix(&h[16..18], 16).unwrap_or(0) & 0x3f) | 0x80;
    Ok(format!(
        "{}-{}-4{}-{:02x}{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        variant,
        &h[18..20],
        &h[20..32]
    ))
}

/// The lower-cased host of a URL, without user info, port, path, query or fragment.
pub fn host_of(url: &str) -> String {
    let mut h = url.split_once("://").map_or(url, |(_, r)| r);
    h = h.split('/').next().unwrap_or("");
    h = h.split('?').next().unwrap_or("");
    h = h.split('#').next().unwrap_or("");
    h = h.rsplit('@').next().unwrap_or("");
    h = h.split(':').next().unwrap_or("");
    h.to_lowercase()
}

/// A Collections Primary key is exactly 32 hex characters.
pub fn check_subscription_key(key: &str) -> R {
    if key.len() != 32 || key.chars().any(|c| !c.is_ascii_hexdigit()) {
        return Err(format!(
            "MTN_SUBSCRIPTION_KEY is {} characters; a Collections Primary key is exactly 32 characters, 0-9 and a-f only. Copy the key again, selecting nothing but the key.",
            key.chars().count()
        ));
    }
    Ok(())
}

pub fn check_inspector_url(url: &str) -> R {
    if url.contains('#') {
        return Err("INSPECTOR_URL contains '#', so it is webhook.site's viewing page and nothing after '#' reaches the server. Use https://webhook.site/<your-id> instead.".into());
    }
    if !url.starts_with("https://") {
        return Err("INSPECTOR_URL must start with https://".into());
    }
    Ok(())
}

fn env_required(names: &[&str]) -> R {
    for n in names {
        if std::env::var(n).unwrap_or_default().is_empty() {
            return Err(format!("environment variable {n} is not set"));
        }
    }
    Ok(())
}

fn valid_n(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) && !s.starts_with('0')
}

struct Reply {
    body: String,
    headers: String,
}

struct Session {
    dir: PathBuf,
    tmp: TempDir,
    secrets: Vec<String>,
    save_errors_to: Option<PathBuf>,
    subscription_key: String,
    api_user: String,
    api_key: String,
    callback_host: String,
    access_token: String,
    token_expires_at: i64,
}

impl Session {
    fn new(root: &Path) -> R<Session> {
        Ok(Session {
            dir: root.join("mtn-sandbox-test"),
            tmp: TempDir::new("mtn-sandbox")?,
            secrets: Vec::new(),
            save_errors_to: None,
            subscription_key: std::env::var("MTN_SUBSCRIPTION_KEY").unwrap_or_default(),
            api_user: String::new(),
            api_key: String::new(),
            callback_host: String::new(),
            access_token: String::new(),
            token_expires_at: 0,
        })
    }

    fn evidence(&self) -> PathBuf {
        self.dir.join("evidence")
    }

    fn state_dir(&self) -> PathBuf {
        self.dir.join(".state")
    }

    fn state_file(&self) -> PathBuf {
        self.state_dir().join("credentials.json")
    }

    fn add_secret(&mut self, s: &str) {
        if !s.is_empty() {
            self.secrets.push(s.to_owned());
        }
    }

    fn redact(&self, text: &str) -> String {
        let mut t = text.to_owned();
        for s in &self.secrets {
            t = t.replace(s.as_str(), "[REDACTED]");
        }
        t
    }

    /// Send the subscription key on every request. Headers go through a file so no credential
    /// appears on curl's command line.
    fn call(
        &mut self,
        method: &str,
        path: &str,
        expected: &str,
        body: &str,
        headers: &[String],
    ) -> R<Reply> {
        let hdr = self.tmp.path().join("request-headers");
        let rhdr = self.tmp.path().join("response-headers");
        let rbody = self.tmp.path().join("response-body");
        let mut h = format!("Ocp-Apim-Subscription-Key: {}\n", self.subscription_key);
        for x in headers {
            h.push_str(x);
            h.push('\n');
        }
        write_private(&hdr, &h, 0o600)?;
        let mut cmd = Cmd::new("curl")
            .args(["-sS", "--max-time", "30", "-X", method, "-H"])
            .arg(format!("@{}", hdr.display()))
            .arg("-D")
            .arg(rhdr.display().to_string())
            .arg("-o")
            .arg(rbody.display().to_string())
            .args(["-w", "%{http_code}"]);
        if !body.is_empty() {
            cmd = cmd.arg("--data-binary").arg(body);
        } else if method == "POST" {
            // A bodyless POST with no Content-Length is answered 411 by MTN's gateway.
            cmd = cmd.args(["-H", "Content-Length: 0"]);
        }
        cmd = cmd.arg(format!("{BASE_URL}{path}"));
        let out = cmd.capture();
        let _ = std::fs::remove_file(&hdr);
        let out = out?;
        if !out.status.success() {
            return Err(format!(
                "{method} {path} got no HTTP response: {}",
                self.redact(&String::from_utf8_lossy(&out.stderr))
            ));
        }
        let status = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        let body = std::fs::read_to_string(&rbody)
            .unwrap_or_default()
            .replace('\r', "");
        let headers = std::fs::read_to_string(&rhdr)
            .unwrap_or_default()
            .replace('\r', "");
        if status != expected {
            let shown = if body.is_empty() {
                "<empty>"
            } else {
                body.as_str()
            };
            let report = self.redact(&format!(
                "{method} {path} returned HTTP {status}, expected {expected}.\nResponse body:\n{shown}"
            ));
            if let Some(p) = &self.save_errors_to {
                let _ = write(p, &format!("{report}\n"));
            }
            return Err(report);
        }
        Ok(Reply { body, headers })
    }

    fn save_state(&self) -> R {
        let v = json!({
            "api_user": self.api_user,
            "api_key": self.api_key,
            "provider_callback_host": self.callback_host,
            "access_token": self.access_token,
            "token_expires_at": self.token_expires_at,
        });
        let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
        write_private(&self.state_file(), &format!("{text}\n"), 0o600)
    }

    fn load_state(&mut self) -> R {
        let f = self.state_file();
        if !f.is_file() {
            return Err("no credentials yet: run `cargo xtask mtn-sandbox setup` first".into());
        }
        let v: Value =
            serde_json::from_str(&read(&f)?).map_err(|e| format!("{}: {e}", f.display()))?;
        let s = |k: &str| jv(&v, k).as_str().unwrap_or("").to_owned();
        self.api_user = s("api_user");
        self.api_key = s("api_key");
        self.callback_host = s("provider_callback_host");
        self.access_token = s("access_token");
        self.token_expires_at = jv(&v, "token_expires_at").as_i64().unwrap_or(0);
        let (k, t) = (self.api_key.clone(), self.access_token.clone());
        self.add_secret(&k);
        self.add_secret(&t);
        Ok(())
    }

    fn mint_token(&mut self) -> R {
        let basic = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", self.api_user, self.api_key));
        self.add_secret(&basic);
        // JSON, not form-encoded: MTN rejects the form spelling of this grant.
        let r = self.call(
            "POST",
            "/collection/token/",
            "200",
            "{\"grant_type\":\"client_credentials\"}",
            &[
                format!("Authorization: Basic {basic}"),
                "Content-Type: application/json".into(),
            ],
        )?;
        let v: Value = serde_json::from_str(&r.body)
            .map_err(|_| "the token response was not JSON".to_owned())?;
        let token = jv(&v, "access_token").as_str().unwrap_or("").to_owned();
        if token.is_empty() {
            return Err("the token response had no access_token".into());
        }
        self.add_secret(&token);
        self.access_token = token;
        let expires_in = jv(&v, "expires_in").as_i64().unwrap_or(3600);
        self.token_expires_at = now_secs() + expires_in;
        info(&format!(
            "HTTP 200: access token received (expires in {expires_in}s, not shown)"
        ));
        Ok(())
    }

    fn ensure_token(&mut self) -> R {
        if now_secs() >= self.token_expires_at - 60 {
            title("The cached access token has expired; minting a new one");
            self.mint_token()?;
            self.save_state()?;
        }
        Ok(())
    }
}

fn title(s: &str) {
    println!("\n==> {s}");
}

fn info(s: &str) {
    println!("    {s}");
}

fn status_of(body: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(v) => jv(&v, "status").as_str().unwrap_or("NO_STATUS").to_owned(),
        Err(_) => "UNPARSEABLE".into(),
    }
}

fn cmd_setup(s: &mut Session) -> R {
    env_required(&["MTN_SUBSCRIPTION_KEY", "INSPECTOR_HOST"])?;
    check_subscription_key(&s.subscription_key)?;
    let key = s.subscription_key.clone();
    s.add_secret(&key);
    if s.state_file().exists() {
        return Err(format!(
            "credentials already exist in {}. Run `cargo xtask mtn-sandbox reset` first to create a new API user.",
            s.state_file().display()
        ));
    }
    s.callback_host = std::env::var("INSPECTOR_HOST").unwrap_or_default();
    if s.callback_host.contains("://") || s.callback_host.contains('/') {
        return Err("INSPECTOR_HOST must be a bare host such as webhook.site, not a URL".into());
    }
    std::fs::create_dir_all(s.evidence()).map_err(|e| e.to_string())?;
    let started = now_utc();

    title("1/3  Creating a sandbox API user");
    s.api_user = uuid_v4()?;
    info(&format!("X-Reference-Id (API user): {}", s.api_user));
    info(&format!("providerCallbackHost:      {}", s.callback_host));
    let body = json!({ "providerCallbackHost": s.callback_host }).to_string();
    let user = s.api_user.clone();
    s.call(
        "POST",
        "/v1_0/apiuser",
        "201",
        &body,
        &[
            format!("X-Reference-Id: {user}"),
            "Content-Type: application/json".into(),
        ],
    )?;
    info("HTTP 201: API user created");

    title("2/3  Creating an API key for that user");
    let r = s.call(
        "POST",
        &format!("/v1_0/apiuser/{user}/apikey"),
        "201",
        "",
        &[],
    )?;
    let v: Value = serde_json::from_str(&r.body)
        .map_err(|_| "the API key response was not JSON".to_owned())?;
    let api_key = jv(&v, "apiKey").as_str().unwrap_or("").to_owned();
    if api_key.is_empty() {
        return Err("the API key response had no apiKey field".into());
    }
    s.add_secret(&api_key);
    s.api_key = api_key;
    info("HTTP 201: API key received (not shown)");

    title("3/3  Minting a Collections access token");
    s.mint_token()?;
    s.save_state()?;

    let ev = json!({
        "setup_at": started,
        "api_user_reference_id": s.api_user,
        "provider_callback_host": s.callback_host,
        "calls": [
            {"call": "POST /v1_0/apiuser", "http_status": 201},
            {"call": "POST /v1_0/apiuser/{id}/apikey", "http_status": 201},
            {"call": "POST /collection/token/", "http_status": 200},
        ],
    });
    let text = serde_json::to_string_pretty(&ev).map_err(|e| e.to_string())?;
    write(
        &s.evidence().join("setup.json"),
        &format!("{}\n", s.redact(&text)),
    )?;

    title("Setup done");
    info("Evidence: evidence/setup.json");
    info("Next: set the inspector's answer, then run `cargo xtask mtn-sandbox pay 1 200`");
    Ok(())
}

struct Payment {
    n: String,
    answer: String,
    dir: PathBuf,
    reference: String,
    sent_at: String,
    accepted_at: String,
    body_empty: bool,
    outcome: String,
    succeeded_at: String,
    succeeded_at_local: String,
    inspector_url: String,
}

fn write_payment_json(s: &Session, p: &Payment) -> R {
    let polls_text = std::fs::read_to_string(p.dir.join("polls.log")).unwrap_or_default();
    let final_text =
        std::fs::read_to_string(p.dir.join("final-status-response.json")).unwrap_or_default();
    let nullable = |x: &str| {
        if x.is_empty() {
            Value::Null
        } else {
            Value::String(x.to_owned())
        }
    };
    let polls: Vec<Value> = polls_text
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut it = l.split(' ');
            json!({"at": it.next().unwrap_or(""), "status": it.next().unwrap_or("")})
        })
        .collect();
    let final_resp = if final_text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(final_text.trim())
            .unwrap_or_else(|_| Value::String(final_text.trim().to_owned()))
    };
    let v = json!({
        "payment": p.n.parse::<u64>().unwrap_or(0),
        "x_reference_id": nullable(&p.reference),
        "external_id": nullable(&p.reference),
        "target_environment": "sandbox",
        "callback_url": p.inspector_url,
        "inspector_configured_answer": p.answer,
        "request_sent_at": nullable(&p.sent_at),
        "accepted_at": nullable(&p.accepted_at),
        "accepted_body_empty": p.body_empty,
        "polls": polls,
        "outcome": if p.outcome.is_empty() { "ERROR" } else { p.outcome.as_str() },
        "succeeded_at": nullable(&p.succeeded_at),
        "succeeded_at_local": nullable(&p.succeeded_at_local),
        "final_status_response": final_resp,
    });
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    write(
        &p.dir.join("payment.json"),
        &format!("{}\n", s.redact(&text)),
    )
}

fn make_payment(s: &mut Session, p: &mut Payment) -> R {
    p.reference = uuid_v4()?;
    let body = json!({
        "amount": "5", "currency": "EUR", "externalId": p.reference,
        "payer": {"partyIdType": "MSISDN", "partyId": PAYER_MSISDN},
        "payerMessage": "vpay human test", "payeeNote": "vpay human test",
    })
    .to_string();
    title(&format!(
        "Payment {}: POST /collection/v1_0/requesttopay",
        p.n
    ));
    info(&format!(
        "X-Reference-Id: {} (also the externalId)",
        p.reference
    ));
    info(&format!("X-Callback-Url: {}", p.inspector_url));
    info(&format!("Inspector set to answer: {}", p.answer));

    let request = format!(
        "POST {BASE_URL}/collection/v1_0/requesttopay\nAuthorization: Bearer [REDACTED]\nOcp-Apim-Subscription-Key: [REDACTED]\nX-Reference-Id: {}\nX-Target-Environment: sandbox\nX-Callback-Url: {}\nContent-Type: application/json\n\n{body}\n",
        p.reference, p.inspector_url
    );
    write(&p.dir.join("request.txt"), &s.redact(&request))?;

    p.sent_at = now_utc();
    let token = s.access_token.clone();
    let r = s.call(
        "POST",
        "/collection/v1_0/requesttopay",
        "202",
        &body,
        &[
            format!("Authorization: Bearer {token}"),
            format!("X-Reference-Id: {}", p.reference),
            "X-Target-Environment: sandbox".into(),
            format!("X-Callback-Url: {}", p.inspector_url),
            "Content-Type: application/json".into(),
        ],
    )?;
    p.accepted_at = now_utc();
    write(
        &p.dir.join("response-202-headers.txt"),
        &s.redact(&r.headers),
    )?;
    if r.body.is_empty() {
        p.body_empty = true;
        info(&format!("HTTP 202 with an empty body at {}", p.accepted_at));
    } else {
        p.body_empty = false;
        write(
            &p.dir.join("response-202-body.txt"),
            &format!("{}\n", s.redact(&r.body)),
        )?;
        info(&format!(
            "HTTP 202 at {}, but the body was NOT empty (saved to response-202-body.txt)",
            p.accepted_at
        ));
    }
    Ok(())
}

fn poll_payment(s: &mut Session, p: &mut Payment) -> R {
    title(&format!(
        "Polling GET /collection/v1_0/requesttopay/{} every {POLL_INTERVAL_S}s (up to {POLL_TIMEOUT_S}s)",
        p.reference
    ));
    let start = Instant::now();
    loop {
        let token = s.access_token.clone();
        let r = s.call(
            "GET",
            &format!("/collection/v1_0/requesttopay/{}", p.reference),
            "200",
            "",
            &[
                format!("Authorization: Bearer {token}"),
                "X-Target-Environment: sandbox".into(),
            ],
        )?;
        let at = now_utc();
        let status = status_of(&r.body);
        let mut log = std::fs::read_to_string(p.dir.join("polls.log")).unwrap_or_default();
        log.push_str(&format!("{at} {status}\n"));
        write(&p.dir.join("polls.log"), &log)?;
        write(
            &p.dir.join("final-status-response.json"),
            &format!("{}\n", s.redact(&r.body)),
        )?;
        info(&format!("{at}  {status}"));

        if status == "SUCCESSFUL" {
            p.outcome = status;
            p.succeeded_at = at;
            p.succeeded_at_local = now_local();
            break;
        }
        // Sandbox status moves CREATED, then SUCCESSFUL. CREATED is not final.
        if status != "PENDING" && status != "CREATED" {
            p.outcome = status;
            break;
        }
        if start.elapsed() >= Duration::from_secs(POLL_TIMEOUT_S) {
            p.outcome = "GAVE_UP".into();
            break;
        }
        std::thread::sleep(Duration::from_secs(POLL_INTERVAL_S));
    }
    write_payment_json(s, p)?;
    match p.outcome.as_str() {
        "SUCCESSFUL" => {
            title(&format!(
                "Payment {} SUCCESSFUL at {} (local: {})",
                p.n, p.succeeded_at, p.succeeded_at_local
            ));
            info(&format!("Evidence: evidence/payment-{}/", p.n));
            info("Now check the inspector and fill in evidence-template.md.");
            Ok(())
        }
        "GAVE_UP" => Err(format!(
            "payment {} was still pending after {POLL_TIMEOUT_S}s. Re-check later with `cargo xtask mtn-sandbox status {}`",
            p.n, p.n
        )),
        other => Err(format!(
            "payment {} ended with status {other}; see evidence/payment-{}/final-status-response.json",
            p.n, p.n
        )),
    }
}

fn cmd_pay(s: &mut Session, args: &[String]) -> R {
    let n = args.first().cloned().unwrap_or_default();
    let answer = args.get(1).cloned().unwrap_or_else(|| "unspecified".into());
    if !valid_n(&n) {
        return Err(
            "usage: cargo xtask mtn-sandbox pay N [INSPECTOR_ANSWER], e.g. `pay 1 200`".into(),
        );
    }
    env_required(&["MTN_SUBSCRIPTION_KEY", "INSPECTOR_URL"])?;
    check_subscription_key(&s.subscription_key)?;
    let inspector_url = std::env::var("INSPECTOR_URL").unwrap_or_default();
    check_inspector_url(&inspector_url)?;
    let key = s.subscription_key.clone();
    s.add_secret(&key);
    s.load_state()?;

    let url_host = host_of(&inspector_url);
    // Compare hosts only: host_of drops any port, on both sides.
    if url_host != host_of(&s.callback_host) {
        return Err(format!(
            "INSPECTOR_URL's host ({url_host}) is not the providerCallbackHost registered at setup ({}). MTN requires them to match.",
            s.callback_host
        ));
    }
    let dir = s.evidence().join(format!("payment-{n}"));
    if dir.exists() {
        return Err(format!(
            "evidence/payment-{n} already exists. Move it away to re-run payment {n}."
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    s.save_errors_to = Some(dir.join("error.txt"));
    write(&dir.join("polls.log"), "")?;

    let mut p = Payment {
        n,
        answer,
        dir: dir.clone(),
        reference: String::new(),
        sent_at: String::new(),
        accepted_at: String::new(),
        body_empty: true,
        outcome: String::new(),
        succeeded_at: String::new(),
        succeeded_at_local: String::new(),
        inspector_url,
    };
    let result = (|| {
        s.ensure_token()?;
        make_payment(s, &mut p)?;
        poll_payment(s, &mut p)
    })();
    // A payment that stopped early still records its reference and timestamps.
    if !dir.join("payment.json").exists() {
        if p.outcome.is_empty() {
            p.outcome = "ERROR".into();
        }
        let _ = write_payment_json(s, &p);
    }
    result
}

fn cmd_status(s: &mut Session, args: &[String]) -> R {
    let n = args.first().cloned().unwrap_or_default();
    if !valid_n(&n) {
        return Err("usage: cargo xtask mtn-sandbox status N".into());
    }
    let dir = s.evidence().join(format!("payment-{n}"));
    if !dir.join("payment.json").is_file() {
        return Err(format!("no evidence/payment-{n}/payment.json"));
    }
    env_required(&["MTN_SUBSCRIPTION_KEY"])?;
    check_subscription_key(&s.subscription_key)?;
    let key = s.subscription_key.clone();
    s.add_secret(&key);
    s.load_state()?;
    s.ensure_token()?;

    let v: Value =
        serde_json::from_str(&read(&dir.join("payment.json"))?).map_err(|e| e.to_string())?;
    let reference = jv(&v, "x_reference_id").as_str().unwrap_or("").to_owned();
    if reference.is_empty() {
        return Err(format!(
            "payment {n} has no X-Reference-Id recorded (its request never got a 202)"
        ));
    }
    title(&format!("GET /collection/v1_0/requesttopay/{reference}"));
    s.save_errors_to = Some(dir.join("error-status.txt"));
    let token = s.access_token.clone();
    let r = s.call(
        "GET",
        &format!("/collection/v1_0/requesttopay/{reference}"),
        "200",
        "",
        &[
            format!("Authorization: Bearer {token}"),
            "X-Target-Environment: sandbox".into(),
        ],
    )?;
    let at = now_utc();
    let status = status_of(&r.body);
    let compact: String = at.chars().filter(|c| !matches!(c, '-' | ':')).collect();
    let file = format!("status-{compact}.json");
    write(&dir.join(&file), &format!("{}\n", s.redact(&r.body)))?;
    info(&format!(
        "{at}  {status} (saved to evidence/payment-{n}/{file})"
    ));
    Ok(())
}

/// Entry point: `args` is what follows `mtn-sandbox`.
pub fn run(root: &Path, args: &[String]) -> R {
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let rest = super::sh::rest(args);
    match cmd {
        "help" | "-h" | "--help" => {
            say(USAGE);
            Ok(())
        }
        "reset" => {
            rm_rf(&root.join("mtn-sandbox-test/.state"));
            say("Deleted .state/ (cached API key and token). evidence/ was not touched.");
            Ok(())
        }
        "setup" | "pay" | "status" => {
            super::sh::need("mtn-sandbox", &["curl"])?;
            let mut s = Session::new(root)?;
            match cmd {
                "setup" => cmd_setup(&mut s),
                "pay" => cmd_pay(&mut s, rest),
                _ => cmd_status(&mut s, rest),
            }
        }
        _ => Err(format!("unknown mtn-sandbox command `{cmd}`\n{USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timestamp_is_utc_iso() {
        assert_eq!(utc_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_iso(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(utc_iso(951_782_400), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn a_uuid_has_the_version_and_variant_bits() {
        let u = uuid_v4().expect("uuid");
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"), "{u}");
    }

    #[test]
    fn the_host_drops_everything_but_the_name() {
        assert_eq!(
            host_of("https://User@Webhook.Site:8443/abc?x=1#y"),
            "webhook.site"
        );
        assert_eq!(host_of("webhook.site"), "webhook.site");
    }

    #[test]
    fn a_subscription_key_must_be_32_hex_characters() {
        assert!(check_subscription_key(&"a".repeat(32)).is_ok());
        assert!(check_subscription_key(&"a".repeat(31)).is_err());
        assert!(check_subscription_key(&format!("{}z", "a".repeat(31))).is_err());
        assert!(check_subscription_key(&format!("{} ", "a".repeat(31))).is_err());
    }

    #[test]
    fn the_inspector_url_must_be_https_and_carry_no_fragment() {
        assert!(check_inspector_url("https://webhook.site/abc").is_ok());
        assert!(check_inspector_url("https://webhook.site/#!/abc").is_err());
        assert!(check_inspector_url("http://webhook.site/abc").is_err());
    }

    #[test]
    fn a_payment_number_is_a_positive_integer() {
        assert!(valid_n("1") && valid_n("12"));
        assert!(!valid_n("0") && !valid_n("01") && !valid_n("") && !valid_n("a"));
    }

    #[test]
    fn the_status_is_read_from_the_body() {
        assert_eq!(status_of("{\"status\":\"SUCCESSFUL\"}"), "SUCCESSFUL");
        assert_eq!(status_of("{}"), "NO_STATUS");
        assert_eq!(status_of("<html>"), "UNPARSEABLE");
    }
}

//! The local demo stack and the end-to-end suites that run against it: throwaway keys and the
//! server's demo overlay, `demo-*`, the Cypress specs, the Stripe-compat suite and the live SDK suite.

use std::path::{Path, PathBuf};

use base64::Engine;

use super::dev::pnpm;
use super::sh::{
    Cmd, R, TempDir, cargo, chmod, copy_dir, hex, http_ok, need, poll_until, random_bytes, read,
    rm_rf, say, walk, write, write_private,
};

/// The ports and names of the demo stack. Each can be set with the environment variable of the same
/// name the compose files read (`VPAY_DEMO_PORT` and so on).
#[derive(Clone)]
pub struct Demo {
    pub project: String,
    pub port: String,
    pub receiver_port: String,
    pub orange_port: String,
    pub checkout_port: String,
    pub shop_port: String,
    pub dashboard_port: String,
    pub fixture_port: String,
    pub dashboard_merchant: String,
    pub staff_email: String,
    pub staff_name: String,
}

const COMPOSE_FILES: [&str; 3] = ["compose.yml", "compose.e2e.yml", "compose.demo.yml"];
const DEMO_SERVICES: &[&str] = &[
    "postgres",
    "wiremock-mtn",
    "wiremock-orange",
    "wiremock-webhook",
    "vpay-server",
    "vpay-worker",
    "vpay-checkout",
    "vpay-shop",
    "dashboard",
];
const COMPAT_SERVICES: &[&str] = &[
    "postgres",
    "wiremock-mtn",
    "wiremock-orange",
    "wiremock-webhook",
    "vpay-server",
    "vpay-worker",
];

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

impl Demo {
    pub fn from_env() -> Demo {
        let merchant = env_or("VPAY_DEMO_DASHBOARD_MERCHANT", "shop-merchant-tenant");
        Demo {
            project: env_or("VPAY_DEMO_PROJECT", "vpay-demo"),
            port: env_or("VPAY_DEMO_PORT", "8080"),
            receiver_port: env_or("VPAY_DEMO_RECEIVER_PORT", "8083"),
            orange_port: env_or("VPAY_DEMO_ORANGE_PORT", "8082"),
            checkout_port: env_or("VPAY_DEMO_CHECKOUT_PORT", "3080"),
            shop_port: env_or("VPAY_DEMO_SHOP_PORT", "3001"),
            dashboard_port: env_or("VPAY_DEMO_DASHBOARD_PORT", "3000"),
            fixture_port: env_or("VPAY_DEMO_FIXTURE_PORT", "4180"),
            dashboard_merchant: merchant,
            staff_email: env_or("VPAY_DEMO_STAFF_EMAIL", "ada@example.test"),
            staff_name: env_or("VPAY_DEMO_STAFF_NAME", "Ada Demo"),
        }
    }

    pub fn staff_password_file(&self) -> String {
        format!(".e2e/{}/staff-password.txt", self.project)
    }

    /// `docker compose -f ... <args>` with the demo's environment set, run from the repository root.
    pub fn compose(&self, root: &Path, args: &[&str]) -> Cmd {
        let mut c = Cmd::new("docker").arg("compose");
        for f in COMPOSE_FILES {
            c = c.args(["-f", f]);
        }
        self.with_env(c.args(args).dir(root))
    }

    pub fn with_env(&self, c: Cmd) -> Cmd {
        c.env("VPAY_DEMO_PROJECT", &self.project)
            .env("VPAY_DEMO_PORT", &self.port)
            .env("VPAY_DEMO_RECEIVER_PORT", &self.receiver_port)
            .env("VPAY_DEMO_ORANGE_PORT", &self.orange_port)
            .env("VPAY_DEMO_CHECKOUT_PORT", &self.checkout_port)
            .env("VPAY_DEMO_SHOP_PORT", &self.shop_port)
            .env("VPAY_DEMO_DASHBOARD_PORT", &self.dashboard_port)
    }

    fn url(&self, port: &str) -> String {
        format!("http://localhost:{port}")
    }
}

/// `cargo xtask gen-e2e-signing-key`: a throwaway RSA key for the demo's OAuth signing.
pub fn gen_e2e_signing_key(root: &Path) -> R {
    need("gen-e2e-signing-key", &["openssl"])?;
    let key = root.join(".e2e/oauth-signing-key.pem");
    std::fs::create_dir_all(root.join(".e2e")).map_err(|e| e.to_string())?;
    if key.exists() {
        say("gen-e2e-signing-key: .e2e/oauth-signing-key.pem already exists, keeping it");
        return Ok(());
    }
    let out = Cmd::new("openssl")
        .args([
            "genpkey",
            "-algorithm",
            "RSA",
            "-pkeyopt",
            "rsa_keygen_bits:3072",
            "-out",
        ])
        .arg(key.display().to_string())
        .capture()?;
    if !out.status.success() {
        return Err(format!(
            "gen-e2e-signing-key: openssl failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    chmod(&key, 0o644)?;
    say("gen-e2e-signing-key: wrote .e2e/oauth-signing-key.pem (throwaway, 3072-bit RSA, PKCS#8)");
    Ok(())
}

fn self_cmd(args: &[&str]) -> R<Cmd> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(Cmd::new(&exe.display().to_string()).args(args))
}

/// `cargo xtask gen-envelope-keys`: the server's current and next envelope keys.
pub fn gen_envelope_keys(root: &Path) -> R {
    let dir = root.join(".e2e/envelope");
    if ["current.seed", "current.pub", "next.seed", "next.pub"]
        .iter()
        .all(|f| dir.join(f).exists())
    {
        say(&format!(
            "gen-envelope-keys: {} already holds the server's current and next keys, keeping them",
            ".e2e/envelope"
        ));
        return Ok(());
    }
    rm_rf(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for name in ["current", "next"] {
        self_cmd(&[
            "gen-envelope-key",
            "--out",
            ".e2e/envelope",
            "--name",
            name,
            "--world-readable",
        ])?
        .dir(root)
        .capture()?;
    }
    say(
        "gen-envelope-keys: wrote .e2e/envelope/current.{seed,pub} and .e2e/envelope/next.{seed,pub} (throwaway Ed25519, mode 0644)",
    );
    Ok(())
}

/// Replace every `localhost:<digits>/stub-hosted-page` with the same URL on `port`.
pub fn substitute_stub_port(text: &str, port: &str) -> String {
    let needle = "localhost:";
    let tail = "/stub-hosted-page";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(needle) {
        let after = &rest[i + needle.len()..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && after[digits..].starts_with(tail) {
            out.push_str(&rest[..i]);
            out.push_str(&format!("{needle}{port}{tail}"));
            rest = &after[digits + tail.len()..];
        } else {
            out.push_str(&rest[..i + needle.len()]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The port of every `localhost:<port>/stub-hosted-page` in `text`.
fn stub_ports(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("localhost:") {
        let after = &rest[i + 10..];
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() && after[digits.len()..].starts_with("/stub-hosted-page") {
            v.push(digits.clone());
        }
        rest = after;
    }
    v
}

fn add_read_bits(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut all = vec![dir.to_path_buf()];
        all.extend(walk(dir));
        for p in all {
            if let Ok(m) = p.metadata() {
                let mut mode = m.permissions().mode() | 0o444;
                if p.is_dir() {
                    mode |= 0o111;
                }
                let _ = chmod(&p, mode);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// The lines under the top-level key `header:` up to the next top-level line.
pub fn block_of(overlay: &str, header: &str) -> Vec<String> {
    let h = format!("{header}:");
    let mut inside = false;
    let mut out = Vec::new();
    for l in overlay.lines() {
        if l == h {
            inside = true;
            continue;
        }
        if inside && l.starts_with(|c: char| !c.is_whitespace()) {
            inside = false;
        }
        if inside {
            out.push(l.to_owned());
        }
    }
    out
}

/// The `n` lines after the first line equal to `header` (`grep -A<n>` without the match itself).
fn after(overlay: &str, header: &str, n: usize) -> Vec<String> {
    let ls: Vec<&str> = overlay.lines().collect();
    let mut out = Vec::new();
    for (i, l) in ls.iter().enumerate() {
        if *l == header {
            out.extend(ls.iter().skip(i + 1).take(n).map(|s| (*s).to_owned()));
        }
    }
    out
}

fn any_line(text: &str, f: impl Fn(&str) -> bool) -> bool {
    text.lines().any(f)
}

/// `^\s*key: value$`-style: the trimmed line starts with `prefix`.
fn trimmed_starts(l: &str, prefix: &str) -> bool {
    l.trim_start().starts_with(prefix)
}

/// The mtn_momo provider's `currency:` line is `XAF`.
pub fn mtn_settles_xaf(overlay: &str) -> bool {
    let mut in_mtn = false;
    for l in overlay.lines() {
        let t = l.trim();
        if t.starts_with('-') && t[1..].trim() == "code: mtn_momo" {
            in_mtn = true;
            continue;
        }
        if in_mtn && l.starts_with(|c: char| !c.is_whitespace()) {
            in_mtn = false;
        }
        if in_mtn && t.starts_with("- code:") {
            in_mtn = false;
        }
        if in_mtn && t == "currency: XAF" {
            return true;
        }
    }
    false
}

/// What is wrong with an existing overlay, as the message to print, or `None` when it is current.
pub fn overlay_problem(
    overlay: &str,
    d: &Demo,
    staff_env: &str,
    cose_demo: Option<&str>,
    cose_shop: Option<&str>,
) -> Option<String> {
    let has = |f: &dyn Fn(&str) -> bool| any_line(overlay, f);
    let merchant_id = has(&|l| trimmed_starts(l, "merchant_id:"));
    let webhooks = has(&|l| {
        l.trim_end() != "" && l.starts_with(char::is_whitespace) && l.trim() == "webhooks:"
    }) && has(&|l| {
        l.starts_with(char::is_whitespace)
            && l.trim_start().starts_with("url: http://wiremock-webhook")
    });
    let private_targets = has(&|l| trimmed_starts(l, "allow_private_targets:"));
    let publishable = has(&|l| trimmed_starts(l, "publishable_keys:"));
    let public_base =
        has(&|l| l.trim_start() == format!("public_base_url: http://localhost:{}", d.port));
    let shop_client = has(&|l| {
        l.trim_start().strip_prefix('-').is_some_and(|r| {
            r.starts_with(char::is_whitespace) && r.trim_start() == "client_id: shop-merchant"
        })
    });
    let shop_origin = overlay.contains(&format!(
        "checkout_origins: [\"http://localhost:{}\"]",
        d.shop_port
    ));
    let dash_binding = after(overlay, "dashboard:", 1)
        .iter()
        .any(|l| *l == format!("  merchant_id: {}", d.dashboard_merchant));
    let auth_methods = after(overlay, "auth:", 1)
        .iter()
        .any(|l| l == "  methods: [keypair, hmac_webhooks, human_login]");
    let dash_block = block_of(overlay, "dashboard_client");
    let dashboard_client = dash_block
        .iter()
        .any(|l| l == "  client_id: vpay-dashboard")
        && dash_block
            .iter()
            .any(|l| *l == format!("  merchant_id: {}", d.dashboard_merchant))
        && dash_block.iter().any(|l| {
            *l == format!(
                "    - http://localhost:{}/dash/v1/callback",
                d.dashboard_port
            )
        })
        && dash_block.iter().any(|l| l == "  scope: dashboard:read");
    let staff_block = block_of(overlay, "staff_auth");
    let staff_auth = staff_block
        .iter()
        .any(|l| l.contains("  password_pepper: ${VPAY_STAFF_PEPPER}"))
        && staff_block
            .iter()
            .any(|l| l.contains("  totp_encryption_key: ${VPAY_STAFF_TOTP_KEY}"))
        && !staff_env.is_empty()
        && staff_env.lines().any(|l| {
            l.strip_prefix("VPAY_STAFF_PEPPER=")
                .is_some_and(|v| v.chars().count() >= 32)
        })
        && staff_env.lines().any(|l| {
            l.strip_prefix("VPAY_STAFF_TOTP_KEY=").is_some_and(|v| {
                v.len() == 43
                    && v.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            })
        });
    let cose_keys = match (cose_demo, cose_shop) {
        (Some(a), Some(b)) => {
            overlay.contains(&format!(
                "cose_keys: [{{ public_key: \"{a}\", label: demo }}]"
            )) && overlay.contains(&format!(
                "cose_keys: [{{ public_key: \"{b}\", label: shop }}]"
            ))
        }
        _ => false,
    };
    let checkout_base = after(overlay, "checkout:", 2)
        .iter()
        .any(|l| *l == format!("  public_base_url: http://localhost:{}", d.checkout_port));
    let scopes = overlay.contains("account_holders:read");
    let deployment = block_of(overlay, "deployment");
    let legal_entity = deployment.iter().any(|l| l == "  legal_entity:")
        && deployment.iter().any(|l| l == "    id: vpay-demo-company")
        && overlay
            .lines()
            .filter(|l| {
                l.starts_with(char::is_whitespace)
                    && l.trim_start() == "legal_entity: vpay-demo-company"
            })
            .count()
            == 2;
    let xaf = mtn_settles_xaf(overlay);

    let p = |m: String| Some(m);
    if !merchant_id {
        return p("predates the required `merchant_id` field".into());
    }
    if !webhooks {
        return p("is missing the merchant's `webhooks` endpoint list".into());
    }
    if !private_targets {
        return p("predates the `webhooks.allow_private_targets` flag".into());
    }
    if !publishable {
        return p("predates the `publishable_keys` block".into());
    }
    if !public_base {
        return p(format!(
            "was generated for a different demo_port than {}",
            d.port
        ));
    }
    if !shop_client {
        return p("has no `shop-merchant` registration".into());
    }
    if !shop_origin {
        return p(format!(
            "does not allow http://localhost:{} to frame the checkout page",
            d.shop_port
        ));
    }
    if !dash_binding {
        return p(format!(
            "does not bind the dashboard to {}",
            d.dashboard_merchant
        ));
    }
    if !auth_methods {
        return p(
            "does not run auth.methods [keypair, hmac_webhooks, human_login] (ADR-0037)".into(),
        );
    }
    if !dashboard_client {
        return p(format!(
            "has no dashboard_client for {} on port {}",
            d.dashboard_merchant, d.dashboard_port
        ));
    }
    if !staff_auth {
        return p("or the staff env file does not carry the staff_auth secrets".into());
    }
    if !cose_keys {
        return p(
            "does not register the merchants' current Ed25519 signing keys (cose_keys)".into(),
        );
    }
    if !scopes {
        return p("is missing account_holders:read scope for demo-merchant".into());
    }
    if !checkout_base {
        return p(format!(
            "was generated for a different demo_checkout_port than {}",
            d.checkout_port
        ));
    }
    if !legal_entity {
        return p("predates RFC-0009 Phase A1 `legal_entity`".into());
    }
    if !xaf {
        return p("does not settle `mtn_momo` in XAF".into());
    }
    None
}

const OVERLAY_TEMPLATE: &str = r#"deployment:
  name: vpay-demo
  public_base_url: http://localhost:@DEMO_PORT@
  legal_entity:
    id: vpay-demo-company
    name: vPay Demo Company
auth:
  methods: [keypair, hmac_webhooks, human_login]
providers:
  - code: mtn_momo
    host:
      url: http://wiremock-mtn:8080
      label: mtn-sandbox-wiremock
    currency: XAF
    settings:
      subscription_key_header: Ocp-Apim-Subscription-Key
      target_environment: sandbox
      api_user: ${MTN_API_USER}
      disbursement_api_user: ${MTN_DISBURSEMENT_API_USER}
    credentials:
      subscription_key: ${MTN_SUBSCRIPTION_KEY}
      api_key: ${MTN_API_KEY}
      disbursement_subscription_key: ${MTN_DISBURSEMENT_SUBSCRIPTION_KEY}
      disbursement_api_key: ${MTN_DISBURSEMENT_API_KEY}
  - code: orange_money
    host:
      url: http://wiremock-orange:8080/orange-money-webpay/dev
      label: orange-sandbox-wiremock
    currency: XAF
    settings:
      env: dev
      lang: en
    credentials:
      merchant_key: ${ORANGE_MERCHANT_KEY}
      client_id: ${ORANGE_CLIENT_ID}
      client_secret: ${ORANGE_CLIENT_SECRET}
checkout:
  public_base_url: http://localhost:@CHECKOUT_PORT@
webhooks:
  allow_private_targets: true
dashboard:
  merchant_id: @DASHBOARD_MERCHANT@
dashboard_client:
  client_id: vpay-dashboard
  merchant_id: @DASHBOARD_MERCHANT@
  redirect_uris:
    - http://localhost:@DASHBOARD_PORT@/dash/v1/callback
  scope: dashboard:read
staff_auth:
  password_pepper: ${VPAY_STAFF_PEPPER}
  totp_encryption_key: ${VPAY_STAFF_TOTP_KEY}
  rate_limits:
    sign_in: { attempts: 100, window_seconds: 300 }
merchant_clients:
  - client_id: demo-merchant
    merchant_id: demo-merchant-tenant
    legal_entity: vpay-demo-company
    cose_keys: [{ public_key: "@COSE_DEMO@", label: demo }]
    scopes: ["payments:write", "account_holders:read"]
    publishable_keys: ["pk_test_demomerchantsandbox01"]
    webhooks:
      - id: demo
        url: http://wiremock-webhook:8080/webhooks
        secrets: ["${MERCHANT_WEBHOOK_SECRET}"]
  - client_id: shop-merchant
    merchant_id: shop-merchant-tenant
    legal_entity: vpay-demo-company
    cose_keys: [{ public_key: "@COSE_SHOP@", label: shop }]
    scopes: ["payments:write"]
    publishable_keys: ["pk_test_shopmerchantsandbox1"]
    checkout_origins: ["http://localhost:@SHOP_PORT@"]
    webhooks:
      - id: shop
        url: http://vpay-shop:3000/api/vpay/webhook
        secrets: ["${SHOP_WEBHOOK_SECRET}"]
"#;

/// The demo overlay of the server's configuration, for these ports and merchant.
pub fn render_overlay(d: &Demo, cose_demo: &str, cose_shop: &str) -> String {
    OVERLAY_TEMPLATE
        .replace("@DEMO_PORT@", &d.port)
        .replace("@CHECKOUT_PORT@", &d.checkout_port)
        .replace("@DASHBOARD_MERCHANT@", &d.dashboard_merchant)
        .replace("@DASHBOARD_PORT@", &d.dashboard_port)
        .replace("@SHOP_PORT@", &d.shop_port)
        .replace("@COSE_DEMO@", cose_demo)
        .replace("@COSE_SHOP@", cose_shop)
}

/// The generated 43-character TOTP key: 32 random bytes, base64url without padding.
pub fn totp_key(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn jwk_from_output(out: &str) -> R<serde_json::Value> {
    let line = out
        .lines()
        .find(|l| l.starts_with("{\"kty\""))
        .ok_or_else(|| {
            format!("gen-demo-keys: FAIL — could not find the public JWK in xtask's output:\n{out}")
        })?;
    serde_json::from_str(line).map_err(|e| format!("gen-demo-keys: the JWK is not JSON: {e}"))
}

/// `cargo xtask gen-demo-keys`: the throwaway keys and the server overlay the demo stack mounts.
pub fn gen_demo_keys(root: &Path, d: &Demo) -> R {
    gen_e2e_signing_key(root)?;
    gen_envelope_keys(root)?;
    need("gen-demo-keys", &["cargo", "openssl"])?;
    if d.dashboard_merchant != "demo-merchant-tenant"
        && d.dashboard_merchant != "shop-merchant-tenant"
    {
        return Err(format!(
            "gen-demo-keys: FAIL — the dashboard merchant is '{}', which is neither tenant this overlay registers. It must be one of:\ngen-demo-keys:   shop-merchant-tenant  what examples/shop pays as (the default)\ngen-demo-keys:   demo-merchant-tenant  what `cargo xtask demo-walk` pays as",
            d.dashboard_merchant
        ));
    }
    let show = |p: &Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
    let orange_src = root.join("backends/tests/conformance/wiremock/orange");
    let orange_gen = root.join(format!(".e2e/{}/wiremock-orange", d.project));
    let mapping = read(&orange_src.join("mappings/webpayment.json"))?;
    if stub_ports(&mapping).is_empty() {
        return Err(format!(
            "gen-demo-keys: FAIL — no /stub-hosted-page payment_url found in\ngen-demo-keys:   {}/mappings/webpayment.json\ngen-demo-keys: the demo's redirect leg would have nothing to point a browser at,\ngen-demo-keys: and this job would have nothing to substitute a port into.",
            orange_src.display()
        ));
    }
    rm_rf(&orange_gen);
    copy_dir(&orange_src, &orange_gen)?;
    let mut substituted = 0;
    for f in walk(&orange_gen)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
    {
        let text = read(&f)?;
        let new = substitute_stub_port(&text, &d.orange_port);
        if new != text {
            write(&f, &new)?;
        }
    }
    for f in walk(&orange_gen) {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        for p in stub_ports(&text) {
            if p != d.orange_port {
                return Err(format!(
                    "gen-demo-keys: FAIL — {} still names port {p} in a payer-facing URL; it must be {}.",
                    f.display(),
                    d.orange_port
                ));
            }
        }
        substituted += text.lines().filter(|l| !stub_ports(l).is_empty()).count();
    }
    if substituted == 0 {
        return Err(format!(
            "gen-demo-keys: FAIL — wrote {} with no payer-facing URL in it.",
            show(&orange_gen)
        ));
    }
    add_read_bits(&orange_gen);
    say(&format!(
        "gen-demo-keys: wrote {} — {substituted} payer-facing URLs on localhost:{}",
        show(&orange_gen),
        d.orange_port
    ));

    let e2e = root.join(".e2e");
    let key = e2e.join("demo-merchant/oauth-signing-key.pem");
    let shop_key = e2e.join("shop-merchant/oauth-signing-key.pem");
    let overlay_path = e2e.join("application-demo.yml");
    let staff_env_path = e2e.join("staff-auth.env");
    let demo_seed = e2e.join("demo-merchant/signing.seed");
    let shop_seed = e2e.join("shop-merchant/signing.seed");
    let demo_pub = e2e.join("demo-merchant/signing.pub");
    let shop_pub = e2e.join("shop-merchant/signing.pub");
    let all = [
        &key,
        &shop_key,
        &overlay_path,
        &demo_seed,
        &shop_seed,
        &staff_env_path,
    ];
    let names = format!(
        "{}, {}, {}, {}, {} and {}",
        show(&key),
        show(&shop_key),
        show(&demo_seed),
        show(&shop_seed),
        show(&staff_env_path),
        show(&overlay_path)
    );
    if all.iter().all(|p| p.exists()) {
        let overlay = read(&overlay_path)?;
        let staff_env = read(&staff_env_path).unwrap_or_default();
        let cose_demo = read(&demo_pub).ok().map(|t| t.trim().to_owned());
        let cose_shop = read(&shop_pub).ok().map(|t| t.trim().to_owned());
        match overlay_problem(
            &overlay,
            d,
            &staff_env,
            cose_demo.as_deref(),
            cose_shop.as_deref(),
        ) {
            None => {
                say(&format!(
                    "gen-demo-keys: {names} already exist, keeping them"
                ));
                return Ok(());
            }
            Some(why) => say(&format!(
                "gen-demo-keys: {} {why} — regenerating the pair",
                show(&overlay_path)
            )),
        }
    } else if all.iter().any(|p| p.exists()) {
        say(&format!(
            "gen-demo-keys: {names} are out of sync — regenerating all of them"
        ));
    }
    for p in all
        .iter()
        .map(|p| p.to_path_buf())
        .chain([demo_pub.clone(), shop_pub.clone()])
    {
        rm_rf(&p);
    }
    for stale in walk_staff_passwords(&e2e) {
        rm_rf(&stale);
        eprintln!(
            "gen-demo-keys: removed {} — it belonged to the staff_auth pepper this run replaces",
            stale.display()
        );
        eprintln!(
            "gen-demo-keys: a stack that is already up still holds members hashed under the old pepper; `cargo xtask demo-down` before bringing it up again"
        );
    }
    let generated = self_cmd(&["gen-signing-key", "--out", ".e2e/demo-merchant"])?
        .dir(root)
        .output()?;
    jwk_from_output(&generated)?;
    let shop_generated = self_cmd(&["gen-signing-key", "--out", ".e2e/shop-merchant"])?
        .dir(root)
        .output()?;
    jwk_from_output(&shop_generated)?;
    self_cmd(&[
        "gen-envelope-key",
        "--out",
        ".e2e/demo-merchant",
        "--name",
        "signing",
    ])?
    .dir(root)
    .capture()?;
    self_cmd(&[
        "gen-envelope-key",
        "--out",
        ".e2e/shop-merchant",
        "--name",
        "signing",
        "--world-readable",
    ])?
    .dir(root)
    .capture()?;
    let cose_demo = read(&demo_pub)?.trim().to_owned();
    let cose_shop = read(&shop_pub)?.trim().to_owned();

    let pepper = hex(&random_bytes(32)?);
    let totp = totp_key(&random_bytes(32)?);
    if pepper.len() != 64 || totp.len() != 43 {
        return Err(format!(
            "gen-demo-keys: FAIL — could not generate the staff_auth secrets (pepper {} chars, TOTP key {} chars; expected 64 and 43)",
            pepper.len(),
            totp.len()
        ));
    }
    write_private(
        &staff_env_path,
        &format!("VPAY_STAFF_PEPPER={pepper}\nVPAY_STAFF_TOTP_KEY={totp}\n"),
        0o600,
    )?;
    chmod(&shop_key, 0o644)?;
    write(&overlay_path, &render_overlay(d, &cose_demo, &cose_shop))?;
    chmod(&overlay_path, 0o644)?;
    say(&format!(
        "gen-demo-keys: wrote {} (3072-bit RSA, mode 0600, host-only)",
        show(&key)
    ));
    say(&format!(
        "gen-demo-keys: wrote {} (3072-bit RSA, mode 0644, mounted into vpay-shop)",
        show(&shop_key)
    ));
    say(&format!(
        "gen-demo-keys: wrote {} (Ed25519, mode 0600, host-only) and {} (mode 0644, mounted into vpay-shop)",
        show(&demo_seed),
        show(&shop_seed)
    ));
    say(&format!(
        "gen-demo-keys: wrote {} (the staff_auth pepper and TOTP key, mode 0600, host-only)",
        show(&staff_env_path)
    ));
    say(&format!(
        "gen-demo-keys: wrote {} — client_id=demo-merchant, client_id=shop-merchant; auth.methods [keypair, hmac_webhooks, human_login]",
        show(&overlay_path)
    ));
    say(
        "gen-demo-keys: both rails settle XAF in this overlay (config/application.yml keeps mtn_momo on EUR — the sandbox's own currency)",
    );
    Ok(())
}

fn walk_staff_passwords(e2e: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(e2e) {
        for e in rd.flatten() {
            let p = e.path().join("staff-password.txt");
            if p.is_file() {
                v.push(p);
            }
        }
    }
    v.sort();
    v
}

fn wait_healthz(job: &str, root: &Path, d: &Demo, server_log_hint: bool) -> R {
    say(&format!(
        "{job}: waiting for http://localhost:{}/healthz",
        d.port
    ));
    let url = format!("http://localhost:{}/healthz", d.port);
    if poll_until(120, 2, |_| http_ok(&url, 10)) {
        return Ok(());
    }
    let _ = d.compose(root, &["ps"]).ok();
    let _ = d
        .compose(root, &["logs", "--tail", "80", "vpay-server"])
        .ok();
    if server_log_hint {
        eprintln!("{job}: (exit 78 in that log means a config/CLI prerequisite is missing)");
    }
    Err(format!(
        "{job}: FAIL — /healthz did not answer within 120s. Last 80 log lines are above."
    ))
}

pub fn demo_up(root: &Path, d: &Demo) -> R {
    gen_demo_keys(root, d)?;
    need("demo-up", &["docker", "curl"])?;
    say(&format!(
        "demo-up: project {}, server :{}, receiver :{}, orange stub :{}",
        d.project, d.port, d.receiver_port, d.orange_port
    ));
    say(&format!(
        "demo-up: checkout page :{}, dashboard :{}, shop :{}",
        d.checkout_port, d.dashboard_port, d.shop_port
    ));
    let mut args = vec!["up", "-d", "--build", "--wait"];
    args.extend(DEMO_SERVICES);
    d.compose(root, &args).run()?;
    wait_healthz("demo-up", root, d, true)?;
    say("demo-up: /healthz answered");
    Ok(())
}

pub fn demo_walk(root: &Path, d: &Demo) -> R {
    need("demo-walk", &["cargo", "curl"])?;
    if !http_ok(&format!("http://localhost:{}/healthz", d.port), 5) {
        return Err(format!(
            "demo-walk: FAIL — nothing answers http://localhost:{}/healthz.\ndemo-walk: bring the stack up first: cargo xtask demo-up",
            d.port
        ));
    }
    let status = cargo()
        .args(["run", "-q", "-p", "merchant-demo"])
        .env("VPAY_BASE_URL", d.url(&d.port))
        .env("VPAY_RECEIVER_URL", d.url(&d.receiver_port))
        .dir(root)
        .status()?;
    println!();
    println!("  server      {}", d.url(&d.port));
    println!(
        "  discovery   {}/v1/oauth/.well-known/openid-configuration",
        d.url(&d.port)
    );
    println!("  receiver    {}/__admin/requests", d.url(&d.receiver_port));
    println!(
        "  checkout    {}/healthz  (vpay's own payment page)",
        d.url(&d.checkout_port)
    );
    println!(
        "  shop        {}                (the demo merchant's storefront)",
        d.url(&d.shop_port)
    );
    println!("  orange stub {}/__admin/requests", d.url(&d.orange_port));
    println!("  (an orange_money confirm answers next_action.redirect_to_url.url on that host:");
    println!("   open it for the RAIL's stub hosted page, with a Pay link and a Cancel link)");
    println!(
        "  rail journal  docker compose {} exec wiremock-mtn curl -s localhost:8080/__admin/requests",
        COMPOSE_FILES
            .iter()
            .map(|f| format!("-f {f}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    println!(
        "  dashboard   {}  (staff sign-in; reads no /dash/v1 until VP-6b — docs/runbooks/demo.md)",
        d.url(&d.dashboard_port)
    );
    println!();
    println!("  tear down with: cargo xtask demo-down");
    if status.success() {
        Ok(())
    } else {
        Err(format!("demo-walk: merchant-demo failed ({status})"))
    }
}

pub fn demo_status(root: &Path, d: &Demo) -> R {
    say(&format!(
        "demo-status: project {}, server :{}, receiver :{}, orange stub :{}",
        d.project, d.port, d.receiver_port, d.orange_port
    ));
    say(&format!(
        "demo-status: checkout page :{}, dashboard :{}, shop :{}",
        d.checkout_port, d.dashboard_port, d.shop_port
    ));
    let _ = d.compose(root, &["ps"]).ok();
    println!();
    say("demo-status: every vpay-ish container on this machine —");
    let _ = Cmd::new("docker")
        .args([
            "ps",
            "-a",
            "--filter",
            "name=vpay",
            "--format",
            "table {{.Names}}\t{{.Status}}\t{{.Ports}}",
        ])
        .ok();
    Ok(())
}

pub fn demo_down(root: &Path, d: &Demo) -> R {
    d.compose(root, &["down", "-v"]).run()?;
    rm_rf(&root.join(d.staff_password_file()));
    say(&format!(
        "demo-down: project {} is gone (containers and volumes)",
        d.project
    ));
    Ok(())
}

/// The last non-blank line of `stdout`, which `staff add` prints as the one-time password.
pub fn password_from(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.to_owned())
}

/// `cargo xtask demo-staff`: create the dashboard's staff member against the running stack.
pub fn demo_staff(root: &Path, d: &Demo) -> R {
    let out = root.join(d.staff_password_file());
    std::fs::create_dir_all(out.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
    let res = d
        .compose(
            root,
            &[
                "run",
                "--rm",
                "--no-deps",
                "-T",
                "vpay-server",
                "staff",
                "add",
                "--merchant",
                &d.dashboard_merchant,
                "--email",
                &d.staff_email,
                "--name",
                &d.staff_name,
            ],
        )
        .capture()?;
    let stderr = String::from_utf8_lossy(&res.stderr).into_owned();
    if !res.status.success() {
        let have = std::fs::metadata(&out)
            .map(|m| m.len() > 0)
            .unwrap_or(false);
        if have && stderr.contains("staff_members_email_key") {
            say(&format!(
                "demo-staff: {} already exists; keeping the password in {}",
                d.staff_email,
                out.display()
            ));
            return Ok(());
        }
        eprint!("{stderr}");
        return Err(format!(
            "demo-staff: FAIL — `staff add` exited {} without reporting that the member already exists; any password in {} is not evidence of one.\ndemo-staff: a one-time password is printed ONCE and only its hash is stored, so if\ndemo-staff: the account exists its password cannot be recovered. `cargo xtask demo-down`\ndemo-staff: (which deletes the volumes) and start again.",
            res.status.code().unwrap_or(-1),
            out.display()
        ));
    }
    let stdout = String::from_utf8_lossy(&res.stdout).into_owned();
    let Some(password) = password_from(&stdout) else {
        eprint!("{stderr}");
        return Err(
            "demo-staff: FAIL — `staff add` succeeded but printed nothing on stdout.".into(),
        );
    };
    if password.starts_with("stf_") {
        return Err(format!(
            "demo-staff: FAIL — {} was created as {password} but `staff add` printed an id, not a password:\ndemo-staff: this stack does not serve human_login. The generated overlay does, so\ndemo-staff: it is stale: `cargo xtask demo-down`, `rm .e2e/application-demo.yml`, `cargo xtask gen-demo-keys`, start again.",
            d.staff_email
        ));
    }
    if write_private(&out, &password, 0o600).is_err()
        || std::fs::metadata(&out)
            .map(|m| m.len() == 0)
            .unwrap_or(true)
    {
        return Err(format!(
            "demo-staff: FAIL — {} was created but the password could not\ndemo-staff: be written to {}, and it is printed once. `cargo xtask demo-down` (which\ndemo-staff: deletes the volumes) and start again.",
            d.staff_email,
            out.display()
        ));
    }
    say(&format!(
        "demo-staff: created {} for {}; the one-time password is in {}",
        d.staff_email,
        d.dashboard_merchant,
        out.display()
    ));
    Ok(())
}

fn fixture_ports(d: &Demo) -> (String, String) {
    let n: u32 = d.fixture_port.parse().unwrap_or(4180);
    (d.fixture_port.clone(), (n + 1).to_string())
}

/// `cargo xtask e2e-specs`: the Cypress suite against the running stack.
pub fn e2e_specs(root: &Path, d: &Demo) -> R {
    let (fixture, frame) = fixture_ports(d);
    pnpm()
        .env("VPAY_BASE_URL", d.url(&d.port))
        .env("VPAY_DASHBOARD_URL", d.url(&d.dashboard_port))
        .env("VPAY_SHOP_URL", d.url(&d.shop_port))
        .env("VPAY_CHECKOUT_URL", d.url(&d.checkout_port))
        .env("VPAY_ORANGE_STUB_URL", d.url(&d.orange_port))
        .env("VPAY_MERCHANT_CLIENT_ID", "shop-merchant")
        .env(
            "VPAY_MERCHANT_SIGNING_SEED_PATH",
            root.join(".e2e/shop-merchant/signing.seed")
                .display()
                .to_string(),
        )
        .env(
            "VPAY_SERVER_KEY_CURRENT_PATH",
            root.join(".e2e/envelope/current.pub").display().to_string(),
        )
        .env(
            "VPAY_SERVER_KEY_NEXT_PATH",
            root.join(".e2e/envelope/next.pub").display().to_string(),
        )
        .env("VPAY_STAFF_EMAIL", &d.staff_email)
        .env(
            "VPAY_STAFF_PASSWORD_FILE",
            root.join(d.staff_password_file()).display().to_string(),
        )
        .env("CHECKOUT_BROWSER_PORT", fixture)
        .env("VPAY_E2E_FRAME_FIXTURE_PORT", frame)
        .args(["--filter", "@vpay/e2e", "e2e"])
        .dir(root)
        .run()
}

/// `cargo xtask test-e2e`: bring the stack up fresh, run the specs, tear it down.
pub fn test_e2e(root: &Path, d: &Demo) -> R {
    gen_demo_keys(root, d)?;
    pnpm()
        .args(["--filter", "@vaam-apps/vpay-sdk", "build"])
        .dir(root)
        .run()?;
    super::dev::build_checkout_browser(root)?;
    let teardown = |d: &Demo| {
        let _ = d.compose(root, &["down", "-v"]).ok();
    };
    d.compose(root, &["down", "-v"]).run()?;
    rm_rf(&root.join(d.staff_password_file()));
    d.compose(root, &["up", "-d", "--build", "--wait"]).run()?;

    let health = format!("http://localhost:{}/healthz", d.port);
    say(&format!("test-e2e: waiting for {health}"));
    if !poll_until(120, 2, |_| http_ok(&health, 10)) {
        let _ = d.compose(root, &["ps"]).ok();
        let _ = d
            .compose(root, &["logs", "--tail", "80", "vpay-server"])
            .ok();
        teardown(d);
        return Err("test-e2e: FAIL — /healthz did not answer within 120s".into());
    }
    for (name, url) in [
        (
            "dashboard",
            format!("http://localhost:{}/", d.dashboard_port),
        ),
        ("shop", format!("http://localhost:{}/healthz", d.shop_port)),
        (
            "checkout",
            format!("http://localhost:{}/healthz", d.checkout_port),
        ),
    ] {
        say(&format!("test-e2e: waiting for {name} on {url}"));
        if !poll_until(120, 2, |_| http_ok(&url, 10)) {
            let _ = d.compose(root, &["logs", "--tail", "60"]).ok();
            teardown(d);
            return Err(format!("test-e2e: FAIL — {name} never answered {url}"));
        }
    }
    let have_password = demo_staff(root, d).is_ok()
        && std::fs::metadata(root.join(d.staff_password_file()))
            .map(|m| m.len() > 0)
            .unwrap_or(false);
    if !have_password {
        teardown(d);
        return Err("test-e2e: FAIL — no staff member for the dashboard spec".into());
    }
    let result = e2e_specs(root, d);
    teardown(d);
    rm_rf(&root.join(d.staff_password_file()));
    result
}

/// `cargo xtask stripe-compat`: the Stripe-compat suite against a live stack.
pub fn stripe_compat(root: &Path, d: &Demo) -> R {
    gen_demo_keys(root, d)?;
    pnpm()
        .args(["--filter", "@vaam-apps/vpay-sdk", "build"])
        .dir(root)
        .run()?;
    need("stripe-compat", &["docker", "curl", "pnpm", "cargo"])?;
    let mut args = vec!["up", "-d", "--build", "--wait"];
    args.extend(COMPAT_SERVICES);
    d.compose(root, &args).run()?;
    wait_healthz("stripe-compat", root, d, false)?;
    say("stripe-compat: /healthz answered");
    println!();
    let st = d
        .with_env(pnpm())
        .env("VPAY_BASE_URL", d.url(&d.port))
        .env("VPAY_RECEIVER_URL", d.url(&d.receiver_port))
        .env("VPAY_MERCHANT_CLIENT_ID", "demo-merchant")
        .env(
            "VPAY_MERCHANT_SIGNING_SEED_PATH",
            root.join(".e2e/demo-merchant/signing.seed")
                .display()
                .to_string(),
        )
        .env(
            "VPAY_SERVER_KEY_CURRENT_PATH",
            root.join(".e2e/envelope/current.pub").display().to_string(),
        )
        .env(
            "VPAY_SERVER_KEY_NEXT_PATH",
            root.join(".e2e/envelope/next.pub").display().to_string(),
        )
        .args(["--filter", "@vaam-apps/vpay-stripe-compat", "compat"])
        .dir(root)
        .status()?;
    println!();
    println!("  tear down with: cargo xtask demo-down");
    if st.success() {
        Ok(())
    } else {
        Err(format!("stripe-compat: the suite failed ({st})"))
    }
}

/// `cargo xtask sdk-live`: the Rust and Node SDKs' live suites against a live stack.
pub fn sdk_live(root: &Path, d: &Demo) -> R {
    gen_demo_keys(root, d)?;
    need("sdk-live", &["docker", "curl", "pnpm", "cargo"])?;
    let mut args = vec!["up", "-d", "--build", "--wait"];
    args.extend(COMPAT_SERVICES);
    d.compose(root, &args).run()?;
    wait_healthz("sdk-live", root, d, false)?;
    say("sdk-live: /healthz answered");
    println!();
    let seed = root
        .join(".e2e/demo-merchant/signing.seed")
        .display()
        .to_string();
    let cur = root.join(".e2e/envelope/current.pub").display().to_string();
    let next = root.join(".e2e/envelope/next.pub").display().to_string();
    let live = |c: Cmd| {
        d.with_env(c)
            .env("VPAY_BASE_URL", d.url(&d.port))
            .env("VPAY_MERCHANT_CLIENT_ID", "demo-merchant")
            .env("VPAY_MERCHANT_SIGNING_SEED_PATH", &seed)
            .env("VPAY_SERVER_KEY_CURRENT_PATH", &cur)
            .env("VPAY_SERVER_KEY_NEXT_PATH", &next)
            .dir(root)
    };
    let rust = live(cargo().args([
        "nextest",
        "run",
        "-p",
        "vpay-sdk",
        "--features",
        "live-stack",
        "--test",
        "live_invoices",
        "--test",
        "live_refunds",
    ]))
    .status()?;
    let node = live(pnpm().args(["--filter", "@vaam-apps/vpay-sdk", "test:live"])).status()?;
    println!();
    say(&format!(
        "sdk-live: sdks/rust exit {}, sdks/nodejs exit {}",
        rust.code().unwrap_or(-1),
        node.code().unwrap_or(-1)
    ));
    println!("  tear down with: cargo xtask demo-down");
    if rust.success() && node.success() {
        Ok(())
    } else {
        Err("sdk-live: a live suite failed".into())
    }
}

fn print_url(url: &str) -> R {
    println!("{url}");
    Ok(())
}

pub fn dispatch(cmd: &str, root: &Path) -> Option<R> {
    let d = Demo::from_env();
    let r = match cmd {
        "gen-e2e-signing-key" => gen_e2e_signing_key(root),
        "gen-envelope-keys" => gen_envelope_keys(root),
        "gen-demo-keys" => gen_demo_keys(root, &d),
        "demo" => demo_up(root, &d).and_then(|()| demo_walk(root, &d)),
        "demo-up" => demo_up(root, &d),
        "demo-walk" => demo_walk(root, &d),
        "demo-status" => demo_status(root, &d),
        "demo-down" => demo_down(root, &d),
        "demo-staff" => demo_staff(root, &d),
        "demo-shop" => print_url(&d.url(&d.shop_port)),
        "demo-checkout" => print_url(&d.url(&d.checkout_port)),
        "demo-dashboard" => print_url(&d.url(&d.dashboard_port)),
        "e2e-specs" => e2e_specs(root, &d),
        "test-e2e" => test_e2e(root, &d),
        "stripe-compat" => stripe_compat(root, &d),
        "sdk-live" => sdk_live(root, &d),
        _ => return None,
    };
    Some(r)
}

#[allow(dead_code)]
fn keep(_: &TempDir) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> Demo {
        Demo::from_env()
    }

    const PEPPER: &str = "VPAY_STAFF_PEPPER=00000000000000000000000000000000ff\nVPAY_STAFF_TOTP_KEY=0123456789012345678901234567890123456789012\n";

    fn fresh() -> String {
        render_overlay(&demo(), "COSEDEMO", "COSESHOP")
    }

    #[test]
    fn a_freshly_rendered_overlay_is_current() {
        assert_eq!(
            overlay_problem(
                &fresh(),
                &demo(),
                PEPPER,
                Some("COSEDEMO"),
                Some("COSESHOP")
            ),
            None
        );
    }

    #[test]
    fn each_stale_overlay_is_named() {
        let d = demo();
        let cases = [
            (
                "  merchant_id: shop-merchant-tenant\n",
                "  merchant_id: other-tenant\n",
                "does not bind the dashboard",
            ),
            (
                "  allow_private_targets: true\n",
                "",
                "predates the `webhooks.allow_private_targets`",
            ),
            ("account_holders:read", "x", "account_holders:read scope"),
            (
                "    currency: XAF\n    settings:\n      subscription_key_header",
                "    currency: EUR\n    settings:\n      subscription_key_header",
                "does not settle",
            ),
            (
                "  methods: [keypair, hmac_webhooks, human_login]",
                "  methods: [keypair]",
                "auth.methods",
            ),
        ];
        for (from, to, want) in cases {
            let stale = fresh().replace(from, to);
            assert_ne!(stale, fresh(), "the fixture edit did nothing for {want}");
            let why = overlay_problem(&stale, &d, PEPPER, Some("COSEDEMO"), Some("COSESHOP"))
                .unwrap_or_default();
            assert!(why.contains(want), "{want}: {why}");
        }
        assert!(
            overlay_problem(&fresh(), &d, "", Some("COSEDEMO"), Some("COSESHOP"))
                .unwrap_or_default()
                .contains("staff_auth")
        );
        assert!(
            overlay_problem(&fresh(), &d, PEPPER, Some("OLD"), Some("COSESHOP"))
                .unwrap_or_default()
                .contains("cose_keys")
        );
    }

    #[test]
    fn the_stub_port_is_substituted_everywhere_and_only_there() {
        let text = "a localhost:8082/stub-hosted-page b localhost:9/stub-hosted-page c localhost:1234/other";
        assert_eq!(
            substitute_stub_port(text, "5555"),
            "a localhost:5555/stub-hosted-page b localhost:5555/stub-hosted-page c localhost:1234/other"
        );
        assert_eq!(stub_ports(text), vec!["8082", "9"]);
    }

    #[test]
    fn a_block_is_the_indented_lines_under_its_key() {
        let o = "a:\n  x: 1\n  y: 2\nb:\n  z: 3\n";
        assert_eq!(block_of(o, "a"), vec!["  x: 1", "  y: 2"]);
        assert_eq!(block_of(o, "missing"), Vec::<String>::new());
    }

    #[test]
    fn the_password_is_the_last_non_blank_line() {
        assert_eq!(
            password_from("created\n\nhunter2\n\n").as_deref(),
            Some("hunter2")
        );
        assert_eq!(password_from("\n  \n"), None);
    }

    #[test]
    fn the_totp_key_is_43_url_safe_characters() {
        let k = totp_key(&[0xfb; 32]);
        assert_eq!(k.len(), 43);
        assert!(!k.contains(['+', '/', '=']));
    }
}

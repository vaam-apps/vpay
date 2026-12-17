//! The Flutter plugin's jobs: the pinned SDK check, analyze, test, and the two suites that need a
//! running demo stack (`test-flutter-e2e` against a real stack, `test-flutter-emulator` on a real
//! Android emulator).

use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};

use super::demo::Demo;
use super::dev::pnpm;
use super::sh::{Cmd, R, TempDir, http_ok, need, read, say, which, write};

const PLUGIN_DIR: &str = "sdks/flutter/vpay_checkout_flutter";

/// The `version = "x"` of flutter-toolchain.toml.
pub fn pinned_version(toml: &str) -> Option<String> {
    toml.lines()
        .find(|l| l.starts_with("version = "))
        .and_then(|l| l.split('"').nth(1))
        .map(str::to_owned)
}

fn preflight(root: &Path) -> R {
    let pinned = pinned_version(&read(&root.join("flutter-toolchain.toml")).unwrap_or_default())
        .unwrap_or_default();
    if !root.join(PLUGIN_DIR).is_dir() {
        return Err(format!(
            "{PLUGIN_DIR}: FAIL — this directory does not exist; there is nothing here for Flutter to build, analyze or test."
        ));
    }
    if !which("flutter") {
        return Err(format!(
            "flutter: FAIL — needs the Flutter SDK on PATH, and it is not there.\n  This repository pins Flutter {pinned} (see flutter-toolchain.toml).\n  Install it — https://docs.flutter.dev/get-started/install — and add\n  its bin/ to PATH, then re-run this job."
        ));
    }
    let out = Cmd::new("flutter")
        .arg("--version")
        .output()
        .unwrap_or_default();
    let found = out
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("")
        .to_owned();
    if found != pinned {
        eprintln!(
            "flutter: WARNING — Flutter {found} on PATH, this repository pins {pinned}.\n  The command below still ran in full, against {found}."
        );
    }
    Ok(())
}

fn in_plugin(root: &Path, c: Cmd) -> Cmd {
    c.dir(root.join(PLUGIN_DIR))
}

/// POST the shop's `orders.create` for `email`, returning the response text.
fn mint_order(shop_url: &str, email: &str) -> R<String> {
    let body = json!({"email": email, "lines": [{"productId": "njangi-tote", "quantity": 1}], "mode": "hosted"}).to_string();
    let out = Cmd::new("curl")
        .args([
            "-sS",
            "-X",
            "POST",
            &format!("{shop_url}/api/trpc/orders.create"),
            "-H",
            "Content-Type: application/json",
            "-d",
            &body,
        ])
        .capture()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn json_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for p in path {
        cur = cur.get(*p)?;
    }
    cur.as_str()
}

/// The checkout session id and secret from a hosted checkout URL `.../c/<id>#<secret>`.
pub fn session_parts(url: &str) -> Option<(String, String)> {
    let before_hash = url.split('#').next()?;
    let id = before_hash
        .rsplit("/c/")
        .next()
        .filter(|_| before_hash.contains("/c/"))?;
    let id: String = id
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let secret = url.split_once('#')?.1.to_owned();
    if id.is_empty() {
        None
    } else {
        Some((id, secret))
    }
}

/// The `key` query parameter of a URL.
pub fn query_key(url: &str) -> Option<String> {
    let q = url.split('#').next()?.split_once('?')?.1;
    q.split('&')
        .find_map(|kv| kv.strip_prefix("key="))
        .map(str::to_owned)
}

/// The value of `NAME=` in a `docker inspect` environment listing.
fn env_value(listing: &str, name: &str) -> String {
    listing
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{name}=")))
        .unwrap_or("")
        .to_owned()
}

fn test_flutter_e2e(root: &Path, d: &Demo) -> R {
    preflight(root)?;
    need("test-flutter-e2e", &["curl", "docker", "node", "pnpm"])?;
    let base_url = format!("http://localhost:{}", d.port);
    let shop_url = format!("http://localhost:{}", d.shop_port);
    say(&format!("test-flutter-e2e: checking {base_url}/healthz"));
    if !http_ok(&format!("{base_url}/healthz"), 5) {
        return Err(format!(
            "test-flutter-e2e: FAIL — nothing answers {base_url}/healthz.\ntest-flutter-e2e: this is a REAL end-to-end test and refuses to fake one.\ntest-flutter-e2e: bring a stack up first: cargo xtask demo-up"
        ));
    }
    if !http_ok(&format!("{shop_url}/healthz"), 5) {
        return Err(format!(
            "test-flutter-e2e: FAIL — nothing answers {shop_url}/healthz (examples/shop).\ntest-flutter-e2e: bring a stack up first: cargo xtask demo-up"
        ));
    }
    say("test-flutter-e2e: stack is up");
    let container = d
        .compose(root, &["ps", "-q", "vpay-shop"])
        .output()?
        .trim()
        .to_owned();
    if container.is_empty() {
        return Err(format!(
            "test-flutter-e2e: FAIL — no running 'vpay-shop' container under project {}.",
            d.project
        ));
    }
    let shop_env = Cmd::new("docker")
        .args([
            "inspect",
            &container,
            "--format",
            "{{range .Config.Env}}{{println .}}{{end}}",
        ])
        .output()?;
    let client_id = env_value(&shop_env, "VPAY_CLIENT_ID");
    let publishable_key = env_value(&shop_env, "VPAY_PUBLISHABLE_KEY");
    let seed_path = env_value(&shop_env, "VPAY_SIGNING_SEED_FILE");
    if client_id.is_empty() || publishable_key.is_empty() || seed_path.is_empty() {
        return Err("test-flutter-e2e: FAIL — could not read VPAY_CLIENT_ID/VPAY_PUBLISHABLE_KEY/VPAY_SIGNING_SEED_FILE\ntest-flutter-e2e:   off the running vpay-shop container's own environment.".into());
    }
    say(&format!(
        "test-flutter-e2e: shop container is client_id={client_id}"
    ));
    let tmp = TempDir::new("flutter-e2e")?;
    let seed = tmp.path().join("merchant.seed");
    Cmd::new("docker")
        .args([
            "cp",
            &format!("{container}:{seed_path}"),
            &seed.display().to_string(),
        ])
        .run()?;

    let success = mint_order(&shop_url, "flutter-e2e-success@example.test")?;
    let sv: Value = serde_json::from_str(&success).unwrap_or(Value::Null);
    let success_url = json_at(&sv, &["result", "data", "url"])
        .ok_or(format!(
            "test-flutter-e2e: FAIL — orders.create (success fixture) answered: {success}"
        ))?
        .to_owned();
    let success_order_id = json_at(&sv, &["result", "data", "orderId"]).ok_or(format!("test-flutter-e2e: FAIL — orders.create (success fixture) answered no orderId: {success}"))?.to_owned();
    let expiring = mint_order(&shop_url, "flutter-e2e-expired@example.test")?;
    let ev: Value = serde_json::from_str(&expiring).unwrap_or(Value::Null);
    let expiring_url = json_at(&ev, &["result", "data", "url"])
        .ok_or(format!(
            "test-flutter-e2e: FAIL — orders.create (expiry fixture) answered: {expiring}"
        ))?
        .to_owned();
    let (cs_id, cs_secret) = session_parts(&expiring_url)
        .ok_or("test-flutter-e2e: FAIL — the expiry fixture's url has no /c/<id>#<secret>")?;
    say("test-flutter-e2e: minted 2 real checkout sessions (real signed calls, real cs_… ids)");

    let session_text = Cmd::new("curl")
        .args(["-fsS", &format!("{base_url}/v1/browser/checkout/sessions/{cs_id}?key={publishable_key}&client_secret={cs_secret}")])
        .output()?;
    let session: Value = serde_json::from_str(&session_text)
        .map_err(|e| format!("test-flutter-e2e: the session read was not JSON: {e}"))?;
    let intent_id = json_at(&session, &["payment_intent", "id"])
        .ok_or("test-flutter-e2e: the session read has no payment_intent.id")?
        .to_owned();
    let intent_secret = json_at(&session, &["payment_intent", "client_secret"])
        .ok_or("test-flutter-e2e: the session read has no payment_intent.client_secret")?
        .to_owned();

    let _ = pnpm()
        .args(["install", "--filter", "@vaam-apps/vpay-sdk..."])
        .dir(root)
        .capture()?;
    let _ = pnpm()
        .args(["--filter", "@vaam-apps/vpay-sdk", "build"])
        .dir(root)
        .capture()?;
    let expire = Cmd::new("node")
        .args([
            "sdks/nodejs/scripts/vpay-call.mjs",
            "POST",
            &format!("/checkout/sessions/{cs_id}/expire"),
            "--key",
        ])
        .arg(format!(
            "test-flutter-e2e-expire-{}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|x| x.as_secs())
                .unwrap_or(0),
            std::process::id()
        ))
        .env("VPAY_BASE_URL", &base_url)
        .env("VPAY_MERCHANT_CLIENT_ID", &client_id)
        .env(
            "VPAY_MERCHANT_SIGNING_SEED_PATH",
            seed.display().to_string(),
        )
        .env(
            "VPAY_SERVER_KEY_CURRENT_PATH",
            root.join(".e2e/envelope/current.pub").display().to_string(),
        )
        .env(
            "VPAY_SERVER_KEY_NEXT_PATH",
            root.join(".e2e/envelope/next.pub").display().to_string(),
        )
        .env("VPAY_AUDIENCE", &base_url)
        .dir(root)
        .capture()?;
    if !expire.status.success() {
        eprint!(
            "{}{}",
            String::from_utf8_lossy(&expire.stderr),
            String::from_utf8_lossy(&expire.stdout)
        );
        return Err(format!(
            "test-flutter-e2e: FAIL — expiring the fixture session failed (exit {})",
            expire.status.code().unwrap_or(-1)
        ));
    }
    say(&format!(
        "test-flutter-e2e: expired session {cs_id} (real signed call, real 200)"
    ));

    let fixture = tmp.path().join("fixture.json");
    let doc = json!({
        "baseUrl": base_url, "publishableKey": publishable_key, "successSessionUrl": success_url,
        "expiredSessionUrl": expiring_url, "expiredIntentId": intent_id, "expiredIntentClientSecret": intent_secret,
        "shopUrl": shop_url, "successOrderId": success_order_id,
    });
    write(&fixture, &doc.to_string())?;
    say(
        "test-flutter-e2e: fixture written — driving the plugin's own BrowserClient/CheckoutController",
    );
    in_plugin(
        root,
        Cmd::new("flutter")
            .args(["test", "test_e2e"])
            .env("VPAY_E2E_FIXTURE_FILE", fixture.display().to_string()),
    )
    .run()
}

/// One emulator suite: start it, press Back once the plugin says it is ready and the activity is
/// on top, and return the suite's exit status and log.
fn run_suite(
    example_dir: &Path,
    device: &str,
    test_file: &str,
    fixture_b64: &str,
    marker: &str,
    activity_pattern: &str,
    log: &Path,
) -> R<bool> {
    let out = std::fs::File::create(log).map_err(|e| format!("create {}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new("flutter");
    cmd.args(["test", test_file, "-d", device])
        .arg(format!("--dart-define=VPAY_E2E_FIXTURE_B64={fixture_b64}"))
        .current_dir(example_dir)
        .stdout(std::process::Stdio::from(out))
        .stderr(std::process::Stdio::from(err));
    for (k, _) in std::env::vars_os() {
        if let Some(k) = k.to_str()
            && super::sh::is_leaked_var(k)
        {
            cmd.env_remove(k);
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("starting flutter test: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut pressed = false;
    while Instant::now() < deadline {
        if std::fs::read_to_string(log)
            .unwrap_or_default()
            .contains(marker)
        {
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                let dump = Cmd::new("adb")
                    .args(["-s", device, "shell", "dumpsys", "activity", "activities"])
                    .capture()
                    .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                    .unwrap_or_default();
                if dump.lines().any(|l| {
                    (l.contains("mResumedActivity")
                        || l.contains("ResumedActivity:")
                        || l.contains("topResumedActivity="))
                        && l.contains(activity_pattern)
                }) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            std::thread::sleep(Duration::from_millis(300));
            let _ = Cmd::new("adb")
                .args(["-s", device, "shell", "input", "keyevent", "4"])
                .capture();
            pressed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if !pressed {
        eprintln!(
            "test-flutter-emulator: WARNING — never saw {marker}; the suite will time out and fail on its own"
        );
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    print!("{}", std::fs::read_to_string(log).unwrap_or_default());
    Ok(status.success())
}

fn test_flutter_emulator(root: &Path, d: &Demo) -> R {
    preflight(root)?;
    need("test-flutter-emulator", &["adb", "curl", "docker"])?;
    let device = match std::env::var("VPAY_EMULATOR_SERIAL")
        .ok()
        .filter(|s| !s.is_empty())
    {
        Some(s) => s,
        None => {
            let devices = Cmd::new("adb").arg("devices").output()?;
            let mut candidates = Vec::new();
            for l in devices.lines().skip(1) {
                let mut it = l.split_whitespace();
                let (Some(serial), Some(state)) = (it.next(), it.next()) else {
                    continue;
                };
                if state != "device" || !serial.starts_with("emulator-") {
                    continue;
                }
                let name = Cmd::new("adb")
                    .args(["-s", serial, "emu", "avd", "name"])
                    .capture()
                    .map(|o| {
                        String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_owned()
                    })
                    .unwrap_or_default();
                if name == "vpay_e2e_avd" {
                    candidates.push(serial.to_owned());
                }
            }
            match candidates.len() {
                0 => return Err("test-flutter-emulator: FAIL — no attached device is running the 'vpay_e2e_avd' AVD.\ntest-flutter-emulator: this is a REAL emulator suite and refuses to fake one.\ntest-flutter-emulator: boot it first, e.g.:\ntest-flutter-emulator:   $ANDROID_HOME/emulator/emulator -avd vpay_e2e_avd -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot\ntest-flutter-emulator: or set VPAY_EMULATOR_SERIAL to name a different attached device.".into()),
                1 => candidates.remove(0),
                _ => return Err(format!("test-flutter-emulator: FAIL — more than one attached device is running 'vpay_e2e_avd': {}\ntest-flutter-emulator: set VPAY_EMULATOR_SERIAL to disambiguate.", candidates.join(" "))),
            }
        }
    };
    if !Cmd::new("adb")
        .args(["-s", &device, "get-state"])
        .capture()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Err(format!(
            "test-flutter-emulator: FAIL — '{device}' is not answering adb."
        ));
    }
    say(&format!("test-flutter-emulator: driving device {device}"));
    let base_url = format!("http://localhost:{}", d.port);
    let shop_url = format!("http://localhost:{}", d.shop_port);
    say(&format!(
        "test-flutter-emulator: checking {base_url}/healthz"
    ));
    if !http_ok(&format!("{base_url}/healthz"), 5) {
        return Err(format!(
            "test-flutter-emulator: FAIL — nothing answers {base_url}/healthz.\ntest-flutter-emulator: bring a stack up first: cargo xtask demo-up"
        ));
    }
    if !http_ok(&format!("{shop_url}/healthz"), 5) {
        return Err(format!(
            "test-flutter-emulator: FAIL — nothing answers {shop_url}/healthz (examples/shop)."
        ));
    }
    say("test-flutter-emulator: stack is up");
    let ports = [d.port.clone(), d.checkout_port.clone()];
    for p in &ports {
        Cmd::new("adb")
            .args([
                "-s",
                &device,
                "reverse",
                &format!("tcp:{p}"),
                &format!("tcp:{p}"),
            ])
            .run()?;
    }
    say(&format!(
        "test-flutter-emulator: adb reverse armed for {} and {}",
        d.port, d.checkout_port
    ));
    let result = (|| -> R {
        let session = mint_order(&shop_url, "laneE-session@example.test")?;
        let sv: Value = serde_json::from_str(&session).unwrap_or(Value::Null);
        let session_url = json_at(&sv, &["result", "data", "url"])
            .ok_or(format!(
                "test-flutter-emulator: FAIL — orders.create (session fixture) answered: {session}"
            ))?
            .to_owned();
        let dismiss = mint_order(&shop_url, "laneE-dismiss@example.test")?;
        let dv: Value = serde_json::from_str(&dismiss).unwrap_or(Value::Null);
        let dismiss_url = json_at(&dv, &["result", "data", "url"])
            .ok_or(format!(
                "test-flutter-emulator: FAIL — orders.create (dismiss fixture) answered: {dismiss}"
            ))?
            .to_owned();
        let publishable_key = query_key(&session_url).ok_or(format!("test-flutter-emulator: FAIL — could not read ?key=... off the minted session url: {session_url}"))?;
        say(&format!(
            "test-flutter-emulator: minted 2 real, unconfirmed hosted sessions (key={publishable_key})"
        ));
        let tmp = TempDir::new("flutter-emulator")?;
        let fixture = json!({
            "baseUrl": base_url, "publishableKey": publishable_key, "sessionUrl": session_url,
            "dismissSessionUrl": dismiss_url, "mtnSucceedsMsisdn": "237600000100",
        });
        let b64 = base64::engine::general_purpose::STANDARD.encode(fixture.to_string());
        let example = root.join(PLUGIN_DIR).join("example");
        say("test-flutter-emulator: resolving the example app's own dependencies");
        Cmd::new("flutter")
            .args(["pub", "get"])
            .dir(&example)
            .capture()?;
        say("test-flutter-emulator: === dismiss suite (real back press -> real dismissal) ===");
        let dismiss_ok = run_suite(
            &example,
            &device,
            "integration_test/checkout_dismiss_test.dart",
            &b64,
            "LANE_E_DISMISS_TEST_READY",
            "VpayCheckoutActivity",
            &tmp.path().join("dismiss.log"),
        )?;
        say(
            "test-flutter-emulator: === external browser suite (real Custom Tab, real back press -> real dismissed) ===",
        );
        let external_ok = run_suite(
            &example,
            &device,
            "integration_test/checkout_external_browser_test.dart",
            &b64,
            "LANE_D8_EXTERNAL_BROWSER_READY",
            "com.android.chrome",
            &tmp.path().join("external_browser.log"),
        )?;
        if !dismiss_ok || !external_ok {
            return Err(format!(
                "test-flutter-emulator: FAIL — dismiss suite {}, external browser suite {}",
                if dismiss_ok { "passed" } else { "failed" },
                if external_ok { "passed" } else { "failed" }
            ));
        }
        say("test-flutter-emulator: both suites green");
        Ok(())
    })();
    for p in &ports {
        let _ = Cmd::new("adb")
            .args(["-s", &device, "reverse", "--remove", &format!("tcp:{p}")])
            .capture();
    }
    result
}

fn test_flutter_web(root: &Path) -> R {
    preflight(root)?;
    let chrome = std::env::var("CHROME_EXECUTABLE")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "google-chrome".into());
    if !which(&chrome) {
        return Err(format!(
            "test-flutter-web: FAIL — no Chrome reachable ('{chrome}' is not on PATH).\ntest-flutter-web: this is a REAL browser suite and refuses to fake one.\ntest-flutter-web: install Google Chrome, or set CHROME_EXECUTABLE to point at it."
        ));
    }
    say(&format!("test-flutter-web: using {chrome}"));
    in_plugin(
        root,
        Cmd::new("flutter")
            .args(["test", "--platform", "chrome", "test/web"])
            .env("CHROME_EXECUTABLE", &chrome),
    )
    .run()
}

pub fn dispatch(cmd: &str, root: &Path) -> Option<R> {
    let r = match cmd {
        "install-flutter" => preflight(root)
            .and_then(|()| in_plugin(root, Cmd::new("flutter").args(["pub", "get"])).run()),
        "analyze-flutter" => preflight(root).and_then(|()| {
            in_plugin(root, Cmd::new("flutter").args(["analyze", "--fatal-infos"])).run()
        }),
        "analyze-flutter-example" => preflight(root).and_then(|()| {
            Cmd::new("flutter")
                .args(["analyze", "--fatal-infos"])
                .dir(root.join(PLUGIN_DIR).join("example"))
                .run()
        }),
        "test-flutter" => {
            preflight(root).and_then(|()| in_plugin(root, Cmd::new("flutter").arg("test")).run())
        }
        "test-flutter-web" => test_flutter_web(root),
        "test-flutter-e2e" => test_flutter_e2e(root, &Demo::from_env()),
        "test-flutter-emulator" => test_flutter_emulator(root, &Demo::from_env()),
        _ => return None,
    };
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pin_is_the_quoted_version() {
        assert_eq!(
            pinned_version("# c\nversion = \"3.41.9\"\n").as_deref(),
            Some("3.41.9")
        );
        assert_eq!(pinned_version("channel = \"stable\"\n"), None);
    }

    #[test]
    fn a_session_url_yields_its_id_and_secret() {
        assert_eq!(
            session_parts("https://x.example/c/cs_abc123?key=pk#sec_9").unwrap(),
            ("cs_abc123".to_owned(), "sec_9".to_owned())
        );
        assert!(session_parts("https://x.example/other#s").is_none());
    }

    #[test]
    fn the_publishable_key_is_read_from_the_query() {
        assert_eq!(
            query_key("https://x/c/cs_1?a=b&key=pk_test_1&c=d#s").as_deref(),
            Some("pk_test_1")
        );
        assert_eq!(query_key("https://x/c/cs_1#s"), None);
    }

    #[test]
    fn an_env_value_is_read_by_name() {
        assert_eq!(
            env_value("A=1\nVPAY_CLIENT_ID=shop\n", "VPAY_CLIENT_ID"),
            "shop"
        );
        assert_eq!(env_value("A=1\n", "B"), "");
    }
}

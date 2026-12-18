//! The everyday jobs: install, build, test, format, lint, the gate lists (`verify`, `ci`), and the
//! web-side jobs (storybook, the browser SDK vendoring, the dependency audit).

use std::path::Path;
use std::time::Duration;

use super::sh::{Cmd, R, cargo, jv, read, rm_rf, run_self, say, which};

/// `pnpm`, with Cypress's binary download off unless the caller asked for it (as the old task
/// runner exported for every recipe).
pub fn pnpm() -> Cmd {
    Cmd::new("pnpm").env(
        "CYPRESS_INSTALL_BINARY",
        std::env::var("CYPRESS_INSTALL_BINARY").unwrap_or_default(),
    )
}

/// The gates `cargo xtask verify` runs, in order. The last one is an advisory report. The count in
/// the documents (`count:verify-gates`) is this list less that report.
pub const VERIFY_GATES: &[&str] = &[
    "verify-no-mocks",
    "verify-status",
    "verify-errors",
    "verify-sdk-parity",
    "verify-links",
    "verify-npm-scope",
    "check-schema",
    "verify-serde",
    "verify-repositories",
    "verify-toolchain",
    "verify-ui",
    "verify-migrations",
    "verify-versions",
    "verify-privacy-inventory",
    "verify-doc-counts",
    "verify-security-inventory",
    "verify-mcp-parity",
    "verify-docs",
];

/// What `cargo xtask ci` runs, in order: CI's self-checks, rust, web and supply-chain steps.
const CI_JOBS: &[&str] = &[
    "fmt-check",
    "clippy",
    "verify",
    "verify-icons",
    "verify-generated",
    "test-rust",
    "test-doc",
    "verify-ignored",
    "lint-web",
    "test-web",
    "audit-web",
    "deny",
];

pub fn install_rust() -> R {
    Cmd::new("rustup").arg("show").run()?;
    // Best effort, as before: a tool that is already installed makes `cargo install` fail.
    for tool in ["cargo-nextest", "cargo-deny"] {
        let _ = cargo().args(["install", tool, "--locked"]).ok();
    }
    Ok(())
}

pub fn install_node() -> R {
    Cmd::new("corepack").arg("enable").run()?;
    pnpm().arg("install").run()
}

pub fn fmt(root: &Path) -> R {
    cargo().args(["fmt", "--all"]).dir(root).run()?;
    pnpm()
        .args(["exec", "prettier", "--write", "."])
        .dir(root)
        .run()
}

pub fn fmt_check_rust(root: &Path) -> R {
    cargo()
        .args(["fmt", "--all", "--", "--check"])
        .dir(root)
        .run()
}

pub fn fmt_check_web(root: &Path) -> R {
    pnpm()
        .args(["exec", "prettier", "--check", "."])
        .dir(root)
        .run()
}

pub fn lint_web(root: &Path) -> R {
    pnpm()
        .args(["--filter", "@vaam-apps/vpay-sdk", "build"])
        .dir(root)
        .run()?;
    pnpm().args(["-r", "typecheck"]).dir(root).run()?;
    pnpm().args(["-r", "lint"]).dir(root).run()
}

/// `cargo xtask wasm-tools`: the `wasm-bindgen` CLI at the version Cargo.lock pins, and the target.
pub fn wasm_tools(root: &Path) -> R {
    let wanted = super::scripts::wasm_bindgen_pin(&read(&root.join("Cargo.lock"))?)
        .ok_or("wasm-tools: no wasm-bindgen entry in Cargo.lock")?;
    let installed = if which("wasm-bindgen") {
        Cmd::new("wasm-bindgen")
            .arg("--version")
            .output()
            .ok()
            .and_then(|o| o.split_whitespace().nth(1).map(str::to_owned))
    } else {
        None
    };
    if installed.as_deref() == Some(wanted.as_str()) {
        say(&format!("wasm-tools: wasm-bindgen {wanted} is installed"));
    } else {
        cargo()
            .args([
                "install",
                "wasm-bindgen-cli",
                "--locked",
                "--version",
                &wanted,
            ])
            .run()?;
    }
    Cmd::new("rustup")
        .args(["target", "add", "wasm32-unknown-unknown"])
        .run()
}

/// `cargo xtask build-checkout-browser`: vendor the browser SDK's build into the example page.
pub fn build_checkout_browser(root: &Path) -> R {
    pnpm()
        .args(["--filter", "@vaam-apps/vpay-stripe-js", "build"])
        .dir(root)
        .run()?;
    let dest = root.join("examples/checkout-browser/dist/stripe-js");
    rm_rf(&dest);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let dist = root.join("sdks/stripe-js/dist");
    let mut copied = 0;
    for entry in std::fs::read_dir(&dist)
        .map_err(|e| format!("{}: {e}", dist.display()))?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_file() && (name.ends_with(".js") || name.ends_with(".d.ts")) {
            std::fs::copy(entry.path(), dest.join(&name))
                .map_err(|e| format!("copy {name}: {e}"))?;
            copied += 1;
        }
    }
    if copied == 0 {
        return Err(
            "build-checkout-browser: sdks/stripe-js/dist holds no .js or .d.ts file".into(),
        );
    }
    say(
        "build-checkout-browser: vendored sdks/stripe-js/dist/ into examples/checkout-browser/dist/stripe-js/",
    );
    Ok(())
}

/// How many times `needle` occurs in the stylesheets (`grep -o | wc -l`).
pub fn count_occurrences(sheets: &[String], needle: &str) -> usize {
    sheets.iter().map(|s| s.matches(needle).count()).sum()
}

/// `cargo xtask build-storybook`: build both Storybooks, then run the contrast gate against each
/// artefact just built.
pub fn build_storybook(root: &Path) -> R {
    pnpm()
        .args(["--filter", "@vpay/checkout", "build-storybook"])
        .dir(root)
        .run()?;
    pnpm()
        .args(["--filter", "@vpay/dashboard", "build-storybook"])
        .dir(root)
        .run()?;
    for app in ["checkout", "dashboard"] {
        let assets = root.join(format!("frontends/apps/{app}/storybook-static/assets"));
        let sheets: Vec<String> = std::fs::read_dir(&assets)
            .map(|rd| {
                let mut v: Vec<_> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "css"))
                    .collect();
                v.sort();
                v.iter()
                    .filter_map(|p| std::fs::read_to_string(p).ok())
                    .collect()
            })
            .unwrap_or_default();
        if sheets.is_empty() {
            return Err(format!(
                "build-storybook: {app} emitted no stylesheet at all"
            ));
        }
        let defined = count_occurrences(&sheets, "--color-base-100:");
        let referenced = count_occurrences(&sheets, "var(--color-base-100");
        say(&format!(
            "build-storybook: {app} --color-base-100 defined {defined}x, referenced {referenced}x"
        ));
        if defined == 0 {
            return Err(format!(
                "build-storybook: {app} built a stylesheet that REFERENCES --color-base-100 {referenced} times and DEFINES it 0 times.\n  The @vaam-apps/ui theme was dropped from the build. Every story now renders on the browser's default white,\n  so every colour-contrast verdict test-storybook returns is about a ground no user ever sees."
            ));
        }
        let tmp = super::sh::TempDir::new("storybook")?;
        let report = tmp.path().join("report.json");
        pnpm()
            .env("VPAY_STORYBOOK_BUILT", "1")
            .args([
                "--filter",
                &format!("@vpay/{app}"),
                "exec",
                "vitest",
                "run",
                "src/a11y-gate.test.ts",
                "--reporter=default",
                "--reporter=json",
            ])
            .arg(format!("--outputFile.json={}", report.display()))
            .dir(root)
            .run()?;
        let v: serde_json::Value =
            serde_json::from_str(&read(&report)?).map_err(|e| format!("a11y report: {e}"))?;
        let (total, passed) = (
            jv(&v, "numTotalTests").as_u64().unwrap_or(0),
            jv(&v, "numPassedTests").as_u64().unwrap_or(0),
        );
        if total == 0 || passed != total {
            return Err(format!(
                "build-storybook: {app} a11y-gate.test.ts passed {passed} of {total} cases against the artefact just built; a skipped case measured nothing"
            ));
        }
    }
    Ok(())
}

pub fn test_storybook(root: &Path) -> R {
    pnpm()
        .args([
            "--filter",
            "@vpay/checkout",
            "exec",
            "playwright",
            "install",
            "chromium",
        ])
        .dir(root)
        .run()?;
    rm_rf(&root.join("node_modules/.cache/storybook"));
    for app in ["checkout", "dashboard"] {
        for d in [".vite", ".vite-temp"] {
            rm_rf(&root.join(format!("frontends/apps/{app}/node_modules/{d}")));
        }
    }
    pnpm()
        .args(["--filter", "@vpay/checkout", "test-storybook"])
        .dir(root)
        .run()?;
    pnpm()
        .args(["--filter", "@vpay/dashboard", "test-storybook"])
        .dir(root)
        .run()
}

/// Whether the output of `pnpm audit` names a registry or network failure, not an advisory.
pub fn audit_output_is_network_failure(out: &str) -> bool {
    [
        "ERR_SOCKET_TIMEOUT",
        "ERR_PNPM_AUDIT_BAD_RESPONSE",
        "ECONNRESET",
        "EAI_AGAIN",
        "FetchError",
    ]
    .iter()
    .any(|k| out.contains(k))
}

/// `cargo xtask audit-web`: `pnpm audit` at moderate and above, retried when the registry's audit
/// endpoint does not answer. An advisory is never retried.
pub fn audit_web(root: &Path) -> R {
    const ATTEMPTS: u32 = 4;
    const WAIT_S: u64 = 90;
    const TIMEOUT_MS: &str = "180000";
    let audit = |label: &str, extra: &[&str]| -> R {
        for attempt in 1..=ATTEMPTS {
            say(&format!(
                "audit-web: {label} (attempt {attempt} of {ATTEMPTS})"
            ));
            let out = pnpm()
                .env("npm_config_fetch_timeout", TIMEOUT_MS)
                .args(["audit", "--audit-level=moderate"])
                .args(extra)
                .dir(root)
                .capture()?;
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if out.status.success() {
                println!("{text}");
                return Ok(());
            }
            if audit_output_is_network_failure(&text) {
                for l in text
                    .lines()
                    .filter(|l| {
                        l.contains("ERR_") || l.contains("FetchError") || l.contains("WARN")
                    })
                    .rev()
                    .take(3)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                {
                    println!("{l}");
                }
                if attempt < ATTEMPTS {
                    say(&format!(
                        "audit-web: the npm registry's audit endpoint did not answer — retrying in {WAIT_S}s"
                    ));
                    std::thread::sleep(Duration::from_secs(WAIT_S));
                    continue;
                }
                return Err(format!(
                    "audit-web: REGISTRY UNREACHABLE — the audit did not run ({ATTEMPTS} attempts, fetch timeout {TIMEOUT_MS} ms). This is not an advisory; re-run when https://status.npmjs.org is clear."
                ));
            }
            println!("{text}");
            return Err(format!(
                "audit-web: ADVISORY — pnpm audit found a moderate, high or critical advisory ({label}); see the report above"
            ));
        }
        Ok(())
    };
    audit("production dependency graph only", &["--prod"])?;
    audit("whole workspace, dev dependencies included", &[])?;
    say("audit-web: ok — no moderate, high or critical advisory in the workspace");
    Ok(())
}

const EXPECTED_IGNORED: u64 = 0;
const EXPECTED_SUITES: u64 = 68;
const MIN_TESTS: u64 = 1080;

/// What `cargo nextest list --message-format json` says: (test binaries, tests, ignored tests).
pub fn nextest_counts(listing: &serde_json::Value) -> (u64, u64, u64) {
    let suites = jv(listing, "rust-suites").as_object();
    let n = suites.map_or(0, |m| m.len() as u64);
    let mut total = 0;
    let mut ignored = 0;
    if let Some(m) = suites {
        for suite in m.values() {
            if let Some(cases) = suite["testcases"].as_object() {
                for c in cases.values() {
                    total += 1;
                    if c["ignored"].as_bool().unwrap_or(false) {
                        ignored += 1;
                    }
                }
            }
        }
    }
    (n, total, ignored)
}

/// `cargo xtask verify-ignored`: no test is ignored, and no test binary dropped out of the workspace.
pub fn verify_ignored(root: &Path) -> R {
    let list = |extra: &[&str]| -> R<serde_json::Value> {
        let out = cargo()
            .args(["nextest", "list", "--workspace"])
            .args(extra)
            .args(["--message-format", "json"])
            .dir(root)
            .output()?;
        serde_json::from_str(&out)
            .map_err(|e| format!("verify-ignored: cannot read nextest's listing: {e}"))
    };
    let ignored_only = list(&["--run-ignored", "ignored-only"])?;
    let (_, _, ignored) = nextest_counts(&ignored_only);
    let listing = list(&[])?;
    let (suites, total, _) = nextest_counts(&listing);
    say(&format!(
        "verify-ignored: {ignored} ignored (expected {EXPECTED_IGNORED}), {suites} test binaries (expected {EXPECTED_SUITES}), {total} total (minimum {MIN_TESTS})"
    ));
    if suites != EXPECTED_SUITES {
        let mut names: Vec<&String> = jv(&listing, "rust-suites")
            .as_object()
            .map(|m| m.keys().collect())
            .unwrap_or_default();
        names.sort();
        for n in names {
            eprintln!("{n}");
        }
        return Err(format!(
            "verify-ignored: FAIL — {suites} test binaries listed, expected {EXPECTED_SUITES}; a test binary was added or dropped out of the workspace"
        ));
    }
    if ignored != EXPECTED_IGNORED {
        let _ = cargo()
            .args([
                "nextest",
                "list",
                "--workspace",
                "--run-ignored",
                "ignored-only",
            ])
            .dir(root)
            .ok();
        return Err(format!(
            "verify-ignored: FAIL — expected exactly {EXPECTED_IGNORED} ignored tests; update docs/status.md and this job together"
        ));
    }
    if total < MIN_TESTS {
        return Err(format!(
            "verify-ignored: FAIL — only {total} tests listed, fewer than the {MIN_TESTS} floor; did a test binary drop out of the workspace?"
        ));
    }
    Ok(())
}

/// The gates, one after another; the first failure stops the run (as the old recipe did).
pub fn verify() -> R {
    for gate in VERIFY_GATES {
        run_self(&[gate])?;
    }
    let n = VERIFY_GATES.len() - 1;
    say(&format!(
        "verify: ok — the {n} gates above passed; the verify-docs report is advisory"
    ));
    Ok(())
}

pub fn ci() -> R {
    run_self(&["check", "no-shell"])?;
    for job in CI_JOBS {
        run_self(&[job])?;
    }
    Ok(())
}

pub fn up() -> R {
    Cmd::new("docker").args(["compose", "up", "-d"]).run()?;
    say("postgres :5432 · wiremock-mtn :8081 · wiremock-orange :8082");
    Ok(())
}

/// Entry point for the jobs of this module.
pub fn dispatch(cmd: &str, root: &Path) -> Option<R> {
    let r = match cmd {
        "install" => install_rust()
            .and_then(|()| install_node())
            .map(|()| say("toolchains ready")),
        "install-rust" => install_rust(),
        "install-node" => install_node(),
        "build" => cargo()
            .args(["build", "--workspace"])
            .dir(root)
            .run()
            .and_then(|()| pnpm().args(["-r", "build"]).dir(root).run()),
        "build-rust" => cargo().args(["build", "--workspace"]).dir(root).run(),
        "build-web" => pnpm().args(["-r", "build"]).dir(root).run(),
        "build-dist" => cargo()
            .args([
                "build",
                "--profile",
                "dist",
                "--target",
                "x86_64-unknown-linux-musl",
                "-p",
                "vpay-server",
            ])
            .dir(root)
            .run(),
        "test" => cargo()
            .args(["nextest", "run", "--workspace"])
            .dir(root)
            .run()
            .and_then(|()| {
                cargo()
                    .args(["test", "--doc", "--workspace"])
                    .dir(root)
                    .run()
            })
            .and_then(|()| pnpm().args(["-r", "test"]).dir(root).run()),
        "test-rust" => cargo()
            .args(["nextest", "run", "--workspace"])
            .dir(root)
            .run(),
        "test-rust-all" => cargo()
            .args(["nextest", "run", "--workspace", "--run-ignored", "all"])
            .dir(root)
            .run(),
        "test-doc" => cargo()
            .args(["test", "--doc", "--workspace"])
            .dir(root)
            .run(),
        "test-web" => pnpm().args(["-r", "test"]).dir(root).run(),
        "test-sdk-rust" => cargo()
            .args(["nextest", "run", "-p", "vpay-sdk"])
            .dir(root)
            .run(),
        "test-sdk-node" => pnpm()
            .args(["--filter", "@vaam-apps/vpay-sdk", "test"])
            .dir(root)
            .run(),
        "build-sdk-node" => pnpm()
            .args(["--filter", "@vaam-apps/vpay-sdk", "build"])
            .dir(root)
            .run(),
        "test-sdk-browser" => pnpm()
            .args(["--filter", "@vaam-apps/vpay-stripe-js", "test"])
            .dir(root)
            .run(),
        "build-sdk-browser" => pnpm()
            .args(["--filter", "@vaam-apps/vpay-stripe-js", "build"])
            .dir(root)
            .run(),
        "build-checkout-browser" => build_checkout_browser(root),
        "build-storybook" => build_storybook(root),
        "test-storybook" => test_storybook(root),
        "playwright-browser" => pnpm()
            .args([
                "--filter",
                "@vpay/checkout",
                "exec",
                "playwright",
                "install",
                "chromium",
            ])
            .dir(root)
            .run(),
        "wasm-tools" => wasm_tools(root),
        "wasm-build" => super::scripts::build_wasm(root, &[]),
        "wasm-build-test" => super::scripts::build_wasm(root, &["--responder".to_owned()]),
        "fmt" => fmt(root),
        "fmt-check" => fmt_check_rust(root).and_then(|()| fmt_check_web(root)),
        "fmt-check-rust" => fmt_check_rust(root),
        "fmt-check-web" => fmt_check_web(root),
        "clippy" => cargo()
            .args([
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ])
            .dir(root)
            .run(),
        "lint" => fmt_check_rust(root)
            .and_then(|()| fmt_check_web(root))
            .and_then(|()| {
                cargo()
                    .args([
                        "clippy",
                        "--workspace",
                        "--all-targets",
                        "--",
                        "-D",
                        "warnings",
                    ])
                    .dir(root)
                    .run()
            })
            .and_then(|()| lint_web(root)),
        "lint-web" => lint_web(root),
        "deny" => cargo().args(["deny", "check"]).dir(root).run(),
        "audit-web" => audit_web(root),
        "verify-ignored" => verify_ignored(root),
        "verify" => verify(),
        "ci" => ci(),
        "up" => up(),
        "down" => Cmd::new("docker")
            .args(["compose", "down", "-v"])
            .dir(root)
            .run(),
        "dev-dashboard" => pnpm()
            .args(["--filter", "@vpay/dashboard", "dev"])
            .dir(root)
            .run(),
        "docs-check" => run_self(&["verify-status"]).and_then(|()| run_self(&["verify-links"])),
        "docs-check-citations" => run_self(&["verify-citations"]),
        _ => return None,
    };
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_gate_list_has_no_duplicates_and_ends_with_the_report() {
        let mut seen = std::collections::BTreeSet::new();
        for g in VERIFY_GATES {
            assert!(seen.insert(*g), "{g} is listed twice");
        }
        assert_eq!(VERIFY_GATES.last(), Some(&"verify-docs"));
    }

    #[test]
    fn nextest_counts_read_suites_tests_and_ignored_ones() {
        let l = json!({"rust-suites": {
            "a": {"testcases": {"t1": {"ignored": false}, "t2": {"ignored": true}}},
            "b": {"testcases": {"t3": {"ignored": false}}},
        }});
        assert_eq!(nextest_counts(&l), (2, 3, 1));
        assert_eq!(nextest_counts(&json!({})), (0, 0, 0));
    }

    #[test]
    fn a_registry_failure_is_not_an_advisory() {
        assert!(audit_output_is_network_failure(
            "ERR_PNPM_AUDIT_BAD_RESPONSE 500"
        ));
        assert!(audit_output_is_network_failure(
            "getaddrinfo EAI_AGAIN registry.npmjs.org"
        ));
        assert!(!audit_output_is_network_failure(
            "1 vulnerabilities found\nSeverity: high"
        ));
    }

    #[test]
    fn stylesheet_occurrences_are_counted_across_files() {
        let sheets = vec![
            "a{--color-base-100:#fff} b{--color-base-100:#000}".to_owned(),
            "c{x:var(--color-base-100)}".to_owned(),
        ];
        assert_eq!(count_occurrences(&sheets, "--color-base-100:"), 2);
        assert_eq!(count_occurrences(&sheets, "var(--color-base-100"), 1);
    }
}

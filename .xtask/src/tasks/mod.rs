//! Jobs that replaced the repository's bash scripts and its .xtask. `dispatch` is called from
//! `main` before its own table; it returns `None` for a command it does not own.

// The jobs are `pub` inside their modules so they can call one another; none leaves the crate.
#![allow(unreachable_pub)]

use std::path::Path;

mod ci;
mod demo;
mod dev;
mod flutter;
mod helm;
mod mtn;
mod no_shell;
mod schema;
mod scripts;
mod sh;
mod tauri;

pub(crate) use dev::VERIFY_GATES;
use sh::R;

/// The help text of the jobs this module owns.
pub const HELP: &str = "\
\x20      cargo xtask check no-shell        (a gate; no new bash script)
\x20      cargo xtask install | build | test | lint | fmt | verify | ci   (the everyday jobs)
\x20      cargo xtask <job>   for every other job; `cargo xtask jobs` lists them";

/// Every job this module owns, by group, for `cargo xtask jobs`.
pub const JOBS: &[(&str, &[&str])] = &[
    (
        "everyday",
        &[
            "install",
            "install-rust",
            "install-node",
            "build",
            "build-rust",
            "build-web",
            "build-dist",
            "test",
            "test-rust",
            "test-rust-all",
            "test-doc",
            "test-web",
            "fmt",
            "fmt-check",
            "fmt-check-rust",
            "fmt-check-web",
            "clippy",
            "lint",
            "lint-web",
            "deny",
            "audit-web",
            "verify",
            "verify-ignored",
            "ci",
            "docs-check",
            "docs-check-citations",
            "up",
            "down",
            "dev-dashboard",
        ],
    ),
    (
        "sdks and web",
        &[
            "test-sdk-rust",
            "test-sdk-node",
            "build-sdk-node",
            "test-sdk-browser",
            "build-sdk-browser",
            "build-checkout-browser",
            "build-storybook",
            "test-storybook",
            "playwright-browser",
            "wasm-tools",
            "wasm-build",
            "wasm-build-test",
            "build-wasm [--responder]",
            "dashboards",
            "dashboards-check",
        ],
    ),
    (
        "schema and conventions",
        &[
            "check-schema",
            "gen-dash-client",
            "verify-ui",
            "migrations-manifest",
            "cratestack-version",
            "check no-shell",
        ],
    ),
    (
        "tauri plugin",
        &[
            "test-tauri-rust",
            "test-tauri-core",
            "clippy-tauri-rust",
            "test-tauri-js",
            "check-tauri-mobile",
            "gen-tauri-wire-types",
            "check-tauri-wire-types",
            "compile-tauri-android [gradle args]",
            "compile-tauri-ios",
        ],
    ),
    (
        "flutter plugin",
        &[
            "install-flutter",
            "analyze-flutter",
            "test-flutter",
            "test-flutter-web",
            "test-flutter-e2e",
            "test-flutter-emulator",
        ],
    ),
    (
        "chart and release",
        &["helm-check", "test-alert-rules", "release-dry-run"],
    ),
    (
        "demo stack",
        &[
            "gen-e2e-signing-key",
            "gen-envelope-keys",
            "gen-demo-keys",
            "demo",
            "demo-up",
            "demo-walk",
            "demo-status",
            "demo-down",
            "demo-staff",
            "demo-shop",
            "demo-checkout",
            "demo-dashboard",
            "e2e-specs",
            "test-e2e",
            "stripe-compat",
            "sdk-live",
        ],
    ),
    (
        "ci helpers",
        &["wait-http --name N --url U [--tries N] [--follow] [--status-200] [--logs SERVICE]"],
    ),
    ("manual tools", &["mtn-sandbox <setup|pay|status|reset>"]),
];

pub fn dispatch(cmd: &str, args: &[String], root: &Path) -> Option<R> {
    let rest = sh::rest(args);
    if cmd == "check" {
        return Some(match rest.first().map(String::as_str) {
            Some("no-shell") => no_shell::run(root),
            other => Err(format!(
                "unknown check `{}`; the checks are: no-shell",
                other.unwrap_or("")
            )),
        });
    }
    if cmd == "jobs" {
        for (group, jobs) in JOBS {
            println!("{group}:");
            for j in *jobs {
                println!("  cargo xtask {j}");
            }
        }
        return Some(Ok(()));
    }
    match cmd {
        "mtn-sandbox" => return Some(mtn::run(root, rest)),
        "build-wasm" => return Some(scripts::build_wasm(root, rest)),
        "compile-tauri-android" => return Some(tauri::compile_android(root, rest)),
        "dashboards" => return Some(scripts::dashboards(root)),
        "dashboards-check" => return Some(scripts::dashboards_check(root)),
        "check-schema" => return Some(schema::check_schema(root)),
        "gen-dash-client" => return Some(schema::gen_dash_client(root)),
        "verify-ui" => return Some(schema::verify_ui(root)),
        "migrations-manifest" => return Some(schema::migrations_manifest(root)),
        "cratestack-version" => return Some(schema::print_cratestack_version(root, rest)),
        _ => {}
    }
    if let Some(r) = ci::dispatch(cmd, args, root) {
        return Some(r);
    }
    dev::dispatch(cmd, root)
        .or_else(|| tauri::dispatch(cmd, root))
        .or_else(|| flutter::dispatch(cmd, root))
        .or_else(|| helm::dispatch(cmd, root))
        .or_else(|| demo::dispatch(cmd, root))
}

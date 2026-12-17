//! Jobs that replaced the repository's bash scripts and its justfile. `dispatch` is called from
//! `main` before its own table; it returns `None` for a command it does not own.

use std::path::Path;

pub mod mtn;
pub mod no_shell;
pub mod scripts;
pub mod sh;

use sh::R;

/// The help text of the jobs this module owns.
pub const HELP: &str = "\
\x20      cargo xtask check no-shell                 (a gate; no new bash script)
\x20      cargo xtask mtn-sandbox <setup|pay|status|reset>   (a manual MTN sandbox test)
\x20      cargo xtask gen-tauri-wire-types           (writes the Tauri plugin's Kotlin, Swift and TypeScript types)
\x20      cargo xtask check-tauri-wire-types         (a gate; no generated wire type is tracked)
\x20      cargo xtask compile-tauri-android [args]   (the plugin's Android library, Gradle)
\x20      cargo xtask compile-tauri-ios              (the plugin's Swift package; macOS, Xcode)
\x20      cargo xtask build-wasm [--responder]       (the Node SDK's sealing module)
\x20      cargo xtask dashboards                     (regenerates deploy/dashboards)";

pub fn dispatch(cmd: &str, args: &[String], root: &Path) -> Option<R> {
    let rest = if args.is_empty() { &[][..] } else { &args[1..] };
    Some(match cmd {
        "check" => match rest.first().map(String::as_str) {
            Some("no-shell") => no_shell::run(root),
            other => Err(format!(
                "unknown check `{}`; the checks are: no-shell",
                other.unwrap_or("")
            )),
        },
        "mtn-sandbox" => mtn::run(root, rest),
        "gen-tauri-wire-types" => scripts::wire_types_generate(root),
        "check-tauri-wire-types" => scripts::wire_types_check(root),
        "compile-tauri-android" => scripts::compile_android(root, rest),
        "compile-tauri-ios" => scripts::compile_ios(root),
        "build-wasm" => scripts::build_wasm(root, rest),
        "dashboards" => scripts::dashboards(root),
        _ => return None,
    })
}

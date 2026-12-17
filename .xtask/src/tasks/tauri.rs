//! The Tauri plugin's cargo and pnpm jobs. Each refuses first when the plugin directory is not
//! there, rather than fail several commands deep with an error that names nothing useful.

use std::path::Path;

use super::dev::pnpm;
use super::sh::{R, cargo};

const PLUGIN: &str = "sdks/tauri/tauri-plugin-vpay-checkout";

/// The plugin crate is its own Cargo workspace, so every job drives cargo with `--manifest-path`.
fn preflight(root: &Path) -> R {
    let dir = root.join(PLUGIN);
    if !dir.is_dir() {
        return Err(format!(
            "{PLUGIN}: FAIL — this directory does not exist; there is nothing here for cargo or pnpm to build."
        ));
    }
    if !dir.join("Cargo.toml").is_file() {
        return Err(format!(
            "{PLUGIN}/Cargo.toml: FAIL — the directory exists and the crate manifest does not. Every job in this group drives cargo through --manifest-path, because this crate is its own workspace."
        ));
    }
    Ok(())
}

fn manifest(root: &Path, sub: &str) -> String {
    root.join(PLUGIN)
        .join(sub)
        .join("Cargo.toml")
        .display()
        .to_string()
}

/// `cargo xtask compile-tauri-android [gradle args]`.
pub fn compile_android(root: &Path, args: &[String]) -> R {
    preflight(root)?;
    super::scripts::compile_android(root, args)
}

pub fn dispatch(cmd: &str, root: &Path) -> Option<R> {
    let core = || manifest(root, "core");
    let plugin = || manifest(root, "");
    let r = match cmd {
        "test-tauri-rust" => preflight(root).and_then(|()| {
            cargo()
                .args(["test", "--manifest-path", &plugin()])
                .dir(root)
                .run()
        }),
        "test-tauri-core" => preflight(root).and_then(|()| {
            cargo()
                .args(["test", "--manifest-path", &core()])
                .dir(root)
                .run()?;
            cargo()
                .args([
                    "clippy",
                    "--manifest-path",
                    &core(),
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings",
                ])
                .dir(root)
                .run()?;
            cargo()
                .args(["fmt", "--manifest-path", &core(), "--check"])
                .dir(root)
                .run()
        }),
        "clippy-tauri-rust" => preflight(root).and_then(|()| {
            cargo()
                .args([
                    "clippy",
                    "--manifest-path",
                    &plugin(),
                    "--all-targets",
                    "--",
                    "-D",
                    "warnings",
                ])
                .dir(root)
                .run()
        }),
        "test-tauri-js" => preflight(root).and_then(|()| {
            pnpm()
                .args(["--filter", "@vaam-apps/vpay-tauri-checkout", "test"])
                .dir(root)
                .run()
        }),
        "check-tauri-mobile" => preflight(root).and_then(|()| {
            for target in ["aarch64-linux-android", "aarch64-apple-ios"] {
                cargo()
                    .args(["check", "--manifest-path", &plugin(), "--target", target])
                    .dir(root)
                    .run()?;
            }
            Ok(())
        }),
        "gen-tauri-wire-types" => {
            preflight(root).and_then(|()| super::scripts::wire_types_generate(root))
        }
        "check-tauri-wire-types" => {
            preflight(root).and_then(|()| super::scripts::wire_types_check(root))
        }
        "compile-tauri-ios" => preflight(root).and_then(|()| super::scripts::compile_ios(root)),
        _ => return None,
    };
    Some(r)
}

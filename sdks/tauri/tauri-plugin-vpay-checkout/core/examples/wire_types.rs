//! Writes the Kotlin, Swift and TypeScript copies of the plugin's wire types
//! from the Rust ones (`vpay_checkout_core::wire`), so none of the four is
//! written by hand. Run it through the plugin's `wire-types.sh`, or:
//!
//! ```text
//! cargo run --manifest-path sdks/tauri/tauri-plugin-vpay-checkout/core/Cargo.toml \
//!     --no-default-features --features wire-types --example wire_types
//! ```
//!
//! With `--check` it writes nothing and exits 1 when a committed file differs
//! from what the types generate now (CI runs that).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use specta_kotlin::{Kotlin, Serialization};
use specta_swift::Swift;
use specta_typescript::Typescript;

const COMMAND: &str = "sdks/tauri/tauri-plugin-vpay-checkout/wire-types.sh generate";

const KOTLIN: &str = "android/src/main/java/dev/vpay/tauri/checkout/generated/WireTypes.kt";
const SWIFT: &str = "ios/Sources/VpayCheckoutPlugin/Generated/WireTypes.swift";
const TYPESCRIPT: &str = "guest-js/generated/wire-types.ts";

fn header(comment: &str) -> String {
    format!(
        "{comment} GENERATED FILE, DO NOT EDIT.\n\
         {comment} Source: the Rust types of `vpay-checkout-core` (`core/src/wire.rs`, `flow.rs`, `wizard.rs`).\n\
         {comment} Regenerate with: {COMMAND}"
    )
}

fn files() -> Result<Vec<(&'static str, String)>, String> {
    let all = vpay_checkout_core::wire::types();
    let native = vpay_checkout_core::wire::native_types();
    let sheet = vpay_checkout_core::wire::sheet_types();
    let err = |what: &str, e: &dyn std::fmt::Debug| format!("{what}: {e:?}");

    let ts = Typescript::new()
        .header(header("//"))
        .export(&all, specta_serde::Format)
        .map_err(|e| err("TypeScript", &e))?;
    let swift = Swift::new()
        .header(header("//"))
        .export(&native, specta_serde::Format)
        .map_err(|e| err("Swift", &e))?;
    let kotlin = Kotlin::new()
        .header(header("//"))
        .package("dev.vpay.tauri.checkout")
        .serialization(Serialization::Kotlinx)
        .export(&sheet, specta_serde::Format)
        .map_err(|e| err("Kotlin", &e))?;
    Ok(vec![(TYPESCRIPT, ts), (SWIFT, swift), (KOTLIN, kotlin)])
}

fn plugin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn main() -> ExitCode {
    let check = std::env::args().any(|a| a == "--check");
    let files = match files() {
        Ok(files) => files,
        Err(message) => {
            eprintln!("wire types: cannot generate: {message}");
            return ExitCode::FAILURE;
        }
    };
    let root = plugin_dir();
    let mut drifted = false;
    for (relative, text) in files {
        let path = root.join(relative);
        if check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                eprintln!("wire types: {relative} differs from the Rust types");
                drifted = true;
            }
        } else if let Err(e) = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, text))
        {
            eprintln!("wire types: cannot write {relative}: {e}");
            return ExitCode::FAILURE;
        } else {
            println!("wrote {relative}");
        }
    }
    if drifted {
        eprintln!("wire types: run `{COMMAND}` and commit the result");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

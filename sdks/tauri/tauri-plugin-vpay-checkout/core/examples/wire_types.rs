//! Writes one language's copy of the plugin's wire types from the Rust ones
//! (`vpay_checkout_core::wire`), so none of the four is written by hand and
//! none is committed. Every build that needs a copy runs this itself:
//!
//! ```text
//! cargo run --example wire_types --features wire-types -- <kotlin|swift|typescript> <output file>
//! ```

use std::path::Path;
use std::process::ExitCode;

use vpay_checkout_core::wire_export::{Language, write};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(language), Some(path), None) = (
        args.first().and_then(|name| Language::parse(name)),
        args.get(1),
        args.get(2),
    ) else {
        eprintln!("usage: wire_types <kotlin|swift|typescript> <output file>");
        return ExitCode::from(2);
    };
    match write(language, Path::new(path)) {
        Ok(()) => {
            println!("wrote {path}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("wire types: cannot write {path}: {message}");
            ExitCode::FAILURE
        }
    }
}

//! Writes the Kotlin, Swift and TypeScript copies of the wire types from the
//! Rust ones in [`crate::wire`]. None of the copies is in version control: each
//! build that needs one calls this first (the Gradle task of `android/`, the
//! plugin crate's `build.rs` on iOS, the scripts of `guest-js`), through the
//! `wire_types` example or directly. Behind the `wire-types` feature, so a
//! consumer of this crate never compiles the exporters.

use std::path::Path;

use specta_kotlin::{Kotlin, Serialization};
use specta_swift::Swift;
use specta_typescript::Typescript;

/// A language the wire types can be written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Kotlin,
    Swift,
    TypeScript,
}

impl Language {
    /// The name the `wire_types` example takes on its command line.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "kotlin" => Some(Self::Kotlin),
            "swift" => Some(Self::Swift),
            "typescript" => Some(Self::TypeScript),
            _ => None,
        }
    }
}

fn header() -> String {
    "// GENERATED AT BUILD TIME, NOT IN VERSION CONTROL, DO NOT EDIT.\n\
     // Source: the Rust types of `vpay-checkout-core` (`core/src/wire.rs`, `flow.rs`, `wizard.rs`).\n\
     // Written by `core/examples/wire_types.rs`."
        .to_owned()
}

/// The text of one language's copy.
pub fn render(language: Language) -> Result<String, String> {
    let err = |what: &str, e: &dyn std::fmt::Debug| format!("{what}: {e:?}");
    match language {
        Language::TypeScript => Typescript::new()
            .header(header())
            .export(&crate::wire::types(), specta_serde::Format)
            .map_err(|e| err("TypeScript", &e)),
        Language::Swift => Swift::new()
            .header(header())
            .export(&crate::wire::native_types(), specta_serde::Format)
            .map_err(|e| err("Swift", &e)),
        Language::Kotlin => Kotlin::new()
            .header(header())
            .package("dev.vpay.tauri.checkout")
            .serialization(Serialization::Kotlinx)
            .export(&crate::wire::sheet_types(), specta_serde::Format)
            .map_err(|e| err("Kotlin", &e)),
    }
}

/// Writes one language's copy to `path`, creating its directory. The file is
/// left alone when it already holds exactly this text, so a build tool that
/// watches its modification time does not rebuild for nothing.
pub fn write(language: Language, path: &Path) -> Result<(), String> {
    let text = render(language)?;
    if std::fs::read_to_string(path).ok().as_deref() == Some(text.as_str()) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

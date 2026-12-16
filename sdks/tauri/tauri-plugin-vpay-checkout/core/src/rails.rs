//! Which of a session's rails the native sheet can take, mirroring the Flutter
//! SDK's `rails.dart`. A push rail whose fields are all phone numbers is
//! supported, whatever it asks for: each of its fields gets a page of its own
//! (`fields.rs`). A redirect rail finishes on the rail's own web page; the
//! native mobile sheet has no web page, so it is reported unsupported, never
//! opened.

use crate::model::Rail;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Unsupported {
    /// Not allowed by `allowed_methods`.
    NotAllowed,
    /// A redirect rail (it needs a browser) or a flow this core does not know.
    NeedsBrowser,
    /// Reserved: no field kind is unrenderable any more (an unknown kind is
    /// drawn as text). Kept so the serialised vocabulary does not shrink.
    UnrenderableField,
}

#[derive(Debug, Default)]
pub struct Choices {
    pub supported: Vec<Rail>,
    pub unsupported: Vec<(Rail, Unsupported)>,
}

pub fn choices(rails: &[Rail], allowed: Option<&[String]>) -> Choices {
    let mut out = Choices::default();
    for rail in rails {
        if allowed.is_some_and(|a| !a.contains(&rail.code)) {
            out.unsupported
                .push((rail.clone(), Unsupported::NotAllowed));
        } else if rail.flow != "push" {
            out.unsupported
                .push((rail.clone(), Unsupported::NeedsBrowser));
        } else {
            out.supported.push(rail.clone());
        }
    }
    out
}

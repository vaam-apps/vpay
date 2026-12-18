//! The bank's page, inside the sheet: which navigations it may make.
//!
//! When a card needs the bank's check (3-D Secure), the host embeds the bank's
//! page in a web view inside the sheet. The page is the bank's, so the core
//! decides what it may do. [`BankGate::decide`] is asked for every navigation
//! the web view starts and answers one of three things:
//!
//! * [`Verdict::Allow`]: load it. The bank's own origin, and the origins the
//!   bank sends the payer through by a redirect.
//! * [`Verdict::Done`]: it is the return URL. Stop loading, close the page and
//!   let the core read the payment's outcome.
//! * [`Verdict::Refuse`]: anything else. Never open it, never hand it to the
//!   system browser.
//!
//! A web view asks this question synchronously, in the middle of a navigation,
//! so the host cannot wait for the core's event channel. Kotlin and Swift
//! therefore carry the same few rules (`BankGate.kt`, `VpayBankGate.swift`)
//! and run the same table of cases as this module's tests
//! (`tests/bank_gate.json`): a rule changes in one place, and a test fails in
//! the others until they follow.

use serde::Serialize;
use url::Url;

/// What a navigation is: the page itself, or a frame inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Frame {
    Main,
    Sub,
}

/// The answer to one navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Allow,
    Done,
    Refuse,
}

/// The rules of one bank page: where it starts and where it must end.
#[derive(Debug, Clone)]
pub struct BankGate {
    challenge: Url,
    return_url: Url,
    /// Origins the page may navigate to: the challenge's, then each one a
    /// redirect led to.
    origins: Vec<String>,
}

impl BankGate {
    /// `None` when either URL cannot be trusted: a challenge that is not `https`
    /// (`http` only when `allow_insecure`, for a demo stack), one with a user
    /// name or password in it, one with no host, or a return URL that is not
    /// `http(s)` with a host.
    pub fn new(challenge: &str, return_url: &str, allow_insecure: bool) -> Option<Self> {
        let challenge = Url::parse(challenge).ok()?;
        let return_url = Url::parse(return_url).ok()?;
        let scheme_ok =
            challenge.scheme() == "https" || (allow_insecure && challenge.scheme() == "http");
        if !scheme_ok || challenge.host_str().is_none() || has_credentials(&challenge) {
            return None;
        }
        if !matches!(return_url.scheme(), "http" | "https")
            || return_url.host_str().is_none()
            || has_credentials(&return_url)
        {
            return None;
        }
        let origins = vec![challenge.origin().ascii_serialization()];
        Some(Self {
            challenge,
            return_url,
            origins,
        })
    }

    /// The URL the page opens on.
    pub fn challenge_url(&self) -> &str {
        self.challenge.as_str()
    }

    /// Whether the navigation to `url` may go on. `redirect` is true when the
    /// server sent the payer there (a 3xx), false for a tap, a script or a form.
    pub fn decide(&mut self, url: &str, frame: Frame, redirect: bool) -> Verdict {
        let Ok(url) = Url::parse(url) else {
            return Verdict::Refuse;
        };
        if frame == Frame::Sub && url.as_str() == "about:blank" {
            return Verdict::Allow;
        }
        // Same scheme as the challenge, so a page that was given `https` never
        // falls to `http`, and `javascript:`, `data:`, `file:` and the rest never load.
        if url.scheme() != self.challenge.scheme()
            && !(frame == Frame::Main && self.is_return(&url))
        {
            return Verdict::Refuse;
        }
        if url.host_str().is_none() || has_credentials(&url) {
            return Verdict::Refuse;
        }
        if frame == Frame::Main && self.is_return(&url) {
            return Verdict::Done;
        }
        let origin = url.origin().ascii_serialization();
        if self.origins.contains(&origin) {
            return Verdict::Allow;
        }
        match frame {
            // A frame is the bank's own device check or logo: it cannot take the
            // payer anywhere, so any origin on the page's scheme may load in it.
            Frame::Sub => Verdict::Allow,
            Frame::Main if redirect => {
                self.origins.push(origin);
                Verdict::Allow
            }
            Frame::Main => Verdict::Refuse,
        }
    }

    /// Whether `url` is the return URL, the end of the bank's page.
    pub fn reaches_return(&self, url: &str) -> bool {
        Url::parse(url).is_ok_and(|u| self.is_return(&u))
    }

    /// The return URL: the same origin and path. The query and fragment are
    /// the return page's own and do not count.
    fn is_return(&self, url: &Url) -> bool {
        url.origin() == self.return_url.origin()
            && url.scheme() == self.return_url.scheme()
            && url.path() == self.return_url.path()
    }
}

fn has_credentials(url: &Url) -> bool {
    !url.username().is_empty() || url.password().is_some()
}

/// Where the web view is, for the bar above it. The path has no query and no
/// fragment: they hold the bank's tokens, and the bar is for the payer to read.
#[derive(specta::Type, Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BankLocation {
    /// The page is on `https`: the bar draws its lock.
    pub secure: bool,
    pub host: String,
    pub path: String,
}

impl BankLocation {
    pub fn of(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        Some(Self {
            secure: url.scheme() == "https",
            host: url.host_str()?.to_owned(),
            path: url.path().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASES: &str = include_str!("../tests/bank_gate.json");

    #[derive(serde::Deserialize)]
    struct Case {
        name: String,
        challenge: String,
        #[serde(rename = "return")]
        return_url: String,
        #[serde(default, rename = "allowInsecure")]
        allow_insecure: bool,
        steps: Vec<Step>,
    }

    #[derive(serde::Deserialize)]
    struct Step {
        url: String,
        frame: Frame,
        redirect: bool,
        expect: Verdict,
    }

    #[test]
    fn every_case_of_the_shared_table_gets_its_verdict() {
        let cases: Vec<Case> = serde_json::from_str(CASES).unwrap_or_default();
        assert!(cases.len() >= 12, "the table is read");
        for case in cases {
            let mut gate = BankGate::new(&case.challenge, &case.return_url, case.allow_insecure)
                .unwrap_or_else(|| panic!("{}: a gate", case.name));
            for step in case.steps {
                assert_eq!(
                    gate.decide(&step.url, step.frame, step.redirect),
                    step.expect,
                    "{}: {}",
                    case.name,
                    step.url
                );
            }
        }
    }

    #[test]
    fn a_challenge_that_cannot_be_trusted_makes_no_gate() {
        let back = "https://pay.example/return";
        assert!(BankGate::new("https://bank.example/3ds", back, false).is_some());
        assert!(BankGate::new("http://bank.example/3ds", back, false).is_none());
        assert!(BankGate::new("http://bank.example/3ds", back, true).is_some());
        assert!(BankGate::new("javascript:alert(1)", back, true).is_none());
        assert!(BankGate::new("https://u:p@bank.example/3ds", back, false).is_none());
        assert!(BankGate::new("not a url", back, false).is_none());
        assert!(BankGate::new("https://bank.example/3ds", "intent://x", false).is_none());
    }

    #[test]
    fn the_bar_shows_the_host_and_the_path_and_never_the_query() {
        let at = BankLocation::of("https://acs.bank.example/challenge/42?token=s3cret#x").unwrap();
        assert_eq!(
            at,
            BankLocation {
                secure: true,
                host: "acs.bank.example".into(),
                path: "/challenge/42".into()
            }
        );
        assert!(!BankLocation::of("http://bank.example/").unwrap().secure);
        assert!(BankLocation::of("javascript:alert(1)").is_none());
    }
}

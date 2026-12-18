//! Jobs CI calls that are not a recipe of the old task runner: waiting for a service in the demo
//! stack to answer.

use std::path::Path;
use std::time::{Duration, Instant};

use super::sh::{Cmd, R, say};

/// What `cargo xtask wait-http` was asked to wait for.
#[derive(Debug, PartialEq, Eq)]
pub struct Wait {
    pub name: String,
    pub url: String,
    pub tries: u64,
    pub follow: bool,
    /// Succeed only on exactly HTTP 200 (otherwise any 2xx).
    pub exact_200: bool,
    pub logs: Option<String>,
}

/// Read `--name N --url U [--tries T] [--follow] [--status-200] [--logs SERVICE]`.
pub fn parse_wait(args: &[String]) -> R<Wait> {
    let mut w = Wait {
        name: String::new(),
        url: String::new(),
        tries: 90,
        follow: false,
        exact_200: false,
        logs: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |flag: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("wait-http: {flag} needs a value"))
        };
        match a.as_str() {
            "--name" => w.name = value("--name")?,
            "--url" => w.url = value("--url")?,
            "--tries" => {
                w.tries = value("--tries")?
                    .parse()
                    .map_err(|_| "wait-http: --tries is not a number".to_owned())?
            }
            "--logs" => w.logs = Some(value("--logs")?),
            "--follow" => w.follow = true,
            "--status-200" => w.exact_200 = true,
            other => return Err(format!("wait-http: unknown argument `{other}`")),
        }
    }
    if w.name.is_empty() || w.url.is_empty() {
        return Err("usage: cargo xtask wait-http --name NAME --url URL [--tries N] [--follow] [--status-200] [--logs SERVICE]".into());
    }
    Ok(w)
}

fn status_of(url: &str, follow: bool) -> u32 {
    let mut c = Cmd::new("curl").args(["-s", "-o", "/dev/null", "-w", "%{http_code}"]);
    if follow {
        c = c.arg("-L");
    }
    c.args(["--max-time", "10"])
        .arg(url)
        .capture()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or(0)
}

/// `cargo xtask wait-http`: poll a URL once a second. On failure, print the demo stack's containers
/// and the logs of one service, and fail.
pub fn wait_http(root: &Path, args: &[String]) -> R {
    let w = parse_wait(args)?;
    let start = Instant::now();
    let mut last = 0;
    for i in 1..=w.tries {
        last = status_of(&w.url, w.follow);
        let ok = if w.exact_200 {
            last == 200
        } else {
            (200..300).contains(&last)
        };
        if ok {
            say(&format!(
                "{}: answered {} ({last}) after {i}s",
                w.name, w.url
            ));
            return Ok(());
        }
        let next = start + Duration::from_secs(i);
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
    }
    println!(
        "::error::{} never answered {} (last status: '{last}')",
        w.name, w.url
    );
    let compose = |rest: &[&str]| {
        Cmd::new("docker")
            .args([
                "compose",
                "-f",
                "compose.yml",
                "-f",
                "compose.e2e.yml",
                "-f",
                "compose.demo.yml",
            ])
            .args(rest)
            .dir(root)
            .ok()
    };
    let _ = compose(&["ps"]);
    if let Some(svc) = &w.logs {
        let _ = compose(&["logs", "--no-color", svc]);
    }
    Err(format!("{} never answered {}", w.name, w.url))
}

pub fn dispatch(cmd: &str, args: &[String], root: &Path) -> Option<R> {
    match cmd {
        "wait-http" => Some(wait_http(root, super::sh::rest(args))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_arguments_are_read() {
        let w = parse_wait(&a(&[
            "--name",
            "dashboard",
            "--url",
            "http://x/",
            "--tries",
            "60",
            "--follow",
            "--status-200",
            "--logs",
            "dashboard",
        ]))
        .expect("parses");
        assert_eq!(
            w,
            Wait {
                name: "dashboard".into(),
                url: "http://x/".into(),
                tries: 60,
                follow: true,
                exact_200: true,
                logs: Some("dashboard".into())
            }
        );
    }

    #[test]
    fn a_missing_name_or_url_or_an_unknown_flag_is_refused() {
        assert!(parse_wait(&a(&["--name", "x"])).is_err());
        assert!(parse_wait(&a(&["--name", "x", "--url", "u", "--bogus"])).is_err());
        assert!(parse_wait(&a(&["--name", "x", "--url", "u", "--tries", "many"])).is_err());
    }

    #[test]
    fn a_service_that_never_answers_fails_within_its_tries() {
        let root = std::env::temp_dir();
        let r = wait_http(
            &root,
            &a(&[
                "--name",
                "nothing",
                "--url",
                "http://127.0.0.1:9/",
                "--tries",
                "1",
            ]),
        );
        assert!(r.is_err());
    }
}

//! The ratchet: the set of `.sh` files in the repository may only shrink. It reads the repository
//! (tracked files and new files git does not ignore) and `.xtask/shell.allow`.

use std::collections::BTreeSet;
use std::path::Path;

use super::sh::{Cmd, R, read};

pub const ALLOW_FILE: &str = ".xtask/shell.allow";

/// The paths in an allow file: one per line, `#` starts a comment, blank lines are ignored.
pub fn parse_allow(text: &str) -> BTreeSet<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The problems: a script that is not listed, and a listed script that is gone.
pub fn problems(found: &BTreeSet<String>, allowed: &BTreeSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for f in found.difference(allowed) {
        out.push(format!(
            "{f}: a new bash script. Write the job as a `cargo xtask` subcommand instead (docs/checks.md)."
        ));
    }
    for f in allowed.difference(found) {
        out.push(format!(
            "{f}: listed in {ALLOW_FILE} but it no longer exists. Delete the line, so the list only shrinks."
        ));
    }
    out
}

fn scripts(root: &Path) -> R<BTreeSet<String>> {
    let listing = Cmd::new("git")
        .args(["ls-files", "-co", "--exclude-standard", "--", "*.sh"])
        .dir(root)
        .output()?;
    Ok(listing
        .lines()
        .filter(|l| root.join(l).is_file())
        .map(str::to_owned)
        .collect())
}

/// `cargo xtask check no-shell`.
pub fn run(root: &Path) -> R {
    let allowed = parse_allow(&read(&root.join(ALLOW_FILE))?);
    let found = scripts(root)?;
    let bad = problems(&found, &allowed);
    if bad.is_empty() {
        println!("no-shell: ok ({} bash scripts left, none new)", found.len());
        return Ok(());
    }
    for p in &bad {
        eprintln!("{p}");
    }
    Err(format!("no-shell: {} problem(s)", bad.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn allow_file_ignores_comments_and_blanks() {
        let a = parse_allow("# header\n\ntools/a.sh\ntools/b.sh  # why\n   \n");
        assert_eq!(a, set(&["tools/a.sh", "tools/b.sh"]));
    }

    #[test]
    fn a_listed_script_passes() {
        assert!(problems(&set(&["a.sh"]), &set(&["a.sh"])).is_empty());
    }

    #[test]
    fn an_unlisted_script_fails() {
        let p = problems(&set(&["a.sh", "tests/new/run.sh"]), &set(&["a.sh"]));
        assert_eq!(p.len(), 1);
        assert!(
            p.first()
                .is_some_and(|m| m.starts_with("tests/new/run.sh: a new bash script")),
            "{p:?}"
        );
    }

    #[test]
    fn a_listed_script_that_is_gone_fails() {
        let p = problems(&set(&["a.sh"]), &set(&["a.sh", "gone.sh"]));
        assert_eq!(p.len(), 1);
        assert!(
            p.first()
                .is_some_and(|m| m.starts_with("gone.sh: listed in")),
            "{p:?}"
        );
    }
}

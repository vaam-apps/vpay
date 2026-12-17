//! The schema and repository-convention jobs that were justfile recipes: `check-schema`,
//! `gen-dash-client`, `verify-ui` and `migrations-manifest`.

use std::collections::BTreeSet;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::sh::{Cmd, R, TempDir, read, say, which, write};

/// The one place the pinned CrateStack CLI version lives.
pub const CRATESTACK_VERSION_FILE: &str = "schemas/cratestack.version";
/// The fewest `model` and `enum` declarations the schema may hold before the gate calls it truncated.
const MIN_DECLARATIONS: usize = 15;
const SCHEMA: &str = "schemas/vpay.cstack";
const DASH_CLIENT_FLAGS: &[&str] = &[
    "--schema",
    SCHEMA,
    "--package-name",
    "@vpay/dash-client",
    "--base-path",
    "/dash/v1",
    "--template-dir",
    "schemas/typescript-client",
];

/// The pinned version, read from `schemas/cratestack.version`.
pub fn cratestack_version(root: &Path) -> R<String> {
    let v = read(&root.join(CRATESTACK_VERSION_FILE))?.trim().to_owned();
    if v.is_empty() || !v.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err(format!(
            "{CRATESTACK_VERSION_FILE} holds `{v}`, not a version like 0.20.4"
        ));
    }
    Ok(v)
}

/// Lines that open a `model` or `enum` declaration.
pub fn count_declarations(schema: &str) -> usize {
    schema
        .lines()
        .filter(|l| {
            let rest = l.strip_prefix("model ").or_else(|| l.strip_prefix("enum "));
            rest.is_some_and(|r| r.chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        })
        .count()
}

/// True when the schema has a `datasource <name> {` block.
pub fn has_datasource(schema: &str) -> bool {
    schema.lines().any(|l| {
        l.strip_prefix("datasource ").is_some_and(|r| {
            let name: String = r
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            !name.is_empty()
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && r[name.len()..].starts_with(" {")
        })
    })
}

/// `cargo xtask cratestack-version [--github-output]`: print the pinned version, or append
/// `version=<it>` to the file named by `$GITHUB_OUTPUT`. A missing, empty or malformed pin is an
/// error either way, so a workflow can never pass an empty version on (the install action treats an
/// empty one as `latest`).
pub fn print_cratestack_version(root: &Path, args: &[String]) -> R {
    let v = cratestack_version(root)?;
    if args.first().map(String::as_str) == Some("--github-output") {
        let path = std::env::var("GITHUB_OUTPUT")
            .map_err(|_| "cratestack-version: GITHUB_OUTPUT is not set".to_owned())?;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .map_err(|e| format!("open {path}: {e}"))?;
        std::io::Write::write_all(&mut f, format!("version={v}\n").as_bytes())
            .map_err(|e| format!("write {path}: {e}"))?;
        return Ok(());
    }
    println!("{v}");
    Ok(())
}

/// Copy `from` to `to` without its top-level `node_modules` (a pnpm symlink farm that
/// cratestack's drift walker follows into).
fn copy_without_node_modules(from: &Path, to: &Path) -> R {
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from)
        .map_err(|e| format!("{}: {e}", from.display()))?
        .flatten()
    {
        let name = e.file_name();
        if name == "node_modules" {
            continue;
        }
        let (src, dst) = (e.path(), to.join(&name));
        if src.is_dir() {
            super::sh::copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst).map_err(|e| format!("copy {}: {e}", src.display()))?;
        }
    }
    Ok(())
}

/// `cargo xtask check-schema`: the schema type-checks under the pinned CrateStack CLI, and the
/// dashboard's generated client is not stale against it.
pub fn check_schema(root: &Path) -> R {
    let pinned = cratestack_version(root)?;
    if !which("cratestack") {
        return Err(format!(
            "check-schema: FAIL — needs the 'cratestack' CLI on PATH, and it is not there.\ncheck-schema: this is a failure, not a skip: nothing checked {SCHEMA} in this run.\n\n  Install the pinned release:\n\n      cargo install cratestack-cli --locked --version {pinned}\n\n  There is also a prebuilt binary for five target triples (x86_64/aarch64 linux-gnu and\n  apple-darwin, x86_64-pc-windows-msvc) at\n  https://github.com/cratestack/cratestack/releases/tag/v{pinned} — linux MUSL has none."
        ));
    }
    let found = Cmd::new("cratestack").arg("--version").output()?;
    let found = found.split_whitespace().nth(1).unwrap_or("").to_owned();
    if found != pinned {
        eprintln!(
            "check-schema: WARNING — cratestack {found} on PATH, this repository pins {pinned}.\ncheck-schema: the check below still ran in full, but against the {found} grammar."
        );
    }
    let schema = read(&root.join(SCHEMA))?;
    if !has_datasource(&schema) {
        return Err(format!(
            "check-schema: FAIL — {SCHEMA} declares no 'datasource' block.\ncheck-schema: without one, cratestack treats it as a client-only schema and stops applying every\ncheck-schema: database-backed-model rule — including the list-arity refusal this gate is proven with.\ncheck-schema: It would still say 'schema OK'. If dropping the datasource is deliberate, change this job\ncheck-schema: and docs/status.md in the same commit and say what the gate still covers."
        ));
    }
    let declarations = count_declarations(&schema);
    if declarations < MIN_DECLARATIONS {
        return Err(format!(
            "check-schema: FAIL — {SCHEMA} declares {declarations} model/enum(s), fewer than the floor of {MIN_DECLARATIONS}.\ncheck-schema: an emptied or truncated .cstack file type-checks vacuously and cratestack prints\ncheck-schema: 'schema OK' for it, so a green here would mean nothing. If declarations were removed on\ncheck-schema: purpose, lower MIN_DECLARATIONS in .xtask/src/tasks/schema.rs in the same commit."
        ));
    }
    say(&format!(
        "check-schema: cratestack {found}, schema {SCHEMA} ({declarations} model/enum declarations, datasource present)"
    ));
    Cmd::new("cratestack")
        .args(["check", "--schema", SCHEMA])
        .dir(root)
        .run()?;
    say(&format!(
        "check-schema: ok — {SCHEMA} type-checks under cratestack {found}"
    ));

    // The dashboard's generated client is a second thing this schema produces. Checked against a
    // COPY without `node_modules/` (cratestack#1235: the drift walker follows pnpm's symlinks).
    let tmp = TempDir::new("dash-client")?;
    let copy = tmp.path().join("dash-client");
    copy_without_node_modules(&root.join("frontends/packages/dash-client"), &copy)?;
    let drift = Cmd::new("cratestack")
        .arg("generate-typescript")
        .args(DASH_CLIENT_FLAGS)
        .arg("--out")
        .arg(copy.display().to_string())
        .arg("--check")
        .dir(root)
        .ok()?;
    if !drift {
        return Err(format!(
            "check-schema: FAIL — frontends/packages/dash-client is stale against {SCHEMA}.\ncheck-schema: run `cargo xtask gen-dash-client` and commit the result in the same change."
        ));
    }
    say(&format!(
        "check-schema: ok — frontends/packages/dash-client matches {SCHEMA}"
    ));
    Ok(())
}

/// `cargo xtask gen-dash-client`: regenerate the dashboard's API client from the schema.
pub fn gen_dash_client(root: &Path) -> R {
    Cmd::new("cratestack")
        .arg("generate-typescript")
        .args(DASH_CLIENT_FLAGS)
        .args(["--out", "frontends/packages/dash-client"])
        .dir(root)
        .run()
}

const RULES: &[(&str, &str, &[&str], &str)] = &[
    (
        "-nE",
        r#"\b(bg|text|border|ring|fill|stroke|from|via|to|decoration|outline|shadow|accent|caret|divide|placeholder)-((red|green|blue|amber|yellow|slate|gray|zinc|neutral|stone|emerald|teal|sky|indigo|violet|rose|orange|lime|cyan|fuchsia|pink)-[0-9]{2,3}|black|white)(/[0-9]+)?\b"#,
        &["frontends/apps", "examples/shop"],
        "verify-ui: a palette colour outside a theme token — use a daisyUI theme token",
    ),
    (
        "-nE",
        r#"\b(bg|text|border|ring|fill|stroke|from|via|to|decoration|outline|shadow|accent|caret|divide|placeholder)-\[(#|rgb|hsl|oklch|color-mix)"#,
        &["frontends/apps", "examples/shop"],
        "verify-ui: a hard-coded colour value — use a daisyUI theme token",
    ),
    (
        "-nE",
        r#"\b(form-control|label-text|label-text-alt|btn-group|input-group|card-compact|input-bordered|select-bordered|textarea-bordered|tabs-bordered|tabs-lifted|tabs-boxed)\b"#,
        &["frontends", "examples", ":!docs", ":!frontends/packages/ui"],
        "verify-ui: a daisyUI 4 class removed in daisyUI 5",
    ),
    (
        "-n",
        r#"!important"#,
        &[
            "frontends",
            "examples",
            ":!frontends/apps/checkout/app/globals.css",
            ":!frontends/apps/checkout/src/config/theme.ts",
            ":!examples/checkout-browser/index.html",
        ],
        "verify-ui: !important outside the documented exemptions",
    ),
    (
        "-nE",
        r#"(from|import|require\(|resolve\()[[:space:]]*["']@vpay/ui|@import[[:space:]]+["']@vpay/ui|"@vpay/ui"[[:space:]]*:"#,
        &[
            "frontends",
            "examples",
            "sdks",
            ":!*.md",
            ":!frontends/packages/ui",
        ],
        "verify-ui: @vpay/ui was deleted on 2026-09-12 — nothing may import it",
    ),
    (
        "-nE",
        r#"["'][.]{1,2}/(\.\./)?ui/src|["']frontends/packages/ui"#,
        &[
            "frontends",
            "examples",
            "sdks",
            ".github",
            ":!*.md",
            ":!frontends/packages/ui",
            ":!frontends/packages/config/src/eslint.test.js",
        ],
        "verify-ui: a path into the deleted frontends/packages/ui",
    ),
    (
        "-n",
        r#"cva("#,
        &["frontends/apps", "examples"],
        "verify-ui: a cva variant map in an app",
    ),
    (
        "-nE",
        r#"className[[:space:]]*=[[:space:]]*[{]"#,
        &[
            "frontends/apps",
            ":!*.test.ts",
            ":!*.test.tsx",
            ":!*.stories.tsx",
        ],
        "verify-ui: a computed className in an app — a class string assembled at runtime is a variant map; put the variants in a component",
    ),
    (
        "-nE",
        r#"\b(bg|text|border|ring|fill|stroke|divide|outline|shadow)-(state-[a-z]+-(fg|bg|border)|destructive(-foreground)?)\b"#,
        &[
            "frontends/apps",
            ":!*.test.ts",
            ":!*.test.tsx",
            ":!*.stories.tsx",
        ],
        "verify-ui: a status colour written in an app — use a status system or an InlineBanner variant",
    ),
    (
        "-nE",
        r#"className="[^"]{61,}""#,
        &[
            "frontends/apps",
            ":!*.test.ts",
            ":!*.test.tsx",
            ":!*.stories.tsx",
        ],
        "verify-ui: a className over 60 characters in an app — compose a @vaam-apps/ui component instead of a longer string",
    ),
    (
        "-nE",
        r#"className=[{]?[^}]*['"`][^'"`]*\b(btn|card|badge|alert|input|modal|menu|loading|link|fieldset|navbar|drawer|checkbox|radio|tabs|toast|skeleton|join|steps|stat|dropdown|tooltip|progress|range|toggle|kbd|avatar|chat|carousel|diff|swap|indicator|divider|breadcrumbs|pagination|footer|hero|countdown|timeline|mockup)\b"#,
        &["frontends/apps"],
        "verify-ui: a daisyUI component class in an app — compose a @vaam-apps/ui primitive instead",
    ),
    (
        "-nE",
        r#"className=[{]?[^}]*['"`][^'"`]*\b(table|select|mask)(-(zebra|pin-rows|pin-cols|xs|sm|md|lg|xl|bordered|ghost|primary|secondary|accent|info|success|warning|error|squircle|hexagon|star|circle|triangle|half-1|half-2))?(['"`]|[[:space:]]|$)"#,
        &[
            "frontends/apps",
            ":!frontends/apps/checkout/src/components/locale-switch.tsx",
        ],
        "verify-ui: a daisyUI component class in an app — compose a @vaam-apps/ui primitive instead",
    ),
];

/// `cargo xtask verify-ui`: the UI conventions, as `git grep` rules over the tracked files. A match
/// is a failure; every rule runs, so one run lists every violation.
pub fn verify_ui(root: &Path) -> R {
    let mut failed = false;
    for (flag, pattern, pathspecs, message) in RULES {
        let out = Cmd::new("git")
            .arg("grep")
            .arg(flag)
            .arg(pattern)
            .arg("--")
            .args(*pathspecs)
            .dir(root)
            .capture()?;
        match out.status.code() {
            Some(0) => {
                print!("{}", String::from_utf8_lossy(&out.stdout));
                eprintln!("{message}");
                failed = true;
            }
            Some(1) => {}
            _ => {
                return Err(format!(
                    "verify-ui: `git grep` failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
        }
    }
    if failed {
        Err("verify-ui: the conventions above are broken".into())
    } else {
        Ok(())
    }
}

/// The `<sha256>  <name>` lines for every `*.sql` file in `dir`, sorted by name (byte order).
pub fn migration_lines(dir: &Path) -> R<Vec<(String, String)>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".sql"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let bytes = std::fs::read(dir.join(&n)).map_err(|e| format!("{n}: {e}"))?;
            Ok((format!("{:x}", Sha256::digest(&bytes)), n))
        })
        .collect()
}

/// The refusals when a manifest entry's file is gone or edited. Empty when the manifest is a
/// prefix-compatible record of what is on disk.
pub fn manifest_refusals(manifest: &str, current: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    for line in manifest.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((hash, name)) = line.split_once("  ") else {
            continue;
        };
        match current.iter().find(|(_, n)| n == name) {
            None => out.push(format!(
                "migrations-manifest: REFUSED — {name} is in the manifest but not on disk.\n  A migration that has shipped is never deleted. If it never shipped, remove\n  its line by hand, in the same commit that removes the file."
            )),
            Some((h, _)) if h != hash => out.push(format!(
                "migrations-manifest: REFUSED — {name} has been edited.\n  Applied migrations are immutable: every database that applied the original\n  refuses to boot once the bytes change.\n  Revert the file and write a NEW migration that corrects it.\n  See docs/runbooks/migrations.md."
            )),
            Some(_) => {}
        }
    }
    out
}

/// The comment and blank lines at the top of the manifest, up to its first entry.
pub fn manifest_header(manifest: &str) -> String {
    let mut h = String::new();
    for l in manifest.lines() {
        if l.starts_with(|c: char| c != '#') {
            break;
        }
        h.push_str(l);
        h.push('\n');
    }
    h
}

/// `cargo xtask migrations-manifest`: append the new migrations to the manifest. Refuses when an
/// entry's file was edited or deleted.
pub fn migrations_manifest(root: &Path) -> R {
    let manifest_path = root.join("backends/migrations/MANIFEST.sha256");
    let current = migration_lines(&root.join("backends/migrations"))?;
    let existing = std::fs::read_to_string(&manifest_path).ok();
    let mut header = String::new();
    let mut known = BTreeSet::new();
    if let Some(m) = &existing {
        header = manifest_header(m);
        let refusals = manifest_refusals(m, &current);
        if !refusals.is_empty() {
            return Err(refusals.join("\n"));
        }
        for l in m.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
            known.insert(l.to_owned());
        }
    }
    let lines: Vec<String> = current.iter().map(|(h, n)| format!("{h}  {n}")).collect();
    let added = lines.iter().filter(|l| !known.contains(*l)).count();
    let mut text = header;
    for l in &lines {
        text.push_str(l);
        text.push('\n');
    }
    write(&manifest_path, &text)?;
    super::sh::chmod(&manifest_path, 0o644)?;
    say(&format!(
        "migrations-manifest: ok — {added} line(s) appended to {}",
        manifest_path
            .strip_prefix(root)
            .unwrap_or(&manifest_path)
            .display()
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_are_model_and_enum_lines_with_a_name() {
        let s =
            "datasource db {\n}\nmodel A {\n}\nenum B {\n}\nmodel\nmodels x\n  model Indented {\n";
        assert_eq!(count_declarations(s), 2);
    }

    #[test]
    fn a_datasource_block_is_recognised() {
        assert!(has_datasource(
            "x\ndatasource db {\n  provider = \"postgres\"\n}\n"
        ));
        assert!(!has_datasource("// datasource db {\nmodel A {}\n"));
        assert!(!has_datasource("datasource {\n"));
    }

    #[test]
    fn the_header_is_everything_before_the_first_entry() {
        let m = "# one\n\n# two\nabc  0001.sql\n";
        assert_eq!(manifest_header(m), "# one\n\n# two\n");
        assert_eq!(manifest_header("abc  0001.sql\n"), "");
    }

    #[test]
    fn an_edited_or_missing_migration_is_refused() {
        let current = vec![("aaa".to_owned(), "0001.sql".to_owned())];
        assert!(manifest_refusals("aaa  0001.sql\n", &current).is_empty());
        let edited = manifest_refusals("bbb  0001.sql\n", &current);
        assert_eq!(edited.len(), 1);
        assert!(
            edited
                .first()
                .is_some_and(|m| m.contains("has been edited"))
        );
        let gone = manifest_refusals("aaa  0001.sql\nccc  0002.sql\n", &current);
        assert_eq!(gone.len(), 1);
        assert!(gone.first().is_some_and(|m| m.contains("not on disk")));
    }

    #[test]
    fn every_rule_compiles_as_an_extended_regex() {
        // `git grep -E` accepts what `grep -E` does; a rule git rejects would exit 128, not 1.
        let dir = TempDir::new("verify-ui-rules").expect("temp dir");
        let ok = |args: &[&str]| {
            Cmd::new("git")
                .args(args)
                .dir(dir.path())
                .capture()
                .expect("git runs")
                .status
                .success()
        };
        assert!(ok(&["init", "-q"]));
        write(&dir.path().join("a.txt"), "plain\n").expect("write");
        assert!(ok(&["add", "a.txt"]));
        for (flag, pattern, _, _) in RULES {
            let out = Cmd::new("git")
                .arg("grep")
                .arg(flag)
                .arg(pattern)
                .dir(dir.path())
                .capture()
                .expect("git runs");
            assert_ne!(out.status.code(), Some(128), "git rejects: {pattern}");
        }
    }
}
